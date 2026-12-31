//! The server this computer watches: where it is, who is signed in, and every request the page makes to it.
//! The page never sees the address or the key. It asks its own origin, and this passes it on.
use std::{collections::HashMap, io::Write, path::PathBuf, sync::Mutex, time::Duration};

use anyhow::{Result, anyhow};
use futures::{StreamExt, stream::{FuturesOrdered, FuturesUnordered}};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::http::{Method, Request, Response, StatusCode, header};

pub const PORT: u16 = 8470;
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Saved { pub id: String, pub name: String, pub addresses: Vec<String>, pub token: Option<String> }
#[derive(Serialize, Clone, Debug)]
pub struct Found { pub base: String, pub id: String, pub name: String }

pub struct Link { file: PathBuf, saved: Mutex<Option<Saved>>, base: Mutex<Option<String>>, http: reqwest::Client, one: tokio::sync::Mutex<()>, kept: Mutex<Kept> }
/// Artwork that was just shown, because the page does not keep it by itself.
#[derive(Default)]
struct Kept { map: HashMap<String, (String, Vec<u8>, u64)>, size: usize, turn: u64 }
const ROOM: usize = 32 << 20;

impl Link {
    pub fn new(file: PathBuf) -> Link {
        let saved = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(6)).user_agent("Mako Desktop").build().unwrap_or_default();
        Link { file, saved: Mutex::new(saved), base: Default::default(), http, one: Default::default(), kept: Default::default() }
    }
    pub fn saved(&self) -> Option<Saved> { self.saved.lock().unwrap().clone() }
    pub fn base(&self) -> Option<String> { self.base.lock().unwrap().clone() }
    fn keep(&self, s: Option<Saved>) {
        let mut now = self.saved.lock().unwrap(); if *now == s { return; }
        if let Err(e) = write(&self.file, s.as_ref()) { eprintln!("could not remember the server: {e:#}"); }
        *now = s;
    }

    pub async fn ask(&self, base: &str, ms: u64) -> Option<Found> {
        let r = self.http.get(format!("{base}/api/server")).timeout(Duration::from_millis(ms)).send().await.ok()?;
        // Someone who typed http and was sent to https means the second.
        let base = r.url().origin().ascii_serialization(); let v: Value = r.json().await.ok()?;
        (v["app"] == "mako").then(|| Found { base, id: v["id"].as_str().unwrap_or("").into(), name: v["name"].as_str().unwrap_or("Mako").into() })
    }
    /// The first address that answers wins, with a head start for the one in use.
    pub async fn find(&self) -> bool {
        let _one = self.one.lock().await; let Some(s) = self.saved() else { return false };
        let now = self.base(); let mut all = s.addresses.clone(); all.sort_by_key(|a| Some(a) != now.as_ref());
        let mut tries: FuturesUnordered<_> = all.iter().enumerate().map(|(i, a)| async move { tokio::time::sleep(Duration::from_millis(400 * i as u64)).await; self.ask(a, 5000).await }).collect();
        while let Some(f) = tries.next().await { if let Some(f) = f && f.id == s.id { *self.base.lock().unwrap() = Some(f.base); return true; } }
        false
    }
    pub fn connect(&self, f: Found) {
        let old = self.saved().filter(|o| o.id == f.id); let mut addresses = vec![f.base.clone()];
        for a in old.iter().flat_map(|o| o.addresses.iter()) { if !addresses.contains(a) { addresses.push(a.clone()); } }
        self.keep(Some(Saved { id: f.id, name: f.name, addresses, token: old.and_then(|o| o.token) })); *self.base.lock().unwrap() = Some(f.base); *self.kept.lock().unwrap() = Kept::default();
    }
    pub fn forget(&self) { self.keep(None); *self.base.lock().unwrap() = None; *self.kept.lock().unwrap() = Kept::default(); }
    fn token(&self, t: Option<String>) { if let Some(mut s) = self.saved() { s.token = t; self.keep(Some(s)); } }
    /// The server says how else it can be reached.
    fn learn(&self, me: &Value) {
        let Some(mut s) = self.saved() else { return }; let mut l: Vec<String> = vec![];
        for a in [me["addresses"]["lan"].as_str(), me["addresses"]["remote"].as_str()].into_iter().flatten().map(str::to_string).chain(s.addresses.iter().cloned()) { if !l.contains(&a) && l.len() < 5 { l.push(a); } }
        s.addresses = l; self.keep(Some(s));
    }

    /// Asks every address on the home network. There is no central service that knows where servers are.
    pub async fn scan(&self, found: impl Fn(Found)) {
        let Some(own) = lan() else { if let Some(f) = self.ask(&format!("http://127.0.0.1:{PORT}"), 1000).await { found(f); } return };
        let [a, b, c, d] = own.octets(); let mut order: Vec<u8> = (1..=254).collect(); order.sort_by_key(|n| n.abs_diff(d));
        let mut seen = vec![]; let mut all = futures::stream::iter(order).map(|n| async move { self.ask(&format!("http://{a}.{b}.{c}.{n}:{PORT}"), 1200).await }).buffer_unordered(48);
        while let Some(f) = all.next().await { if let Some(f) = f && !seen.contains(&f.id) { seen.push(f.id.clone()); found(f); } }
    }
    /// "tv.example.com", "192.168.1.5" or a full address, tried the ways people mean it.
    pub async fn reach(&self, text: &str) -> Option<Found> {
        // All are asked at once, and the first in their order that answers is taken.
        let all = ways(text); let mut asked: FuturesOrdered<_> = all.iter().map(|t| self.ask(t, 6000)).collect();
        while let Some(f) = asked.next().await { if f.is_some() { return f; } }
        None
    }

    /// Passes one request of the page on.
    pub async fn pass(&self, r: Request<Vec<u8>>) -> Response<Vec<u8>> {
        let what = r.uri().path_and_query().map(|p| p.as_str().to_string()).unwrap_or_default(); let get = r.method() == Method::GET;
        let art = get && (what.starts_with("/api/image?") || what.ends_with("/logo"));
        if art { let mut k = self.kept.lock().unwrap(); k.turn += 1; let t = k.turn; if let Some(x) = k.map.get_mut(&what) { x.2 = t; return reply(StatusCode::OK, &x.0, x.1.clone()); } }
        let mut left = 2;
        loop {
            left -= 1;
            match self.send(&r, &what).await {
                Ok(p) => { if art && p.status() == StatusCode::OK { self.store(what, &p); } return p; }
                // Leaving the house or coming home changes which address works. What only asks can safely be asked again.
                Err(e) => { let moved = e.downcast_ref::<reqwest::Error>().is_some_and(|e| e.is_connect()); if left > 0 && (get || moved) && self.find().await { continue; } return away(); }
            }
        }
    }
    async fn send(&self, r: &Request<Vec<u8>>, what: &str) -> Result<Response<Vec<u8>>> {
        let base = self.base().ok_or_else(|| anyhow!("no server"))?; let path = r.uri().path(); let post = r.method() == Method::POST;
        let mut q = self.http.request(r.method().clone(), format!("{base}{what}")).timeout(Duration::from_secs(130));
        if let Some(t) = self.saved().and_then(|s| s.token) { q = q.bearer_auth(t); }
        for h in [header::CONTENT_TYPE, header::RANGE] { if let Some(v) = r.headers().get(&h) { q = q.header(h, v); } }
        if !r.body().is_empty() { q = q.body(r.body().clone()); }
        let a = q.send().await?; let status = a.status();
        let mut out = Response::builder().status(status);
        for h in [header::CONTENT_TYPE, header::CONTENT_RANGE, header::ACCEPT_RANGES, header::CONTENT_DISPOSITION] { if let Some(v) = a.headers().get(&h) { out = out.header(h, v); } }
        let mut body = a.bytes().await?.to_vec();
        if status == StatusCode::UNAUTHORIZED && path != "/api/login" || post && path == "/api/logout" { self.token(None); /* Pictures of whoever was here */ *self.kept.lock().unwrap() = Kept::default(); }
        if status.is_success() && path == "/api/me" && let Ok(v) = serde_json::from_slice(&body) { self.learn(&v); }
        // Whoever signs in gets a key. It stays here.
        if status.is_success() && post && (["/api/login", "/api/setup", "/api/link/poll"].contains(&path) || path.starts_with("/api/invite/")) && let Ok(mut v) = serde_json::from_slice::<Value>(&body) && let Some(t) = v["token"].as_str() {
            self.token(Some(t.into())); v["token"] = json!(""); body = serde_json::to_vec(&v)?;
        }
        // The page and what the server sends share an address here. Should an answer ever be opened as a page, it can do nothing.
        Ok(out.header(header::CACHE_CONTROL, "no-store").header(header::X_CONTENT_TYPE_OPTIONS, "nosniff").header(header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox").body(body)?)
    }
    /// Writes a file of the server to where `at` says, piece by piece.
    pub async fn fetch(&self, what: &str, at: impl Fn(&str) -> PathBuf) -> Result<PathBuf> {
        let base = self.base().ok_or_else(|| anyhow!("no server"))?; let mut q = self.http.get(format!("{base}{what}")); if let Some(t) = self.saved().and_then(|s| s.token) { q = q.bearer_auth(t); }
        let a = q.send().await?.error_for_status()?; let name = a.headers().get(header::CONTENT_DISPOSITION).and_then(|v| v.to_str().ok()).and_then(|v| v.split("filename=\"").nth(1)).and_then(|v| v.split('"').next()).unwrap_or("mako").to_string();
        let to = at(&name); let mut f = std::fs::File::create(&to)?; let mut s = a.bytes_stream();
        while let Some(b) = s.next().await { if let Err(e) = b.map_err(anyhow::Error::from).and_then(|b| Ok(f.write_all(&b)?)) { let _ = std::fs::remove_file(&to); return Err(e); } }
        Ok(to)
    }
    fn store(&self, what: String, p: &Response<Vec<u8>>) {
        let mut k = self.kept.lock().unwrap(); let kind = p.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("image/jpeg").to_string();
        k.turn += 1; let t = k.turn; k.size += p.body().len(); if let Some(o) = k.map.insert(what, (kind, p.body().clone(), t)) { k.size -= o.1.len(); }
        while k.size > ROOM { let Some(old) = k.map.iter().min_by_key(|(_, v)| v.2).map(|(k, _)| k.clone()) else { break }; if let Some(o) = k.map.remove(&old) { k.size -= o.1.len(); } }
    }
}
pub fn reply(status: StatusCode, kind: &str, body: Vec<u8>) -> Response<Vec<u8>> { Response::builder().status(status).header(header::CONTENT_TYPE, kind).body(body).unwrap() }
/// The header tells the page that this is not the server's own answer.
fn away() -> Response<Vec<u8>> { let mut r = reply(StatusCode::BAD_GATEWAY, "application/json", br#"{"error":"The server cannot be reached."}"#.to_vec()); r.headers_mut().insert("x-mako-away", "1".parse().unwrap()); r }

fn write(file: &PathBuf, s: Option<&Saved>) -> Result<()> {
    let Some(s) = s else { let _ = std::fs::remove_file(file); return Ok(()) };
    if let Some(d) = file.parent() { std::fs::create_dir_all(d)?; }
    let tmp = file.with_extension("new"); let mut o = std::fs::OpenOptions::new(); o.write(true).create(true).truncate(true);
    // The key in it signs in as this person, so nobody else on this computer may read it.
    #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
    o.open(&tmp)?.write_all(&serde_json::to_vec_pretty(s)?)?; std::fs::rename(tmp, file)?; Ok(())
}
/// This computer's address at home. Nothing is sent: choosing a way out is enough to learn it.
fn lan() -> Option<std::net::Ipv4Addr> { let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?; s.connect("192.0.2.1:9").ok()?; match s.local_addr().ok()?.ip() { std::net::IpAddr::V4(i) if !i.is_loopback() => Some(i), _ => None } }
fn ways(text: &str) -> Vec<String> {
    let t = text.trim().trim_end_matches('/'); if t.is_empty() { return vec![]; }
    let low = t.to_lowercase(); if low.starts_with("http://") || low.starts_with("https://") { return vec![t.into()]; }
    let host = t.split('/').next().unwrap_or(t);
    let plain = if host.contains(':') { format!("http://{host}") } else { format!("http://{host}:{PORT}") }; let safe = format!("https://{t}");
    // Out on the internet the safe way comes first. At home there usually is only the other.
    if home(host) { vec![plain, safe] } else { vec![safe, plain] }
}
/// Whether a name or a number only means something at home.
fn home(host: &str) -> bool {
    let h = host.rsplit_once(':').map_or(host, |(h, _)| h).to_lowercase();
    match h.parse::<std::net::Ipv4Addr>() { Ok(a) => a.is_private() || a.is_link_local() || a.is_loopback(), Err(_) => !h.contains('.') || [".local", ".lan", ".home"].iter().any(|e| h.ends_with(e)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn link() -> Link { Link::new(std::env::temp_dir().join(format!("mako-test-{}-{:?}", std::process::id(), std::thread::current().id())).join("server.json")) }
    #[test] fn addresses_as_people_type_them() {
        assert_eq!(ways(" 192.168.1.20/ "), ["http://192.168.1.20:8470", "https://192.168.1.20"]);
        assert_eq!(ways("tv.example.com:9000"), ["https://tv.example.com:9000", "http://tv.example.com:9000"]);
        assert_eq!(ways("HTTPS://tv.example.com"), ["HTTPS://tv.example.com"]);
        assert!(ways("  ").is_empty());
    }
    #[test] fn remembers() {
        let l = link(); let f = |b: &str| Found { base: b.into(), id: "a".into(), name: "Home".into() };
        l.connect(f("http://1")); l.token(Some("key".into())); l.connect(f("http://2"));
        // The same server in another place is still the same server, with the same person signed in.
        assert_eq!(l.saved().unwrap(), Saved { id: "a".into(), name: "Home".into(), addresses: vec!["http://2".into(), "http://1".into()], token: Some("key".into()) });
        l.learn(&json!({ "addresses": { "lan": "http://1", "remote": "https://3" } })); assert_eq!(l.saved().unwrap().addresses, ["http://1", "https://3", "http://2"]);
        assert_eq!(Link::new(l.file.clone()).saved(), l.saved());
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; assert_eq!(std::fs::metadata(&l.file).unwrap().permissions().mode() & 0o777, 0o600); }
        l.connect(Found { base: "http://9".into(), id: "b".into(), name: "Other".into() }); assert_eq!(l.saved().unwrap().token, None);
        l.forget(); assert!(l.saved().is_none() && !l.file.exists());
    }
    #[test] fn keeps_only_so_much_art() {
        let l = link(); for i in 0..5 { l.store(format!("/api/image?{i}"), &reply(StatusCode::OK, "image/png", vec![0; ROOM / 4])); }
        let k = l.kept.lock().unwrap(); assert!(k.size <= ROOM && k.map.len() == 4 && !k.map.contains_key("/api/image?0"));
    }
}
