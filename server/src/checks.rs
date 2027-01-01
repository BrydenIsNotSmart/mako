//! Whole requests against a server with a small library: who may see what, and that nothing gets lost.
use std::{net::SocketAddr, sync::Arc};

use axum::{Router, body::{Body, to_bytes}, extract::ConnectInfo, http::{Request, StatusCode, header}};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::app::{App, Config, now, random_id, sha};

struct Lab { app: Arc<App>, web: Router }
impl Drop for Lab { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.app.cfg.data); } }
const HOME: &str = "192.168.1.20";
const AWAY: &str = "203.0.113.9";
/// The owner is `boss`. `kid` may open library 2 and nothing rated above 7.
async fn lab() -> Lab {
    let dir = std::env::temp_dir().join(format!("mako-check-{}", random_id(10))); std::fs::create_dir_all(&dir).unwrap();
    let app = App::new(Config { data: dir, port: 8470, tls_port: 8471, ffmpeg: "ffmpeg".into(), ffprobe: "ffprobe".into(), comskip: String::new() }).await.unwrap();
    let mut s = app.settings(); s.jellyfin = true; app.save_settings(s).await.unwrap();
    for q in ["INSERT INTO users (id, name, hash, admin, hue, created) VALUES (1, 'boss', '', 1, 0, 0), (2, 'ann', '', 0, 0, 0)",
        "INSERT INTO users (id, name, hash, admin, hue, created, max_age, libraries) VALUES (3, 'kid', '', 0, 0, 0, 7, '[2]')",
        "INSERT INTO libraries (id, name, kind, paths, created) VALUES (1, 'Films', 'movie', '[\"/private/films\"]', 0), (2, 'Shows', 'show', '[\"/private/shows\"]', 0), (3, 'Songs', 'music', '[\"/private/songs\"]', 0)",
        "INSERT INTO titles (id, library_id, kind, key, title, sort, year, genres, poster, set_key, provider, provider_id, runtime, age, added) VALUES (1, 1, 'movie', 'a', 'Alpha', 'alpha', 1999, '[\"Drama\"]', 'art:00000000000000000000000000000001', 'tmdb:9', 'tmdb', '11', 100, 16, 1), (2, 1, 'movie', 'b', 'Beta', 'beta', 2001, '[]', NULL, 'tmdb:9', 'tmdb', '12', NULL, 16, 2)",
        "INSERT INTO titles (id, library_id, kind, key, title, sort, year, runtime, age, added) VALUES (3, 2, 'show', 'c', 'Gamma', 'gamma', 2010, 30, 0, 3), (4, 2, 'show', 'd', 'Delta', 'delta', 2011, 30, 0, 4)",
        "INSERT INTO episodes (id, title_id, season, number, name, added) VALUES (1, 3, 1, 1, 'One', 0), (2, 3, 1, 2, 'Two', 0), (3, 4, 1, 1, 'Only', 0), (4, 4, 0, 1, 'Special', 0)",
        "INSERT INTO files (id, library_id, path, title_id, episode_id, size, mtime, duration, probe, added) VALUES (1, 1, '/private/films/alpha.mkv', 1, NULL, 1, 1, 6000, '{}', 0), (2, 1, '/private/films/beta.mkv', 2, NULL, 1, 1, 5400, '{}', 0), (3, 2, '/private/shows/1.mkv', 3, 1, 1, 1, 1800, '{}', 0), (4, 2, '/private/shows/2.mkv', 3, 2, 1, 1, 1800, '{}', 0)",
        "INSERT INTO progress (user_id, kind, item_id, position, duration, watched, updated) VALUES (1, 'movie', 1, 0, 6000, 1, 10), (1, 'episode', 1, 0, 1800, 1, 5), (1, 'episode', 3, 0, 1800, 1, 5)",
    ] { sqlx::query(q).execute(&app.db).await.unwrap(); }
    sqlx::query("INSERT INTO collections (id, key, name, overview, parts, refreshed) VALUES (1, 'tmdb:9', 'The letters', '', ?, 0)").bind(json!([
        { "tmdb": 11, "title": "Alpha", "date": "1999-01-01", "poster": null, "overview": "" }, { "tmdb": 12, "title": "Beta", "date": "2001-01-01", "poster": null, "overview": "" }, { "tmdb": 13, "title": "Omega", "date": "2999-01-01", "poster": null, "overview": "" }]).to_string()).execute(&app.db).await.unwrap();
    for (id, t) in [(1, "boss"), (2, "ann"), (3, "kid")] { sqlx::query("INSERT INTO sessions (id, token, user_id, device, platform, ip, created, seen) VALUES (?, ?, ?, 'x', 'web', '', ?, ?)").bind(id).bind(sha(t)).bind(id).bind(now()).bind(now()).execute(&app.db).await.unwrap(); }
    Lab { web: crate::router(app.clone()), app }
}
impl Lab {
    async fn raw(&self, from: &str, who: &str, method: &str, path: &str, body: Value) -> (StatusCode, Vec<u8>) {
        let mut r = Request::builder().method(method).uri(path).header(header::CONTENT_TYPE, "application/json");
        if !who.is_empty() { r = if path.starts_with("/jellyfin") { r.header("x-emby-token", who) } else { r.header(header::AUTHORIZATION, format!("Bearer {who}")) }; }
        let mut r = r.body(Body::from(if body.is_null() { String::new() } else { body.to_string() })).unwrap();
        r.extensions_mut().insert(ConnectInfo::<SocketAddr>(format!("{from}:5000").parse().unwrap()));
        let r = self.web.clone().oneshot(r).await.unwrap(); (r.status(), to_bytes(r.into_body(), usize::MAX).await.unwrap().to_vec())
    }
    async fn ask(&self, who: &str, method: &str, path: &str, body: Value) -> (StatusCode, Value) { let (s, b) = self.raw(HOME, who, method, path, body).await; (s, serde_json::from_slice(&b).unwrap_or(Value::Null)) }
    async fn get(&self, who: &str, path: &str) -> Value { let (s, v) = self.ask(who, "GET", path, Value::Null).await; assert_eq!(s, StatusCode::OK, "{path}: {v}"); v }
    async fn count(&self, q: &str) -> i64 { sqlx::query_scalar(q).fetch_one(&self.app.db).await.unwrap() }
}
fn ids(v: &Value) -> Vec<i64> { v.as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect() }

#[tokio::test] async fn sqlite_has_no_lock_for_everybody() {
    let l = lab().await;
    // Without `.cargo/config.toml` in the folder a build is started from, pages take several times as long with a few people on.
    assert_eq!(l.count("SELECT sqlite_compileoption_used('ENABLE_MEMORY_MANAGEMENT')").await, 0, "build from the root of the repository, or set LIBSQLITE3_FLAGS as .cargo/config.toml does");
}
#[tokio::test] async fn lists_of_titles() {
    let l = lab().await;
    let v = l.get("boss", "/api/titles?kind=movie").await; assert_eq!((ids(&v["items"]), &v["total"]), (vec![1, 2], &json!(2)));
    let v = l.get("boss", "/api/titles?kind=movie&unwatched=true").await; assert_eq!((ids(&v["items"]), &v["total"]), (vec![2], &json!(1)));
    // One show has an episode to go. Of the other only a special is left, which does not count.
    let v = l.get("boss", "/api/titles?kind=show&unwatched=true").await; assert_eq!((ids(&v["items"]), &v["total"]), (vec![3], &json!(1)));
    let v = l.get("boss", "/api/titles?sort=added&limit=2&offset=1").await; assert_eq!((ids(&v["items"]), &v["total"]), (vec![3, 2], &json!(4)));
    let v = l.get("boss", "/api/titles?genre=Drama").await; assert_eq!(ids(&v["items"]), vec![1]);
    let v = l.get("kid", "/api/titles").await; assert_eq!(ids(&v["items"]), vec![4, 3]);
    for q in ["decade=9223372036854775800", "offset=-5&limit=-5", "sort=random"] { l.get("ann", &format!("/api/titles?{q}")).await; }
    for y in ["9223372036854775807", "-9223372036854775808"] { l.get("ann", &format!("/api/me/recap?year={y}")).await; }
}
#[tokio::test] async fn collections_and_what_others_asked_for() {
    let l = lab().await;
    sqlx::query("INSERT INTO requests (user_id, kind, tmdb, title, state, stage, detail, note, created, updated) VALUES (2, 'movie', 13, 'Omega', 'approved', 'problem', 'http://radarr:7878 said no', 'only for you', 0, 0)").execute(&l.app.db).await.unwrap();
    let v = l.get("boss", "/api/collections").await; assert_eq!((v[0]["have"].clone(), v[0]["total"].clone(), v[0]["watched"].clone()), (json!(2), json!(3), json!(1)));
    let one = async |who: &str| l.get(who, "/api/collections/1").await["items"][2]["request"].clone();
    let v = one("boss").await; assert_eq!((v["detail"].as_str(), v["note"].as_str()), (Some("http://radarr:7878 said no"), Some("only for you")));
    let v = one("ann").await; assert_eq!((v["detail"].as_str(), v["note"].as_str()), (Some(""), Some("only for you")));
    let home = l.get("boss", "/api/home").await;
    assert_eq!(ids(&home["rows"].as_array().unwrap().iter().find(|r| r["id"] == "collections").unwrap()["items"]), vec![2]);
    assert_eq!(l.ask("kid", "GET", "/api/collections/1", Value::Null).await.0, StatusCode::NOT_FOUND);
}
#[tokio::test] async fn playlists_say_what_is_in_them() {
    let l = lab().await;
    sqlx::query("INSERT INTO playlists (id, user_id, name, shared, created, updated) VALUES (1, 1, 'Mixed', 1, 0, 0), (2, 1, 'Mine', 0, 0, 0), (3, 1, 'Films only', 1, 0, 0)").execute(&l.app.db).await.unwrap();
    sqlx::query("INSERT INTO playlist_items (playlist_id, ord, kind, item_id) VALUES (1, 1, 'movie', 1), (1, 2, 'movie', 2), (1, 3, 'episode', 1), (3, 1, 'movie', 1)").execute(&l.app.db).await.unwrap();
    let v = l.get("boss", "/api/playlists?kind=episode&id=1").await; let m = v.as_array().unwrap().iter().find(|p| p["id"] == 1).unwrap();
    // Alpha says 100 minutes, Beta's file is 90 long, and an episode is as long as its show says.
    assert_eq!((&m["count"], &m["minutes"], &m["holds"], m["art"].as_array().unwrap().len()), (&json!(3), &json!(220), &json!(true), 1)); assert_eq!(v.as_array().unwrap().len(), 3);
    assert_eq!(m["minutes"], l.get("boss", "/api/playlists/1").await["minutes"]);
    // The kid sees the one episode of the shared list, and not the list of which nothing is left.
    let v = l.get("kid", "/api/playlists").await; assert_eq!((ids(&v), &v[0]["count"]), (vec![1], &json!(1)));
}
#[tokio::test] async fn nothing_is_saved_about_what_someone_cannot_see() {
    let l = lab().await;
    for (path, body) in [("/api/titles/1/list", json!({ "listed": true })), ("/api/watched", json!({ "kind": "movie", "id": 1, "watched": true }))] { assert_eq!(l.ask("kid", "POST", path, body).await.0, StatusCode::NOT_FOUND, "{path}"); }
    assert_eq!(l.count("SELECT (SELECT COUNT(*) FROM mylist) + (SELECT COUNT(*) FROM progress WHERE user_id = 3)").await, 0);
}
#[tokio::test] async fn an_owner_who_is_one_no_longer_loses_downloads() {
    let l = lab().await; let film = l.app.cfg.data.join("alpha.mkv"); std::fs::write(&film, b"film").unwrap();
    sqlx::query("UPDATE users SET admin = 1 WHERE id = 2").execute(&l.app.db).await.unwrap(); sqlx::query("UPDATE files SET path = ? WHERE id = 1").bind(film.to_str().unwrap()).execute(&l.app.db).await.unwrap();
    let take = async || { let (s, v) = l.ask("ann", "POST", "/api/downloads", json!({ "kind": "movie", "id": 1 })).await; assert_eq!(s, StatusCode::OK, "{v}"); v["url"].as_str().unwrap().to_string() };
    let url = take().await; assert_eq!(l.raw(AWAY, "", "GET", &url, Value::Null).await, (StatusCode::OK, b"film".to_vec()));
    assert_eq!(l.ask("boss", "PATCH", "/api/users/2", json!({ "admin": false })).await.0, StatusCode::OK);
    assert_eq!(l.raw(AWAY, "", "GET", &url, Value::Null).await.0, StatusCode::NOT_FOUND);
    // The same goes for a device that is signed out.
    let url = take().await; assert_eq!(l.ask("boss", "DELETE", "/api/devices/2", Value::Null).await.0, StatusCode::OK);
    assert_eq!(l.raw(AWAY, "", "GET", &url, Value::Null).await.0, StatusCode::NOT_FOUND);
}
#[tokio::test] async fn an_old_sign_in_ends() {
    let l = lab().await; l.get("ann", "/api/me").await;
    sqlx::query("UPDATE sessions SET seen = ? WHERE id = 2").bind(now() - 401 * 86400).execute(&l.app.db).await.unwrap();
    assert_eq!(l.ask("ann", "GET", "/api/me", Value::Null).await.0, StatusCode::UNAUTHORIZED);
    crate::auth::forget_unused(&l.app).await.unwrap(); assert_eq!(l.count("SELECT COUNT(*) FROM sessions").await, 2);
}
#[tokio::test] async fn recordings_stay_in_their_library() {
    let l = lab().await; let mut s = l.app.settings(); s.record_shows = 1; l.app.save_settings(s).await.unwrap();
    sqlx::query("INSERT INTO recordings (user_id, channel_id, channel, title, sub, descr, genre, start, stop) VALUES (1, 'c', 'C', 'Secret', '', '', '', 1, ?)").bind(now() + 9000).execute(&l.app.db).await.unwrap();
    sqlx::query("INSERT INTO rules (user_id, channel_id, title) VALUES (1, 'c', 'Secret')").execute(&l.app.db).await.unwrap();
    let v = l.get("boss", "/api/recordings").await; assert_eq!((v["recordings"].as_array().unwrap().len(), v["rules"].as_array().unwrap().len()), (1, 1));
    let v = l.get("kid", "/api/recordings").await; assert_eq!((v["recordings"].as_array().unwrap().len(), v["rules"].as_array().unwrap().len()), (0, 0));
}
#[tokio::test] async fn a_guide_is_taken_over_whole_or_not_at_all() {
    let l = lab().await; let f = l.app.cfg.data.join("guide.xml"); let at = |h: i64| chrono::DateTime::from_timestamp(now() + h * 3600, 0).unwrap().format("%Y%m%d%H%M%S").to_string();
    sqlx::query("INSERT INTO sources (id, kind, name, url) VALUES (1, 'guide', 'G', ?)").bind(format!("file:{}", f.display())).execute(&l.app.db).await.unwrap();
    let shows = |names: &[&str]| names.iter().enumerate().map(|(i, n)| format!(r#"<programme start="{}" channel="one"><title>{n}</title></programme>"#, at(i as i64))).collect::<String>();
    let head = r#"<tv><channel id="one"><display-name>One</display-name></channel><channel id="empty"><display-name>Nothing on</display-name></channel>"#;
    std::fs::write(&f, format!("{head}{}</tv>", shows(&["News", "Weather", "Sport"]))).unwrap(); crate::live::refresh(&l.app, 1).await;
    assert_eq!(l.count("SELECT COUNT(*) FROM programmes").await, 3); assert_eq!(l.count("SELECT COUNT(*) FROM guide_channels").await, 1);
    // One that does not say when it ends runs until the next.
    assert_eq!(l.count("SELECT stop - start FROM programmes WHERE title = 'News'").await, 3600);
    let (ch, count) = (l.count("SELECT id FROM guide_channels").await, "SELECT count FROM sources");
    assert_eq!(l.count(count).await, 3);
    // The same channel keeps its number, or favourites and series would lose it.
    std::fs::write(&f, format!("{head}{}</tv>", shows(&["News", "Film"]))).unwrap(); crate::live::refresh(&l.app, 1).await;
    assert_eq!((l.count("SELECT COUNT(*) FROM programmes").await, l.count("SELECT id FROM guide_channels").await), (2, ch));
    // A damaged one changes nothing.
    std::fs::write(&f, format!("{head}{}<programme start=\"x\" <<", shows(&["Junk"]))).unwrap(); crate::live::refresh(&l.app, 1).await;
    assert_eq!((l.count("SELECT COUNT(*) FROM programmes").await, l.count("SELECT COUNT(*) FROM programmes WHERE title = 'Junk'").await, l.count("SELECT error IS NOT NULL FROM sources").await), (2, 0, 1));
}
#[tokio::test] async fn jellyfin_apps_see_no_more_than_others() {
    let l = lab().await; let id = |tag: u8, n: i64| format!("6d616b6f{tag:02x}000000{n:016x}");
    sqlx::query("INSERT INTO music_artists (id, library_id, key, name, sort, added) VALUES (1, 3, 'a', 'A', 'a', 0)").execute(&l.app.db).await.unwrap();
    sqlx::query("INSERT INTO albums (id, library_id, artist_id, key, title, sort, added) VALUES (1, 3, 1, 'b', 'B', 'b', 0)").execute(&l.app.db).await.unwrap();
    let song = l.app.cfg.data.join("song.mp3"); std::fs::write(&song, b"sound").unwrap();
    sqlx::query("INSERT INTO tracks (id, library_id, album_id, path, title, sort, artist, size, mtime, tags, duration, format, kbps, rate, bits, channels, added) VALUES (1, 3, 1, ?, 'S', 's', 'A', 5, 1, '{}', 1, 'mp3', 128, 44100, 16, 2, 0)").bind(song.to_str().unwrap()).execute(&l.app.db).await.unwrap();
    assert_eq!(l.raw(HOME, "ann", "GET", &format!("/jellyfin/Audio/{}/stream?static=true", id(9, 1)), Value::Null).await, (StatusCode::OK, b"sound".to_vec()));
    // Folders are for the owner.
    let v = l.get("ann", "/jellyfin/Library/VirtualFolders").await; assert!(!v.to_string().contains("/private"));
    let info = format!("/jellyfin/Items/{}/PlaybackInfo", id(3, 1)); let (_, v) = l.ask("ann", "POST", &info, json!({})).await; assert_eq!(v["MediaSources"][0]["Path"], "alpha.mkv");
    let (_, v) = l.ask("boss", "POST", &info, json!({})).await; assert_eq!(v["MediaSources"][0]["Path"], "/private/films/alpha.mkv");
    // Pictures: at home without a sign-in, away with the tag of the item, and never of what somebody may not open.
    let mut p = std::io::Cursor::new(vec![]); image::RgbImage::new(20, 20).write_to(&mut p, image::ImageFormat::Png).unwrap();
    let r = crate::images::keep_bytes(&l.app, p.into_inner()).await.unwrap(); sqlx::query("UPDATE titles SET poster = ? WHERE id = 1").bind(&r).execute(&l.app.db).await.unwrap();
    let v = l.get("ann", &format!("/jellyfin/Items/{}", id(3, 1))).await; let tag = v["ImageTags"]["Primary"].as_str().unwrap().to_string();
    let pic = format!("/jellyfin/Items/{}/Images/Primary", id(3, 1));
    for (from, who, path, want) in [(HOME, "", pic.clone(), 200), (AWAY, "", pic.clone(), 404), (AWAY, "", format!("{pic}?tag={}", &sha(&r)[..16]), 404), (AWAY, "", format!("{pic}?tag={tag}"), 200), (AWAY, "ann", pic.clone(), 200), (HOME, "kid", pic.clone(), 404)] {
        assert_eq!(l.raw(from, who, "GET", &path, Value::Null).await.0.as_u16(), want, "{from} {who} {path}");
    }
    // Playlists take only what somebody can open.
    let (s, v) = l.ask("kid", "POST", "/jellyfin/Playlists", json!({ "Name": "P", "Ids": [id(3, 1), id(6, 1), id(9, 1)], "MediaType": "Video" })).await; assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(l.count("SELECT COUNT(*) FROM playlist_items").await, 1);
}
#[tokio::test] async fn stopping_a_stream_only_halts_that_item() {
    let l = lab().await;
    let probe = serde_json::to_string(&crate::probe::Probe {
        read: crate::probe::READS, format: "mov,mp4,m4a,3gp,3g2,mj2".into(), duration: 100.0, kbps: 1000,
        video: Some(crate::probe::Video { codec: "h264".into(), width: 1920, height: 1080, bits: 8, ..Default::default() }),
        audio: vec![crate::probe::Audio { codec: "aac".into(), channels: 2, default: true, ..Default::default() }],
        ..Default::default()
    }).unwrap();
    for (id, name) in [(1, "alpha.mp4"), (2, "beta.mp4")] {
        let p = l.app.cfg.data.join(name); std::fs::write(&p, b"mp4").unwrap();
        sqlx::query("UPDATE files SET path = ?, probe = ? WHERE id = ?").bind(p.to_str().unwrap()).bind(&probe).bind(id).execute(&l.app.db).await.unwrap();
    }
    let play = async |id: i64| l.ask("ann", "POST", "/api/play", json!({ "kind": "movie", "id": id, "caps": { "containers": ["mp4"], "video": ["h264"], "audio": ["aac"] } })).await;
    let (s, v) = play(1).await; assert_eq!(s, StatusCode::OK, "{v}");
    let pid = v["id"].as_str().unwrap();
    // Owner stops movie 1 on ann's device.
    assert_eq!(l.ask("boss", "POST", &format!("/api/streams/{pid}/end"), json!({ "message": "Stopped" })).await.0, StatusCode::OK);
    // Retrying the stopped movie is blocked with the owner's message.
    let (s, v) = play(1).await; assert_eq!((s, v["error"].as_str()), (StatusCode::FORBIDDEN, Some("Stopped")));
    // Starting a different movie or music on the same device is allowed.
    let (s, v) = play(2).await; assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = l.ask("ann", "POST", "/api/music/play", Value::Null).await; assert_eq!(s, StatusCode::OK, "{v}");
    let lid = v["key"].as_str().unwrap();
    // Stopping music blocks music on that device, without blocking video.
    assert_eq!(l.ask("boss", "POST", &format!("/api/streams/{lid}/end"), json!({})).await.0, StatusCode::OK);
    assert_eq!(l.ask("ann", "POST", "/api/music/play", Value::Null).await.0, StatusCode::FORBIDDEN);
    let (s, v) = play(2).await; assert_eq!(s, StatusCode::OK, "{v}");
}
#[tokio::test] async fn forgiving_search_and_access_control() {
    let l = lab().await;
    for q in [
        "INSERT INTO titles (id, library_id, kind, key, title, sort, year, rating, overview, age, added) VALUES (10, 1, 'movie', 'dune|1984', 'Dune', 'dune', 1984, 6.3, 'Desert warriors on Arrakis.', 13, 10)",
        "INSERT INTO titles (id, library_id, kind, key, title, sort, year, rating, overview, age, added) VALUES (11, 1, 'movie', 'dune|2021', 'Dune', 'dune', 2021, 8.1, 'Paul unites with the Fremen on Arrakis.', 13, 11)",
        "INSERT INTO titles (id, library_id, kind, key, title, sort, year, rating, overview, age, added) VALUES (12, 1, 'movie', 'inception|2010', 'Inception', 'inception', 2010, 8.8, 'A thief steals secrets through shared dreaming.', 13, 12)",
        "INSERT INTO titles (id, library_id, kind, key, title, sort, year, rating, overview, age, added) VALUES (13, 1, 'movie', 'amelie|2001', 'Amélie', 'amelie', 2001, 8.3, 'A waitress in Paris helps people.', 10, 13)",
        "INSERT INTO titles (id, library_id, kind, key, title, sort, year, rating, overview, age, added) VALUES (14, 1, 'movie', 'dune story|2015', 'Sand Chronicle', 'sand chronicle', 2015, 9.5, 'A documentary about the desert dune.', 16, 14)",
        "INSERT INTO titles (id, library_id, kind, key, title, sort, year, rating, overview, age, added) VALUES (15, 2, 'show', 'paddington|2014', 'Paddington', 'paddington', 2014, 7.3, 'A polite bear loves marmalade in London.', 0, 15)",
        "INSERT INTO episodes (id, title_id, season, number, name, overview, added) VALUES (10, 15, 1, 1, 'Marmalade Morning', 'Paddington visits Windsor Gardens.', 0)",
        "INSERT INTO files (id, library_id, path, title_id, episode_id, size, mtime, duration, probe, added) VALUES (10, 2, '/private/shows/pad1.mkv', 15, 10, 100, 1, 1800, '{}', 0)",
    ] { sqlx::query(q).execute(&l.app.db).await.unwrap(); }
    let find = async |who: &str, q: &str| {
        let enc: String = q.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        l.get(who, &format!("/api/search?q={enc}")).await
    };
    // Exact results first in today's order, overview matches last.
    assert_eq!(ids(&find("boss", "dune").await["titles"]), vec![11, 10, 14]);
    // Year narrows exact, fuzzy, and overview matches.
    assert_eq!(ids(&find("boss", "dune 2021").await["titles"]), vec![11]);
    assert_eq!(ids(&find("boss", "dnue 2021").await["titles"]), vec![11]);
    assert_eq!(ids(&find("boss", "arrakis 2021").await["titles"]), vec![11]);
    // Typos, swaps, accents, first letter, short words.
    assert_eq!(ids(&find("boss", "incpetion").await["titles"]), vec![12]);
    assert_eq!(ids(&find("boss", "incpeton").await["titles"]), vec![12]);
    assert_eq!(ids(&find("boss", "incpeto").await["titles"]), Vec::<i64>::new());
    assert_eq!(ids(&find("boss", "xncpetion").await["titles"]), Vec::<i64>::new());
    assert_eq!(ids(&find("boss", "dne").await["titles"]), Vec::<i64>::new());
    assert_eq!(ids(&find("boss", "amelie").await["titles"]), vec![13]);
    assert_eq!(ids(&find("boss", "Amélie!").await["titles"]), vec![13]);
    // Overview whole words from 4 letters only.
    assert_eq!(ids(&find("boss", "dreaming").await["titles"]), vec![12]);
    assert_eq!(ids(&find("boss", "dreamin").await["titles"]), Vec::<i64>::new());
    // Restricted user finds nothing hidden (title, fuzzy, overview, or episode).
    for q in ["dune", "dnue", "arrakis", "dreaming", "inception", "amelie"] {
        assert_eq!(ids(&find("kid", q).await["titles"]), Vec::<i64>::new(), "kid saw {q}");
    }
    assert_eq!(ids(&find("kid", "paddngton").await["titles"]), vec![15]);
    assert_eq!(ids(&find("kid", "london").await["titles"]), vec![15]);
    assert_eq!(ids(&find("kid", "marmalde").await["episodes"]), vec![10]);
    assert_eq!(ids(&find("kid", "windsor").await["episodes"]), vec![10]);
    // Index refreshes when a new title is added.
    sqlx::query("INSERT INTO titles (id, library_id, kind, key, title, sort, year, rating, overview, age, added) VALUES (16, 2, 'show', 'bluey|2018', 'Bluey', 'bluey', 2018, 9.4, 'Heeler family adventures in Brisbane.', 0, 16)").execute(&l.app.db).await.unwrap();
    assert_eq!(ids(&find("kid", "bleuy").await["titles"]), vec![16]);
    assert_eq!(ids(&find("kid", "brisbane").await["titles"]), vec![16]);
}
#[tokio::test] async fn versions_order_editions_and_chosen_file_flows() {
    let l = lab().await;
    let probe = |w: i64, codec: &str| serde_json::to_string(&crate::probe::Probe {
        read: crate::probe::READS, format: "mov,mp4,m4a,3gp,3g2,mj2".into(), duration: 100.0, kbps: 1000,
        video: Some(crate::probe::Video { codec: codec.into(), width: w, height: if w > 2600 { 2160 } else { 1080 }, bits: 8, ..Default::default() }),
        audio: vec![crate::probe::Audio { codec: "aac".into(), channels: 2, default: true, ..Default::default() }],
        ..Default::default()
    }).unwrap();
    let f1 = l.app.cfg.data.join("Alpha (1999) - Director's Cut.mp4");
    let f2 = l.app.cfg.data.join("Alpha (1999) Extended.mp4");
    std::fs::write(&f1, b"small-1080p").unwrap();
    std::fs::write(&f2, b"large-4k-copy").unwrap();
    // File 1 is smaller; File 20 is larger so files[0] must be 20 (same as default /api/play).
    sqlx::query("UPDATE files SET path = ?, size = 1000, probe = ? WHERE id = 1").bind(f1.to_str().unwrap()).bind(probe(1920, "h264")).execute(&l.app.db).await.unwrap();
    sqlx::query("INSERT INTO files (id, library_id, path, title_id, episode_id, size, mtime, duration, probe, added) VALUES (20, 1, ?, 1, NULL, 9000, 1, 6000, ?, 0)").bind(f2.to_str().unwrap()).bind(probe(3840, "hevc")).execute(&l.app.db).await.unwrap();
    // Add a second version to episode 1 of show 3.
    sqlx::query("INSERT INTO files (id, library_id, path, title_id, episode_id, size, mtime, duration, probe, added) VALUES (21, 2, '/private/shows/1-4k.mkv', 3, 1, 5000, 1, 1800, ?, 0)").bind(probe(3840, "hevc")).execute(&l.app.db).await.unwrap();

    // Non-admin gets edition without private path; admin gets both; files[0] is largest (20).
    let ann_t = l.get("ann", "/api/titles/1").await;
    assert_eq!(ann_t["files"][0]["id"], json!(20));
    assert_eq!(ann_t["files"][0]["edition"], json!("Extended"));
    assert!(ann_t["files"][0].get("path").is_none());
    assert_eq!(ann_t["files"][1]["id"], json!(1));
    assert_eq!(ann_t["files"][1]["edition"], json!("Director's Cut"));
    let boss_t = l.get("boss", "/api/titles/1").await;
    assert!(boss_t["files"][0].get("path").is_some());

    // Show episode with 2 files includes `files` ordered largest first; 1-file episode omits `files`.
    let show = l.get("boss", "/api/titles/3").await;
    assert_eq!(show["episodes"][0]["files"][0]["id"], json!(21));
    assert_eq!(show["episodes"][0]["files"][1]["id"], json!(3));
    assert!(show["episodes"][1].get("files").is_none());

    // Default /api/play picks files[0] (20); passing file: 1 plays file 1 and reports session.file = 1.
    let caps = json!({ "containers": ["mp4"], "video": ["h264", "hevc"], "audio": ["aac"] });
    let (s, p0) = l.ask("ann", "POST", "/api/play", json!({ "kind": "movie", "id": 1, "caps": caps })).await;
    assert_eq!((s, p0["file"].as_i64()), (StatusCode::OK, Some(20)));
    let (s, p1) = l.ask("ann", "POST", "/api/play", json!({ "kind": "movie", "id": 1, "file": 1, "caps": caps })).await;
    assert_eq!((s, p1["file"].as_i64()), (StatusCode::OK, Some(1)));
    // One that was replaced since gives way to the largest, and never to another film's.
    for gone in [999, 2] { let (s, p) = l.ask("ann", "POST", "/api/play", json!({ "kind": "movie", "id": 1, "file": gone, "caps": caps })).await; assert_eq!((s, p["file"].as_i64()), (StatusCode::OK, Some(20))); }

    // Download with chosen file serves that exact file.
    let (s, d) = l.ask("ann", "POST", "/api/downloads", json!({ "kind": "movie", "id": 1, "file": 1 })).await;
    assert_eq!((s, d["file"].as_i64()), (StatusCode::OK, Some(1)));
    assert_eq!(l.raw(HOME, "", "GET", d["url"].as_str().unwrap(), Value::Null).await, (StatusCode::OK, b"small-1080p".to_vec()));
}
#[tokio::test] async fn backups_are_the_owners() {
    let l = lab().await;
    for (method, path) in [("GET", "/api/backups"), ("POST", "/api/backups"), ("GET", "/api/backups/mako-2026-12-31-1830.db")] { for who in ["ann", "kid", ""] { let s = l.ask(who, method, path, Value::Null).await.0; assert!(s == StatusCode::FORBIDDEN || s == StatusCode::UNAUTHORIZED, "{who} {path}: {s}"); } }
    let (s, v) = l.ask("boss", "POST", "/api/backups", Value::Null).await; assert_eq!(s, StatusCode::OK, "{v}"); let name = v["name"].as_str().unwrap();
    let v = l.get("boss", "/api/backups").await; assert_eq!((v["copies"].as_array().unwrap().len(), &v["copies"][0]["name"], &v["failed"]), (1, &json!(name), &Value::Null));
    let (s, b) = l.raw(HOME, "boss", "GET", &format!("/api/backups/{name}"), Value::Null).await; assert!(s == StatusCode::OK && b.starts_with(b"SQLite format 3"));
    std::fs::write(l.app.cfg.data.join("backups/other.db"), "x").unwrap();
    for n in ["other.db", "..%2Fmako.db", "%2E%2E%2Fmako.db", "..", "mako.db", "%2Fetc%2Fpasswd"] { assert_ne!(l.raw(HOME, "boss", "GET", &format!("/api/backups/{n}"), Value::Null).await.0, StatusCode::OK, "{n}"); }
}
