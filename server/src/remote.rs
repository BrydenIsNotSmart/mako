//! Watching away from home, with nobody in the middle: the router is asked (UPnP) to forward one
//! port, and a certificate for the home's own IP address or domain comes straight from Let's Encrypt.
//! Getting that certificate also proves the port can be reached from outside.
use std::{net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket}, sync::{Arc, Mutex, RwLock}, time::Duration};

use anyhow::{Context, bail};
use axum::{Json, Router, extract::{ConnectInfo, State}};
use igd_next::{PortMappingProtocol, SearchOptions, aio::tokio::Tokio};
use instant_acme::{Account, AccountCredentials, AuthorizationStatus, ChallengeType, Identifier, LetsEncrypt, NewAccount, NewOrder, OrderStatus, RetryPolicy};
use rustls::{crypto::aws_lc_rs::sign::any_supported_type, pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject}, server::{ClientHello, ResolvesServerCert}, sign::CertifiedKey};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{app::{App, R, S, is_private, now}, auth::{Admin, Secure}};

const LEASE: u32 = 7200;
const ACME: &[u8] = b"acme-tls/1";

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status { pub state: &'static str, pub url: Option<String>, pub ip: Option<IpAddr>, router: Step, certificate: Step }
#[derive(Serialize, Clone, Default)]
struct Step { state: &'static str, detail: String }
impl Step { fn new(state: &'static str, detail: impl Into<String>) -> Self { Step { state, detail: detail.into() } } }

#[derive(Default)]
pub struct Remote { status: Mutex<Status>, pub wake: tokio::sync::Notify, certs: Arc<Certs>, next_try: Mutex<i64>, mapped: Mutex<Option<(u16, i64)>> }
#[derive(Default, Debug)]
struct Certs { main: RwLock<Option<Arc<CertifiedKey>>>, challenge: RwLock<Option<Arc<CertifiedKey>>> }
impl ResolvesServerCert for Certs {
    fn resolve(&self, h: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        if h.alpn().is_some_and(|mut a| a.any(|p| p == ACME)) { return self.challenge.read().unwrap().clone(); }
        self.main.read().unwrap().clone()
    }
}
impl Remote {
    fn set(&self, f: impl FnOnce(&mut Status)) { f(&mut self.status.lock().unwrap()) }
    pub fn status(&self) -> Status { self.status.lock().unwrap().clone() }
    /// Where clients can find this server, home address first.
    pub fn addresses(&self, app: &App) -> Value {
        json!({ "lan": lan_ip().map(|ip| format!("http://{ip}:{}", app.cfg.port)), "remote": self.status().url })
    }
    pub fn retry(&self) { *self.next_try.lock().unwrap() = 0; self.wake.notify_one(); }
}
/// The address other devices at home use. Connecting a UDP socket picks the route without sending anything.
pub fn lan_ip() -> Option<IpAddr> { let s = UdpSocket::bind("0.0.0.0:0").ok()?; s.connect("192.0.2.1:9").ok()?; s.local_addr().ok().map(|a| a.ip()).filter(|i| !i.is_unspecified()) }

fn options() -> SearchOptions {
    let mut o = SearchOptions::default(); o.timeout = Some(Duration::from_secs(6));
    if let Some(a) = std::env::var("MAKO_UPNP_ADDR").ok().and_then(|a| a.parse().ok()) { o.broadcast_address = a; }
    o
}
/// The router this computer sends its traffic to.
fn router_ip() -> Option<Ipv4Addr> {
    let table = std::fs::read_to_string("/proc/net/route").ok();
    table.as_deref().and_then(default_route).or_else(|| match lan_ip()? { IpAddr::V4(i) => { let [a, b, c, _] = i.octets(); Some(Ipv4Addr::new(a, b, c, 1)) } _ => None })
}
fn default_route(table: &str) -> Option<Ipv4Addr> {
    table.lines().skip(1).filter_map(|l| { let f: Vec<&str> = l.split_whitespace().collect(); let to = u32::from_str_radix(f.get(2)?, 16).ok()?; (f[1] == "00000000" && to != 0).then_some((f.get(6)?.parse::<u32>().ok()?, Ipv4Addr::from(to.to_ne_bytes()))) }).min().map(|r| r.1)
}
/// Asks everyone on the network and the router itself. Firewalls such as ufw drop the answers to the
/// first kind of question, because they come from an address that was not the one asked.
async fn gateway() -> anyhow::Result<igd_next::aio::Gateway<Tokio>> {
    let mut asks = vec![options()];
    if std::env::var("MAKO_UPNP_ADDR").is_err() && let Some(r) = router_ip() { let mut o = options(); o.broadcast_address = SocketAddr::from((r, 1900)); asks.push(o); }
    futures::future::select_ok(asks.into_iter().map(|o| Box::pin(igd_next::aio::tokio::search_gateway(o)))).await.map(|g| g.0).map_err(|e| {
        tracing::info!("looking for the router: {e}");
        anyhow::anyhow!("No router answered. Turn on UPnP in your router’s settings, or forward the port yourself.")
    })
}

async fn map(app: &App, port: u16) -> anyhow::Result<IpAddr> {
    let g = gateway().await?;
    let ip = g.get_external_ip().await.context("The router did not say what its public address is.")?;
    let lan = lan_ip().context("This computer has no network address.")?;
    let to = SocketAddr::new(lan, app.cfg.tls_port);
    if let Err(e) = g.add_port(PortMappingProtocol::TCP, port, to, LEASE, "Mako").await {
        // Some routers only accept permanent mappings.
        tracing::debug!("lease refused: {e}");
        g.add_port(PortMappingProtocol::TCP, port, to, 0, "Mako").await.map_err(|e| anyhow::anyhow!("The router would not open port {port} ({e})."))?;
    }
    *app.remote.mapped.lock().unwrap() = Some((port, now()));
    Ok(ip)
}
pub async fn unmap(app: &App) {
    let Some((p, _)) = app.remote.mapped.lock().unwrap().take() else { return };
    if let Ok(g) = gateway().await { let _ = g.remove_port(PortMappingProtocol::TCP, p).await; }
}
fn shared(ip: IpAddr) -> bool { is_private(ip) || matches!(ip, IpAddr::V4(v) if v.octets()[0] == 100 && (v.octets()[1] & 0xc0) == 64) }

pub async fn run(app: Arc<App>) {
    loop {
        let wait = match step(&app).await { Ok(()) => 300, Err(e) => { tracing::warn!("remote access: {e:#}"); 300 } };
        tokio::select! { _ = tokio::time::sleep(Duration::from_secs(wait)) => {}, _ = app.remote.wake.notified() => {} }
    }
}
async fn step(app: &App) -> anyhow::Result<()> {
    let s = app.settings(); let r = &app.remote;
    if !s.remote { unmap(app).await; *r.certs.main.write().unwrap() = None; r.set(|x| *x = Status { state: "off", ..Default::default() }); return Ok(()); }
    if !s.public_url.is_empty() { unmap(app).await; r.set(|x| *x = Status { state: "ready", url: Some(s.public_url.clone()), ..Default::default() }); return Ok(()); }
    if r.status().state != "ready" { r.set(|x| { x.state = "working"; x.router = Step::new("working", ""); x.certificate = Step::default(); }); }

    let mut ip = None;
    let duck = !s.duckdns_token.is_empty() && s.host.ends_with(".duckdns.org");
    if s.upnp {
        match map(app, s.external_port).await {
            Ok(i) if shared(i) && std::env::var("MAKO_UPNP_ADDR").is_err() => {
                r.set(|x| { x.state = "problem"; x.url = None; x.router = Step::new("problem", "Your internet provider shares one public address between homes (CGNAT), so nothing can connect in. Ask them for a public IP address, or use a tunnel such as Tailscale or Cloudflare and enter its address under Advanced."); });
                return Ok(());
            }
            Ok(i) => { ip = Some(i); r.set(|x| { x.ip = ip; x.router = Step::new("ok", format!("Port {} is open.", s.external_port)); }); }
            // The port stays open for two hours, so one missed answer changes nothing.
            Err(_) if r.status().state == "ready" && r.mapped.lock().unwrap().is_some_and(|(p, at)| p == s.external_port && now() - at < LEASE as i64 - 900) => return Ok(()),
            Err(e) => { r.set(|x| { x.state = "problem"; x.router = Step::new("problem", format!("{e}")); }); if s.host.is_empty() { return Ok(()); } }
        }
    } else { r.set(|x| x.router = Step::new("manual", format!("Forward port {} on your router to port {} on this computer.", s.external_port, app.cfg.tls_port))); }

    if duck {
        if !duckdns(app, &[("ip", &ip.map(|i| i.to_string()).unwrap_or_default())]).await { r.set(|x| { x.state = "problem"; x.certificate = Step::new("problem", "DuckDNS did not accept the update. Check the name and token."); }); return Ok(()); }
    }
    let ident = if !s.host.is_empty() { Identifier::Dns(s.host.clone()) } else if let Some(i) = ip { Identifier::Ip(i) } else { r.set(|x| { x.state = "problem"; x.certificate = Step::new("problem", "Enter a domain name that points to your home, or turn on automatic setup."); }); return Ok(()); };
    let name = match &ident { Identifier::Dns(d) => d.clone(), Identifier::Ip(IpAddr::V6(i)) => format!("[{i}]"), Identifier::Ip(i) => i.to_string(), _ => unreachable!() };

    let file = app.cfg.data.join("tls/cert.json");
    let have: Option<Saved> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(|c: &Saved| c.name == name && c.until > now());
    let fresh = have.as_ref().is_some_and(|c| c.until - now() > (c.until - c.from) / 3);
    if let Some(c) = &have { *r.certs.main.write().unwrap() = Some(c.key()?); }
    if !fresh {
        if have.is_none() { *r.certs.main.write().unwrap() = None; }
        // Let's Encrypt itself only ever knocks on port 443. A DuckDNS name can be proven without knocking.
        if have.is_none() && s.upnp && s.external_port != 443 && !duck {
            r.set(|x| { x.state = "problem"; x.url = None; x.certificate = Step::new("problem", format!("Certificates are only given out through port 443, and Mako is set to use port {}. If another program at home already uses 443, enter a free DuckDNS name and its token below, or let that program pass visitors on to Mako and enter the address under Advanced.", s.external_port)); });
            return Ok(());
        }
        if now() < *r.next_try.lock().unwrap() { return Ok(()); }
        r.set(|x| x.certificate = Step::new("working", ""));
        match issue(app, ident, &name, duck && s.external_port != 443).await {
            Ok(c) => { write_private(&file, &serde_json::to_vec(&c)?)?; *r.certs.main.write().unwrap() = Some(c.key()?); }
            Err(e) => {
                // Let's Encrypt allows five failures an hour, so wait rather than hammer.
                *r.next_try.lock().unwrap() = now() + 1800;
                tracing::warn!("certificate: {e:#}");
                if have.is_none() { r.set(|x| { x.state = "problem"; x.url = None; x.certificate = Step::new("problem", if duck && s.external_port != 443 { format!("Let’s Encrypt could not confirm the DuckDNS name. Mako tries again in half an hour. ({e})") } else { format!("Nothing could connect to this server from outside, so no certificate was issued. Check that port {} on your router leads to port {} here. ({e})", s.external_port, app.cfg.tls_port) }); }); return Ok(()); }
            }
        }
    }
    let until = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Saved>(&b).ok()).map(|c| c.until).unwrap_or(0);
    let port = if s.external_port == 443 { String::new() } else { format!(":{}", s.external_port) };
    r.set(|x| { x.state = "ready"; x.url = Some(format!("https://{name}{port}")); x.certificate = Step::new("ok", format!("Renews on its own. Valid for {} more days.{}", (until - now()) / 86400, if duck && s.external_port != 443 { " To check the address, open it on a phone with Wi-Fi turned off." } else { "" })); });
    Ok(())
}

async fn duckdns(app: &App, what: &[(&str, &str)]) -> bool {
    let s = app.settings(); let url = std::env::var("MAKO_DUCKDNS_URL").unwrap_or_else(|_| "https://www.duckdns.org/update".into());
    let q = [("domains", s.host.trim_end_matches(".duckdns.org")), ("token", &*s.duckdns_token)];
    match app.http.get(url).query(&q).query(what).timeout(Duration::from_secs(20)).send().await { Ok(a) => a.text().await.is_ok_and(|t| t.starts_with("OK")), Err(_) => false }
}

#[derive(Serialize, Deserialize)]
struct Saved { name: String, chain: String, key: String, from: i64, until: i64 }
impl Saved { fn key(&self) -> anyhow::Result<Arc<CertifiedKey>> { certified(&self.chain, &self.key) } }
fn certified(chain: &str, key: &str) -> anyhow::Result<Arc<CertifiedKey>> {
    let certs = CertificateDer::pem_slice_iter(chain.as_bytes()).collect::<Result<Vec<_>, _>>()?;
    Ok(Arc::new(CertifiedKey::new(certs, any_supported_type(&PrivateKeyDer::from_pem_slice(key.as_bytes())?)?)))
}
fn write_private(p: &std::path::Path, b: &[u8]) -> anyhow::Result<()> {
    let mut o = std::fs::OpenOptions::new(); o.create(true).write(true).truncate(true);
    #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
    Ok(std::io::Write::write_all(&mut o.open(p)?, b)?)
}
async fn issue(app: &App, ident: Identifier, name: &str, by_name: bool) -> anyhow::Result<Saved> {
    let url = std::env::var("MAKO_ACME_URL").unwrap_or_else(|_| LetsEncrypt::Production.url().to_string());
    let build = || match std::env::var("MAKO_ACME_ROOT") { Ok(p) => Account::builder_with_root(p), Err(_) => Account::builder() };
    let path = app.cfg.data.join("tls").join(format!("account-{}.json", &crate::app::sha(&url)[..12]));
    let account = match std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<AccountCredentials>(&b).ok()) {
        Some(c) => build()?.from_credentials(c).await?,
        None => { let (a, c) = build()?.create(&NewAccount { contact: &[], terms_of_service_agreed: true, only_return_existing: false }, url, None).await?; write_private(&path, &serde_json::to_vec(&c)?)?; a }
    };
    let ids = [ident.clone()];
    let mut req = NewOrder::new(&ids);
    // Certificates for bare IP addresses exist only in the six-day profile.
    if matches!(ident, Identifier::Ip(_)) { req = req.profile("shortlived"); }
    let mut order = account.new_order(&req).await?;
    let certs = &app.remote.certs;
    let mut auths = order.authorizations();
    while let Some(a) = auths.next().await {
        let mut a = a?;
        if a.status == AuthorizationStatus::Valid { continue; }
        if by_name {
            let mut c = a.challenge(ChallengeType::Dns01).context("this kind of check is not offered")?;
            if !duckdns(app, &[("txt", &c.key_authorization().dns_value())]).await { bail!("DuckDNS did not accept the update"); }
            // DuckDNS takes a moment to show it to the world.
            tokio::time::sleep(Duration::from_secs(20)).await;
            c.set_ready().await?;
            continue;
        }
        let mut c = a.challenge(ChallengeType::TlsAlpn01).context("this kind of check is not offered")?;
        let mut p = rcgen::CertificateParams::new(vec![name.trim_matches(['[', ']']).to_string()])?;
        p.custom_extensions = vec![rcgen::CustomExtension::new_acme_identifier(c.key_authorization().digest().as_ref())];
        let k = rcgen::KeyPair::generate()?;
        *certs.challenge.write().unwrap() = Some(certified(&p.self_signed(&k)?.pem(), &k.serialize_pem())?);
        c.set_ready().await?;
    }
    let status = order.poll_ready(&RetryPolicy::default()).await;
    *certs.challenge.write().unwrap() = None;
    if by_name { duckdns(app, &[("txt", ""), ("clear", "true")]).await; }
    if !matches!(status?, OrderStatus::Ready) { bail!("the check from outside failed"); }
    let key = order.finalize().await?;
    let chain = order.poll_certificate(&RetryPolicy::default()).await?;
    let first = CertificateDer::from_pem_slice(chain.as_bytes())?;
    let (_, x) = x509_parser::parse_x509_certificate(&first)?;
    Ok(Saved { name: name.into(), from: x.validity().not_before.timestamp(), until: x.validity().not_after.timestamp(), chain, key })
}

/// The HTTPS side. Until there is a certificate every handshake simply fails.
pub async fn serve_tls(app: Arc<App>, router: Router) {
    let mut cfg = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider())).with_safe_default_protocol_versions().expect("TLS versions").with_no_client_auth().with_cert_resolver(app.remote.certs.clone());
    cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec(), ACME.to_vec()];
    let tls = tokio_rustls::TlsAcceptor::from(Arc::new(cfg));
    let l = match tokio::net::TcpListener::bind(("0.0.0.0", app.cfg.tls_port)).await { Ok(l) => l, Err(e) => { tracing::error!("port {} is not available, so remote access will not work: {e}", app.cfg.tls_port); return; } };
    // Far more than a household uses, and far fewer than the system has room for.
    let room = Arc::new(tokio::sync::Semaphore::new(1000));
    loop {
        let Ok(place) = room.clone().acquire_owned().await else { return };
        let Ok((sock, peer)) = l.accept().await else { tokio::time::sleep(Duration::from_millis(50)).await; continue };
        let (tls, router) = (tls.clone(), router.clone());
        tokio::spawn(async move {
            let _place = place; let _ = sock.set_nodelay(true);
            let Ok(Ok(s)) = tokio::time::timeout(Duration::from_secs(10), tls.accept(sock)).await else { return };
            if s.get_ref().1.alpn_protocol() == Some(ACME) { return; }
            let svc = hyper::service::service_fn(move |mut r: hyper::Request<hyper::body::Incoming>| {
                r.extensions_mut().insert(ConnectInfo(peer)); r.extensions_mut().insert(Secure);
                router.clone().oneshot(r)
            });
            let mut b = hyper_util::server::conn::auto::Builder::new(hyper_util::rt::TokioExecutor::new());
            // Whoever takes half a minute to say what they want is only holding the line. The same goes for one that is no longer there.
            b.http1().timer(hyper_util::rt::TokioTimer::new()).header_read_timeout(Duration::from_secs(30));
            b.http2().timer(hyper_util::rt::TokioTimer::new()).keep_alive_interval(Duration::from_secs(30)).keep_alive_timeout(Duration::from_secs(20));
            let _ = b.serve_connection_with_upgrades(hyper_util::rt::TokioIo::new(s), svc).await;
        });
    }
}

/// Lets browsers at home open http://mako.local.
pub fn announce(app: &App) -> Option<mdns_sd::ServiceDaemon> {
    let d = mdns_sd::ServiceDaemon::new().ok()?;
    let s = app.settings();
    let info = mdns_sd::ServiceInfo::new("_mako._tcp.local.", &s.name, "mako.local.", "", app.cfg.port, &[("id", s.id.as_str())][..]).ok()?.enable_addr_auto();
    d.register(info).ok()?;
    Some(d)
}

pub async fn retry(State(app): S, _: Admin) -> R<Json<Value>> { app.remote.retry(); Ok(Json(json!({}))) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn spots_shared_addresses() { for (i, s) in [("100.64.3.2", true), ("100.128.0.1", false), ("10.0.0.2", true), ("203.0.113.9", false)] { assert_eq!(shared(i.parse().unwrap()), s, "{i}"); } }
    #[test] fn finds_the_router() {
        let t = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\nwlan0\t00000000\tFE01A8C0\t0003\t0\t0\t600\t00000000\neth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\neth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\n";
        assert_eq!(default_route(t), Some(Ipv4Addr::new(192, 168, 1, 1))); assert_eq!(default_route("Iface\n"), None);
    }
    /// Only asks, opens nothing. Needs a router with UPnP: `cargo test asks_the_router -- --ignored --nocapture`.
    #[tokio::test] #[ignore] async fn asks_the_router() { let g = gateway().await.unwrap(); println!("{}, public address known: {}", g.addr, g.get_external_ip().await.is_ok()); }
}
