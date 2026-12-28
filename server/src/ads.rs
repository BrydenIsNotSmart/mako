//! Commercials in recordings. comskip looks for them, and what it finds goes in a small .edl file next to the video:
//! nothing is ever cut out, and other players understand that file too. Libraries can be looked through as well.
use std::{collections::HashSet, path::{Path, PathBuf}, process::Stdio, sync::{Arc, Mutex}, time::Duration};

use serde_json::{Value, json};
use tokio::process::Command;

use crate::{app::{App, now}, marks::Mark, probe};

/// The command, or nothing when it is not on this computer.
pub fn installed(cmd: String) -> String { if std::process::Command::new(&cmd).arg("--help").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok() { cmd } else { String::new() } }
pub fn beside(video: &Path) -> PathBuf { video.with_extension("edl") }

/// Lines of "start end kind" in seconds. Kind 0 is something to cut and 3 a commercial; the rest is not for skipping.
fn parse(s: &str) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = s.lines().filter_map(|l| { let mut w = l.split_whitespace(); let (a, b): (f64, f64) = (w.next()?.parse().ok()?, w.next()?.parse().ok()?); (matches!(w.next(), Some("0" | "3")) && a >= 0.0 && b - a >= 5.0 && b.is_finite()).then_some((a, b)) }).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0)); v.truncate(200); v
}
async fn read(video: &Path) -> Vec<(f64, f64)> { match tokio::fs::read_to_string(beside(video)).await { Ok(s) if s.len() < 100_000 => parse(&s), _ => vec![] } }

/// Commercials minus the pieces that are the programme's own.
fn without(ads: Vec<(f64, f64)>, own: &[(f64, f64)]) -> Vec<(f64, f64)> {
    own.iter().fold(ads, |v, o| v.into_iter().flat_map(|a| if o.1 <= a.0 || o.0 >= a.1 { vec![a] } else { vec![(a.0, o.0), (o.1, a.1)] }).filter(|a| a.1 - a.0 >= 5.0).collect())
}

/// Commercials of a file. What lies next to it counts most; for the rest of a library, what was found is in the database.
pub async fn of(app: &App, file: i64, video: &Path, own: &[Mark]) -> Vec<Mark> {
    let mut v = read(video).await;
    if v.is_empty() && file > 0 { v = sqlx::query_scalar::<_, String>("SELECT a.found FROM ads a JOIN files f ON f.id = a.file_id AND f.size = a.size AND f.mtime = a.mtime WHERE a.file_id = ?").bind(file).fetch_optional(&app.db).await.ok().flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(); }
    // An intro between two commercials often counts as one of them.
    let own = own.iter().map(|m| (m.start, m.end)).collect::<Vec<_>>();
    without(v, &own).into_iter().map(|(start, end)| Mark { kind: "ads".into(), start, end }).collect()
}

/// One video at a time, recordings and libraries together.
static ONE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

/// Looks through a new recording in the background, out of everyone's way.
pub fn find(app: Arc<App>, video: PathBuf) {
    if app.cfg.comskip.is_empty() { return; }
    tokio::spawn(async move {
        let _one = ONE.acquire().await;
        match keep(&app, &video).await { Ok(n) => tracing::info!("{n} commercial breaks found in {}", video.file_name().unwrap_or_default().to_string_lossy()), Err(e) => tracing::warn!("looking for commercials: {e:#}") }
    });
}
async fn keep(app: &App, video: &Path) -> anyhow::Result<usize> {
    let found = look(app, video, probe::file(&app.cfg.ffprobe, video).await?.duration).await?; if found.is_empty() { return Ok(0); }
    let text: String = found.iter().map(|(a, b)| format!("{a:.2}\t{b:.2}\t3\n")).collect();
    let (tmp, out) = (video.with_extension("edl.part"), beside(video));
    tokio::fs::write(&tmp, text).await?; tokio::fs::rename(tmp, out).await?;
    Ok(found.len())
}
/// A folder of its own for each search, gone afterwards, also when the search is given up halfway.
struct Desk(PathBuf);
impl Drop for Desk { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
async fn look(app: &App, video: &Path, long: f64) -> anyhow::Result<Vec<(f64, f64)>> {
    let desk = Desk(app.cfg.data.join("cache").join(format!("ads-{}", crate::app::random_id(8)))); let dir = &desk.0;
    tokio::fs::create_dir_all(dir).await?;
    let ini = dir.join("comskip.ini");
    tokio::fs::write(&ini, "detect_method=43\noutput_default=0\noutput_edl=1\nedl_skip_field=3\nthread_count=2\nlive_tv=0\nverbose=0\n").await?;
    let mut c = if cfg!(unix) { let mut c = Command::new("nice"); c.args(["-n", "15"]).arg(&app.cfg.comskip); c } else { Command::new(&app.cfg.comskip) };
    c.arg(format!("--ini={}", ini.display())).arg(format!("--output={}", dir.display())).arg("--output-filename=ads").arg(video).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    // Its exit code only says whether it found any.
    tokio::time::timeout(Duration::from_secs(4 * 3600), c.status()).await.map_err(|_| anyhow::anyhow!("it took too long"))??;
    let found = parse(&tokio::fs::read_to_string(dir.join("ads.edl")).await.unwrap_or_default());
    // Half a programme is no commercial break: a wrong guess is worse than none.
    Ok(if found.iter().map(|a| a.1 - a.0).sum::<f64>() > long * 0.5 { vec![] } else { found })
}

/* ---------- Whole libraries ---------- */

/// What is being looked through: its library and title. `kick` wakes the worker when a library was switched on.
#[derive(Default)]
pub struct Ads { now: Mutex<(i64, String)>, pub kick: tokio::sync::Notify, /// Not where they should be, perhaps because a drive is off. Tried again later
    away: Mutex<HashSet<i64>> }

/// Goes through the libraries that want it, newest first. Nothing is written next to those files: folders may be read only, and they are not Mako's.
pub async fn run(app: Arc<App>) {
    if app.cfg.comskip.is_empty() { return; }
    tokio::time::sleep(Duration::from_secs(30)).await;
    loop {
        let worked = next(&app).await.unwrap_or_else(|e| { tracing::warn!("looking for commercials: {e:#}"); false });
        *app.ads.now.lock().unwrap() = Default::default();
        if worked { continue; }
        app.ads.away.lock().unwrap().clear();
        tokio::select! { _ = app.ads.kick.notified() => {}, _ = tokio::time::sleep(Duration::from_secs(300)) => {} }
    }
}
async fn next(app: &App) -> anyhow::Result<bool> {
    while app.plays.converting() { tokio::time::sleep(Duration::from_secs(15)).await; }
    let away = app.ads.away.lock().unwrap().clone();
    // A file from the last minutes may still be growing, or be a recording that is about to be looked through anyway.
    let file: Option<(i64, i64, String, i64, i64, f64, String)> = sqlx::query_as::<_, (i64, i64, String, i64, i64, f64, String)>("SELECT f.id, f.library_id, f.path, f.size, f.mtime, f.duration, t.title FROM files f JOIN libraries l ON l.id = f.library_id AND l.ads = 1 JOIN titles t ON t.id = f.title_id LEFT JOIN ads a ON a.file_id = f.id WHERE (a.file_id IS NULL OR a.size != f.size OR a.mtime != f.mtime) AND f.mtime < ? ORDER BY f.added DESC, f.id DESC LIMIT ?")
        .bind(now() - 600).bind(away.len() as i64 + 1).fetch_all(&app.db).await?.into_iter().find(|f| !away.contains(&f.0));
    let Some((id, library, path, size, mtime, long, title)) = file else { return Ok(false) };
    let video = Path::new(&path);
    if !video.is_file() { app.ads.away.lock().unwrap().insert(id); return Ok(true); }
    let found = if beside(video).is_file() || long < 300.0 { vec![] } else {
        let _one = ONE.acquire().await?;
        *app.ads.now.lock().unwrap() = (library, title);
        // Switched off, or gone, while it was busy with this one.
        let off = async { loop { tokio::time::sleep(Duration::from_secs(5)).await; if let Ok(None) = sqlx::query_scalar::<_, i64>("SELECT 1 FROM files f JOIN libraries l ON l.id = f.library_id AND l.ads = 1 WHERE f.id = ?").bind(id).fetch_optional(&app.db).await { break; } } };
        tokio::select! {
            // A file that cannot be read is not tried again until it changes.
            r = look(app, video, long) => { let v = r.unwrap_or_else(|e| { tracing::warn!("no commercials for {path}: {e:#}"); vec![] }); tracing::debug!("{path}: {v:?}"); v }
            _ = off => return Ok(true),
        }
    };
    sqlx::query("INSERT INTO ads (file_id, size, mtime, found) SELECT id, ?, ?, ? FROM files WHERE id = ? ON CONFLICT(file_id) DO UPDATE SET size = excluded.size, mtime = excluded.mtime, found = excluded.found")
        .bind(size).bind(mtime).bind(serde_json::to_string(&found)?).bind(id).execute(&app.db).await?;
    Ok(true)
}
/// How far a library is, or nothing when it is not looked through.
pub async fn progress(app: &App, library: i64) -> anyhow::Result<Value> {
    let done: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM files f JOIN ads a ON a.file_id = f.id AND a.size = f.size AND a.mtime = f.mtime WHERE f.library_id = ?").bind(library).fetch_one(&app.db).await?;
    let n = app.ads.now.lock().unwrap().clone();
    Ok(json!({ "done": done, "now": if n.0 == library { n.1 } else { String::new() } }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn reads_edl() {
        assert_eq!(parse("600.10\t780.5\t3\n0.00 45.00 0\n100 102 3\n5 90 1\nx y 3\n900 800 3\n"), [(0.0, 45.0), (600.1, 780.5)]);
        assert_eq!(without(vec![(311.0, 463.0), (900.0, 1000.0)], &[(311.9, 357.7), (3000.0, 3100.0)]), [(357.7, 463.0), (900.0, 1000.0)]);
        assert_eq!(beside(Path::new("/a/B S01E01.mkv")), Path::new("/a/B S01E01.edl"));
    }
}
