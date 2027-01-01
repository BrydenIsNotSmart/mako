mod admin; mod ads; mod alerts; mod app; mod arr; mod auth; mod backups; mod catalog; mod collections; mod control; mod discover; mod downloads; mod dvr; mod extras; mod games; mod images; mod insight; mod jellyfin; mod library; mod listen; mod live; mod look; mod marks; mod meta; mod music; mod parse; mod people; mod picks; mod plan; mod playlists; mod previews; mod probe; mod quality; mod recap; mod remote; mod remind; mod requests; mod search; mod signal; mod soon; mod stream; mod subtitles; mod tunes; mod together; mod tuner;
mod plex;
#[cfg(test)]
mod checks;

use std::{net::SocketAddr, path::PathBuf, sync::Arc};

use axum::{Router, extract::DefaultBodyLimit, http::{HeaderValue, StatusCode, Uri, header}, response::{IntoResponse, Response}, routing::{delete, get, patch, post}};
use tower_http::{compression::CompressionLayer, set_header::SetResponseHeaderLayer};

#[derive(rust_embed::RustEmbed)]
#[folder = "../apps/web/dist"]
#[allow_missing = true]
struct Web;
/// The app for TVs with a browser.
#[derive(rust_embed::RustEmbed)]
#[folder = "../apps/native/dist"]
#[allow_missing = true]
struct Couch;

async fn web(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") { return app::E::not_found().into_response(); }
    if path == "tv" || path.starts_with("tv/") {
        let path = path[2..].trim_start_matches('/');
        // A page of the app has no file of its own. A script that is gone must not come back as a page.
        let (name, f) = match Couch::get(path).map(|f| (path, f)).or_else(|| if path.starts_with("_expo/") { None } else { Couch::get("index.html").map(|f| ("index.html", f)) }) { Some(x) => x, None => return (StatusCode::NOT_FOUND, "The TV app is not built into this server. Run `pnpm build` and compile again.").into_response() };
        return page(name, f, name.starts_with("_expo/static/") || name.starts_with("fonts/"));
    }
    let (name, f) = match Web::get(path) { Some(f) => (path, f), None => match Web::get("index.html") { Some(f) => ("index.html", f), None => return (StatusCode::NOT_FOUND, "The web app is not built into this server. Run `pnpm build` and compile again.").into_response() } };
    page(name, f, name.starts_with("assets/"))
}
/// `kept` is for files whose name changes with what is in them.
fn page(name: &str, f: rust_embed::EmbeddedFile, kept: bool) -> Response {
    let cache = if kept { "public, max-age=31536000, immutable" } else { "no-cache" };
    ([(header::CONTENT_TYPE, mime_guess::from_path(name).first_or_octet_stream().to_string()), (header::CACHE_CONTROL, cache.into())], f.data).into_response()
}

/// Room for a picture. Everything else that comes in is small.
fn pictures() -> DefaultBodyLimit { DefaultBodyLimit::max(64 << 20) }
fn router(app: Arc<app::App>) -> Router {
    let api = Router::new()
        .merge(plex::routes())
        .route("/server", get(auth::server)).route("/setup", post(auth::setup)).route("/login", post(auth::login)).route("/logout", post(auth::logout))
        .route("/me", get(auth::me).patch(auth::edit_me)).route("/me/face", post(look::photo).layer(pictures())).route("/me/recap", get(recap::mine)).route("/me/history", get(insight::mine)).route("/face/{id}", get(look::picture)).route("/devices", get(auth::devices)).route("/devices/{id}", patch(auth::name_device).delete(auth::drop_device)).route("/sessions", get(auth::sessions))
        .route("/tv/listen", post(control::listen)).route("/tv/state", post(control::report)).route("/tvs", get(control::list)).route("/tvs/{id}", get(control::watch).post(control::order)).route("/announce", post(control::announce))
        .route("/together", get(together::list).post(together::start)).route("/together/{code}", post(together::tell)).route("/together/{code}/listen", post(together::listen)).route("/together/{code}/leave", post(together::leave))
        .route("/link/start", post(auth::link_start)).route("/link/poll", post(auth::link_poll)).route("/link/approve", post(auth::link_approve))
        .route("/invites", get(auth::invites).post(auth::invite)).route("/invites/{code}", delete(auth::drop_invite)).route("/invite/{code}", get(auth::see_invite).post(auth::accept_invite))
        .route("/users", get(auth::users)).route("/users/{id}", patch(auth::edit_user).delete(auth::drop_user))
        .route("/libraries", get(library::list).post(library::create)).route("/libraries/{id}", patch(library::edit).delete(library::remove)).route("/libraries/{id}/scan", post(library::rescan)).route("/folders", get(library::browse))
        .route("/home", get(catalog::home)).route("/browse", get(catalog::shelves)).route("/titles", get(catalog::titles)).route("/titles/{id}", get(catalog::title).patch(library::edit_title).layer(pictures())).route("/titles/{id}/art", get(library::art)).route("/titles/{id}/extras", get(extras::list)).route("/titles/{id}/pass", post(catalog::pass)).route("/people", get(people::one))
        .route("/playlists", get(playlists::list).post(playlists::create)).route("/playlists/{id}", get(playlists::one).patch(playlists::edit).delete(playlists::remove)).route("/playlists/{id}/items", post(playlists::add)).route("/playlists/{id}/items/{item}", delete(playlists::take)).route("/playlists/{id}/order", post(playlists::order)).route("/queue", get(playlists::first))
        .route("/music", get(listen::front)).route("/music/albums", get(listen::all_albums)).route("/music/artists", get(listen::all_artists)).route("/music/tracks", get(listen::all_tracks)).route("/music/queue", get(listen::queue)).route("/music/like", post(listen::like))
        .route("/music/albums/{id}", get(listen::album).patch(listen::edit_album).layer(pictures())).route("/music/albums/{id}/again", post(listen::again_album)).route("/music/artists/{id}", get(listen::artist).patch(listen::edit_artist).layer(pictures())).route("/music/artists/{id}/again", post(listen::again_artist)).route("/music/tracks/{id}/lyrics", get(listen::words))
        .route("/music/playlists", get(listen::lists)).route("/music/playlists/{id}", get(listen::one_list).post(listen::put)).route("/music/play", post(listen::open)).route("/music/play/{id}", post(listen::heard).delete(listen::close))
        .route("/subtitles", get(subtitles::search).post(subtitles::add)).route("/subtitles/check", post(subtitles::check)).route("/subtitles/{id}", delete(subtitles::remove))
        .route("/downloads", post(downloads::start)).route("/downloads/{id}", get(downloads::one).delete(downloads::stop)).route("/progress", post(catalog::late)).route("/titles/{id}/list", post(catalog::set_listed)).route("/titles/{id}/thumb", post(picks::thumb)).route("/coming", get(soon::list)).route("/live/reminders", get(remind::list)).route("/live/reminders/{id}", delete(remind::drop_one)).route("/live/programmes/{id}/reminder", post(remind::set)).route("/collections", get(collections::list)).route("/collections/{id}", get(collections::one))
        .route("/titles/{id}/ready", post(previews::ready))
        .route("/titles/{id}/marks", post(marks::again)).route("/titles/{id}/matches", get(library::matches).post(library::set_match)).route("/watched", post(catalog::set_watched)).route("/search", get(catalog::search)).route("/image", get(images::get))
        .route("/play", post(stream::play)).route("/play/{id}", post(stream::ping).get(stream::look).delete(stream::stop)).route("/streams", get(stream::active)).route("/streams/{id}/end", post(stream::end_for))
        .route("/live", get(live::lineup)).route("/live/epg", get(live::epg)).route("/live/now", get(live::on_now)).route("/live/on", get(games::on)).route("/live/teams", get(games::leagues).post(games::follow)).route("/live/teams/{league}", get(games::teams)).route("/live/programmes/{id}", get(live::programme)).route("/live/programmes/{id}/hue", get(live::programme_hue))
        .route("/live/channels/{id}/favorite", post(live::set_favorite)).route("/live/channels/{id}/logo", get(live::logo))
        .route("/live/signals", get(signal::list).post(signal::measure)).route("/live/sources/{id}", patch(live::edit_source).delete(live::drop_source)).route("/live/sources/{id}/refresh", post(live::refresh_source))
        .route("/recordings", get(dvr::list).post(dvr::add)).route("/recordings/{id}", patch(dvr::edit).delete(dvr::remove)).route("/rules/order", post(dvr::order)).route("/rules/{id}", patch(dvr::edit_rule).delete(dvr::drop_rule))
        .route("/discover", get(discover::front)).route("/discover/list", get(discover::list)).route("/discover/search", get(discover::search)).route("/discover/{kind}/{id}", get(discover::about))
        .route("/requests", get(requests::list).post(requests::add)).route("/requests/{id}", post(requests::answer).delete(requests::remove))
        .route("/apps", get(arr::list)).route("/apps/find", get(arr::find)).route("/apps/{name}", post(arr::edit).delete(arr::remove))
        .route("/status", get(admin::status)).route("/settings", get(admin::settings).patch(admin::edit)).route("/remote/retry", post(remote::retry)).route("/alerts/test", post(alerts::test))
        .route("/health", get(insight::health)).route("/storage", get(insight::storage)).route("/stats", get(insight::stats)).route("/history", get(insight::history).delete(insight::clear)).route("/log", get(insight::log)).route("/backup", get(insight::backup)).route("/backups", get(backups::all).post(backups::start)).route("/backups/{name}", get(backups::one)).route("/restart", post(insight::restart))
        .route("/live/sources", get(live::sources).post(live::add_source).layer(DefaultBodyLimit::max(64 << 20)))
        .layer(DefaultBodyLimit::max(1 << 20));
    let csp = "default-src 'self'; img-src 'self' blob: data:; media-src 'self' blob: data:; style-src 'self' 'unsafe-inline'; worker-src 'self' blob:; frame-src https://www.youtube-nocookie.com; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";
    let h = |n, v: &'static str| SetResponseHeaderLayer::if_not_present(n, HeaderValue::from_static(v));
    // Video skips compression: it cannot shrink, and byte ranges must stay exact.
    Router::new().nest("/api", api).fallback(web).layer(CompressionLayer::new())
        .nest("/jellyfin", jellyfin::router(app.clone()))
        .route("/api/stream/{id}/{*file}", get(stream::file)).route("/api/music/stream/{id}/{file}", get(listen::file)).route("/api/downloads/{id}/file", get(downloads::file)).route("/api/downloads/{id}/sub/{name}", get(downloads::words))
        .layer(h(header::CONTENT_SECURITY_POLICY, csp)).layer(h(header::X_CONTENT_TYPE_OPTIONS, "nosniff")).layer(h(header::REFERRER_POLICY, "no-referrer"))
        .with_state(app)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    {
        use tracing_subscriber::prelude::*;
        tracing_subscriber::registry().with(tracing_subscriber::EnvFilter::try_from_env("MAKO_LOG").unwrap_or_else(|_| "info,mdns_sd=off".into())).with(tracing_subscriber::fmt::layer().with_target(false)).with(insight::Keep).init();
    }
    rustls::crypto::aws_lc_rs::default_provider().install_default().expect("first TLS provider");
    let env = |k: &str, or: &str| std::env::var(k).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| or.into());
    let home = std::env::var("XDG_DATA_HOME").map(PathBuf::from).or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".local/share"))).unwrap_or_else(|_| ".".into()).join("mako");
    let cfg = app::Config { data: std::path::absolute(PathBuf::from(env("MAKO_DATA", &home.to_string_lossy())))?, port: env("MAKO_PORT", "8470").parse()?, tls_port: env("MAKO_TLS_PORT", "8471").parse()?, ffmpeg: env("MAKO_FFMPEG", "ffmpeg"), ffprobe: env("MAKO_FFPROBE", "ffprobe"), comskip: ads::installed(env("MAKO_COMSKIP", "comskip")) };
    if std::process::Command::new(&cfg.ffmpeg).arg("-version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_err() { anyhow::bail!("Mako needs ffmpeg. Install it, or set MAKO_FFMPEG to where it is."); }
    let app = app::App::new(cfg).await?;
    let r = router(app.clone());
    let l = tokio::net::TcpListener::bind(("0.0.0.0", app.cfg.port)).await?;
    tracing::info!("Mako is on http://localhost:{}{}", app.cfg.port, remote::lan_ip().map(|i| format!(" and http://{i}:{}", app.cfg.port)).unwrap_or_default());
    { let a = app.clone(); tokio::spawn(async move { stream::detect(&a).await }); }
    tokio::spawn(library::watch(app.clone())); tokio::spawn(backups::run(app.clone())); tokio::spawn(stream::tidy(app.clone())); tokio::spawn(listen::tidy(app.clone())); tokio::spawn(music::run(app.clone())); tokio::spawn(live::keep_fresh(app.clone())); tokio::spawn(dvr::run(app.clone())); tokio::spawn(marks::run(app.clone())); tokio::spawn(ads::run(app.clone())); tokio::spawn(collections::run(app.clone())); tokio::spawn(soon::run(app.clone())); tokio::spawn(remind::run(app.clone())); tokio::spawn(discover::run(app.clone())); tokio::spawn(previews::run(app.clone())); tokio::spawn(alerts::run(app.clone())); tokio::spawn(insight::sample(app.clone())); tokio::spawn(requests::run(app.clone())); tokio::spawn(images::forget_passing(app.clone())); tokio::spawn(remote::run(app.clone())); tokio::spawn(jellyfin::run(app.clone()));
    tokio::spawn(remote::serve_tls(app.clone(), r.clone()));
    let _mdns = remote::announce(&app);
    let quit = async {
        #[cfg(unix)] { let mut t = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap(); tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = t.recv() => {} } }
        #[cfg(not(unix))] { let _ = tokio::signal::ctrl_c().await; }
    };
    let mut again = false;
    tokio::select! { e = async { axum::serve(l, r.into_make_service_with_connect_info::<SocketAddr>()).await } => e?, _ = quit => {}, _ = app.again.notified() => again = true }
    stream::end_all(&app).await;
    remote::unmap(&app).await;
    // The same process starts over, so whatever looks after it (Docker, systemd) sees nothing unusual.
    // After an update the old file is gone, which Linux says by adding to its name; the new one is in its place.
    #[cfg(unix)] if again { use std::os::unix::process::CommandExt; let me = std::env::current_exe()?.to_string_lossy().trim_end_matches(" (deleted)").to_string(); return Err(std::process::Command::new(me).args(std::env::args_os().skip(1)).exec().into()); }
    let _ = again;
    Ok(())
}
