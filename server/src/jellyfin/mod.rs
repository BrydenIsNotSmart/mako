//! Optional Jellyfin-compatible API bridge so Jellyfin clients and third-party apps
//! (Swiftfin, Infuse, VidHub, Findroid, Finamp, Symfonium, Kodi, etc.) can connect to Mako.
mod auth;
mod ids;
mod items;
mod playback;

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
    /// Maps lowercase Jellyfin `PlaySessionId` -> Mako `Play.id`.
    sessions: Mutex<HashMap<String, String>>,
    /// Error binding the dedicated Jellyfin port, if any.
    error: Mutex<Option<String>>,
    /// Signalled when `settings.jellyfin` or `settings.jellyfin_port` changes.
    pub wake: tokio::sync::Notify,
}

impl Bridge {
    pub fn error(&self) -> Option<String> { self.error.lock().unwrap().clone() }
    fn set_error(&self, e: Option<String>) { *self.error.lock().unwrap() = e; }
    pub(crate) fn bind_session(&self, ps_id: &str, mako_id: &str) {
        let mut m = self.sessions.lock().unwrap();
        if m.len() > 256 { m.clear(); }
        m.insert(ps_id.to_ascii_lowercase(), mako_id.to_string());
    }
    pub(crate) fn mako_id(&self, ps_id: &str) -> Option<String> {
        self.sessions.lock().unwrap().get(&ps_id.to_ascii_lowercase()).cloned()
    }
    pub(crate) fn take_session(&self, ps_id: &str) -> Option<String> {
        self.sessions.lock().unwrap().remove(&ps_id.to_ascii_lowercase())
    }
}

/// Normalizes Jellyfin paths: strips optional `/emby` prefix, trims trailing slash,
/// and lowercases the path while preserving the query string.
fn normalize_uri(uri: &Uri) -> Uri {
    let raw_path = uri.path();
    let lower = raw_path.to_ascii_lowercase();
    let stripped = lower.strip_prefix("/emby").unwrap_or(&lower);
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
    h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("*"));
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
        .route("/items/filters2", get(items::filters))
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
        .route("/livetv/channels", get(items::livetv_channels))
        .route("/livetv/recordings", get(items::livetv_recordings))
        .route("/livetv/programs", get(items::empty_query_result).post(items::empty_query_result))
        .route("/livetv/programs/recommended", get(items::empty_query_result))
        // UserData mutations (played / favorite)
        .route("/users/{uid}/playeditems/{id}", post(items::mark_played).delete(items::mark_unplayed))
        .route("/userplayeditems/{id}", post(items::mark_played_short).delete(items::mark_unplayed_short))
        .route("/users/{uid}/favoriteitems/{id}", post(items::mark_favorite).delete(items::unmark_favorite))
        .route("/userfavoriteitems/{id}", post(items::mark_favorite_short).delete(items::unmark_favorite_short))
        // Playback info, video & audio streams, HLS, subtitles, images
        .route("/items/{id}/playbackinfo", get(playback::playback_info).post(playback::playback_info))
        .route("/items/{id}/download", get(playback::video_stream))
        .route("/videos/{id}/stream", get(playback::video_stream))
        .route("/videos/{id}/stream.{ext}", get(playback::video_stream_ext))
        .route("/videos/{id}/master.m3u8", get(playback::video_hls_master))
        .route("/videos/{id}/main.m3u8", get(playback::video_hls_main))
        .route("/videos/{id}/live.m3u8", get(playback::video_hls_master))
        .route("/videos/{id}/hls/{mako_id}/{*file}", get(playback::video_hls_segment))
        .route("/videos/{id}/{ms}/subtitles/{idx}/stream.{fmt}", get(playback::subtitle_stream))
        .route("/videos/{id}/{ms}/subtitles/{idx}/{pos}/stream.{fmt}", get(playback::subtitle_stream_pos))
        .route("/videos/activeencodings", delete(playback::stop_encodings))
        .route("/audio/{id}/stream", get(playback::audio_stream))
        .route("/audio/{id}/stream.{ext}", get(playback::audio_stream_ext))
        .route("/audio/{id}/universal", get(playback::audio_stream))
        .route("/items/{id}/images/{kind}", get(playback::item_image))
        .route("/items/{id}/images/{kind}/{idx}", get(playback::item_image_idx))
        // Sessions & playback reporting
        .route("/sessions", get(playback::sessions_list))
        .route("/sessions/capabilities", post(auth::ok_no_content))
        .route("/sessions/capabilities/full", post(auth::ok_no_content))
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

    async fn test_app(enabled: bool) -> Arc<App> {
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
