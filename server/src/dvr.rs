//! Recordings: one programme, or every airing of a show on a channel.
use std::{collections::HashMap, path::PathBuf, process::Stdio, sync::Arc, time::Duration};

use axum::{Json, extract::{Path, State}};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::FromRow;
use tokio::{io::AsyncWriteExt, process::Command};

use crate::{app::{App, E, R, S, now}, auth::User, live, probe, tuner::{Why, tune}};

#[derive(FromRow, Clone)]
struct Rec { id: i64, user_id: Option<i64>, rule_id: Option<i64>, channel_id: String, channel: String, title: String, sub: String, descr: String, genre: String, start: i64, stop: i64, state: String, error: Option<String>, path: Option<String>, duration: f64 }
const COLS: &str = "id, user_id, rule_id, channel_id, channel, title, sub, descr, genre, start, stop, state, error, path, duration";

/// Turns rules into scheduled recordings. An episode that is already recorded is not recorded again.
pub async fn plan(app: &App) -> anyhow::Result<()> {
    sqlx::query("INSERT OR IGNORE INTO recordings (user_id, rule_id, channel_id, channel, title, sub, descr, genre, start, stop)
        SELECT r.user_id, r.id, c.id, c.name, p.title, p.sub, p.descr, p.genre, p.start, p.stop FROM rules r JOIN channels c ON c.id = r.channel_id JOIN programmes p ON p.ch = c.guide AND p.title = r.title COLLATE NOCASE
        WHERE p.stop > ?1 AND NOT EXISTS (SELECT 1 FROM recordings x WHERE x.title = p.title AND p.sub != '' AND x.sub = p.sub AND x.state != 'failed') GROUP BY r.id, CASE p.sub WHEN '' THEN p.start ELSE p.sub END HAVING p.start = MIN(p.start)").bind(now()).execute(&app.db).await?;
    // The guide moved a show that has not started: follow it by dropping the old slot.
    sqlx::query("DELETE FROM recordings WHERE state = 'scheduled' AND rule_id IS NOT NULL AND start > ?1 AND EXISTS (SELECT 1 FROM channels c JOIN programmes p ON p.ch = c.guide WHERE c.id = channel_id AND p.start <= recordings.start AND p.stop > recordings.start AND p.title != recordings.title)").bind(now()).execute(&app.db).await?;
    Ok(())
}

pub async fn run(app: Arc<App>) {
    let _ = sqlx::query("UPDATE recordings SET state = 'scheduled' WHERE state IN ('recording', 'saving')").execute(&app.db).await;
    let mut going: HashMap<i64, tokio::task::JoinHandle<()>> = HashMap::new();
    loop {
        let (t, s) = (now(), app.settings());
        going.retain(|_, h| !h.is_finished());
        let _ = sqlx::query("UPDATE recordings SET state = 'failed', error = 'The server was off when this aired.' WHERE state = 'scheduled' AND stop + ? <= ?").bind(s.pad_after).bind(t).execute(&app.db).await;
        let due: Vec<Rec> = sqlx::query_as(&format!("SELECT {COLS} FROM recordings WHERE state = 'scheduled' AND start - ? <= ? AND stop + ? > ?")).bind(s.pad_before).bind(t).bind(s.pad_after).bind(t).fetch_all(&app.db).await.unwrap_or_default();
        for r in due {
            let (app, id) = (app.clone(), r.id);
            let _ = sqlx::query("UPDATE recordings SET state = 'recording', error = NULL WHERE id = ?").bind(id).execute(&app.db).await;
            going.insert(id, tokio::spawn(async move {
                let end = r.stop + app.settings().pad_after;
                let res = record(&app, &r, end).await;
                let q = match res {
                    Ok((path, p)) => sqlx::query("UPDATE recordings SET state = 'done', error = NULL, path = ?, duration = ?, probe = ? WHERE id = ?").bind(path.to_string_lossy().into_owned()).bind(p.duration).bind(serde_json::to_string(&p).unwrap_or_default()).bind(id),
                    Err(e) => { tracing::warn!("recording {id}: {}", crate::stream::redact(&format!("{e:#}"))); sqlx::query("UPDATE recordings SET state = 'failed', error = ? WHERE id = ?").bind(crate::stream::redact(&format!("{e:#}"))).bind(id) }
                };
                let _ = q.execute(&app.db).await;
            }));
        }
        if s.keep_days > 0 {
            let old: Vec<(i64, Option<String>)> = sqlx::query_as("SELECT id, path FROM recordings WHERE state = 'done' AND stop < ? LIMIT 20").bind(t - s.keep_days * 86400).fetch_all(&app.db).await.unwrap_or_default();
            for (id, path) in old {
                tracing::info!("recording {id} is older than {} days and was removed", s.keep_days);
                erase(&app, path).await; let _ = sqlx::query("DELETE FROM recordings WHERE id = ?").bind(id).execute(&app.db).await;
            }
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}
/// Only files Mako itself wrote into the recordings folder are ever deleted.
async fn erase(app: &App, path: Option<String>) {
    if let Some(p) = path.map(PathBuf::from) && p.starts_with(app.record_dir()) { let _ = tokio::fs::remove_file(&p).await; if let Some(d) = p.parent() { let _ = tokio::fs::remove_dir(d).await; } }
}
/// Only a clear answer ends a recording: a database that is busy for a moment does not.
async fn stopped(app: &App, id: i64) -> bool { sqlx::query_scalar::<_, String>("SELECT state FROM recordings WHERE id = ?").bind(id).fetch_optional(&app.db).await.is_ok_and(|s| s.as_deref() != Some("recording")) }

/// The stretches of a recording on disk, oldest first. Versions before 24 December 2026 wrote a single one without a number.
async fn parts(dir: &std::path::Path, stem: &str) -> std::io::Result<Vec<(u32, PathBuf)>> {
    let (mut v, mut d) = (vec![], tokio::fs::read_dir(dir).await?);
    while let Some(f) = d.next_entry().await? {
        let name = f.file_name().to_string_lossy().into_owned();
        let Some(n) = name.strip_prefix(stem).and_then(|n| n.strip_suffix("part")) else { continue };
        if let Some(n) = if n.is_empty() { Some(0) } else { n.strip_suffix('.').and_then(|n| n.parse().ok()) } { v.push((n, f.path())); }
    }
    v.sort(); Ok(v)
}
/// What ffmpeg's concat reader wants.
fn playlist(parts: &[PathBuf]) -> String { parts.iter().map(|p| format!("file '{}'\n", p.to_string_lossy().replace('\'', "'\\''"))).collect() }

/// Reads from the same tuner as everyone watching. An outage or a restart begins a new stretch on a clock of its own,
/// and the stretches are joined at the end, so it costs seconds rather than the recording.
async fn record(app: &Arc<App>, r: &Rec, end: i64) -> anyhow::Result<(PathBuf, probe::Probe)> {
    let safe = |s: &str| s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).take(80).collect::<String>().trim().trim_matches('.').to_string();
    let when = chrono::DateTime::from_timestamp(r.start, 0).unwrap_or_default().with_timezone(&chrono::Local).format("%Y-%m-%d %H%M");
    let title = safe(&r.title); let title = if title.is_empty() { "Recording".into() } else { title };
    let dir = app.record_dir().join(&title);
    tokio::fs::create_dir_all(&dir).await.map_err(|_| anyhow::anyhow!("The recordings folder cannot be written to."))?;
    let base = format!("{title} - {when}{}", if r.sub.is_empty() { String::new() } else { format!(" - {}", safe(&r.sub)) });
    let (stem, mkv) = (format!(".{base}.{}.", r.id), dir.join(format!("{base} [{}].mkv", r.id)));
    let mut n = parts(&dir, &stem).await?.last().map_or(0, |p| p.0);
    let mut trouble = "The channel did not send any video.".to_string();
    let mut first = n == 0 && !dir.join(format!("{stem}part")).exists();
    while now() < end && !stopped(app, r.id).await {
        match tune(app, &r.channel_id, Why::Record).await {
            Err(e) => trouble = e.1,
            Ok(h) => match h.tuner.ready(0.0).await {
                Err(e) => trouble = e.1,
                Ok(()) => {
                    // If someone has been watching, the part that already aired is still in the buffer.
                    let w = h.tuner.window();
                    let from = if first { (r.start - app.settings().pad_before) as f64 - w.lag() } else { w.edge };
                    first = false;
                    let Some(m) = h.tuner.mark(from) else { continue };
                    n += 1;
                    let mut out = tokio::fs::File::create(dir.join(format!("{stem}{n}.part"))).await?;
                    let (mut rd, mut check) = (h.tuner.reader(m), now());
                    loop {
                        let b = tokio::time::timeout(Duration::from_secs(5), rd.next()).await;
                        let t = now();
                        match b { Ok(Some(b)) => out.write_all(&b).await?, Ok(None) => break, Err(_) => {} }
                        if t >= end { break; }
                        if t - check >= 5 { check = t; if stopped(app, r.id).await { break; } }
                    }
                    out.flush().await?;
                }
            }
        }
        if now() < end { tokio::time::sleep(Duration::from_secs(4)).await; }
    }
    let all: Vec<PathBuf> = parts(&dir, &stem).await?.into_iter().map(|p| p.1).collect();
    // One stretch without a picture in it would end the joined video early.
    let mut good = vec![];
    for p in &all { if tokio::fs::metadata(p).await?.len() >= 100_000 && probe::file(&app.cfg.ffprobe, p).await.is_ok_and(|x| x.video.is_some()) { good.push(p.clone()); } }
    if good.is_empty() { for p in &all { if tokio::fs::metadata(p).await?.len() < 100_000 { let _ = tokio::fs::remove_file(p).await; } } anyhow::bail!("{trouble}"); }
    // Repackaged so that seeking works everywhere.
    let list = dir.join(format!("{stem}list"));
    tokio::fs::write(&list, playlist(&good)).await?;
    let ok = Command::new(&app.cfg.ffmpeg).args(["-v", "error", "-nostdin", "-y", "-fflags", "+genpts+igndts", "-f", "concat", "-safe", "0", "-i"]).arg(&list).args(["-map", "0:v:0", "-map", "0:a?", "-c", "copy"]).arg(&mkv).stdin(Stdio::null()).status().await?.success();
    let _ = tokio::fs::remove_file(&list).await;
    if !ok { anyhow::bail!("The recording could not be saved as a video file. The raw copy is still in the recordings folder."); }
    for p in &all { let _ = tokio::fs::remove_file(p).await; }
    let p = probe::file(&app.cfg.ffprobe, &mkv).await?;
    Ok((mkv, p))
}

fn out(r: &Rec) -> Value { json!({ "id": r.id, "ruleId": r.rule_id, "channelId": r.channel_id, "channel": r.channel, "title": r.title, "sub": r.sub, "desc": r.descr, "genre": r.genre, "start": r.start, "stop": r.stop, "state": r.state, "error": r.error, "duration": r.duration, "still": r.path.as_ref().filter(|_| r.state == "done").map(|_| format!("rec:{}", r.id)) }) }
pub async fn list(State(app): S, u: User) -> R<Json<Value>> {
    u.live()?;
    let r: Vec<Rec> = sqlx::query_as(&format!("SELECT {COLS} FROM recordings WHERE state != 'skipped' ORDER BY start DESC LIMIT 500")).fetch_all(&app.db).await?;
    let rules: Vec<(i64, String, String)> = sqlx::query_as("SELECT r.id, r.title, COALESCE(c.name, '') FROM rules r LEFT JOIN channels c ON c.id = r.channel_id ORDER BY r.title").fetch_all(&app.db).await?;
    Ok(Json(json!({ "recordings": r.iter().map(out).collect::<Vec<_>>(), "rules": rules.iter().map(|(i, t, c)| json!({ "id": i, "title": t, "channel": c })).collect::<Vec<_>>() })))
}
#[derive(Deserialize)]
pub struct New { channel: String, programme: i64, #[serde(default)] series: bool }
pub async fn add(State(app): S, u: User, Json(b): Json<New>) -> R<Json<Value>> {
    u.may_record()?;
    let c = live::channel(&app, &b.channel).await?;
    let p: (String, String, String, String, i64, i64) = sqlx::query_as("SELECT title, sub, descr, genre, start, stop FROM programmes WHERE id = ? AND ch = ?").bind(b.programme).bind(c.guide).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    if p.5 <= now() { return Err(E::bad("That has already finished.")); }
    let mut rule = None;
    if b.series { rule = Some(sqlx::query_scalar::<_, i64>("INSERT INTO rules (user_id, channel_id, title) VALUES (?,?,?) ON CONFLICT(channel_id, title) DO UPDATE SET title = title RETURNING id").bind(u.id).bind(&c.id).bind(&p.0).fetch_one(&app.db).await?); }
    sqlx::query("INSERT INTO recordings (user_id, rule_id, channel_id, channel, title, sub, descr, genre, start, stop) VALUES (?,?,?,?,?,?,?,?,?,?) ON CONFLICT(channel_id, start) DO UPDATE SET rule_id = COALESCE(excluded.rule_id, rule_id), state = CASE WHEN state IN ('failed', 'skipped') THEN 'scheduled' ELSE state END, error = NULL")
        .bind(u.id).bind(rule).bind(&c.id).bind(&c.name).bind(&p.0).bind(&p.1).bind(&p.2).bind(&p.3).bind(p.4).bind(p.5).execute(&app.db).await?;
    if b.series { plan(&app).await?; }
    Ok(Json(json!({})))
}
/// Cancels, stops, or deletes, depending on where the recording is.
pub async fn remove(State(app): S, u: User, Path(id): Path<i64>) -> R<Json<Value>> {
    let r: Rec = sqlx::query_as(&format!("SELECT {COLS} FROM recordings WHERE id = ?")).bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    if !u.admin && r.user_id != Some(u.id) { return Err(E::denied("Only the person who made this recording, or the owner, can remove it.")); }
    if r.state == "recording" { sqlx::query("UPDATE recordings SET state = 'saving' WHERE id = ?").bind(id).execute(&app.db).await?; return Ok(Json(json!({ "stopped": true }))); }
    // Kept as a marker, or the series rule would schedule it again.
    if r.state == "scheduled" && r.rule_id.is_some() { sqlx::query("UPDATE recordings SET state = 'skipped' WHERE id = ?").bind(id).execute(&app.db).await?; return Ok(Json(json!({}))); }
    erase(&app, r.path).await;
    sqlx::query("DELETE FROM recordings WHERE id = ?").bind(id).execute(&app.db).await?;
    Ok(Json(json!({})))
}
pub async fn drop_rule(State(app): S, u: User, Path(id): Path<i64>) -> R<Json<Value>> {
    let owner: i64 = sqlx::query_scalar("SELECT user_id FROM rules WHERE id = ?").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    if !u.admin && owner != u.id { return Err(E::denied("Only the person who set this up, or the owner, can stop it.")); }
    sqlx::query("DELETE FROM recordings WHERE rule_id = ? AND state = 'scheduled'").bind(id).execute(&app.db).await?;
    sqlx::query("DELETE FROM rules WHERE id = ?").bind(id).execute(&app.db).await?;
    Ok(Json(json!({})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test] async fn stretches_in_order() {
        let d = std::env::temp_dir().join(format!("mako-dvr-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap();
        for f in [".It's on.7.part", ".It's on.7.2.part", ".It's on.7.10.part", ".It's on.7.list", ".It's on.71.1.part", "It's on [7].mkv"] { std::fs::write(d.join(f), "").unwrap(); }
        let p = parts(&d, ".It's on.7.").await.unwrap();
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(p.iter().map(|p| p.0).collect::<Vec<_>>(), [0, 2, 10]);
        assert!(playlist(&[p[1].1.clone()]).ends_with("/.It'\\''s on.7.2.part'\n"));
    }
}
