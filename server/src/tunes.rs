//! Music that is not on this server: what is popular, search, and a page for each album and artist.
//! Lidarr knows what everything is called and finds it. Charts, pictures and songs come from Deezer, what somebody
//! ever made from MusicBrainz, and what is new from ListenBrainz. None of those three wants a key.
use std::{collections::{HashMap, HashSet}, sync::{Arc, LazyLock, Mutex}, time::Duration};

use regex::Regex;
use serde_json::{Value, json};

use crate::{app::{App, E, R, now}, arr::{self, Known, Record, Which}, auth::User, discover::{HOUR, ask_arr}, images, listen, meta::{self, s, year}, music::{self, deezer, key}, requests::{self, Req}};

/// An album or an artist out there. `id` is its number at MusicBrainz, or one like dz-123 from Deezer that has not been looked up yet.
#[derive(Clone, Default, Debug)]
pub struct Tune { pub kind: &'static str, pub id: String, pub title: String, /// Whoever the album is by, or the name again
    pub artist: String, pub artist_id: Option<String>, /// album, single, ep, live, compilation or remix
    pub what: String, pub date: Option<String>, pub poster: Option<String>, pub overview: String, pub genres: Vec<String>, /// Empty when nobody said
    pub explicit: Option<bool>, /// How many songs it has. 0 is not known
    pub songs: i64 }

pub fn on(app: &App) -> bool { app.settings().lidarr.on() }
/// Numbers from MusicBrainz look like 48140466-cff6-3222-bd55-63c27e43190d.
pub fn mbid(id: &str) -> bool { id.len() == 36 && id.bytes().enumerate().all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() }) }
fn number(id: &str, before: &str) -> Option<i64> { id.strip_prefix(before)?.parse().ok().filter(|n| *n > 0) }
fn day(v: &Value) -> Option<String> { s(v).and_then(|d| d.get(..10).map(str::to_string)).filter(|d| !d.starts_with("0001") && !d.starts_with("0000")) }
fn passing(u: String) -> String { u + images::PASSING }
/// Covers come far larger than any card.
fn smaller(u: String) -> String { if u.contains("coverartarchive.org/") { u.replace("-1200.jpg", "-500.jpg") } else { u } }

static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*[\(\[]([^\)\]]*)[\)\]]").unwrap());
static EDITION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)deluxe|edition|remaster|expanded|anniversary|bonus|explicit|reissue|soundtrack|\bfeat\b|\bft\b|\bmono\b|\bstereo\b|^\d{4}$|^(?:cd|disc)\s*\d").unwrap());
static ANOTHER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)remix|\blive\b|demo|instrumental|drumless|acoustic|karaoke").unwrap());
/// What all editions of a record have in common. Remixes, or a version sung again years later, are records of their own.
pub fn name(title: &str) -> String {
    let t = BRACKETS.replace_all(title, |c: &regex::Captures| if EDITION.is_match(&c[1]) && !ANOTHER.is_match(&c[1]) { String::new() } else { format!(" {}", &c[1]) }); let k = key(t.trim_end_matches(" - Single").trim_end_matches(" - EP")); if k.is_empty() { key(title) } else { k }
}

/// What kind of record it is. Nothing for interviews, demos and the like, which nobody asks for.
fn what(first: &str, more: &[String]) -> Option<&'static str> {
    let has = |n: &str| more.iter().any(|m| m.eq_ignore_ascii_case(n));
    if ["Interview", "Audiobook", "Spokenword", "Audio drama", "Demo", "Field recording"].iter().any(|n| has(n)) { return None; }
    if has("Live") { return Some("live"); } if has("Compilation") { return Some("compilation"); } if has("Remix") || has("DJ-mix") { return Some("remix"); }
    match &*first.to_lowercase() { "album" => Some("album"), "ep" => Some("ep"), "single" => Some("single"), _ => None }
}
fn strings(v: &Value) -> Vec<String> { v.as_array().into_iter().flatten().filter_map(s).collect() }
fn from_lidarr(v: &Value) -> Option<Tune> {
    let art = |of: &Value, kinds: &[&str]| kinds.iter().find_map(|k| of["images"].as_array()?.iter().find(|i| i["coverType"] == *k).and_then(|i| s(&i["remoteUrl"]))).map(|u| passing(smaller(u)));
    if let Some(id) = s(&v["foreignAlbumId"]) {
        // The number of songs most editions have.
        let mut n: HashMap<i64, i64> = HashMap::new(); for r in v["releases"].as_array().into_iter().flatten() { if let Some(c) = r["trackCount"].as_i64().filter(|c| *c > 0) { *n.entry(c).or_default() += 1; } }
        let artist = &v["artist"];
        return Some(Tune { kind: "album", id, title: s(&v["title"])?, artist: s(&artist["artistName"])?, artist_id: s(&artist["foreignArtistId"]), what: what(v["albumType"].as_str().unwrap_or(""), &strings(&v["secondaryTypes"])).unwrap_or("album").into(), date: day(&v["releaseDate"]),
            poster: art(v, &["cover"]), overview: s(&v["overview"]).unwrap_or_default(), genres: strings(&v["genres"]).into_iter().take(4).collect(), explicit: None, songs: n.into_iter().max_by_key(|(c, k)| (*k, -*c)).map_or(0, |x| x.0) });
    }
    let name = s(&v["artistName"])?;
    Some(Tune { kind: "artist", id: s(&v["foreignArtistId"])?, title: name.clone(), artist: name, poster: art(v, &["poster", "fanart"]), overview: s(&v["overview"]).unwrap_or_default(), genres: strings(&v["genres"]).into_iter().take(4).collect(), ..Default::default() })
}
/// An album or artist as Deezer lists it. On an artist's own list the name is left out.
fn from_deezer(v: &Value, by: Option<&str>) -> Option<Tune> {
    let id = format!("dz-{}", v["id"].as_i64()?); let art = |k: &str, none: &str| s(&v[k]).filter(|u| !u.contains(none)).map(passing);
    if let Some(name) = s(&v["name"]) { return Some(Tune { kind: "artist", id, title: name.clone(), artist: name, poster: art("picture_big", "/artist//"), ..Default::default() }); }
    Some(Tune { kind: "album", id, title: s(&v["title"])?, artist: s(&v["artist"]["name"]).or(by.map(Into::into))?, artist_id: v["artist"]["id"].as_i64().map(|i| format!("dz-{i}")), what: match v["record_type"].as_str() { Some(k @ ("single" | "ep")) => k, Some("compile") => "compilation", _ => "album" }.into(), date: day(&v["release_date"]),
        poster: art("cover_big", "/cover//"), explicit: v["explicit_lyrics"].as_bool(), songs: v["nb_tracks"].as_i64().unwrap_or(0), ..Default::default() })
}
/// Somebody by name, as Deezer knows them.
async fn who(app: &App, name: &str) -> anyhow::Result<Option<Value>> { let v = app.finds.keep(format!("who{}", key(name)), 24 * HOUR, async { Ok(music::on_deezer(app, name).await?.unwrap_or_default()) }).await?; Ok(Some((*v).clone()).filter(|v| v["id"].is_i64())) }
async fn ask_deezer(app: &App, path: &str, q: &[(&str, &str)], ttl: i64) -> anyhow::Result<Arc<Value>> { app.finds.keep(format!("deezer{path}{q:?}"), ttl, deezer(app, path, q)).await }
fn all_of(v: &Value, by: Option<&str>) -> Vec<Tune> {
    let mut all: Vec<Tune> = v["data"].as_array().into_iter().flatten().filter_map(|x| from_deezer(x, by)).collect();
    // Of some there is a tidied edition next to the real one, and which of the two Lidarr finds is not known.
    let rude: HashSet<(String, String)> = all.iter().filter(|t| t.explicit == Some(true)).map(|t| (key(&t.artist), name(&t.title))).collect();
    if !rude.is_empty() { for t in &mut all { if rude.contains(&(key(&t.artist), name(&t.title))) { t.explicit = Some(true); } } }
    all
}

/* ---------- What is here, and what is on its way ---------- */

struct Held { id: i64, title: String, kind: String, songs: i64, ok: bool }
/// The music on this server, for telling what is not.
#[derive(Default)]
pub struct Rack { albums: HashMap<String, Vec<Held>>, artists: HashMap<String, (i64, bool)>, by_mbid: HashMap<String, (i64, bool)> }
impl Rack {
    pub async fn load(app: &App, u: Option<&User>) -> anyhow::Result<Self> {
        let (a, b) = u.map(|u| (listen::sees_album(u), listen::sees_artist(u))).unwrap_or(("1".into(), "1".into())); let mut r = Rack::default();
        for (id, title, by, kind, songs, ok) in sqlx::query_as::<_, (i64, String, String, String, i64, bool)>(&format!("SELECT a.id, a.title, m.name, a.kind, (SELECT COUNT(*) FROM tracks k WHERE k.album_id = a.id), ({a}) FROM albums a JOIN music_artists m ON m.id = a.artist_id")).fetch_all(&app.db).await? {
            r.albums.entry(key(&by)).or_default().push(Held { id, title: name(&title), kind, songs, ok });
        }
        for (id, name, mb, ok) in sqlx::query_as::<_, (i64, String, Option<String>, bool)>(&format!("SELECT m.id, m.name, m.mbid, ({b}) FROM music_artists m")).fetch_all(&app.db).await? {
            for (map, k) in [(&mut r.artists, Some(key(&name))), (&mut r.by_mbid, mb.filter(|m| !m.is_empty()))] { if let Some(k) = k { let e = map.entry(k).or_insert((id, ok)); if ok && !e.1 { *e = (id, ok); } } }
        }
        Ok(r)
    }
    /// An album here: its number, how many songs of it there are, and whether this person may open it. A single is not the album with the same name.
    fn album(&self, artist: &str, title: &str, what: &str) -> Option<(i64, i64, bool)> {
        let (t, one) = (name(title), |k: &str| k == "single"); let v: Vec<&Held> = self.albums.get(&key(artist))?.iter().filter(|h| h.title == t && (what.is_empty() || h.kind.is_empty() || one(&h.kind) == one(what))).collect();
        v.iter().max_by_key(|h| (h.ok, h.songs)).map(|h| (h.id, h.songs, h.ok))
    }
    /// The same for something that was asked for, where the file may call it a little differently.
    pub fn arrived(&self, artist: &str, title: &str) -> Option<(i64, i64, bool)> {
        self.album(artist, title, "").or_else(|| {
            let t = name(title); let near = |a: &str, b: &str| a.chars().count() > 4 && b.strip_prefix(a).is_some_and(|r| r.starts_with(' '));
            self.albums.get(&key(artist))?.iter().filter(|h| near(&h.title, &t) || near(&t, &h.title)).max_by_key(|h| (h.ok, h.songs)).map(|h| (h.id, h.songs, h.ok))
        })
    }
    pub fn artist(&self, name: &str, mb: Option<&str>) -> Option<(i64, bool)> { mb.and_then(|m| self.by_mbid.get(m)).or_else(|| self.artists.get(&key(name))).copied() }
}
/// What is needed to say of anything whether it is here, asked for, or on its way. `more` is what Lidarr has by an artist, when that was looked up.
pub struct Air { pub rack: Rack, asked: Vec<Req>, known: Arc<Known>, pub more: HashMap<String, Record> }
impl Air {
    pub async fn load(app: &App, u: &User) -> anyhow::Result<Self> { Ok(Air { rack: Rack::load(app, Some(u)).await?, asked: requests::open(app).await?.into_iter().filter(|r| r.music()).collect(), known: app.arr.known(), more: HashMap::new() }) }
    pub fn mine(&self, t: &Tune) -> Vec<&Req> { self.asked.iter().filter(|r| if t.kind == "artist" { r.kind == "artist" && (r.mbid.as_deref() == Some(&*t.id) || key(&r.title) == key(&t.title)) } else { r.has(&t.id, &t.artist, &t.title) }).collect() }
    pub fn state(&self, t: &Tune) -> &'static str {
        let mine = self.mine(t); let going = mine.iter().any(|r| r.state == "approved");
        if t.kind == "artist" { return if self.rack.artist(&t.title, Some(&t.id)).is_some() { "here" } else if going { "coming" } else if !mine.is_empty() { "waiting" } else { "" }; }
        let here = self.rack.album(&t.artist, &t.title, &t.what); let rec = self.known.albums.get(&t.id).or(self.more.get(&t.id));
        // Some songs of it do not make it the album.
        let part = here.is_some_and(|h| t.songs > 0 && h.1 < t.songs) && !rec.is_some_and(Record::whole);
        if here.is_some() && !part { "here" } else if going || rec.is_some_and(|r| r.monitored || r.whole()) { "coming" } else if !mine.is_empty() { "waiting" } else if part { "partly" } else { "" }
    }
    /// The same shape as a movie or show in Discover, with what only music has.
    pub fn json(&self, t: &Tune) -> Value {
        let here = if t.kind == "artist" { self.rack.artist(&t.title, Some(&t.id)) } else { self.rack.album(&t.artist, &t.title, &t.what).map(|h| (h.0, h.2)) };
        json!({ "kind": t.kind, "id": t.id, "title": t.title, "artist": t.artist, "artistId": t.artist_id, "what": t.what, "year": t.date.as_ref().and_then(|d| year(&json!(d))), "date": t.date, "overview": t.overview, "poster": t.poster, "backdrop": null, "rating": null, "genres": t.genres, "explicit": t.explicit == Some(true),
            "titleId": null, "musicId": here.filter(|h| h.1).map(|h| h.0), "state": self.state(t), "progress": self.mine(t).iter().find(|r| r.state == "approved").and_then(|r| r.progress) })
    }
    fn away(&self, all: &[Tune]) -> Vec<Value> { all.iter().map(|t| self.json(t)).filter(|v| v["state"] != "here").collect() }
}
/// Albums with strong words stay away from those who may not hear them, and so do albums nobody knows that of.
fn suits(u: &User, t: &Tune) -> bool { t.kind == "artist" || !listen::clean(u) || t.explicit == Some(false) }

/* ---------- Rows ---------- */

pub const GENRES: &[(i64, &str)] = &[(132, "Pop"), (116, "Hip hop"), (152, "Rock"), (85, "Alternative"), (165, "R&B"), (113, "Dance"), (106, "Electronic"), (84, "Country"), (464, "Metal"), (169, "Soul & funk"), (197, "Latin"), (129, "Jazz"), (466, "Folk"), (144, "Reggae"), (153, "Blues"), (98, "Classical"), (173, "Soundtracks")];
const PAGE: usize = 24;
/// Which rows there are for somebody. What they play decides some of them.
pub async fn rows(app: &App, u: &User) -> anyhow::Result<Vec<String>> {
    let sees = listen::sees_artist(u);
    let fans: Vec<i64> = sqlx::query_scalar(&format!("SELECT m.id FROM music_artists m JOIN albums a ON a.artist_id = m.id JOIN tracks k ON k.album_id = a.id JOIN spins s ON s.track_id = k.id WHERE s.user_id = ? AND s.at > ? AND m.name != ? AND {sees} GROUP BY m.id ORDER BY COUNT(*) DESC LIMIT 2")).bind(u.id).bind(now() - 180 * 86400).bind(music::VARIOUS).fetch_all(&app.db).await?;
    let mut v = vec!["music:top".to_string()]; if !listen::clean(u) { v.push("music:fresh".into()); }
    let mut like = fans.iter().map(|i| format!("music:like:{i}")); v.extend(like.next()); v.push("music:artists".into()); v.extend(like.next());
    for g in [152, 116, 84] { v.push(format!("music:genre:{g}")); }
    Ok(v)
}
/// What is behind a row: its name, a page of it, and how many pages there are.
pub async fn row(app: &Arc<App>, u: &User, id: &str, page: i64, air: &Air) -> anyhow::Result<Option<(String, Vec<Value>, i64)>> {
    let p: Vec<&str> = id.split(':').collect(); let chart = async |g: i64, of: &str| anyhow::Ok(all_of(&*ask_deezer(app, &format!("/chart/{g}/{of}"), &[("limit", "100")], 6 * HOUR).await?, None));
    let (title, all) = match p[..] {
        ["music", "top"] => ("Popular albums".to_string(), chart(0, "albums").await?), ["music", "artists"] => ("Popular artists".into(), chart(0, "artists").await?),
        ["music", "fresh"] => ("New from your artists".into(), fresh(app, u, &air.rack).await?),
        ["music", "genre", g] => { let Some((g, name)) = g.parse::<i64>().ok().and_then(|g| GENRES.iter().find(|x| x.0 == g)) else { return Ok(None) }; (format!("Popular in {}", if *g == 165 { "R&B".into() } else { name.to_lowercase() }), chart(*g, "albums").await?) }
        ["music", "like", n] => {
            let Some((name, _)) = listen::name_of(app, u, n.parse().unwrap_or(0)).await? else { return Ok(None) };
            let Some(a) = who(app, &name).await? else { return Ok(Some((format!("If you like {name}"), vec![], 1))) };
            (format!("If you like {name}"), all_of(&*ask_deezer(app, &format!("/artist/{}/related", a["id"]), &[("limit", "40")], 24 * HOUR).await?, None))
        }
        _ => return Ok(None),
    };
    let mut seen = HashSet::new(); let all: Vec<Tune> = all.into_iter().filter(|t| suits(u, t) && seen.insert((key(&t.artist), name(&t.title)))).collect();
    let v = air.away(&all); let pages = v.len().div_ceil(PAGE).max(1); let at = (page.max(1) as usize - 1) * PAGE;
    Ok(Some((title, v.into_iter().skip(at).take(PAGE).collect(), pages as i64)))
}

/// What came out lately, everywhere, and who it is by.
#[derive(Default)]
pub struct Fresh(Mutex<(i64, bool, Arc<Vec<(Tune, Vec<String>)>>)>);
/// New albums by artists that are here. The list is of the whole world and takes a while, so it is fetched on the side: the first time nothing is shown yet.
async fn fresh(app: &Arc<App>, u: &User, rack: &Rack) -> anyhow::Result<Vec<Tune>> {
    if rack.artists.is_empty() { return Ok(vec![]); }
    let (all, old) = { let mut f = app.finds.fresh.0.lock().unwrap(); let old = f.0 < now() && !f.1; if old { f.1 = true; } (f.2.clone(), old) };
    if old {
        let app = app.clone();
        tokio::spawn(async move {
            let got = read_fresh(&app).await; if let Err(e) = &got { tracing::warn!("discover: new albums: {e:#}"); }
            let mut f = app.finds.fresh.0.lock().unwrap(); f.1 = false; f.0 = now() + if got.is_ok() { 12 * HOUR } else { HOUR / 2 }; if let Ok(v) = got { f.2 = Arc::new(v); }
        });
    }
    let mine = |t: &Tune, ids: &[String]| t.artist != music::VARIOUS && (rack.artists.get(&key(&t.artist)).is_some_and(|a| a.1 || u.admin) || ids.iter().any(|i| rack.by_mbid.get(i).is_some_and(|a| a.1 || u.admin)));
    let mut v: Vec<Tune> = all.iter().filter(|(t, ids)| mine(t, ids)).map(|x| x.0.clone()).collect(); v.sort_by(|a, b| b.date.cmp(&a.date)); v.truncate(60); Ok(v)
}
async fn read_fresh(app: &App) -> anyhow::Result<Vec<(Tune, Vec<String>)>> {
    let base = std::env::var("MAKO_LISTENBRAINZ_URL").unwrap_or_else(|_| "https://api.listenbrainz.org/1".into());
    let v: Value = app.http.get(format!("{base}/explore/fresh-releases/")).query(&[("days", "45"), ("past", "true"), ("future", "true")]).timeout(Duration::from_secs(90)).send().await?.error_for_status()?.json().await?;
    Ok(v["payload"]["releases"].as_array().into_iter().flatten().filter_map(new_release).collect())
}
fn new_release(r: &Value) -> Option<(Tune, Vec<String>)> {
    let kind = what(r["release_group_primary_type"].as_str()?, &s(&r["release_group_secondary_type"]).into_iter().collect::<Vec<_>>()).filter(|k| *k != "single")?;
    let poster = match (r["caa_release_mbid"].as_str(), r["caa_id"].as_i64()) { (Some(m), Some(i)) => Some(passing(format!("https://coverartarchive.org/release/{m}/{i}-500.jpg"))), _ => None };
    let ids = strings(&r["artist_mbids"]);
    Some((Tune { kind: "album", id: s(&r["release_group_mbid"]).filter(|i| mbid(i))?, title: s(&r["release_name"])?, artist: s(&r["artist_credit_name"])?, artist_id: ids.first().cloned(), what: kind.into(), date: day(&r["release_date"]), poster, ..Default::default() }, ids))
}

/* ---------- Search ---------- */

/// Whether somebody who typed `q` may well mean this name. Half of a name counts, and so does a name with more after it.
fn alike(title: &str, q: &str) -> bool { let (t, q) = (key(title), key(q)); !t.is_empty() && !q.is_empty() && (t.contains(&q) || q.contains(&t)) }
/// Whether it is exactly what was typed.
pub fn exactly(v: &Value, q: &str) -> bool { v["title"].as_str().is_some_and(|t| key(t) == key(q)) }

pub async fn search(app: &App, u: &User, q: &str, air: &Air) -> Vec<Value> {
    let (people, records) = ([("q", q), ("limit", "8")], [("q", q), ("limit", "40")]);
    let (a, b) = tokio::join!(ask_deezer(app, "/search/artist", &people, HOUR), ask_deezer(app, "/search/album", &records, HOUR));
    let mut all: Vec<Tune> = match (&a, &b) {
        (Ok(a), Ok(b)) => {
            // Deezer also names artists who merely sound alike. They come last.
            let (meant, others): (Vec<_>, Vec<_>) = all_of(a, None).into_iter().partition(|t| alike(&t.title, q));
            meant.into_iter().take(4).chain(all_of(b, None).into_iter().take(16)).chain(others.into_iter().take(4)).collect()
        }
        // Lidarr can search as well, though not as well.
        _ => { let c = Which::Lidarr; match ask_arr(app, c, "/search", &[("term", q)], HOUR).await { Ok(v) => v.as_array().into_iter().flatten().filter_map(|x| from_lidarr(if x["artist"].is_object() { &x["artist"] } else { &x["album"] })).collect(), Err(e) => { tracing::warn!("discover: {e}"); vec![] } } }
    };
    let mut seen = HashSet::new(); all.retain(|t| suits(u, t) && seen.insert((t.kind, key(&t.artist), name(&t.title), t.what == "single"))); all.truncate(24);
    all.iter().map(|t| air.json(t)).collect()
}

/* ---------- One of them ---------- */

fn gone(e: anyhow::Error) -> E { if e.to_string() == "not found" { E::not_found() } else { E::bad(format!("That could not be loaded: {}.", e.to_string().trim_end_matches('.'))) } }
async fn look_up(app: &App, of: &str, term: &str) -> anyhow::Result<Arc<Value>> { ask_arr(app, Which::Lidarr, &format!("/{of}/lookup"), &[("term", term)], 12 * HOUR).await }
async fn by_id(app: &App, of: &str, id: &str) -> R<Tune> { look_up(app, of, &format!("lidarr:{id}")).await.map_err(gone)?.as_array().and_then(|a| a.first()).and_then(from_lidarr).ok_or_else(E::not_found) }
/// Who somebody is that is only known by name.
async fn by_name(app: &App, name: &str) -> anyhow::Result<Option<Tune>> { Ok(look_up(app, "artist", name).await?.as_array().into_iter().flatten().filter_map(from_lidarr).find(|t| t.kind == "artist" && key(&t.title) == key(name))) }

/// Everything MusicBrainz lists by an artist, the newest first. Bootlegs and samplers are left out.
async fn discography(app: &App, id: &str, name: &str) -> anyhow::Result<Vec<Tune>> {
    let get = async {
        let mut all: Vec<Value> = vec![]; let url = format!("{}/release-group", music::musicbrainz());
        for page in 0..4 {
            // It wants to be asked no more than once a second.
            if page > 0 { tokio::time::sleep(Duration::from_millis(1100)).await; }
            let (at, mut tries) = ((page * 100).to_string(), 0u64);
            let v = loop { match meta::get(app, &url, None, &[("artist", id), ("type", "album|ep|single"), ("release-group-status", "website-default"), ("limit", "100"), ("offset", &at), ("fmt", "json")]).await { Err(_) if tries < 6 => { tries += 1; tokio::time::sleep(Duration::from_millis(900 + 300 * tries)).await; } x => break x? } };
            let got = v["release-groups"].as_array().cloned().unwrap_or_default(); all.extend(got); if all.len() as i64 >= v["release-group-count"].as_i64().unwrap_or(0) { break; }
        }
        Ok(Value::Array(all))
    };
    let v = app.finds.keep(format!("made{id}"), 24 * HOUR, get).await?;
    let mut all: Vec<Tune> = v.as_array().into_iter().flatten().filter_map(|g| {
        let id = s(&g["id"])?; let d = s(&g["first-release-date"]);
        Some(Tune { kind: "album", title: s(&g["title"])?, artist: name.into(), what: what(g["primary-type"].as_str().unwrap_or(""), &strings(&g["secondary-types"]))?.into(), date: d, poster: Some(passing(format!("https://coverartarchive.org/release-group/{id}/front-250"))), id, ..Default::default() })
    }).collect();
    all.sort_by(|a, b| b.date.cmp(&a.date)); Ok(all)
}
/// Which songs an album has. Deezer's own number when that is known, else by name.
async fn songs(app: &App, n: Option<i64>, t: &Tune) -> anyhow::Result<Arc<Value>> {
    match n { Some(n) => ask_deezer(app, &format!("/album/{n}"), &[], 24 * HOUR).await, None => app.finds.keep(format!("songs{}", t.id), 24 * HOUR, music::look_up_album(app, &t.title, &t.artist, t.songs)).await }
}
/// The album behind a reference, and what Deezer has about it.
pub async fn album(app: &App, u: &User, id: &str) -> R<(Tune, Arc<Value>)> {
    let (mut t, d) = if let Some(n) = number(id, "dz-") {
        let d = songs(app, Some(n), &Tune::default()).await.map_err(gone)?; let x = from_deezer(&d, None).ok_or_else(E::not_found)?;
        let bare = music::bare(&x.title); let fits = |t: &Tune| t.kind == "album" && name(&t.title) == name(&x.title) && key(&t.artist) == key(&x.artist); let far = |t: &Tune| ((t.what == "single") != (x.what == "single"), t.what != x.what);
        let v = look_up(app, "album", &format!("{} {bare}", x.artist)).await.map_err(gone)?;
        let mut hit = v.as_array().into_iter().flatten().filter_map(from_lidarr).filter(fits).min_by_key(far);
        // Searching finds it less surely than going through everything by the artist.
        if hit.as_ref().is_none_or(|h| far(h).0) && let Ok(Some(a)) = by_name(app, &x.artist).await && let Ok(all) = discography(app, &a.id, &a.title).await
            && let Some(g) = all.into_iter().filter(fits).min_by_key(far) { if let Ok(t) = by_id(app, "album", &g.id).await { hit = Some(t); } }
        (hit.ok_or_else(|| E::bad(format!("Lidarr does not know {} by {}, so it cannot be requested.", x.title, x.artist)))?, d)
    } else if mbid(id) { let t = by_id(app, "album", id).await?; let d = songs(app, None, &t).await.unwrap_or_default(); (t, d) } else { return Err(E::not_found()) };
    if let Some(x) = from_deezer(&d, None) { t.explicit = x.explicit; t.poster = x.poster.or(t.poster); if t.songs == 0 { t.songs = x.songs; } }
    if listen::clean(u) && number(id, "dz-").is_some() && t.explicit == Some(false) && let Ok(x) = songs(app, None, &t).await && x["explicit_lyrics"] == true { t.explicit = Some(true); }
    if !suits(u, &t) { return Err(E::denied("This is not available for your account.")); }
    Ok((t, d))
}
/// Somebody, everything they made that this person may hear, and others like them. `sold` is what Deezer has of it.
pub struct Maker { pub artist: Tune, pub made: Vec<Tune>, sold: Vec<Tune>, like: Vec<Tune> }
impl Maker {
    /// The albums of a request. One that was listed by Deezer's number is found by its name.
    pub fn chosen(&self, ids: &[String]) -> HashSet<&str> {
        let same = |a: &Tune, b: &Tune| name(&a.title) == name(&b.title) && (a.what == "single") == (b.what == "single");
        ids.iter().filter_map(|i| self.made.iter().find(|t| t.id == *i).or_else(|| { let s = self.sold.iter().find(|t| t.id == *i)?; self.made.iter().filter(|t| same(t, s)).min_by_key(|t| t.what != s.what) })).map(|t| &*t.id).collect()
    }
}
/// The artist behind a reference. MusicBrainz is often busy. Somebody who is only looking gets Deezer's list after a few seconds, and the real one the next time.
pub async fn artist(app: &Arc<App>, u: &User, id: &str, patient: bool) -> R<Maker> {
    let unknown = |n: &str| E::bad(format!("Lidarr does not know {n}."));
    let (mut a, d) = if let Some(n) = number(id, "dz-") {
        let d = ask_deezer(app, &format!("/artist/{n}"), &[], 24 * HOUR).await.map_err(gone)?; let name = s(&d["name"]).ok_or_else(E::not_found)?;
        (by_name(app, &name).await.map_err(gone)?.ok_or_else(|| unknown(&name))?, Some((*d).clone()))
    } else {
        let a = if let Some(n) = number(id, "mako-") {
            let (name, mb) = listen::name_of(app, u, n).await?.ok_or_else(E::not_found)?;
            match mb.filter(|m| mbid(m)) { Some(m) => by_id(app, "artist", &m).await?, None => by_name(app, &name).await.map_err(gone)?.ok_or_else(|| unknown(&name))? }
        } else if mbid(id) { by_id(app, "artist", id).await? } else { return Err(E::not_found()) };
        let d = who(app, &a.title).await.unwrap_or_default(); (a, d)
    };
    let there = async { match &d { Some(d) => { let n = &d["id"]; let (x, y) = (format!("/artist/{n}/albums"), format!("/artist/{n}/related")); let (x, y) = tokio::join!(ask_deezer(app, &x, &[("limit", "200")], 24 * HOUR), ask_deezer(app, &y, &[("limit", "24")], 24 * HOUR)); (x.map(|v| all_of(&v, Some(&a.title))).unwrap_or_default(), y.map(|v| all_of(&v, None)).unwrap_or_default()) } None => (vec![], vec![]) } };
    let all = { let (app, id, name) = (app.clone(), a.id.clone(), a.title.clone()); tokio::spawn(async move { discography(&app, &id, &name).await }) };
    let made = async { if patient { all.await.unwrap_or_else(|e| Err(e.into())) } else { match tokio::time::timeout(Duration::from_millis(3500), all).await { Ok(x) => x.unwrap_or_else(|e| Err(e.into())), Err(_) => Ok(vec![]) } } };
    let (made, (sold, like)) = tokio::join!(made, there);
    let mut made = match made { Ok(m) if !m.is_empty() => m, Err(_) if patient => return Err(E::bad("MusicBrainz, which knows every album, is too busy right now. Try again in a minute.")), Err(e) if sold.is_empty() => return Err(gone(e)), Err(e) => { tracing::warn!("discover: musicbrainz: {e:#}"); sold.clone() } Ok(_) => sold.clone() };
    // Deezer's covers are there at once, and it knows about strong words.
    let mut by: HashMap<(String, bool), &Tune> = HashMap::new(); for t in &sold { let e = by.entry((name(&t.title), t.what == "single")).or_insert(t); if key(&t.title) == name(&t.title) && key(&e.title) != name(&e.title) { *e = t; } }
    for t in &mut made { t.artist_id = Some(a.id.clone()); if let Some(x) = by.get(&(name(&t.title), t.what == "single")).or_else(|| by.get(&(name(&t.title), t.what != "single"))) { t.explicit = x.explicit; if x.poster.is_some() { t.poster = x.poster.clone(); } } }
    if let Some(p) = d.as_ref().and_then(|d| from_deezer(d, None)).and_then(|t| t.poster) { a.poster = Some(p); }
    made.retain(|t| suits(u, t)); Ok(Maker { artist: a, made, sold, like })
}
/// What Lidarr has by an artist. Without an answer nothing is said about it.
pub async fn in_lidarr(app: &App, artist: &str) -> HashMap<String, Record> { let c = Which::Lidarr.conf(app); arr::records(app, &c, artist).await.ok().flatten().map(|x| x.1.into_iter().map(|r| (r.foreign_album_id.clone(), r)).collect()).unwrap_or_default() }

/// The page of one album or artist, in the same shape as that of a movie.
pub async fn about(app: &Arc<App>, u: &User, kind: &str, id: &str) -> R<Value> {
    let mut air = Air::load(app, u).await?; let mut v;
    if kind == "artist" {
        let Maker { artist: a, made, like, .. } = artist(app, u, id, false).await?; air.more = in_lidarr(app, &a.id).await;
        v = air.json(&a); v["albums"] = json!(made.iter().map(|t| air.json(t)).collect::<Vec<_>>()); v["similar"] = json!(air.away(&like)); v["requests"] = said(&air, &a, u);
    } else {
        let (t, d) = album(app, u, id).await?;
        let c = Which::Lidarr.conf(app); let (rec, others) = tokio::join!(arr::record(app, &c, &t.id), async {
            // From Deezer, because asking MusicBrainz for all of them takes seconds.
            let Some(n) = d["artist"]["id"].as_i64().filter(|_| t.artist != music::VARIOUS) else { return vec![] };
            ask_deezer(app, &format!("/artist/{n}/albums"), &[("limit", "200")], 24 * HOUR).await.map(|v| all_of(&v, Some(&t.artist))).unwrap_or_default()
        });
        if let Ok(Some(r)) = rec { air.more.insert(t.id.clone(), r); }
        v = air.json(&t); let list: Vec<Value> = d["tracks"]["data"].as_array().into_iter().flatten().map(|x| json!({ "title": x["title"], "artist": s(&x["artist"]["name"]).map(|n| if key(&n) == key(&t.artist) { t.artist.clone() } else { n }), "duration": x["duration"], "explicit": x["explicit_lyrics"] == true })).filter(|x| !listen::clean(u) || x["explicit"] == false).collect();
        v["duration"] = json!(d["tracks"]["data"].as_array().into_iter().flatten().filter_map(|x| x["duration"].as_i64()).sum::<i64>()); v["songs"] = json!(if list.is_empty() { t.songs } else { list.len() as i64 }); v["tracks"] = json!(list); v["network"] = json!(s(&d["label"]));
        let mut seen = HashSet::new(); v["have"] = json!(air.rack.album(&t.artist, &t.title, &t.what).map_or(0, |h| h.1)); if t.genres.is_empty() { v["genres"] = json!(d["genres"]["data"].as_array().into_iter().flatten().filter_map(|g| s(&g["name"])).take(3).collect::<Vec<_>>()); }
        v["similar"] = json!(others.iter().filter(|x| suits(u, x) && matches!(&*x.what, "album" | "ep") && name(&x.title) != name(&t.title) && seen.insert(name(&x.title))).take(24).map(|x| air.json(x)).collect::<Vec<_>>()); v["requests"] = said(&air, &t, u);
    }
    // What a page for a movie has and this one does not.
    for (k, x) in [("tagline", json!("")), ("runtime", Value::Null), ("certificate", Value::Null), ("people", json!([])), ("logo", Value::Null), ("trailer", Value::Null), ("seasons", json!([]))] { v[k] = x; }
    if v["network"].is_null() { v["network"] = Value::Null; }
    v["hue"] = json!(match v["poster"].as_str() { Some(p) => images::hue(app, p).await, None => None });
    v["may"] = requests::asks(app, u)["music"].clone();
    Ok(v)
}
fn said(air: &Air, t: &Tune, u: &User) -> Value { json!(air.mine(t).iter().map(|r| r.json(u, None)).collect::<Vec<_>>()) }

#[cfg(test)]
mod tests {
    use super::*;
    fn rack() -> Rack {
        let h = |id, title: &str, kind: &str, songs| Held { id, title: name(title), kind: kind.into(), songs, ok: true };
        Rack { albums: HashMap::from([(key("Daft Punk"), vec![h(1, "Discovery", "album", 14), h(2, "Homework (Deluxe Edition)", "album", 3), h(3, "One More Time", "single", 1), h(4, "Alive 2007 Encore", "live", 13)])]), artists: HashMap::from([(key("Daft Punk"), (9, true))]), by_mbid: HashMap::from([("mb".into(), (9, true))]) }
    }
    fn tune(title: &str, what: &str, songs: i64) -> Tune { Tune { kind: "album", id: "x".into(), title: title.into(), artist: "Daft Punk".into(), what: what.into(), songs, ..Default::default() } }
    #[test] fn numbers() {
        assert!(mbid("48140466-cff6-3222-bd55-63c27e43190d")); for x in ["48140466cff6-3222-bd55-63c27e43190d-", "dz-5", "", "48140466-cff6-3222-bd55-63c27e43190g"] { assert!(!mbid(x), "{x}"); }
        assert_eq!(number("dz-5", "dz-"), Some(5)); assert_eq!(number("dz-0", "dz-"), None); assert_eq!(number("dz-../a", "dz-"), None); assert_eq!(number("5", "dz-"), None);
    }
    #[test] fn editions() {
        for (a, b) in [("Goin' 50 (Deluxe Edition)", "Goin' 50"), ("TRON: Legacy (Original Motion Picture Soundtrack)", "TRON: Legacy"), ("Rumours [2004 Remaster]", "Rumours"), ("Discovery (2001)", "Discovery"), ("X - Single", "X")] { assert_eq!(name(a), name(b), "{a}"); }
        for (a, b) in [("Homework (Remixes)", "Homework"), ("Fearless (Taylor's Version)", "Fearless"), ("The Dark Side of the Moon (demos)", "The Dark Side of the Moon"), ("Random Access Memories (drumless edition)", "Random Access Memories")] { assert_ne!(name(a), name(b), "{a}"); }
        assert_eq!(name("(What's the Story) Morning Glory?"), key("What's the Story Morning Glory")); assert!(!name("( )").is_empty());
    }
    #[test] fn choosing() {
        let t = |id: &str, title: &str, what: &str| Tune { id: id.into(), ..tune(title, what, 0) };
        let m = Maker { artist: Tune::default(), made: vec![t("a", "Get Lucky", "single"), t("b", "Discovery", "album")], sold: vec![t("dz-1", "Discovery (Deluxe Edition)", "album"), t("dz-2", "Get Lucky", "single"), t("dz-3", "Else", "album")], like: vec![] };
        let c = |v: &[&str]| { let mut x: Vec<_> = m.chosen(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>()).into_iter().collect(); x.sort(); x.join("") };
        assert_eq!(c(&["b"]), "b"); assert_eq!(c(&["dz-1", "dz-2", "dz-3"]), "ab"); assert_eq!(c(&["zzz"]), "");
    }
    #[test] fn kinds() {
        let m = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(what("Album", &[]), Some("album")); assert_eq!(what("Album", &m(&["Soundtrack"])), Some("album")); assert_eq!(what("Album", &m(&["Compilation", "Live"])), Some("live")); assert_eq!(what("Single", &m(&["Remix"])), Some("remix")); assert_eq!(what("Album", &m(&["Interview"])), None); assert_eq!(what("", &[]), None);
    }
    #[test] fn states() {
        let mut a = Air { rack: rack(), asked: vec![], known: Default::default(), more: HashMap::new() };
        assert_eq!(a.state(&tune("Discovery", "album", 14)), "here"); assert_eq!(a.state(&tune("Homework", "album", 16)), "partly"); assert_eq!(a.state(&tune("Homework", "album", 0)), "here");
        // The album is not here because its single is.
        assert_eq!(a.state(&tune("One More Time", "album", 0)), ""); assert_eq!(a.state(&tune("One More Time", "single", 0)), "here"); assert_eq!(a.state(&tune("Human After All", "album", 10)), "");
        a.more.insert("x".into(), Record { monitored: true, ..Default::default() }); assert_eq!(a.state(&tune("Human After All", "album", 10)), "coming");
        assert_eq!(a.state(&Tune { kind: "artist", id: "mb".into(), title: "Other spelling".into(), ..Default::default() }), "here");
        assert!(a.rack.album("Daft Punk", "Alive 2007", "").is_none()); assert_eq!(a.rack.arrived("daft punk", "Alive 2007").map(|h| h.0), Some(4)); assert!(a.rack.arrived("Daft Punk", "Alive").is_some()); assert!(a.rack.arrived("Daft Punk", "Disco").is_none());
    }
    #[test] fn reads_all() {
        let l = from_lidarr(&json!({ "foreignAlbumId": "m", "title": "Dummy", "albumType": "Album", "secondaryTypes": [], "releaseDate": "1994-08-22T00:00:00Z", "artist": { "artistName": "Portishead", "foreignArtistId": "p" }, "releases": [{ "trackCount": 11 }, { "trackCount": 2 }, { "trackCount": 11 }], "images": [{ "coverType": "cover", "remoteUrl": "https://images.lidarr.audio/cache/https://coverartarchive.org/release/a/1-1200.jpg" }] })).unwrap();
        assert_eq!((l.kind, &*l.artist, l.songs, l.date.as_deref(), l.poster.as_deref()), ("album", "Portishead", 11, Some("1994-08-22"), Some("https://images.lidarr.audio/cache/https://coverartarchive.org/release/a/1-500.jpg#d")));
        let a = from_lidarr(&json!({ "artistName": "Portishead", "foreignArtistId": "p", "images": [] })).unwrap(); assert_eq!((a.kind, &*a.id, a.poster), ("artist", "p", None));
        let d = from_deezer(&json!({ "id": 5, "title": "Dummy", "artist": { "id": 7, "name": "Portishead" }, "record_type": "album", "explicit_lyrics": false, "cover_big": "https://cdn-images.dzcdn.net/images/cover//500.jpg" }), None).unwrap(); assert_eq!((&*d.id, d.artist_id.as_deref(), d.poster, d.explicit), ("dz-5", Some("dz-7"), None, Some(false)));
        let n = new_release(&json!({ "release_group_primary_type": "Album", "release_group_mbid": "48140466-cff6-3222-bd55-63c27e43190d", "release_name": "X", "artist_credit_name": "Y", "artist_mbids": ["y"], "caa_id": null })).unwrap(); assert_eq!((n.0.poster, n.1), (None, vec!["y".to_string()]));
        assert!(new_release(&json!({ "release_group_primary_type": "Single", "release_group_mbid": "48140466-cff6-3222-bd55-63c27e43190d", "release_name": "X", "artist_credit_name": "Y" })).is_none());
    }
}
