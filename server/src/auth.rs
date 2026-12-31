use std::{collections::HashMap, net::{IpAddr, SocketAddr}, sync::{Arc, LazyLock, Mutex}};

use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::{SaltString, rand_core::OsRng}};
use axum::{Json, extract::{ConnectInfo, FromRequestParts, Path, State}, http::{HeaderMap, StatusCode, header, request::Parts}, response::{IntoResponse, Response}};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::app::{App, E, R, S, is_private, now, random_id, sha};

#[derive(FromRow, Clone, Debug)]
pub struct User { pub id: i64, pub name: String, pub admin: bool, pub hue: i64, /// A drawing's name, `photo:…`, or nothing for the first letters of the name
    pub face: String, pub look: Option<String>, pub max_age: Option<i64>, pub live: bool, pub libraries: Option<String>, /// Away from home, recording, and how many devices at once (0 is any number)
    pub remote: bool, pub record: bool, /// Taking videos along on a phone
    pub download: bool, pub streams: i64, /// Asking for what is not here: 0 no, 1 when the owner agrees, 2 straight away
    pub request: i64, /// Cannot use the server for now
    pub paused: bool, #[sqlx(default)] pub session: i64, #[sqlx(default)] pub device: String, #[sqlx(default)] pub platform: String, /// Libraries of one kind stay separate instead of being shown as one
    pub apart: bool, /// Only this library counts for now, 0 is all of them
    #[sqlx(default)] pub only: i64 }
impl User {
    /// The same person looking into one library, so everything they are shown comes from there. 0 is all of them.
    pub fn within(mut self, library: i64) -> User { self.only = library.max(0); self }
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "admin": self.admin, "hue": self.hue, "face": self.face, "maxAge": self.max_age, "live": self.live, "libraries": self.libs(), "remote": self.remote, "record": self.record, "download": self.download, "streams": self.streams, "request": self.request, "paused": self.paused })
    }
    pub fn libs(&self) -> Option<Vec<i64>> { self.libraries.as_deref().and_then(|s| serde_json::from_str(s).ok()) }
    /// Whether this person may open a library. 0 stands for none in particular.
    pub fn may_open(&self, library: i64) -> bool { library == 0 || self.admin || self.libs().is_none_or(|l| l.contains(&library)) }
    /// SQL that keeps a query on table alias `t` to titles this person may see. Built from integers only.
    pub fn sees(&self) -> String {
        let mut w = if self.only > 0 { format!("t.library_id = {}", self.only) } else { String::from("1") };
        if self.admin { return w; }
        if self.libraries.is_some() {
            let ids = self.libs().unwrap_or_default().iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            w += &format!(" AND t.library_id IN ({ids})");
        }
        // Unrated titles stay hidden from age-limited people: better to miss one than to show the wrong one.
        if let Some(a) = self.max_age { w += &format!(" AND t.age IS NOT NULL AND t.age <= {a}"); }
        w
    }
    pub fn live(&self) -> R<()> { if self.live || self.admin { Ok(()) } else { Err(E::denied("Live TV is turned off for your account.")) } }
    pub fn may_record(&self) -> R<()> { self.live()?; if self.record || self.admin { Ok(()) } else { Err(E::denied("Recording is turned off for your account.")) } }
    pub fn may_download(&self) -> R<()> { if self.download || self.admin { Ok(()) } else { Err(E::denied("Downloads are turned off for your account.")) } }
    pub(crate) fn welcome(&self, from: Origin) -> R<()> {
        if self.admin { return Ok(()); }
        if self.paused { return Err(E::denied("Your account is paused. Ask the owner of this server.")); }
        if !self.remote && !from.local { return Err(E::denied("Your account only works at home.")); }
        Ok(())
    }
}
pub(crate) const COLS: &str = "u.id, u.name, u.admin, u.hue, u.face, u.look, u.max_age, u.live, u.libraries, u.remote, u.record, u.download, u.streams, u.request, u.paused, u.apart";

/// Whoever is signed in; extracting `Admin` also requires the admin role.
pub struct Admin(#[allow(dead_code)] pub User);
/// Where a request came from.
#[derive(Clone, Copy)]
pub struct Origin { pub ip: IpAddr, pub local: bool, pub secure: bool }

#[derive(Clone, Copy)]
pub struct Secure;

impl<X: Send + Sync> FromRequestParts<X> for Origin {
    type Rejection = E;
    async fn from_request_parts(p: &mut Parts, _: &X) -> R<Self> {
        let peer = p.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip()).unwrap_or(IpAddr::from([0, 0, 0, 0])).to_canonical();
        let h = &p.headers;
        // Behind a proxy everyone looks local, so any sign of forwarding means "remote".
        let forwarded = ["x-forwarded-for", "forwarded", "x-real-ip", "cf-connecting-ip"].iter().any(|k| h.contains_key(*k));
        // The last one is what the proxy itself saw. Some proxies add a line of their own instead of adding to the one that came in.
        let ip = h.get_all("x-forwarded-for").iter().next_back().and_then(|v| v.to_str().ok()).and_then(|v| v.split(',').next_back()).and_then(|v| v.trim().parse().ok()).filter(|_| is_private(peer)).unwrap_or(peer);
        let secure = p.extensions.get::<Secure>().is_some() || h.get("x-forwarded-proto").is_some_and(|v| v == "https");
        Ok(Origin { ip, local: is_private(peer) && !forwarded, secure })
    }
}
/// Who to count tries for. Whoever has an IPv6 address has a whole network of them, so there the network counts.
pub(crate) fn whose(ip: IpAddr) -> String {
    match ip.to_canonical() { IpAddr::V4(v) => v.to_string(), IpAddr::V6(v) => { let s = v.segments(); format!("{:x}:{:x}:{:x}:{:x}", s[0], s[1], s[2], s[3]) } }
}
fn token(h: &HeaderMap) -> Option<String> {
    if let Some(t) = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")) { return Some(t.to_string()); }
    h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| c.trim().strip_prefix("mako=").map(str::to_string))
}
/// An app that was not opened for this long signs in again. The browser forgets its cookie after a year as well.
const UNUSED: i64 = 400 * 86400;
pub(crate) async fn session_user(app: &App, tok: &str, from: Origin) -> R<User> {
    let no = || E(StatusCode::UNAUTHORIZED, "Sign in to continue.".into());
    let u: User = sqlx::query_as(&format!("SELECT {COLS}, s.id AS session, s.device, s.platform FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.token = ? AND s.seen > ?")).bind(sha(tok)).bind(now() - UNUSED).fetch_optional(&app.db).await?.ok_or_else(no)?;
    let t = now();
    u.welcome(from)?;
    if app.auth.touch(u.session, t) {
        let ip = from.ip.to_string();
        sqlx::query("UPDATE sessions SET seen = ?, ip = ? WHERE id = ?").bind(t).bind(ip).bind(u.session).execute(&app.db).await?;
    }
    Ok(u)
}
pub(crate) async fn forget_unused(app: &App) -> R<()> { sqlx::query("DELETE FROM sessions WHERE seen <= ?").bind(now() - UNUSED).execute(&app.db).await?; Ok(()) }
pub(crate) async fn create_session(app: &App, user: i64, device: &str, platform: &str, from: Origin) -> R<(String, User)> {
    let u: User = sqlx::query_as(&format!("SELECT {COLS} FROM users u WHERE id = ?")).bind(user).fetch_one(&app.db).await?;
    u.welcome(from)?;
    let token = random_id(43);
    let short = |s: &str, or: &str| { let s: String = s.trim().chars().take(60).collect(); if s.is_empty() { or.to_string() } else { s } };
    let sid = sqlx::query("INSERT INTO sessions (token, user_id, device, platform, ip, created, seen) VALUES (?,?,?,?,?,?,?)").bind(sha(&token)).bind(user)
        .bind(short(device, "Jellyfin")).bind(short(platform, "jellyfin")).bind(from.ip.to_string()).bind(now()).bind(now()).execute(&app.db).await?.last_insert_rowid();
    let mut u = u; u.session = sid; u.device = short(device, "Jellyfin"); u.platform = short(platform, "jellyfin");
    Ok((token, u))
}
impl FromRequestParts<Arc<App>> for User {
    type Rejection = E;
    async fn from_request_parts(p: &mut Parts, app: &Arc<App>) -> R<Self> {
        let no = || E(StatusCode::UNAUTHORIZED, "Sign in to continue.".into());
        let tok = token(&p.headers).ok_or_else(no)?;
        let from = Origin::from_request_parts(p, app).await?;
        session_user(app, &tok, from).await
    }
}
impl FromRequestParts<Arc<App>> for Admin {
    type Rejection = E;
    async fn from_request_parts(p: &mut Parts, app: &Arc<App>) -> R<Self> {
        let u = User::from_request_parts(p, app).await?;
        if u.admin { Ok(Admin(u)) } else { Err(E::denied("Only the server's owner can do that.")) }
    }
}

struct Link { quick: Option<crate::jellyfin::ClientInfo>, ip: IpAddr, code: String, device: String, platform: String, expires: i64, user: Option<i64> }
#[derive(Default)]
pub struct Guards { /// How many tries, until when to wait, and when the last one was
    fails: Mutex<HashMap<String, (u32, i64, i64)>>, seen: Mutex<HashMap<i64, i64>>, links: Mutex<HashMap<String, Link>>, setup: tokio::sync::Mutex<()> }
impl Guards {
    fn touch(&self, id: i64, t: i64) -> bool {
        let mut m = self.seen.lock().unwrap();
        if m.get(&id).is_some_and(|l| t - l < 60) { return false; }
        m.insert(id, t); true
    }
    /// Five free tries, then a wait that doubles up to fifteen minutes.
    /// Counts a try before it is known to be wrong, so that many at once do not slip through together. `clear` takes it back.
    pub(crate) fn attempt(&self, key: &str) -> R<()> {
        let mut m = self.fails.lock().unwrap();
        let t = now();
        if let Some((_, until, _)) = m.get(key).filter(|x| x.1 > t) { return Err(E(StatusCode::TOO_MANY_REQUESTS, format!("Too many tries. Wait {} seconds and try again.", until - t))); }
        if m.len() > 10_000 { m.retain(|_, (_, u, _)| *u > t); }
        let e = m.entry(key.to_string()).or_insert((0, 0, t));
        // Yesterday's mistakes do not count towards today's.
        if t - e.2 > FORGIVEN { *e = (0, 0, t); }
        e.0 += 1; e.2 = t;
        if e.0 >= 5 { e.1 = t + (15i64 << (e.0 - 5).min(6)).min(900); }
        Ok(())
    }
    pub(crate) fn clear(&self, key: &str) { self.fails.lock().unwrap().remove(key); }
    /// That one try was right, which says nothing about the ones before it.
    fn fine(&self, key: &str) { if let Some(e) = self.fails.lock().unwrap().get_mut(key) { e.0 = e.0.saturating_sub(1); e.1 = 0; } }
}
const FORGIVEN: i64 = 24 * 3600;
/// Checking a password takes 19 MB and a processor for a moment, on purpose. More at once than this would take the server down with it.
static HASHING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

/// In bytes, so that nobody makes the server chew on megabytes.
const LONGEST: usize = 1024;
async fn hash_password(p: String) -> R<String> {
    if p.chars().count() < 6 { return Err(E::bad("Use a password of at least 6 characters.")); }
    if p.len() > LONGEST { return Err(E::bad("That password is too long.")); }
    let _turn = HASHING.acquire().await?;
    Ok(tokio::task::spawn_blocking(move || Argon2::default().hash_password(p.as_bytes(), &SaltString::generate(&mut OsRng)).map(|h| h.to_string()).map_err(|e| anyhow::anyhow!("{e}"))).await??)
}
static DUMMY: LazyLock<String> = LazyLock::new(|| Argon2::default().hash_password(b"nobody", &SaltString::generate(&mut OsRng)).unwrap().to_string());
pub(crate) async fn verify(p: String, hash: Option<String>) -> R<bool> {
    if p.len() > LONGEST { return Ok(false); }
    let _turn = HASHING.acquire().await?;
    // An unknown name costs the same time as a wrong password.
    Ok(tokio::task::spawn_blocking(move || {
        let known = hash.is_some();
        let h = hash.unwrap_or_else(|| DUMMY.clone());
        PasswordHash::new(&h).is_ok_and(|h| Argon2::default().verify_password(p.as_bytes(), &h).is_ok()) && known
    }).await?)
}
fn valid_name(n: &str) -> R<String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 32 { return Err(E::bad("Enter a name of up to 32 characters.")); }
    Ok(n.to_string())
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Device { pub device: String, pub platform: String }

async fn sign_in(app: &App, user: i64, d: &Device, from: Origin) -> R<Response> {
    let u: User = sqlx::query_as(&format!("SELECT {COLS} FROM users u WHERE id = ?")).bind(user).fetch_one(&app.db).await?;
    u.welcome(from)?;
    let token = random_id(43);
    let short = |s: &str, or: &str| { let s: String = s.trim().chars().take(60).collect(); if s.is_empty() { or.to_string() } else { s } };
    sqlx::query("INSERT INTO sessions (token, user_id, device, platform, ip, created, seen) VALUES (?,?,?,?,?,?,?)").bind(sha(&token)).bind(user)
        .bind(short(&d.device, "Browser")).bind(short(&d.platform, "web")).bind(from.ip.to_string()).bind(now()).bind(now()).execute(&app.db).await?;
    let cookie = format!("mako={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=31536000{}", if from.secure { "; Secure" } else { "" });
    Ok(([(header::SET_COOKIE, cookie)], Json(json!({ "token": token, "user": u.json() }))).into_response())
}

pub async fn server(State(app): S, from: Origin) -> R<Json<Value>> {
    let s = app.settings();
    let users: Vec<(String, i64, String)> = sqlx::query_as("SELECT name, hue, face FROM users ORDER BY id").fetch_all(&app.db).await?;
    let setup = users.is_empty();
    // Names are only offered to devices at home. From outside you have to know yours.
    let names: Vec<Value> = if from.local && s.show_names { users.iter().map(|(n, h, f)| json!({ "name": n, "hue": h, "face": f })).collect() } else { vec![] };
    Ok(Json(json!({ "app": "mako", "id": s.id, "name": s.name, "version": env!("CARGO_PKG_VERSION"), "setup": setup, "users": names, "local": from.local })))
}

#[derive(Deserialize)]
pub struct Setup { name: String, password: String, #[serde(default)] server: String, #[serde(flatten)] device: Device }
pub async fn setup(State(app): S, from: Origin, Json(b): Json<Setup>) -> R<Response> {
    if !from.local { return Err(E::denied("Finish setup from a device on the same network as the server.")); }
    let _one = app.auth.setup.lock().await;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users").fetch_one(&app.db).await?;
    if n > 0 { return Err(E::bad("This server is already set up. Sign in instead.")); }
    let (name, hash) = (valid_name(&b.name)?, hash_password(b.password).await?);
    let id = sqlx::query("INSERT INTO users (name, hash, admin, hue, created) VALUES (?,?,1,246,?)").bind(name).bind(hash).bind(now()).execute(&app.db).await?.last_insert_rowid();
    if !b.server.trim().is_empty() { let _one = app.saving.lock().await; let mut s = app.settings(); s.name = b.server.trim().chars().take(40).collect(); app.save_settings(s).await?; }
    sign_in(&app, id, &b.device, from).await
}

#[derive(Deserialize)]
pub struct Login { name: String, password: String, #[serde(flatten)] device: Device }
pub async fn login(State(app): S, from: Origin, Json(b): Json<Login>) -> R<Response> {
    let wrong = || E(StatusCode::UNAUTHORIZED, "That name and password do not match.".into());
    if b.name.trim().chars().count() > 32 { return Err(wrong()); }
    let who = whose(from.ip); let keys = [format!("ip:{who}"), format!("name:{}:{who}", b.name.trim().to_lowercase())];
    for k in &keys { app.auth.attempt(k)?; }
    let row: Option<(i64, String)> = sqlx::query_as("SELECT id, hash FROM users WHERE name = ?").bind(b.name.trim()).fetch_optional(&app.db).await?;
    let (id, hash) = row.unzip();
    if !verify(b.password, hash).await? { return Err(wrong()); }
    for k in &keys { app.auth.clear(k); }
    sign_in(&app, id.unwrap(), &b.device, from).await
}
pub async fn logout(State(app): S, u: User) -> R<Response> {
    sqlx::query("DELETE FROM sessions WHERE id = ?").bind(u.session).execute(&app.db).await?;
    app.controls.forget(u.session); crate::stream::end_session(&app, u.session).await;
    Ok(([(header::SET_COOKIE, "mako=; Path=/; Max-Age=0")], Json(json!({}))).into_response())
}
pub async fn me(State(app): S, u: User, from: Origin) -> R<Json<Value>> {
    let mut v = u.json();
    v["addresses"] = json!(app.remote.addresses(&app));
    v["local"] = json!(from.local); v["look"] = json!(crate::look::Look::read(u.look.as_deref()));
    v["hasLive"] = json!(sqlx::query_scalar::<_, i64>("SELECT EXISTS (SELECT 1 FROM channels)").fetch_one(&app.db).await? == 1);
    v["apart"] = json!(u.apart);
    v["hasMusic"] = json!(crate::listen::has(&app, &u).await?);
    v["asks"] = crate::requests::asks(&app, &u); v["findsSubs"] = json!(crate::subtitles::on(&app)); v["discover"] = json!(crate::discover::may(&app, &u));
    v["waiting"] = json!(if u.admin { sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM requests WHERE state = 'waiting'").fetch_one(&app.db).await? } else { 0 });
    Ok(Json(v))
}
#[derive(Deserialize)]
pub struct EditMe { name: Option<String>, hue: Option<i64>, face: Option<String>, /// Absent leaves it alone, null goes back to Mako's own
    #[serde(default, deserialize_with = "given")] look: Option<Value>, apart: Option<bool>, password: Option<String>, current: Option<String> }
fn given<'a, D: serde::Deserializer<'a>>(d: D) -> Result<Option<Value>, D::Error> { Value::deserialize(d).map(Some) }
pub async fn edit_me(State(app): S, u: User, from: Origin, Json(b): Json<EditMe>) -> R<Json<Value>> {
    if let Some(h) = b.hue { sqlx::query("UPDATE users SET hue = ? WHERE id = ?").bind(h.rem_euclid(360)).bind(u.id).execute(&app.db).await?; }
    if let Some(l) = &b.look { crate::look::edit(&app, &u, l).await?; }
    if let Some(a) = b.apart { sqlx::query("UPDATE users SET apart = ? WHERE id = ?").bind(a).bind(u.id).execute(&app.db).await?; }
    if let Some(f) = &b.face { crate::look::face(&app, &u, f).await?; }
    if let Some(n) = &b.name { rename(&app, u.id, n).await?; }
    if b.look.is_some() || b.apart.is_some() || b.hue.is_some() || b.face.is_some() || b.name.is_some() { crate::look::tell(&app, &u).await?; }
    if let Some(p) = b.password {
        let key = format!("pw:{}:{}", u.id, whose(from.ip));
        app.auth.attempt(&key)?;
        let hash: String = sqlx::query_scalar("SELECT hash FROM users WHERE id = ?").bind(u.id).fetch_one(&app.db).await?;
        if !verify(b.current.unwrap_or_default(), Some(hash)).await? { return Err(E::bad("Your current password is not right.")); }
        app.auth.clear(&key);
        set_password(&app, u.id, p, u.session).await?;
    }
    Ok(Json(json!({})))
}
async fn rename(app: &App, id: i64, n: &str) -> R<()> {
    let n = valid_name(n)?;
    sqlx::query("UPDATE users SET name = ? WHERE id = ?").bind(n).bind(id).execute(&app.db).await.map_err(taken)?;
    Ok(())
}
async fn set_password(app: &App, id: i64, p: String, keep: i64) -> R<()> {
    sqlx::query("UPDATE users SET hash = ? WHERE id = ?").bind(hash_password(p).await?).bind(id).execute(&app.db).await?;
    app.auth.links.lock().unwrap().retain(|_, l| l.user != Some(id));
    let out: Vec<i64> = sqlx::query_scalar("DELETE FROM sessions WHERE user_id = ? AND id != ? RETURNING id").bind(id).bind(keep).fetch_all(&app.db).await?;
    for s in out { app.controls.forget(s); crate::stream::end_session(app, s).await; }
    Ok(())
}
fn taken(e: sqlx::Error) -> E { if e.as_database_error().is_some_and(|d| d.is_unique_violation()) { E::bad("Someone here already uses that name.") } else { e.into() } }

#[derive(FromRow, Serialize)]
struct Dev { id: i64, device: String, platform: String, ip: String, seen: i64, created: i64 }
pub async fn devices(State(app): S, u: User) -> R<Json<Value>> {
    let d: Vec<Dev> = sqlx::query_as("SELECT id, device, platform, ip, seen, created FROM sessions WHERE user_id = ? ORDER BY seen DESC").bind(u.id).fetch_all(&app.db).await?;
    Ok(Json(json!({ "current": u.session, "devices": d })))
}
pub async fn drop_device(State(app): S, u: User, Path(id): Path<i64>) -> R<Json<Value>> {
    if sqlx::query("DELETE FROM sessions WHERE id = ? AND (user_id = ? OR ?)").bind(id).bind(u.id).bind(u.admin).execute(&app.db).await?.rows_affected() > 0 { app.controls.forget(id); crate::stream::end_session(&app, id).await; }
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Name { name: String }
pub async fn name_device(State(app): S, u: User, Path(id): Path<i64>, Json(b): Json<Name>) -> R<Json<Value>> {
    let n = b.name.trim(); if n.is_empty() || n.chars().count() > 60 { return Err(E::bad("Enter a name of up to 60 characters.")); }
    sqlx::query("UPDATE sessions SET device = ? WHERE id = ? AND (user_id = ? OR ?)").bind(n).bind(id).bind(u.id).bind(u.admin).execute(&app.db).await?;
    Ok(Json(json!({})))
}
/// Everything that is signed in to this server.
pub async fn sessions(State(app): S, a: Admin) -> R<Json<Value>> {
    let v: Vec<(i64, String, String, String, i64, i64, String, i64, String)> = sqlx::query_as("SELECT s.id, s.device, s.platform, s.ip, s.seen, s.created, u.name, u.hue, u.face FROM sessions s JOIN users u ON u.id = s.user_id ORDER BY s.seen DESC").fetch_all(&app.db).await?;
    Ok(Json(json!(v.iter().map(|d| json!({ "id": d.0, "device": d.1, "platform": d.2, "ip": d.3, "seen": d.4, "created": d.5, "user": d.6, "hue": d.7, "face": d.8, "current": d.0 == a.0.session, "on": app.controls.on(d.0) })).collect::<Vec<_>>())))
}

/* ---------- Linking a TV: it shows a code, a signed-in phone approves it ---------- */

pub async fn link_start(State(app): S, from: Origin, Json(d): Json<Device>) -> R<Json<Value>> {
    let (code, secret, created) = begin_link(&app, from, d, None)?;
    Ok(Json(json!({ "code": code, "secret": secret, "expires": created + 600 })))
}

pub(crate) fn begin_link(app: &App, from: Origin, d: Device, quick: Option<crate::jellyfin::ClientInfo>) -> R<(String, String, i64)> {
    let mut m = app.auth.links.lock().unwrap();
    let t = now();
    m.retain(|_, l| l.expires > t);
    // A device that keeps asking only loses its own oldest codes, and never keeps others from signing in.
    while m.values().filter(|l| l.ip == from.ip && l.user.is_none()).count() >= 20 {
        let Some(old) = m.iter().filter(|(_, l)| l.ip == from.ip && l.user.is_none()).min_by_key(|(_, l)| l.expires).map(|(k, _)| k.clone()) else { break };
        m.remove(&old);
    }
    if m.len() > 1000 { return Err(E(StatusCode::TOO_MANY_REQUESTS, "Too many devices are waiting. Try again in a few minutes.".into())); }
    let code = loop { let c = format!("{:06}", rand::random_range(0..1_000_000)); if !m.values().any(|l| l.code == c) { break c; } };
    let secret = random_id(40);
    m.insert(secret.clone(), Link { quick, ip: from.ip, code: code.clone(), device: d.device.chars().take(60).collect(), platform: d.platform.chars().take(60).collect(), expires: t + 600, user: None });
    Ok((code, secret, t))
}

// Quick Connect polls without consuming the approval. Only the exchange can take it, once.
pub(crate) fn quick_link(app: &App, secret: &str, exchange: bool) -> R<(crate::jellyfin::ClientInfo, String, i64, Option<i64>)> {
    let mut links = app.auth.links.lock().unwrap();
    let link = links.get(secret).filter(|l| l.expires > now()).ok_or_else(E::not_found)?;
    let client = link.quick.clone().ok_or_else(E::not_found)?;
    let result = (client, link.code.clone(), link.expires - 600, link.user);
    if exchange && link.user.is_some() { links.remove(secret); }
    Ok(result)
}

pub(crate) fn clear_quick_links(app: &App) {
    app.auth.links.lock().unwrap().retain(|_, l| l.quick.is_none());
}
#[derive(Deserialize)]
pub struct Secret { secret: String }
pub async fn link_poll(State(app): S, from: Origin, Json(b): Json<Secret>) -> R<Response> {
    let done = {
        let mut m = app.auth.links.lock().unwrap();
        match m.get(&b.secret) {
            None => return Err(E(StatusCode::GONE, "That code has expired.".into())),
            Some(l) if l.quick.is_some() => return Err(E::not_found()),
            Some(l) if l.expires < now() => { m.remove(&b.secret); return Err(E(StatusCode::GONE, "That code has expired.".into())); }
            Some(l) if l.user.is_none() => return Ok(Json(json!({ "pending": true })).into_response()),
            _ => m.remove(&b.secret).unwrap(),
        }
    };
    sign_in(&app, done.user.unwrap(), &Device { device: done.device, platform: done.platform }, from).await
}
#[derive(Deserialize)]
pub struct Code { code: String }
pub async fn link_approve(State(app): S, u: User, Json(b): Json<Code>) -> R<Json<Value>> {
    let device = approve_link(&app, &u, &b.code, false)?;
    Ok(Json(json!({ "device": device })))
}

pub(crate) fn approve_link(app: &App, u: &User, code: &str, quick_only: bool) -> R<String> {
    let key = format!("link:{}", u.id);
    app.auth.attempt(&key)?;
    let code: String = code.chars().filter(char::is_ascii_digit).collect();
    let mut m = app.auth.links.lock().unwrap();
    let hit = m.values_mut().find(|l| l.code == code && l.expires > now() && l.user.is_none() && (!quick_only || l.quick.is_some()));
    match hit {
        Some(l) => { app.auth.fine(&key); l.user = Some(u.id); Ok(l.device.clone()) }
        None => { Err(E::bad("No device is waiting with that code. Check the numbers on the TV.")) }
    }
}

/* ---------- Family: invites and accounts ---------- */

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Access { max_age: Option<i64>, #[serde(default = "yes")] live: bool, libraries: Option<Vec<i64>>, #[serde(default = "yes")] remote: bool, #[serde(default = "yes")] record: bool, #[serde(default = "yes")] download: bool, #[serde(default)] streams: i64, #[serde(default = "ask")] request: i64 }
fn ask() -> i64 { 1 }
fn yes() -> bool { true }
pub async fn invite(State(app): S, _: Admin, Json(a): Json<Access>) -> R<Json<Value>> {
    let code = random_id(16);
    sqlx::query("DELETE FROM invites WHERE expires < ?").bind(now()).execute(&app.db).await?;
    sqlx::query("INSERT INTO invites (code, created, expires, max_age, live, libraries, remote, record, download, streams, request) VALUES (?,?,?,?,?,?,?,?,?,?,?)").bind(&code).bind(now()).bind(now() + 7 * 86400).bind(a.max_age).bind(a.live).bind(a.libraries.map(|l| json!(l).to_string())).bind(a.remote).bind(a.record).bind(a.download).bind(a.streams.max(0)).bind(a.request.clamp(0, 2)).execute(&app.db).await?;
    Ok(Json(json!({ "code": code, "addresses": app.remote.addresses(&app) })))
}
pub async fn invites(State(app): S, _: Admin) -> R<Json<Value>> {
    let v: Vec<(String, i64, Option<i64>)> = sqlx::query_as("SELECT code, expires, max_age FROM invites WHERE expires > ? ORDER BY created DESC").bind(now()).fetch_all(&app.db).await?;
    Ok(Json(json!(v.iter().map(|(c, e, a)| json!({ "code": c, "expires": e, "maxAge": a })).collect::<Vec<_>>())))
}
pub async fn drop_invite(State(app): S, _: Admin, Path(code): Path<String>) -> R<Json<Value>> {
    sqlx::query("DELETE FROM invites WHERE code = ?").bind(code).execute(&app.db).await?;
    Ok(Json(json!({})))
}
#[derive(FromRow)]
struct Invite { max_age: Option<i64>, live: bool, libraries: Option<String>, remote: bool, record: bool, download: bool, streams: i64, request: i64 }
async fn find_invite(app: &App, code: &str) -> R<Invite> {
    sqlx::query_as("SELECT max_age, live, libraries, remote, record, download, streams, request FROM invites WHERE code = ? AND expires > ?").bind(code).bind(now()).fetch_optional(&app.db).await?
        .ok_or_else(|| E(StatusCode::GONE, "This invite has been used or has expired. Ask for a new one.".into()))
}
pub async fn see_invite(State(app): S, Path(code): Path<String>) -> R<Json<Value>> { find_invite(&app, &code).await?; Ok(Json(json!({ "server": app.settings().name }))) }
pub async fn accept_invite(State(app): S, from: Origin, Path(code): Path<String>, Json(b): Json<Login>) -> R<Response> {
    let i = find_invite(&app, &code).await?;
    let (name, hash) = (valid_name(&b.name)?, hash_password(b.password).await?);
    let mut tx = app.db.begin().await?;
    // Deleting first makes the invite single use even if two people race for it.
    if sqlx::query("DELETE FROM invites WHERE code = ?").bind(&code).execute(&mut *tx).await?.rows_affected() == 0 { return Err(E(StatusCode::GONE, "This invite has already been used.".into())); }
    let hue = rand::random_range(0..12) * 30;
    let id = sqlx::query("INSERT INTO users (name, hash, hue, max_age, live, libraries, remote, record, download, streams, request, created) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)").bind(name).bind(hash).bind(hue).bind(i.max_age).bind(i.live).bind(i.libraries).bind(i.remote).bind(i.record).bind(i.download).bind(i.streams).bind(i.request).bind(now())
        .execute(&mut *tx).await.map_err(taken)?.last_insert_rowid();
    tx.commit().await?;
    sign_in(&app, id, &b.device, from).await
}
pub async fn users(State(app): S, _: Admin) -> R<Json<Value>> {
    let u: Vec<User> = sqlx::query_as(&format!("SELECT {COLS} FROM users u ORDER BY id")).fetch_all(&app.db).await?;
    let seen: HashMap<i64, i64> = sqlx::query_as("SELECT user_id, MAX(seen) FROM sessions GROUP BY user_id").fetch_all(&app.db).await?.into_iter().collect();
    Ok(Json(json!(u.iter().map(|u| { let mut v = u.json(); v["seen"] = json!(seen.get(&u.id)); v }).collect::<Vec<_>>())))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditUser { name: Option<String>, password: Option<String>, admin: Option<bool>, paused: Option<bool>, access: Option<Access> }
pub async fn edit_user(State(app): S, a: Admin, Path(id): Path<i64>, Json(b): Json<EditUser>) -> R<Json<Value>> {
    if let Some(n) = b.name { rename(&app, id, &n).await?; }
    if let Some(p) = b.password { set_password(&app, id, p, a.0.session).await?; }
    let rights = || sqlx::query_as::<_, (bool, Option<i64>, bool, Option<String>, bool, bool)>("SELECT admin, max_age, live, libraries, remote, download FROM users WHERE id = ?").bind(id).fetch_optional(&app.db);
    let before = rights().await?;
    if let Some(x) = b.admin {
        if id == a.0.id && !x { return Err(E::bad("You cannot remove your own owner role.")); }
        sqlx::query("UPDATE users SET admin = ? WHERE id = ?").bind(x).bind(id).execute(&app.db).await?;
    }
    if let Some(x) = b.paused {
        if id == a.0.id && x { return Err(E::bad("You cannot pause your own account.")); }
        sqlx::query("UPDATE users SET paused = ? WHERE id = ?").bind(x).bind(id).execute(&app.db).await?;
        if x { app.downloads.end_person(id); crate::stream::end_person(&app, id).await; }
    }
    if let Some(x) = b.access { sqlx::query("UPDATE users SET max_age = ?, live = ?, libraries = ?, remote = ?, record = ?, download = ?, streams = ?, request = ? WHERE id = ?").bind(x.max_age).bind(x.live).bind(x.libraries.map(|l| json!(l).to_string())).bind(x.remote).bind(x.record).bind(x.download).bind(x.streams.max(0)).bind(x.request.clamp(0, 2)).bind(id).execute(&app.db).await?; }
    // Playing goes on without asking again, so it is stopped when what someone may open changes. A player that may go on does so by itself.
    let after = rights().await?; if after != before { app.downloads.end_person(id); }
    if after.as_ref().map(|r| (r.0, r.1, r.2, &r.3, r.4)) != before.as_ref().map(|r| (r.0, r.1, r.2, &r.3, r.4)) { crate::stream::end_person(&app, id).await; }
    Ok(Json(json!({})))
}
pub async fn drop_user(State(app): S, a: Admin, Path(id): Path<i64>) -> R<Json<Value>> {
    if id == a.0.id { return Err(E::bad("You cannot remove your own account.")); }
    let out: Vec<i64> = sqlx::query_scalar("SELECT id FROM sessions WHERE user_id = ?").bind(id).fetch_all(&app.db).await?;
    app.auth.links.lock().unwrap().retain(|_, l| l.user != Some(id));
    sqlx::query("DELETE FROM users WHERE id = ?").bind(id).execute(&app.db).await?;
    // Ended once the account is gone, or an app could open the next thing in between.
    for s in out { app.controls.forget(s); }
    app.downloads.end_person(id); crate::stream::end_person(&app, id).await;
    Ok(Json(json!({})))
}
