//! Optional Jellyfin-compatible API bridge so Jellyfin clients and third-party apps
//! (Swiftfin, Infuse, VidHub, Findroid, Finamp, Symfonium, Kodi, etc.) can connect to Mako.
mod auth;
mod guide;
mod ids;
mod items;
mod playback;
mod sessions;
mod syncplay;
#[cfg(test)] mod realtime_tests;
pub(crate) use auth::ClientInfo;
pub(crate) use syncplay::native;

use std::{collections::HashMap, net::SocketAddr, sync::{Arc, Mutex}};

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde_json::json;
use tokio::net::{TcpListener, UdpSocket};
use tower::ServiceExt;

use crate::app::App;

/// Runtime state for the optional Jellyfin bridge.
#[derive(Default)]
pub struct Bridge {
    hub: Mutex<sessions::Hub>,
    /// HLS players fetch segments without headers. Only a server-generated key goes into the playlist.
    sessions: Mutex<HashMap<String, HlsSession>>,
    /// Error binding the dedicated Jellyfin port, if any.
    error: Mutex<Option<String>>,
    /// Signalled when `settings.jellyfin` or `settings.jellyfin_port` changes.
    pub wake: tokio::sync::Notify,
}

struct HlsSession {
    owner: i64,
    play_session: String,
    item: ids::Id,
    mako_id: String,
    live: Option<LivePlayback>,
}

struct LivePlayback {
    clock: Arc<crate::tuner::LiveClock>,
    at: f64,
    requested: Option<i64>,
    seek: u64,
}

impl HlsSession {
    fn playlist(&self, key: &str) -> String {
        let mut path = format!("hls/{key}/index.m3u8");
        if let Some(live) = &self.live { path.push_str(&format!("?at={:.3}", live.at)); }
        path
    }
}

/// Called once at the start, before anything is answered.
pub async fn prepare(db: &sqlx::SqlitePool) -> anyhow::Result<()> {
    sqlx::query("INSERT OR IGNORE INTO settings VALUES ('jellyfin.salt', ?)").bind(crate::app::random_id(32)).execute(db).await?;
    ids::salt(sqlx::query_scalar("SELECT value FROM settings WHERE key = 'jellyfin.salt'").fetch_one(db).await?);
    Ok(())
}

impl Bridge {
    pub fn error(&self) -> Option<String> { self.error.lock().unwrap().clone() }
    fn set_error(&self, e: Option<String>) { *self.error.lock().unwrap() = e; }
    fn stream_id(&self, owner: i64, ps: &str) -> Option<String> {
        self.sessions.lock().unwrap().values()
            .find(|s| s.owner == owner && s.play_session.eq_ignore_ascii_case(ps))
            .map(|s| s.mako_id.clone())
    }
    pub(crate) fn forget(&self, id: &str) {
        self.sessions.lock().unwrap().retain(|_, s| s.mako_id != id);
    }
}

/// Normalizes Jellyfin paths: strips legacy server prefixes, trims trailing slash,
/// and lowercases the path while preserving the query string.
fn normalize_uri(uri: &Uri) -> Uri {
    let raw_path = uri.path();
    let lower = raw_path.to_ascii_lowercase();
    let stripped = ["/emby", "/mediabrowser"].iter()
        .find_map(|prefix| lower.strip_prefix(prefix).filter(|rest| rest.is_empty() || rest.starts_with('/')))
        .unwrap_or(&lower);
    let trimmed = if stripped.len() > 1 { stripped.trim_end_matches('/') } else { stripped };
    let path = if trimmed.is_empty() { "/" } else { trimmed };
    let pq = match uri.query() {
        Some(q) => format!("{path}?{q}"),
        None => path.to_string(),
    };
    pq.parse().unwrap_or_else(|_| uri.clone())
}

fn add_cors(mut r: Response) -> Response {
    let h = r.headers_mut();
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, PUT, DELETE, PATCH, OPTIONS, HEAD"));
    h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("Authorization, *"));
    h.insert(header::ACCESS_CONTROL_EXPOSE_HEADERS, HeaderValue::from_static("*"));
    r
}

/// All Jellyfin API routes (registered in lowercase; the outer dispatcher normalizes incoming paths before routing).
pub fn router(app: Arc<App>) -> Router<Arc<App>> {
    let inner: Router = Router::new()
        // System & server
        .route("/system/info/public", get(auth::system_info_public))
        .route("/system/info", get(auth::system_info))
        .route("/system/ping", get(auth::system_ping).post(auth::system_ping))
        .route("/system/endpoint", get(auth::system_endpoint))
        .route("/health", get(auth::health))
        .route("/branding/configuration", get(auth::branding))
        .route("/branding/css", get(auth::branding_css))
        .route("/branding/css.css", get(auth::branding_css))
        .route("/quickconnect/enabled", get(auth::quick_connect_enabled))
        .route("/quickconnect/initiate", post(auth::initiate))
        .route("/quickconnect/connect", get(auth::connect))
        .route("/quickconnect/authorize", post(auth::authorize))
        .route("/users/authenticatewithquickconnect", post(auth::exchange))
        .route("/displaypreferences/{id}", get(auth::display_prefs).post(auth::ok_no_content))
        .route("/localization/cultures", get(auth::localization_cultures))
        .route("/localization/countries", get(auth::localization_countries))
        .route("/localization/options", get(auth::localization_options))
        // Users & authentication
        .route("/users/public", get(auth::users_public))
        .route("/users/authenticatebyname", post(auth::authenticate_by_name))
        .route("/users/me", get(auth::user_me))
        .route("/users/{id}", get(auth::user_by_id))
        .route("/users/{id}/images/primary", get(playback::user_image))
        .route("/users/{id}/images/primary/{idx}", get(playback::user_image))
        .route("/sessions/logout", post(auth::sessions_logout))
        // Views, libraries & counts
        .route("/users/{id}/views", get(items::user_views))
        .route("/userviews", get(items::user_views))
        .route("/userviews/groupingoptions", get(items::grouping_options))
        .route("/library/virtualfolders", get(items::virtual_folders))
        .route("/items/counts", get(items::item_counts))
        // Items & browsing
        .route("/items", get(items::query_items))
        .route("/users/{id}/items", get(items::query_user_items))
        .route("/items/latest", get(items::latest_items))
        .route("/users/{id}/items/latest", get(items::user_latest_items))
        .route("/useritems/resume", get(items::resume_items))
        .route("/users/{id}/items/resume", get(items::user_resume_items))
        .route("/items/filters", get(items::filters))
        .route("/items/filters2", get(items::filters2))
        .route("/items/root", get(items::root))
        .route("/users/{uid}/items/root", get(items::root))
        .route("/items/{id}/ancestors", get(items::ancestors))
        .route("/items/{id}/localtrailers", get(items::empty_list))
        .route("/useritems/{id}/userdata", get(items::user_data).post(items::update_user_data))
        .route("/useritems/{id}/rating", post(items::rating).delete(items::clear_rating))
        .route("/items/{id}", get(items::get_item))
        .route("/users/{uid}/items/{id}", get(items::get_user_item))
        .route("/users/{uid}/items/{id}/userdata", get(items::get_userdata))
        .route("/items/{id}/similar", get(items::similar_items))
        .route("/movies/{id}/similar", get(items::similar_items))
        .route("/shows/{id}/similar", get(items::similar_items))
        .route("/artists/{id}/similar", get(items::similar_items))
        .route("/albums/{id}/similar", get(items::similar_items))
        .route("/items/{id}/specialfeatures", get(items::empty_list))
        .route("/users/{uid}/items/{id}/specialfeatures", get(items::empty_list))
        .route("/items/{id}/intros", get(items::empty_query_result))
        .route("/users/{uid}/items/{id}/intros", get(items::empty_query_result))
        .route("/items/{id}/thememedia", get(items::theme_media))
        .route("/items/{id}/themesongs", get(items::empty_query_result))
        .route("/items/{id}/themevideos", get(items::empty_query_result))
        .route("/items/{id}/instantmix", get(items::instant_mix))
        .route("/artists/{id}/instantmix", get(items::instant_mix))
        .route("/albums/{id}/instantmix", get(items::instant_mix))
        .route("/songs/{id}/instantmix", get(items::instant_mix))
        .route("/mediasegments/{id}", get(items::media_segments))
        // Shows, seasons, episodes
        .route("/shows/nextup", get(items::next_up))
        .route("/shows/{id}/seasons", get(items::show_seasons))
        .route("/shows/{id}/episodes", get(items::show_episodes))
        // Genres, artists, search, playlists, lyrics
        .route("/genres", get(items::genres_list))
        .route("/musicgenres", get(items::music_genres_list))
        .route("/artists", get(items::artists_list))
        .route("/artists/albumartists", get(items::artists_list))
        .route("/persons", get(items::empty_query_result))
        .route("/search/hints", get(items::search_hints))
        .route("/playlists", post(items::create_playlist))
        .route("/playlists/{id}/items", get(items::playlist_items).post(items::playlist_add_items).delete(items::playlist_remove_items))
        .route("/audio/{id}/lyrics", get(items::audio_lyrics))
        // Live TV
        .route("/livetv/info", get(items::livetv_info))
        .route("/livetv/channels/{id}", get(items::live_item))
        .route("/livetv/recordings/{id}", get(items::live_item))
        .route("/livetv/channels", get(items::livetv_channels))
        .route("/livetv/recordings", get(items::livetv_recordings))
        .route("/livetv/guideinfo", get(guide::info))
        .route("/livetv/programs", get(guide::programs).post(guide::programs))
        .route("/livetv/programs/{id}", get(items::live_item))
        .route("/livetv/programs/recommended", get(items::empty_query_result))
        // UserData mutations (played / favorite)
        .route("/users/{uid}/playeditems/{id}", post(items::mark_played).delete(items::mark_unplayed))
        .route("/userplayeditems/{id}", post(items::mark_played_short).delete(items::mark_unplayed_short))
        .route("/users/{uid}/favoriteitems/{id}", post(items::mark_favorite).delete(items::unmark_favorite))
        .route("/userfavoriteitems/{id}", post(items::mark_favorite_short).delete(items::unmark_favorite_short))
        // Playback info, video & audio streams, HLS, subtitles, images
        .route("/items/{id}/playbackinfo", get(playback::playback_info).post(playback::playback_info))
        .route("/items/{id}/download", get(playback::download))
        .route("/items/{id}/file", get(playback::download))
        .route("/videos/{id}/stream", get(playback::video_stream))
        .route("/videos/{id}/stream.{ext}", get(playback::video_stream_ext))
        .route("/videos/{id}/master.m3u8", get(playback::video_hls_master))
        .route("/videos/{id}/main.m3u8", get(playback::video_hls_main))
        .route("/videos/{id}/live.m3u8", get(playback::video_hls_master))
        .route("/videos/{id}/hls/{key}/{*file}", get(playback::video_hls_segment))
        .route("/videos/{id}/{ms}/subtitles/{idx}/stream.{fmt}", get(playback::subtitle_stream))
        .route("/videos/{id}/{ms}/subtitles/{idx}/{pos}/stream.{fmt}", get(playback::subtitle_stream_pos))
        .route("/videos/activeencodings", delete(playback::stop_encodings))
        .route("/audio/{id}/stream", get(playback::audio_stream))
        .route("/audio/{id}/stream.{ext}", get(playback::audio_stream_ext))
        .route("/audio/{id}/universal", get(playback::audio_stream))
        .route("/items/{id}/images/{kind}", get(playback::item_image))
        .route("/items/{id}/images/{kind}/{idx}", get(playback::item_image_idx))
        // Sessions & playback reporting
        .route("/socket", get(sessions::socket))
        .route("/websocket", get(sessions::socket))
        .route("/sessions", get(sessions::list))
        .route("/sessions/{id}/command", post(sessions::general))
        .route("/sessions/{id}/command/{name}", post(sessions::named))
        .route("/sessions/{id}/system/{name}", post(sessions::named))
        .route("/sessions/{id}/message", post(sessions::message))
        .route("/sessions/{id}/playing", post(sessions::play))
        .route("/sessions/{id}/playing/{name}", post(sessions::playstate))
        .route("/getutctime", get(syncplay::clock))
        .route("/syncplay/list", get(syncplay::list))
        .route("/syncplay/{action}", get(syncplay::info).post(syncplay::request))
        .route("/sessions/capabilities", post(sessions::capabilities))
        .route("/sessions/capabilities/full", post(sessions::capabilities))
        .route("/sessions/viewing", post(sessions::viewing))
        .route("/sessions/{id}/viewing", post(sessions::display))
        .route("/sessions/playing/ping", post(playback::playing_ping))
        .route("/sessions/playing", post(playback::playing_start))
        .route("/sessions/playing/progress", post(playback::playing_progress))
        .route("/sessions/playing/stopped", post(playback::playing_stopped))
        .with_state(app);

    Router::new().fallback(move |State(app): State<Arc<App>>, mut req: Request| {
        let inner = inner.clone();
        async move {
            if !app.settings().jellyfin {
                return StatusCode::NOT_FOUND.into_response();
            }
            if req.method() == Method::OPTIONS {
                return add_cors(StatusCode::NO_CONTENT.into_response());
            }
            *req.uri_mut() = normalize_uri(req.uri());
            let resp = inner.oneshot(req).await.unwrap_or_else(|e| match e {});
            add_cors(resp)
        }
    })
}

/// Manages the optional dedicated Jellyfin HTTP listener and UDP LAN discovery responder.
/// Starts, stops, or rebinds automatically whenever Settings change.
pub async fn run(app: Arc<App>) {
    let weak = Arc::downgrade(&app);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            let Some(app) = weak.upgrade() else { break };
            app.jellyfin.hub.lock().unwrap().sweep();
        }
    });
    loop {
        let s = app.settings();
        if !s.jellyfin {
            app.jellyfin.set_error(None);
            app.jellyfin.wake.notified().await;
            continue;
        }
        let port = s.jellyfin_port;
        let udp = tokio::spawn(discover_udp(app.clone()));
        if port == 0 {
            app.jellyfin.set_error(None);
            tracing::info!("Jellyfin bridge enabled at /jellyfin");
            app.jellyfin.wake.notified().await;
            udp.abort();
            continue;
        }
        match TcpListener::bind(("0.0.0.0", port)).await {
            Ok(listener) => {
                app.jellyfin.set_error(None);
                tracing::info!("Jellyfin bridge listening on http://0.0.0.0:{port}");
                let svc = router(app.clone()).with_state(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
                tokio::select! {
                    res = axum::serve(listener, svc) => {
                        if let Err(e) = res { tracing::warn!("Jellyfin bridge server error: {e}"); }
                    }
                    _ = app.jellyfin.wake.notified() => {}
                }
            }
            Err(e) => {
                let msg = format!("Could not open port {port}: {e}");
                tracing::warn!("Jellyfin bridge: {msg}");
                app.jellyfin.set_error(Some(msg));
                app.jellyfin.wake.notified().await;
            }
        }
        udp.abort();
    }
}

/// Responds to Jellyfin UDP LAN discovery broadcasts on port 7359 (`who is JellyfinServer?`).
async fn discover_udp(app: Arc<App>) {
    let Ok(sock) = UdpSocket::bind("0.0.0.0:7359").await else {
        tracing::debug!("Jellyfin UDP discovery port 7359 unavailable");
        return;
    };
    let mut buf = [0u8; 512];
    loop {
        let Ok((n, peer)) = sock.recv_from(&mut buf).await else { continue };
        let msg = String::from_utf8_lossy(&buf[..n]);
        if !msg.to_ascii_lowercase().contains("who is jellyfinserver") { continue; }
        let s = app.settings();
        if !s.jellyfin { continue; }
        let reply = json!({
            "Address": auth::local_address(&app),
            "Id": ids::server_id(&app),
            "Name": s.name,
            "EndpointAddress": null
        });
        let _ = sock.send_to(reply.to_string().as_bytes(), peer).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use serde_json::Value;
    use ids::Id;

    pub(super) async fn test_app(enabled: bool) -> Arc<App> {
        let dir = std::env::temp_dir().join(format!("mako-jf-{}", crate::app::random_id(10)));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = crate::app::Config { data: dir, port: 8470, tls_port: 8471, ffmpeg: "ffmpeg".into(), ffprobe: "ffprobe".into(), comskip: String::new() };
        let app = App::new(cfg).await.unwrap();
        let mut s = app.settings();
        s.jellyfin = enabled;
        s.name = "Mako Home".into();
        app.save_settings(s).await.unwrap();
        app
    }

    async fn send(r: &Router, req: Request<Body>) -> (StatusCode, Value) {
        let res = r.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let val = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, val)
    }

    #[tokio::test]
    async fn modern_handshake_on_both_listeners() {
        let app = test_app(true).await;
        let dedicated = router(app.clone()).with_state(app.clone());
        let main = crate::router(app.clone());
        for (r, base) in [(&dedicated, ""), (&main, "/jellyfin")] {
            for prefix in ["", "/Emby", "/MediaBrowser"] {
                let (status, info) = send(r, Request::get(format!("{base}{prefix}/System/Info/Public/")).body(Body::empty()).unwrap()).await;
                assert_eq!(status, StatusCode::OK);
                assert_eq!(info["Version"], "12.4.0");
                assert_eq!(info["ProductName"], "Jellyfin Server");
                assert_eq!(info["StartupWizardCompleted"], true);
            }
            let res = r.clone().oneshot(Request::builder().method(Method::OPTIONS).uri(format!("{base}/Users/Me"))
                .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "authorization,content-type").body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(res.status(), StatusCode::NO_CONTENT);
            assert!(res.headers()[header::ACCESS_CONTROL_ALLOW_HEADERS].to_str().unwrap().to_lowercase().contains("authorization"));
        }
        let _ = std::fs::remove_dir_all(&app.cfg.data);
    }

    #[tokio::test]
    async fn modern_library_and_playback() {
        let app = test_app(true).await;
        sqlx::raw_sql("INSERT INTO users (name, hash, created, download) VALUES ('bob', '', 1000, 0);
            INSERT INTO libraries (name, kind, paths, created) VALUES ('Films', 'movie', '[]', 1000);
            INSERT INTO titles (library_id, kind, key, title, sort, genres, added) VALUES (1, 'movie', 'k', 'Arrival', 'arrival', '[\"Sci-Fi\"]', 1000);")
            .execute(&app.db).await.unwrap();
        let path = app.cfg.data.join("movie.mp4");
        std::fs::write(&path, b"0123456789").unwrap();
        let probe = crate::probe::Probe { duration: 3600.0, kbps: 8000, video: Some(crate::probe::Video { codec: "h264".into(), ..Default::default() }), ..Default::default() };
        sqlx::query("INSERT INTO files (library_id, path, title_id, size, mtime, duration, probe, added) VALUES (1, ?, 1, 10, 1000, 3600, ?, 1000)")
            .bind(path.to_str().unwrap()).bind(serde_json::to_string(&probe).unwrap()).execute(&app.db).await.unwrap();
        let origin = crate::auth::Origin { ip: [127,0,0,1].into(), local: true, secure: false };
        let (token, _) = crate::auth::create_session(&app, 1, "TV", "tv", origin).await.unwrap();
        let r = crate::router(app.clone());
        let id = Id::Movie(1).encode();
        let request = |method: Method, path: &str| Request::builder().method(method).uri(format!("/jellyfin{path}"))
            .header(header::AUTHORIZATION, format!(r#"MediaBrowser Client="TV", DeviceId="abc", Token="{token}""#));
        let get = |path: &str| send(&r, request(Method::GET, path).body(Body::empty()).unwrap());
        let post = |path: &str, body: Value| send(&r, request(Method::POST, path).header(header::CONTENT_TYPE, "application/json").body(Body::from(body.to_string())).unwrap());
        let (status, info) = get("/System/Info").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(info["Version"], "12.4.0");
        let (_, root) = get("/Items/Root").await;
        assert_eq!(root["Type"], "UserRootFolder");
        let (_, views) = get("/UserViews").await;
        assert_eq!(views["Items"][0]["MediaType"], "Unknown");
        assert_eq!(get("/UserViews/GroupingOptions").await.1[0]["Id"], views["Items"][0]["Id"]);
        let (_, children) = get(&format!("/Items?parentId={}", root["Id"].as_str().unwrap())).await;
        assert_eq!(children, views);
        let (_, parents) = get(&format!("/Items/{id}/Ancestors")).await;
        assert_eq!(parents[0], views["Items"][0]);
        assert_eq!(parents[1], root);
        let (_, filters) = get("/Items/Filters2").await;
        assert_eq!(filters["Genres"][0]["Name"], "Sci-Fi");
        let genre = filters["Genres"][0]["Id"].as_str().unwrap();
        assert_eq!(get(&format!("/Items?genreIds={genre}")).await.1["TotalRecordCount"], 1);
        assert_eq!(get("/Items?genreIds=unmatched").await.1["TotalRecordCount"], 0);
        let (_, data) = post(&format!("/UserItems/{id}/UserData"), json!({"PlaybackPositionTicks": 300000000, "IsFavorite": true})).await;
        assert_eq!(data["ItemId"], id);
        assert_eq!(data["IsFavorite"], true);
        assert_eq!(data["PlaybackPositionTicks"], 300000000);
        assert_eq!(get(&format!("/UserItems/{id}/UserData")).await.1, data);
        assert_eq!(get("/UserItems/Resume").await.1["Items"][0]["Id"], id);
        let (_, rating) = post(&format!("/UserItems/{id}/Rating?likes=false"), json!({})).await;
        assert_eq!(rating["Likes"], false);
        assert_eq!(rating["IsFavorite"], true);
        let (_, cleared) = send(&r, request(Method::DELETE, &format!("/UserItems/{id}/Rating")).body(Body::empty()).unwrap()).await;
        assert_eq!(cleared, data);
        let (_, pb) = post(&format!("/Items/{id}/PlaybackInfo"), json!({"maxStreamingBitrate": 2000000, "StartTimeTicks": 300000000, "AudioStreamIndex": 1})).await;
        let src = &pb["MediaSources"][0];
        assert_eq!(src["SupportsDirectPlay"], false);
        assert_eq!(src["MediaStreams"][0]["IsForced"], false);
        let url = src["TranscodingUrl"].as_str().unwrap();
        for part in ["VideoBitrate=2000000", "StartTimeTicks=300000000", "AudioStreamIndex=1"] { assert!(url.contains(part)); }
        assert_eq!(post("/Sessions/Playing/Ping?playSessionId=abc", json!({})).await.0, StatusCode::NO_CONTENT);
        for route in ["File", "Download"] {
            assert_eq!(get(&format!("/Items/{id}/{route}")).await.0, StatusCode::FORBIDDEN);
        }
        let subtitle = format!("/Videos/{id}/{id}/Subtitles/1/Stream.vtt");
        assert_eq!(send(&r, Request::get(format!("/jellyfin{subtitle}")).body(Body::empty()).unwrap()).await.0, StatusCode::UNAUTHORIZED);
        let res = r.clone().oneshot(request(Method::GET, &format!("/Videos/{id}/stream.mp4")).header(header::RANGE, "bytes=2-4").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(res.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(&to_bytes(res.into_body(), 10).await.unwrap()[..], b"234");
        sqlx::query("UPDATE users SET libraries = '[]'").execute(&app.db).await.unwrap();
        assert_eq!(post(&format!("/UserItems/{id}/UserData"), json!({"IsFavorite":false})).await.0, StatusCode::NOT_FOUND);
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM mylist").fetch_one(&app.db).await.unwrap(), 1);
        let _ = std::fs::remove_dir_all(&app.cfg.data);
    }

    #[tokio::test]
    #[ignore = "requires ffmpeg with libx264 and ffprobe"]
    async fn hls_over_http() {
        let app = test_app(true).await;
        let path = app.cfg.data.join("test.mp4");
        let status = tokio::process::Command::new(&app.cfg.ffmpeg)
            .args(["-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=160x90:rate=24",
                "-t", "8", "-c:v", "libx264", "-g", "24", "-pix_fmt", "yuv420p"])
            .arg(&path).status().await.unwrap();
        assert!(status.success());
        let probe = crate::probe::file(&app.cfg.ffprobe, &path).await.unwrap();
        sqlx::raw_sql("INSERT INTO users (name, hash, created) VALUES ('alice', '', 1000);
            INSERT INTO libraries (name, kind, paths, created) VALUES ('Films', 'movie', '[]', 1000);
            INSERT INTO titles (library_id, kind, key, title, sort, added) VALUES (1, 'movie', 'k', 'Clip', 'clip', 1000);")
            .execute(&app.db).await.unwrap();
        sqlx::query("INSERT INTO files (library_id, path, title_id, size, mtime, duration, probe, added) VALUES (1, ?, 1, ?, 1000, 8, ?, 1000)")
            .bind(path.to_str().unwrap()).bind(path.metadata().unwrap().len() as i64).bind(serde_json::to_string(&probe).unwrap()).execute(&app.db).await.unwrap();
        let origin = crate::auth::Origin { ip: [127,0,0,1].into(), local: true, secure: false };
        let (token, _) = crate::auth::create_session(&app, 1, "TV", "tv", origin).await.unwrap();
        let (other, _) = crate::auth::create_session(&app, 1, "Phone", "phone", origin).await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/jellyfin", listener.local_addr().unwrap());
        let r = crate::router(app.clone());
        let server = tokio::spawn(async move { axum::serve(listener, r).await.unwrap(); });
        let client = reqwest::Client::new();
        let id = Id::Movie(1).encode();
        let pb: Value = client.post(format!("{base}/Items/{id}/PlaybackInfo"))
            .header("X-Emby-Token", &token).json(&json!({"EnableDirectPlay":false, "AllowVideoStreamCopy":false}))
            .send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
        let url = pb["MediaSources"][0]["TranscodingUrl"].as_str().unwrap();
        let master = client.get(format!("{base}{url}")).send().await.unwrap().error_for_status().unwrap().text().await.unwrap();
        let media = master.lines().last().unwrap();
        let ps = pb["PlaySessionId"].as_str().unwrap();
        assert!(!media.contains(ps) && !media.contains(&token));
        let media_url = format!("{base}/Videos/{id}/{media}");
        let main = client.get(format!("{base}/Videos/{id}/main.m3u8?PlaySessionId={ps}"))
            .header("X-Emby-Token", &token).send().await.unwrap().error_for_status().unwrap();
        assert_eq!(main.url().as_str(), media_url);
        let playlist = main.text().await.unwrap();
        let segment = playlist.lines().find(|line| line.ends_with(".m4s")).unwrap();
        let stop = format!("{base}/Videos/ActiveEncodings?playSessionId={ps}");
        client.delete(&stop).header("X-Emby-Token", &other).send().await.unwrap().error_for_status().unwrap();
        for name in ["init.mp4", segment] {
            let url = media_url.replace("index.m3u8", name);
            let res = client.get(url).send().await.unwrap().error_for_status().unwrap();
            assert!(!res.bytes().await.unwrap().is_empty());
        }
        client.delete(&stop).header("X-Emby-Token", &token).send().await.unwrap().error_for_status().unwrap();
        assert_eq!(client.get(media_url).send().await.unwrap().status(), StatusCode::NOT_FOUND);
        server.abort();
        let _ = std::fs::remove_dir_all(&app.cfg.data);
    }

    #[tokio::test]
    async fn guide_uses_channel_and_time_filters() {
        let app = test_app(true).await;
        sqlx::raw_sql("INSERT INTO users (name, hash, created) VALUES ('bob', '', 1);
            INSERT INTO sources (kind, name, url) VALUES ('guide', 'Guide', '');
            INSERT INTO guide_channels (source_id, xid, names) VALUES (1, 'tv', '[]');
            INSERT INTO channels (id, source_id, ord, num, name, url, guide) VALUES
                ('abc000000000', 1, 1, 1, 'First', '', 1), ('abc000000001', 1, 2, 2, 'Second', '', 1);
            INSERT INTO programmes (ch, start, stop, title, sub, descr, genre, icon) VALUES
                (1, 1000, 2000, 'Weather', '', '', 'news', ''), (1, 2000, 3000, 'Match', '', '', 'sports', '');")
            .execute(&app.db).await.unwrap();
        let origin = crate::auth::Origin { ip: [127,0,0,1].into(), local: true, secure: false };
        let (token, _) = crate::auth::create_session(&app, 1, "TV", "tv", origin).await.unwrap();
        let r = router(app.clone()).with_state(app.clone());
        let get = |path: &str| send(&r, Request::get(path).header("X-Emby-Token", &token).body(Body::empty()).unwrap());
        let first = Id::Channel("abc000000000".into()).encode();
        assert_eq!(get("/LiveTv/GuideInfo").await.1["EndDate"], ids::iso_time(3000));
        assert_eq!(get(&format!("/LiveTv/Channels/{first}")).await.1["Name"], "First");
        let (_, programs) = get(&format!("/LiveTv/Programs?channelIds={first}&minEndDate={}", ids::iso_time(2001))).await;
        assert_eq!(programs["TotalRecordCount"], 1);
        let program = &programs["Items"][0];
        assert_eq!(program["Name"], "Match");
        assert_eq!(program["ChannelId"], first);
        assert_eq!(get(&format!("/LiveTv/Programs/{}", program["Id"].as_str().unwrap())).await.1, *program);
        let (_, by_body) = send(&r, Request::post("/LiveTv/Programs").header("X-Emby-Token", &token)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"ChannelIds": [first], "IsSports": true}).to_string())).unwrap()).await;
        assert_eq!(by_body, programs);
        sqlx::query("UPDATE users SET live = 0").execute(&app.db).await.unwrap();
        assert_eq!(get("/LiveTv/Programs").await.0, StatusCode::FORBIDDEN);
        let _ = std::fs::remove_dir_all(&app.cfg.data);
    }

    #[tokio::test]
    async fn music_browsing_and_device_profile() {
        let app = test_app(true).await;
        sqlx::raw_sql("INSERT INTO users (name, hash, created) VALUES ('bob', '', 1);
            INSERT INTO libraries (name, kind, paths, created) VALUES ('Music', 'music', '[]', 1);
            INSERT INTO music_artists (library_id, key, name, sort, added) VALUES (1, 'a', 'Artist', 'artist', 1);
            INSERT INTO albums (library_id, artist_id, key, title, sort, added) VALUES (1, 1, 'b', 'Album', 'album', 1);
            INSERT INTO tracks (library_id, album_id, path, size, mtime, tags, title, sort, duration, format, kbps, rate, bits, channels, added)
                VALUES (1, 1, '/track.flac', 1, 1, '{}', 'Track', 'track', 180, 'flac', 900, 44100, 16, 2, 1);")
            .execute(&app.db).await.unwrap();
        let origin = crate::auth::Origin { ip: [127,0,0,1].into(), local: true, secure: false };
        let (token, _) = crate::auth::create_session(&app, 1, "Phone", "phone", origin).await.unwrap();
        let r = router(app.clone()).with_state(app.clone());
        for (parent, child) in [(Id::Artist(1), Id::Album(1)), (Id::Album(1), Id::Track(1))] {
            let (_, result) = send(&r, Request::get(format!("/Items?ParentId={}&api_key={token}", parent.encode())).body(Body::empty()).unwrap()).await;
            assert_eq!(result["TotalRecordCount"], 1);
            assert_eq!(result["Items"][0]["Id"], child.encode());
        }
        for (formats, supported) in [("mp3", false), ("mp3,flac", true)] {
            let (_, pb) = send(&r, Request::post(format!("/Items/{}/PlaybackInfo", Id::Track(1).encode()))
                .header(header::AUTHORIZATION, format!("MediaBrowser Token=\"{token}\""))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({"DeviceProfile": {"DirectPlayProfiles": [{"Type":"Audio","Container":formats}]}}).to_string())).unwrap()).await;
            let source = &pb["MediaSources"][0];
            assert_eq!(source["SupportsDirectPlay"], supported);
            assert_eq!(source["TranscodingContainer"], "mp3");
        }
        let _ = std::fs::remove_dir_all(&app.cfg.data);
    }

    #[test]
    fn id_roundtrip() {
        for id in [
            Id::User(42),
            Id::Library(7),
            Id::Movie(12345),
            Id::Series(99),
            Id::Season(99, 2),
            Id::Episode(555),
            Id::Artist(11),
            Id::Album(22),
            Id::Track(33),
            Id::BoxSet(4),
            Id::Playlist(8),
            Id::Recording(3),
            Id::Channel("abcd00000000".into()),
            Id::Program("abcd00000000".into(), 1234),
            Id::Virtual(1),
        ] {
            let s = id.encode();
            assert_eq!(s.len(), 32, "must be 32-char hex guid: {s}");
            assert_eq!(Id::decode(&s), Some(id.clone()));
            // Dashed uppercase UUID form must also decode
            let dashed = format!("{}-{}-{}-{}-{}", &s[0..8], &s[8..12], &s[12..16], &s[16..20], &s[20..32]).to_uppercase();
            assert_eq!(Id::decode(&dashed), Some(id));
        }
    }

    #[test]
    fn parses_mediabrowser_header() {
        let mut h = axum::http::HeaderMap::new();
        h.insert("x-emby-authorization", HeaderValue::from_static(r#"MediaBrowser Client="Swiftfin", Device="Apple TV", DeviceId="abc-123", Version="1.2.0", Token="secret_tok""#));
        let c = auth::parse_auth_header(&h);
        assert_eq!(c.client, "Swiftfin");
        assert_eq!(c.device, "Apple TV");
        assert_eq!(c.device_id, "abc-123");
        assert_eq!(c.version, "1.2.0");
        assert_eq!(c.token.as_deref(), Some("secret_tok"));
    }

    #[tokio::test]
    async fn disabled_bridge_returns_404() {
        let app = test_app(false).await;
        let r = router(app.clone()).with_state(app.clone());
        let (st, _) = send(&r, Request::get("/System/Info/Public").body(Body::empty()).unwrap()).await;
        assert_eq!(st, StatusCode::NOT_FOUND);
        let _ = std::fs::remove_dir_all(&app.cfg.data);
    }

    #[tokio::test]
    async fn auth_views_items_and_progress_flow() {
        let app = test_app(true).await;
        // Seed user, library, movie, show, episode, and file
        use argon2::{Argon2, PasswordHasher, password_hash::{SaltString, rand_core::OsRng}};
        let hash = Argon2::default().hash_password(b"secret123", &SaltString::generate(&mut OsRng)).unwrap().to_string();
        let uid = sqlx::query("INSERT INTO users (name, hash, admin, hue, created) VALUES ('alice', ?, 1, 200, 1000)")
            .bind(hash).execute(&app.db).await.unwrap().last_insert_rowid();
        let lib_m = sqlx::query("INSERT INTO libraries (name, kind, paths, created) VALUES ('Movies', 'movie', '[\"/movies\"]', 1000)")
            .execute(&app.db).await.unwrap().last_insert_rowid();
        let lib_s = sqlx::query("INSERT INTO libraries (name, kind, paths, created) VALUES ('Shows', 'show', '[\"/shows\"]', 1000)")
            .execute(&app.db).await.unwrap().last_insert_rowid();
        let mid = sqlx::query("INSERT INTO titles (library_id, kind, key, title, sort, year, overview, genres, added) VALUES (?, 'movie', 'k1', 'Arrival', 'arrival', 2016, 'Linguist meets aliens', '[\"Sci-Fi\"]', 1000)")
            .bind(lib_m).execute(&app.db).await.unwrap().last_insert_rowid();
        let probe = serde_json::to_string(&crate::probe::Probe { duration: 6960.0, kbps: 8000, format: "mov,mp4".into(), video: Some(crate::probe::Video { codec: "h264".into(), width: 1920, height: 1080, bits: 8, ..Default::default() }), ..Default::default() }).unwrap();
        sqlx::query("INSERT INTO files (library_id, path, title_id, size, mtime, duration, probe, added) VALUES (?, '/movies/arrival.mp4', ?, 1000000, 1000, 6960.0, ?, 1000)")
            .bind(lib_m).bind(mid).bind(&probe).execute(&app.db).await.unwrap();
        let sid = sqlx::query("INSERT INTO titles (library_id, kind, key, title, sort, year, overview, genres, added) VALUES (?, 'show', 'k2', 'Severance', 'severance', 2022, 'Work life split', '[\"Drama\"]', 1000)")
            .bind(lib_s).execute(&app.db).await.unwrap().last_insert_rowid();
        let eid = sqlx::query("INSERT INTO episodes (title_id, season, number, name, overview, added) VALUES (?, 1, 1, 'Good News About Hell', 'Pilot', 1000)")
            .bind(sid).execute(&app.db).await.unwrap().last_insert_rowid();
        sqlx::query("INSERT INTO files (library_id, path, title_id, episode_id, size, mtime, duration, probe, added) VALUES (?, '/shows/s01e01.mkv', ?, ?, 500000, 1000, 3400.0, ?, 1000)")
            .bind(lib_s).bind(sid).bind(eid).bind(&probe).execute(&app.db).await.unwrap();

        let r = router(app.clone()).with_state(app.clone());

        // 1. Public server info (PascalCase and /emby prefix)
        let (st, info) = send(&r, Request::get("/System/Info/Public").body(Body::empty()).unwrap()).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(info["ServerName"], "Mako Home");
        assert_eq!(info["Version"], auth::JF_VERSION);
        let (st, _) = send(&r, Request::get("/emby/System/Info/Public").body(Body::empty()).unwrap()).await;
        assert_eq!(st, StatusCode::OK);

        // 2. AuthenticateByName
        let (st, auth_res) = send(&r, Request::post("/Users/AuthenticateByName")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-emby-authorization", r#"MediaBrowser Client="Swiftfin", Device="iPhone", DeviceId="dev1", Version="1.0""#)
            .body(Body::from(r#"{"Username":"alice","Pw":"secret123"}"#)).unwrap()).await;
        assert_eq!(st, StatusCode::OK);
        let token = auth_res["AccessToken"].as_str().unwrap().to_string();
        let jf_uid = auth_res["User"]["Id"].as_str().unwrap().to_string();
        assert_eq!(jf_uid, Id::User(uid).encode());

        // 3. Views
        let (st, views) = send(&r, Request::get(format!("/Users/{jf_uid}/Views"))
            .header("x-emby-token", &token).body(Body::empty()).unwrap()).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(views["TotalRecordCount"], 2);

        // 4. Query Movies inside Movies library
        let movie_lib_guid = Id::Library(lib_m).encode();
        let (st, items_res) = send(&r, Request::get(format!("/Users/{jf_uid}/Items?ParentId={movie_lib_guid}&IncludeItemTypes=Movie"))
            .header("x-emby-token", &token).body(Body::empty()).unwrap()).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(items_res["TotalRecordCount"], 1);
        assert_eq!(items_res["Items"][0]["Name"], "Arrival");
        let movie_guid = items_res["Items"][0]["Id"].as_str().unwrap().to_string();

        // 5. PlaybackInfo
        let (st, pb) = send(&r, Request::post(format!("/Items/{movie_guid}/PlaybackInfo"))
            .header("x-emby-token", &token).header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}")).unwrap()).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(pb["MediaSources"].as_array().unwrap().len(), 1);
        assert!(pb["MediaSources"][0]["TranscodingUrl"].as_str().unwrap().contains("master.m3u8"));

        // 6. Report playback progress -> appears in /Items/Resume
        let ticks = ids::secs_to_ticks(1200.0);
        let (st, _) = send(&r, Request::post("/Sessions/Playing/Progress")
            .header("x-emby-token", &token).header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "ItemId": movie_guid, "PositionTicks": ticks }).to_string())).unwrap()).await;
        assert_eq!(st, StatusCode::NO_CONTENT);
        let (st, resume) = send(&r, Request::get(format!("/Users/{jf_uid}/Items/Resume"))
            .header("x-emby-token", &token).body(Body::empty()).unwrap()).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(resume["TotalRecordCount"], 1);
        assert_eq!(resume["Items"][0]["UserData"]["PlaybackPositionTicks"], ticks);

        // 7. Show Seasons & Episodes
        let show_guid = Id::Series(sid).encode();
        let (st, seasons) = send(&r, Request::get(format!("/Shows/{show_guid}/Seasons"))
            .header("x-emby-token", &token).body(Body::empty()).unwrap()).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(seasons["TotalRecordCount"], 1);
        let (st, eps) = send(&r, Request::get(format!("/Shows/{show_guid}/Episodes"))
            .header("x-emby-token", &token).body(Body::empty()).unwrap()).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(eps["Items"][0]["Name"], "Good News About Hell");

        // 8. Mark Favorite & Mark Played
        let (st, fav) = send(&r, Request::post(format!("/Users/{jf_uid}/FavoriteItems/{movie_guid}"))
            .header("x-emby-token", &token).body(Body::empty()).unwrap()).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(fav["IsFavorite"], true);
        let (st, played) = send(&r, Request::post(format!("/Users/{jf_uid}/PlayedItems/{movie_guid}"))
            .header("x-emby-token", &token).body(Body::empty()).unwrap()).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(played["Played"], true);

        // 9. A library with both movies and shows has no type, and lists both
        let both = sqlx::query("INSERT INTO libraries (name, kind, paths, created) VALUES ('Everything', 'mixed', '[\"/both\"]', 1000)").execute(&app.db).await.unwrap().last_insert_rowid();
        sqlx::query("UPDATE titles SET library_id = ?").bind(both).execute(&app.db).await.unwrap();
        let (_, views) = send(&r, Request::get(format!("/Users/{jf_uid}/Views")).header("x-emby-token", &token).body(Body::empty()).unwrap()).await;
        let view = views["Items"].as_array().unwrap().iter().find(|v| v["Name"] == "Everything").unwrap();
        assert!(view.get("CollectionType").is_none());
        for (kinds, n) in [("", 2), ("&IncludeItemTypes=Movie", 1), ("&IncludeItemTypes=Series", 1), ("&IncludeItemTypes=Movie,Series&Recursive=true", 2)] {
            let (_, items) = send(&r, Request::get(format!("/Users/{jf_uid}/Items?ParentId={}{kinds}", Id::Library(both).encode())).header("x-emby-token", &token).body(Body::empty()).unwrap()).await;
            assert_eq!(items["TotalRecordCount"], n, "{kinds}");
        }

        let _ = std::fs::remove_dir_all(&app.cfg.data);
    }
}
