//! Radarr and Sonarr: the two programs that find and download what people ask for.
use std::{collections::HashMap, sync::{Arc, RwLock}, time::Duration};

use anyhow::{anyhow, bail};
use axum::{Json, extract::{Path, State}};
use reqwest::Method;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{app::{App, E, R, S}, auth::Admin};

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Arr { pub url: String, pub key: String, pub profile: i64, pub folder: String }
impl Arr { pub fn on(&self) -> bool { !self.url.is_empty() } }
#[derive(Clone, Copy, PartialEq)]
pub enum Which { Radarr, Sonarr }
impl Which {
    pub fn of(kind: &str) -> Self { if kind == "movie" { Which::Radarr } else { Which::Sonarr } }
    pub fn name(self) -> &'static str { match self { Which::Radarr => "Radarr", Which::Sonarr => "Sonarr" } }
    pub fn conf(self, app: &App) -> Arr { let s = app.settings(); match self { Which::Radarr => s.radarr, Which::Sonarr => s.sonarr } }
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
pub struct Queued { pub movie_id: i64, pub series_id: i64, pub season_number: Option<i64>, pub size: f64, pub sizeleft: f64, pub status: String, pub tracked_download_state: String, pub tracked_download_status: String, pub error_message: String, pub status_messages: Vec<Said>, pub download_id: String }
#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Said { pub messages: Vec<String> }
#[derive(Deserialize)]
struct Paged<T> { records: Vec<T> }

/// What the two programs have, as of the last look.
#[derive(Default)]
pub struct Known { pub movies: HashMap<i64, Movie>, pub shows: Vec<Series>, pub queue: [Vec<Queued>; 2], /// Why the last look failed
    pub trouble: [Option<String>; 2] }
impl Known { pub fn show(&self, tmdb: Option<i64>, tvdb: Option<i64>) -> Option<&Series> { self.shows.iter().find(|s| (s.tvdb_id > 0 && Some(s.tvdb_id) == tvdb) || (s.tmdb_id > 0 && Some(s.tmdb_id) == tmdb)) } }
#[derive(Default)]
pub struct Watch { known: RwLock<Arc<Known>>, /// Rings when there is a reason to look now
    pub look: tokio::sync::Notify, /// One request is made or answered at a time
    pub adding: tokio::sync::Mutex<()> }
impl Watch { pub fn known(&self) -> Arc<Known> { self.known.read().unwrap().clone() } }

pub async fn call(app: &App, w: Which, c: &Arr, method: Method, path: &str, query: &[(&str, &str)], body: Option<&Value>) -> anyhow::Result<Value> { ask(app, w, c, method, path, query, body, 30).await }
async fn ask<T: DeserializeOwned>(app: &App, w: Which, c: &Arr, method: Method, path: &str, query: &[(&str, &str)], body: Option<&Value>, secs: u64) -> anyhow::Result<T> {
    let n = w.name();
    if !c.on() { bail!("{n} is not connected."); }
    let mut r = app.http.request(method, format!("{}/api/v3{path}", c.url)).query(query).header("X-Api-Key", &c.key).timeout(Duration::from_secs(secs));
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

/// Both only ask their download programs once a minute. While someone waits, they are asked to look now.
pub async fn hurry(app: &App) {
    let one = async |w: Which| { let c = w.conf(app); if c.on() { let _ = call(app, w, &c, Method::POST, "/command", &[], Some(&json!({ "name": "RefreshMonitoredDownloads" }))).await; } };
    tokio::join!(one(Which::Radarr), one(Which::Sonarr));
}
/// Reads what both have and what is on its way.
pub async fn look(app: &App) -> Arc<Known> {
    async fn both<T: DeserializeOwned>(app: &App, w: Which, path: &str) -> anyhow::Result<(Vec<T>, Vec<Queued>)> {
        let c = w.conf(app); if !c.on() { return Ok((vec![], vec![])); }
        let (all, q) = tokio::join!(ask::<Vec<T>>(app, w, &c, Method::GET, path, &[], None, 60), ask::<Paged<Value>>(app, w, &c, Method::GET, "/queue", &[("pageSize", "1000")], None, 30));
        // What is empty may be left out or null, and one odd line should not hide the others.
        let q = q?.records.into_iter().filter_map(|mut r| { if let Some(o) = r.as_object_mut() { o.retain(|_, v| !v.is_null()); } serde_json::from_value(r).ok() }).collect();
        Ok((all?, q))
    }
    let (m, s) = tokio::join!(both::<Movie>(app, Which::Radarr, "/movie"), both::<Series>(app, Which::Sonarr, "/series"));
    let old = app.arr.known(); let mut k = Known::default();
    match m { Ok((all, q)) => { k.movies = all.into_iter().map(|m| (m.tmdb_id, m)).collect(); k.queue[0] = q; } Err(e) => { k.movies = old.movies.clone(); k.trouble[0] = Some(e.to_string()); } }
    match s { Ok((all, q)) => { k.shows = all; k.queue[1] = q; } Err(e) => { k.shows = old.shows.clone(); k.trouble[1] = Some(e.to_string()); } }
    for i in 0..2 { if let Some(t) = &k.trouble[i] && old.trouble[i].as_ref() != Some(t) { tracing::warn!("requests: {t}"); } }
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

/* ---------- For the owner ---------- */

/// The choices a program offers. Fails when it cannot be used, so this is also the test.
async fn offers(app: &App, w: Which, c: &Arr) -> anyhow::Result<Value> {
    let st = call(app, w, c, Method::GET, "/system/status", &[], None).await?;
    match st["appName"].as_str() { Some(n) if n == w.name() => {} Some(n) if n.len() < 20 => bail!("That is {n}, not {}.", w.name()), _ => bail!("Something answers at that address, but it is not {}.", w.name()) }
    let (p, f) = tokio::try_join!(call(app, w, c, Method::GET, "/qualityprofile", &[], None), call(app, w, c, Method::GET, "/rootfolder", &[], None))?;
    let profiles: Vec<Value> = p.as_array().into_iter().flatten().map(|x| json!({ "id": x["id"], "name": x["name"] })).collect();
    let folders: Vec<Value> = f.as_array().into_iter().flatten().map(|x| json!({ "path": x["path"], "free": x["freeSpace"] })).collect();
    Ok(json!({ "version": st["version"], "profiles": profiles, "folders": folders }))
}
async fn about(app: &App, w: Which) -> Value {
    let c = w.conf(app); if !c.on() { return json!({ "on": false }); }
    let mut v = json!({ "on": true, "url": c.url, "profile": c.profile, "folder": c.folder, "profiles": [], "folders": [], "error": null });
    match offers(app, w, &c).await { Ok(o) => for k in ["version", "profiles", "folders"] { v[k] = o[k].clone(); }, Err(e) => v["error"] = json!(e.to_string()) }
    v
}
pub async fn list(State(app): S, _: Admin) -> R<Json<Value>> { let (r, s) = tokio::join!(about(&app, Which::Radarr), about(&app, Which::Sonarr)); Ok(Json(json!({ "radarr": r, "sonarr": s }))) }
/// Most people run these next to Mako, so the address can be offered.
pub async fn find(State(app): S, _: Admin) -> R<Json<Value>> {
    async fn at(app: &App, hosts: &[String], port: u16) -> Option<String> {
        futures::future::join_all(hosts.iter().map(async |h| {
            let u = format!("http://{h}:{port}");
            let r = app.http.get(format!("{u}/ping")).timeout(Duration::from_secs(3)).send().await.ok()?;
            r.json::<Value>().await.ok().filter(|v| v["status"] == "OK").map(|_| u)
        })).await.into_iter().flatten().next()
    }
    let h = |own: &str| ["localhost", own, "host.docker.internal", "172.17.0.1"].map(String::from);
    let (a, b) = (h("radarr"), h("sonarr"));
    let (r, s) = tokio::join!(at(&app, &a, 7878), at(&app, &b, 8989));
    Ok(Json(json!({ "radarr": r, "sonarr": s })))
}
#[derive(Deserialize)]
pub struct Edit { url: Option<String>, key: Option<String>, profile: Option<i64>, folder: Option<String> }
fn which(n: &str) -> R<Which> { match n { "radarr" => Ok(Which::Radarr), "sonarr" => Ok(Which::Sonarr), _ => Err(E::not_found()) } }
async fn store(app: &App, w: Which, c: Arr) -> R<()> { let mut s = app.settings(); match w { Which::Radarr => s.radarr = c, Which::Sonarr => s.sonarr = c } app.save_settings(s).await?; app.arr.look.notify_one(); Ok(()) }
pub async fn edit(State(app): S, _: Admin, Path(n): Path<String>, Json(b): Json<Edit>) -> R<Json<Value>> {
    let w = which(&n)?; let old = w.conf(&app); let mut c = old.clone();
    if let Some(u) = b.url {
        let u = u.trim().trim_end_matches('/'); if u.is_empty() { return Err(E::bad(format!("Enter the address of {}.", w.name()))); }
        let u = if u.contains("://") { u.to_string() } else { format!("http://{u}") };
        if !(u.starts_with("http://") || u.starts_with("https://")) || reqwest::Url::parse(&u).is_err() { return Err(E::bad("Enter an address such as http://192.168.1.20:7878.")); }
        // A saved key only goes to the address it was entered for.
        if u != old.url && b.key.as_deref().is_none_or(|k| k.trim().is_empty()) { return Err(E::bad(format!("Enter the API key of {}.", w.name()))); }
        c.url = u;
    }
    if let Some(k) = b.key.filter(|k| !k.trim().is_empty()) { c.key = k.trim().into(); }
    if !c.on() { return Err(E::bad(format!("{} is not connected.", w.name()))); }
    if c.key.is_empty() { return Err(E::bad(format!("Enter the API key of {}.", w.name()))); }
    if c.key.chars().any(|x| !x.is_ascii_graphic()) { return Err(E::bad("That does not look like an API key.")); }
    if let Some(p) = b.profile { c.profile = p; }
    if let Some(f) = b.folder { c.folder = f; }
    let o = offers(&app, w, &c).await.map_err(|e| E::bad(e.to_string()))?;
    // Something sensible is chosen to begin with; the owner can pick another.
    let profiles = o["profiles"].as_array().unwrap();
    if !profiles.iter().any(|p| p["id"] == c.profile) { c.profile = profiles.iter().find(|p| p["name"].as_str().is_some_and(|n| n.contains("1080"))).or(profiles.first()).and_then(|p| p["id"].as_i64()).ok_or_else(|| E::bad(format!("{} has no quality profile yet.", w.name())))?; }
    let folders = o["folders"].as_array().unwrap();
    if !folders.iter().any(|f| f["path"] == c.folder.as_str()) { c.folder = folders.first().and_then(|f| f["path"].as_str()).ok_or_else(|| E::bad(format!("{0} has no folder to save in yet. Add a root folder in {0} first.", w.name())))?.into(); }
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
}
