//! A phone as the remote. A TV that has Mako open keeps one request waiting here, and what a phone
//! asks for comes back as its answer. The TV reports what it shows, and the phone waits for news of that.
use std::{collections::{HashMap, VecDeque}, sync::{Arc, Mutex}, time::{Duration, Instant}};

use axum::{Json, extract::{Path, Query, State}, http::StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Notify, watch};

use crate::{app::{App, E, R, S, now}, auth::{Admin, Origin, User}};

/// How long a request waits for something to happen. Proxies tend to give up after 30 seconds.
const HOLD: Duration = Duration::from_secs(25);
/// Nobody wants a press from a while ago to arrive when the TV comes back.
const STALE: Duration = Duration::from_secs(8);
/// A TV is still there this long after its last request ended: it is about to ask again.
const GRACE: Duration = Duration::from_secs(6);

#[derive(Default)]
pub struct Controls { tvs: Mutex<HashMap<i64, Arc<Tv>>> }
struct Tv { inner: Mutex<Inner>, orders: Notify, news: watch::Sender<u64> }
struct Inner { last: u64, queue: VecDeque<(u64, Instant, Value)>, state: Value, at: Instant, waiting: usize, heard: Option<Instant> }
impl Tv {
    fn on(&self) -> bool { let i = self.inner.lock().unwrap(); i.waiting > 0 || i.heard.is_some_and(|h| h.elapsed() < GRACE) }
    fn send(&self, order: Value) {
        { let mut i = self.inner.lock().unwrap(); i.last += 1; let n = i.last; if i.queue.len() > 60 { i.queue.pop_front(); } i.queue.push_back((n, Instant::now(), order)); }
        self.orders.notify_waiters();
    }
    fn view(&self) -> Value { let on = self.on(); let i = self.inner.lock().unwrap(); json!({ "on": on, "rev": *self.news.borrow(), "state": if on { i.state.clone() } else { Value::Null }, "age": i.at.elapsed().as_millis() as u64 }) }
}
/// Counts a waiting TV for as long as its request is open.
struct Here(Arc<Tv>);
impl Here { fn new(t: Arc<Tv>) -> Here { let new = !t.on(); t.inner.lock().unwrap().waiting += 1; if new { t.news.send_modify(|n| *n += 1); } Here(t) } }
impl Drop for Here { fn drop(&mut self) { let mut i = self.0.inner.lock().unwrap(); i.waiting -= 1; i.heard = Some(Instant::now()); } }

impl Controls {
    fn tv(&self, session: i64) -> Arc<Tv> {
        // Numbers start at the clock, so a TV that knew this server before a restart does not wait for ones that never come.
        self.tvs.lock().unwrap().entry(session).or_insert_with(|| Arc::new(Tv { inner: Mutex::new(Inner { last: now() as u64 * 1000, queue: VecDeque::new(), state: Value::Null, at: Instant::now(), waiting: 0, heard: None }), orders: Notify::new(), news: watch::Sender::new(1) })).clone()
    }
    fn find(&self, session: i64) -> Option<Arc<Tv>> { self.tvs.lock().unwrap().get(&session).cloned() }
    pub fn on(&self, session: i64) -> bool { self.find(session).is_some_and(|t| t.on()) }
    /// For a device that was signed out: its next request says so.
    pub fn forget(&self, session: i64) { if let Some(t) = self.tvs.lock().unwrap().remove(&session) { t.orders.notify_waiters(); } }
    /// Something about the person changed, such as the look they chose.
    pub fn renew(&self, session: i64) { if let Some(t) = self.find(session).filter(|t| t.on()) { t.send(json!({ "do": "renew" })); } }
    pub fn say(&self, session: i64, text: &str) -> bool { match self.find(session).filter(|t| t.on()) { Some(t) => { t.send(json!({ "do": "say", "text": text })); true } None => false } }
}

/* ---------- The TV's side ---------- */

#[derive(Deserialize)]
pub struct After { after: Option<u64> }
pub async fn listen(State(app): S, u: User, Json(b): Json<After>) -> R<Json<Value>> {
    let tv = app.controls.tv(u.session);
    let _here = Here::new(tv.clone());
    let after = b.after.unwrap_or_else(|| tv.inner.lock().unwrap().last);
    let until = tokio::time::Instant::now() + HOLD;
    loop {
        let news = tv.orders.notified();
        tokio::pin!(news);
        // Listening starts before looking, or an order that arrives in between would wait for the next one.
        news.as_mut().enable();
        let got: Vec<Value> = {
            let mut i = tv.inner.lock().unwrap();
            i.queue.retain(|(n, t, _)| *n > after && t.elapsed() < STALE);
            i.queue.iter().map(|(n, _, o)| { let mut o = o.clone(); o["n"] = json!(n); o }).collect()
        };
        if !got.is_empty() { return Ok(Json(json!({ "after": got.last().unwrap()["n"], "orders": got }))); }
        if app.controls.find(u.session).is_none_or(|t| !Arc::ptr_eq(&t, &tv)) { return Ok(Json(json!({ "after": after, "orders": [] }))); }
        if tokio::time::timeout_at(until, news).await.is_err() { return Ok(Json(json!({ "after": after, "orders": [] }))); }
    }
}
/// What is on the TV right now. The phone draws its remote from this.
pub async fn report(State(app): S, u: User, Json(b): Json<Value>) -> R<Json<Value>> {
    if !b.is_object() || b.to_string().len() > 24_000 { return Err(E::bad("That is not a state.")); }
    let tv = app.controls.tv(u.session);
    { let mut i = tv.inner.lock().unwrap(); i.state = b; i.at = Instant::now(); }
    tv.news.send_modify(|n| *n += 1);
    Ok(Json(json!({})))
}

/* ---------- The phone's side ---------- */

/// Your own TVs, and everyone's when the owner shares them: then only at home, and not for people with an age limit.
fn shared(app: &App, u: &User, from: Origin) -> bool { app.settings().share_tvs && from.local && u.max_age.is_none() }
type Row = (i64, i64, String, i64, String);
async fn reach(app: &App, u: &User, from: Origin, id: i64) -> R<(Row, Arc<Tv>)> {
    let r: Row = sqlx::query_as("SELECT s.id, s.user_id, s.device, s.seen, u.name FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.id = ? AND s.platform = 'tv'").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    if r.1 != u.id && !u.admin && !shared(app, u, from) { return Err(E::not_found()); }
    let tv = app.controls.tv(id);
    Ok((r, tv))
}
pub async fn list(State(app): S, u: User, from: Origin) -> R<Json<Value>> {
    let all: Vec<Row> = sqlx::query_as("SELECT s.id, s.user_id, s.device, s.seen, u.name FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.platform = 'tv' AND (?1 OR s.user_id = ?2) ORDER BY s.seen DESC").bind(shared(&app, &u, from)).bind(u.id).fetch_all(&app.db).await?;
    let (on, off): (Vec<Row>, Vec<Row>) = all.into_iter().partition(|r| app.controls.on(r.0));
    let mut out: Vec<Value> = vec![]; let mut names: Vec<(i64, String)> = vec![];
    for r in on.iter().chain(off.iter()) {
        let live = app.controls.on(r.0);
        // A TV that was signed in more than once is one TV to the person holding the phone.
        if !live && (names.contains(&(r.1, r.2.clone())) || now() - r.3 > 60 * 86400) { continue; }
        names.push((r.1, r.2.clone()));
        let mut v = app.controls.find(r.0).filter(|_| live).map(|t| t.view()).unwrap_or(json!({ "on": false, "rev": 0, "state": null, "age": 0 }));
        v["id"] = json!(r.0); v["name"] = json!(r.2); v["user"] = json!(r.4); v["mine"] = json!(r.1 == u.id); v["seen"] = json!(r.3);
        out.push(v);
    }
    Ok(Json(json!(out)))
}
#[derive(Deserialize)]
pub struct Rev { rev: Option<u64> }
/// Answers at once when the phone has not seen the latest, else as soon as something changes.
pub async fn watch(State(app): S, u: User, from: Origin, Path(id): Path<i64>, Query(q): Query<Rev>) -> R<Json<Value>> {
    let (r, tv) = reach(&app, &u, from, id).await?;
    if q.rev.is_some() {
        let mut news = tv.news.subscribe();
        // A TV that goes away says nothing, so this also looks by itself.
        let until = Instant::now() + HOLD;
        while Some(*news.borrow_and_update()) == q.rev && tv.on() && Instant::now() < until { let _ = tokio::time::timeout(Duration::from_secs(3), news.changed()).await; }
    }
    let mut v = tv.view(); v["id"] = json!(r.0); v["name"] = json!(r.2); v["user"] = json!(r.4); v["mine"] = json!(r.1 == u.id);
    Ok(Json(v))
}
/// Whether a TV can make sense of it. A Roku stops the whole app over text where it expects a number.
fn sound(b: &Value) -> bool {
    let small = |k: &str| b[k].as_f64().is_some_and(|n| n.abs() <= 100_000.0);
    b.to_string().len() <= 2000 && match b["do"].as_str() {
        Some("play" | "pause" | "toggle" | "stop" | "live" | "next" | "mute") => true,
        Some("skip" | "zap" | "volume") => small("by"),
        Some("seek") => b["to"].as_f64().is_some_and(|n| n >= 0.0),
        Some("key") => matches!(b["key"].as_str(), Some("up" | "down" | "left" | "right" | "ok" | "back" | "home")),
        Some("open") => matches!(b["kind"].as_str(), Some("movie" | "episode" | "recording" | "channel")) && (b["id"].is_string() || b["id"].is_i64()) && (b["from"].is_null() || small("from")),
        Some("sub") => b["id"].is_string() || b["id"].is_null(),
        Some("audio") => b["id"].is_i64(),
        Some("search" | "say") => b["text"].is_string(),
        _ => false,
    }
}
pub async fn order(State(app): S, u: User, from: Origin, Path(id): Path<i64>, Json(b): Json<Value>) -> R<Json<Value>> {
    let (r, tv) = reach(&app, &u, from, id).await?;
    if !sound(&b) { return Err(E::bad("This TV does not know that.")); }
    if !tv.on() { return Err(E(StatusCode::CONFLICT, format!("{} is not listening. Open Mako on it first.", r.2))); }
    // The TV plays with its own account's rights. What is sent there also has to be something this person may see.
    if b["do"] == "open" && r.1 != u.id {
        let item = b["id"].as_i64();
        let ok = match b["kind"].as_str() {
            Some("channel") => u.live().is_ok(),
            // A recording that went into a library is seen by those who may open that library.
            Some("recording") => u.live().is_ok() && sqlx::query_scalar::<_, Option<i64>>("SELECT library_id FROM recordings WHERE id = ?").bind(item).fetch_optional(&app.db).await?.is_some_and(|l| u.may_open(l.unwrap_or(0))),
            Some("movie") => sqlx::query_scalar::<_, i64>(&format!("SELECT COUNT(*) FROM titles t WHERE t.id = ? AND {}", u.sees())).bind(item).fetch_one(&app.db).await? > 0,
            Some("episode") => sqlx::query_scalar::<_, i64>(&format!("SELECT COUNT(*) FROM episodes e JOIN titles t ON t.id = e.title_id WHERE e.id = ? AND {}", u.sees())).bind(item).fetch_one(&app.db).await? > 0,
            _ => false,
        };
        if !ok { return Err(E::not_found()); }
    }
    tv.send(b);
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Words { text: String }
/// A message on every TV that is on.
pub async fn announce(State(app): S, _: Admin, Json(b): Json<Words>) -> R<Json<Value>> {
    let t: String = b.text.trim().chars().take(200).collect();
    if t.is_empty() { return Err(E::bad("Write a message first.")); }
    let ids: Vec<i64> = app.controls.tvs.lock().unwrap().keys().copied().collect();
    Ok(Json(json!({ "sent": ids.into_iter().filter(|i| app.controls.say(*i, &t)).count() })))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test] async fn orders_reach_a_waiting_tv() {
        let c = Controls::default(); let tv = c.tv(7);
        assert!(!c.on(7) && !c.say(7, "nobody is there"));
        let here = Here::new(tv.clone()); assert!(c.on(7));
        let first = tv.inner.lock().unwrap().last;
        assert!(c.say(7, "hello"));
        assert_eq!(tv.inner.lock().unwrap().queue.back().unwrap().0, first + 1);
        drop(here); assert!(c.on(7), "it is about to ask again");
        c.forget(7); assert!(!c.on(7));
    }
    #[test] fn only_orders_a_tv_understands() {
        for b in [json!({ "do": "skip", "by": -10 }), json!({ "do": "open", "kind": "channel", "id": "x" }), json!({ "do": "open", "kind": "movie", "id": 3, "from": 12.5 }), json!({ "do": "sub", "id": null }), json!({ "do": "seek", "to": 1798137011.2 })] { assert!(sound(&b), "{b}"); }
        for b in [json!({}), json!({ "do": "skip", "by": "Sam" }), json!({ "do": "zap" }), json!({ "do": "key", "key": "power" }), json!({ "do": "open", "kind": "file", "id": 1 }), json!({ "do": "say", "text": 5 }), json!([1])] { assert!(!sound(&b), "{b}"); }
    }
}
