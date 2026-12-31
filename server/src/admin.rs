use axum::{Json, extract::State};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{app::{E, R, S}, auth::Admin, stream};

pub async fn status(State(app): S, _: Admin) -> R<Json<Value>> {
    let libs: Vec<(i64, String)> = sqlx::query_as("SELECT id, name FROM libraries").fetch_all(&app.db).await?;
    let tasks: Vec<Value> = libs.into_iter().filter_map(|(id, n)| app.tasks.get(id).filter(|t| t.running).map(|t| json!({ "library": n, "task": t }))).collect();
    let (movies, shows, episodes, users): (i64, i64, i64, i64) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM titles WHERE kind = 'movie'), (SELECT COUNT(*) FROM titles WHERE kind = 'show'), (SELECT COUNT(*) FROM episodes), (SELECT COUNT(*) FROM users)").fetch_one(&app.db).await?;
    Ok(Json(json!({ "streams": stream::active_list(&app), "tuners": crate::tuner::list(&app).await, "tasks": tasks, "remote": app.remote.status(), "encoder": app.plays.hw().label(), "marks": crate::marks::status(&app).await?, "previews": crate::previews::status(&app).await?, "disk": stream::disk(&app.cfg.data), "movies": movies, "shows": shows, "episodes": episodes, "users": users, "started": app.started, "version": env!("CARGO_PKG_VERSION") })))
}
pub async fn settings(State(app): S, _: Admin) -> R<Json<Value>> {
    let s = app.settings();
    Ok(Json(json!({ "name": s.name, "language": s.language, "tmdb": !app.tmdb_key().is_empty(), "tmdbOwn": !s.tmdb_key.is_empty(), "remote": s.remote, "upnp": s.upnp, "host": s.host, "duckdns": !s.duckdns_token.is_empty(), "externalPort": s.external_port, "publicUrl": s.public_url, "remoteKbps": s.remote_kbps,
        "hardware": s.hardware, "recordDir": app.record_dir(), "padBefore": s.pad_before, "padAfter": s.pad_after, "timeshift": s.timeshift, "shareTvs": s.share_tvs, "showNames": s.show_names, "maxStreams": s.max_streams, "maxConverts": s.max_converts, "keepDays": s.keep_days, "recordShows": s.record_shows, "recordMovies": s.record_movies, "findAds": s.find_ads, "findsAds": !app.cfg.comskip.is_empty(), "findMarks": s.find_marks, "previews": s.previews, "guideHours": s.guide_hours, "scores": s.scores, "requestLimit": s.request_limit, "subs": !s.subs_key.is_empty(), "subsUser": s.subs_user, "alerts": s.alerts, "jellyfin": s.jellyfin, "jellyfinPort": s.jellyfin_port, "jellyfinError": app.jellyfin.error(), "tlsPort": app.cfg.tls_port, "addresses": app.remote.addresses(&app) })))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edit { name: Option<String>, language: Option<String>, tmdb_key: Option<String>, remote: Option<bool>, upnp: Option<bool>, host: Option<String>, duckdns_token: Option<String>, external_port: Option<u16>, public_url: Option<String>, remote_kbps: Option<u32>, hardware: Option<String>, record_dir: Option<String>, pad_before: Option<i64>, pad_after: Option<i64>, timeshift: Option<i64>, share_tvs: Option<bool>, show_names: Option<bool>, max_streams: Option<i64>, max_converts: Option<i64>, keep_days: Option<i64>, record_shows: Option<i64>, record_movies: Option<i64>, find_ads: Option<bool>, find_marks: Option<bool>, previews: Option<bool>, guide_hours: Option<i64>, scores: Option<bool>, request_limit: Option<i64>, alerts: Option<Vec<crate::alerts::Alert>>, jellyfin: Option<bool>, jellyfin_port: Option<u16> }
pub async fn edit(State(app): S, _: Admin, Json(b): Json<Edit>) -> R<Json<Value>> {
    let _one = app.saving.lock().await; let old = app.settings(); let mut s = old.clone();
    if let Some(n) = b.name { let n: String = n.trim().chars().take(40).collect(); if n.is_empty() { return Err(E::bad("Enter a name for the server.")); } s.name = n; }
    if let Some(x) = b.language { s.language = x; }
    if let Some(x) = b.remote { s.remote = x; }
    if let Some(x) = b.upnp { s.upnp = x; }
    if let Some(x) = b.host {
        let h = x.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_lowercase();
        if !h.is_empty() && (!h.contains('.') || !h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') || h.parse::<std::net::IpAddr>().is_ok()) { return Err(E::bad("Enter a domain name such as home.example.com.")); }
        s.host = h;
    }
    if let Some(x) = b.duckdns_token { s.duckdns_token = x.trim().into(); }
    if let Some(x) = b.external_port { if x == 0 { return Err(E::bad("Enter a port between 1 and 65535.")); } s.external_port = x; }
    if let Some(x) = b.public_url { let u = x.trim().trim_end_matches('/').to_string(); if !u.is_empty() && !u.starts_with("https://") { return Err(E::bad("The address has to start with https://.")); } s.public_url = u; }
    if let Some(x) = b.remote_kbps { s.remote_kbps = x; }
    if let Some(x) = b.hardware { s.hardware = x; }
    if let Some(x) = b.record_dir { if !x.is_empty() && !std::path::Path::new(&x).is_dir() { return Err(E::bad("That folder does not exist on the server.")); } s.record_dir = x; }
    if let Some(x) = b.pad_before { s.pad_before = x.clamp(0, 3600); }
    if let Some(x) = b.pad_after { s.pad_after = x.clamp(0, 7200); }
    if let Some(x) = b.timeshift { s.timeshift = x.clamp(5, 720); }
    if let Some(x) = b.share_tvs { s.share_tvs = x; }
    if let Some(x) = b.show_names { s.show_names = x; }
    if let Some(x) = b.max_streams { s.max_streams = x.clamp(0, 1000); }
    if let Some(x) = b.max_converts { s.max_converts = x.clamp(0, 1000); }
    if let Some(x) = b.keep_days { s.keep_days = x.clamp(0, 3650); }
    for (x, kind, to) in [(b.record_shows, "show", &mut s.record_shows), (b.record_movies, "movie", &mut s.record_movies)] {
        let Some(x) = x else { continue };
        if x > 0 {
            let l: crate::library::Library = sqlx::query_as("SELECT * FROM libraries WHERE id = ? AND kind IN (?, 'mixed')").bind(x).bind(kind).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            if !l.roots().iter().any(|p| crate::library::writable(p)) { return Err(E::bad(format!("Mako is not allowed to write to the folder of {}. In Docker, share that folder without :ro.", l.name))); }
        }
        *to = x;
    }
    if let Some(x) = b.find_ads { s.find_ads = x; }
    if let Some(x) = b.find_marks { s.find_marks = x; app.marks.kick.notify_one(); }
    if let Some(x) = b.previews { s.previews = x; app.previews.kick.notify_one(); }
    if let Some(x) = b.scores { s.scores = x; crate::games::forget(&app).await; }
    if let Some(x) = b.guide_hours { s.guide_hours = x.clamp(1, 168); }
    if let Some(x) = b.request_limit { s.request_limit = x.clamp(0, 1000); }
    if let Some(mut x) = b.alerts {
        if x.len() > 20 { return Err(E::bad("Twenty places to send messages is the most.")); }
        for a in &mut x { crate::alerts::check(a)?; a.url = a.url.trim().into(); a.name = a.name.trim().chars().take(60).collect(); if a.id.is_empty() { a.id = crate::app::random_id(8); } }
        s.alerts = x;
    }
    if let Some(x) = b.jellyfin { s.jellyfin = x; }
    if let Some(x) = b.jellyfin_port {
        if x != 0 && (x == app.cfg.port || x == app.cfg.tls_port) { return Err(E::bad("That port is already used by Mako itself.")); }
        s.jellyfin_port = x;
    }
    let keyed = b.tmdb_key.is_some();
    if let Some(k) = b.tmdb_key { s.tmdb_key = k.trim().into(); }
    app.save_settings(s.clone()).await?;
    if keyed && !s.tmdb_key.is_empty() {
        if let Err(e) = crate::meta::check_tmdb(&app).await { app.save_settings(old).await?; return Err(E::bad(format!("The key could not be used: {e:#}."))); }
        // Everything found without a key deserves a second look.
        sqlx::query("UPDATE titles SET state = 'new' WHERE state IN ('local', 'new') OR (state = 'matched' AND provider = 'tvmaze')").execute(&app.db).await?;
        for id in sqlx::query_scalar::<_, i64>("SELECT id FROM libraries").fetch_all(&app.db).await? { crate::library::scan(&app, id); }
    }
    if s.hardware != old.hardware { let app = app.clone(); tokio::spawn(async move { stream::detect(&app).await }); }
    if (s.remote, s.upnp, &s.host, &s.duckdns_token, s.external_port, &s.public_url) != (old.remote, old.upnp, &old.host, &old.duckdns_token, old.external_port, &old.public_url) {
        if s.external_port != old.external_port { crate::remote::unmap(&app).await; }
        app.remote.retry();
    }
    if old.jellyfin && !s.jellyfin { app.jellyfin.reset_clients(); crate::auth::clear_quick_links(&app); }
    if (s.jellyfin, s.jellyfin_port) != (old.jellyfin, old.jellyfin_port) { app.jellyfin.wake.notify_one(); }
    Ok(Json(json!({})))
}
