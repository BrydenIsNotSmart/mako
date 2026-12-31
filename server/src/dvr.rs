//! Recordings: one programme, or a series. What to record is decided in plan.rs; this does it and puts the result where it belongs.
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, process::Stdio, sync::{Arc, Mutex}, time::Duration};

use axum::{Json, extract::{Path as P, State}};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::FromRow;
use tokio::{io::AsyncWriteExt, process::Command};

use crate::{ads, app::{App, E, R, S, now}, auth::{Admin, User}, library::{self, Library}, live, parse, plan::{self, AIRING, Airing, Rule, plan}, probe, stream::redact, tuner::{Why, tune}};

#[derive(FromRow, Clone)]
struct Rec { id: i64, user_id: Option<i64>, rule_id: Option<i64>, channel_id: String, channel: String, title: String, sub: String, descr: String, genre: String, start: i64, stop: i64, state: String, error: Option<String>, path: Option<String>, duration: f64,
    season: Option<i64>, episode: Option<i64>, fresh: Option<bool>, movie: bool, date: String, size: Option<i64>, clash: Option<String>, library_id: Option<i64>, early: Option<i64>, late: Option<i64>, ads: Option<bool> }
/// With what the series says filled in where the recording itself says nothing.
const COLS: &str = "r.id, r.user_id, r.rule_id, r.channel_id, r.channel, r.title, r.sub, r.descr, r.genre, r.start, r.stop, r.state, r.error, r.path, r.duration, r.season, r.episode, r.fresh, r.movie, r.date, r.size, r.clash,
    COALESCE(r.library_id, u.library_id) AS library_id, COALESCE(r.early, u.early) AS early, COALESCE(r.late, u.late) AS late, COALESCE(r.ads, u.ads) AS ads FROM recordings r LEFT JOIN rules u ON u.id = r.rule_id";
impl Rec {
    fn early(&self, app: &App) -> i64 { self.early.unwrap_or(app.settings().pad_before) }
    fn late(&self, app: &App) -> i64 { self.late.unwrap_or(app.settings().pad_after) }
    fn ads(&self, app: &App) -> bool { self.ads.unwrap_or(app.settings().find_ads) }
    /// Which library it goes to. 0 is the recordings folder.
    fn shelf(&self, app: &App) -> i64 { self.library_id.unwrap_or_else(|| { let s = app.settings(); if self.movie { s.record_movies } else { s.record_shows } }) }
}

/// Sources that a recording is waiting for. One that is only recording extra minutes makes room.
static WAITING: Mutex<Vec<(i64, String)>> = Mutex::new(vec![]);
fn wait_for(source: i64, channel: &str, on: bool) { let mut w = WAITING.lock().unwrap(); w.retain(|x| x.1 != channel); if on { w.push((source, channel.into())); } }
fn wanted(source: i64, channel: &str) -> bool { WAITING.lock().unwrap().iter().any(|w| w.0 == source && w.1 != channel) }

pub async fn run(app: Arc<App>) {
    // A restart in the middle: these go on, or are at least put together from what there is.
    let mut cut: Vec<i64> = sqlx::query_scalar("SELECT id FROM recordings WHERE state IN ('recording', 'saving')").fetch_all(&app.db).await.unwrap_or_default();
    let mut going: HashMap<i64, tokio::task::JoinHandle<()>> = HashMap::new(); let mut planned = 0;
    loop {
        let (t, s) = (now(), app.settings());
        going.retain(|_, h| !h.is_finished());
        let _ = sqlx::query("UPDATE recordings SET state = 'failed', error = COALESCE(clash, 'The server was off when this aired.') WHERE state = 'scheduled' AND stop <= ?").bind(t).execute(&app.db).await;
        // The query casts a wide net; how early or late is up to each recording.
        let due: Vec<Rec> = sqlx::query_as(&format!("SELECT {COLS} WHERE r.state = 'scheduled' AND r.start - 7200 <= ?1 AND r.stop > ?1")).bind(t).fetch_all(&app.db).await.unwrap_or_default();
        let mut due: Vec<Rec> = due.into_iter().filter(|r| r.start - r.early(&app) <= t && r.stop > t && !going.contains_key(&r.id)).collect();
        for id in cut.drain(..) { due.extend(sqlx::query_as::<_, Rec>(&format!("SELECT {COLS} WHERE r.id = ?")).bind(id).fetch_optional(&app.db).await.ok().flatten()); }
        for r in due {
            let (app, id) = (app.clone(), r.id);
            let _ = sqlx::query("UPDATE recordings SET state = CASE state WHEN 'saving' THEN state ELSE 'recording' END, error = NULL, clash = NULL WHERE id = ?").bind(id).execute(&app.db).await;
            going.insert(id, tokio::spawn(async move {
                let res = record(&app, &r).await; wait_for(0, &r.channel_id, false);
                match res {
                    Ok(d) => {
                        // The file is there, so it must not get lost because the database was busy for a moment.
                        for wait in [1, 5, 20, 60, 0] {
                            let Err(e) = sqlx::query("UPDATE recordings SET state = 'done', error = ?, path = ?, duration = ?, probe = ?, size = ?, library_id = ? WHERE id = ?").bind(&d.note).bind(d.path.to_string_lossy().into_owned()).bind(d.probe.duration).bind(serde_json::to_string(&d.probe).unwrap_or_default()).bind(d.size).bind(d.library).bind(id).execute(&app.db).await else { break };
                            tracing::warn!("recording {id} is finished but could not be noted: {e}"); tokio::time::sleep(Duration::from_secs(wait)).await;
                        }
                        if d.library > 0 { library::scan(&app, d.library); }
                        if r.ads(&app) { ads::find(app.clone(), d.path); }
                        if let Some(u) = r.rule_id { trim(&app, u).await; }
                    }
                    Err(e) => {
                        let m = redact(&format!("{e:#}")); tracing::warn!("recording {id}: {m}");
                        let _ = sqlx::query("UPDATE recordings SET state = 'failed', error = ? WHERE id = ?").bind(m).bind(id).execute(&app.db).await;
                        // Perhaps it is shown again.
                        if r.rule_id.is_some() { let _ = plan(&app).await; }
                    }
                }
            }));
        }
        // The guide on disk grows into view by itself, so a look every hour is enough between imports. What is on already
        // has begun by now: a plan only knows shows that are still to come.
        if t - planned > 3600 { planned = t; if let Err(e) = plan(&app).await { tracing::error!("recording rules: {e:#}"); } }
        if s.keep_days > 0 {
            let old: Vec<Rec> = sqlx::query_as(&format!("SELECT {COLS} WHERE r.state = 'done' AND r.stop < ? AND COALESCE(r.library_id, 0) = 0 LIMIT 20")).bind(t - s.keep_days * 86400).fetch_all(&app.db).await.unwrap_or_default();
            for r in old { tracing::info!("recording {} is older than {} days and was removed", r.id, s.keep_days); let _ = forget(&app, &r).await; }
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}
/// Keeps only the latest of a series, when someone asked for that.
async fn trim(app: &Arc<App>, rule: i64) {
    let keep: i64 = sqlx::query_scalar("SELECT keep FROM rules WHERE id = ?").bind(rule).fetch_optional(&app.db).await.ok().flatten().unwrap_or(0); if keep <= 0 { return; }
    let old: Vec<Rec> = sqlx::query_as(&format!("SELECT {COLS} WHERE r.state = 'done' AND r.rule_id = ? ORDER BY r.start DESC LIMIT -1 OFFSET ?")).bind(rule).bind(keep).fetch_all(&app.db).await.unwrap_or_default();
    for r in old { let _ = forget(app, &r).await; }
}
/// Deletes a recording. For a series it stays known as had, or the next repeat would be recorded again.
async fn forget(app: &Arc<App>, r: &Rec) -> anyhow::Result<()> {
    erase(app, r).await;
    if r.rule_id.is_some() { sqlx::query("UPDATE recordings SET state = 'skipped', path = NULL, probe = NULL, size = NULL WHERE id = ?").bind(r.id).execute(&app.db).await?; }
    else { sqlx::query("DELETE FROM recordings WHERE id = ?").bind(r.id).execute(&app.db).await?; }
    if let Some(l) = r.library_id.filter(|l| *l > 0) { library::scan(app, l); }
    Ok(())
}
async fn libraries(app: &App) -> Vec<Library> { sqlx::query_as("SELECT * FROM libraries WHERE kind != 'music' ORDER BY id").fetch_all(&app.db).await.unwrap_or_default() }
/// Only files Mako itself wrote are ever deleted: those in the recordings folder, and in a library those that are still exactly what was saved.
async fn erase(app: &App, r: &Rec) {
    let Some(p) = r.path.as_ref().map(PathBuf::from) else {
        // One that failed may have left what it had.
        let (dir, _, stem) = raw(app, r);
        for (_, p) in parts(&dir, &stem).await.unwrap_or_default() { let _ = tokio::fs::remove_file(p).await; }
        let _ = tokio::fs::remove_file(dir.join(format!("{stem}list"))).await; let _ = tokio::fs::remove_dir(dir).await;
        return;
    };
    let mine = app.record_dir(); let mut stop: HashSet<PathBuf> = libraries(app).await.iter().flat_map(Library::roots).collect();
    // Outside the recordings folder, which may have been another one before, only what is still the same file goes.
    let safe = p.starts_with(&mine) || (r.size.is_some() && tokio::fs::metadata(&p).await.is_ok_and(|m| Some(m.len() as i64) == r.size));
    if !safe { return; }
    stop.insert(mine);
    let _ = tokio::fs::remove_file(&p).await; let _ = tokio::fs::remove_file(ads::beside(&p)).await;
    // The season's folder and the show's, if nothing else is in them.
    for d in p.ancestors().skip(1).take(2) { if stop.contains(d) || tokio::fs::remove_dir(d).await.is_err() { break; } }
}
/// Whether to go on, and until when: the guide may have made it longer. A database that is busy for a moment does not end a recording.
async fn ends(app: &App, r: &Rec, was: (i64, i64)) -> Option<(i64, i64)> {
    match sqlx::query_as::<_, Rec>(&format!("SELECT {COLS} WHERE r.id = ?")).bind(r.id).fetch_optional(&app.db).await { Ok(Some(r)) if r.state == "recording" => Some((r.stop, r.late(app))), Ok(_) => None, Err(_) => Some(was) }
}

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

struct Done { path: PathBuf, probe: probe::Probe, size: i64, /// 0 is the recordings folder
    library: i64, /// Why it is not where it should be
    note: Option<String> }

fn safe(s: &str) -> String { s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).take(80).scan(0, |n, c| { *n += c.len_utf8(); (*n <= 90).then_some(c) }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").trim_matches('.').trim().to_string() }
fn local(t: i64) -> chrono::DateTime<chrono::Local> { chrono::DateTime::from_timestamp(t, 0).unwrap_or_default().with_timezone(&chrono::Local) }
/// Folders and name in a library, the way Mako and others recognise them. `show` is the folder this show already has there.
fn place(r: &Rec, show: Option<&str>) -> (PathBuf, String) {
    let title = safe(&r.title); let title = if title.is_empty() { "Recording".into() } else { title };
    if r.movie { let year = r.date.get(..4).filter(|y| *y > "1890"); let n = year.map_or(title.clone(), |y| format!("{title} ({y})")); return (PathBuf::from(&n), n); }
    let end = if r.sub.is_empty() { String::new() } else { format!(" - {}", safe(&r.sub)) };
    let when = local(r.start);
    // Daily shows count by date, and so does whatever has no number.
    let (season, number) = match (r.season.filter(|s| *s < 1000), r.episode) { (Some(s), Some(e)) => (format!("Season {s:02}"), format!("S{s:02}E{e:02}")), _ => (format!("Season {}", when.format("%Y")), when.format("%Y-%m-%d").to_string()) };
    let folder = show.map_or(title.clone(), String::from);
    (Path::new(&folder).join(season), format!("{folder} - {number}{end}"))
}
/// The library folder it goes to and the name it gets there.
async fn target(app: &App, r: &Rec, lib: &Library) -> anyhow::Result<(PathBuf, String)> {
    let roots: Vec<PathBuf> = lib.roots().into_iter().filter(|p| library::writable(p)).collect();
    anyhow::ensure!(!roots.is_empty(), "Mako is not allowed to write to its folder");
    let name = parse::fold(&r.title);
    let there: Vec<(String, String, String)> = if r.movie { vec![] } else { sqlx::query_as("SELECT t.title, f.path, t.key FROM titles t JOIN files f ON f.title_id = t.id WHERE t.library_id = ? AND t.kind = 'show' GROUP BY t.id").bind(lib.id).fetch_all(&app.db).await? };
    // A show that is there already keeps its folder, whatever year it has in its name, and also when it got another title since.
    let known = there.iter().filter(|t| parse::fold(&t.0) == name || t.2.split('|').next() == Some(&name)).find_map(|t| { let home = library::show_home(&lib.kind, &roots, Path::new(&t.1))?; Some((home.parent()?.to_path_buf(), home.file_name()?.to_string_lossy().into_owned())) });
    // Where movies and shows each have a folder in the same library, a new one goes into the right one.
    let shelf = || if lib.kind != "mixed" { None } else { roots.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().filter(|e| parse::is_shelf(&e.file_name().to_string_lossy(), r.movie)).map(|e| e.path()).find(|p| p.is_dir() && library::writable(p)) };
    let (root, show) = match known { Some((d, s)) => (d, Some(s)), None => (shelf().unwrap_or_else(|| roots[0].clone()), None) };
    let (dir, base) = place(r, show.as_deref()); let dir = root.join(dir);
    tokio::fs::create_dir_all(&dir).await.map_err(|_| anyhow::anyhow!("Mako is not allowed to write to its folder"))?;
    // Never over something that is there.
    let name = [base.clone(), format!("{base} [{}]", local(r.start).format("%Y-%m-%d %H.%M"))].into_iter().chain([format!("{base} [{}]", r.id)]).find(|n| !parse::VIDEO.iter().any(|x| dir.join(format!("{n}.{x}")).exists())).ok_or_else(|| anyhow::anyhow!("it is there already"))?;
    Ok((dir, name))
}
/// Joins the stretches into one file that seeks well everywhere. It gets its name once it is whole.
async fn join(app: &App, list: &Path, dir: &Path, name: &str, r: &Rec) -> anyhow::Result<PathBuf> {
    let (tmp, out) = (dir.join(format!(".mako-{}.mkv", r.id)), dir.join(format!("{name}.mkv")));
    let title = format!("title={}", if r.sub.is_empty() { &r.title } else { &r.sub });
    let ok = Command::new(&app.cfg.ffmpeg).args(["-v", "error", "-nostdin", "-y", "-fflags", "+genpts+igndts", "-f", "concat", "-safe", "0", "-i"]).arg(list).args(["-map", "0:v:0", "-map", "0:a?", "-c", "copy", "-bsf:v", crate::stream::CLEAN, "-metadata", &title]).arg(&tmp).stdin(Stdio::null()).status().await?.success();
    if !ok { let _ = tokio::fs::remove_file(&tmp).await; anyhow::bail!("it could not be written, perhaps because the disk is full"); }
    tokio::fs::rename(&tmp, &out).await?;
    Ok(out)
}

/// The folder it is recorded in, its name there, and what the names of its stretches begin with.
fn raw(app: &App, r: &Rec) -> (PathBuf, String, String) {
    let title = safe(&r.title); let title = if title.is_empty() { "Recording".into() } else { title };
    let base = format!("{title} - {}{}", local(r.start).format("%Y-%m-%d %H%M"), if r.sub.is_empty() { String::new() } else { format!(" - {}", safe(&r.sub)) });
    let stem = format!(".{base}.{}.", r.id); (app.record_dir().join(title), base, stem)
}

/// Reads from the same tuner as everyone watching. An outage or a restart begins a new stretch on a clock of its own,
/// and the stretches are joined at the end, so it costs seconds rather than the recording.
async fn record(app: &Arc<App>, r: &Rec) -> anyhow::Result<Done> {
    let (dir, base, stem) = raw(app, r);
    tokio::fs::create_dir_all(&dir).await.map_err(|_| anyhow::anyhow!("The recordings folder cannot be written to."))?;
    let mut n = parts(&dir, &stem).await?.last().map_or(0, |p| p.0);
    let mut trouble = "The channel did not send any video.".to_string();
    let mut first = n == 0 && !dir.join(format!("{stem}part")).exists();
    let source: i64 = live::channel(app, &r.channel_id).await.map(|c| c.source_id).unwrap_or(0);
    let mut till = (r.stop, r.late(app)); let mut full = false;
    // Past the programme itself, someone else's beginning is worth more than these minutes.
    // They are also nothing by themselves: without any of the programme it ends when the programme does.
    let over = |(stop, late): (i64, i64), none: bool| { let t = now(); t >= stop + late || (t >= stop && (none || wanted(source, &r.channel_id))) };
    while !full && !over(till, first) {
        match ends(app, r, till).await { Some(s) => till = s, None => break }
        match tune(app, &r.channel_id, Why::Record).await {
            Err(e) => { if e.0 == axum::http::StatusCode::CONFLICT { wait_for(source, &r.channel_id, true); }
                // The rest of that sentence is for people who want to watch.
                trouble = e.1.split(" You can join").next().unwrap_or_default().to_string() }
            Ok(h) => { wait_for(source, &r.channel_id, false); match h.tuner.ready(0.0).await {
                Err(e) => trouble = e.1,
                Ok(()) => {
                    // If someone has been watching, the part that already aired is still in the buffer.
                    let w = h.tuner.window();
                    let from = if first { (r.start - r.early(app)) as f64 - w.lag() } else { w.edge };
                    first = false;
                    let Some(m) = h.tuner.mark(from) else { continue };
                    n += 1;
                    let Ok(mut out) = tokio::fs::File::create(dir.join(format!("{stem}{n}.part"))).await else { full = true; break };
                    let (mut rd, mut check) = (h.tuner.reader(m), now());
                    loop {
                        let b = tokio::time::timeout(Duration::from_secs(5), rd.next()).await;
                        match b { Ok(Some(b)) => if out.write_all(&b).await.is_err() { full = true; break }, Ok(None) => break, Err(_) => {} }
                        if over(till, false) { break; }
                        if now() - check >= 5 { check = now(); match ends(app, r, till).await { Some(s) => till = s, None => { till = (0, 0); break } } }
                    }
                    full |= out.flush().await.is_err();
                }
            } }
        }
        if !full && !over(till, first) { tokio::time::sleep(Duration::from_secs(4)).await; }
    }
    // What fitted is kept.
    if full { trouble = "The disk is full, so nothing could be recorded.".into(); }
    let all: Vec<PathBuf> = parts(&dir, &stem).await?.into_iter().map(|p| p.1).collect();
    // One stretch without a picture in it would end the joined video early.
    let mut good = vec![];
    for p in &all { if tokio::fs::metadata(p).await?.len() >= 100_000 && probe::file(&app.cfg.ffprobe, p).await.is_ok_and(|x| x.video.is_some()) { good.push(p.clone()); } }
    if good.is_empty() { for p in &all { if tokio::fs::metadata(p).await?.len() < 100_000 { let _ = tokio::fs::remove_file(p).await; } } let _ = tokio::fs::remove_dir(&dir).await; anyhow::bail!("{trouble}"); }
    let list = dir.join(format!("{stem}list"));
    tokio::fs::write(&list, playlist(&good)).await?;
    // Asked again now, because someone may have changed it while it was being recorded.
    let to = sqlx::query_as::<_, Rec>(&format!("SELECT {COLS} WHERE r.id = ?")).bind(r.id).fetch_optional(&app.db).await.ok().flatten().map_or_else(|| r.shelf(app), |r| r.shelf(app));
    let (mut library, mut note, mut path) = (0, full.then(|| "The disk was full, so the end is missing.".to_string()), None);
    if to > 0 {
        let lib = libraries(app).await.into_iter().find(|l| l.id == to);
        let res = match &lib { Some(l) => match target(app, r, l).await { Ok((d, name)) => join(app, &list, &d, &name, r).await, Err(e) => Err(e) }, None => Err(anyhow::anyhow!("it was removed from Mako")) };
        match res { Ok(p) => { library = to; path = Some(p); } Err(e) => { let m = format!("This is in the recordings folder, not in {}: {e:#}.", lib.map_or("its library".into(), |l| l.name)); tracing::warn!("recording {}: {}", r.id, redact(&m)); note = Some(m); } }
    }
    let path = match path { Some(p) => p, None => join(app, &list, &dir, &format!("{base} [{}]", r.id), r).await.map_err(|_| anyhow::anyhow!("The recording could not be saved as a video file. The raw copy is still in the recordings folder."))? };
    let _ = tokio::fs::remove_file(&list).await;
    for p in &all { let _ = tokio::fs::remove_file(p).await; }
    if library > 0 { let _ = tokio::fs::remove_dir(&dir).await; }
    let probe = probe::file(&app.cfg.ffprobe, &path).await?;
    let size = tokio::fs::metadata(&path).await?.len() as i64;
    Ok(Done { path, probe, size, library, note })
}

/* ---------- Requests ---------- */

/// What can be chosen for one recording or a series. What is left out stays as it is, or as the server is set.
#[derive(Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Options { library: Option<i64>, only_new: Option<bool>, anywhere: Option<bool>, early: Option<i64>, late: Option<i64>, keep: Option<i64>, ads: Option<bool> }
impl Options {
    async fn check(&self, app: &App, u: &User, movie: bool) -> R<()> {
        let Some(id) = self.library.filter(|l| *l > 0) else { return Ok(()) };
        let l = libraries(app).await.into_iter().find(|l| l.id == id && u.may_open(l.id)).ok_or_else(|| E::bad("That library is not here any more."))?;
        if !l.takes(movie) { return Err(E::bad(if movie { "A movie goes in a library for movies." } else { "A show goes in a library for TV shows." })); }
        if !l.roots().iter().any(|p| library::writable(p)) { return Err(E::bad(format!("Mako is not allowed to write to the folder of {}.", l.name))); }
        Ok(())
    }
    fn early(&self) -> Option<i64> { self.early.map(|x| x.clamp(0, 7200)) }
    fn late(&self) -> Option<i64> { self.late.map(|x| x.clamp(0, 14400)) }
}

fn out(r: &Rec, item: Option<&(i64, Option<i64>)>, app: &App) -> Value {
    json!({ "id": r.id, "ruleId": r.rule_id, "userId": r.user_id, "channelId": r.channel_id, "channel": r.channel, "title": r.title, "sub": r.sub, "desc": r.descr, "genre": r.genre, "start": r.start, "stop": r.stop, "state": r.state, "error": r.error, "duration": r.duration, "still": r.path.as_ref().filter(|_| r.state == "done").map(|_| format!("rec:{}.{}", r.id, r.start)),
        "season": r.season, "episode": r.episode, "fresh": r.fresh, "movie": r.movie, "date": r.date, "clash": r.clash, "library": r.shelf(app), "early": r.early(app), "late": r.late(app), "ads": r.ads(app), "size": r.size,
        // Watched from its library where it is in one, so that what someone has seen is remembered in one place.
        "play": item.map(|(t, e)| match e { Some(e) => json!({ "kind": "episode", "id": e }), None => json!({ "kind": "movie", "id": t }) }), "titleId": item.map(|i| i.0) })
}
pub async fn list(State(app): S, u: User) -> R<Json<Value>> {
    u.live()?;
    let mut r: Vec<Rec> = sqlx::query_as(&format!("SELECT {COLS} WHERE r.state IN ('scheduled', 'recording', 'saving') ORDER BY r.start DESC LIMIT 1000")).fetch_all(&app.db).await?;
    r.extend(sqlx::query_as::<_, Rec>(&format!("SELECT {COLS} WHERE r.state IN ('done', 'failed') ORDER BY r.start DESC LIMIT 500")).fetch_all(&app.db).await?);
    // Someone who may not open a library does not see what went into it either.
    r.retain(|r| u.may_open(r.shelf(&app)));
    let items: HashMap<String, (i64, Option<i64>)> = sqlx::query_as::<_, (String, i64, Option<i64>)>(&format!("SELECT f.path, t.id, f.episode_id FROM recordings r JOIN files f ON f.path = r.path JOIN titles t ON t.id = f.title_id WHERE r.state = 'done' AND {}", u.sees())).fetch_all(&app.db).await?.into_iter().map(|f| (f.0, (f.1, f.2))).collect();
    let mut rules: Vec<Rule> = sqlx::query_as("SELECT * FROM rules ORDER BY ord, id").fetch_all(&app.db).await?;
    { let shows = app.settings().record_shows; rules.retain(|x| u.may_open(x.library_id.unwrap_or(shows))); }
    let names: HashMap<String, String> = sqlx::query_as::<_, (String, String)>("SELECT id, name FROM channels WHERE id IN (SELECT channel_id FROM rules)").fetch_all(&app.db).await?.into_iter().collect();
    let have: HashMap<i64, i64> = sqlx::query_as::<_, (i64, i64)>("SELECT rule_id, COUNT(*) FROM recordings WHERE rule_id IS NOT NULL AND state = 'done' GROUP BY rule_id").fetch_all(&app.db).await?.into_iter().collect();
    let s = app.settings(); let libs = libraries(&app).await;
    let may = |id: i64| libs.iter().any(|l| l.id == id && u.may_open(id) && l.roots().iter().any(|p| library::writable(p)));
    Ok(Json(json!({
        "recordings": r.iter().map(|r| out(r, r.path.as_ref().and_then(|p| items.get(p)), &app)).collect::<Vec<_>>(),
        "rules": rules.iter().map(|x| json!({ "id": x.id, "userId": x.user_id, "title": x.title, "channelId": x.channel_id, "channel": names.get(&x.channel_id).cloned().unwrap_or_default(), "anywhere": x.anywhere, "onlyNew": x.only_new, "library": x.library_id.unwrap_or(s.record_shows), "early": x.early.unwrap_or(s.pad_before), "late": x.late.unwrap_or(s.pad_after), "keep": x.keep, "ads": x.ads, "recorded": have.get(&x.id).unwrap_or(&0) })).collect::<Vec<_>>(),
        // The apps ask for a place for movies or for shows, so one that takes both is in the list as each.
        "places": libs.iter().filter(|l| u.may_open(l.id)).flat_map(|l| [("movie", true), ("show", false)].into_iter().filter(|k| l.takes(k.1)).map(|k| json!({ "id": l.id, "name": l.name, "kind": k.0, "ready": may(l.id) }))).collect::<Vec<_>>(),
        "defaults": { "shows": if may(s.record_shows) { s.record_shows } else { 0 }, "movies": if may(s.record_movies) { s.record_movies } else { 0 }, "early": s.pad_before, "late": s.pad_after, "ads": s.find_ads },
        "findsAds": !app.cfg.comskip.is_empty(),
    })))
}
#[derive(Deserialize)]
pub struct New { channel: String, programme: i64, #[serde(default)] series: bool, #[serde(default)] options: Options }
pub async fn add(State(app): S, u: User, Json(b): Json<New>) -> R<Json<Value>> {
    u.may_record()?;
    let c = live::channel(&app, &b.channel).await?;
    let p: Airing = sqlx::query_as(&format!("SELECT {AIRING} WHERE p.id = ? AND c.id = ?")).bind(b.programme).bind(&c.id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    if p.stop <= now() { return Err(E::bad("That has already finished.")); }
    let o = &b.options; o.check(&app, &u, p.movie).await?;
    if b.series && !p.movie {
        let sid = plan::show_of(&p.pid); let s = app.settings();
        let old: Option<i64> = sqlx::query_scalar("SELECT id FROM rules WHERE title = ? COLLATE NOCASE AND (sid = ? OR sid = '' OR ? = '') AND (anywhere OR ? OR channel_id = ?)").bind(&p.title).bind(&sid).bind(&sid).bind(o.anywhere.unwrap_or(false)).bind(&c.id).fetch_optional(&app.db).await?;
        let id = match old { Some(id) => { owns(&app, &u, id).await?; id }, None => sqlx::query("INSERT INTO rules (user_id, channel_id, title, sid, ads, ord) VALUES (?,?,?,?,?, (SELECT COALESCE(MAX(ord), 0) + 1 FROM rules))").bind(u.id).bind(&c.id).bind(&p.title).bind(&sid).bind(s.find_ads).execute(&app.db).await?.last_insert_rowid() };
        change(&app, id, o).await?;
        // What someone called off earlier is wanted after all.
        sqlx::query("DELETE FROM recordings WHERE channel_id = ? AND start = ? AND state IN ('failed', 'skipped')").bind(&c.id).bind(p.start).execute(&app.db).await?;
    } else if sqlx::query_scalar::<_, i64>("SELECT EXISTS (SELECT 1 FROM recordings WHERE channel_id = ? AND start = ? AND user_id != ? AND state NOT IN ('failed', 'skipped'))").bind(&c.id).bind(p.start).bind(u.id).fetch_one(&app.db).await? == 0 || u.admin {
        // Someone else's stays as they set it: it is recorded either way.
        sqlx::query("INSERT INTO recordings (user_id, channel_id, channel, title, sub, descr, genre, start, stop, season, episode, fresh, movie, date, pid, library_id, early, late, ads) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(channel_id, start) DO UPDATE SET user_id = CASE WHEN state IN ('failed', 'skipped') THEN excluded.user_id ELSE user_id END, state = CASE WHEN state IN ('failed', 'skipped') THEN 'scheduled' ELSE state END, error = NULL, rule_id = CASE WHEN state = 'scheduled' THEN rule_id END, library_id = COALESCE(excluded.library_id, library_id), early = COALESCE(excluded.early, early), late = COALESCE(excluded.late, late), ads = COALESCE(excluded.ads, ads)")
            .bind(u.id).bind(&c.id).bind(&c.name).bind(&p.title).bind(&p.sub).bind(&p.descr).bind(&p.genre).bind(p.start).bind(p.stop).bind(p.season).bind(p.episode).bind(p.fresh).bind(p.movie).bind(&p.date).bind(&p.pid).bind(o.library).bind(o.early()).bind(o.late()).bind(o.ads).execute(&app.db).await?;
    }
    plan(&app).await?;
    let clash: Option<String> = sqlx::query_scalar("SELECT clash FROM recordings WHERE channel_id = ? AND start = ?").bind(&c.id).bind(p.start).fetch_optional(&app.db).await?.flatten();
    Ok(Json(json!({ "clash": clash })))
}
async fn one(app: &App, u: &User, id: i64) -> R<Rec> {
    let r: Rec = sqlx::query_as(&format!("SELECT {COLS} WHERE r.id = ?")).bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    if !u.admin && r.user_id != Some(u.id) { return Err(E::denied("Only the person who made this recording, or the owner, can change it.")); }
    Ok(r)
}
/// Changes one recording that has not finished yet.
pub async fn edit(State(app): S, u: User, P(id): P<i64>, Json(o): Json<Options>) -> R<Json<Value>> {
    u.may_record()?; let r = one(&app, &u, id).await?;
    if !["scheduled", "recording"].contains(&r.state.as_str()) { return Err(E::bad("That recording is finished.")); }
    o.check(&app, &u, r.movie).await?;
    sqlx::query("UPDATE recordings SET library_id = COALESCE(?, library_id), early = COALESCE(?, early), late = COALESCE(?, late), ads = COALESCE(?, ads) WHERE id = ?").bind(o.library).bind(o.early()).bind(o.late()).bind(o.ads).bind(id).execute(&app.db).await?;
    Ok(Json(json!({})))
}
/// Cancels, stops, or deletes, depending on where the recording is.
pub async fn remove(State(app): S, u: User, P(id): P<i64>) -> R<Json<Value>> {
    let r = one(&app, &u, id).await?;
    match r.state.as_str() {
        "recording" => { sqlx::query("UPDATE recordings SET state = 'saving' WHERE id = ?").bind(id).execute(&app.db).await?; return Ok(Json(json!({ "stopped": true }))); }
        "saving" => return Err(E::bad("This recording is being saved. Try again in a moment.")),
        // Kept as a marker, or the series rule would schedule it again.
        "scheduled" if r.rule_id.is_some() => { sqlx::query("UPDATE recordings SET state = 'skipped' WHERE id = ?").bind(id).execute(&app.db).await?; }
        "failed" if r.rule_id.is_some() => { sqlx::query("DELETE FROM recordings WHERE id = ?").bind(id).execute(&app.db).await?; }
        _ => forget(&app, &r).await?,
    }
    // There may be room for something else now.
    if r.state == "scheduled" { plan(&app).await?; }
    Ok(Json(json!({})))
}
async fn owns(app: &App, u: &User, id: i64) -> R<()> {
    let owner: i64 = sqlx::query_scalar("SELECT user_id FROM rules WHERE id = ?").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    if u.admin || owner == u.id { Ok(()) } else { Err(E::denied("Someone else set this series up. Only they, or the owner, can change it.")) }
}
async fn change(app: &App, id: i64, o: &Options) -> R<()> {
    sqlx::query("UPDATE rules SET library_id = COALESCE(?, library_id), only_new = COALESCE(?, only_new), anywhere = COALESCE(?, anywhere), early = COALESCE(?, early), late = COALESCE(?, late), keep = COALESCE(?, keep), ads = COALESCE(?, ads) WHERE id = ?")
        .bind(o.library).bind(o.only_new).bind(o.anywhere).bind(o.early()).bind(o.late()).bind(o.keep.map(|k| k.clamp(0, 1000))).bind(o.ads).bind(id).execute(&app.db).await?;
    Ok(())
}
pub async fn edit_rule(State(app): S, u: User, P(id): P<i64>, Json(o): Json<Options>) -> R<Json<Value>> {
    u.may_record()?; owns(&app, &u, id).await?; o.check(&app, &u, false).await?;
    change(&app, id, &o).await?; plan(&app).await?; if o.keep.is_some() { trim(&app, id).await; }
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Order { ids: Vec<i64> }
/// Which series wins when there are not enough connections. The first is the most important.
pub async fn order(State(app): S, _: Admin, Json(b): Json<Order>) -> R<Json<Value>> {
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    for (i, id) in b.ids.iter().enumerate() { sqlx::query("UPDATE rules SET ord = ? WHERE id = ?").bind(i as i64 + 1).bind(id).execute(&mut *tx).await?; }
    tx.commit().await?; plan(&app).await?;
    Ok(Json(json!({})))
}
pub async fn drop_rule(State(app): S, u: User, P(id): P<i64>) -> R<Json<Value>> {
    owns(&app, &u, id).await?;
    // Markers for what was skipped or deleted go too: whoever sets it up again starts afresh.
    sqlx::query("DELETE FROM recordings WHERE rule_id = ? AND state IN ('scheduled', 'skipped')").bind(id).execute(&app.db).await?;
    sqlx::query("DELETE FROM rules WHERE id = ?").bind(id).execute(&app.db).await?;
    plan(&app).await?;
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
    fn rec(title: &str, sub: &str, season: Option<i64>, episode: Option<i64>, movie: bool, date: &str) -> Rec {
        Rec { id: 7, user_id: None, rule_id: None, channel_id: "c".into(), channel: "C".into(), title: title.into(), sub: sub.into(), descr: String::new(), genre: String::new(), start: 1798225200, stop: 1798228800, state: "scheduled".into(), error: None, path: None, duration: 0.0, season, episode, fresh: None, movie, date: date.into(), size: None, clash: None, library_id: None, early: None, late: None, ads: None }
    }
    #[tokio::test] async fn finds_the_place_in_a_mixed_library() {
        let d = std::env::temp_dir().join(format!("mako-place-{}", crate::app::random_id(10))); let lib = d.join("lib");
        for p in ["Movies", "TV Shows", "Anime/Bleach (2004)/Season 01"] { std::fs::create_dir_all(lib.join(p)).unwrap(); }
        let app = App::new(crate::app::Config { data: d.join("data"), port: 8470, tls_port: 8471, ffmpeg: "ffmpeg".into(), ffprobe: "ffprobe".into(), comskip: String::new() }).await.unwrap();
        let id = sqlx::query("INSERT INTO libraries (name, kind, paths, created) VALUES ('All', 'mixed', ?, 1)").bind(json!([lib]).to_string()).execute(&app.db).await.unwrap().last_insert_rowid();
        // There is a movie with that name too. It is not where the episodes go.
        for (kind, path) in [("movie", "Movies/Bleach (2018).mkv"), ("show", "Anime/Bleach (2004)/Season 01/Bleach - S01E01.mkv")] {
            let t = sqlx::query("INSERT INTO titles (library_id, kind, key, title, sort, added) VALUES (?, ?, ?, 'Bleach', 'bleach', 1)").bind(id).bind(kind).bind(format!("bleach||{kind}")).execute(&app.db).await.unwrap().last_insert_rowid();
            sqlx::query("INSERT INTO files (library_id, path, title_id, size, mtime, duration, probe, added) VALUES (?, ?, ?, 1, 1, 1.0, '{}', 1)").bind(id).bind(lib.join(path).to_string_lossy().into_owned()).bind(t).execute(&app.db).await.unwrap();
        }
        let l: Library = sqlx::query_as("SELECT * FROM libraries WHERE id = ?").bind(id).fetch_one(&app.db).await.unwrap();
        for (r, at) in [(rec("Heat", "", None, None, true, "1995"), "Movies/Heat (1995)/Heat (1995)"), (rec("Fargo", "", Some(1), Some(2), false, ""), "TV Shows/Fargo/Season 01/Fargo - S01E02"), (rec("Bleach", "", Some(2), Some(3), false, ""), "Anime/Bleach (2004)/Season 02/Bleach (2004) - S02E03")] {
            let (dir, name) = target(&app, &r, &l).await.unwrap(); assert_eq!(dir.join(name), lib.join(at));
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test] fn names_a_library_understands() {
        let f = |r: &Rec, show| { let (d, n) = place(r, show); (d.to_string_lossy().into_owned(), n) };
        assert_eq!(f(&rec("Law & Order: Special Victims Unit", "False/Idols", Some(27), Some(7), false, ""), None), ("Law & Order Special Victims Unit/Season 27".into(), "Law & Order Special Victims Unit - S27E07 - False Idols".into()));
        assert_eq!(f(&rec("Chicago Fire", "", Some(14), Some(9), false, ""), Some("Chicago Fire (2012)")), ("Chicago Fire (2012)/Season 14".into(), "Chicago Fire (2012) - S14E09".into()));
        assert_eq!(f(&rec("Heat", "", None, None, true, "1995"), None), ("Heat (1995)".into(), "Heat (1995)".into()));
        // Read back, each is what it was. The news goes by its day.
        let day = local(1798225200); let n = f(&rec("City 6 News", "", Some(2026), Some(1225), false, ""), None);
        assert_eq!(n.1, format!("City 6 News - {}", day.format("%Y-%m-%d")));
        let e = parse::episode(&["City 6 News", &format!("Season {}", day.format("%Y"))], &format!("{} [2026-12-25 18.00]", n.1)).unwrap();
        use chrono::Datelike; assert_eq!((e.show.title.as_str(), e.season, e.number, e.name.as_str()), ("City 6 News", day.year() as i64, (day.month() * 100 + day.day()) as i64, ""));
        let e = parse::episode(&["Chicago Fire (2012)", "Season 14"], "Chicago Fire (2012) - S14E09").unwrap(); assert_eq!((e.season, e.number), (14, 9));
    }
}
