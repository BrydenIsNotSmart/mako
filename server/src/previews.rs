//! Little pictures along the timeline, shown while someone scrubs. Made once per file in the background, at low priority,
//! and kept as one BIF file: Roku reads that format by itself, and the other apps ask for one picture at a time.
use std::{collections::HashSet, path::{Path, PathBuf}, process::Stdio, sync::{Arc, Mutex}, time::Duration};

use serde_json::{Value, json};
use tokio::process::Command;

use crate::app::{App, now};

#[derive(Default)]
pub struct Previews { now: Mutex<String>, pub kick: tokio::sync::Notify, /// Not where they should be, perhaps because a drive is off. Tried again later
    away: Mutex<HashSet<i64>> }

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
async fn next(app: &App) -> anyhow::Result<bool> {
    // Someone watching comes first: converting needs the processor and graphics card more than this does.
    while app.plays.converting() { tokio::time::sleep(Duration::from_secs(15)).await; }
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
    // Broken time stamps can make ffmpeg repeat pictures without end, so there is a most.
    let made = make(app, Path::new(&path), key, every, (duration / every).ceil() as i64 + 2).await;
    // A file that cannot be read is not tried again until it changes.
    let (count, w, h) = made.unwrap_or_else(|e| { tracing::debug!("no scrub pictures for {path}: {e:#}"); (0, 0, 0) });
    sqlx::query("INSERT INTO previews (key, size, mtime, every, count, width, height, made) VALUES (?,?,?,?,?,?,?,?) ON CONFLICT(key) DO UPDATE SET size = excluded.size, mtime = excluded.mtime, every = excluded.every, count = excluded.count, width = excluded.width, height = excluded.height, made = excluded.made")
        .bind(key).bind(size).bind(mtime).bind(every).bind(count).bind(w).bind(h).bind(now()).execute(&app.db).await?;
    Ok(true)
}
/// Only whole pictures are decoded, which keeps even 4K quick. ffmpeg's fps takes the last one before the middle of each stretch, so picture n
/// is from about (n + 0.5) * `every`. The players count on that.
async fn make(app: &App, file: &Path, key: i64, every: f64, most: i64) -> anyhow::Result<(i64, i64, i64)> {
    let tmp = dir(app).join(format!("making-{key}"));
    let _ = tokio::fs::remove_dir_all(&tmp).await; tokio::fs::create_dir_all(&tmp).await?;
    let mut c = if cfg!(unix) { let mut c = Command::new("nice"); c.args(["-n", "19"]).arg(&app.cfg.ffmpeg); c } else { Command::new(&app.cfg.ffmpeg) };
    c.args(["-v", "error", "-nostdin", "-threads", "2", "-protocol_whitelist", "file", "-skip_frame", "nokey", "-i"]).arg(file)
        .args(["-map", "0:v:0", "-an", "-sn", "-dn", "-vf", &format!("fps=1/{every},scale={WIDTH}:-2:flags=fast_bilinear,format=yuvj420p"), "-frames:v", &most.to_string(), "-q:v", "6", "-f", "image2"]).arg(tmp.join("%06d.jpg"))
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    let done = tokio::time::timeout(Duration::from_secs(1800), c.status()).await;
    let out = async {
        anyhow::ensure!(matches!(done, Ok(Ok(s)) if s.success()), "ffmpeg could not read it");
        let mut names: Vec<PathBuf> = std::fs::read_dir(&tmp)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jpg")).collect();
        names.sort();
        anyhow::ensure!(!names.is_empty(), "no pictures came out");
        let mut pics = Vec::with_capacity(names.len());
        for n in &names { pics.push(tokio::fs::read(n).await?); }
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
}
