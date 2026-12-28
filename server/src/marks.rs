//! Finds intros and credits, so the players can offer to skip them.
//! An intro sounds the same in every episode of a season. Credits are writing on black near the end, or music that ends
//! every episode. Names in the file's own chapters win over both. Nothing is written to anyone's files.
use std::{collections::{HashMap, HashSet, VecDeque}, path::Path, process::Stdio, sync::{Arc, Mutex}, time::Duration};

use axum::{Json, extract::{Path as Part, State}};
use rusty_chromaprint::{Configuration, Fingerprinter};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::FromRow;
use tokio::{io::AsyncReadExt, process::Command};

use crate::{app::{App, R, S}, auth::Admin, probe::{self, Probe}};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Mark { pub kind: String, pub start: f64, pub end: f64 }
impl Mark { fn new(kind: &str, start: f64, end: f64) -> Mark { let r = |x: f64| (x * 100.0).round() / 100.0; Mark { kind: kind.into(), start: r(start), end: r(end) } } }

/// What the worker is busy with. `kick` wakes it when there is something new.
#[derive(Default)]
pub struct Marks { now: Mutex<String>, pub kick: tokio::sync::Notify, /// Files that could not be read this time
    passed: Mutex<HashSet<i64>> }

/* ---------- Sound ---------- */

/// Seconds between two numbers of a print.
const STEP: f64 = 4096.0 / 3.0 / 11025.0;
/// How many of the 32 bits may differ for two moments to sound the same.
const NEAR: u32 = 6;
const MATES: usize = 6;
type Print = Arc<Vec<u32>>;
/// A piece two episodes share: from and to, in seconds of the first.
type Piece = (f64, f64);

/// Every stretch of `a` that is also in `b`, wherever it is there. All shifts are tried: numbers are quick to compare.
fn shared(a: &[u32], b: &[u32], least: f64) -> Vec<Piece> {
    let gap = (8.0 / STEP) as usize; let mut out: Vec<(usize, usize, usize, i64)> = vec![];
    for shift in 1 - b.len() as i64..a.len() as i64 {
        let (i0, j0) = (shift.max(0) as usize, (-shift).max(0) as usize); let n = (a.len() - i0).min(b.len() - j0);
        if (n as f64) * STEP < least { continue; }
        let (mut from, mut last, mut hits) = (usize::MAX, 0, 0);
        let mut close = |from: usize, last: usize, hits: usize| {
            if from == usize::MAX { return; } let len = last - from + 1;
            if len as f64 * STEP < least || hits * 2 < len { return; }
            // Silence and a steady tone match everything.
            let mut kinds: Vec<u32> = a[i0 + from..=i0 + last].to_vec(); kinds.sort_unstable(); kinds.dedup();
            if kinds.len() * 5 >= len { out.push((i0 + from, i0 + last, hits, shift)); }
        };
        for (k, (x, y)) in a[i0..i0 + n].iter().zip(&b[j0..j0 + n]).enumerate() {
            if (x ^ y).count_ones() > NEAR { continue; }
            if from == usize::MAX || k - last > gap { close(from, last, hits); from = k; hits = 0; }
            last = k; hits += 1;
        }
        close(from, last, hits);
    }
    // The same music repeats a few steps to the side. The best fit of each place stays.
    out.sort_by_key(|x| std::cmp::Reverse(x.2));
    let mut keep: Vec<(usize, usize, usize, i64)> = vec![];
    for x in out { if keep.iter().all(|k| x.1 < k.0 || x.0 > k.1) { keep.push(x); } }
    // The last numbers already contain what comes after, and too short is better than cutting into the episode.
    keep.sort_unstable();
    // An intro that was shortened somewhere in the middle comes in two pieces, at almost the same shift.
    let joined = keep.into_iter().fold(vec![], |mut o: Vec<(usize, usize, usize, i64)>, p| { match o.last_mut() { Some(l) if p.0 as f64 - (l.1 as f64) < 8.0 / STEP && (p.3 - l.3).abs() as f64 * STEP < 25.0 => { l.1 = p.1; l.3 = p.3; } _ => o.push(p) } o });
    joined.into_iter().map(|(f, l, ..)| (f as f64 * STEP, l as f64 * STEP + 0.4)).collect()
}
/// What most of the neighbours agree on.
fn agreed(found: &[Vec<Piece>], longest: f64) -> Option<Piece> {
    // The same episode twice shares everything, which says nothing about intros.
    let found: Vec<&Vec<Piece>> = found.iter().filter(|v| v.iter().all(|p| p.1 - p.0 <= longest)).collect();
    let need = if found.len() >= 3 { 2.max(found.len() / 3) } else { 1 };
    let like = |p: &Piece, q: &Piece| { let both = p.1.min(q.1) - p.0.max(q.0); both > 0.6 * (p.1 - p.0).max(q.1 - q.0) };
    let mut best: Option<(f64, Piece)> = None;
    for p in found.iter().flat_map(|v| v.iter()) {
        let same: Vec<&Piece> = found.iter().filter_map(|v| v.iter().find(|q| like(p, q))).collect();
        if same.len() < need { continue; }
        let mid = |f: fn(&Piece) -> f64| { let mut v: Vec<f64> = same.iter().map(|x| f(x)).collect(); v.sort_by(f64::total_cmp); v[v.len() / 2] };
        let (m, score) = ((mid(|p| p.0), mid(|p| p.1)), same.len() as f64 * (p.1 - p.0).min(60.0));
        if best.is_none_or(|b| score > b.0) { best = Some((score, m)); }
    }
    best.map(|b| b.1)
}

/* ---------- Picture ---------- */

const W: usize = 320; const H: usize = 180;
#[derive(Clone, Copy, PartialEq, Debug)]
enum Look { /// Writing on one flat colour
    Text, Black,
    /// Black behind a lot: names packed so closely that little shows between them, or a dark scene
    Dense, Other }
fn look(f: &[u8]) -> Look {
    // The black bars of a wide movie say nothing, so only the middle counts.
    let f = &f[W * 28..W * 152]; let n = f.len() as f64;
    let mut count = [0usize; 256]; for p in f { count[*p as usize] += 1; }
    let back = count.iter().enumerate().max_by_key(|x| x.1).map_or(0, |x| x.0);
    // However dark a scene is, its shadows differ a little everywhere. Behind names there is exactly one shade.
    let flat = count[back.saturating_sub(3)..=(back + 3).min(255)].iter().sum::<usize>() as f64 / n;
    let ink = count.iter().enumerate().filter(|(i, _)| i.abs_diff(back) > 50).map(|x| x.1).sum::<usize>() as f64 / n;
    if back < 28 && flat > 0.985 && ink < 0.0005 { Look::Black } else if flat > 0.72 && (0.0005..0.28).contains(&ink) { Look::Text } else if back < 4 && flat > 0.2 && (0.04..0.45).contains(&ink) { Look::Dense } else { Look::Other }
}
/// Stretches of writing, `each` seconds apart. A few other pictures in between do not end one, and black belongs to it.
fn rolls(v: &[Look], each: f64, least: f64) -> Vec<Piece> {
    struct Roll { from: usize, last: usize, text: usize, other: usize, skipped: usize }
    let (mut out, mut open, mut black): (Vec<Piece>, Option<Roll>, Option<usize>) = (vec![], None, None);
    let mut close = |o: Option<Roll>| if let Some(r) = o { if (r.last - r.from + 1) as f64 * each >= least && r.text as f64 * each >= least / 3.0 && r.text >= r.other { out.push((r.from as f64 * each, (r.last + 1) as f64 * each)); } };
    for (i, x) in v.iter().enumerate() {
        match x {
            Look::Text => { match &mut open { Some(r) => { r.last = i; r.text += 1; r.other += r.skipped; r.skipped = 0; } None => open = Some(Roll { from: black.unwrap_or(i), last: i, text: 1, other: 0, skipped: 0 }) } black = None; }
            Look::Black => { black.get_or_insert(i); }
            // Only names that have rolled for a while make it likely that these are names too.
            Look::Dense if open.as_ref().is_some_and(|r| r.text as f64 * each >= 20.0) => black = None,
            Look::Dense | Look::Other => { black = None; if let Some(r) = &mut open { r.skipped += 1; if r.skipped as f64 * each > 16.0 { close(open.take()); } } }
        }
    }
    close(open); out
}

/* ---------- Reading files ---------- */

fn quiet(app: &App) -> Command {
    let mut c = if cfg!(unix) { let mut c = Command::new("nice"); c.args(["-n", "15"]).arg(&app.cfg.ffmpeg); c } else { Command::new(&app.cfg.ffmpeg) };
    c.args(["-v", "error", "-nostdin", "-threads", "2", "-protocol_whitelist", "file"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true); c
}
const SLOW: Duration = Duration::from_secs(1200);

async fn print(app: &App, path: &Path, p: &Probe, from: f64, len: f64) -> anyhow::Result<Print> {
    let track = p.audio.iter().position(|a| a.default).unwrap_or(0);
    let mut c = quiet(app); c.args(probe::quick(path).await);
    if from > 0.0 { c.args(["-ss", &format!("{from:.2}")]); }
    let mut run = c.args(["-t", &format!("{len:.2}"), "-i"]).arg(path).args(["-map", &format!("0:a:{track}"), "-af", "aresample=async=1:first_pts=0", "-ac", "1", "-ar", "11025", "-f", "s16le", "-"]).spawn()?;
    let mut raw = Vec::with_capacity((len * 22050.0) as usize);
    tokio::time::timeout(SLOW, run.stdout.take().unwrap().read_to_end(&mut raw)).await.map_err(|_| anyhow::anyhow!("took too long to read"))??;
    if raw.len() < 22050 { anyhow::bail!("no sound could be read"); }
    Ok(tokio::task::spawn_blocking(move || {
        let pcm: Vec<i16> = raw.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let mut f = Fingerprinter::new(&Configuration::preset_test2()); f.start(11025, 1).expect("one channel of 11025 Hz"); f.consume(&pcm); f.finish(); Arc::new(f.fingerprint().to_vec())
    }).await?)
}
/// How the picture looks, `fps` times a second. With `keys` only whole pictures are decoded, which is quick even for 4K.
async fn looks(app: &App, path: &Path, from: f64, len: f64, fps: f64, keys: bool) -> anyhow::Result<Vec<Look>> {
    let mut c = quiet(app); c.args(probe::quick(path).await); if keys { c.args(["-skip_frame", "nokey"]); }
    let mut run = c.args(["-ss", &format!("{from:.2}"), "-t", &format!("{len:.2}"), "-i"]).arg(path).args(["-map", "0:V:0", "-vf", &format!("fps={fps}:start_time=0,scale={W}:{H}:flags=area,format=gray"), "-f", "rawvideo", "-"]).spawn()?;
    let (mut rd, mut frame, mut v) = (run.stdout.take().unwrap(), vec![0u8; W * H], vec![]);
    tokio::time::timeout(SLOW, async { while rd.read_exact(&mut frame).await.is_ok() { v.push(look(&frame)); } }).await.map_err(|_| anyhow::anyhow!("took too long to read"))?;
    if v.is_empty() { anyhow::bail!("no picture could be read"); } Ok(v)
}

/// Where the names roll, and whatever is left after them.
async fn credits(app: &App, path: &Path, long: f64, movie: bool) -> anyhow::Result<Vec<Piece>> {
    let tail = if movie { (long * 0.15).clamp(300.0, 1200.0) } else { (long * 0.2).clamp(90.0, 420.0) }.min(long * 0.5); let at = long - tail;
    let v = looks(app, path, at, tail, 1.0, true).await?; let mut out: Vec<Piece> = vec![];
    for (f, l) in rolls(&v, 1.0, if movie { 30.0 } else { 12.0 }) {
        // Whole pictures can be half a minute apart, so the beginning is looked for closely, going back from the first one with names.
        let (mut start, mut upto) = (at + f, at + f + 1.0);
        while upto > at && at + f - upto < 90.0 {
            let a = (upto - 14.0).max(at); let near = looks(app, path, a, upto - a, 4.0, false).await.unwrap_or_default();
            let mut first = near.len(); for (i, x) in near.iter().enumerate().rev() { if matches!(x, Look::Text | Look::Black) { first = i; } else if first - i > 4 { break; } }
            if first < near.len() { start = a + first as f64 / 4.0; }
            if first > 4 { break; } upto = a;
        }
        out.push((start, at + l));
    }
    // Drawings between two rolls belong to them. Anything longer may be a scene someone wants to see.
    let mut out = out.into_iter().fold(vec![], |mut o: Vec<Piece>, p| { match o.last_mut() { Some(l) if p.0 - l.1 < if movie { 45.0 } else { 20.0 } => l.1 = p.1, _ => o.push(p) } o });
    // Names on a wall in the last scene are not credits: nothing long comes after those.
    let far = if movie { 600.0 } else { 240.0 };
    while let Some(i) = (0..out.len()).rev().find(|i| out.get(i + 1).map_or(long, |n| n.0) - out[*i].1 > far) { out.drain(..=i); }
    // A logo or a few seconds of black still belong to it. More than that is a scene after the credits.
    if let Some(x) = out.last_mut() { if long - x.1 < 20.0 { x.1 = long; } }
    Ok(out)
}

/* ---------- Putting it together ---------- */

/// What the chapters in the file call things.
pub fn named(p: &Probe) -> Vec<Mark> {
    let mut out = vec![];
    for c in &p.chapters {
        let t = c.title.to_lowercase(); let len = c.end - c.start;
        // Some files carry the chapters of a longer cut.
        if len < 1.0 || c.end > p.duration + 5.0 { continue; }
        let kind = if (5.0..240.0).contains(&len) && c.start < p.duration * 0.4 && (t.contains("intro") || t.contains("opening") || t == "op") { "intro" }
            else if (5.0..240.0).contains(&len) && (t.contains("recap") || t.contains("previously")) { "recap" }
            else if c.start > p.duration * 0.6 && (t.contains("credit") || t.contains("end title") || t.contains("ending") || t == "ed") { "credits" } else { continue };
        out.push(Mark { kind: kind.into(), start: c.start, end: c.end });
    }
    out
}

#[derive(FromRow, Clone)]
struct File { id: i64, path: String, size: i64, mtime: i64, episode_id: Option<i64>, probe: String, title_id: i64, season: Option<i64>, title: String, looked: Option<i64>, mates: Option<i64>, found: Option<String> }
const FILES: &str = "SELECT f.id, f.path, f.size, f.mtime, f.episode_id, f.probe, f.title_id, e.season, t.title, (CASE WHEN m.size = f.size AND m.mtime = f.mtime THEN 1 END) AS looked, m.mates, m.found FROM files f JOIN titles t ON t.id = f.title_id LEFT JOIN episodes e ON e.id = f.episode_id LEFT JOIN marks m ON m.file_id = f.id";
struct Prints { head: Print, tail: Print, tail_at: f64 }

fn head(long: f64) -> f64 { (long * 0.35).clamp(60.0, 720.0).min(long) }
async fn prints(app: &App, f: &File, p: &Probe) -> anyhow::Result<Arc<Prints>> {
    let path = Path::new(&f.path); let len = (p.duration * 0.2).clamp(60.0, 420.0).min(p.duration * 0.4); let tail_at = p.duration - len;
    Ok(Arc::new(Prints { head: print(app, path, p, 0.0, head(p.duration)).await?, tail: print(app, path, p, tail_at, len).await.unwrap_or_default(), tail_at }))
}

struct Seen { map: HashMap<i64, Option<Arc<Prints>>>, order: VecDeque<i64> }
impl Seen {
    async fn get(&mut self, app: &App, f: &File) -> Option<Arc<Prints>> {
        if let Some(x) = self.map.get(&f.id) { return x.clone(); }
        let p: Probe = serde_json::from_str(&f.probe).unwrap_or_default();
        let x = if p.audio.is_empty() || p.duration < 120.0 { None } else { prints(app, f, &p).await.map_err(|e| tracing::debug!("listening to {}: {e:#}", f.path)).ok() };
        self.map.insert(f.id, x.clone()); self.order.push_back(f.id);
        if self.order.len() > 24 { if let Some(old) = self.order.pop_front() { self.map.remove(&old); } }
        x
    }
}

/// Everything there is to skip in one file. `all` are the files of its season, in order.
async fn study(app: &App, f: &File, all: &[File], seen: &mut Seen) -> (Vec<Mark>, usize) {
    let p: Probe = serde_json::from_str(&f.probe).unwrap_or_default(); let (long, path, movie) = (p.duration, Path::new(&f.path), f.episode_id.is_none());
    let mut out = named(&p); let has = |out: &[Mark], k: &str| out.iter().any(|m| m.kind == k);
    if long < 120.0 { return (out, usize::MAX); }
    let (mut intros, mut ends, mut mates) = (vec![], vec![], 0);
    if !movie && !(has(&out, "intro") && has(&out, "credits")) {
        let me = all.iter().position(|x| x.id == f.id).unwrap_or(0);
        let mut near: Vec<(usize, &File)> = all.iter().enumerate().filter(|(_, x)| x.episode_id != f.episode_id).map(|(i, x)| (i.abs_diff(me), x)).collect(); near.sort_by_key(|x| x.0); near.truncate(MATES);
        if !near.is_empty() { if let Some(mine) = seen.get(app, f).await {
            for (_, x) in near {
                let Some(other) = seen.get(app, x).await else { continue }; mates += 1;
                let m = mine.clone();
                let (a, b) = tokio::task::spawn_blocking(move || (shared(&m.head, &other.head, 15.0), shared(&m.tail, &other.tail, 15.0))).await.unwrap_or_default();
                tracing::trace!("{} and {}: {a:.0?} {b:.0?}", f.path, x.path);
                intros.push(a); ends.push(b.into_iter().map(|(x, y)| (x + mine.tail_at, y + mine.tail_at)).collect());
            }
        } }
    }
    if !has(&out, "intro") { if let Some((a, b)) = agreed(&intros, 200.0) { out.push(Mark::new("intro", if a < 5.0 { 0.0 } else { a }, b.min(long))); } }
    if !has(&out, "credits") {
        let seen = credits(app, path, long, movie).await.unwrap_or_else(|e| { tracing::debug!("watching {}: {e:#}", f.path); vec![] });
        if !seen.is_empty() { out.extend(seen.into_iter().map(|(a, b)| Mark::new("credits", a, b))); }
        else if let Some((a, b)) = agreed(&ends, 300.0).filter(|x| long - x.1 < 60.0) { out.push(Mark::new("credits", a, if long - b < 20.0 { long } else { b })); }
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start)); (out, mates)
}

/// Works through everything nobody looked at yet, newest first, and steps aside while the computer is needed.
pub async fn run(app: Arc<App>) {
    tokio::time::sleep(Duration::from_secs(20)).await;
    loop {
        let worked = if app.settings().find_marks { next(&app).await.unwrap_or_else(|e| { tracing::warn!("looking for intros and credits: {e:#}"); false }) } else { false };
        app.marks.now.lock().unwrap().clear();
        if worked { continue; }
        tokio::select! { _ = app.marks.kick.notified() => {}, _ = tokio::time::sleep(Duration::from_secs(120)) => { let n = &mut *app.marks.passed.lock().unwrap(); if crate::app::now() % 3600 < 120 { n.clear(); } } }
    }
}
async fn free(app: &App) -> bool {
    while app.plays.converting() { tokio::time::sleep(Duration::from_secs(15)).await; }
    app.settings().find_marks
}
async fn next(app: &Arc<App>) -> anyhow::Result<bool> {
    let passed = app.marks.passed.lock().unwrap().clone();
    let todo: Vec<(i64, String)> = sqlx::query_as("SELECT f.id, f.path FROM files f LEFT JOIN marks m ON m.file_id = f.id WHERE m.file_id IS NULL OR m.size != f.size OR m.mtime != f.mtime ORDER BY f.added DESC, f.id DESC").fetch_all(&app.db).await?;
    // Those on a drive that is not there are passed over in one go.
    let mut one = None; for (id, path) in todo { if passed.contains(&id) { continue; } if Path::new(&path).is_file() { one = Some(id); break; } app.marks.passed.lock().unwrap().insert(id); }
    let Some(id) = one else { return Ok(false) };
    let Some(f): Option<File> = sqlx::query_as(&format!("{FILES} WHERE f.id = ?")).bind(id).fetch_optional(&app.db).await? else { return Ok(true) };
    let all: Vec<File> = match f.season { Some(s) => sqlx::query_as(&format!("{FILES} WHERE f.title_id = ? AND e.season = ? ORDER BY e.number, f.id")).bind(f.title_id).bind(s).fetch_all(&app.db).await?, None => vec![f] };
    // Those that had too little to compare with get another try now that there is more.
    let most = all.len().saturating_sub(1).min(3) as i64;
    let mut seen = Seen { map: HashMap::new(), order: VecDeque::new() };
    for f in &all {
        let again = f.mates.is_some_and(|m| m < most) && !f.found.as_deref().unwrap_or("").contains("intro");
        if (f.looked.is_some() && !again) || passed.contains(&f.id) { continue; }
        if !free(app).await { return Ok(true); }
        if !Path::new(&f.path).is_file() { app.marks.passed.lock().unwrap().insert(f.id); continue; }
        *app.marks.now.lock().unwrap() = f.season.map_or(f.title.clone(), |s| format!("{}, season {s}", f.title));
        let (found, mates) = study(app, f, &all, &mut seen).await;
        tracing::debug!("{}: {found:?}", f.path);
        // It may have been removed in the meantime.
        sqlx::query("INSERT INTO marks (file_id, size, mtime, mates, found) SELECT id, ?, ?, ?, ? FROM files WHERE id = ? ON CONFLICT(file_id) DO UPDATE SET size = excluded.size, mtime = excluded.mtime, mates = excluded.mates, found = excluded.found")
            .bind(f.size).bind(f.mtime).bind(mates.min(1000) as i64).bind(serde_json::to_string(&found)?).bind(f.id).execute(&app.db).await?;
    }
    Ok(true)
}

/// What is known about a file: the names in it, and what was found.
pub async fn of(app: &App, file: i64, p: &Probe) -> Vec<Mark> {
    let found: Option<String> = sqlx::query_scalar("SELECT found FROM marks WHERE file_id = ?").bind(file).fetch_optional(&app.db).await.ok().flatten();
    found.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| named(p))
}
/// Whoever stops here has seen it: only names follow.
pub fn over(marks: &[Mark], long: f64) -> Option<f64> { marks.iter().filter(|m| m.kind == "credits" && m.start > long * 0.7).map(|m| m.start).reduce(f64::max) }

pub async fn status(app: &App) -> anyhow::Result<Value> {
    let (all, done): (i64, i64) = sqlx::query_as("SELECT COUNT(*), COUNT(m.file_id) FROM files f LEFT JOIN marks m ON m.file_id = f.id AND m.size = f.size AND m.mtime = f.mtime").fetch_one(&app.db).await?;
    Ok(json!({ "all": all, "done": done, "now": *app.marks.now.lock().unwrap() }))
}
/// The owner is not happy with what was found for a title.
pub async fn again(State(app): S, _: Admin, Part(id): Part<i64>) -> R<Json<Value>> {
    sqlx::query("DELETE FROM marks WHERE file_id IN (SELECT id FROM files WHERE title_id = ?)").bind(id).execute(&app.db).await?;
    sqlx::query("DELETE FROM ads WHERE file_id IN (SELECT f.id FROM files f JOIN libraries l ON l.id = f.library_id AND l.ads = 1 WHERE f.title_id = ?)").bind(id).execute(&app.db).await?;
    app.marks.passed.lock().unwrap().clear(); app.marks.kick.notify_one(); app.ads.kick.notify_one();
    Ok(Json(json!({})))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Numbers that look random but are the same every time.
    fn noise(seed: u32, n: usize) -> Vec<u32> { let mut x = seed.wrapping_mul(2654435761) | 1; (0..n).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x }).collect() }
    fn secs(t: f64) -> usize { (t / STEP) as usize }

    #[test] fn finds_the_theme() {
        let theme = noise(7, secs(60.0));
        let ep = |seed: u32, at: f64| -> Vec<u32> { let mut v = noise(seed, secs(at)); v.extend(theme.iter().enumerate().map(|(i, x)| x ^ (1 << (i % 32)))); v.extend(noise(seed + 99, secs(300.0))); v };
        let (a, b, c) = (ep(1, 95.0), ep(2, 0.0), ep(3, 40.0));
        let p = shared(&a, &b, 14.0); assert_eq!(p.len(), 1); assert!((p[0].0 - 95.0).abs() < 1.0 && (p[0].1 - 155.0).abs() < 2.0, "{p:?}");
        // One of the neighbours is a special without the theme.
        let got = agreed(&[p, shared(&a, &c, 14.0), shared(&a, &noise(8, secs(400.0)), 14.0)], 200.0).unwrap();
        assert!((got.0 - 95.0).abs() < 1.0 && (got.1 - 155.0).abs() < 2.0, "{got:?}");
    }
    #[test] fn not_an_intro() {
        assert!(shared(&noise(1, 3000), &noise(2, 3000), 14.0).is_empty());
        assert!(shared(&vec![5; 900], &vec![5; 900], 14.0).is_empty(), "silence");
        assert_eq!(agreed(&[vec![(0.0, 500.0)]], 200.0), None, "the same episode twice");
        assert_eq!(agreed(&[vec![(10.0, 40.0)], vec![], vec![(300.0, 330.0)], vec![]], 200.0), None, "one neighbour is not enough");
        assert_eq!(agreed(&[vec![(10.0, 40.0)]], 200.0), Some((10.0, 40.0)));
    }
    #[test] fn sees_rolling_names() {
        let mut f = vec![4u8; W * H]; assert_eq!(look(&f), Look::Black);
        for y in 60..120 { for x in 120..200 { if (x + y) % 4 == 0 { f[y * W + x] = 230; } } } assert_eq!(look(&f), Look::Text);
        assert_eq!(look(&vec![90; W * H]), Look::Other);
        let mut dim = vec![4u8; W * H]; for (i, p) in dim.iter_mut().enumerate() { *p = (i % 23) as u8 + if i % 90 == 0 { 120 } else { 0 }; } assert_eq!(look(&dim), Look::Other, "a night scene");
        let v = |s: &str| s.chars().map(|c| match c { 't' => Look::Text, 'b' => Look::Black, 'd' => Look::Dense, _ => Look::Other }).collect::<Vec<_>>();
        assert_eq!(rolls(&v(&format!("{}{}b{}{}", "o".repeat(40), "t".repeat(30), "t".repeat(30), "o".repeat(50))), 1.0, 30.0), [(40.0, 101.0)]);
        assert_eq!(rolls(&v(&format!("{}{}t{}t{}", "o".repeat(40), "b".repeat(10), "b".repeat(25), "t".repeat(12))), 1.0, 12.0), [(40.0, 89.0)], "whole pictures that are far apart");
        assert!(rolls(&v(&format!("{}ttttt{}", "o".repeat(40), "o".repeat(40))), 1.0, 12.0).is_empty(), "a title card");
        assert_eq!(rolls(&v(&format!("{}{}{}ttt", "o".repeat(40), "t".repeat(30), "d".repeat(90))), 1.0, 30.0), [(40.0, 163.0)], "names packed closely");
        assert_eq!(rolls(&v(&format!("{}ttttt{}{}", "o".repeat(40), "d".repeat(40), "t".repeat(40))), 1.0, 30.0), [(85.0, 125.0)], "a dark scene before the names");
    }
    #[test] fn seen_from_the_names_on() {
        let m = [Mark::new("intro", 5.0, 60.0), Mark::new("credits", 5400.0, 5500.0), Mark::new("credits", 5600.0, 5900.0)];
        assert_eq!(over(&m, 6000.0), Some(5600.0)); assert_eq!(over(&m[..1], 6000.0), None);
    }
}
