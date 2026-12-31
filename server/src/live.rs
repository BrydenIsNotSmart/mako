//! Live TV: playlists, Xtream logins, HDHomeRun tuners and XMLTV guides.
use std::{collections::HashMap, io::{BufRead, BufReader, Read}, path::PathBuf, sync::{Arc, LazyLock}, time::Duration};

use anyhow::bail;
use axum::{Json, extract::{Path, Query, State}, response::Response};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::{app::{App, E, R, S, now, random_id, sha}, auth::{Admin, User}, images};

const UA: &str = "VLC/3.0.21 LibVLC/3.0.21";
const PAST: i64 = 6 * 3600;
const AHEAD: i64 = 9 * 86400;

/// One import at a time: they are heavy, and there is a single database writer.
#[derive(Default)]
pub struct Live { queue: tokio::sync::Mutex<()>, busy: std::sync::Mutex<HashMap<i64, usize>> }

#[derive(FromRow, Clone)]
pub struct Source { id: i64, kind: String, name: String, url: String, username: Option<String>, password: Option<String>, shift: f64, parent: Option<i64>, count: i64, error: Option<String>, refreshed: Option<i64>, streams: i64, streams_set: Option<i64> }
#[derive(FromRow, Clone)]
pub struct Channel { pub id: String, pub name: String, pub url: String, pub ua: String, pub referer: String, pub codecs: Option<String>, pub logo: String, pub source_id: i64, /// Its other addresses, as a JSON list
    pub spares: Option<String> }
impl Channel {
    /// Everywhere it can be had, its own address first.
    pub fn addresses(&self) -> Vec<String> { let mut v = vec![self.url.clone()]; for u in self.spares.as_deref().and_then(|s| serde_json::from_str::<Vec<String>>(s).ok()).into_iter().flatten() { if !v.contains(&u) { v.push(u); } } v }
}
pub async fn channel(app: &App, id: &str) -> R<Channel> {
    sqlx::query_as("SELECT id, name, url, ua, referer, codecs, logo, source_id, spares FROM channels WHERE id = ? AND stale = 0").bind(id).fetch_optional(&app.db).await?.ok_or_else(|| E(axum::http::StatusCode::NOT_FOUND, "This channel is no longer in your playlist.".into()))
}

macro_rules! re { ($n:ident, $s:expr) => { static $n: LazyLock<Regex> = LazyLock::new(|| Regex::new($s).unwrap()); }; }
re!(ATTR, r#"([\w-]+)=(?:"([^"]*)"|([^\s",]+))"#);
re!(BRACKETS, r"\([^)]*\)|\[[^\]]*\]");
re!(COUNTRY, r"^\s*[a-z]{2,3}\s*[:|]\s*");
re!(QUALITY, r"\b(uhd|fhd|hd|sd|4k|hevc|h265|raw|1080p?|720p?)\b");
re!(RES, r"\((\d{3,4})[pi]\)");
re!(ONSCREEN, r"(?i)^\s*(?:s(?:eason)?\s*(\d{1,4}))?[\s.,:-]*e(?:p(?:isode)?)?\.?\s*(\d{1,5})");
re!(TAIL, r"(?i)^(.+?)[\s|_-]+(FHD|UHD|4K|HD)$");

/// "US: Comedy Central HD (1080p) [Geo-blocked]" becomes "comedycentral".
pub fn norm(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let s: String = s.nfkd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect::<String>().to_lowercase();
    let s = BRACKETS.replace_all(&s, " "); let s = COUNTRY.replace(&s, ""); let s = QUALITY.replace_all(&s, " ");
    s.replace('&', "and").chars().filter(|c| c.is_alphanumeric() || *c == '+').collect()
}
pub fn genre(s: &str) -> &'static str {
    static G: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| [
        ("sports", "sport|football|soccer|basketball|baseball|hockey|tennis|golf|racing|motorsport|olympic|wrestling|boxing|fútbol|fußball"),
        ("news", "news|weather|politic|current affairs|nachrichten|noticias|legislative|actualit"),
        ("kids", "kid|child|family|animat|cartoon|kinder|infantil|jeunesse"),
        ("music", "music|concert|musik|música"),
        ("factual", "document|nature|science$|science[^ -]|history|education|travel|biograph|technology|wildlife|cooking|food|lifestyle|home|how-to"),
        ("movies", "movie|film|cinema|spielfilm|pel[ií]cula"),
        ("series", "series|drama|comedy|sitcom|crime|soap|reality|sci.?fi|science.fiction|fantasy|mystery|thriller|horror|western|action|romance|game show|entertainment|talk"),
    ].map(|(g, r)| (g, Regex::new(&format!("(?i){r}")).unwrap())).into());
    G.iter().find(|(_, r)| r.is_match(s)).map(|(g, _)| *g).unwrap_or("")
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Entry { pub name: String, pub tvg: String, pub alt: String, pub logo: String, pub group: String, pub num: i64, pub url: String, pub ua: String, pub referer: String }

/// The longest line that is read in one piece.
const LINE: u64 = 1 << 20;
/// Streams an M3U playlist. `guides` collects the guide addresses named in its header.
pub fn m3u(r: impl BufRead, guides: &mut Vec<String>, mut each: impl FnMut(Entry)) -> std::io::Result<()> {
    let (mut cur, mut group): (Option<Entry>, String) = (None, String::new());
    let attrs = |s: &str| ATTR.captures_iter(s).map(|c| (c[1].to_lowercase(), c.get(2).or(c.get(3)).map(|m| m.as_str().to_string()).unwrap_or_default())).collect::<HashMap<_, _>>();
    let mut r = r; let mut raw = vec![];
    loop {
        raw.clear();
        if r.by_ref().take(LINE).read_until(b'\n', &mut raw)? == 0 { break; }
        let line = String::from_utf8_lossy(&raw); let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() { continue; }
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let mut quoted = false;
            // A stray quote can hide the comma; then the last one is the best guess.
            let comma = rest.char_indices().find(|(_, c)| { if *c == '"' { quoted = !quoted; } *c == ',' && !quoted }).map(|x| x.0).or_else(|| rest.rfind(','));
            let (head, name) = match comma { Some(i) => (&rest[..i], rest[i + 1..].trim()), None => (rest, "") };
            let a = attrs(head);
            let g = |ks: &[&str]| ks.iter().find_map(|k| a.get(*k).filter(|v| !v.is_empty())).cloned().unwrap_or_default();
            let alt = g(&["tvg-name"]);
            cur = Some(Entry { name: if !name.is_empty() { name.into() } else if !alt.is_empty() { alt.clone() } else { "Unnamed channel".into() }, tvg: g(&["tvg-id"]), alt, logo: g(&["tvg-logo", "logo"]), group: g(&["group-title"]), num: g(&["tvg-chno", "channel-number", "ch-number"]).parse().unwrap_or(0), ua: g(&["http-user-agent", "user-agent"]), referer: g(&["http-referrer"]), url: String::new() });
        } else if let Some(g) = line.strip_prefix("#EXTGRP:") {
            match cur.as_mut() { Some(c) if c.group.is_empty() => c.group = g.trim().into(), None => group = g.trim().into(), _ => {} }
        } else if let Some(o) = line.strip_prefix("#EXTVLCOPT:") {
            if let (Some(c), Some((k, v))) = (cur.as_mut(), o.split_once('=')) { match k.to_lowercase().as_str() { "http-user-agent" => c.ua = v.trim().into(), "http-referrer" => c.referer = v.trim().into(), _ => {} } }
        } else if line.starts_with("#EXTM3U") {
            let a = attrs(line);
            for k in ["x-tvg-url", "url-tvg", "tvg-url"] { if let Some(v) = a.get(k) { guides.extend(v.split(',').map(str::trim).filter(|u| u.starts_with("http")).map(String::from)); break; } }
        } else if !line.starts_with('#') && let Some(mut c) = cur.take() {
            // Kodi style: http://host/x.m3u8|User-Agent=foo&Referer=bar
            let (url, opts) = line.split_once('|').unwrap_or((line, ""));
            for kv in opts.split('&') { if let Some((k, v)) = kv.split_once('=') { match k.to_lowercase().as_str() { "user-agent" => c.ua = v.replace("%20", " "), "referer" | "referrer" => c.referer = v.into(), _ => {} } } }
            if ["http://", "https://", "udp://", "rtp://", "rtsp://"].iter().any(|p| url.to_lowercase().starts_with(p)) { if c.group.is_empty() { c.group = group.clone(); } c.url = url.into(); each(c); }
        }
    }
    Ok(())
}

/// "20261222183000 +0100" to epoch seconds. No offset means UTC, as the format says.
pub fn xmltv_time(s: &str) -> Option<i64> {
    let s = s.trim(); let d: String = s.chars().take_while(char::is_ascii_digit).collect();
    let p = |a: usize, b: usize, or: u32| d.get(a..b).and_then(|x| x.parse().ok()).unwrap_or(or);
    let t = chrono::NaiveDate::from_ymd_opt(d.get(..4)?.parse().ok()?, p(4, 6, 1), p(6, 8, 1))?.and_hms_opt(p(8, 10, 0), p(10, 12, 0), p(12, 14, 0))?.and_utc().timestamp();
    let z = s[d.len()..].trim().replace(':', "");
    let off = match z.as_bytes() { [sign @ (b'+' | b'-'), rest @ ..] if rest.len() >= 4 && rest[..4].iter().all(u8::is_ascii_digit) => { let n: i64 = z[1..5].parse().ok()?; (n / 100 * 3600 + n % 100 * 60) * if *sign == b'-' { -1 } else { 1 } } _ => 0 };
    Some(t - off)
}

#[derive(Default, Debug, Clone)]
pub struct Show { pub ch: String, pub start: i64, pub stop: i64, pub title: String, pub sub: String, pub desc: String, pub cats: Vec<String>, pub icon: String,
    pub season: Option<i64>, pub episode: Option<i64>, /// Whether this is the first showing. Empty when the guide does not say
    pub fresh: Option<bool>, /// When it was first shown, "20251102" or just a year
    pub date: String, /// The number American guides give every programme: EP… for an episode, SH… for a show in general, MV… for a movie
    pub pid: String, /// 1 when it is live, 2 when it is a premiere
    pub tag: i64 }
impl Show { pub fn movie(&self) -> bool { self.pid.starts_with("MV") || (!self.pid.starts_with("EP") && self.season.is_none() && self.cats.iter().any(|c| { let c = c.to_lowercase(); c == "movie" || c == "movies" || c == "film" || c == "feature film" || c == "spielfilm" })) } }
/// "2.6." is season 3, episode 7: this format counts from nought.
fn ns(v: &str) -> (Option<i64>, Option<i64>) { let mut p = v.split('.').map(|x| x.split('/').next().unwrap_or("").trim().parse::<i64>().ok().map(|n| n + 1)); (p.next().flatten(), p.next().flatten()) }
fn onscreen(v: &str) -> (Option<i64>, Option<i64>) { ONSCREEN.captures(v).map(|c| (c.get(1).and_then(|m| m.as_str().parse().ok()), c[2].parse().ok())).unwrap_or_default() }
pub enum Xml { Channel { id: String, names: Vec<String> }, Show(Show) }
/// Streams an XMLTV guide, so a 500 MB file costs no more memory than a small one.
pub fn xmltv(r: impl BufRead, mut each: impl FnMut(Xml) -> bool) -> anyhow::Result<()> {
    use quick_xml::events::{BytesStart, Event::*};
    let mut r = quick_xml::Reader::from_reader(r);
    r.config_mut().check_end_names = false;
    let attr = |e: &BytesStart, k: &str| e.try_get_attribute(k).ok().flatten().map(|a| a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|v| v.into_owned()).unwrap_or_else(|_| String::from_utf8_lossy(&a.value).into_owned())).unwrap_or_default();
    let (mut buf, mut text, mut system) = (vec![], String::new(), String::new());
    // Being on for the first time wins from having been shown before: some guides say both.
    let said = |s: &mut Option<Show>, tag: &[u8]| if let Some(s) = s.as_mut() { match tag { b"new" => s.fresh = Some(true), b"live" => (s.fresh, s.tag) = (Some(true), 1), b"premiere" => (s.fresh, s.tag) = (Some(true), if s.tag == 1 { 1 } else { 2 }), b"previously-shown" => s.fresh = s.fresh.or(Some(false)), _ => {} } };
    let mut ch: Option<(String, Vec<String>)> = None; let mut show: Option<Show> = None;
    loop {
        buf.clear();
        match r.read_event_into(&mut buf) {
            Ok(Eof) => return Ok(()),
            Ok(Start(e)) => { text.clear(); match e.name().as_ref() {
                b"channel" => ch = Some((attr(&e, "id"), vec![])),
                b"programme" => show = Some(Show { ch: attr(&e, "channel"), start: xmltv_time(&attr(&e, "start")).unwrap_or(0), stop: xmltv_time(&attr(&e, "stop")).unwrap_or(0), ..Default::default() }),
                b"icon" => if let Some(s) = show.as_mut() { s.icon = attr(&e, "src"); },
                b"episode-num" => system = attr(&e, "system"),
                n => said(&mut show, n) } }
            Ok(Empty(e)) => if e.name().as_ref() == b"icon" { if let Some(s) = show.as_mut() { s.icon = attr(&e, "src"); } } else { said(&mut show, e.name().as_ref()) },
            Ok(Text(t)) => text += &t.decode().unwrap_or_else(|_| String::from_utf8_lossy(&t).into_owned().into()),
            Ok(CData(t)) => text += &String::from_utf8_lossy(&t),
            Ok(GeneralRef(t)) => { if let Ok(Some(c)) = t.resolve_char_ref() { text.push(c); } else { text += match &t[..] { b"amp" => "&", b"lt" => "<", b"gt" => ">", b"quot" => "\"", b"apos" => "'", b"nbsp" => " ", _ => "" }; } }
            Ok(End(e)) => {
                let v = std::mem::take(&mut text).trim().to_string();
                match e.name().as_ref() {
                    b"display-name" => if let Some(c) = ch.as_mut() && !v.is_empty() { c.1.push(v); },
                    b"title" => if let Some(s) = show.as_mut() && s.title.is_empty() { s.title = v; },
                    b"sub-title" => if let Some(s) = show.as_mut() && s.sub.is_empty() { s.sub = v; },
                    b"desc" => if let Some(s) = show.as_mut() && s.desc.is_empty() { s.desc = v; },
                    b"category" => if let Some(s) = show.as_mut() { s.cats.push(v); },
                    b"date" => if let Some(s) = show.as_mut() { s.date = v.chars().filter(char::is_ascii_digit).take(8).collect(); },
                    b"episode-num" => if let Some(s) = show.as_mut() { match system.as_str() {
                        "xmltv_ns" => { let (a, b) = ns(&v); if b.is_some() { (s.season, s.episode) = (a, b); } }
                        "dd_progid" => s.pid = v.split_whitespace().collect(),
                        "onscreen" | "SxxExx" | "" => if s.episode.is_none() { (s.season, s.episode) = onscreen(&v); },
                        _ => {} } },
                    b"channel" => if let Some((id, names)) = ch.take() && !each(Xml::Channel { id, names }) { return Ok(()); },
                    b"programme" => if let Some(s) = show.take() && !each(Xml::Show(s)) { return Ok(()); },
                    _ => {}
                }
            }
            Err(e) => bail!("The guide is damaged near byte {} ({e}).", r.buffer_position()),
            _ => {}
        }
    }
}

/* ---------- Importing ---------- */

async fn download(app: &App, url: &str) -> anyhow::Result<PathBuf> {
    let mut r = app.http.get(url).header("user-agent", UA).send().await.map_err(|e| anyhow::anyhow!(if e.is_timeout() { "The server took too long to answer." } else if e.is_builder() { "That address is not valid." } else { "Could not reach that server." }))?;
    if !r.status().is_success() { bail!("The server answered {}.", r.status()); }
    let p = app.cfg.data.join("cache").join(format!("import-{}", random_id(10)));
    // Half a guide is of no use to anyone, and can be gigabytes.
    let done = save(&mut r, &p).await; if done.is_err() { let _ = tokio::fs::remove_file(&p).await; }
    done.map(|_| p)
}
async fn save(r: &mut reqwest::Response, p: &std::path::Path) -> anyhow::Result<()> {
    use tokio::io::AsyncWriteExt;
    let mut f = tokio::io::BufWriter::new(tokio::fs::File::create(p).await?);
    let mut n = 0usize;
    while let Some(c) = tokio::time::timeout(Duration::from_secs(60), r.chunk()).await.map_err(|_| anyhow::anyhow!("The download stalled."))?.map_err(|e| e.without_url())? {
        n += c.len(); if n > 3_000_000_000 { bail!("That file is too large."); }
        f.write_all(&c).await?;
    }
    f.flush().await?;
    Ok(())
}
/// More than any real guide. A small file can unpack to far more than fits in memory or on the disk.
const UNPACKED: u64 = 6 << 30;
fn open(p: &std::path::Path) -> std::io::Result<Box<dyn BufRead + Send>> {
    let mut f = BufReader::with_capacity(1 << 20, std::fs::File::open(p)?);
    let gz = f.fill_buf()?.starts_with(&[0x1f, 0x8b]);
    Ok(if gz { Box::new(BufReader::with_capacity(1 << 18, flate2::bufread::MultiGzDecoder::new(f).take(UNPACKED))) } else { Box::new(f) })
}

pub fn refresh(app: &Arc<App>, id: i64) -> futures::future::BoxFuture<'_, ()> { Box::pin(async move {
    app.live.busy.lock().unwrap().insert(id, 0);
    let _one = app.live.queue.lock().await;
    let r = import(app, id).await;
    if let Err(e) = &r { tracing::warn!("source {id}: {}", crate::stream::redact(&format!("{e:#}"))); }
    let _ = sqlx::query("UPDATE sources SET error = ?, refreshed = ? WHERE id = ?").bind(r.err().map(|e| crate::stream::redact(&format!("{e:#}")))).bind(now()).bind(id).execute(&app.db).await;
    if let Err(e) = link(app).await { tracing::error!("guide matching: {e:#}"); }
    if let Err(e) = crate::plan::plan(app).await { tracing::error!("recording rules: {e:#}"); }
    app.live.busy.lock().unwrap().remove(&id);
}) }
fn most(info: &Value) -> i64 { let m = &info["user_info"]["max_connections"]; m.as_i64().or_else(|| m.as_str()?.trim().parse().ok()).unwrap_or(0) }
/// The server, name and password in addresses such as `http://host/live/name/password/123.ts`, if all channels share them.
fn account(list: &[Entry]) -> Option<(&str, &str, &str)> {
    let read = |u: &'_ str| -> Option<(usize, usize, usize)> {
        let host = u.find("://")? + 3; let host = host + u[host..].find('/')?;
        let from = host + if u[host..].starts_with("/live/") { 6 } else { 1 };
        let (user, rest) = u[from..].split_once('/')?; let (pass, file) = rest.split_once('/')?;
        let id = file.strip_suffix(".ts").or(file.strip_suffix(".m3u8")).unwrap_or(file);
        (!user.is_empty() && !pass.is_empty() && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then_some((host, from + user.len(), from + user.len() + 1 + pass.len()))
    };
    let first = &list.first()?.url; let (host, user, pass) = read(first)?;
    let from = host + if first[host..].starts_with("/live/") { 6 } else { 1 };
    list.iter().all(|e| read(&e.url).is_some() && e.url.get(..pass) == first.get(..pass)).then(|| (&first[..host], &first[from..user], &first[user + 1..pass]))
}
async fn limit(app: &App, id: i64, n: i64) -> anyhow::Result<()> { sqlx::query("UPDATE sources SET streams = ? WHERE id = ?").bind(n.clamp(0, 1000)).bind(id).execute(&app.db).await?; Ok(()) }
fn count(app: &App, id: i64, n: usize) { app.live.busy.lock().unwrap().insert(id, n); }

async fn import(app: &Arc<App>, id: i64) -> anyhow::Result<()> {
    let Some(s): Option<Source> = sqlx::query_as("SELECT * FROM sources WHERE id = ?").bind(id).fetch_optional(&app.db).await? else { return Ok(()) };
    match s.kind.as_str() {
        "xtream" => {
            let (user, pass) = (s.username.clone().unwrap_or_default(), s.password.clone().unwrap_or_default());
            let call = async |action: &str| -> anyhow::Result<Value> {
                let mut q = vec![("username", user.as_str()), ("password", pass.as_str())]; if !action.is_empty() { q.push(("action", action)); }
                let r = app.http.get(format!("{}/player_api.php", s.url)).header("user-agent", UA).query(&q).timeout(Duration::from_secs(90)).send().await.map_err(|_| anyhow::anyhow!("Could not reach that server."))?;
                if !r.status().is_success() { bail!("The server answered {}.", r.status()); }
                r.json().await.map_err(|_| anyhow::anyhow!("That server does not look like an Xtream service."))
            };
            let info = call("").await?;
            let auth = &info["user_info"]["auth"];
            if info["user_info"].is_null() || auth.as_i64() == Some(0) || auth.as_str() == Some("0") { bail!("The username or password was not accepted."); }
            limit(app, id, most(&info)).await?;
            let (cats, streams) = (call("get_live_categories").await?, call("get_live_streams").await?);
            let text = |v: &Value| match v { Value::String(s) => s.clone(), Value::Number(n) => n.to_string(), _ => String::new() };
            let groups: HashMap<String, String> = cats.as_array().into_iter().flatten().map(|c| (text(&c["category_id"]), text(&c["category_name"]))).collect();
            let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
            // The raw stream starts faster than its HLS version, and ffmpeg repackages it anyway.
            let list = streams.as_array().into_iter().flatten().map(|c| Entry { name: text(&c["name"]), num: text(&c["num"]).parse().unwrap_or(0), logo: text(&c["stream_icon"]), tvg: text(&c["epg_channel_id"]), group: groups.get(&text(&c["category_id"])).cloned().unwrap_or_default(), url: format!("{}/live/{}/{}/{}.ts", s.url, enc(&user), enc(&pass), text(&c["stream_id"])), ..Default::default() }).collect();
            store(app, id, list).await?;
            guide_child(app, &s, &format!("{}/xmltv.php?username={}&password={}", s.url, enc(&user), enc(&pass))).await?;
        }
        "hdhomerun" => {
            if let Ok(r) = app.http.get(format!("{}/discover.json", s.url)).timeout(Duration::from_secs(10)).send().await && let Ok(d) = r.json::<Value>().await { limit(app, id, d["TunerCount"].as_i64().unwrap_or(0)).await?; }
            let r: Value = app.http.get(format!("{}/lineup.json", s.url)).timeout(Duration::from_secs(15)).send().await.map_err(|_| anyhow::anyhow!("No tuner answered at that address."))?.json().await.map_err(|_| anyhow::anyhow!("That does not look like an HDHomeRun tuner."))?;
            let list = r.as_array().into_iter().flatten().filter(|c| c["DRM"].as_i64() != Some(1)).filter_map(|c| Some(Entry { name: c["GuideName"].as_str()?.into(), num: c["GuideNumber"].as_str()?.split('.').next()?.parse().unwrap_or(0), tvg: c["GuideNumber"].as_str()?.into(), url: c["URL"].as_str()?.into(), group: "Antenna".into(), ..Default::default() })).collect();
            store(app, id, list).await?;
        }
        _ => {
            let path = if s.url.starts_with("file:") { app.cfg.data.join("uploads").join(&s.url[5..]) } else { download(app, &s.url).await? };
            let r = load(app, &s, path.clone()).await;
            if !s.url.starts_with("file:") { let _ = tokio::fs::remove_file(path).await; }
            r?;
        }
    }
    Ok(())
}
async fn load(app: &Arc<App>, s: &Source, path: PathBuf) -> anyhow::Result<()> {
    let p = path.clone();
    let head = tokio::task::spawn_blocking(move || -> std::io::Result<String> { let mut b = vec![]; open(&p)?.take(4000).read_to_end(&mut b)?; Ok(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').trim_start().to_string()) }).await??;
    let low = head.to_lowercase();
    if head.starts_with("#EXT") {
        let (list, guides) = tokio::task::spawn_blocking(move || -> std::io::Result<(Vec<Entry>, Vec<String>)> { let (mut l, mut g) = (vec![], vec![]); m3u(open(&path)?, &mut g, |e| l.push(e))?; Ok((l, g)) }).await??;
        sqlx::query("UPDATE sources SET kind = 'playlist' WHERE id = ?").bind(s.id).execute(&app.db).await?;
        // Most paid playlists are an Xtream account in disguise, which can say how many channels may be on at once.
        if let Some((server, user, pass)) = account(&list) {
            let r = app.http.get(format!("{server}/player_api.php?username={user}&password={pass}")).header("user-agent", UA).timeout(Duration::from_secs(20)).send().await;
            if let Ok(r) = r && let Ok(v) = r.json::<Value>().await { limit(app, s.id, most(&v)).await?; }
        }
        store(app, s.id, list).await?;
        for g in guides { guide_child(app, s, &g).await?; }
        // Those it had stay when Dispatcharr does not answer.
        if dispatcharr(s).is_some() && let Some(key) = &s.password { let found = backups(app, s, key).await?; spare(app, s.id, &found).await?; }
    } else if low.contains("<tv") || (low.starts_with("<?xml") && !low.contains("<html")) {
        sqlx::query("UPDATE sources SET kind = 'guide' WHERE id = ?").bind(s.id).execute(&app.db).await?;
        guide(app, s, path).await?;
    } else if low.contains("<html") || low.starts_with("<!doctype") { bail!("That address returned a web page, not a playlist or guide."); }
    else { bail!("This is neither an M3U playlist nor an XMLTV guide."); }
    Ok(())
}
/// Where the Dispatcharr is that this playlist comes from, if it hands out the addresses of the channels themselves.
/// Such a list only has the first address of each. Without `direct` everything goes through Dispatcharr, and which address is used is its own business.
fn dispatcharr(s: &Source) -> Option<&str> {
    let (base, rest) = s.url.split_once("/output/m3u")?;
    (s.kind == "playlist" && rest.split(['?', '&']).any(|q| q.eq_ignore_ascii_case("direct=true"))).then_some(base)
}
/// The other addresses of each channel, by the first one and its name.
type Backups = HashMap<(String, String), Vec<String>>;
async fn backups(app: &App, s: &Source, key: &str) -> anyhow::Result<Backups> {
    let base = dispatcharr(s).ok_or_else(|| anyhow::anyhow!("This playlist does not come straight from Dispatcharr."))?;
    let r = app.http.get(format!("{base}/api/channels/channels/?include_streams=true")).header("X-API-Key", key).timeout(Duration::from_secs(60)).send().await.map_err(|_| anyhow::anyhow!("Dispatcharr did not answer."))?;
    match r.status().as_u16() { 401 => bail!("Dispatcharr did not accept the API key."), 403 => bail!("Dispatcharr does not let this API key see the channels. It has to be the key of an admin."), n if !(200..300).contains(&n) => bail!("Dispatcharr answered {n}."), _ => {} }
    Ok(alternatives(&r.json().await.map_err(|_| anyhow::anyhow!("Dispatcharr gave an answer that Mako does not understand."))?))
}
fn alternatives(v: &Value) -> Backups {
    let list = v.as_array().or_else(|| v["results"].as_array());
    list.into_iter().flatten().filter_map(|c| {
        let mut all = c["streams"].as_array()?.iter();
        let first = all.next()?["url"].as_str()?;
        let rest: Vec<String> = all.filter(|s| s["is_stale"].as_bool() != Some(true)).filter_map(|s| s["url"].as_str()).filter(|u| u.contains("://") && *u != first).take(MOST_SPARES).map(Into::into).collect();
        let name = c["effective_name"].as_str().or(c["name"].as_str())?;
        (!rest.is_empty()).then(|| ((first.to_string(), name.trim().to_string()), rest))
    }).collect()
}
/// More would keep somebody waiting for an answer that is not coming.
const MOST_SPARES: usize = 5;
/// Gives the channels of a source their other addresses. Answers how many have any.
async fn spare(app: &App, source: i64, found: &Backups) -> anyhow::Result<usize> {
    // The name in the list, before Mako took the quality out of it, is the one Dispatcharr knows it by.
    let mine: Vec<(String, String, String, String)> = sqlx::query_as("SELECT id, url, alt, name FROM channels WHERE source_id = ?").bind(source).fetch_all(&app.db).await?;
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?; let mut n = 0;
    for (id, url, alt, name) in mine {
        let s = found.get(&(url.clone(), alt)).or_else(|| found.get(&(url, name))); n += s.is_some() as usize;
        sqlx::query("UPDATE channels SET spares = ? WHERE id = ?").bind(s.map(|s| json!(s).to_string())).bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(n)
}
/// A playlist that names its own guide gets that guide added for it.
async fn guide_child(app: &Arc<App>, s: &Source, url: &str) -> anyhow::Result<()> {
    let have: Option<i64> = sqlx::query_scalar("SELECT id FROM sources WHERE url = ?").bind(url).fetch_optional(&app.db).await?;
    if have.is_some() { return Ok(()); }
    let id = sqlx::query("INSERT INTO sources (kind, name, url, parent) VALUES ('guide', ?, ?, ?)").bind(format!("{} guide", s.name)).bind(url).bind(s.id).execute(&app.db).await?.last_insert_rowid();
    let app = app.clone();
    tokio::spawn(async move { refresh(&app, id).await });
    Ok(())
}
async fn store(app: &App, id: i64, list: Vec<Entry>) -> anyhow::Result<()> {
    if list.is_empty() { bail!("No playable channels were found."); }
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("UPDATE channels SET stale = 1 WHERE source_id = ?").bind(id).execute(&mut *tx).await?;
    for (i, c) in list.iter().enumerate() {
        // Built from what survives a refresh (never the address, which often carries a token), so favourites stay put.
        let key = format!("{id}|{}|{}", c.tvg, c.name); let dup = seen.entry(key.clone()).or_insert(0);
        let cid = sha(if *dup > 0 { format!("{key}|{dup}") } else { key })[..12].to_string(); *dup += 1;
        let res: i64 = RES.captures(&c.name).and_then(|m| m[1].parse().ok()).unwrap_or(0);
        let clean = BRACKETS.replace_all(&c.name, "").trim().to_string(); let clean = if clean.is_empty() { c.name.clone() } else { clean };
        let (name, tag) = match TAIL.captures(&clean) { Some(m) => (m[1].to_string(), m[2].to_uppercase()), None => (clean, String::new()) };
        let quality = if res >= 2160 || tag == "UHD" || tag == "4K" { "4K" } else if res >= 720 || !tag.is_empty() { "HD" } else { "" };
        sqlx::query("INSERT INTO channels (id, source_id, ord, num, name, quality, logo, grp, genre, tvg, alt, url, ua, referer) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)
            ON CONFLICT(id) DO UPDATE SET ord=excluded.ord, num=excluded.num, name=excluded.name, quality=excluded.quality, logo=excluded.logo, grp=excluded.grp, genre=excluded.genre, tvg=excluded.tvg, alt=excluded.alt, url=excluded.url, ua=excluded.ua, referer=excluded.referer, stale=0")
            .bind(cid).bind(id).bind(i as i64).bind(if c.num > 0 { c.num } else { i as i64 + 1 }).bind(name).bind(quality).bind(&c.logo).bind(&c.group).bind(genre(&c.group)).bind(&c.tvg).bind(&c.alt).bind(&c.url).bind(&c.ua).bind(&c.referer).execute(&mut *tx).await?;
        if i % 500 == 0 { count(app, id, i); }
    }
    sqlx::query("DELETE FROM channels WHERE source_id = ? AND stale = 1").bind(id).execute(&mut *tx).await?;
    sqlx::query("UPDATE sources SET count = ? WHERE id = ?").bind(list.len() as i64).bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}
async fn guide(app: &App, s: &Source, path: PathBuf) -> anyhow::Result<()> {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<anyhow::Result<Vec<Xml>>>(4);
    let (t, shift) = (now(), (s.shift * 3600.0) as i64);
    let parser = tokio::task::spawn_blocking(move || {
        let mut batch = vec![];
        let r = open(&path).map_err(Into::into).and_then(|f| xmltv(f, |x| {
            match x {
                Xml::Show(mut p) => {
                    if p.start == 0 || p.ch.is_empty() { return true; }
                    p.start += shift; if p.stop > 0 { p.stop += shift; }
                    if (if p.stop > 0 { p.stop } else { p.start + 6 * 3600 }) < t - PAST || p.start > t + AHEAD { return true; }
                    batch.push(Xml::Show(p));
                }
                c => batch.push(c),
            }
            batch.len() < 1000 || tx.blocking_send(Ok(std::mem::take(&mut batch))).is_ok()
        }));
        // An empty one says that this was all of it.
        let _ = match r { Ok(()) => tx.blocking_send(Ok(batch)).and_then(|_| tx.blocking_send(Ok(vec![]))), Err(e) => tx.blocking_send(Err(e)) };
    });
    // First into tables of its own that only this connection sees, which locks nothing. Taking them over is then a matter of a moment,
    // while reading a large guide takes so long that everything else that is saved, like where someone is in a film, would have to wait.
    let mut db = app.db.begin().await?;
    sqlx::query("CREATE TEMP TABLE new_channels (id INTEGER PRIMARY KEY, xid TEXT NOT NULL UNIQUE, names TEXT NOT NULL)").execute(&mut *db).await?;
    sqlx::query("CREATE TEMP TABLE new_shows (id INTEGER PRIMARY KEY, ch INTEGER, start INTEGER, stop INTEGER, title TEXT, sub TEXT, descr TEXT, genre TEXT, icon TEXT, season INTEGER, episode INTEGER, fresh INTEGER, movie INTEGER, date TEXT, pid TEXT, tag INTEGER)").execute(&mut *db).await?;
    let mut chans: HashMap<String, i64> = HashMap::new(); let (mut n, mut whole) = (0usize, false);
    while let Some(b) = rx.recv().await {
        let b = b?; whole = b.is_empty();
        for x in b {
            let (id, names) = match &x { Xml::Channel { id, names } => (id.clone(), Some(json!(names).to_string())), Xml::Show(p) => (p.ch.clone(), None) };
            let ch = match (chans.get(&id), &names) { (Some(c), None) => *c, _ => {
                let c: i64 = sqlx::query_scalar("INSERT INTO temp.new_channels (xid, names) VALUES (?,?) ON CONFLICT(xid) DO UPDATE SET names = CASE WHEN excluded.names = '[]' THEN names ELSE excluded.names END RETURNING id").bind(&id).bind(names.unwrap_or("[]".into())).fetch_one(&mut *db).await?;
                chans.insert(id, c); c
            } };
            if let Xml::Show(p) = x {
                let movie = p.movie(); let title = if p.title.is_empty() { "Untitled".to_string() } else { p.title };
                sqlx::query("INSERT INTO temp.new_shows (ch, start, stop, title, sub, descr, genre, icon, season, episode, fresh, movie, date, pid, tag) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)").bind(ch).bind(p.start).bind(p.stop).bind(title).bind(p.sub).bind(p.desc).bind(genre(&p.cats.join(" | "))).bind(p.icon).bind(p.season).bind(p.episode).bind(p.fresh).bind(movie).bind(p.date).bind(p.pid).bind(p.tag).execute(&mut *db).await?;
                n += 1; if n % 1000 == 0 { count(app, s.id, n); }
            }
        }
    }
    parser.await?;
    if !whole { bail!("The guide could not be read to its end."); }
    if chans.is_empty() { bail!("No channels were found in this guide."); }
    // Some guides leave out stop times: run each show until the next one.
    sqlx::query("CREATE INDEX temp.new_shows_at ON new_shows(ch, start)").execute(&mut *db).await?;
    sqlx::query("UPDATE temp.new_shows AS a SET stop = COALESCE((SELECT MIN(p.start) FROM temp.new_shows p WHERE p.ch = a.ch AND p.start > a.start), a.start + 3600) WHERE a.stop <= a.start").execute(&mut *db).await?;
    sqlx::query("DELETE FROM programmes WHERE ch IN (SELECT id FROM guide_channels WHERE source_id = ?)").bind(s.id).execute(&mut *db).await?;
    sqlx::query("INSERT INTO guide_channels (source_id, xid, names) SELECT ?, xid, names FROM temp.new_channels WHERE id IN (SELECT ch FROM temp.new_shows) ON CONFLICT(source_id, xid) DO UPDATE SET names = CASE WHEN excluded.names = '[]' THEN names ELSE excluded.names END").bind(s.id).execute(&mut *db).await?;
    sqlx::query("INSERT INTO programmes (ch, start, stop, title, sub, descr, genre, icon, season, episode, fresh, movie, date, pid, tag) SELECT g.id, n.start, n.stop, n.title, n.sub, n.descr, n.genre, n.icon, n.season, n.episode, n.fresh, n.movie, n.date, n.pid, n.tag FROM temp.new_shows n JOIN temp.new_channels c ON c.id = n.ch JOIN guide_channels g ON g.source_id = ? AND g.xid = c.xid ORDER BY n.id").bind(s.id).execute(&mut *db).await?;
    sqlx::query("DROP TABLE temp.new_shows").execute(&mut *db).await?;
    sqlx::query("DROP TABLE temp.new_channels").execute(&mut *db).await?;
    sqlx::query("DELETE FROM guide_channels WHERE source_id = ? AND id NOT IN (SELECT ch FROM programmes)").bind(s.id).execute(&mut *db).await?;
    sqlx::query("UPDATE sources SET count = ? WHERE id = ?").bind(n as i64).bind(s.id).execute(&mut *db).await?;
    db.commit().await?;
    Ok(())
}

/// Connects channels to guides: by id, then id without its feed ("CNN.us@SD"), then by name.
async fn link(app: &App) -> anyhow::Result<()> {
    let guides: Vec<(i64, String, String)> = sqlx::query_as("SELECT id, xid, names FROM guide_channels").fetch_all(&app.db).await?;
    let (mut by_id, mut by_name): (HashMap<String, i64>, HashMap<String, i64>) = Default::default();
    for (id, xid, names) in &guides {
        by_id.entry(xid.to_lowercase()).or_insert(*id);
        for n in serde_json::from_str::<Vec<String>>(names).unwrap_or_default() { let k = norm(&n); if k.len() > 1 { by_name.entry(k).or_insert(*id); } }
    }
    let chans: Vec<(String, String, String, String, Option<i64>)> = sqlx::query_as("SELECT id, tvg, name, alt, guide FROM channels").fetch_all(&app.db).await?;
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    for (id, tvg, name, alt, old) in chans {
        let t = tvg.to_lowercase();
        let g = (!t.is_empty()).then(|| by_id.get(&t).or_else(|| by_id.get(t.split('@').next().unwrap()))).flatten().or_else(|| [&name, &alt].iter().map(|n| norm(n)).filter(|n| n.len() > 1).find_map(|n| by_name.get(&n))).copied();
        if g != old { sqlx::query("UPDATE channels SET guide = ? WHERE id = ?").bind(g).bind(id).execute(&mut *tx).await?; }
    }
    tx.commit().await?;
    Ok(())
}

pub async fn keep_fresh(app: Arc<App>) {
    loop {
        let due: Vec<i64> = sqlx::query_scalar("SELECT id FROM sources WHERE url NOT LIKE 'file:%' AND (refreshed IS NULL OR refreshed < ?) ORDER BY parent IS NOT NULL, id").bind(now() - app.settings().guide_hours.clamp(1, 168) * 3600).fetch_all(&app.db).await.unwrap_or_default();
        for id in due { refresh(&app, id).await; }
        let _ = sqlx::query("DELETE FROM programmes WHERE stop < ?").bind(now() - 24 * 3600).execute(&app.db).await;
        tokio::time::sleep(Duration::from_secs(900)).await;
    }
}

/* ---------- Requests ---------- */

pub async fn sources(State(app): S, _: Admin) -> R<Json<Value>> {
    let s: Vec<Source> = sqlx::query_as("SELECT * FROM sources ORDER BY COALESCE(parent, id), parent IS NOT NULL, id").fetch_all(&app.db).await?;
    let busy = app.live.busy.lock().unwrap().clone(); let used = crate::tuner::used(&app).await;
    let spares: HashMap<i64, i64> = sqlx::query_as("SELECT source_id, COUNT(spares) FROM channels GROUP BY source_id").fetch_all(&app.db).await?.into_iter().collect();
    let matched: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM channels WHERE guide IS NOT NULL").fetch_one(&app.db).await?;
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM channels").fetch_one(&app.db).await?;
    // Addresses can hold provider passwords, so only the host goes back out.
    let host = |u: &str| u.split("://").nth(1).and_then(|r| r.split(['/', '?']).next()).and_then(|h| h.rsplit('@').next()).unwrap_or("Uploaded file").to_string();
    Ok(Json(json!({ "matched": matched, "channels": total, "sources": s.iter().map(|s| json!({ "id": s.id, "kind": s.kind, "name": s.name, "host": host(&s.url), "shift": s.shift, "parent": s.parent, "count": s.count, "error": s.error, "refreshed": s.refreshed, "busy": busy.get(&s.id), "streams": s.streams, "streamsSet": s.streams_set, "used": used.get(&s.id).unwrap_or(&0),
        // Null when there is nothing to ask for backups, 0 with `key` off when the owner has not given a key yet.
        "backups": dispatcharr(s).map(|_| json!({ "key": s.password.is_some(), "channels": spares.get(&s.id).unwrap_or(&0) })) })).collect::<Vec<_>>() })))
}
#[derive(Deserialize)]
pub struct NewSource { #[serde(default)] kind: String, #[serde(default)] name: String, #[serde(default)] url: String, username: Option<String>, password: Option<String>, text: Option<String> }
pub async fn add_source(State(app): S, _: Admin, Json(b): Json<NewSource>) -> R<Json<Value>> {
    let mut url = b.url.trim().trim_end_matches('/').to_string();
    let kind = match b.kind.as_str() { "xtream" => "xtream", "hdhomerun" => "hdhomerun", _ => "playlist" };
    if let Some(t) = b.text {
        let f = random_id(12); let d = app.cfg.data.join("uploads"); tokio::fs::create_dir_all(&d).await?; tokio::fs::write(d.join(&f), t).await?;
        url = format!("file:{f}");
    } else {
        if !url.is_empty() && !url.contains("://") { url = format!("http://{url}"); }
        if !(url.starts_with("http://") || url.starts_with("https://")) { return Err(E::bad("Enter an address that starts with http:// or https://.")); }
        if kind == "xtream" { url = url.splitn(4, '/').take(3).collect::<Vec<_>>().join("/"); if b.username.as_deref().unwrap_or("").is_empty() { return Err(E::bad("Enter the username from your provider.")); } }
    }
    let host = url.split("://").nth(1).and_then(|h| h.split(['/', '?', ':']).next()).unwrap_or("Uploaded file");
    let name = if b.name.trim().is_empty() { if kind == "hdhomerun" { "HDHomeRun".to_string() } else { host.to_string() } } else { b.name.trim().to_string() };
    let id = sqlx::query("INSERT INTO sources (kind, name, url, username, password) VALUES (?,?,?,?,?)").bind(kind).bind(name).bind(url).bind(b.username).bind(b.password).execute(&app.db).await?.last_insert_rowid();
    tokio::spawn(async move { refresh(&app, id).await });
    Ok(Json(json!({ "id": id })))
}
#[derive(Deserialize)]
pub struct EditSource { shift: Option<f64>, name: Option<String>, /// 0 goes back to what the source says
    streams: Option<i64>, /// Dispatcharr's API key, to ask it for the other addresses of its channels. Empty forgets it
    key: Option<String> }
pub async fn edit_source(State(app): S, _: Admin, Path(id): Path<i64>, Json(b): Json<EditSource>) -> R<Json<Value>> {
    if let Some(k) = b.key {
        let Some(s): Option<Source> = sqlx::query_as("SELECT * FROM sources WHERE id = ?").bind(id).fetch_optional(&app.db).await? else { return Err(E(axum::http::StatusCode::NOT_FOUND, "This source is gone.".into())) };
        let k = k.trim();
        // Asked right away, so that a wrong key is noticed while somebody is looking.
        let found = if k.is_empty() { Backups::new() } else { backups(&app, &s, k).await.map_err(|e| E::bad(&e.to_string()))? };
        sqlx::query("UPDATE sources SET password = ?, error = NULL WHERE id = ?").bind((!k.is_empty()).then_some(k)).bind(id).execute(&app.db).await?;
        return Ok(Json(json!({ "channels": spare(&app, id, &found).await? })));
    }
    if let Some(n) = b.name { sqlx::query("UPDATE sources SET name = ? WHERE id = ?").bind(n.trim()).bind(id).execute(&app.db).await?; }
    if let Some(n) = b.streams { sqlx::query("UPDATE sources SET streams_set = ? WHERE id = ?").bind((n > 0).then_some(n.min(1000))).bind(id).execute(&app.db).await?; if b.shift.is_none() { return Ok(Json(json!({}))); } }
    if let Some(s) = b.shift { sqlx::query("UPDATE sources SET shift = ? WHERE id = ?").bind(s.clamp(-24.0, 24.0)).bind(id).execute(&app.db).await?; }
    tokio::spawn(async move { refresh(&app, id).await });
    Ok(Json(json!({})))
}
pub async fn refresh_source(State(app): S, _: Admin, Path(id): Path<i64>) -> R<Json<Value>> { tokio::spawn(async move { refresh(&app, id).await }); Ok(Json(json!({}))) }
pub async fn drop_source(State(app): S, _: Admin, Path(id): Path<i64>) -> R<Json<Value>> {
    let url: Option<String> = sqlx::query_scalar("SELECT url FROM sources WHERE id = ?").bind(id).fetch_optional(&app.db).await?;
    sqlx::query("DELETE FROM sources WHERE id = ?").bind(id).execute(&app.db).await?;
    if let Some(f) = url.as_deref().and_then(|u| u.strip_prefix("file:")) { let _ = tokio::fs::remove_file(app.cfg.data.join("uploads").join(f)).await; }
    tokio::spawn(async move { let _ = link(&app).await; });
    Ok(Json(json!({})))
}

/// The whole lineup in one compact answer: 15,000 channels is about 200 KB compressed.
pub async fn lineup(State(app): S, u: User) -> R<Json<Value>> {
    u.live()?;
    type Row = (String, i64, String, String, String, String, i64, bool);
    let rows: Vec<Row> = sqlx::query_as("SELECT c.id, c.num, c.name, c.quality, c.grp, c.genre, COALESCE(c.guide, 0), c.logo != '' FROM channels c JOIN sources s ON s.id = c.source_id ORDER BY s.id, c.ord").fetch_all(&app.db).await?;
    let (mut groups, mut at): (Vec<String>, HashMap<String, usize>) = Default::default();
    let ch: Vec<Value> = rows.into_iter().map(|(id, num, name, q, g, genre, guide, logo)| { let gi = *at.entry(g.clone()).or_insert_with(|| { groups.push(g); groups.len() - 1 }); json!([id, num, name, q, gi, genre, guide, logo as i64]) }).collect();
    let fav: Vec<String> = sqlx::query_scalar("SELECT channel_id FROM favorites WHERE user_id = ? ORDER BY added").bind(u.id).fetch_all(&app.db).await?;
    let horizon: Option<i64> = sqlx::query_scalar("SELECT MAX(stop) FROM programmes").fetch_one(&app.db).await?;
    Ok(Json(json!({ "groups": groups, "channels": ch, "favorites": fav, "horizon": horizon })))
}
#[derive(FromRow)]
struct Prog { id: i64, ch: i64, start: i64, stop: i64, title: String, sub: String, genre: String, season: Option<i64>, episode: Option<i64>, fresh: Option<bool>, movie: bool, tag: i64 }
impl Prog { fn row(&self) -> Value { json!([self.id, self.start, self.stop, self.title, self.sub, self.genre, self.season, self.episode, self.fresh.map(i64::from), self.movie as i64, self.tag]) } }
#[derive(Deserialize)]
pub struct Range { from: i64, to: i64, ch: String }
pub async fn epg(State(app): S, u: User, Query(q): Query<Range>) -> R<Json<Value>> {
    u.live()?;
    let ids: Vec<i64> = q.ch.split(',').filter_map(|s| s.parse().ok()).take(400).collect();
    let mut out: HashMap<i64, Vec<Value>> = ids.iter().map(|i| (*i, vec![])).collect();
    if !ids.is_empty() {
        let list = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let p: Vec<Prog> = sqlx::query_as(&format!("SELECT id, ch, start, stop, title, sub, genre, season, episode, fresh, movie, tag FROM programmes WHERE ch IN ({list}) AND start < ? AND stop > ? ORDER BY ch, start")).bind(q.to.min(q.from.saturating_add(2 * 86400))).bind(q.from).fetch_all(&app.db).await?;
        for x in p { out.entry(x.ch).or_default().push(x.row()); }
    }
    Ok(Json(json!(out)))
}
pub async fn programme(State(app): S, u: User, Path(id): Path<i64>) -> R<Json<Value>> {
    u.live()?;
    type Row = (i64, i64, i64, String, String, String, String, String, Option<i64>, Option<i64>, Option<bool>, bool, String);
    let r: Row = sqlx::query_as("SELECT ch, start, stop, title, sub, descr, genre, icon, season, episode, fresh, movie, date FROM programmes WHERE id = ?").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    Ok(Json(json!({ "id": id, "guide": r.0, "start": r.1, "stop": r.2, "title": r.3, "sub": r.4, "desc": r.5, "genre": r.6, "icon": r.7, "season": r.8, "episode": r.9, "fresh": r.10, "movie": r.11, "date": r.12 })))
}
/// The hue of what is on, for a page that leans towards it: from the library when it is there, else from where artwork is looked up, else from the picture in the guide.
/// It goes by the title, so a show has one colour all day, on every channel.
pub async fn programme_hue(State(app): S, u: User, Path(id): Path<i64>) -> R<Json<Value>> {
    u.live()?;
    let (title, genre, icon, movie, date): (String, String, String, bool, String) = sqlx::query_as("SELECT title, genre, icon, movie, date FROM programmes WHERE id = ?").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    let kind = if movie || genre == "movies" { "movie" } else { "show" };
    let year: Option<i64> = date.get(..4).and_then(|y| y.parse().ok()).filter(|_| kind == "movie");
    let get = async {
        let own: Option<i64> = sqlx::query_scalar("SELECT hue FROM titles WHERE kind = ?1 AND title = ?2 COLLATE NOCASE AND hue IS NOT NULL AND (?3 IS NULL OR year IS NULL OR ABS(year - ?3) < 2) LIMIT 1").bind(kind).bind(&title).bind(year).fetch_optional(&app.db).await?;
        if own.is_some() { return Ok(json!(own)); }
        let found = crate::meta::find(&app, kind, &title, year, None, &[]).await;
        if let Ok(Some(m)) = &found { for p in [&m.backdrop, &m.poster].into_iter().flatten() {
            // A small one is enough for its colour.
            let h = images::passing_hue(&app, &p.replace("/t/p/w1280/", "/t/p/w300/").replace("/t/p/w780/", "/t/p/w342/")).await; if h.is_some() { return Ok(json!(h)); }
        } }
        let h = images::passing_hue(&app, &icon).await; if h.is_some() { return Ok(json!(h)); }
        // When nobody could be asked, the next one to look asks again.
        found.map(|_| Value::Null)
    };
    let hue = app.finds.keep(format!("hue:{kind}:{}:{year:?}", crate::parse::fold(&title)), 86400, get).await.map(|v| (*v).clone()).unwrap_or(Value::Null);
    Ok(Json(json!({ "hue": hue })))
}
/// What is on now on this person's favourites, for the home page.
pub async fn on_now(State(app): S, u: User) -> R<Json<Value>> {
    if u.live().is_err() { return Ok(Json(json!([]))); }
    type Row = (String, i64, String, bool, String, Option<i64>, Option<i64>, Option<i64>, Option<String>, Option<String>, Option<String>);
    let r: Vec<Row> = sqlx::query_as("SELECT c.id, c.num, c.name, c.logo != '', c.genre, p.id, p.start, p.stop, p.title, p.sub, p.genre FROM favorites f JOIN channels c ON c.id = f.channel_id LEFT JOIN programmes p ON p.id = (SELECT id FROM programmes WHERE ch = c.guide AND start <= ?1 AND stop > ?1 ORDER BY start DESC LIMIT 1) WHERE f.user_id = ?2 ORDER BY f.added LIMIT 24").bind(now()).bind(u.id).fetch_all(&app.db).await?;
    Ok(Json(json!(r.into_iter().map(|r| json!({ "id": r.0, "num": r.1, "name": r.2, "logo": r.3, "genre": r.10.filter(|g| !g.is_empty()).unwrap_or(r.4), "programme": r.5.map(|id| json!({ "id": id, "start": r.6, "stop": r.7, "title": r.8, "sub": r.9 })) })).collect::<Vec<_>>())))
}
#[derive(Deserialize)]
pub struct Fav { favorite: bool }
pub async fn set_favorite(State(app): S, u: User, Path(id): Path<String>, Json(b): Json<Fav>) -> R<Json<Value>> {
    if b.favorite { u.live()?; let id = channel(&app, &id).await?.id; sqlx::query("INSERT OR IGNORE INTO favorites VALUES (?,?,?)").bind(u.id).bind(id).bind(now()).execute(&app.db).await?; }
    else { sqlx::query("DELETE FROM favorites WHERE user_id = ? AND channel_id = ?").bind(u.id).bind(id).execute(&app.db).await?; }
    Ok(Json(json!({})))
}
pub async fn logo(State(app): S, u: User, Path(id): Path<String>) -> R<Response> {
    u.live()?;
    let c = channel(&app, &id).await?;
    if !c.logo.starts_with("http") { return Err(E::not_found()); }
    Ok(images::send(images::logo_tile(&app, &c.logo).await?, "image/png"))
}
pub async fn search(app: &App, q: &str) -> R<(Value, Value)> {
    let like = format!("%{}%", q.trim().replace(['%', '_'], " "));
    let c: Vec<(String, i64, String, String, bool)> = sqlx::query_as("SELECT id, num, name, genre, logo != '' FROM channels WHERE name LIKE ?1 OR CAST(num AS TEXT) = ?2 ORDER BY CAST(num AS TEXT) = ?2 DESC, name LIKE ?3 DESC, guide IS NULL, ord LIMIT 24").bind(&like).bind(q.trim()).bind(&like[1..]).fetch_all(&app.db).await?;
    let t = now();
    // Only the next showing of each: SQLite takes the other columns from the row with the smallest start.
    let p: Vec<(i64, i64, i64, String, String, String, String, String, bool)> = sqlx::query_as("SELECT p.id, MIN(p.start), p.stop, p.title, p.sub, p.genre, c.id, c.name, c.logo != '' FROM programmes p JOIN channels c ON c.id = (SELECT id FROM channels WHERE guide = p.ch ORDER BY ord LIMIT 1) WHERE p.title LIKE ?1 AND p.stop > ?2 AND p.start < ?3 GROUP BY p.title, p.sub ORDER BY p.start LIMIT 24").bind(&like).bind(t).bind(t + 7 * 86400).fetch_all(&app.db).await?;
    Ok((json!(c.into_iter().map(|c| json!({ "id": c.0, "num": c.1, "name": c.2, "genre": c.3, "logo": c.4 })).collect::<Vec<_>>()),
        json!(p.into_iter().map(|p| json!({ "id": p.0, "start": p.1, "stop": p.2, "title": p.3, "sub": p.4, "genre": p.5, "channelId": p.6, "channel": p.7, "logo": p.8 })).collect::<Vec<_>>())))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn finds_the_account() {
        let l = |u: &[&str]| u.iter().map(|u| Entry { url: u.to_string(), ..Default::default() }).collect::<Vec<_>>();
        assert_eq!(account(&l(&["http://h:80/live/me/pw/1.ts", "http://h:80/live/me/pw/22.ts"])), Some(("http://h:80", "me", "pw")));
        assert_eq!(account(&l(&["https://h/me/pw/1", "https://h/me/pw/2.m3u8"])), Some(("https://h", "me", "pw")));
        assert_eq!(account(&l(&["http://h/live/me/pw/1.ts", "http://h/live/you/pw/2.ts"])), None);
        assert_eq!(account(&l(&["http://h/stream/abc.ts"])), None); assert_eq!(account(&[]), None);
    }
    #[test] fn playlists() {
        let t = "\u{feff}#EXTM3U x-tvg-url=\"http://g/a.xml,http://g/b.xml.gz\"\n#EXTINF:-1 tvg-id=\"a.us\" tvg-logo=\"http://l\" group-title=\"News, World\",Channel, One HD\n#EXTVLCOPT:http-user-agent=UA 1\nhttp://s/1.ts\n#EXTINF:-1,Two\nhttp://s/2.m3u8|Referer=http://r&User-Agent=x\n#EXTINF:-1,Bad\nfile:///etc/passwd\n";
        let (mut g, mut l) = (vec![], vec![]);
        m3u(t.as_bytes(), &mut g, |e| l.push(e)).unwrap();
        assert_eq!(g, ["http://g/a.xml", "http://g/b.xml.gz"]);
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].name.as_str(), l[0].group.as_str(), l[0].ua.as_str()), ("Channel, One HD", "News, World", "UA 1"));
        assert_eq!((l[1].referer.as_str(), l[1].url.as_str()), ("http://r", "http://s/2.m3u8"));
    }
    #[test] fn guides() {
        assert_eq!(xmltv_time("20261222183000 +0100"), Some(1797960600));
        assert_eq!(xmltv_time("20261222173000"), Some(1797960600));
        let x = r#"<?xml version="1.0"?><tv><channel id="a"><display-name>A &amp; B</display-name></channel><programme start="20261222173000" stop="20261222180000" channel="a"><title lang="en">Tom &amp; Jerry&#39;s</title><desc><![CDATA[x <b> y]]></desc><category>Children</category><icon src="http://i?a=1&amp;b=2"/></programme></tv>"#;
        let mut out = vec![]; xmltv(x.as_bytes(), |e| { out.push(e); true }).unwrap();
        let Xml::Channel { names, .. } = &out[0] else { panic!() }; assert_eq!(names, &["A & B"]);
        let Xml::Show(s) = &out[1] else { panic!() };
        assert_eq!((s.title.as_str(), s.desc.as_str(), s.icon.as_str(), genre(&s.cats.join("|"))), ("Tom & Jerry's", "x <b> y", "http://i?a=1&b=2", "kids"));
    }
    #[test] fn what_the_guide_says() {
        let x = r#"<tv><programme start="20261226163000" channel="a"><title>A</title><episode-num system="onscreen">S05E07</episode-num><episode-num system="dd_progid">EP04251658.0067</episode-num><episode-num system="xmltv_ns">4.6.0/2</episode-num><date>20250208</date><previously-shown start="2025"/><new /></programme>
            <programme start="20261226170000" channel="a"><title>B</title><category>Movie</category><episode-num system="onscreen">E12</episode-num><previously-shown></previously-shown><date>1999</date></programme>
            <programme start="20261226190000" channel="a"><title>C</title><category>Movie</category></programme>
            <programme start="20261226200000" channel="a"><title>D</title><premiere>Season premiere</premiere><live /><new /></programme>
            <programme start="20261226210000" channel="a"><title>E</title><new /><premiere /></programme></tv>"#;
        let mut out = vec![]; xmltv(x.as_bytes(), |e| { if let Xml::Show(s) = e { out.push(s); } true }).unwrap();
        let f = |s: &Show| (s.season, s.episode, s.fresh, s.date.clone(), s.pid.clone(), s.movie());
        assert_eq!(f(&out[0]), (Some(5), Some(7), Some(true), "20250208".into(), "EP04251658.0067".into(), false));
        assert_eq!(f(&out[1]), (None, Some(12), Some(false), "1999".into(), "".into(), true));
        assert_eq!(f(&out[2]), (None, None, None, "".into(), "".into(), true));
        assert_eq!(out.iter().map(|s| (s.fresh, s.tag)).collect::<Vec<_>>(), [(Some(true), 0), (Some(false), 0), (None, 0), (Some(true), 1), (Some(true), 2)]);
        assert_eq!((onscreen("Season 3 Episode 11"), onscreen("Part one")), ((Some(3), Some(11)), (None, None)));
    }
    #[test] fn names() { assert_eq!(norm("US: Comedy Central HD (1080p) [Geo-blocked]"), "comedycentral"); assert_eq!(genre("Science Fiction"), "series"); assert_eq!(genre("Sports, HD"), "sports"); }
    #[test] fn dispatcharr_backups() {
        let v = json!([
            { "name": "TNT", "effective_name": "TNT", "streams": [{ "url": "http://p/1.ts" }, { "url": "http://p/2.ts", "is_stale": true }, { "url": "http://p/3.ts", "is_stale": false }, { "url": null }, { "url": "http://p/1.ts" }] },
            { "name": "Alone", "streams": [{ "url": "http://p/4.ts" }] }, { "name": "Empty", "streams": [] }]);
        let b = alternatives(&v);
        assert_eq!(b.len(), 1); assert_eq!(b[&("http://p/1.ts".to_string(), "TNT".to_string())], ["http://p/3.ts"]);
        assert_eq!(alternatives(&json!({ "results": v })).len(), 1);
        let s = |url: &str| Source { id: 1, kind: "playlist".into(), name: String::new(), url: url.into(), username: None, password: None, shift: 0.0, parent: None, count: 0, error: None, refreshed: None, streams: 0, streams_set: None };
        assert_eq!(dispatcharr(&s("http://h:9191/output/m3u?direct=true&x=1")), Some("http://h:9191"));
        assert_eq!(dispatcharr(&s("http://h:9191/output/m3u/Home?x=1&direct=true")), Some("http://h:9191"));
        assert_eq!(dispatcharr(&s("http://h:9191/output/m3u")), None);
        assert_eq!(dispatcharr(&s("http://h/get.php?type=m3u")), None);
    }
}
