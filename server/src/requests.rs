//! What people ask for, from the question to the moment it can be watched.
use std::{sync::Arc, time::Duration};

use axum::{Json, extract::{Path, State}};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::{app::{App, E, R, S, now}, arr::{self, Known, Queued, Which}, auth::{Admin, User}, discover::{self, Shelf, kind_of, numbers, reference}};

#[derive(FromRow, Clone, Debug)]
pub struct Req { pub id: i64, pub user_id: i64, pub kind: String, pub tmdb: Option<i64>, pub tvdb: Option<i64>, pub title: String, pub year: Option<i64>, pub poster: Option<String>, pub backdrop: Option<String>, pub seasons: Option<String>, pub state: String, pub stage: String, pub detail: String, pub progress: Option<f64>, pub note: String, pub created: i64, pub updated: i64, #[sqlx(default)] pub who: String, #[sqlx(default)] pub hue: i64, #[sqlx(default)] pub face: String }
impl Req {
    pub fn is(&self, kind: &str, tmdb: Option<i64>, tvdb: Option<i64>) -> bool { self.kind == kind && ((self.tmdb.is_some() && self.tmdb == tmdb) || (self.tvdb.is_some() && self.tvdb == tvdb)) }
    fn list(&self) -> Vec<i64> { self.seasons.as_deref().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default() }
    pub fn covers(&self, season: i64) -> bool { self.list().contains(&season) }
    pub fn json(&self, u: &User, title: Option<i64>) -> Value {
        json!({ "id": self.id, "kind": self.kind, "ref": reference(self.tmdb, self.tvdb), "title": self.title, "year": self.year, "poster": self.poster, "backdrop": self.backdrop, "seasons": self.list(), "state": self.state, "stage": self.stage, "detail": if self.stage != "problem" || u.admin { &*self.detail } else { "" }, "progress": self.progress,
            "note": self.note, "created": self.created, "updated": self.updated, "user": self.who, "hue": self.hue, "face": self.face, "mine": self.user_id == u.id, "titleId": title })
    }
}
const ALL: &str = "SELECT r.*, u.name AS who, u.hue, u.face FROM requests r JOIN users u ON u.id = r.user_id";
/// Those that are still going: waiting for the owner, or being looked for.
pub async fn open(app: &App) -> anyhow::Result<Vec<Req>> { Ok(sqlx::query_as(&format!("{ALL} WHERE r.state IN ('waiting', 'approved') ORDER BY r.id")).fetch_all(&app.db).await?) }
/// Which kinds this person can ask for.
pub fn asks(app: &App, u: &User) -> Value { let c = app.settings(); let ok = u.admin || u.request > 0; json!({ "movie": ok && c.radarr.on(), "show": ok && c.sonarr.on() }) }

pub async fn list(State(app): S, u: User) -> R<Json<Value>> {
    let all: Vec<Req> = sqlx::query_as(&format!("{ALL} WHERE (r.user_id = ? OR ?) AND NOT r.hidden ORDER BY CASE r.state WHEN 'waiting' THEN 0 WHEN 'approved' THEN 1 ELSE 2 END, r.updated DESC, r.id DESC LIMIT 300")).bind(u.id).bind(u.admin).fetch_all(&app.db).await?;
    let shelf = Shelf::load(&app, Some(&u)).await?; let k = app.arr.known();
    let left = match app.settings().request_limit { n if n > 0 && !u.admin => Some((n - recent(&app, u.id).await?).max(0)), _ => None };
    Ok(Json(json!({ "items": all.iter().map(|r| r.json(&u, shelf.find(&r.kind, r.tmdb, &r.title, r.year).filter(|h| h.1).map(|h| h.0))).collect::<Vec<_>>(), "left": left, "trouble": if u.admin { k.trouble.iter().flatten().collect::<Vec<_>>() } else { vec![] } })))
}
async fn recent(app: &App, user: i64) -> R<i64> { Ok(sqlx::query_scalar("SELECT COUNT(*) FROM requests WHERE user_id = ? AND state != 'declined' AND created > ?").bind(user).bind(now() - 7 * 86400).fetch_one(&app.db).await?) }

#[derive(Deserialize)]
pub struct Ask { kind: String, id: String, seasons: Option<Vec<i64>> }
pub async fn add(State(app): S, u: User, Json(b): Json<Ask>) -> R<Json<Value>> {
    let kind = kind_of(&b.kind)?; let (tmdb, tvdb) = numbers(kind, &b.id)?; let w = Which::of(kind);
    if !u.admin && u.request == 0 { return Err(E::denied("Asking for movies and shows is turned off for your account.")); }
    if !w.conf(&app).on() { return Err(E::bad(if u.admin { format!("Connect {} in the server settings first.", w.name()) } else { format!("The owner has not set up requests for {} yet.", if kind == "movie" { "movies" } else { "shows" }) })); }
    let limit = app.settings().request_limit;
    let f = discover::full(&app, kind, tmdb, tvdb).await?; let i = &f.item;
    if let Some(a) = u.max_age.filter(|_| !u.admin) && i.age.is_none_or(|x| x > a) { return Err(E::denied("This is not available for your account.")); }
    // Two people pressing at once must not make two requests.
    let _one = app.arr.adding.lock().await;
    if limit > 0 && !u.admin && recent(&app, u.id).await? >= limit { return Err(E::bad(format!("You can ask for {limit} a week. Try again in a few days."))); }
    let here = Shelf::load(&app, None).await?.find(kind, i.tmdb, &i.title, i.year);
    let seasons = if kind == "movie" {
        if here.is_some() { return Err(E::bad("This is already on the server.")); }
        if open(&app).await?.iter().any(|r| r.is(kind, i.tmdb, i.tvdb)) { return Err(E::bad("Someone has already asked for this.")); }
        None
    } else {
        let now = discover::seasons(&app, i, &f.seasons, here.map(|h| h.0)).await?;
        let free: Vec<i64> = now.iter().filter(|s| s["state"] == "" || s["state"] == "partly").filter_map(|s| s["number"].as_i64()).collect();
        let mut want: Vec<i64> = match b.seasons { Some(l) => l.into_iter().filter(|n| free.contains(n)).collect(), None => free };
        want.sort(); want.dedup();
        if want.is_empty() { return Err(E::bad(if now.is_empty() { "No seasons are known for this show yet." } else { "These seasons are already here or on their way." })); }
        Some(json!(want).to_string())
    };
    let direct = u.admin || u.request == 2;
    let id = sqlx::query("INSERT INTO requests (user_id, kind, tmdb, tvdb, title, year, poster, backdrop, seasons, state, created, updated) VALUES (?,?,?,?,?,?,?,?,?,'waiting',?,?)").bind(u.id).bind(kind).bind(i.tmdb).bind(i.tvdb).bind(&i.title).bind(i.year).bind(&i.poster).bind(&i.backdrop).bind(seasons).bind(now()).bind(now()).execute(&app.db).await?.last_insert_rowid();
    tracing::info!("{} asked for {}", u.name, i.title);
    if direct {
        // The question is remembered even if the answer has to wait.
        if let Err(e) = start(&app, id).await { set(&app, id, "approved", "problem", &e.to_string(), None).await?; if u.admin { return Err(E::bad(e.to_string())); } }
    }
    let r = one(&app, id).await?;
    Ok(Json(r.json(&u, None)))
}
async fn one(app: &App, id: i64) -> R<Req> { sqlx::query_as(&format!("{ALL} WHERE r.id = ?")).bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found) }
async fn set(app: &App, id: i64, state: &str, stage: &str, detail: &str, progress: Option<f64>) -> anyhow::Result<()> {
    // `updated` is when something changed that a person would call news, so not each percent of a download.
    sqlx::query("UPDATE requests SET updated = CASE WHEN state != ?2 OR stage != ?3 THEN ?6 ELSE updated END, state = ?2, stage = ?3, detail = ?4, progress = ?5 WHERE id = ?1 AND (state != ?2 OR stage != ?3 OR detail != ?4 OR progress IS NOT ?5)").bind(id).bind(state).bind(stage).bind(detail).bind(progress).bind(now()).execute(&app.db).await?;
    Ok(())
}
/// Hands a request to Radarr or Sonarr.
async fn start(app: &App, id: i64) -> anyhow::Result<()> {
    let r: Req = sqlx::query_as(&format!("{ALL} WHERE r.id = ?")).bind(id).fetch_one(&app.db).await?;
    if r.kind == "movie" { arr::want_movie(app, r.tmdb.unwrap_or(0)).await?; }
    else { let t = arr::want_show(app, r.tmdb, r.tvdb, &r.list()).await?; sqlx::query("UPDATE requests SET tvdb = ? WHERE id = ?").bind(t).bind(id).execute(&app.db).await?; }
    set(app, id, "approved", "looking", "", None).await?;
    app.arr.look.notify_one();
    Ok(())
}
#[derive(Deserialize)]
pub struct Answer { approve: bool, #[serde(default)] note: String }
/// The owner's answer. Saying yes again to one with a problem tries once more.
pub async fn answer(State(app): S, _: Admin, Path(id): Path<i64>, Json(b): Json<Answer>) -> R<Json<Value>> {
    let _one = app.arr.adding.lock().await;
    let r = one(&app, id).await?;
    if r.state == "done" { return Err(E::bad("This is already on the server.")); }
    if b.approve { start(&app, id).await.map_err(|e| E::bad(e.to_string()))?; }
    else {
        if r.state != "waiting" { return Err(E::bad("This has already been answered.")); }
        let note: String = b.note.trim().chars().take(200).collect();
        sqlx::query("UPDATE requests SET note = ? WHERE id = ?").bind(note).bind(id).execute(&app.db).await?;
        set(&app, id, "declined", "", "", None).await?;
    }
    Ok(Json(json!({})))
}
/// People can take back their own while it waits. The owner can clear anything from the list.
pub async fn remove(State(app): S, u: User, Path(id): Path<i64>) -> R<Json<Value>> {
    let r = one(&app, id).await?;
    if !u.admin && r.user_id != u.id { return Err(E::not_found()); }
    if !u.admin && r.state == "approved" { return Err(E::bad("This is already being looked for. Ask the owner to stop it.")); }
    // What was delivered keeps counting towards the number per week.
    let q = if !u.admin && r.state == "done" { "UPDATE requests SET hidden = 1 WHERE id = ?" } else { "DELETE FROM requests WHERE id = ?" };
    sqlx::query(q).bind(id).execute(&app.db).await?;
    Ok(Json(json!({})))
}

/* ---------- Following them until they are here ---------- */

pub async fn run(app: Arc<App>) {
    tokio::time::sleep(Duration::from_secs(3)).await;
    let mut loading = false;
    loop {
        let c = app.settings(); let mut busy = false;
        if loading { arr::hurry(&app).await; tokio::time::sleep(Duration::from_secs(2)).await; }
        if c.radarr.on() || c.sonarr.on() || !app.arr.known().movies.is_empty() || !app.arr.known().shows.is_empty() {
            let k = arr::look(&app).await;
            match follow(&app, &k).await { Ok(b) => busy = b, Err(e) => tracing::warn!("requests: {e:#}") }
            loading = busy && k.queue.iter().any(|q| !q.is_empty());
        }
        tokio::select! { _ = app.arr.look.notified() => tokio::time::sleep(Duration::from_secs(2)).await, _ = tokio::time::sleep(Duration::from_secs(if busy { 20 } else { 300 })) => {} }
    }
}
struct Now { stage: &'static str, detail: String, progress: Option<f64> }
fn at(stage: &'static str, detail: impl Into<String>) -> Now { Now { stage, detail: detail.into(), progress: None } }
/// How far the downloads for one request are, and what is wrong with them. Episodes of one season often share a download.
fn loading(q: &[&Queued]) -> Option<Now> {
    if q.is_empty() { return None; }
    let why = |x: &Queued| x.status_messages.iter().flat_map(|m| m.messages.first()).find(|m| !m.is_empty()).cloned().unwrap_or_else(|| x.error_message.clone());
    // A block or a warning without a reason passes by itself, for example while files are being unpacked.
    if let Some(p) = q.iter().find(|x| matches!(&*x.tracked_download_state, "failedPending" | "failed") || x.status == "failed" || (!why(x).is_empty() && (x.tracked_download_state == "importBlocked" || (matches!(&*x.tracked_download_status, "warning" | "error") && (x.sizeleft <= 0.0 || x.status == "warning"))))) {
        let why = why(p);
        return Some(at("problem", if why.is_empty() { "The download is stuck.".to_string() } else { why }));
    }
    let mut seen = std::collections::HashSet::new();
    let (size, left) = q.iter().filter(|x| x.download_id.is_empty() || seen.insert(&x.download_id)).fold((0.0, 0.0), |a, x| (a.0 + x.size, a.1 + x.sizeleft));
    let done = if size > 0.0 { (1.0 - left / size).clamp(0.0, 1.0) } else { 0.0 };
    Some(if done >= 1.0 || q.iter().all(|x| x.tracked_download_state.starts_with("import")) { at("importing", "") } else { Now { stage: "downloading", detail: String::new(), progress: Some((done * 100.0).round() / 100.0) } })
}
fn day(d: &Option<String>) -> Option<&str> { d.as_deref().and_then(|d| d.get(..10)) }
fn movie(r: &Req, k: &Known, here: bool, today: &str) -> Option<Now> {
    if here { return Some(at("done", "")); }
    let Some(m) = r.tmdb.and_then(|t| k.movies.get(&t)) else { return Some(at("lost", "")); };
    if m.has_file { return Some(at("arriving", "")); }
    if let Some(n) = loading(&k.queue[0].iter().filter(|q| q.movie_id == m.id).collect::<Vec<_>>()) { return Some(n); }
    if !m.monitored { return Some(at("lost", "")); }
    // The date is for people to read, so the app writes it out.
    if !m.is_available { let d = [&m.digital_release, &m.physical_release].into_iter().filter_map(day).filter(|d| *d >= today).min().or(day(&m.in_cinemas).filter(|d| *d >= today)); return Some(at("soon", d.unwrap_or(""))); }
    Some(at("looking", ""))
}
/// `have` is how many episodes of a season are here already.
fn show(r: &Req, k: &Known, have: impl Fn(i64) -> i64) -> Option<Now> {
    let Some(s) = k.show(r.tmdb, r.tvdb) else { return Some(at("lost", "")); };
    let want = r.list(); let of: Vec<_> = want.iter().filter_map(|n| s.season(*n)).collect();
    let (files, aired) = of.iter().fold((0, 0), |a, x| (a.0 + x.statistics.episode_file_count, a.1 + x.statistics.episode_count));
    if of.iter().any(|x| x.statistics.episode_count > 0) && of.iter().all(|x| have(x.season_number) >= x.statistics.episode_count) { return Some(at("done", "")); }
    let q: Vec<_> = k.queue[1].iter().filter(|q| q.series_id == s.id && q.season_number.is_some_and(|n| want.contains(&n))).collect();
    let part = if aired > 1 && files > 0 { format!("{files} of {aired} episodes") } else { String::new() };
    if let Some(mut n) = loading(&q) {
        if n.stage != "problem" {
            n.detail = part;
            // The whole request, not only what is downloading at this moment.
            if aired > 0 && let Some(p) = n.progress { n.progress = Some((((files as f64 + p * (q.len() as f64).min((aired - files) as f64)) / aired as f64).clamp(0.0, 1.0) * 100.0).round() / 100.0); }
        }
        return Some(n);
    }
    if aired > 0 && files >= aired { return Some(at("arriving", "")); }
    if !s.monitored || of.iter().all(|x| !x.monitored) { return Some(at("lost", "")); }
    if aired == 0 { return Some(at("soon", of.iter().filter_map(|x| day(&x.statistics.next_airing)).min().unwrap_or(""))); }
    Some(at("looking", part))
}
/// Moves every open request to where it is now. Says whether any is still on its way.
async fn follow(app: &Arc<App>, k: &Known) -> anyhow::Result<bool> {
    let all = open(app).await?; if all.is_empty() { return Ok(false); }
    let shelf = Shelf::load(app, None).await?; let today = chrono::Local::now().format("%Y-%m-%d").to_string(); let c = app.settings();
    let mut busy = false; let mut scan: Vec<&str> = vec![];
    for r in &all {
        let here = shelf.find(&r.kind, r.tmdb, &r.title, r.year);
        if r.state == "waiting" { if r.kind == "movie" && here.is_some() { set(app, r.id, "done", "", "", None).await?; } continue; }
        busy = true;
        let i = if r.kind == "movie" { 0 } else { 1 };
        if r.kind == "movie" && here.is_some() { set(app, r.id, "done", "", "", None).await?; tracing::info!("{} is here", r.title); continue; }
        // One that never got there keeps its reason until the owner tries again; when nobody answers, nothing is known.
        if k.trouble[i].is_some() || !(if i == 0 { c.radarr.on() } else { c.sonarr.on() }) { continue; }
        let n = if r.kind == "movie" { movie(r, k, false, &today) } else {
            let have: std::collections::HashMap<i64, i64> = match here { Some((t, _)) => sqlx::query_as("SELECT e.season, COUNT(DISTINCT e.number) FROM episodes e JOIN files f ON f.episode_id = e.id WHERE e.title_id = ? GROUP BY e.season").bind(t).fetch_all(&app.db).await?.into_iter().collect(), None => Default::default() };
            show(r, k, |s| have.get(&s).copied().unwrap_or(0))
        };
        let Some(n) = n else { continue };
        if n.stage == "lost" && r.stage == "problem" { continue; }
        if n.stage == "done" { set(app, r.id, "done", "", "", None).await?; tracing::info!("{} is here", r.title); continue; }
        // Folders on a network share do not say that something was added.
        if n.stage == "arriving" && (r.stage != "arriving" || now() % 300 < 20) { scan.push(if i == 0 { "movie" } else { "show" }); }
        set(app, r.id, "approved", n.stage, &n.detail, n.progress).await?;
    }
    scan.sort(); scan.dedup();
    for kind in scan { for id in sqlx::query_scalar::<_, i64>("SELECT id FROM libraries WHERE kind = ?").bind(kind).fetch_all(&app.db).await? { crate::library::scan(app, id); } }
    Ok(busy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arr::{Counts, Movie, Season, Series};
    fn req(kind: &str, seasons: Option<&str>) -> Req { Req { id: 1, user_id: 1, kind: kind.into(), tmdb: Some(5), tvdb: None, title: "X".into(), year: None, poster: None, backdrop: None, seasons: seasons.map(Into::into), state: "approved".into(), stage: String::new(), detail: String::new(), progress: None, note: String::new(), created: 0, updated: 0, who: String::new(), face: String::new(), hue: 0 } }
    fn q(id: &str, size: f64, left: f64) -> Queued { Queued { movie_id: 9, series_id: 7, season_number: Some(1), size, sizeleft: left, status: "downloading".into(), tracked_download_state: "downloading".into(), tracked_download_status: "ok".into(), download_id: id.into(), ..Default::default() } }
    fn series(files: i64, aired: i64, monitored: bool) -> Series { Series { id: 7, tmdb_id: 5, tvdb_id: 1, monitored: true, seasons: vec![Season { season_number: 1, monitored, statistics: Counts { episode_file_count: files, episode_count: aired, total_episode_count: 10, next_airing: Some("2030-01-02T00:00:00Z".into()) } }] } }
    #[test] fn movies() {
        let r = req("movie", None); let mut k = Known::default();
        let st = |k: &Known| { let n = movie(&r, k, false, "2026-01-01").unwrap(); (n.stage, n.detail, n.progress) };
        assert_eq!(st(&k).0, "lost");
        k.movies.insert(5, Movie { id: 9, tmdb_id: 5, monitored: true, digital_release: Some("2026-05-01T00:00:00Z".into()), in_cinemas: Some("2025-12-01T00:00:00Z".into()), ..Default::default() });
        assert_eq!(st(&k), ("soon", "2026-05-01".into(), None));
        k.movies.get_mut(&5).unwrap().is_available = true; assert_eq!(st(&k).0, "looking");
        k.queue[0].push(q("a", 100.0, 25.0)); assert_eq!(st(&k), ("downloading", String::new(), Some(0.75)));
        k.queue[0][0].sizeleft = 0.0; k.queue[0][0].tracked_download_status = "warning".into(); k.queue[0][0].error_message = "No room".into(); assert_eq!(st(&k), ("problem", "No room".into(), None));
        k.queue[0].clear(); k.movies.get_mut(&5).unwrap().has_file = true; assert_eq!(st(&k).0, "arriving");
    }
    #[test] fn shows() {
        let r = req("show", Some("[1]")); let mut k = Known { shows: vec![series(0, 10, true)], ..Default::default() };
        let st = |k: &Known, have: i64| { let n = show(&r, k, |_| have).unwrap(); (n.stage, n.detail, n.progress) };
        assert_eq!(st(&k, 0).0, "looking");
        // A whole season in one download shows up as one line per episode.
        for _ in 0..10 { k.queue[1].push(q("pack", 100.0, 50.0)); }
        assert_eq!(st(&k, 0), ("downloading", String::new(), Some(0.5)));
        k.queue[1] = vec![q("one", 100.0, 50.0)]; k.shows = vec![series(4, 10, true)];
        assert_eq!(st(&k, 4), ("downloading", "4 of 10 episodes".into(), Some(0.45)));
        k.queue[1].clear(); k.shows = vec![series(10, 10, true)]; assert_eq!(st(&k, 9).0, "arriving"); assert_eq!(st(&k, 10).0, "done");
        k.shows = vec![series(0, 0, true)]; assert_eq!(st(&k, 0), ("soon", "2030-01-02".into(), None));
        k.shows = vec![series(0, 10, false)]; assert_eq!(st(&k, 0).0, "lost");
    }
}
