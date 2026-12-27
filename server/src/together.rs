//! Watching together. The server keeps one clock per group, and every player follows it. Pausing, playing
//! and jumping count for everybody, and when one of them has to load, the others wait.
use std::{collections::HashMap, sync::{Arc, Mutex}, time::{Duration, Instant}};

use axum::{Json, extract::{Path, State}};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::watch;

use crate::{app::{App, E, R, S, random_id}, auth::User};

/// How long a request waits for something to happen. Proxies tend to give up after 30 seconds.
const HOLD: Duration = Duration::from_secs(25);
/// Somebody whose app is gone or asleep has left after this long.
const GRACE: Duration = Duration::from_secs(10);
/// The longest the others wait for one device.
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct Parties { all: Mutex<HashMap<String, Arc<Party>>> }
pub struct Party { code: String, room: Mutex<Room>, news: watch::Sender<u64> }
struct Member { n: u64, key: (i64, String), name: String, device: String, /// Has played along before. Somebody who just joins catches up and holds nobody up.
    along: bool, ready: bool, /// The last jump this player has made
    seen: u64, late: Instant, waiting: usize, heard: Instant }
struct Note { n: u64, by: u64, who: String, what: &'static str, to: f64 }
struct Room { kind: String, id: i64, playing: bool, /// Where it was at `since`, and whether it has moved on from there
    at: f64, since: Instant, moving: bool, /// The revision of the last jump. Everyone has to be there before it goes on.
    moved: u64, rev: u64, count: u64, note: Option<Note>, members: Vec<Member> }

impl Room {
    fn new(kind: &str, id: i64, at: f64, playing: bool, t: Instant) -> Room { Room { kind: kind.into(), id, playing, at, since: t, moving: playing, moved: 1, rev: 1, count: 0, note: None, members: vec![] } }
    fn position(&self, t: Instant) -> f64 { if self.moving { self.at + t.duration_since(self.since).as_secs_f64() } else { self.at } }
    fn held(&self, t: Instant) -> Vec<&Member> {
        if self.members.len() < 2 || !self.playing { return vec![]; }
        self.members.iter().filter(|m| m.along && (!m.ready || m.seen < self.moved) && t.duration_since(m.late) < PATIENCE).collect()
    }
    /// Takes out who left and starts or stops the clock. Says whether anything changed.
    fn settle(&mut self, t: Instant) -> bool {
        let before = self.members.len(); let mut left = None;
        self.members.retain(|m| { let here = m.waiting > 0 || t.duration_since(m.heard) < GRACE; if !here { left = Some((m.n, m.name.clone())); } here });
        if let Some((n, who)) = left { self.say(n, &who, "left", 0.0); }
        let go = self.playing && self.held(t).is_empty(); let turned = go != self.moving;
        if turned { self.at = self.position(t); self.since = t; self.moving = go; }
        let news = turned || before != self.members.len();
        if news { self.rev += 1; } news
    }
    fn say(&mut self, by: u64, who: &str, what: &'static str, to: f64) { self.count += 1; self.note = Some(Note { n: self.count, by, who: who.into(), what, to }); }
    fn jump(&mut self, to: f64, t: Instant) { self.at = to.max(0.0); self.since = t; self.rev += 1; self.moved = self.rev; for m in &mut self.members { m.late = t; } }
    /// Does what one of them asked for. Nothing happens when it is already so.
    fn obey(&mut self, by: u64, who: &str, o: &Tell, t: Instant) {
        match o.order.as_str() {
            "play" if !self.playing => { self.playing = true; for m in &mut self.members { m.late = t; } self.say(by, who, "play", 0.0); }
            "pause" if self.playing => {
                let at = self.position(t); self.playing = false; self.moving = false;
                // Where that person's picture stopped, unless it was somewhere else altogether.
                self.at = o.to.filter(|x| (x - at).abs() < 3.0).unwrap_or(at); self.since = t; self.say(by, who, "pause", 0.0);
            }
            "seek" => { let Some(to) = o.to else { return }; self.jump(to, t); self.say(by, who, "seek", to); }
            "open" => { let (Some(k), Some(id)) = (&o.kind, o.id) else { return }; self.kind = k.clone(); self.id = id; self.playing = true; self.jump(0.0, t); for m in &mut self.members { m.ready = false; } self.say(by, who, "open", 0.0); }
            _ => return,
        }
        self.rev += 1;
    }
    fn view(&self, code: &str, you: u64, t: Instant) -> Value {
        json!({ "code": code, "rev": self.rev, "kind": self.kind, "id": self.id, "playing": self.playing, "moving": self.moving, "position": self.position(t), "moved": self.moved, "you": you,
            "people": self.members.iter().map(|m| json!({ "n": m.n, "name": m.name, "device": m.device })).collect::<Vec<_>>(), "waiting": self.held(t).iter().map(|m| m.n).collect::<Vec<_>>(),
            "note": self.note.as_ref().map(|n| json!({ "n": n.n, "by": n.by, "who": n.who, "what": n.what, "to": n.to })) })
    }
}
impl Party {
    /// Changes something, and wakes everyone when that was news.
    fn with<T>(&self, f: impl FnOnce(&mut Room, Instant) -> T) -> T {
        let mut r = self.room.lock().unwrap(); let (was, t) = (r.rev, Instant::now());
        let out = f(&mut r, t); r.settle(t); let rev = r.rev; drop(r);
        if rev != was { self.news.send_replace(rev); } out
    }
}
impl Parties {
    fn find(&self, code: &str) -> R<Arc<Party>> { self.all.lock().unwrap().get(code).cloned().ok_or_else(E::not_found) }
    /// Groups with somebody in them. The rest are forgotten here.
    fn on(&self) -> Vec<Arc<Party>> {
        let mut all = self.all.lock().unwrap();
        all.retain(|_, p| !p.with(|r, t| { r.settle(t); r.members.is_empty() && t.duration_since(r.since) > PATIENCE }));
        all.values().filter(|p| !p.room.lock().unwrap().members.is_empty()).cloned().collect()
    }
}
/// Counts somebody as there for as long as their request is open.
struct Here(Arc<Party>, u64);
impl Drop for Here { fn drop(&mut self) { let mut r = self.0.room.lock().unwrap(); if let Some(m) = r.members.iter_mut().find(|m| m.n == self.1) { m.waiting -= 1; m.heard = Instant::now(); } } }

/// The title it belongs to, when this person may see it.
async fn title(app: &App, u: &User, kind: &str, id: i64) -> R<i64> {
    let sql = match kind { "movie" => "SELECT t.id FROM titles t WHERE t.kind = 'movie' AND t.id = ? AND ", "episode" => "SELECT t.id FROM episodes e JOIN titles t ON t.id = e.title_id WHERE e.id = ? AND ", _ => return Err(E::bad("Only movies and episodes can be watched together.")) };
    sqlx::query_scalar(&format!("{sql}{}", u.sees())).bind(id).fetch_optional(&app.db).await?.ok_or_else(|| E::denied("This is not available for your account."))
}

#[derive(Deserialize)]
pub struct Start { kind: String, id: i64, #[serde(default)] position: f64, #[serde(default = "yes")] playing: bool }
fn yes() -> bool { true }
pub async fn start(State(app): S, u: User, Json(b): Json<Start>) -> R<Json<Value>> {
    title(&app, &u, &b.kind, b.id).await?;
    if app.parties.on().len() >= 50 { return Err(E::bad("Too many groups are watching right now.")); }
    let code = random_id(10);
    let at = if b.position.is_finite() { b.position.max(0.0) } else { 0.0 };
    app.parties.all.lock().unwrap().insert(code.clone(), Arc::new(Party { code: code.clone(), room: Mutex::new(Room::new(&b.kind, b.id, at, b.playing, Instant::now())), news: watch::Sender::new(1) }));
    Ok(Json(json!({ "code": code })))
}
/// What others are watching together right now, as far as this person may see it.
pub async fn list(State(app): S, u: User) -> R<Json<Value>> { Ok(Json(json!(open(&app, &u).await?.into_iter().map(|(_, v)| v).collect::<Vec<_>>()))) }
pub async fn open(app: &App, u: &User) -> R<Vec<(i64, Value)>> {
    let mut out = vec![];
    for p in app.parties.on() {
        // Somebody already in it on this device has nothing to join.
        let (kind, id, v) = { let r = p.room.lock().unwrap(); if r.members.iter().any(|m| m.key.0 == u.session) { continue; } let mut who: Vec<&str> = r.members.iter().map(|m| m.name.as_str()).collect(); who.dedup(); (r.kind.clone(), r.id, json!({ "code": p.code, "kind": r.kind, "id": r.id, "who": who })) };
        if let Ok(t) = title(app, u, &kind, id).await { out.push((t, v)); }
    }
    out.sort_by(|a, b| a.1["code"].as_str().cmp(&b.1["code"].as_str())); Ok(out)
}

#[derive(Deserialize)]
pub struct Listen { me: String, rev: Option<u64> }
/// Joins, stays in, and waits for news.
pub async fn listen(State(app): S, u: User, Path(code): Path<String>, Json(b): Json<Listen>) -> R<Json<Value>> {
    let p = app.parties.find(&code)?;
    let (kind, id) = { let r = p.room.lock().unwrap(); (r.kind.clone(), r.id) };
    title(&app, &u, &kind, id).await?;
    if b.me.len() > 40 || { let r = p.room.lock().unwrap(); r.members.len() >= 30 && !r.members.iter().any(|m| m.key.0 == u.session && m.key.1 == b.me) } { return Err(E::bad("This group is full.")); }
    let mut news = p.news.subscribe(); let key = (u.session, b.me);
    let you = p.with(|r, t| {
        if let Some(m) = r.members.iter_mut().find(|m| m.key == key) { m.waiting += 1; m.heard = t; return m.n; }
        r.count += 1; let n = r.count;
        // The first one in was already watching.
        let first = r.members.is_empty();
        r.members.push(Member { n, key: key.clone(), name: u.name.clone(), device: u.device.clone(), along: false, ready: false, seen: 0, late: t, waiting: 1, heard: t });
        r.rev += 1; if !first { r.say(n, &u.name, "join", 0.0); } n
    });
    let _here = Here(p.clone(), you); let until = Instant::now() + HOLD;
    loop {
        // Somebody going away says nothing, and neither does a wait that took too long, so this also looks by itself.
        let v = p.with(|r, t| { r.settle(t); (Some(r.rev) != b.rev || t >= until).then(|| r.view(&code, you, t)) });
        if let Some(v) = v { return Ok(Json(v)); }
        let _ = tokio::time::timeout(Duration::from_secs(1), news.changed()).await;
    }
}

#[derive(Deserialize)]
pub struct Tell { me: String, #[serde(default)] seen: u64, #[serde(default)] ready: bool, position: Option<f64>, #[serde(default, rename = "do")] order: String, to: Option<f64>, kind: Option<String>, id: Option<i64>, /// What was on when this was asked for
    on: Option<i64> }
/// How somebody's player is doing, and what they asked for.
pub async fn tell(State(app): S, u: User, Path(code): Path<String>, Json(b): Json<Tell>) -> R<Json<Value>> {
    let p = app.parties.find(&code)?;
    if b.order == "open" { title(&app, &u, b.kind.as_deref().unwrap_or(""), b.id.unwrap_or(0)).await?; }
    if [b.position, b.to].iter().flatten().any(|x| !x.is_finite()) { return Err(E::bad("That is not a place in a video.")); }
    let key = (u.session, b.me.clone());
    p.with(|r, t| {
        let alone = r.members.len() == 1; let here = b.on.is_none_or(|x| x == r.id);
        let Some(m) = r.members.iter_mut().find(|m| m.key == key) else { return Err(E::not_found()) };
        let n = m.n; m.heard = t;
        if here {
            let ready = b.ready && b.seen >= r.moved;
            if !ready && m.ready { m.late = t; }
            m.ready = ready; m.seen = b.seen; m.along |= ready;
            // With nobody to keep up with, the clock follows the one who watches.
            if alone && let Some(x) = b.position.filter(|_| b.seen >= r.moved) { r.at = x; r.since = t; }
            if !b.order.is_empty() { r.obey(n, &u.name, &b, t); }
        }
        r.settle(t); Ok(Json(r.view(&code, n, t)))
    })
}
#[derive(Deserialize)]
pub struct Leave { me: String }
pub async fn leave(State(app): S, u: User, Path(code): Path<String>, Json(b): Json<Leave>) -> R<Json<Value>> {
    if let Ok(p) = app.parties.find(&code) { p.with(|r, _| { if let Some(i) = r.members.iter().position(|m| m.key.0 == u.session && m.key.1 == b.me) { let m = r.members.remove(i); r.rev += 1; r.say(m.n, &m.name, "left", 0.0); } }); }
    Ok(Json(json!({})))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn member(r: &mut Room, name: &str, t: Instant) -> u64 { r.count += 1; let n = r.count; r.members.push(Member { n, key: (n as i64, String::new()), name: name.into(), device: "TV".into(), along: true, ready: true, seen: r.moved, late: t, waiting: 1, heard: t }); n }
    fn ask(order: &str, to: Option<f64>) -> Tell { Tell { me: String::new(), seen: 0, ready: true, position: None, order: order.into(), to, kind: None, id: None, on: None } }
    const S: Duration = Duration::from_secs(1);

    #[test] fn one_clock_for_everybody() {
        let t = Instant::now(); let mut r = Room::new("movie", 1, 100.0, true, t); let a = member(&mut r, "Ann", t); member(&mut r, "Ben", t);
        assert_eq!(r.position(t + 5 * S), 105.0);
        r.obey(a, "Ann", &ask("pause", Some(105.4)), t + 5 * S); r.settle(t + 5 * S);
        assert_eq!(r.position(t + 60 * S), 105.4, "where Ann's picture stopped");
        let rev = r.rev; r.obey(a, "Ann", &ask("pause", None), t + 61 * S); assert_eq!(r.rev, rev, "already paused");
        r.obey(a, "Ann", &ask("play", None), t + 62 * S); r.settle(t + 62 * S);
        assert_eq!(r.position(t + 63 * S), 106.4); assert_eq!(r.note.as_ref().unwrap().what, "play");
    }
    #[test] fn a_jump_waits_for_the_slowest() {
        let t = Instant::now(); let mut r = Room::new("movie", 1, 0.0, true, t); let a = member(&mut r, "Ann", t); member(&mut r, "Ben", t);
        r.obey(a, "Ann", &ask("seek", Some(600.0)), t); r.settle(t);
        assert!(!r.moving && r.held(t).len() == 2);
        let moved = r.moved; r.members[0].seen = moved; r.settle(t + S); assert!(!r.moving && r.held(t + S)[0].name == "Ben"); assert_eq!(r.position(t + S), 600.0);
        r.members[1].seen = moved; assert!(r.settle(t + 2 * S)); assert_eq!(r.position(t + 3 * S), 601.0);
    }
    #[test] fn nobody_waits_forever_or_for_somebody_new() {
        let t = Instant::now(); let mut r = Room::new("movie", 1, 0.0, true, t); member(&mut r, "Ann", t); member(&mut r, "Ben", t);
        r.members[1].ready = false; r.members[1].along = false; r.settle(t); assert!(r.moving, "Ben has only just joined");
        r.members[1].along = true; r.settle(t); assert!(!r.moving);
        assert!(r.settle(t + PATIENCE) && r.moving, "long enough");
        r.members[1].waiting = 0; assert!(r.settle(t + PATIENCE + S)); assert_eq!(r.members.len(), 1); assert_eq!(r.note.as_ref().unwrap().what, "left");
        r.members[0].ready = false; r.settle(t + PATIENCE + S); assert!(r.moving, "somebody alone is never held up");
    }
}
