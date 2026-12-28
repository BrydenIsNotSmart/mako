//! Music libraries: finds songs, reads what they say about themselves, puts them into albums, and looks up covers, artists and words.
//! Nothing is written to anyone's files.
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, process::Stdio, sync::{Arc, LazyLock}, time::Duration};

use futures::{StreamExt, stream};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::process::Command;

use crate::{app::{App, now}, images, library::{Found, Library, walk}, meta, parse::{fold, sort_key}};

pub const AUDIO: &[&str] = &["mp3", "flac", "m4a", "m4b", "aac", "ogg", "oga", "opus", "wav", "aif", "aiff", "wma", "ape", "wv", "alac", "mka", "tta", "dsf", "dff", "mpc"];
pub const VARIOUS: &str = "Various Artists";
/// How loud every song should be, in LUFS. It is what ReplayGain aims for, so songs with and without its tags end up alike.
const LOUD: f64 = -18.0;

macro_rules! re { ($n:ident, $s:expr) => { static $n: LazyLock<Regex> = LazyLock::new(|| Regex::new($s).unwrap()); }; }
re!(FEAT, r"(?i)\s*[\(\[]?\b(?:feat\.?|ft\.?|featuring)\s+([^\)\]]+)[\)\]]?");
re!(AND, r"(?i)\s*(?:;|,|/| & | x | and | with | vs\.? )\s*");
re!(DISC, r"(?i)^(?:cd|dis[ck]|vinyl|lp)[ _.-]*(\d{1,2})\b.*$");
re!(NUMBERED, r"^(?:(\d{1,2})[-.])?(\d{1,3})(?:\s*[-._)]\s*|\s+)(.+)$");
re!(DATED, r"^[\(\[]?((?:19|20)\d\d)[\)\]]?\s*[-_.]?\s*(.+)$");
re!(DATE_END, r"^(.+?)\s*[\(\[]((?:19|20)\d\d)[^\)\]]*[\)\]]");
re!(BRACKETS, r"\s*(?:\[[^\]]*\]|\{[^}]*\})\s*");
re!(EDITION, r"(?i)\s*[\(\[][^\)\]]*[\)\]]|\s+-\s+(?:single|ep)$");

/* ---------- What a file says ---------- */

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Tags {
    pub title: String, pub artist: String, pub album: String, /// Whoever the whole album is by
    pub by: String, pub year: Option<i64>, pub genres: Vec<String>, /// Songs of different people
    pub mixed: bool, pub disc: i64, pub number: i64, /// How many the album has
    pub of: i64, pub kind: String, pub label: String, pub mbid: String, pub explicit: bool, pub gain: Option<f64>, /// Has a picture in it
    pub cover: bool }
#[derive(Clone, Debug, Default, PartialEq)]
struct Sound { duration: f64, format: String, kbps: i64, rate: i64, bits: i64, channels: i64 }

fn text(v: &Value) -> String { v.as_str().map(str::to_string).or(v.as_f64().map(|n| n.to_string())).unwrap_or_default().trim().trim_matches('\0').to_string() }
/// Everything the container and the sound say, by small letters. The container goes first.
fn said(v: &Value) -> HashMap<String, String> {
    let mut m = HashMap::new();
    let streams = v["streams"].as_array().into_iter().flatten().filter(|s| s["codec_type"] == "audio").map(|s| &s["tags"]);
    for t in std::iter::once(&v["format"]["tags"]).chain(streams) { for (k, v) in t.as_object().into_iter().flatten() { let v = text(v); if !v.is_empty() { m.entry(k.to_lowercase().replace([' ', '_', '-'], "")).or_insert(v); } } }
    m
}
fn read(v: &Value) -> Option<(Tags, Sound)> {
    let a = v["streams"].as_array()?.iter().find(|s| s["codec_type"] == "audio")?;
    let num = |v: &Value| v.as_f64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0.0);
    let m = said(v); let get = |ks: &[&str]| ks.iter().find_map(|k| m.get(*k)).cloned().unwrap_or_default();
    let pair = |s: String| { let mut p = s.split('/').map(|x| x.trim().parse::<i64>().unwrap_or(0)); (p.next().unwrap_or(0), p.next().unwrap_or(0)) };
    let ((number, of), (disc, _)) = (pair(get(&["track", "tracknumber"])), pair(get(&["disc", "discnumber"])));
    let year = ["originaldate", "originalyear", "tdor", "date", "year", "tyer"].iter().filter_map(|k| m.get(*k)).filter_map(|d| d.get(..4)?.parse::<i64>().ok()).find(|y| (1000..2200).contains(y));
    let yes = |s: String| matches!(s.as_str(), "1" | "true" | "yes");
    let db = |s: &String| s.to_lowercase().trim_end_matches("db").trim().parse::<f64>().ok().filter(|g| g.abs() < 60.0);
    // Opus files count in 256ths of a decibel, and five of them quieter.
    let gain = m.get("replaygaintrackgain").and_then(db).or_else(|| m.get("r128trackgain")?.parse::<f64>().ok().map(|g| g / 256.0 + 5.0));
    let (codec, container) = (a["codec_name"].as_str().unwrap_or(""), v["format"]["format_name"].as_str().unwrap_or(""));
    let kind = get(&["releasetype", "musicbrainzalbumtype"]).to_lowercase();
    let kind = ["live", "compilation", "ep", "single", "album"].iter().find(|k| kind.split([';', '/', ',', ' ']).any(|x| x == **k)).map(|k| k.to_string()).unwrap_or_default();
    let mut genres: Vec<String> = vec![]; for g in get(&["genre"]).split([';', ',', '\0']).flat_map(|g| g.split(" / ")) { let g = g.trim(); if !g.is_empty() && !genres.iter().any(|x| x.eq_ignore_ascii_case(g)) { genres.push(g.into()); } } genres.truncate(6);
    let several = |s: String| s.split(';').map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("; ");
    Some((Tags {
        title: get(&["title"]), artist: several(get(&["artist"])), album: get(&["album"]), by: several(get(&["albumartist", "ensemble"])), year, genres, disc, number, of, gain, kind, label: get(&["label", "publisher", "organization"]),
        mixed: yes(get(&["compilation", "itunescompilation", "tcmp"])), mbid: get(&["musicbrainzalbumartistid"]).split([';', '/']).next().unwrap_or("").trim().to_string(),
        explicit: get(&["itunesadvisory"]) == "1" || container.contains("mp4") && matches!(get(&["rating"]).as_str(), "1" | "4"),
        cover: v["streams"].as_array()?.iter().any(|s| s["codec_type"] == "video"),
    }, Sound {
        duration: { let d = num(&v["format"]["duration"]); if d > 0.0 { d } else { num(&a["duration"]) } }, format: format(codec, container),
        kbps: { let b = num(&a["bit_rate"]); (if b > 0.0 { b } else { num(&v["format"]["bit_rate"]) }) as i64 / 1000 },
        rate: num(&a["sample_rate"]) as i64, bits: { let b = num(&a["bits_per_raw_sample"]) as i64; if b > 0 { b } else { num(&a["bits_per_sample"]) as i64 } }, channels: a["channels"].as_i64().unwrap_or(2),
    }))
}
/// One word for what a device has to understand. Unusual pairs of sound and container get a word nobody says they can play.
fn format(codec: &str, container: &str) -> String {
    let has = |c: &str| container.split(',').any(|x| x == c);
    match codec {
        "mp3" if has("mp3") => "mp3", "flac" if has("flac") => "flac", "aac" if has("mp4") => "aac", "aac" if has("aac") => "adts", "alac" if has("mp4") => "alac",
        "opus" if has("ogg") => "opus", "vorbis" if has("ogg") => "vorbis", "pcm_s16le" | "pcm_s24le" if has("wav") => "wav", "wmav2" if has("asf") => "wma",
        c => return format!("{c}-{}", container.split(',').next().unwrap_or("")),
    }.into()
}
async fn probe(app: &App, path: &Path) -> anyhow::Result<Value> {
    let out = Command::new(&app.cfg.ffprobe).args(["-v", "error", "-show_format", "-show_streams", "-of", "json", "-i"]).arg(path).stdin(Stdio::null()).kill_on_drop(true).output();
    let out = tokio::time::timeout(Duration::from_secs(60), out).await.map_err(|_| anyhow::anyhow!("took too long to read"))??;
    if !out.status.success() { anyhow::bail!("{}", String::from_utf8_lossy(&out.stderr).lines().last().and_then(|l| l.rsplit(": ").next()).unwrap_or("could not be read").to_string()); }
    Ok(serde_json::from_slice(&out.stdout)?)
}

/* ---------- What the names of files say ---------- */

/// An album's folder: its name and the year.
fn folder(name: &str, artist: Option<&str>) -> (String, Option<i64>) {
    let mut n = BRACKETS.replace_all(name, " ").trim().to_string(); if n.is_empty() { n = name.into(); }
    if let Some(a) = artist && let Some((x, r)) = n.split_once(" - ") && fold(x) == fold(a) { n = r.trim().into(); }
    if let Some(c) = DATED.captures(&n) { return (c[2].trim().into(), c[1].parse().ok()); }
    if let Some(c) = DATE_END.captures(&n) { return (c[1].trim().into(), c[2].parse().ok()); }
    (n, None)
}
/// Fills in what a file does not say from where it is: Artist/Album/01 - Title.
fn from_path(t: &mut Tags, dirs: &[String], stem: &str) {
    let mut d: Vec<&str> = dirs.iter().map(String::as_str).collect();
    if let Some(c) = d.last().and_then(|l| DISC.captures(l)) { if t.disc == 0 { t.disc = c[1].parse().unwrap_or(0); } d.pop(); }
    let (album, artist) = match d.as_slice() { [] => (None, None), [one] => (Some(*one), None), [.., a, b] => (Some(*b), Some(*a)) };
    let blank = t.title.is_empty();
    if blank {
        let s = stem.replace('_', " "); let mut rest = s.as_str().trim();
        if let Some(c) = NUMBERED.captures(rest) { if t.number == 0 { t.number = c[2].parse().unwrap_or(0); } if t.disc == 0 { t.disc = c.get(1).and_then(|x| x.as_str().parse().ok()).unwrap_or(0); } rest = c.get(3).unwrap().as_str(); }
        if let Some((a, b)) = rest.split_once(" - ") { if t.artist.is_empty() { t.artist = a.trim().into(); } if fold(a) == fold(&t.artist) || artist.is_some_and(|x| fold(x) == fold(a)) { rest = b; } }
        t.title = rest.trim().into();
    }
    if t.album.is_empty() && let Some(a) = album {
        // A folder alone is an artist's when it holds loose songs of only that name.
        if artist.is_none() && !t.artist.is_empty() && fold(a) == fold(lead(&t.artist)) { return; }
        let (name, year) = folder(a, artist); t.album = name; t.year = t.year.or(year);
        if t.artist.is_empty() && t.by.is_empty() { match a.split_once(" - ") { Some((x, _)) if artist.is_none() && x.parse::<i64>().is_err() => { t.artist = x.trim().into(); let (n, y) = folder(a, Some(x)); t.album = n; t.year = t.year.or(y); } _ => if let Some(x) = artist { t.artist = x.into(); } } }
    }
    if t.artist.is_empty() { t.artist = if t.by.is_empty() { artist.unwrap_or("Unknown artist").into() } else { t.by.clone() }; }
}

/* ---------- Names ---------- */

/// What two spellings of a name have in common. A name made only of signs stays itself.
pub fn key(s: &str) -> String { let f = fold(s); if f.is_empty() { s.trim().to_lowercase() } else { f } }
/// The first of several artists, without guests.
fn lead(artist: &str) -> &str { let a = artist.split(';').next().unwrap_or(artist); let a = match FEAT.find(a) { Some(m) if m.start() > 0 => &a[..m.start()], _ => a }; a.trim() }
/// Everybody on a song, folded and between bars. "Simon & Garfunkel" is there whole and in parts.
fn people(artist: &str, title: &str) -> String {
    let mut v: Vec<String> = vec![]; let mut put = |s: &str| { let k = key(s); if !k.is_empty() && !v.contains(&k) { v.push(k); } };
    for a in artist.split(';') { put(lead(a)); put(a); for p in AND.split(lead(a)) { put(p); } }
    for c in FEAT.captures_iter(artist).chain(FEAT.captures_iter(title)) { put(&c[1]); for p in AND.split(&c[1]) { put(p); } }
    format!("|{}|", v.join("|"))
}

/* ---------- Albums ---------- */

/// One song as it goes into an album.
#[derive(Clone, Debug)]
struct Song { id: i64, dir: String, tags: Tags, album: Option<i64>, added: i64 }
#[derive(Debug, PartialEq)]
struct Album { artist: String, title: String, year: Option<i64>, genres: Vec<String>, kind: String, label: String, mbid: String, songs: Vec<i64>, was: Option<i64>, added: i64 }
/// The folder of an album, also when each disc has its own.
fn home(dir: &str) -> &str { let p = Path::new(dir); match (p.file_name().and_then(|n| n.to_str()), p.parent().and_then(Path::to_str)) { (Some(n), Some(up)) if DISC.is_match(n) => up, _ => dir } }
/// The most common one. The smaller wins when it is even, so that it does not change from one look to the next.
fn usual<T: Ord + Clone + std::hash::Hash>(v: impl Iterator<Item = T>) -> Option<T> { let mut m: HashMap<T, usize> = HashMap::new(); for x in v { *m.entry(x).or_default() += 1; } m.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map(|x| x.0) }
/// Puts songs into albums. Those of one name in one folder belong together, and the same album in two folders is still one.
fn group(songs: Vec<Song>) -> Vec<Album> {
    let mut piles: HashMap<(String, String, String), Vec<Song>> = HashMap::new();
    // Songs that say nothing about an album get one per artist.
    for s in songs { let k = if s.tags.album.is_empty() { (String::new(), String::new(), key(lead(&s.tags.artist))) } else { (home(&s.dir).to_string(), key(&s.tags.album), key(lead(&s.tags.by))) }; piles.entry(k).or_default().push(s); }
    // In a folder where only some files say who the album is by, the others go along with them.
    let loose: Vec<_> = piles.keys().filter(|k| k.2.is_empty() && !k.1.is_empty()).cloned().collect();
    for k in loose { let mut with = piles.keys().filter(|x| x.0 == k.0 && x.1 == k.1 && !x.2.is_empty()).cloned(); if let (Some(to), None) = (with.next(), with.next()) { let v = piles.remove(&k).unwrap(); piles.get_mut(&to).unwrap().extend(v); } }
    let mut out: HashMap<(String, String), Vec<Vec<Song>>> = HashMap::new();
    let mut names: HashMap<String, Vec<String>> = HashMap::new();
    let mut piles: Vec<_> = piles.into_iter().collect(); piles.sort_by(|a, b| a.0.cmp(&b.0));
    for ((dir, album, by), v) in piles {
        let artist = if !by.is_empty() { if v.iter().any(|s| !s.tags.by.is_empty()) { usual(v.iter().filter(|s| !s.tags.by.is_empty()).map(|s| lead(&s.tags.by).to_string())).unwrap() } else { usual(v.iter().map(|s| lead(&s.tags.artist).to_string())).unwrap() } } else {
            let who: HashSet<String> = v.iter().map(|s| key(lead(&s.tags.artist))).collect(); let top = usual(v.iter().map(|s| lead(&s.tags.artist).to_string())).unwrap_or_default(); let share = v.iter().filter(|s| key(lead(&s.tags.artist)) == key(&top)).count();
            let up = Path::new(&dir).parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()).map(key);
            if v.iter().any(|s| s.tags.mixed) && who.len() > 1 { VARIOUS.into() } else if who.len() == 1 || up.is_some_and(|u| u == key(&top)) || v.len() > 3 && share * 4 >= v.len() * 3 { top } else { VARIOUS.into() }
        };
        let artist = if matches!(key(&artist).as_str(), "various" | "various artists" | "va" | "verschiedene interpreten" | "varios artistas") { VARIOUS.to_string() } else { artist };
        let k = key(&artist); names.entry(k.clone()).or_default().push(artist);
        // Two albums with one name are told apart by the year, as long as they are not in the same folder.
        let years = |v: &[Song]| usual(v.iter().filter_map(|s| s.tags.year));
        let there = out.entry((k, album)).or_default(); let y = years(&v);
        match there.iter_mut().find(|o| match (years(o), y) { (Some(a), Some(b)) => (a - b).abs() <= 1, _ => true }) { Some(o) => o.extend(v), None => there.push(v) }
    }
    let mut made: Vec<Album> = out.into_iter().flat_map(|((k, _), v)| { let artist = usual(names[&k].iter().cloned()).unwrap(); v.into_iter().map(move |v| (artist.clone(), v)) }).map(|(artist, v)| {
        let title = usual(v.iter().map(|s| s.tags.album.clone())).unwrap_or_default();
        let mut g: HashMap<String, (usize, usize)> = HashMap::new(); for s in &v { for x in &s.tags.genres { let n = g.len(); g.entry(x.clone()).or_insert((0, n)).0 += 1; } }
        let mut g: Vec<_> = g.into_iter().collect(); g.sort_by_key(|(_, (n, i))| (std::cmp::Reverse(*n), *i));
        let kind = usual(v.iter().map(|s| s.tags.kind.clone()).filter(|k| !k.is_empty())).unwrap_or_else(|| if artist == VARIOUS { "compilation".into() } else { let l = title.to_lowercase(); if l.ends_with(" ep") || l.ends_with("(ep)") { "ep".into() } else if l.ends_with("- single") { "single".into() } else { String::new() } });
        Album { title: if title.is_empty() { "Other songs".into() } else { title }, year: usual(v.iter().filter_map(|s| s.tags.year)), genres: g.into_iter().take(4).map(|x| x.0).collect(), kind, label: usual(v.iter().map(|s| s.tags.label.clone()).filter(|l| !l.is_empty())).unwrap_or_default(), mbid: usual(v.iter().map(|s| s.tags.mbid.clone()).filter(|l| !l.is_empty())).unwrap_or_default(), was: usual(v.iter().filter_map(|s| s.album)), added: v.iter().map(|s| s.added).max().unwrap_or(0), songs: v.iter().map(|s| s.id).collect(), artist }
    }).collect();
    made.sort_by(|a, b| (&a.artist, &a.title, a.year, &a.songs).cmp(&(&b.artist, &b.title, b.year, &b.songs)));
    made
}
/// One file of a song. "worth" is how good it sounds: bits (none when something was left out), samples and data per second.
struct Copy { id: i64, disc: i64, number: i64, title: String, secs: f64, worth: (i64, i64, i64) }
/// Songs an album has twice, as in an MP3 and a FLAC folder of it: the file that stays out, and the better one that is there for it.
fn doubles(mut v: Vec<Copy>) -> Vec<(i64, i64)> {
    v.sort_by(|a, b| b.worth.cmp(&a.worth).then(a.id.cmp(&b.id)));
    let (mut kept, mut out): (Vec<Copy>, Vec<(i64, i64)>) = (vec![], vec![]);
    for c in v { match kept.iter().find(|k| (k.disc, k.number, &k.title) == (c.disc, c.number, &c.title) && (k.secs - c.secs).abs() < 2.0) { Some(k) => out.push((c.id, k.id)), None => kept.push(c) } }
    out
}
/// Writes the albums down. One that is there already keeps its number, and with it who likes it, also when its name changed.
async fn file_away(app: &App, lib: i64) -> anyhow::Result<()> {
    let rows: Vec<(i64, String, String, Option<i64>, i64)> = sqlx::query_as("SELECT id, path, tags, album_id, added FROM tracks WHERE library_id = ?").bind(lib).fetch_all(&app.db).await?;
    let mut copies: HashMap<i64, Copy> = sqlx::query_as::<_, (i64, String, i64, f64, i64, i64, i64, String)>("SELECT id, title, number, duration, bits, rate, kbps, tags FROM tracks WHERE library_id = ?").bind(lib).fetch_all(&app.db).await?.into_iter().map(|(id, title, number, secs, bits, rate, kbps, tags)| {
        (id, Copy { id, disc: serde_json::from_str::<Tags>(&tags).unwrap_or_default().disc.max(1), number, title: key(&title), secs, worth: (bits, if bits > 0 { rate } else { 0 }, kbps) })
    }).collect();
    let songs = rows.into_iter().map(|(id, path, tags, album, added)| Song { id, dir: Path::new(&path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), tags: serde_json::from_str(&tags).unwrap_or_default(), album, added }).collect();
    let albums = tokio::task::spawn_blocking(move || group(songs)).await?;
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    let mut artists: HashMap<String, i64> = HashMap::new(); let mut taken: HashSet<i64> = HashSet::new(); let mut used: HashSet<(i64, String)> = HashSet::new();
    // Out of each other's way first, or two albums that swap names would get stuck on the rule that a name is there once.
    sqlx::query("UPDATE albums SET key = 'was:' || id WHERE library_id = ?").bind(lib).execute(&mut *tx).await?;
    for a in &albums {
        let k = key(&a.artist);
        let artist = match artists.get(&k) { Some(i) => *i, None => {
            let id: i64 = sqlx::query_scalar("INSERT INTO music_artists (library_id, key, name, sort, mbid, added) VALUES (?,?,?,?,NULLIF(?, ''),?) ON CONFLICT(library_id, key) DO UPDATE SET name = excluded.name, sort = excluded.sort, mbid = COALESCE(excluded.mbid, mbid) RETURNING id").bind(lib).bind(&k).bind(&a.artist).bind(some(sort_key(&a.artist), &k)).bind(if a.artist == VARIOUS { "" } else { &a.mbid }).bind(a.added).fetch_one(&mut *tx).await?;
            artists.insert(k.clone(), id); id
        } };
        let mut name = format!("{}|{}", key(&a.title), a.year.map(|y| y.to_string()).unwrap_or_default()); while !used.insert((artist, name.clone())) { name.push('+'); }
        let sort = some(sort_key(&a.title), &key(&a.title));
        let was = a.was.filter(|w| taken.insert(*w));
        let id = match was {
            Some(w) => { sqlx::query("UPDATE albums SET artist_id=?, key=?, title=?, sort=?, year=COALESCE(?, year), genres=CASE WHEN ?6='[]' THEN genres ELSE ?6 END, kind=CASE WHEN ?7='' THEN kind ELSE ?7 END, label=CASE WHEN ?8='' THEN label ELSE ?8 END, state=CASE WHEN cover IS NULL AND state='done' AND added < ?9 THEN 'new' ELSE state END, added=?9 WHERE id=?10").bind(artist).bind(&name).bind(&a.title).bind(&sort).bind(a.year).bind(json!(a.genres).to_string()).bind(&a.kind).bind(&a.label).bind(a.added).bind(w).execute(&mut *tx).await?; w }
            None => sqlx::query("INSERT INTO albums (library_id, artist_id, key, title, sort, year, genres, kind, label, added) VALUES (?,?,?,?,?,?,?,?,?,?)").bind(lib).bind(artist).bind(&name).bind(&a.title).bind(&sort).bind(a.year).bind(json!(a.genres).to_string()).bind(&a.kind).bind(&a.label).bind(a.added).execute(&mut *tx).await?.last_insert_rowid(),
        };
        let mine: Vec<Copy> = a.songs.iter().filter_map(|s| copies.remove(s)).collect(); let discs: Vec<(i64, i64)> = mine.iter().map(|c| (c.id, c.disc)).collect(); let twice: HashMap<i64, i64> = doubles(mine).into_iter().collect();
        for (s, disc) in discs {
            let Some(better) = twice.get(&s) else { sqlx::query("UPDATE tracks SET album_id = ?1, disc = ?3 WHERE id = ?2 AND (album_id IS NOT ?1 OR disc <> ?3)").bind(id).bind(s).bind(disc).execute(&mut *tx).await?; continue };
            // Without an album it is listed nowhere, and disc 0 says that this is on purpose. Hearts, plays and places in playlists go to the better one.
            sqlx::query("UPDATE tracks SET album_id = NULL, disc = 0 WHERE id = ? AND disc <> 0").bind(s).execute(&mut *tx).await?;
            for q in ["UPDATE spins SET track_id = ?1 WHERE track_id = ?2", "UPDATE OR IGNORE hearts SET item_id = ?1 WHERE kind = 'track' AND item_id = ?2", "UPDATE OR IGNORE playlist_items SET item_id = ?1 WHERE kind = 'track' AND item_id = ?2"] { sqlx::query(q).bind(better).bind(s).execute(&mut *tx).await?; }
        }
        put_edits(&mut tx, "albums", id).await?;
    }
    sqlx::query("DELETE FROM albums WHERE library_id = ? AND id NOT IN (SELECT album_id FROM tracks WHERE album_id IS NOT NULL)").bind(lib).execute(&mut *tx).await?;
    sqlx::query("DELETE FROM music_artists WHERE library_id = ? AND id NOT IN (SELECT artist_id FROM albums)").bind(lib).execute(&mut *tx).await?;
    tx.commit().await?; Ok(())
}
fn some(a: String, or: &str) -> String { if a.is_empty() { or.into() } else { a } }
/// Lays what the owner changed over what was found.
pub async fn put_edits(c: &mut sqlx::SqliteConnection, table: &str, id: i64) -> anyhow::Result<()> {
    let e: Option<String> = sqlx::query_scalar(&format!("SELECT edits FROM {table} WHERE id = ?")).bind(id).fetch_one(&mut *c).await?;
    let Some(e) = e.and_then(|e| serde_json::from_str::<Value>(&e).ok()) else { return Ok(()) };
    for k in if table == "albums" { &["cover", "title"][..] } else { &["image", "bio"] } { if let Some(v) = e[k].as_str() { sqlx::query(&format!("UPDATE {table} SET {k} = ? WHERE id = ?")).bind(v).bind(id).execute(&mut *c).await?; } }
    if let Some(y) = e["year"].as_i64().filter(|_| table == "albums") { sqlx::query("UPDATE albums SET year = ? WHERE id = ?").bind(y).bind(id).execute(&mut *c).await?; }
    if let Some(t) = e["title"].as_str().filter(|_| table == "albums") { sqlx::query("UPDATE albums SET sort = ? WHERE id = ?").bind(some(sort_key(t), &key(t))).bind(id).execute(&mut *c).await?; }
    Ok(())
}

/* ---------- Looking through folders ---------- */

pub async fn scan(app: &Arc<App>, lib: &Library) -> anyhow::Result<()> {
    let id = lib.id; let roots = lib.roots();
    let (found, gone, fresh) = tokio::task::spawn_blocking(move || walk(roots, true)).await?;
    for g in gone.iter().take(200) { app.tasks.edit(id, |t| t.problems.push(format!("{} is empty or cannot be read. Anything already added from it was kept.", g.display()))); }
    let known: HashMap<String, (i64, i64, i64)> = sqlx::query_as::<_, (String, i64, i64, i64)>("SELECT path, size, mtime, id FROM tracks WHERE library_id = ?").bind(id).fetch_all(&app.db).await?.into_iter().map(|(p, s, m, i)| (p, (s, m, i))).collect();
    let here: HashSet<String> = found.iter().map(|f| f.path.to_string_lossy().into_owned()).collect();
    let mut lost: Vec<(&String, (i64, i64, i64))> = known.iter().filter(|(p, _)| !here.contains(*p) && !gone.iter().any(|g| Path::new(p).starts_with(g)) && !(fresh && Path::new(p).exists())).map(|(p, x)| (p, *x)).collect();
    let mut new: Vec<Found> = found.into_iter().filter(|f| known.get(&*f.path.to_string_lossy()).is_none_or(|k| (k.0, k.1) != (f.size, f.mtime))).collect();
    // A file that was only moved or renamed keeps its number, and with it its plays and its places in playlists.
    let mut by: HashMap<(i64, i64), Vec<usize>> = HashMap::new(); for (i, (_, k)) in lost.iter().enumerate() { by.entry((k.0, k.1)).or_default().push(i); }
    let mut moved: HashSet<usize> = HashSet::new();
    for f in new.iter().filter(|f| !known.contains_key(&*f.path.to_string_lossy())) {
        let Some(same) = by.get(&(f.size, f.mtime)) else { continue }; let name = |p: &str| Path::new(p).file_name().map(|n| n.to_os_string());
        let left = || same.iter().filter(|i| !moved.contains(i)); let Some(i) = left().find(|i| name(lost[**i].0).as_deref() == f.path.file_name()).or_else(|| left().next()).copied() else { continue };
        moved.insert(i); sqlx::query("UPDATE tracks SET path = ? WHERE id = ?").bind(f.path.to_string_lossy()).bind(lost[i].1.2).execute(&app.db).await?;
    }
    let mut n = 0; lost.retain(|_| { n += 1; !moved.contains(&(n - 1)) });
    app.tasks.stage(id, "Reading files", new.len());
    let changed = !new.is_empty() || !lost.is_empty();
    let mut jobs = stream::iter(new.drain(..)).map(|f| async { let p = probe(app, &f.path).await; (f, p) }).buffer_unordered(6);
    while let Some((f, p)) = jobs.next().await {
        let r = match p { Ok(v) => match read(&v) { Some((t, s)) => add(app, id, &f, t, s).await, None => Err(anyhow::anyhow!("has no sound")) }, Err(e) => Err(e) };
        app.tasks.edit(id, |t| { t.done += 1; if let Err(e) = r { if t.problems.len() < 200 { t.problems.push(format!("{}: {e:#}", f.path.file_name().unwrap_or_default().to_string_lossy())); } } });
    }
    drop(jobs);
    for (_, k) in lost { sqlx::query("DELETE FROM tracks WHERE id = ?").bind(k.2).execute(&app.db).await?; }
    // Also when the last look was cut short before it got here.
    let open: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tracks WHERE library_id = ? AND album_id IS NULL AND disc > 0").bind(id).fetch_one(&app.db).await?;
    if changed || open > 0 { app.tasks.stage(id, "Sorting albums", 0); file_away(app, id).await?; }

    let todo: Vec<(i64, bool)> = sqlx::query_as("SELECT id, 1 AS album FROM albums WHERE library_id = ?1 AND state = 'new' UNION ALL SELECT id, 0 FROM music_artists WHERE library_id = ?1 AND state = 'new' ORDER BY album DESC").bind(id).fetch_all(&app.db).await?;
    app.tasks.stage(id, "Finding covers and artists", todo.len());
    // Albums first: an artist nobody knows gets the cover of one.
    let mut jobs = stream::iter(todo).map(|(x, album)| async move { if album { describe_album(app, x).await } else { describe_artist(app, x).await } }).buffered(4);
    while let Some(r) = jobs.next().await { app.tasks.edit(id, |x| { x.done += 1; if let Err(e) = &r { let m = format!("Details could not be fetched: {e:#}"); if !x.problems.contains(&m) { x.problems.push(m); } } }); }
    sqlx::query("UPDATE libraries SET scanned = ? WHERE id = ?").bind(now()).bind(id).execute(&app.db).await?;
    app.listens.kick.notify_one();
    if fresh { let app = app.clone(); tokio::spawn(async move { tokio::time::sleep(Duration::from_secs(20)).await; crate::library::scan(&app, id); }); }
    Ok(())
}
async fn add(app: &App, lib: i64, f: &Found, mut t: Tags, s: Sound) -> anyhow::Result<()> {
    if s.duration <= 0.0 { anyhow::bail!("does not say how long it is"); }
    from_path(&mut t, &f.dirs, &f.stem);
    // A file that changed is measured again, unless it says how loud it is.
    sqlx::query("INSERT INTO tracks (library_id, path, size, mtime, tags, title, sort, artist, people, disc, number, duration, format, kbps, rate, bits, channels, gain, explicit, added) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(library_id, path) DO UPDATE SET size=excluded.size, mtime=excluded.mtime, tags=excluded.tags, title=excluded.title, sort=excluded.sort, artist=excluded.artist, people=excluded.people, disc=excluded.disc, number=excluded.number, duration=excluded.duration, format=excluded.format, kbps=excluded.kbps, rate=excluded.rate, bits=excluded.bits, channels=excluded.channels, gain=excluded.gain, explicit=excluded.explicit")
        .bind(lib).bind(f.path.to_string_lossy()).bind(f.size).bind(f.mtime).bind(serde_json::to_string(&t)?).bind(&t.title).bind(some(sort_key(&t.title), &key(&t.title))).bind(t.artist.replace("; ", ", ")).bind(people(&t.artist, &t.title)).bind(t.disc.max(1)).bind(t.number)
        .bind(s.duration).bind(&s.format).bind(s.kbps).bind(s.rate).bind(s.bits).bind(s.channels).bind(t.gain).bind(t.explicit).bind(f.mtime.min(now())).execute(&app.db).await?;
    Ok(())
}

/* ---------- Covers and artists ---------- */

/// A picture in a folder, by the first of these names that is there.
fn picture(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    let all: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["jpg", "jpeg", "png", "webp"].contains(&e.to_lowercase().as_str()))).collect();
    names.iter().find_map(|n| all.iter().find(|p| p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case(n)))).cloned()
}
async fn inside(app: &App, file: &str) -> Option<String> {
    let out = Command::new(&app.cfg.ffmpeg).args(["-v", "error", "-nostdin", "-i", file, "-map", "0:v:0", "-c", "copy", "-frames:v", "1", "-f", "image2pipe", "-"]).stdin(Stdio::null()).kill_on_drop(true).output();
    let out = tokio::time::timeout(Duration::from_secs(30), out).await.ok()?.ok()?; images::keep_bytes(app, out.stdout).await
}
fn deezer_base() -> String { std::env::var("MAKO_DEEZER_URL").unwrap_or_else(|_| "https://api.deezer.com".into()) }
pub async fn deezer(app: &App, path: &str, q: &[(&str, &str)]) -> anyhow::Result<Value> {
    for wait in [2u64, 5, 0] {
        let v = meta::get(app, &format!("{}{path}", deezer_base()), None, q).await?;
        match v["error"]["code"].as_i64() { None => return Ok(v), Some(4) if wait > 0 => tokio::time::sleep(Duration::from_secs(wait)).await, Some(800) => return Ok(Value::Null), Some(_) => anyhow::bail!("the music service is busy") }
    }
    anyhow::bail!("the music service is busy")
}
/// A name without "(Deluxe Edition)" and the like.
pub fn bare(s: &str) -> String { let b = EDITION.replace_all(s, "").trim().to_string(); if b.is_empty() { s.to_string() } else { b } }
pub fn plain(s: &str) -> String { let p = key(&EDITION.replace_all(s, "")); if p.is_empty() { key(s) } else { p } }

pub async fn describe_album(app: &App, id: i64) -> anyhow::Result<()> {
    let Some((title, artist, genres, kind)): Option<(String, String, String, String)> = sqlx::query_as("SELECT a.title, m.name, a.genres, a.kind FROM albums a JOIN music_artists m ON m.id = a.artist_id WHERE a.id = ?").bind(id).fetch_optional(&app.db).await? else { return Ok(()) };
    let songs: Vec<(String, String)> = sqlx::query_as("SELECT path, tags FROM tracks WHERE album_id = ? ORDER BY disc, number, id").bind(id).fetch_all(&app.db).await?;
    let Some(first) = songs.first() else { return Ok(()) };
    let dir = Path::new(&first.0).parent().unwrap_or(Path::new("/")).to_path_buf(); let up = PathBuf::from(home(&dir.to_string_lossy()));
    // In a folder with songs of several albums a picture says little about each.
    let shared: i64 = sqlx::query_scalar("SELECT COUNT(DISTINCT album_id) FROM tracks WHERE path >= ?1 AND path < ?2 AND INSTR(SUBSTR(path, LENGTH(?1) + 1), '/') = 0").bind(format!("{}/", dir.display())).bind(format!("{}0", dir.display())).fetch_one(&app.db).await?;
    let mut cover = None;
    if shared <= 1 { for d in [&dir, &up] { if cover.is_none() && let Some(p) = picture(d, &["cover", "folder", "front", "album", "albumart", "artwork"]) { cover = images::keep(app, &p).await; } } }
    if cover.is_none() { for (p, _) in songs.iter().filter(|s| serde_json::from_str::<Tags>(&s.1).is_ok_and(|t| t.cover)).take(2) { cover = inside(app, p).await; if cover.is_some() { break; } } }
    let online = if title != "Other songs" { look_up_album(app, &title, &artist, songs.len() as i64).await } else { Ok(Value::Null) };
    let problem = online.as_ref().err().map(|e| format!("{e:#}")); let o = online.unwrap_or_default();
    if cover.is_none() { cover = meta::s(&o["cover_xl"]).filter(|c| !c.contains("/cover//")); }
    let hue = match &cover { Some(c) => images::hue(app, c).await, None => None };
    let more: Vec<String> = o["genres"]["data"].as_array().into_iter().flatten().filter_map(|g| meta::s(&g["name"])).take(3).collect();
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("UPDATE albums SET cover = COALESCE(?, cover), hue = COALESCE(?, hue), genres = ?, kind = ?, year = COALESCE(year, ?), label = CASE WHEN label = '' THEN ? ELSE label END, state = ? WHERE id = ?")
        .bind(cover).bind(hue).bind(if genres == "[]" && !more.is_empty() { json!(more).to_string() } else { genres }).bind(if kind.is_empty() { match o["record_type"].as_str() { Some(k @ ("single" | "ep")) => k, Some("compile") => "compilation", _ => "album" } } else { &kind })
        .bind(meta::year(&o["release_date"])).bind(o["label"].as_str().unwrap_or("")).bind(if problem.is_some() { "new" } else { "done" }).bind(id).execute(&mut *tx).await?;
    put_edits(&mut tx, "albums", id).await?; tx.commit().await?;
    match problem { Some(p) => anyhow::bail!(p), None => Ok(()) }
}
pub async fn look_up_album(app: &App, title: &str, artist: &str, songs: i64) -> anyhow::Result<Value> {
    let clean = |s: &str| s.replace('"', " "); let bare = bare(title);
    let q = if artist == VARIOUS { format!("album:\"{}\"", clean(&bare)) } else { format!("artist:\"{}\" album:\"{}\"", clean(artist), clean(&bare)) };
    let mut v = deezer(app, "/search/album", &[("q", &q), ("limit", "15")]).await?;
    // Now and then the exact search finds nothing where the plain one does.
    if v["data"].as_array().is_none_or(|d| d.is_empty()) && artist != VARIOUS { v = deezer(app, "/search/album", &[("q", &format!("{} {}", clean(artist), clean(&bare))), ("limit", "15")]).await?; }
    let fits = |x: &&Value| plain(x["title"].as_str().unwrap_or("")) == plain(title) && key(x["artist"]["name"].as_str().unwrap_or("")) == key(artist);
    let all: Vec<&Value> = v["data"].as_array().into_iter().flatten().filter(fits).collect();
    // A single often has the name of its album, so the one with as many songs as there are here is the likeliest.
    let Some(id) = all.iter().min_by_key(|x| (key(x["title"].as_str().unwrap_or("")) != key(title), { let n = x["nb_tracks"].as_i64().unwrap_or(0); if n < songs { 1000 + songs - n } else { n - songs } })).and_then(|x| x["id"].as_i64()) else { return Ok(Value::Null) };
    deezer(app, &format!("/album/{id}"), &[]).await
}

/// Somebody by name. Several people can have one name; the one most listen to is the likeliest.
pub async fn on_deezer(app: &App, name: &str) -> anyhow::Result<Option<Value>> {
    let v = deezer(app, "/search/artist", &[("q", name), ("limit", "10")]).await?;
    Ok(v["data"].as_array().into_iter().flatten().filter(|a| key(a["name"].as_str().unwrap_or("")) == key(name)).max_by_key(|a| a["nb_fan"].as_i64().unwrap_or(0)).cloned())
}
pub fn musicbrainz() -> String { std::env::var("MAKO_MUSICBRAINZ_URL").unwrap_or_else(|_| "https://musicbrainz.org/ws/2".into()) }
pub async fn describe_artist(app: &App, id: i64) -> anyhow::Result<()> {
    let Some((name, lib)): Option<(String, i64)> = sqlx::query_as("SELECT name, library_id FROM music_artists WHERE id = ?").bind(id).fetch_optional(&app.db).await? else { return Ok(()) };
    let real = name != VARIOUS && name != "Unknown artist"; let mut image = None;
    if real {
        // The artist's own folder is one above an album, and has the artist's name.
        let path: Option<String> = sqlx::query_scalar("SELECT t.path FROM tracks t JOIN albums a ON a.id = t.album_id WHERE a.artist_id = ? AND t.library_id = ? LIMIT 1").bind(id).bind(lib).fetch_optional(&app.db).await?;
        let dir = path.as_deref().and_then(|p| Path::new(p).ancestors().skip(1).take(4).find(|d| d.file_name().and_then(|n| n.to_str()).is_some_and(|n| key(n) == key(&name)))).map(Path::to_path_buf);
        if let Some(p) = dir.and_then(|d| picture(&d, &["artist", "folder", "poster", "photo"])) { image = images::keep(app, &p).await; }
    }
    let (mut related, mut popular) = (vec![], vec![]);
    let online: anyhow::Result<()> = async {
        if !real { return Ok(()); }
        let Some(a) = on_deezer(app, &name).await? else { return Ok(()) };
        let n = a["id"].as_i64().unwrap_or(0);
        if image.is_none() { image = meta::s(&a["picture_xl"]).filter(|p| !p.contains("/artist//")); }
        related = deezer(app, &format!("/artist/{n}/related"), &[("limit", "40")]).await?["data"].as_array().into_iter().flatten().filter_map(|r| meta::s(&r["name"])).collect();
        popular = deezer(app, &format!("/artist/{n}/top"), &[("limit", "50")]).await?["data"].as_array().into_iter().flatten().filter_map(|r| meta::s(&r["title_short"])).map(|t| plain(&t)).collect::<Vec<_>>();
        Ok(())
    }.await;
    if real && image.is_none() { image = sqlx::query_scalar("SELECT cover FROM albums WHERE artist_id = ? AND cover IS NOT NULL ORDER BY year DESC LIMIT 1").bind(id).fetch_optional(&app.db).await?; }
    let hue = match &image { Some(c) => images::hue(app, c).await, None => None };
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("UPDATE music_artists SET image = COALESCE(?, image), hue = COALESCE(?, hue), related = ?, popular = ?, state = ? WHERE id = ?").bind(image).bind(hue).bind(json!(related).to_string()).bind(json!(popular).to_string()).bind(if online.is_err() { "new" } else if real { "seen" } else { "done" }).bind(id).execute(&mut *tx).await?;
    put_edits(&mut tx, "music_artists", id).await?; tx.commit().await?;
    online
}
/// Who an artist is, from Wikipedia. MusicBrainz knows which page is the right one, and wants to be asked no more than once a second.
async fn biography(app: &App, name: &str, mbid: Option<String>) -> anyhow::Result<(Option<String>, String)> {
    let base = musicbrainz();
    let rest = || tokio::time::sleep(Duration::from_millis(1100));
    let id = match mbid { Some(i) => i, None => {
        rest().await; let v = meta::get(app, &format!("{base}/artist"), None, &[("query", &format!("artist:\"{}\"", name.replace(['"', '\\'], " "))), ("limit", "5"), ("fmt", "json")]).await?;
        match v["artists"].as_array().into_iter().flatten().find(|a| a["score"].as_i64().unwrap_or(0) >= 95 && key(a["name"].as_str().unwrap_or("")) == key(name)).and_then(|a| meta::s(&a["id"])) { Some(i) => i, None => return Ok((None, String::new())) }
    } };
    rest().await; let v = match meta::get(app, &format!("{base}/artist/{id}"), None, &[("inc", "url-rels"), ("fmt", "json")]).await { Ok(v) => v, Err(e) if format!("{e}") == "not found" => return Ok((None, String::new())), Err(e) => return Err(e) };
    let Some(q) = v["relations"].as_array().into_iter().flatten().find(|r| r["type"] == "wikidata").and_then(|r| r["url"]["resource"].as_str()?.rsplit('/').next().map(str::to_string)) else { return Ok((Some(id), String::new())) };
    let own = app.settings().language.split('-').next().unwrap_or("en").to_lowercase(); let mut langs = vec![own]; if langs[0] != "en" { langs.push("en".into()); }
    let sites = langs.iter().map(|l| format!("{l}wiki")).collect::<Vec<_>>().join("|");
    let v = meta::get(app, "https://www.wikidata.org/w/api.php", None, &[("action", "wbgetentities"), ("ids", &q), ("props", "sitelinks"), ("sitefilter", &sites), ("format", "json")]).await?;
    for l in &langs {
        let Some(t) = v["entities"][&q]["sitelinks"][format!("{l}wiki")]["title"].as_str() else { continue };
        let t: String = t.replace(' ', "_").bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        if let Some(x) = meta::s(&meta::get(app, &format!("https://{l}.wikipedia.org/api/rest_v1/page/summary/{t}"), None, &[]).await?["extract"]) { return Ok((Some(id), x)); }
    }
    Ok((Some(id), String::new()))
}

/* ---------- Later, when there is time ---------- */

/// Looks up who the artists are and how loud songs are, one at a time. Neither holds up a scan.
pub async fn run(app: Arc<App>) {
    tokio::time::sleep(Duration::from_secs(25)).await;
    let mut skip: HashSet<i64> = HashSet::new();
    loop {
        let one: Option<(i64, String, Option<String>)> = sqlx::query_as("SELECT id, name, mbid FROM music_artists WHERE state = 'seen' ORDER BY id").fetch_all(&app.db).await.unwrap_or_default().into_iter().find(|a: &(i64, String, Option<String>)| !skip.contains(&a.0));
        if let Some((id, name, mbid)) = one {
            match biography(&app, &name, mbid).await {
                Ok((mbid, bio)) => { let r = async { let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?; sqlx::query("UPDATE music_artists SET mbid = ?, bio = ?, state = 'done' WHERE id = ?").bind(mbid).bind(bio).bind(id).execute(&mut *tx).await?; put_edits(&mut tx, "music_artists", id).await?; tx.commit().await?; anyhow::Ok(()) }.await; if let Err(e) = r { tracing::warn!("artist {id}: {e:#}"); skip.insert(id); } }
                Err(e) => { tracing::debug!("artist {id}: {e:#}"); skip.insert(id); tokio::time::sleep(Duration::from_secs(5)).await; }
            }
            continue;
        }
        let song: Option<(i64, String)> = sqlx::query_as("SELECT id, path FROM tracks WHERE gain IS NULL ORDER BY added DESC LIMIT 1").fetch_optional(&app.db).await.unwrap_or_default();
        if let Some((id, path)) = song {
            while app.plays.converting() { tokio::time::sleep(Duration::from_secs(15)).await; }
            // On a drive that is away there is nothing to hear. It is not counted as measured.
            if !Path::new(&path).is_file() { tokio::time::sleep(Duration::from_secs(300)).await; continue; }
            let g = loudness(&app, &path).await.map(|l| ((LOUD - l) * 100.0).round() / 100.0).unwrap_or(0.0);
            if sqlx::query("UPDATE tracks SET gain = ? WHERE id = ?").bind(g.clamp(-30.0, 20.0)).bind(id).execute(&app.db).await.is_err() { tokio::time::sleep(Duration::from_secs(10)).await; }
            continue;
        }
        tokio::select! { _ = app.listens.kick.notified() => {}, _ = tokio::time::sleep(Duration::from_secs(3600)) => skip.clear() }
    }
}
async fn loudness(app: &App, path: &str) -> Option<f64> {
    let out = Command::new(&app.cfg.ffmpeg).args(["-hide_banner", "-nostdin", "-threads", "1", "-i", path, "-map", "0:a:0", "-af", "ebur128=framelog=quiet", "-f", "null", "-"]).stdin(Stdio::null()).stdout(Stdio::null()).kill_on_drop(true).output();
    measured(&String::from_utf8_lossy(&tokio::time::timeout(Duration::from_secs(300), out).await.ok()?.ok()?.stderr))
}
/// The whole song in the report of ffmpeg. Silence is -70.
fn measured(log: &str) -> Option<f64> { log.rsplit_once("Integrated loudness:")?.1.lines().find_map(|l| l.trim().strip_prefix("I:"))?.trim().strip_suffix("LUFS")?.trim().parse().ok().filter(|l| *l > -69.0) }

/* ---------- Words ---------- */

/// Times of an .lrc text, in seconds. One line can come at several.
pub fn timed(lrc: &str) -> Vec<(f64, String)> {
    re!(AT, r"^\s*\[(\d{1,3}):(\d{1,2}(?:[.:]\d{1,3})?)\]"); re!(WORD, r"<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>");
    let shift = lrc.lines().find_map(|l| l.trim().strip_prefix("[offset:")?.trim_end_matches(']').trim().parse::<f64>().ok()).unwrap_or(0.0) / 1000.0;
    let mut out = vec![];
    for l in lrc.lines() { let (mut rest, mut at) = (l, vec![]); while let Some(c) = AT.captures(rest) { at.push(c[1].parse::<f64>().unwrap_or(0.0) * 60.0 + c[2].replacen(':', ".", 1).parse::<f64>().unwrap_or(0.0) - shift); let n = c[0].len(); rest = &rest[n..]; } let t = WORD.replace_all(rest, "").split_whitespace().collect::<Vec<_>>().join(" "); for a in at { out.push((a.max(0.0), t.clone())); } }
    out.sort_by(|a, b| a.0.total_cmp(&b.0)); out
}
/// The words of a song: a file next to it, what is written in it, or else from LRCLIB. Those with times are worth more.
pub async fn words(app: &App, id: i64) -> anyhow::Result<Value> {
    let (path, title, duration, tags, artist): (String, String, f64, String, String) = sqlx::query_as("SELECT t.path, t.title, t.duration, t.tags, t.artist FROM tracks t WHERE t.id = ?").bind(id).fetch_one(&app.db).await?;
    let say = |w: &str, from: &str| { let t = timed(w); if t.len() > 1 { json!({ "lines": t.iter().map(|(a, t)| json!({ "at": a, "text": t })).collect::<Vec<_>>(), "synced": true, "from": from }) } else { json!({ "lines": w.trim().lines().map(|l| json!({ "at": null, "text": l.trim() })).collect::<Vec<_>>(), "synced": false, "from": from }) } };
    let mut own = String::new();
    for e in ["lrc", "LRC", "txt"] { if let Ok(b) = tokio::fs::read(Path::new(&path).with_extension(e)).await && b.len() < 1 << 20 { own = String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string(); break; } }
    if timed(&own).len() < 2 && let Ok(v) = probe(app, Path::new(&path)).await { let m = said(&v); if let Some(w) = m.get("syncedlyrics").or_else(|| m.iter().find(|(k, _)| k.starts_with("lyrics") || *k == "unsyncedlyrics").map(|x| x.1)) && (own.is_empty() || timed(w).len() > 1) { own = w.replace("\r\n", "\n").replace('\r', "\n"); } }
    if timed(&own).len() > 1 { return Ok(say(&own, "file")); }
    let saved: Option<(String, i64)> = sqlx::query_as("SELECT words, at FROM lyrics WHERE track_id = ?").bind(id).fetch_optional(&app.db).await?;
    let found = match saved { Some((w, at)) if !w.is_empty() || now() - at < 30 * 86400 => w, _ => {
        let t: Tags = serde_json::from_str(&tags).unwrap_or_default();
        let base = std::env::var("MAKO_LRCLIB_URL").unwrap_or_else(|_| "https://lrclib.net/api".into());
        let pick = |v: &Value| meta::s(&v["syncedLyrics"]).or_else(|| meta::s(&v["plainLyrics"]));
        let whole = duration.round().to_string();
        let r = match meta::get(app, &format!("{base}/get"), None, &[("artist_name", lead(&t.artist)), ("track_name", &title), ("album_name", &t.album), ("duration", &whole)]).await {
            Ok(v) => Ok(pick(&v)), Err(e) if format!("{e}") != "not found" => Err(e),
            // Under another album, or with a slightly different length.
            _ => meta::get(app, &format!("{base}/search"), None, &[("artist_name", lead(&t.artist)), ("track_name", &FEAT.replace(&title, ""))]).await.map(|v| { let near: Vec<&Value> = v.as_array().into_iter().flatten().filter(|x| (x["duration"].as_f64().unwrap_or(0.0) - duration).abs() < 4.0).collect(); near.iter().find(|x| x["syncedLyrics"].is_string()).or(near.first()).and_then(|x| pick(x)) }),
        };
        match r { Ok(w) => { let w = w.unwrap_or_default(); sqlx::query("INSERT INTO lyrics VALUES (?,?,?) ON CONFLICT DO UPDATE SET words = excluded.words, at = excluded.at").bind(id).bind(&w).bind(now()).execute(&app.db).await?; w } Err(e) => { tracing::debug!("lyrics for {artist}: {e:#}"); String::new() } }
    } };
    Ok(if timed(&found).len() > 1 || own.is_empty() && !found.is_empty() { say(&found, "LRCLIB") } else if !own.is_empty() { say(&own, "file") } else { json!({ "lines": [], "synced": false, "from": "" }) })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(id: i64, dir: &str, album: &str, by: &str, artist: &str, year: i64) -> Song { Song { id, dir: dir.into(), tags: Tags { title: format!("Song {id}"), artist: artist.into(), album: album.into(), by: by.into(), year: Some(year).filter(|y| *y > 0), ..Default::default() }, album: None, added: id } }
    fn made(v: Vec<Song>) -> Vec<(String, String, usize)> { group(v).into_iter().map(|a| (a.artist, a.title, a.songs.len())).collect() }
    #[test] fn sorts_songs_into_albums() {
        let a = |x: &str, y: &str, n: usize| (x.to_string(), y.to_string(), n);
        // Two discs, and guests that do not make it an album of several artists.
        assert_eq!(made(vec![song(1, "/m/A/One/CD1", "One", "", "A", 2000), song(2, "/m/A/One/CD2", "One", "", "A feat. B", 2000)]), [a("A", "One", 2)]);
        // One name, two albums.
        assert_eq!(made(vec![song(1, "/m/W/Blue", "Weezer", "Weezer", "Weezer", 1994), song(2, "/m/W/Green", "Weezer", "Weezer", "Weezer", 2001)]).len(), 2);
        // The same album in two folders, once without a year.
        assert_eq!(made(vec![song(1, "/m/x", "One", "A", "A", 1994), song(2, "/m/y", "one", "A", "A", 0)]), [a("A", "One", 2)]);
        assert_eq!(made(vec![song(1, "/m/Hits", "Hits", "", "A", 1999), song(2, "/m/Hits", "Hits", "", "B", 2003), song(3, "/m/Hits", "Hits", "", "C", 1980)]), [a(VARIOUS, "Hits", 3)]);
        // One folder with everything in it.
        assert_eq!(made(vec![song(1, "/m", "Greatest Hits", "Queen", "Queen", 1981), song(2, "/m", "Greatest Hits", "ABBA", "ABBA", 1975)]).len(), 2);
        // Only half of the files say who the album is by.
        assert_eq!(made(vec![song(1, "/m/T", "T", "Jay; Ye", "Jay; Ye", 2011), song(2, "/m/T", "T", "", "Jay", 2011)]), [a("Jay", "T", 2)]);
        assert_eq!(made(vec![song(1, "/m", "", "", "A", 0), song(2, "/m", "", "", "B", 0)]), [a("A", "Other songs", 1), a("B", "Other songs", 1)]);
    }
    #[test] fn finds_doubles() {
        let c = |id, number, title: &str, secs, worth| Copy { id, disc: 1, number, title: title.into(), secs, worth };
        assert_eq!(doubles(vec![c(1, 1, "amen", 134.0, (0, 0, 320)), c(2, 1, "amen", 133.9, (16, 44100, 900)), c(3, 2, "amen", 134.0, (0, 0, 320)), c(4, 1, "amen", 180.0, (0, 0, 320)), c(5, 3, "home", 60.0, (0, 0, 320)), c(6, 3, "home", 60.0, (0, 0, 320))]), [(1, 2), (6, 5)]);
    }
    #[test] fn goes_by_names_of_files() {
        let t = |dirs: &[&str], stem: &str| { let mut t = Tags::default(); from_path(&mut t, &dirs.iter().map(|d| d.to_string()).collect::<Vec<_>>(), stem); (t.artist, t.album, t.title, t.disc, t.number, t.year) };
        let w = |a: &str, b: &str, c: &str, d, n, y| (a.to_string(), b.to_string(), c.to_string(), d, n, y);
        assert_eq!(t(&["Daft Punk", "2001 - Discovery [FLAC]"], "01 - One More Time"), w("Daft Punk", "Discovery", "One More Time", 0, 1, Some(2001)));
        assert_eq!(t(&["Pink Floyd", "The Wall (1979)", "CD 2"], "03. Nobody Home"), w("Pink Floyd", "The Wall", "Nobody Home", 2, 3, Some(1979)));
        assert_eq!(t(&["Daft Punk - 2001 - Discovery"], "2-05 Voyager"), w("Daft Punk", "Discovery", "Voyager", 2, 5, Some(2001)));
        assert_eq!(t(&[], "Air - La Femme d'Argent"), w("Air", "", "La Femme d'Argent", 0, 0, None));
        assert_eq!(t(&["Prince", "1999"], "07 99 Problems"), w("Prince", "1999", "99 Problems", 0, 7, None));
    }
    #[test] fn knows_who_is_on_it() {
        assert_eq!(people("Simon & Garfunkel", "x"), "|simon and garfunkel|simon|garfunkel|");
        assert_eq!(people("Daft Punk", "Instant Crush (feat. Julian Casablancas)"), "|daft punk|julian casablancas|");
        assert_eq!(lead("Jay-Z ft. Alicia Keys"), "Jay-Z"); assert_eq!(lead("A; B"), "A"); assert_eq!(key("!!!"), "!!!");
        assert_eq!(plain("Discovery (Deluxe Edition) [2011 Remaster]"), "discovery");
    }
    #[test] fn reads_tags() {
        let (t, s) = read(&json!({ "format": { "format_name": "ogg", "duration": "61.5", "bit_rate": "128000" }, "streams": [{ "codec_type": "audio", "codec_name": "opus", "sample_rate": "48000", "channels": 2, "tags": { "TITLE": "T", "ARTIST": "A;B", "ALBUM_ARTIST": "A", "track": "3/12", "DISCNUMBER": "2", "DATE": "2004-05-01", "GENRE": "Rock; Pop", "R128_TRACK_GAIN": "-1280" } }] })).unwrap();
        assert_eq!((t.artist.as_str(), t.by.as_str(), t.number, t.of, t.disc, t.year, t.gain), ("A; B", "A", 3, 12, 2, Some(2004), Some(0.0))); assert_eq!(t.genres, ["Rock", "Pop"]); assert_eq!((s.format.as_str(), s.duration, s.kbps), ("opus", 61.5, 128));
        assert_eq!(format("flac", "ogg"), "flac-ogg"); assert_eq!(format("alac", "mov,mp4,m4a,3gp,3g2,mj2"), "alac");
        assert_eq!(measured("Summary:\n\n  Integrated loudness:\n    I:         -9.4 LUFS\n    Threshold: -19.5 LUFS\n"), Some(-9.4));
    }
    #[test] fn reads_timed_words() {
        let t = timed("[ar:X]\n[00:12.50]One\n[00:20.00][01:05.5]Again\n[00:15]<00:15.1>Two <00:15.9>words\nnothing");
        assert_eq!(t, [(12.5, "One".into()), (15.0, "Two words".into()), (20.0, "Again".into()), (65.5, "Again".into())]);
        assert!(timed("Plain\nwords").is_empty());
    }
}
