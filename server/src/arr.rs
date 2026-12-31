//! Radarr, Sonarr and Lidarr: the programs that find and download what people ask for.
use std::{collections::HashMap, sync::{Arc, RwLock}, time::Duration};

use anyhow::{anyhow, bail};
use axum::{Json, extract::{Path, State}};
use reqwest::Method;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{app::{App, E, R, S}, auth::Admin};

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Arr { pub url: String, pub key: String, pub profile: i64, /// Only Lidarr has these: which kinds of releases count for an artist
    pub releases: i64, pub folder: String }
impl Arr { pub fn on(&self) -> bool { !self.url.is_empty() } }
#[derive(Clone, Copy, PartialEq)]
pub enum Which { Radarr, Sonarr, Lidarr }
pub const EVERY: [Which; 3] = [Which::Radarr, Which::Sonarr, Which::Lidarr];
impl Which {
    pub fn of(kind: &str) -> Self { match kind { "movie" => Which::Radarr, "show" => Which::Sonarr, _ => Which::Lidarr } }
    pub fn name(self) -> &'static str { match self { Which::Radarr => "Radarr", Which::Sonarr => "Sonarr", Which::Lidarr => "Lidarr" } }
    /// What people ask it for.
    pub fn finds(self) -> &'static str { match self { Which::Radarr => "movies", Which::Sonarr => "shows", Which::Lidarr => "music" } }
    /// The kind of library its downloads belong in.
    pub fn library(self) -> &'static str { match self { Which::Radarr => "movie", Which::Sonarr => "show", Which::Lidarr => "music" } }
    fn port(self) -> u16 { match self { Which::Radarr => 7878, Which::Sonarr => 8989, Which::Lidarr => 8686 } }
    fn api(self) -> &'static str { if self == Which::Lidarr { "v1" } else { "v3" } }
    pub fn conf(self, app: &App) -> Arr { let s = app.settings(); match self { Which::Radarr => s.radarr, Which::Sonarr => s.sonarr, Which::Lidarr => s.lidarr } }
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Movie { pub id: i64, pub tmdb_id: i64, pub has_file: bool, pub monitored: bool, pub is_available: bool, pub digital_release: Option<String>, pub physical_release: Option<String>, pub in_cinemas: Option<String> }
#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Counts { pub episode_file_count: i64, pub episode_count: i64, pub total_episode_count: i64, pub next_airing: Option<String> }
#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Season { pub season_number: i64, pub monitored: bool, pub statistics: Counts }
#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Series { pub id: i64, pub tvdb_id: i64, pub tmdb_id: i64, pub monitored: bool, pub seasons: Vec<Season> }
impl Series { pub fn season(&self, n: i64) -> Option<&Season> { self.seasons.iter().find(|s| s.season_number == n) } }
#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Pressed { pub track_file_count: i64, pub track_count: i64, pub total_track_count: i64 }
/// An album in Lidarr. Its own number there, and the one MusicBrainz gave it.
#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Record { pub id: i64, pub artist_id: i64, pub foreign_album_id: String, pub monitored: bool, pub release_date: Option<String>, pub statistics: Pressed }
impl Record { /// Every song of it is there, as far as Lidarr goes.
    pub fn whole(&self) -> bool { let s = &self.statistics; s.track_file_count > 0 && s.track_file_count >= s.track_count.max(s.total_track_count) } }
#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Queued { pub movie_id: i64, pub series_id: i64, pub album_id: i64, pub season_number: Option<i64>, pub size: f64, pub sizeleft: f64, pub status: String, pub tracked_download_state: String, pub tracked_download_status: String, pub error_message: String, pub status_messages: Vec<Said>, pub download_id: String }
#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Said { pub messages: Vec<String> }
#[derive(Deserialize)]
struct Paged<T> { records: Vec<T> }

/// What the programs have, as of the last look. A music collection is too large to read each time, so of that only what people asked for.
#[derive(Default)]
pub struct Known { pub movies: HashMap<i64, Movie>, pub shows: Vec<Series>, pub albums: HashMap<String, Record>, /// By program, as they are listed in `Which`
    pub queue: [Vec<Queued>; 3], /// Why the last look failed
    pub trouble: [Option<String>; 3] }
impl Known { pub fn show(&self, tmdb: Option<i64>, tvdb: Option<i64>) -> Option<&Series> { self.shows.iter().find(|s| (s.tvdb_id > 0 && Some(s.tvdb_id) == tvdb) || (s.tmdb_id > 0 && Some(s.tmdb_id) == tmdb)) }
    /// Both numbers of a show, where Sonarr knows the other one.
    pub fn both(&self, tmdb: Option<i64>, tvdb: Option<i64>) -> (Option<i64>, Option<i64>) { match self.show(tmdb, tvdb) { Some(s) => (tmdb.or(Some(s.tmdb_id).filter(|n| *n > 0)), tvdb.or(Some(s.tvdb_id).filter(|n| *n > 0))), None => (tmdb, tvdb) } }
}
#[derive(Default)]
pub struct Watch { known: RwLock<Arc<Known>>, /// Rings when there is a reason to look now
    pub look: tokio::sync::Notify, /// One request is made or answered at a time
    pub adding: tokio::sync::Mutex<()> }
impl Watch { pub fn known(&self) -> Arc<Known> { self.known.read().unwrap().clone() } }

pub async fn call(app: &App, w: Which, c: &Arr, method: Method, path: &str, query: &[(&str, &str)], body: Option<&Value>) -> anyhow::Result<Value> { ask(app, w, c, method, path, query, body, 30).await }
async fn ask<T: DeserializeOwned>(app: &App, w: Which, c: &Arr, method: Method, path: &str, query: &[(&str, &str)], body: Option<&Value>, secs: u64) -> anyhow::Result<T> {
    let n = w.name();
    if !c.on() { bail!("{n} is not connected."); }
    let mut r = app.http.request(method, format!("{}/api/{}{path}", c.url, w.api())).query(query).header("X-Api-Key", &c.key).timeout(Duration::from_secs(secs));
    if let Some(b) = body { r = r.json(b); }
    let r = r.send().await.map_err(|e| if e.is_timeout() { anyhow!("{n} took too long to answer.") } else { anyhow!("{n} does not answer at its address.") })?;
    let st = r.status();
    if st == 401 || st == 403 { bail!("{n} did not accept the API key."); }
    let raw = r.bytes().await.map_err(|_| anyhow!("{n} stopped answering."))?;
    if st.is_success() { return serde_json::from_slice(&raw).map_err(|_| anyhow!("Something answers at that address, but it is not {n}.")); }
    let v: Value = serde_json::from_slice(&raw).unwrap_or_default();
    let said = v[0]["errorMessage"].as_str().or(v["message"].as_str()).unwrap_or("").trim().trim_end_matches('.');
    if said.is_empty() { bail!("{n} answered with an error ({}).", st.as_u16()) } else { bail!("{n} says: {said}.") }
}

/// They only ask their download programs once a minute. While someone waits, they are asked to look now.
pub async fn hurry(app: &App) {
    let one = async |w: Which| { let c = w.conf(app); if c.on() { let _ = call(app, w, &c, Method::POST, "/command", &[], Some(&json!({ "name": "RefreshMonitoredDownloads" }))).await; } };
    tokio::join!(one(Which::Radarr), one(Which::Sonarr), one(Which::Lidarr));
}
/// Nothing in it may be null, and one odd line should not hide the others.
fn lines<T: DeserializeOwned>(v: impl IntoIterator<Item = Value>) -> Vec<T> { v.into_iter().filter_map(|mut r| { if let Some(o) = r.as_object_mut() { o.retain(|_, v| !v.is_null()); } serde_json::from_value(r).ok() }).collect() }
/// An album in Lidarr, by its number at MusicBrainz.
pub async fn record(app: &App, c: &Arr, id: &str) -> anyhow::Result<Option<Record>> { Ok(lines(ask::<Vec<Value>>(app, Which::Lidarr, c, Method::GET, "/album", &[("foreignAlbumId", id)], None, 30).await?).into_iter().next()) }
/// Everything Lidarr has of an artist, and the artist's number there. Nothing when it does not know them yet.
pub async fn records(app: &App, c: &Arr, artist: &str) -> anyhow::Result<Option<(Value, Vec<Record>)>> {
    let a = ask::<Vec<Value>>(app, Which::Lidarr, c, Method::GET, "/artist", &[("mbId", artist)], None, 30).await?;
    let Some(a) = a.into_iter().next() else { return Ok(None) }; let id = a["id"].to_string();
    Ok(Some((a, lines(ask::<Vec<Value>>(app, Which::Lidarr, c, Method::GET, "/album", &[("artistId", &id)], None, 30).await?))))
}
/// Reads what they have and what is on its way. `albums` are the ones people asked for.
pub async fn look(app: &App, albums: &[String]) -> Arc<Known> {
    async fn line(app: &App, w: Which, c: &Arr) -> anyhow::Result<Vec<Queued>> { Ok(lines(ask::<Paged<Value>>(app, w, c, Method::GET, "/queue", &[("pageSize", "1000")], None, 30).await?.records)) }
    async fn both<T: DeserializeOwned>(app: &App, w: Which, path: &str) -> anyhow::Result<(Vec<T>, Vec<Queued>)> {
        let c = w.conf(app); if !c.on() { return Ok((vec![], vec![])); }
        let (all, q) = tokio::join!(ask::<Vec<T>>(app, w, &c, Method::GET, path, &[], None, 60), line(app, w, &c));
        Ok((all?, q?))
    }
    let music = async {
        let c = Which::Lidarr.conf(app); if !c.on() { return anyhow::Ok((HashMap::new(), vec![])); }
        // The queue first: it also tells whether Lidarr is there at all.
        let q = line(app, Which::Lidarr, &c).await?;
        let mut all = HashMap::new();
        for some in albums.chunks(6) { for (id, r) in some.iter().zip(futures::future::join_all(some.iter().map(|id| record(app, &c, id))).await) { if let Some(r) = r? { all.insert(id.clone(), r); } } }
        Ok((all, q))
    };
    let (m, s, a) = tokio::join!(both::<Movie>(app, Which::Radarr, "/movie"), both::<Series>(app, Which::Sonarr, "/series"), music);
    let old = app.arr.known(); let mut k = Known::default();
    match m { Ok((all, q)) => { k.movies = all.into_iter().map(|m| (m.tmdb_id, m)).collect(); k.queue[0] = q; } Err(e) => { k.movies = old.movies.clone(); k.trouble[0] = Some(e.to_string()); } }
    match s { Ok((all, q)) => { k.shows = all; k.queue[1] = q; } Err(e) => { k.shows = old.shows.clone(); k.trouble[1] = Some(e.to_string()); } }
    match a { Ok((all, q)) => { k.albums = all; k.queue[2] = q; } Err(e) => { k.albums = old.albums.clone(); k.trouble[2] = Some(e.to_string()); } }
    for i in 0..3 { if let Some(t) = &k.trouble[i] && old.trouble[i].as_ref() != Some(t) { tracing::warn!("requests: {t}"); } }
    let k = Arc::new(k); *app.arr.known.write().unwrap() = k.clone(); k
}

/// Tells Radarr to find a movie, or adds it there first.
pub async fn want_movie(app: &App, tmdb: i64) -> anyhow::Result<()> {
    let (w, c) = (Which::Radarr, Which::Radarr.conf(app)); let id = tmdb.to_string();
    let there = call(app, w, &c, Method::GET, "/movie", &[("tmdbId", &id)], None).await?;
    if let Some(mut m) = there.as_array().and_then(|a| a.first()).cloned() {
        if m["hasFile"] == true { return Ok(()); }
        let mid = m["id"].clone();
        if m["monitored"] != true { m["monitored"] = json!(true); call(app, w, &c, Method::PUT, &format!("/movie/{mid}"), &[], Some(&m)).await?; }
        call(app, w, &c, Method::POST, "/command", &[], Some(&json!({ "name": "MoviesSearch", "movieIds": [mid] }))).await?;
        return Ok(());
    }
    let mut m = call(app, w, &c, Method::GET, "/movie/lookup/tmdb", &[("tmdbId", &id)], None).await?;
    if m["tmdbId"].as_i64() != Some(tmdb) { bail!("Radarr does not know this movie."); }
    if let Some(o) = m.as_object_mut() { o.remove("id"); o.remove("movieFileId"); }
    for (k, v) in [("qualityProfileId", json!(c.profile)), ("rootFolderPath", json!(c.folder)), ("monitored", json!(true)), ("minimumAvailability", json!("released")), ("addOptions", json!({ "searchForMovie": true }))] { m[k] = v; }
    call(app, w, &c, Method::POST, "/movie", &[], Some(&m)).await.map(|_| ())
}
/// Which seasons Sonarr should look for: those it already does, and the new ones. Says whether that is all of them.
fn choose(seasons: &mut Value, want: &[i64], keep: bool) -> bool {
    let mut all = true;
    for s in seasons.as_array_mut().into_iter().flatten() {
        let n = s["seasonNumber"].as_i64().unwrap_or(0); let on = want.contains(&n) || (keep && s["monitored"] == true);
        s["monitored"] = json!(on); if n > 0 && !on { all = false; }
    }
    all
}
pub async fn want_show(app: &App, tmdb: Option<i64>, tvdb: Option<i64>, want: &[i64]) -> anyhow::Result<i64> {
    let (w, c) = (Which::Sonarr, Which::Sonarr.conf(app));
    let mut hit = None;
    for term in [tvdb.map(|t| format!("tvdb:{t}")), tmdb.map(|t| format!("tmdb:{t}"))].into_iter().flatten() {
        let v = call(app, w, &c, Method::GET, "/series/lookup", &[("term", &term)], None).await?;
        hit = v.as_array().and_then(|a| a.iter().find(|x| x["tvdbId"].as_i64().is_some_and(|i| i > 0 && tvdb.is_none_or(|t| t == i)))).cloned();
        if hit.is_some() { break; }
    }
    let mut s = hit.ok_or_else(|| anyhow!("Sonarr does not know this show."))?;
    let tvdb = s["tvdbId"].as_i64().unwrap_or(0); let id = tvdb.to_string();
    let there = call(app, w, &c, Method::GET, "/series", &[("tvdbId", &id)], None).await?;
    if let Some(mut old) = there.as_array().and_then(|a| a.first()).cloned() {
        let sid = old["id"].clone(); let all = choose(&mut old["seasons"], want, true);
        old["monitored"] = json!(true); if all { old["monitorNewItems"] = json!("all"); }
        call(app, w, &c, Method::PUT, &format!("/series/{sid}"), &[], Some(&old)).await?;
        for n in want { call(app, w, &c, Method::POST, "/command", &[], Some(&json!({ "name": "SeasonSearch", "seriesId": sid, "seasonNumber": n }))).await?; }
        return Ok(tvdb);
    }
    if let Some(o) = s.as_object_mut() { o.remove("id"); }
    let all = choose(&mut s["seasons"], want, false);
    for (k, v) in [("qualityProfileId", json!(c.profile)), ("rootFolderPath", json!(c.folder)), ("monitored", json!(true)), ("seasonFolder", json!(true)), ("monitorNewItems", json!(if all { "all" } else { "none" })), ("addOptions", json!({ "searchForMissingEpisodes": true }))] { s[k] = v; }
    call(app, w, &c, Method::POST, "/series", &[], Some(&s)).await?;
    Ok(tvdb)
}

/// Whether Lidarr should know nothing about an artist, what it is told about them. `all`: what they bring out later is wanted too.
fn new_artist(a: &mut Value, c: &Arr, albums: &[String], all: bool) {
    if let Some(o) = a.as_object_mut() { o.remove("id"); o.remove("path"); }
    // Only what was asked for is looked for, however much there is by them. With "monitor": "none" next to the list, Lidarr would switch the artist off.
    for (k, v) in [("qualityProfileId", json!(c.profile)), ("metadataProfileId", json!(c.releases)), ("rootFolderPath", json!(c.folder)), ("monitored", json!(true)), ("monitorNewItems", json!(if all { "new" } else { "none" })), ("addOptions", json!({ "albumsToMonitor": albums, "searchForMissingAlbums": true }))] { a[k] = v; }
}
/// Adds an album to Lidarr, with its artist when that one is new there. `albums` is everything that is wanted by them.
async fn add_album(app: &App, c: &Arr, id: &str, albums: &[String], all: bool) -> anyhow::Result<()> {
    let w = Which::Lidarr;
    let v = call(app, w, c, Method::GET, "/album/lookup", &[("term", &format!("lidarr:{id}"))], None).await?;
    let mut a = v.as_array().and_then(|a| a.first()).filter(|a| a["foreignAlbumId"].is_string() && a["artist"].is_object()).cloned().ok_or_else(|| anyhow!("Lidarr does not know this album."))?;
    if let Some(o) = a.as_object_mut() { o.remove("id"); }
    if a["artist"]["id"].as_i64().unwrap_or(0) == 0 { new_artist(&mut a["artist"], c, albums, all); }
    a["monitored"] = json!(true); a["addOptions"] = json!({ "searchForNewAlbum": true });
    call(app, w, c, Method::POST, "/album", &[], Some(&a)).await.map(|_| ())
}
/// Has Lidarr look for albums it knows.
async fn seek(app: &App, c: &Arr, of: &[&Record]) -> anyhow::Result<()> {
    let w = Which::Lidarr; let of: Vec<&&Record> = of.iter().filter(|r| !r.whole()).collect(); let ids: Vec<i64> = of.iter().map(|r| r.id).collect();
    let Some(first) = of.first() else { return Ok(()) };
    // Nothing is found for an artist that is switched off there.
    let mut a = call(app, w, c, Method::GET, &format!("/artist/{}", first.artist_id), &[], None).await?;
    if a["monitored"] != true { a["monitored"] = json!(true); call(app, w, c, Method::PUT, &format!("/artist/{}", first.artist_id), &[], Some(&a)).await?; }
    if of.iter().any(|r| !r.monitored) { call(app, w, c, Method::PUT, "/album/monitor", &[], Some(&json!({ "albumIds": ids, "monitored": true }))).await?; }
    call(app, w, c, Method::POST, "/command", &[], Some(&json!({ "name": "AlbumSearch", "albumIds": ids }))).await.map(|_| ())
}
/// Tells Lidarr to find albums by one artist. Those it cannot take at once follow with `mend`, because it first reads up on an artist that is new to it.
pub async fn want_albums(app: &App, artist: Option<&str>, albums: &[String], all: bool) -> anyhow::Result<()> {
    let c = Which::Lidarr.conf(app); let Some(first) = albums.first() else { bail!("There is nothing to look for.") };
    let known = match artist { Some(a) if albums.len() > 1 => records(app, &c, a).await?, _ => None };
    if let Some((mut a, there)) = known {
        if all && a["monitorNewItems"] == "none" { a["monitorNewItems"] = json!("new"); a["monitored"] = json!(true); call(app, Which::Lidarr, &c, Method::PUT, &format!("/artist/{}", a["id"]), &[], Some(&a)).await?; }
        let have: Vec<&Record> = there.iter().filter(|r| albums.contains(&r.foreign_album_id)).collect();
        if have.is_empty() { return add_album(app, &c, first, albums, all).await; }
        return seek(app, &c, &have).await;
    }
    match record(app, &c, first).await? { Some(r) => seek(app, &c, &[&r]).await, None => add_album(app, &c, first, albums, all).await }
}
/// Adds what is missing from a request a moment after it was made, and switches on what is off.
pub async fn mend(app: &App, albums: &[String], known: &Known) -> anyhow::Result<()> {
    let c = Which::Lidarr.conf(app); let off: Vec<&Record> = albums.iter().filter_map(|a| known.albums.get(a)).filter(|r| !r.monitored).collect();
    if !off.is_empty() { seek(app, &c, &off).await?; }
    for id in albums.iter().filter(|a| !known.albums.contains_key(*a)).take(8) { add_album(app, &c, id, albums, false).await?; }
    Ok(())
}

/* ---------- For the owner ---------- */

/// The choices a program offers. Fails when it cannot be used, so this is also the test.
async fn offers(app: &App, w: Which, c: &Arr) -> anyhow::Result<Value> {
    let st = call(app, w, c, Method::GET, "/system/status", &[], None).await.map_err(|e| if e.to_string().ends_with("(404).") { anyhow!("Something answers at that address, but it is not {}.", w.name()) } else { e })?;
    match st["appName"].as_str() { Some(n) if n == w.name() => {} Some(n) if n.len() < 20 => bail!("That is {n}, not {}.", w.name()), _ => bail!("Something answers at that address, but it is not {}.", w.name()) }
    let (p, f) = tokio::try_join!(call(app, w, c, Method::GET, "/qualityprofile", &[], None), call(app, w, c, Method::GET, "/rootfolder", &[], None))?;
    let profiles: Vec<Value> = p.as_array().into_iter().flatten().map(|x| json!({ "id": x["id"], "name": x["name"] })).collect();
    // Lidarr keeps a choice for each folder, which is as good a beginning as any.
    let folders: Vec<Value> = f.as_array().into_iter().flatten().map(|x| json!({ "path": x["path"], "free": x["freeSpace"], "profile": x["defaultQualityProfileId"], "releases": x["defaultMetadataProfileId"] })).collect();
    let mut o = json!({ "version": st["version"], "profiles": profiles, "folders": folders });
    if w == Which::Lidarr { o["releaseKinds"] = call(app, w, c, Method::GET, "/metadataprofile", &[], None).await?.as_array().into_iter().flatten().filter(|x| x["name"] != "None").map(|x| json!({ "id": x["id"], "name": x["name"] })).collect(); }
    Ok(o)
}
async fn about(app: &App, w: Which) -> Value {
    let c = w.conf(app); if !c.on() { return json!({ "on": false }); }
    let mut v = json!({ "on": true, "url": c.url, "profile": c.profile, "folder": c.folder, "profiles": [], "folders": [], "error": null });
    if w == Which::Lidarr { v["releases"] = json!(c.releases); v["releaseKinds"] = json!([]); }
    match offers(app, w, &c).await { Ok(o) => for (k, x) in o.as_object().unwrap() { v[k] = x.clone(); }, Err(e) => v["error"] = json!(e.to_string()) }
    v
}
pub async fn list(State(app): S, _: Admin) -> R<Json<Value>> { let (r, s, l) = tokio::join!(about(&app, Which::Radarr), about(&app, Which::Sonarr), about(&app, Which::Lidarr)); Ok(Json(json!({ "radarr": r, "sonarr": s, "lidarr": l }))) }
/// Most people run these next to Mako, so the address can be offered.
pub async fn find(State(app): S, _: Admin) -> R<Json<Value>> {
    async fn at(app: &App, w: Which) -> Option<String> {
        let own = w.name().to_lowercase();
        futures::future::join_all(["localhost", &own, "host.docker.internal", "172.17.0.1"].map(async |h| {
            let u = format!("http://{h}:{}", w.port());
            let r = app.http.get(format!("{u}/ping")).timeout(Duration::from_secs(3)).send().await.ok()?;
            r.json::<Value>().await.ok().filter(|v| v["status"] == "OK").map(|_| u)
        })).await.into_iter().flatten().next()
    }
    let (r, s, l) = tokio::join!(at(&app, Which::Radarr), at(&app, Which::Sonarr), at(&app, Which::Lidarr));
    Ok(Json(json!({ "radarr": r, "sonarr": s, "lidarr": l })))
}
#[derive(Deserialize)]
pub struct Edit { url: Option<String>, key: Option<String>, profile: Option<i64>, releases: Option<i64>, folder: Option<String> }
fn which(n: &str) -> R<Which> { EVERY.into_iter().find(|w| w.name().to_lowercase() == n).ok_or_else(E::not_found) }
async fn store(app: &App, w: Which, c: Arr) -> R<()> { let _one = app.saving.lock().await; let mut s = app.settings(); match w { Which::Radarr => s.radarr = c, Which::Sonarr => s.sonarr = c, Which::Lidarr => s.lidarr = c } app.save_settings(s).await?; app.arr.look.notify_one(); Ok(()) }
pub async fn edit(State(app): S, _: Admin, Path(n): Path<String>, Json(b): Json<Edit>) -> R<Json<Value>> {
    let w = which(&n)?; let old = w.conf(&app); let mut c = old.clone();
    if let Some(u) = b.url {
        let u = u.trim().trim_end_matches('/'); if u.is_empty() { return Err(E::bad(format!("Enter the address of {}.", w.name()))); }
        let u = if u.contains("://") { u.to_string() } else { format!("http://{u}") };
        if !(u.starts_with("http://") || u.starts_with("https://")) || reqwest::Url::parse(&u).is_err() { return Err(E::bad(format!("Enter an address such as http://192.168.1.20:{}.", w.port()))); }
        // A saved key only goes to the address it was entered for.
        if u != old.url && b.key.as_deref().is_none_or(|k| k.trim().is_empty()) { return Err(E::bad(format!("Enter the API key of {}.", w.name()))); }
        c.url = u;
    }
    if let Some(k) = b.key.filter(|k| !k.trim().is_empty()) { c.key = k.trim().into(); }
    if !c.on() { return Err(E::bad(format!("{} is not connected.", w.name()))); }
    if c.key.is_empty() { return Err(E::bad(format!("Enter the API key of {}.", w.name()))); }
    if c.key.chars().any(|x| !x.is_ascii_graphic()) { return Err(E::bad("That does not look like an API key.")); }
    if let Some(p) = b.profile { c.profile = p; }
    if let Some(r) = b.releases { c.releases = r; }
    if let Some(f) = b.folder { c.folder = f; }
    let o = offers(&app, w, &c).await.map_err(|e| E::bad(e.to_string()))?;
    // Something sensible is chosen to begin with; the owner can pick another.
    let folders = o["folders"].as_array().unwrap();
    if !folders.iter().any(|f| f["path"] == c.folder.as_str()) { c.folder = folders.first().and_then(|f| f["path"].as_str()).ok_or_else(|| E::bad(format!("{0} has no folder to save in yet. Add a root folder in {0} first.", w.name())))?.into(); }
    let own = folders.iter().find(|f| f["path"] == c.folder.as_str()).cloned().unwrap_or_default();
    // The one it is set to, the folder's own, the likeliest, or the first.
    let pick = |all: &Value, now: i64, own: &Value, likely: &str| { let all = all.as_array()?; let id = |p: &Value| p["id"].as_i64(); all.iter().find(|p| p["id"] == now).or(all.iter().find(|p| p["id"] == *own)).or(all.iter().find(|p| p["name"].as_str().is_some_and(|n| n.contains(likely)))).or(all.first()).and_then(id) };
    c.profile = pick(&o["profiles"], c.profile, &own["profile"], if w == Which::Lidarr { "Standard" } else { "1080" }).ok_or_else(|| E::bad(format!("{} has no quality profile yet.", w.name())))?;
    if w == Which::Lidarr { c.releases = pick(&o["releaseKinds"], c.releases, &own["releases"], "Standard").ok_or_else(|| E::bad("Lidarr has no metadata profile yet."))?; }
    store(&app, w, c).await?;
    Ok(Json(json!({})))
}
pub async fn remove(State(app): S, _: Admin, Path(n): Path<String>) -> R<Json<Value>> { store(&app, which(&n)?, Arr::default()).await?; Ok(Json(json!({}))) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn seasons() {
        let fresh = || json!([{ "seasonNumber": 0, "monitored": true }, { "seasonNumber": 1, "monitored": true }, { "seasonNumber": 2, "monitored": false }]);
        let on = |v: &Value| v.as_array().unwrap().iter().filter(|s| s["monitored"] == true).map(|s| s["seasonNumber"].as_i64().unwrap()).collect::<Vec<_>>();
        let mut v = fresh(); assert!(!choose(&mut v, &[2], false)); assert_eq!(on(&v), [2]);
        let mut v = fresh(); assert!(choose(&mut v, &[2], true)); assert_eq!(on(&v), [0, 1, 2]);
        let mut v = fresh(); assert!(choose(&mut v, &[1, 2], false)); assert_eq!(on(&v), [1, 2]);
    }
    #[test] fn new_artists() {
        let mut a = json!({ "artistName": "X", "foreignArtistId": "m", "path": null, "id": 0 }); let c = Arr { url: "u".into(), key: "k".into(), profile: 3, releases: 2, folder: "/music".into() };
        new_artist(&mut a, &c, &["one".into()], false);
        assert_eq!((&a["qualityProfileId"], &a["metadataProfileId"], &a["rootFolderPath"], &a["monitorNewItems"]), (&json!(3), &json!(2), &json!("/music"), &json!("none")));
        assert_eq!(a["addOptions"]["albumsToMonitor"], json!(["one"])); assert!(a.get("id").is_none() && a.get("path").is_none()); assert_eq!(a["artistName"], "X");
    }
    #[test] fn odd_lines() {
        let v: Vec<Queued> = lines([json!({ "albumId": 4, "errorMessage": null, "size": 9.0 }), json!({ "albumId": "x" })]); assert_eq!(v.len(), 1); assert_eq!(v[0].album_id, 4);
        let whole = |f, n, all| Record { statistics: Pressed { track_file_count: f, track_count: n, total_track_count: all }, ..Default::default() }.whole();
        assert!(whole(10, 10, 10)); assert!(!whole(0, 0, 10)); assert!(!whole(3, 3, 10)); assert!(!whole(0, 0, 0));
    }
}
