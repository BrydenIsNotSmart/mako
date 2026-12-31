//! Videos to take along: the file itself, or a smaller copy that the server makes first.
use std::{collections::HashMap, path::PathBuf, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering::Relaxed}}};

use axum::{Json, body::Body, extract::{Path, Request, State}, http::{HeaderValue, header}, response::Response};
use serde::Deserialize;
use serde_json::{Value, json};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::{app::{App, E, R, S, now, random_id}, auth::{Origin, User}, stream};

/// A finished copy waits this long to be fetched.
const KEPT: i64 = 24 * 3600;
#[derive(Default)]
pub struct Downloads { map: Mutex<HashMap<String, Arc<Job>>>, /// Copies are made one after the other, so whoever is watching does not notice.
    turn: tokio::sync::Mutex<()> }
struct Job { user: i64, session: i64, about: Value, path: PathBuf, source: PathBuf, made: bool, name: String, long: f64, progress: PathBuf, over: AtomicBool, stop: tokio::sync::Notify, now: Mutex<(&'static str, String)>, touched: Mutex<i64> }
impl Job {
    async fn json(&self, id: &str) -> Value {
        let (state, error) = self.now.lock().unwrap().clone(); let mut v = self.about.clone();
        v["id"] = json!(id); v["state"] = json!(state); v["error"] = json!(error); v["url"] = json!(format!("/api/downloads/{id}/file"));
        v["progress"] = json!(match state { "ready" => 1.0, "making" => { let t = tokio::fs::read_to_string(&self.progress).await.unwrap_or_default(); (done(&t) / self.long.max(1.0)).clamp(0.0, 0.99) } _ => 0.0 });
        if state == "ready" { v["size"] = json!(tokio::fs::metadata(&self.path).await.map(|m| m.len()).unwrap_or(0)); }
        v
    }
    fn end(&self) { self.over.store(true, Relaxed); self.stop.notify_one(); if self.made { let (a, b) = (self.path.clone(), self.progress.clone()); tokio::spawn(async move { let _ = tokio::fs::remove_file(a).await; let _ = tokio::fs::remove_file(b).await; }); } }
}
/// Seconds of film that are finished, from what ffmpeg writes about itself.
fn done(t: &str) -> f64 { t.lines().rev().find_map(|l| l.strip_prefix("out_time_us=")?.parse::<f64>().ok()).unwrap_or(0.0) / 1e6 }
fn plain(n: &str) -> String { n.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ") }

#[derive(Deserialize)]
pub struct Ask { kind: String, id: i64, file: Option<i64>, /// 0 is the file as it is
    #[serde(default)] quality: i64 }
pub async fn start(State(app): S, u: User, from: Origin, Json(b): Json<Ask>) -> R<Json<Value>> {
    u.may_download()?; tidy(&app);
    if app.downloads.map.lock().unwrap().values().filter(|j| j.user == u.id).count() >= 100 { return Err(E::bad("A hundred downloads at once is the most. Wait until some are finished.")); }
    let id = random_id(24); let t = stream::to_take(&app, &u, &b.kind, b.id, b.file, &id).await?;
    let small = b.quality > 0; let ext = if small { "mp4".to_string() } else { t.ext.clone() };
    let dir = app.cfg.data.join("cache").join("downloads"); tokio::fs::create_dir_all(&dir).await?;
    let mut about = t.about.clone(); about["ext"] = json!(ext); about["duration"] = json!(t.long); about["quality"] = json!(b.quality); about["size"] = json!(t.size);
    let job = Arc::new(Job { user: u.id, session: u.session, about, path: if small { dir.join(format!("{id}.mp4")) } else { t.path.clone() }, source: t.path.clone(), made: small, name: format!("{}.{ext}", plain(&t.name)), long: t.long, progress: dir.join(format!("{id}.txt")), over: AtomicBool::new(false), stop: Default::default(), now: Mutex::new((if small { "waiting" } else { "ready" }, String::new())), touched: Mutex::new(now()) });
    if small { stream::room_to_convert(&app, &u)?; if !from.local && !u.admin && !u.remote { return Err(E::denied("Your account only works at home.")); } }
    app.downloads.map.lock().unwrap().insert(id.clone(), job.clone());
    if small { let (app, job, q) = (app.clone(), job.clone(), b.quality); tokio::spawn(async move {
        let _turn = app.downloads.turn.lock().await; if job.over.load(Relaxed) { return; }
        job.now.lock().unwrap().0 = "making"; let hw = app.plays.hw();
        let mut r = make(&app, &t, &job, q, &hw).await;
        // A graphics card that cannot do this one leaves it to the processor.
        if r.is_err() && hw != stream::Hw::Off && !job.over.load(Relaxed) { r = make(&app, &t, &job, q, &stream::Hw::Off).await; }
        if job.over.load(Relaxed) { let _ = tokio::fs::remove_file(&job.path).await; return; }
        *job.touched.lock().unwrap() = now();
        *job.now.lock().unwrap() = match r { Ok(()) => ("ready", String::new()), Err(e) => { tracing::warn!("download of {}: {e:#}", job.name); ("failed", if e.to_string() == FULL { "The server's disk is nearly full, so it cannot make a smaller copy. Try the original.".into() } else { "The server could not make a smaller copy. Try the original.".into() }) } };
    }); }
    Ok(Json(job.json(&id).await))
}
const FULL: &str = "the disk is nearly full";
async fn make(app: &App, t: &stream::Taken, job: &Job, quality: i64, hw: &stream::Hw) -> anyhow::Result<()> {
    if stream::disk(&app.cfg.data.join("cache")).is_some_and(|d| d.free < 5 << 30) { anyhow::bail!(FULL); }
    let mut c = stream::copy_of(app, t, quality, &job.path, &job.progress, hw);
    let mut child = c.spawn()?;
    tokio::select! { r = child.wait() => if r?.success() { Ok(()) } else { anyhow::bail!("ffmpeg stopped") }, _ = job.stop.notified() => { let _ = child.kill().await; anyhow::bail!("not wanted any more") } }
}
impl Downloads {
    /// What somebody was making or fetching, when they may no longer have it.
    pub fn end_person(&self, user: i64) { self.end_where(|j| j.user == user); }
    /// The same for one device, when it is signed out.
    pub fn end_session(&self, session: i64) { self.end_where(|j| j.session == session); }
    fn end_where(&self, which: impl Fn(&Job) -> bool) { self.map.lock().unwrap().retain(|_, j| { let gone = which(j); if gone { j.end(); } !gone }); }
}
pub fn tidy(app: &App) { let t = now(); app.downloads.map.lock().unwrap().retain(|_, j| { let keep = *j.touched.lock().unwrap() > t - KEPT || matches!(j.now.lock().unwrap().0, "waiting" | "making"); if !keep { j.end(); } keep }); }
fn find(app: &App, id: &str) -> R<Arc<Job>> { let j = app.downloads.map.lock().unwrap().get(id).cloned().ok_or_else(E::not_found)?; *j.touched.lock().unwrap() = now(); Ok(j) }
pub async fn one(State(app): S, u: User, Path(id): Path<String>) -> R<Json<Value>> { let j = find(&app, &id)?; if j.user != u.id { return Err(E::not_found()); } Ok(Json(j.json(&id).await)) }
pub async fn stop(State(app): S, u: User, Path(id): Path<String>) -> R<Json<Value>> {
    if find(&app, &id).is_ok_and(|j| j.user == u.id) && let Some(j) = app.downloads.map.lock().unwrap().remove(&id) { j.end(); }
    Ok(Json(json!({})))
}
/// The random id is the key, as it is for streams: the phone's own downloader sends no sign-in.
pub async fn file(State(app): S, Path(id): Path<String>, req: Request) -> R<Response> {
    let j = find(&app, &id)?; if j.now.lock().unwrap().0 != "ready" { return Err(E::bad("This download is not ready yet.")); }
    let mut r = ServeFile::new(&j.path).oneshot(req).await?.map(Body::new);
    let ascii: String = j.name.chars().map(|c| if c.is_ascii() && c != '"' && c != '%' { c } else { '_' }).collect();
    let utf: String = j.name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{utf}")) { r.headers_mut().insert(header::CONTENT_DISPOSITION, v); }
    Ok(r)
}
pub async fn words(State(app): S, Path((id, name)): Path<(String, String)>) -> R<Response> { let j = find(&app, &id)?; stream::taken_sub(&app, &j.source, j.about["file"].as_i64().unwrap_or(0), &j.about["subs"], &name).await }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn reads_progress() { assert_eq!(done("frame=1\nout_time_us=1000000\nprogress=continue\nframe=2\nout_time_us=2500000\nprogress=continue\n"), 2.5); assert_eq!(done("out_time_us=N/A\n"), 0.0); }
    #[test] fn names_files() { assert_eq!(plain("What/If: S1 E1\n?"), "What If S1 E1"); }
}
