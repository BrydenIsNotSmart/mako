//! What the owner sees about the server: who watched what, how busy the machine is, where the space went, and the log.
use std::{collections::VecDeque, path::{Path, PathBuf}, sync::{Arc, LazyLock, Mutex, atomic::{AtomicU64, Ordering::Relaxed}}, time::Duration};

use axum::{Json, body::Body, extract::{Query, State}, http::header, response::{IntoResponse, Response}};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::{app::{App, E, R, S, now}, auth::{Admin, User}, quality::{Event, Heard, keep_last}, stream, tuner};

/* ---------- How busy the machine is ---------- */

const EVERY: u64 = 5;
const KEEP: usize = 360;
#[derive(Default)]
pub struct Health { past: Mutex<VecDeque<Sample>>, /// Everything sent to players since the server started
    pub sent: AtomicU64 }
#[derive(Clone, Copy, Serialize)]
struct Sample { t: i64, cpu: f32, mem: u64, kbps: u64 }

/// Busy and total time of all processors together.
fn cpu() -> Option<(u64, u64)> {
    let s = std::fs::read_to_string("/proc/stat").ok()?;
    let n: Vec<u64> = s.lines().next()?.split_whitespace().skip(1).take(8).filter_map(|x| x.parse().ok()).collect();
    let all: u64 = n.iter().sum(); Some((all - n.get(3)? - n.get(4)?, all))
}
// The dashboard's five-second average can be stale or absent on a cold start.
// Only sample on demand for an eligible CPU transcode.
pub async fn cpu_busy() -> bool {
    let Some((busy, total)) = cpu() else { return false };
    tokio::time::sleep(Duration::from_millis(30)).await;
    let Some((end_busy, end_total)) = cpu() else { return false };
    end_total > total && end_busy.saturating_sub(busy) * 5 >= end_total - total
}

fn memory() -> Option<(u64, u64)> {
    let s = std::fs::read_to_string("/proc/meminfo").ok()?;
    let get = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)).and_then(|l| l.trim().split(' ').next()?.parse::<u64>().ok()).map(|k| k * 1024);
    let all = get("MemTotal:")?; Some((all - get("MemAvailable:")?, all))
}
pub async fn sample(app: Arc<App>) {
    let (mut was, mut sent) = (cpu(), 0);
    loop {
        tokio::time::sleep(Duration::from_secs(EVERY)).await;
        let c = cpu();
        let busy = match (was, c) { (Some(a), Some(b)) if b.1 > a.1 => (b.0.saturating_sub(a.0)) as f32 / (b.1 - a.1) as f32 * 100.0, _ => 0.0 };
        was = c;
        let n = app.health.sent.load(Relaxed); let kbps = (n - sent) * 8 / 1000 / EVERY; sent = n;
        stream::rates(&app, EVERY); tuner::rates(&app, EVERY).await;
        let mut p = app.health.past.lock().unwrap();
        if p.len() == KEEP { p.pop_front(); }
        p.push_back(Sample { t: now(), cpu: (busy * 10.0).round() / 10.0, mem: memory().map(|m| m.0).unwrap_or(0), kbps });
    }
}
pub async fn health(State(app): S, _: Admin) -> R<Json<Value>> {
    let past: Vec<Sample> = app.health.past.lock().unwrap().iter().copied().collect();
    Ok(Json(json!({ "every": EVERY, "past": past, "memory": memory().map(|m| m.1), "cores": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1), "started": app.started, "known": cpu().is_some() })))
}

/* ---------- Where the space went ---------- */

fn size(p: &Path) -> u64 { walkdir::WalkDir::new(p).into_iter().filter_map(Result::ok).filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum() }
#[cfg(unix)]
fn drive(p: &Path) -> Option<u64> { use std::os::unix::fs::MetadataExt; std::fs::metadata(p).ok().map(|m| m.dev()) }
#[cfg(not(unix))]
fn drive(p: &Path) -> Option<u64> { std::fs::metadata(p).ok().map(|_| 0) }
pub async fn storage(State(app): S, _: Admin) -> R<Json<Value>> {
    let libs: Vec<(String, String, String, i64, i64)> = sqlx::query_as("SELECT l.name, l.kind, l.paths, COALESCE(SUM(f.size), 0), COUNT(f.id) FROM libraries l LEFT JOIN (SELECT id, library_id, size FROM files UNION ALL SELECT id, library_id, size FROM tracks) f ON f.library_id = l.id GROUP BY l.id ORDER BY 4 DESC").fetch_all(&app.db).await?;
    let (data, rec) = (app.cfg.data.clone(), app.record_dir());
    Ok(Json(tokio::task::spawn_blocking(move || {
        let mut places: Vec<(PathBuf, String)> = vec![(data.clone(), "Mako's own files".into()), (rec.clone(), "Recordings".into()), (data.join("cache"), "Rewinding".into())];
        for l in &libs { for p in serde_json::from_str::<Vec<PathBuf>>(&l.2).unwrap_or_default() { places.push((p, l.0.clone())); } }
        let mut drives: Vec<(u64, Vec<String>, stream::Disk)> = vec![];
        for (p, n) in places { let (Some(id), Some(d)) = (drive(&p), stream::disk(&p)) else { continue }; match drives.iter_mut().find(|x| x.0 == id) { Some(x) => if !x.1.contains(&n) { x.1.push(n) }, None => drives.push((id, vec![n], d)) } }
        let db: u64 = ["mako.db", "mako.db-wal"].iter().filter_map(|f| std::fs::metadata(data.join(f)).ok()).map(|m| m.len()).sum();
        json!({
            "drives": drives.iter().map(|d| json!({ "holds": d.1, "free": d.2.free, "total": d.2.total })).collect::<Vec<_>>(),
            "libraries": libs.iter().map(|l| json!({ "name": l.0, "kind": l.1, "size": l.3, "files": l.4 })).collect::<Vec<_>>(),
            "recordings": size(&rec), "rewind": size(&data.join("cache")), "artwork": size(&data.join("images")) + size(&data.join("subs")), "database": db,
        })
    }).await?))
}

/* ---------- Who watched what ---------- */

/// One sitting, as it is written down.
pub struct Sitting<'a> { pub user: i64, pub kind: &'a str, pub item: &'a str, pub title_id: Option<i64>, pub title: &'a str, pub sub: &'a str, pub art: Option<&'a str>, pub device: &'a str, pub platform: &'a str, pub local: bool, pub mode: &'a str, pub duration: f64 }
/// Where a row in the history stood when this stream began to add to it.
#[derive(FromRow, Default)]
pub struct Row { id: i64, secs: f64, bytes: i64, stalls: Option<i64>, stalled: Option<f64>, errors: Option<i64>, dropped: Option<i64>, frames: Option<i64>, events: Option<String> }
/// What this stream adds.
pub struct Sofar<'a> { pub secs: f64, pub bytes: i64, pub mode: &'a str, pub heard: Option<&'a Heard>, pub events: &'a [Event], pub facts: &'a Value }
/// Finds the row this belongs to, or starts one. Changing the quality or jumping far makes a new stream, but it is still the same evening.
pub async fn begin(app: &App, s: Sitting<'_>, secs: f64) -> anyhow::Result<Row> {
    let old: Option<Row> = sqlx::query_as("SELECT id, secs, bytes, stalls, stalled, errors, dropped, frames, events FROM watches WHERE user_id = ? AND kind = ? AND item = ? AND device = ? AND ended > ? ORDER BY id DESC LIMIT 1").bind(s.user).bind(s.kind).bind(s.item).bind(s.device).bind(now() - 1200).fetch_optional(&app.db).await?;
    if let Some(o) = old { return Ok(o); }
    // On a channel, the programme says more than the name of the station.
    let on: Option<String> = if s.kind == "channel" { sqlx::query_scalar("SELECT p.title FROM channels c JOIN programmes p ON p.ch = c.guide WHERE c.id = ?1 AND p.start <= ?2 AND p.stop > ?2 ORDER BY p.start DESC LIMIT 1").bind(s.item).bind(now()).fetch_optional(&app.db).await? } else { None };
    let id = sqlx::query("INSERT INTO watches (user_id, kind, item, title_id, title, sub, art, device, platform, local, mode, duration, started, ended) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(s.user).bind(s.kind).bind(s.item).bind(s.title_id).bind(s.title).bind(on.as_deref().unwrap_or(s.sub)).bind(s.art).bind(s.device).bind(s.platform).bind(s.local).bind(s.mode).bind(s.duration).bind(now() - secs as i64).bind(now()).execute(&app.db).await?.last_insert_rowid();
    Ok(Row { id, ..Default::default() })
}
pub async fn carry_on(app: &App, r: &Row, s: Sofar<'_>) -> anyhow::Result<()> {
    // Once converted, always counted as converted: that is what costs the server something.
    // The description stays with whichever of them says why, for the same reason.
    sqlx::query("UPDATE watches SET secs = ?, bytes = ?, ended = ?, facts = CASE WHEN mode = 'transcode' AND ?4 != 'transcode' AND facts IS NOT NULL THEN facts ELSE ?5 END, mode = CASE WHEN mode = 'transcode' THEN mode ELSE ?4 END WHERE id = ?6").bind(r.secs + s.secs).bind(r.bytes + s.bytes).bind(now()).bind(s.mode).bind(s.facts.to_string()).bind(r.id).execute(&app.db).await?;
    let mut events: Vec<Event> = r.events.as_deref().and_then(|e| serde_json::from_str(e).ok()).unwrap_or_default();
    events.extend_from_slice(s.events); keep_last(&mut events);
    if !events.is_empty() { sqlx::query("UPDATE watches SET events = ? WHERE id = ?").bind(serde_json::to_string(&events)?).bind(r.id).execute(&app.db).await?; }
    if let Some(h) = s.heard {
        // Some apps cannot count pictures. That is not the same as none dropped.
        let add = |a: Option<i64>, b: Option<i64>| match (a, b) { (None, None) => None, (a, b) => Some(a.unwrap_or(0) + b.unwrap_or(0)) };
        sqlx::query("UPDATE watches SET stalls = ?, stalled = ?, errors = ?, dropped = ?, frames = ?, startup = COALESCE(startup, ?) WHERE id = ?")
            .bind(r.stalls.unwrap_or(0) + h.stalls).bind(r.stalled.unwrap_or(0.0) + h.stalled).bind(r.errors.unwrap_or(0) + h.errors).bind(add(r.dropped, h.dropped)).bind(add(r.frames, h.frames)).bind(h.startup).bind(r.id).execute(&app.db).await?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct Period { #[serde(default)] days: i64, #[serde(default)] user: i64 }
pub async fn stats(State(app): S, _: Admin, Query(q): Query<Period>) -> R<Json<Value>> {
    let days = q.days.clamp(1, 3650);
    // Whole days, today included, in the server's time zone.
    let from: i64 = sqlx::query_scalar("SELECT CAST(strftime('%s', 'now', 'localtime', 'start of day', ? , 'utc') AS INTEGER)").bind(format!("-{} days", days - 1)).fetch_one(&app.db).await?;
    let (w, u) = ("w.started >= ?1 AND (?2 = 0 OR w.user_id = ?2)", q.user);
    type Sum = (f64, i64, i64, f64, f64, i64);
    let sum = |a: i64, b: i64| sqlx::query_as::<_, Sum>("SELECT COALESCE(SUM(secs), 0.0), COUNT(*), COUNT(DISTINCT user_id), COALESCE(SUM(CASE WHEN mode = 'transcode' THEN secs END), 0.0), COALESCE(SUM(CASE WHEN local = 0 THEN secs END), 0.0), COALESCE(SUM(bytes), 0) FROM watches WHERE started >= ? AND started < ? AND (?3 = 0 OR user_id = ?3)").bind(a).bind(b).bind(u);
    let (t, before) = (sum(from, i64::MAX).fetch_one(&app.db).await?, sum(from - days * 86400, from).fetch_one(&app.db).await?);
    let by_day: Vec<(String, String, f64)> = sqlx::query_as(&format!("SELECT date(w.started, 'unixepoch', 'localtime'), w.kind, SUM(w.secs) FROM watches w WHERE {w} GROUP BY 1, 2")).bind(from).bind(u).fetch_all(&app.db).await?;
    let hours: Vec<(i64, i64, f64)> = sqlx::query_as(&format!("SELECT CAST(strftime('%w', w.started, 'unixepoch', 'localtime') AS INTEGER), CAST(strftime('%H', w.started, 'unixepoch', 'localtime') AS INTEGER), SUM(w.secs) FROM watches w WHERE {w} GROUP BY 1, 2")).bind(from).bind(u).fetch_all(&app.db).await?;
    type Top = (String, String, Option<i64>, Option<String>, f64, i64, i64);
    // Episodes count towards their show.
    let titles: Vec<Top> = sqlx::query_as(&format!("SELECT w.kind, w.title, w.title_id, COALESCE((SELECT poster FROM titles WHERE id = w.title_id), w.art), SUM(w.secs) s, COUNT(*), COUNT(DISTINCT w.user_id) FROM watches w WHERE {w} AND w.kind != 'channel' GROUP BY COALESCE(w.title_id, w.title) ORDER BY s DESC LIMIT 10")).bind(from).bind(u).fetch_all(&app.db).await?;
    let channels: Vec<(String, String, f64, i64, i64)> = sqlx::query_as(&format!("SELECT w.item, w.title, SUM(w.secs) s, COUNT(*), COUNT(DISTINCT w.user_id) FROM watches w WHERE {w} AND w.kind = 'channel' GROUP BY w.item ORDER BY s DESC LIMIT 10")).bind(from).bind(u).fetch_all(&app.db).await?;
    let people: Vec<(i64, String, i64, f64, i64, i64, String)> = sqlx::query_as(&format!("SELECT u.id, u.name, u.hue, SUM(w.secs) s, COUNT(*), MAX(w.ended), u.face FROM watches w JOIN users u ON u.id = w.user_id WHERE {w} GROUP BY u.id ORDER BY s DESC LIMIT 20")).bind(from).bind(u).fetch_all(&app.db).await?;
    let devices: Vec<(String, String, f64, i64)> = sqlx::query_as(&format!("SELECT w.device, w.platform, SUM(w.secs) s, COUNT(*) FROM watches w WHERE {w} GROUP BY w.device ORDER BY s DESC LIMIT 10")).bind(from).bind(u).fetch_all(&app.db).await?;
    // How well it went. Only what an app reported on counts, or old apps would make everything look smooth.
    #[derive(FromRow, Serialize)]
    struct Well { plays: i64, smooth: i64, stalls: i64, stalled: f64, errors: i64, secs: f64, dropped: i64, frames: i64, startup: Option<f64> }
    const WELL: &str = "COUNT(*) plays, COALESCE(SUM(w.stalls = 0 AND w.errors = 0), 0) smooth, COALESCE(SUM(w.stalls), 0) stalls, COALESCE(SUM(w.stalled), 0.0) stalled, COALESCE(SUM(w.errors), 0) errors, COALESCE(SUM(w.secs), 0.0) secs, COALESCE(SUM(w.dropped), 0) dropped, COALESCE(SUM(w.frames), 0) frames, AVG(w.startup) startup";
    #[derive(FromRow, Serialize)]
    struct Rough { name: String, #[sqlx(flatten)] #[serde(flatten)] well: Well }
    let well_sql = format!("SELECT {WELL} FROM watches w WHERE w.stalls IS NOT NULL AND w.started >= ? AND w.started < ? AND (?3 = 0 OR w.user_id = ?3)");
    let well = |a: i64, b: i64| sqlx::query_as::<_, Well>(&well_sql).bind(a).bind(b).bind(u);
    let quality = json!({
        "total": well(from, i64::MAX).fetch_one(&app.db).await?, "before": well(from - days * 86400, from).fetch_one(&app.db).await?,
        "byDay": sqlx::query_as::<_, Rough>(&format!("SELECT date(w.started, 'unixepoch', 'localtime') name, {WELL} FROM watches w WHERE {w} AND w.stalls IS NOT NULL GROUP BY 1")).bind(from).bind(u).fetch_all(&app.db).await?,
        "items": sqlx::query_as::<_, Rough>(&format!("SELECT w.title name, {WELL} FROM watches w WHERE {w} AND w.stalls + w.errors > 0 GROUP BY COALESCE(w.title_id, w.item) ORDER BY SUM(w.stalls) + SUM(w.errors) DESC, SUM(w.stalled) DESC LIMIT 10")).bind(from).bind(u).fetch_all(&app.db).await?,
        "devices": sqlx::query_as::<_, Rough>(&format!("SELECT w.device name, {WELL} FROM watches w WHERE {w} AND w.stalls IS NOT NULL GROUP BY w.device ORDER BY SUM(w.secs) DESC LIMIT 20")).bind(from).bind(u).fetch_all(&app.db).await?,
    });
    let split = |what: &str, only: &str| format!("SELECT {what}, SUM(w.secs) s, COUNT(*) FROM watches w WHERE {w} AND w.facts IS NOT NULL AND {what} IS NOT NULL{only} GROUP BY 1 ORDER BY s DESC LIMIT 8");
    let (codec_sql, why_sql) = (split("json_extract(w.facts, '$.codec')", ""), split("json_extract(w.facts, '$.why')", " AND w.mode = 'transcode' AND json_extract(w.facts, '$.why') != ''"));
    let codecs: Vec<(String, f64, i64)> = sqlx::query_as(&codec_sql).bind(from).bind(u).fetch_all(&app.db).await?;
    let reasons: Vec<(String, f64, i64)> = sqlx::query_as(&why_sql).bind(from).bind(u).fetch_all(&app.db).await?;
    let modes: Vec<(String, f64, i64)> = sqlx::query_as(&format!("SELECT w.mode, SUM(w.secs) s, COUNT(*) FROM watches w WHERE {w} GROUP BY 1 ORDER BY s DESC")).bind(from).bind(u).fetch_all(&app.db).await?;
    let sums = |x: Sum| json!({ "secs": x.0, "plays": x.1, "people": x.2, "converted": x.3, "away": x.4, "bytes": x.5 });
    let today: String = sqlx::query_scalar("SELECT date('now', 'localtime')").fetch_one(&app.db).await?;
    let since: Option<i64> = sqlx::query_scalar("SELECT MIN(started) FROM watches").fetch_one(&app.db).await?;
    Ok(Json(json!({ "from": from, "days": days, "today": today, "since": since, "total": sums(t), "before": sums(before), "byDay": by_day, "hours": hours, "quality": quality, "codecs": codecs, "reasons": reasons, "modes": modes,
        "titles": titles.iter().map(|x| json!({ "kind": x.0, "title": x.1, "titleId": x.2, "art": x.3, "secs": x.4, "plays": x.5, "people": x.6 })).collect::<Vec<_>>(),
        "channels": channels.iter().map(|x| json!({ "id": x.0, "title": x.1, "secs": x.2, "plays": x.3, "people": x.4 })).collect::<Vec<_>>(),
        "people": people.iter().map(|x| json!({ "id": x.0, "name": x.1, "hue": x.2, "face": x.6, "secs": x.3, "plays": x.4, "last": x.5 })).collect::<Vec<_>>(),
        "devices": devices.iter().map(|x| json!({ "name": x.0, "platform": x.1, "secs": x.2, "plays": x.3 })).collect::<Vec<_>>() })))
}
#[derive(Deserialize)]
pub struct Past { #[serde(default)] user: i64, #[serde(default)] offset: i64, /// Only what did not play smoothly
    #[serde(default)] rough: bool }
#[derive(FromRow, Serialize)]
struct Watch { id: i64, user: String, hue: i64, face: String, kind: String, title: String, sub: String, #[serde(rename = "titleId")] title_id: Option<i64>, device: String, platform: String, local: bool, mode: String, started: i64, ended: i64, secs: f64, duration: f64, bytes: i64, stalls: Option<i64>, stalled: Option<f64>, errors: Option<i64>, startup: Option<f64>, dropped: Option<i64>, frames: Option<i64>,
    #[serde(serialize_with = "as_json")] facts: Option<String>, #[serde(serialize_with = "as_json")] events: Option<String> }
fn as_json<S: serde::Serializer>(s: &Option<String>, to: S) -> Result<S::Ok, S::Error> { s.as_deref().and_then(|s| serde_json::from_str::<Value>(s).ok()).serialize(to) }
pub async fn history(State(app): S, _: Admin, Query(q): Query<Past>) -> R<Json<Value>> {
    let v: Vec<Watch> = sqlx::query_as("SELECT w.id, u.name AS user, u.hue, u.face, w.kind, w.title, w.sub, w.title_id, w.device, w.platform, w.local, w.mode, w.started, w.ended, w.secs, w.duration, w.bytes, w.stalls, w.stalled, w.errors, w.startup, w.dropped, w.frames, w.facts, w.events FROM watches w JOIN users u ON u.id = w.user_id WHERE (?1 = 0 OR w.user_id = ?1) AND (NOT ?2 OR w.stalls + w.errors > 0) ORDER BY w.ended DESC LIMIT 50 OFFSET ?3").bind(q.user).bind(q.rough).bind(q.offset.max(0)).fetch_all(&app.db).await?;
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM watches WHERE (?1 = 0 OR user_id = ?1) AND (NOT ?2 OR stalls + errors > 0)").bind(q.user).bind(q.rough).fetch_one(&app.db).await?;
    Ok(Json(json!({ "total": total, "items": v })))
}
/// What somebody watched themselves. How well it played is the owner's business.
pub async fn mine(State(app): S, u: User, Query(q): Query<Past>) -> R<Json<Value>> {
    type Row = (i64, String, String, String, String, Option<i64>, Option<String>, String, i64, f64, f64);
    let v: Vec<Row> = sqlx::query_as("SELECT w.id, w.kind, w.item, w.title, w.sub, w.title_id, COALESCE((SELECT poster FROM titles WHERE id = w.title_id), w.art), w.device, w.ended, w.secs, w.duration FROM watches w WHERE w.user_id = ? ORDER BY w.ended DESC LIMIT 60 OFFSET ?").bind(u.id).bind(q.offset.max(0)).fetch_all(&app.db).await?;
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM watches WHERE user_id = ?").bind(u.id).fetch_one(&app.db).await?;
    Ok(Json(json!({ "total": total, "items": v.into_iter().map(|w| json!({ "id": w.0, "kind": w.1, "item": w.2, "title": w.3, "sub": w.4, "titleId": w.5, "art": w.6, "device": w.7, "ended": w.8, "secs": w.9, "duration": w.10 })).collect::<Vec<_>>() })))
}
pub async fn clear(State(app): S, _: Admin, Query(q): Query<Past>) -> R<Json<Value>> {
    sqlx::query("DELETE FROM watches WHERE ?1 = 0 OR user_id = ?1").bind(q.user).execute(&app.db).await?;
    Ok(Json(json!({})))
}

/* ---------- The log ---------- */

#[derive(Clone, Serialize)]
struct Line { t: i64, level: &'static str, text: String }
static LOG: LazyLock<Mutex<VecDeque<Line>>> = LazyLock::new(Default::default);
/// Keeps the last lines in memory, so the owner can read them in the browser.
pub struct Keep;
struct Words(String);
impl tracing::field::Visit for Words { fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) { use std::fmt::Write; if f.name() == "message" { let _ = write!(self.0, "{v:?}"); } else { let _ = write!(self.0, " {}={v:?}", f.name()); } } }
impl<X: tracing::Subscriber> tracing_subscriber::Layer<X> for Keep {
    fn on_event(&self, e: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, X>) {
        let level = match *e.metadata().level() { tracing::Level::ERROR => "error", tracing::Level::WARN => "warn", tracing::Level::INFO => "info", _ => return };
        let mut w = Words(String::new()); e.record(&mut w);
        let mut l = LOG.lock().unwrap(); if l.len() == 600 { l.pop_front(); }
        // Addresses can hold a provider's password.
        l.push_back(Line { t: now(), level, text: stream::redact(&w.0).chars().take(1500).collect() });
    }
}
pub async fn log(_: Admin) -> Json<Value> { let l: Vec<Line> = LOG.lock().unwrap().iter().rev().cloned().collect(); Json(json!(l)) }

/* ---------- Looking after it ---------- */

/// A complete copy of the database, taken while the server runs.
pub async fn backup(State(app): S, _: Admin) -> R<Response> {
    let p = app.cfg.data.join(format!("backup-{}.db", crate::app::random_id(8)));
    let made = sqlx::query("VACUUM INTO ?").bind(p.to_string_lossy().into_owned()).execute(&app.db).await;
    let f = match made { Ok(_) => tokio::fs::File::open(&p).await, Err(e) => { let _ = tokio::fs::remove_file(&p).await; return Err(e.into()); } }?;
    let len = f.metadata().await?.len();
    // The open file stays readable; its name can go already.
    #[cfg(unix)] let _ = tokio::fs::remove_file(&p).await;
    let body = futures::stream::try_unfold(f, |mut f| async move { use tokio::io::AsyncReadExt; let mut b = vec![0; 1 << 17]; let n = f.read(&mut b).await?; b.truncate(n); Ok::<_, std::io::Error>((n > 0).then_some((b, f))) });
    let name = format!("mako-{}.db", chrono::Local::now().format("%Y-%m-%d"));
    Ok(([(header::CONTENT_TYPE, "application/vnd.sqlite3".to_string()), (header::CONTENT_LENGTH, len.to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\""))], Body::from_stream(body)).into_response())
}
pub async fn restart(State(app): S, _: Admin) -> R<Json<Value>> {
    let busy: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM recordings WHERE state IN ('recording', 'saving')").fetch_one(&app.db).await?;
    if !cfg!(unix) { return Err(E::bad("This only works on Linux and Mac. Restart Mako on the computer it runs on.")); }
    tracing::info!("restarting, asked for in the settings{}", if busy > 0 { " while something is being recorded" } else { "" });
    let app = app.clone(); tokio::spawn(async move { tokio::time::sleep(Duration::from_millis(400)).await; app.again.notify_one(); });
    Ok(Json(json!({})))
}
