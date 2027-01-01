//! Little pictures along the timeline, shown while someone scrubs. Made once per file in the background, at low priority,
//! and kept as one BIF file: Roku reads that format by itself, and the other apps ask for one picture at a time.
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, process::Stdio, sync::{Arc, Mutex}, time::{Duration, Instant}};

use axum::{Json, extract::{Path as Id, Query, State}};
use serde_json::{Value, json};
use tokio::process::Command;

use crate::{app::{App, E, R, S, now}, auth::User};

#[path = "seek_index.rs"]
mod seek_index;

#[derive(Default)]
pub struct Previews { now: Mutex<String>, pub kick: tokio::sync::Notify, /// Not where they should be, perhaps because a drive is off. Tried again later
    away: Mutex<HashSet<i64>>, warming: Arc<tokio::sync::Mutex<HashMap<i64, Instant>>> }

#[derive(serde::Deserialize)]
pub struct Ready { episode: Option<i64> }
/// Opening a title should wake a sleeping drive, but never hold the page up or queue disk work.
pub async fn ready(State(app): S, u: User, Id(id): Id<i64>, Query(hint): Query<Ready>) -> R<Json<Value>> {
    let kind: String = sqlx::query_scalar(&format!("SELECT t.kind FROM titles t WHERE t.id = ? AND {}", u.sees())).bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    if !app.plays.busy() && let Ok(mut recent) = app.previews.warming.clone().try_lock_owned() {
        tokio::spawn(async move {
            let Ok(Some((key, path, duration, position))) = target(&app, u, id, &kind, hint.episode).await else { return };
            recent.retain(|_, t| t.elapsed() < Duration::from_secs(120));
            if recent.contains_key(&key) || app.plays.busy() { return; }
            recent.insert(key, Instant::now());
            tokio::task::spawn_blocking(move || {
                let _hold = recent;
                seek_index::warm(Path::new(&path), position.clamp(0.0, (duration - 1.0).max(0.0)), duration, || !app.plays.busy());
            });
        });
    }
    Ok(Json(json!({})))
}
async fn target(app: &Arc<App>, u: User, id: i64, kind: &str, hint: Option<i64>) -> R<Option<(i64, String, f64, f64)>> {
    // The apps already have the next episode. Always restrict it to this visible title.
    // For a bare POST ask the catalogue, so daily shows and "Watch again" agree too.
    let episode = if kind != "show" { None } else if hint.is_some() { hint } else {
        let Json(t) = crate::catalog::title(State(app.clone()), u.clone(), Id(id)).await?;
        let Some(e) = t["next"]["id"].as_i64().or_else(|| t["episodes"][0]["id"].as_i64()) else { return Ok(None) };
        Some(e)
    };
    Ok(sqlx::query_as(&format!("SELECT f.id, f.path, f.duration, COALESCE(p.position, 0.0) FROM titles t JOIN files f ON f.title_id = t.id
        LEFT JOIN progress p ON p.user_id = ?1 AND p.kind = ?2 AND p.item_id = COALESCE(?3, t.id)
        WHERE t.id = ?4 AND f.episode_id IS ?3 AND {} ORDER BY f.size DESC LIMIT 1", u.sees()))
        .bind(u.id).bind(if episode.is_some() { "episode" } else { "movie" }).bind(episode).bind(id).fetch_optional(&app.db).await?)
}

/// Pictures are this wide; Roku asks for 320 for HD.
pub const WIDTH: u32 = 320;
const MAGIC: [u8; 8] = [0x89, b'B', b'I', b'F', 0x0d, 0x0a, 0x1a, 0x0a];

/// Seconds between pictures: closer for short things, so an episode still gets enough of them.
pub fn every(duration: f64) -> f64 { if duration < 20.0 * 60.0 { 5.0 } else if duration < 4.0 * 3600.0 { 10.0 } else { 20.0 } }

fn dir(app: &App) -> PathBuf { app.cfg.data.join("previews") }
/// Library files by their number, recordings by theirs made negative, as when they are played.
pub fn path(app: &App, key: i64) -> PathBuf { dir(app).join(format!("{key}.bif")) }

/// What a player needs to know, or nothing while there are none yet.
pub async fn about(app: &App, key: i64, play: &str) -> Value {
    let row: Option<(f64, i64, i64, i64)> = sqlx::query_as("SELECT every, count, width, height FROM previews WHERE key = ? AND count > 0").bind(key).fetch_optional(&app.db).await.ok().flatten();
    match row {
        Some((every, count, width, height)) if path(app, key).is_file() => json!({ "every": every, "count": count, "width": width, "height": height, "url": format!("/api/stream/{play}/preview/"), "bif": format!("/api/stream/{play}/previews.bif") }),
        _ => Value::Null,
    }
}

/// Packs JPEG pictures, `every` seconds apart, the way Roku describes BIF.
pub fn pack(pictures: &[Vec<u8>], every: f64) -> Vec<u8> {
    let n = pictures.len();
    let mut out = Vec::with_capacity(64 + (n + 1) * 8 + pictures.iter().map(Vec::len).sum::<usize>());
    out.extend(MAGIC); out.extend(0u32.to_le_bytes()); out.extend((n as u32).to_le_bytes()); out.extend(((every * 1000.0).round() as u32).to_le_bytes());
    out.resize(64, 0);
    let mut at = (64 + (n + 1) * 8) as u32;
    for (i, p) in pictures.iter().enumerate() { out.extend((i as u32).to_le_bytes()); out.extend(at.to_le_bytes()); at += p.len() as u32; }
    out.extend(u32::MAX.to_le_bytes()); out.extend(at.to_le_bytes());
    for p in pictures { out.extend(p); }
    out
}
/// Picture `n` of a BIF, without reading the rest.
pub async fn picture(file: &Path, n: usize) -> anyhow::Result<Vec<u8>> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt, SeekFrom};
    let mut f = tokio::fs::File::open(file).await?;
    let mut head = [0u8; 64]; f.read_exact(&mut head).await?;
    anyhow::ensure!(head[..8] == MAGIC, "not a BIF");
    let count = u32::from_le_bytes(head[12..16].try_into()?) as usize;
    anyhow::ensure!(n < count, "no such picture");
    f.seek(SeekFrom::Start(64 + n as u64 * 8)).await?;
    let mut ix = [0u8; 16]; f.read_exact(&mut ix).await?;
    let (from, to) = (u32::from_le_bytes(ix[4..8].try_into()?) as u64, u32::from_le_bytes(ix[12..16].try_into()?) as u64);
    anyhow::ensure!(to > from && to - from < 4 << 20, "bad index");
    f.seek(SeekFrom::Start(from)).await?;
    let mut b = vec![0u8; (to - from) as usize]; f.read_exact(&mut b).await?;
    Ok(b)
}

pub async fn status(app: &App) -> anyhow::Result<Value> {
    let (all, done): (i64, i64) = sqlx::query_as("SELECT COUNT(*), COUNT(p.key) FROM files f LEFT JOIN previews p ON p.key = f.id AND p.size = f.size AND p.mtime = f.mtime").fetch_one(&app.db).await?;
    Ok(json!({ "all": all, "done": done, "now": *app.previews.now.lock().unwrap() }))
}

/* ---------- Making them ---------- */

pub async fn run(app: Arc<App>) {
    let _ = std::fs::create_dir_all(dir(&app));
    tokio::time::sleep(Duration::from_secs(45)).await;
    loop {
        let worked = if app.settings().previews { next(&app).await.unwrap_or_else(|e| { tracing::warn!("making scrub pictures: {e:#}"); false }) } else { false };
        app.previews.now.lock().unwrap().clear();
        if worked { continue; }
        let _ = tidy(&app).await;
        app.previews.away.lock().unwrap().clear();
        tokio::select! { _ = app.previews.kick.notified() => {}, _ = tokio::time::sleep(Duration::from_secs(300)) => {} }
    }
}
/// One file, newest first: films, episodes, then finished recordings. False when there is nothing to do.
async fn next(app: &Arc<App>) -> anyhow::Result<bool> {
    // Someone watching comes first: converting needs the processor and graphics card more than this does.
    while app.plays.busy() { tokio::time::sleep(Duration::from_secs(1)).await; }
    // Recordings and rewinding need the room more; the pictures wait until there is plenty.
    if crate::stream::disk(&app.cfg.data).is_some_and(|d| d.free < 10 << 30) { *app.previews.now.lock().unwrap() = String::new(); return Ok(false); }
    let away = app.previews.away.lock().unwrap().clone();
    let file: Option<(i64, String, i64, i64, f64, String)> = sqlx::query_as::<_, (i64, String, i64, i64, f64, String)>("SELECT f.id, f.path, f.size, f.mtime, f.duration, t.title FROM files f JOIN titles t ON t.id = f.title_id LEFT JOIN previews p ON p.key = f.id WHERE (p.key IS NULL OR p.size != f.size OR p.mtime != f.mtime) AND f.duration > 30 ORDER BY f.added DESC, f.id DESC LIMIT ?").bind(away.len() as i64 + 1).fetch_all(&app.db).await?.into_iter().find(|f| !away.contains(&f.0));
    let rec: Option<(i64, String, f64, String)> = if file.is_some() { None } else {
        sqlx::query_as::<_, (i64, String, f64, String)>("SELECT -r.id, r.path, r.duration, r.title FROM recordings r LEFT JOIN previews p ON p.key = -r.id WHERE r.state = 'done' AND r.path IS NOT NULL AND r.duration > 30 AND p.key IS NULL ORDER BY r.stop DESC LIMIT ?").bind(away.len() as i64 + 1).fetch_all(&app.db).await?.into_iter().find(|r| !away.contains(&r.0))
    };
    let (key, path, size, mtime, duration, title) = match (file, rec) {
        (Some(f), _) => f,
        (None, Some((k, p, d, t))) => { let m = std::fs::metadata(&p).ok(); (k, p, m.as_ref().map_or(0, |m| m.len() as i64), 0, d, t) }
        (None, None) => return Ok(false),
    };
    *app.previews.now.lock().unwrap() = title;
    let every = every(duration);
    if !Path::new(&path).is_file() { app.previews.away.lock().unwrap().insert(key); return Ok(true); }
    let made = make(app, Path::new(&path), key, every, duration).await;
    // A file that cannot be read is not tried again until it changes.
    let (count, w, h) = made.unwrap_or_else(|e| { tracing::debug!("no scrub pictures for {path}: {e:#}"); (0, 0, 0) });
    sqlx::query("INSERT INTO previews (key, size, mtime, every, count, width, height, made) VALUES (?,?,?,?,?,?,?,?) ON CONFLICT(key) DO UPDATE SET size = excluded.size, mtime = excluded.mtime, every = excluded.every, count = excluded.count, width = excluded.width, height = excluded.height, made = excluded.made")
        .bind(key).bind(size).bind(mtime).bind(every).bind(count).bind(w).bind(h).bind(now()).execute(&app.db).await?;
    Ok(true)
}
/// Only charge time while ffmpeg is running. The child belongs to this future and kill_on_drop
/// kills even a stopped child if the task is cancelled or the server shuts down.
async fn background(c: &mut Command, busy: impl Fn() -> bool, mut left: Duration) -> anyhow::Result<()> {
    #[cfg(not(unix))] let _ = busy;
    let mut child = c.kill_on_drop(true).spawn()?;
    loop {
        #[cfg(unix)]
        if busy() {
            let pid = child.id().ok_or_else(|| anyhow::anyhow!("no ffmpeg process"))? as i32;
            // We own this child and do not reap it between these two signals.
            if unsafe { libc::kill(pid, libc::SIGSTOP) } != 0 { return Err(std::io::Error::last_os_error().into()); }
            while busy() { tokio::time::sleep(Duration::from_millis(250)).await; }
            if unsafe { libc::kill(pid, libc::SIGCONT) } != 0 { return Err(std::io::Error::last_os_error().into()); }
        }
        let at = Instant::now();
        if let Ok(done) = tokio::time::timeout(left.min(Duration::from_millis(250)), child.wait()).await {
            anyhow::ensure!(done?.success(), "ffmpeg could not read it");
            return Ok(());
        }
        left = left.checked_sub(at.elapsed()).ok_or_else(|| anyhow::anyhow!("took too long to make pictures"))?;
    }
}
async fn decode(app: &App, file: &Path, tmp: &Path, every: f64, most: usize, indexed: bool) -> anyhow::Result<Vec<PathBuf>> {
    let mut c = if cfg!(unix) { let mut c = Command::new("nice"); c.args(["-n", "19"]).arg(&app.cfg.ffmpeg); c } else { Command::new(&app.cfg.ffmpeg) };
    c.args(["-v", "error", "-nostdin", "-threads", "2", "-protocol_whitelist", "file", "-skip_frame", "nokey"]);
    if indexed { c.arg("-xerror"); }
    let fps = if indexed { String::new() } else { format!("fps=1/{every},") };
    c.arg("-i").arg(file).args(["-map", "0:v:0", "-an", "-sn", "-dn", "-vf", &format!("{fps}scale={WIDTH}:-2:flags=fast_bilinear,format=yuvj420p")]);
    if indexed { c.args(["-fps_mode", "passthrough"]); }
    c.args(["-frames:v", &most.to_string(), "-q:v", "6", "-f", "image2"]).arg(tmp.join("%06d.jpg"))
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    while app.plays.busy() { tokio::time::sleep(Duration::from_secs(1)).await; }
    background(&mut c, || app.plays.busy(), Duration::from_secs(1800)).await?;
    let mut names: Vec<PathBuf> = std::fs::read_dir(tmp)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jpg")).collect();
    names.sort();
    anyhow::ensure!(!names.is_empty() && (!indexed || names.len() == most), "missing pictures");
    Ok(names)
}
async fn make(app: &Arc<App>, file: &Path, key: i64, every: f64, duration: f64) -> anyhow::Result<(i64, i64, i64)> {
    let tmp = dir(app).join(format!("making-{key}"));
    let _ = tokio::fs::remove_dir_all(&tmp).await; tokio::fs::create_dir_all(&tmp).await?;
    let out = async {
        let short = tmp.join("frames.mkv");
        let (src, to, state) = (file.to_owned(), short.clone(), app.clone());
        let (stop, _guard) = tokio::sync::oneshot::channel::<()>();
        let count = tokio::task::spawn_blocking(move || seek_index::sample(&src, &to, every, duration, || {
            while state.plays.busy() && !stop.is_closed() { std::thread::sleep(Duration::from_millis(250)); }
            !stop.is_closed()
        })).await?;
        let names = if let Some(n) = count && let Ok(names) = decode(app, &short, &tmp, every, n, true).await { names } else {
            // Discard any partial results before trying the original. Broken timestamps can
            // make fps repeat pictures without end, so keep a limit even on the slow path.
            tokio::fs::remove_dir_all(&tmp).await?; tokio::fs::create_dir_all(&tmp).await?;
            let most = (duration / every).ceil().min(10_000.0) as usize + 2;
            decode(app, file, &tmp, every, most, false).await?
        };
        let mut pics = Vec::with_capacity(names.len());
        let mut bytes = 0u64;
        for n in &names {
            let size = tokio::fs::metadata(n).await?.len();
            anyhow::ensure!(size < 4 << 20 && bytes + size <= 256 << 20, "pictures too large");
            bytes += size; pics.push(tokio::fs::read(n).await?);
        }
        let (w, h) = jpeg_size(&pics[0]).unwrap_or((WIDTH, WIDTH * 9 / 16));
        let bif = pack(&pics, every);
        let to = path(app, key); let part = to.with_extension("part");
        tokio::fs::write(&part, bif).await?; tokio::fs::rename(&part, &to).await?;
        Ok((pics.len() as i64, w as i64, h as i64))
    }.await;
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    out
}
/// Width and height from a JPEG's frame header.
fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2;
    while i + 9 < b.len() {
        if b[i] != 0xFF { return None; }
        let m = b[i + 1]; let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        if (0xC0..=0xC3).contains(&m) { return Some((u16::from_be_bytes([b[i + 7], b[i + 8]]) as u32, u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32)); }
        i += 2 + len;
    }
    None
}
/// Pictures of files and recordings that are gone.
async fn tidy(app: &App) -> anyhow::Result<()> {
    let gone: Vec<i64> = sqlx::query_scalar("SELECT key FROM previews p WHERE (p.key > 0 AND NOT EXISTS (SELECT 1 FROM files WHERE id = p.key)) OR (p.key < 0 AND NOT EXISTS (SELECT 1 FROM recordings WHERE id = -p.key AND state = 'done'))").fetch_all(&app.db).await?;
    for k in gone { let _ = tokio::fs::remove_file(path(app, k)).await; sqlx::query("DELETE FROM previews WHERE key = ?").bind(k).execute(&app.db).await?; }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn bif() {
        let pics = vec![vec![0xFF, 0xD8, 1, 0xFF, 0xD9], vec![0xFF, 0xD8, 2, 3, 0xFF, 0xD9]];
        let b = pack(&pics, 10.0);
        assert_eq!(&b[..8], &MAGIC);
        assert_eq!(u32::from_le_bytes(b[12..16].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(b[16..20].try_into().unwrap()), 10_000);
        let p = std::env::temp_dir().join(format!("mako-{}.bif", crate::app::random_id(8)));
        std::fs::write(&p, &b).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        assert_eq!(rt.block_on(picture(&p, 1)).unwrap(), pics[1]);
        assert!(rt.block_on(picture(&p, 2)).is_err());
        std::fs::remove_file(p).unwrap();
    }
    #[test] fn spacing() { assert_eq!(every(600.0), 5.0); assert_eq!(every(5400.0), 10.0); assert_eq!(every(5.0 * 3600.0), 20.0); }
    async fn server() -> Arc<App> {
        let data = std::env::temp_dir().join(format!("mako-seek-{}", crate::app::random_id(10)));
        App::new(crate::app::Config { data, port: 18930, tls_port: 18931, ffmpeg: "ffmpeg".into(), ffprobe: "ffprobe".into(), comskip: String::new() }).await.unwrap()
    }
    #[tokio::test] async fn ready_obeys_both_limits_and_warms_the_next_episode_once() {
        use axum::{body::Body, http::{Request, StatusCode}};
        use tower::ServiceExt;
        let app = server().await;
        sqlx::raw_sql("INSERT INTO users (id, name, hash, libraries, max_age, created) VALUES (1,'kid','','[1]',7,0);
            INSERT INTO libraries (id,name,kind,paths,created) VALUES (1,'Shows','show','[]',0),(2,'Films','movie','[]',0);
            INSERT INTO titles (id,library_id,kind,key,title,sort,age,added) VALUES (1,1,'show','a','A','a',6,0),(2,1,'show','b','B','b',8,0),(3,2,'movie','c','C','c',6,0);
            INSERT INTO episodes (id,title_id,season,number,added) VALUES (1,1,1,1,0),(2,1,1,2,0);
            INSERT INTO progress (user_id,kind,item_id,watched,updated) VALUES (1,'episode',1,1,10);").execute(&app.db).await.unwrap();
        sqlx::query("INSERT INTO sessions (token,user_id,device,platform,ip,created,seen) VALUES (?,1,'x','web','',0,?)").bind(crate::app::sha("kid")).bind(now()).execute(&app.db).await.unwrap();
        for id in 1..=3 {
            let path = app.cfg.data.join(format!("{id}.mkv"));
            std::fs::write(&path, b"video").unwrap();
            sqlx::query("INSERT INTO files (id,library_id,path,title_id,episode_id,size,mtime,duration,probe,added) VALUES (?,1,?,1,?,?,0,90,'{}',0)").bind(id).bind(path.to_str().unwrap()).bind(id.min(2)).bind(id).execute(&app.db).await.unwrap();
        }
        let web = crate::router(app.clone());
        let post = async |id: i64, token: &str| web.clone().oneshot(Request::post(format!("/api/titles/{id}/ready")).header("Content-Type", "application/json").header("Authorization", format!("Bearer {token}")).body(Body::empty()).unwrap()).await.unwrap().status();
        assert_eq!(post(1, "unknown").await, StatusCode::UNAUTHORIZED);
        for id in [2, 3, 4] { assert_eq!(post(id, "kid").await, StatusCode::NOT_FOUND); }
        assert!(app.previews.warming.lock().await.is_empty());
        assert_eq!(post(1, "kid").await, StatusCode::OK);
        let at = app.previews.warming.lock().await[&3];
        let hint = async |episode: i64| web.clone().oneshot(Request::post(format!("/api/titles/1/ready?episode={episode}")).header("Authorization", "Bearer kid").body(Body::empty()).unwrap()).await.unwrap().status();
        assert_eq!(hint(999).await, StatusCode::OK);
        assert_eq!(app.previews.warming.lock().await.len(), 1);
        assert_eq!(hint(2).await, StatusCode::OK);
        assert_eq!(app.previews.warming.lock().await[&3], at);
        assert_eq!(post(1, "kid").await, StatusCode::OK);
        assert_eq!(app.previews.warming.lock().await[&3], at);
        std::fs::remove_dir_all(&app.cfg.data).unwrap();
    }
    #[cfg(unix)]
    #[tokio::test] async fn time_stopped_does_not_count() {
        let mut c = Command::new("sleep"); c.arg("0.5");
        let start = Instant::now();
        background(&mut c, || (0.15..1.5).contains(&start.elapsed().as_secs_f64()), Duration::from_secs(1)).await.unwrap();
        assert!(start.elapsed() >= Duration::from_millis(1500));
    }
    #[tokio::test] async fn indexed_pictures_match_the_whole_file() {
        let app = server().await;
        let root = &app.cfg.data;
        let short = root.join("frames.mkv");
        for ext in ["mkv", "mp4"] {
            let file = root.join(format!("clip.{ext}"));
            let made = Command::new("ffmpeg").args(["-v", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=10:duration=42", "-c:v", "libx264", "-threads", "2", "-g", "20", "-sc_threshold", "0"]).arg(&file).status().await.unwrap();
            assert!(made.success());
            assert_eq!(seek_index::sample(&file, &short, 1.0, 42.0, || true), None);
            assert_eq!(seek_index::sample(&file, &short, 5.0, 42.0, || true), Some(8));
            let all = root.join(format!("all-{ext}")); let few = root.join(format!("few-{ext}"));
            for d in [&all, &few] { std::fs::create_dir(d).unwrap(); }
            let old = decode(&app, &file, &all, 5.0, 11, false).await.unwrap();
            let indexed = decode(&app, &short, &few, 5.0, 8, true).await.unwrap();
            assert_eq!(old.len(), indexed.len());
            for (a, b) in old.iter().zip(indexed) { assert!(std::fs::read(a).unwrap() == std::fs::read(&b).unwrap(), "{a:?} differs from {b:?}"); }
            let bytes = std::fs::read(&file).unwrap();
            let bad = |data: &[u8]| {
                std::fs::write(&file, data).unwrap();
                assert_eq!(seek_index::sample(&file, &short, 5.0, 42.0, || true), None);
            };
            bad(&bytes[..bytes.len() - 20]);
            if ext == "mkv" {
                let mut missing = bytes.clone();
                let cue = missing.windows(4).position(|v| v == [0x1c, 0x53, 0xbb, 0x6b]).unwrap();
                missing[cue] = 0;
                bad(&missing);
                let (count, w, h) = make(&app, &file, 9, 5.0, 42.0).await.unwrap();
                assert_eq!((count, w, h), (8, 320, 180));
                assert!(picture(&path(&app, 9), 3).await.unwrap() == std::fs::read(&old[3]).unwrap());
                let mut oversized = bytes;
                let segment = oversized.windows(4).position(|v| v == [0x18, 0x53, 0x80, 0x67]).unwrap();
                oversized[segment + 4..segment + 12].copy_from_slice(&[1,255,255,255,255,255,255,254]);
                bad(&oversized);
            } else {
                let mut oversized = bytes;
                let stsz = oversized.windows(4).position(|v| v == b"stsz").unwrap();
                oversized[stsz + 12..stsz + 16].fill(255);
                bad(&oversized);
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
