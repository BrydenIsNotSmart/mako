//! Copies of the database: one a day, and one before a new version changes its format.
use std::{path::{Path, PathBuf}, sync::{Arc, LazyLock, Mutex}, time::Duration};

use axum::{Json, body::Body, extract::{Path as P, State}, http::header, response::{IntoResponse, Response}};
use chrono::{NaiveDateTime, TimeZone};
use regex::Regex;
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{ConnectOptions, Connection};

use crate::{app::{App, Db, E, R, S, now, random_id}, auth::Admin, stream};

const DAY: i64 = 86_400;
/// Days to go back, and versions.
const DAILY: usize = 3;
const BEFORE: usize = 2;
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Default)]
pub struct Backups { /// One at a time
    making: tokio::sync::Mutex<()>, /// Why the last try failed
    failed: Mutex<Option<String>> }

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Copy { pub name: String, pub at: i64, pub size: u64, /// The version that was about to change the format
    pub before: Option<String>, #[serde(skip)] stamp: String }

fn dir(data: &Path) -> PathBuf { data.join("backups") }
/// Only names Mako makes itself: when, and for which version.
fn read(name: &str) -> Option<(String, Option<String>)> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^mako-(?:before-(\d+\.\d+\.\d+[0-9A-Za-z.+-]*)-)?(\d{4}-\d\d-\d\d-\d{4})\.db$").unwrap());
    let c = NAME.captures(name)?; let at = c[2].to_string();
    NaiveDateTime::parse_from_str(&at, "%Y-%m-%d-%H%M").ok()?;
    Some((at, c.get(1).map(|v| v.as_str().into())))
}
/// Newest first. Links and folders with such a name are not ours.
fn list(data: &Path) -> Vec<Copy> {
    let mut all: Vec<Copy> = std::fs::read_dir(dir(data)).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().into_string().ok()?; let (stamp, before) = read(&name)?;
        let m = std::fs::symlink_metadata(e.path()).ok().filter(|m| m.is_file())?;
        let at = chrono::Local.from_local_datetime(&NaiveDateTime::parse_from_str(&stamp, "%Y-%m-%d-%H%M").ok()?).earliest().map_or(0, |t| t.timestamp());
        Some(Copy { name, at, size: m.len(), before, stamp })
    }).collect();
    all.sort_by(|a, b| b.stamp.cmp(&a.stamp).then_with(|| b.name.cmp(&a.name))); all
}
/// What can go. Of one day only the last copy counts, so that pressing the button does not push out yesterday's.
fn old(all: &[Copy]) -> Vec<&str> {
    let (mut days, mut before) = (vec![], 0);
    all.iter().filter(|c| if c.before.is_some() { before += 1; before > BEFORE } else {
        let day = &c.stamp[..10]; let again = days.contains(&day); if !again { days.push(day); } again || days.len() > DAILY
    }).map(|c| c.name.as_str()).collect()
}
/// A clock that went back does not keep the next one away.
fn due(all: &[Copy], t: i64) -> bool { all.iter().find(|c| c.before.is_none()).is_none_or(|c| !(-3600..DAY).contains(&(t - c.at))) }

/// Writes a whole copy under another name first, and looks at it before it counts as one.
async fn write(db: &Db, data: &Path, before: Option<&str>) -> anyhow::Result<String> {
    let to = dir(data);
    #[cfg(unix)] { use std::os::unix::fs::DirBuilderExt; std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&to)?; }
    #[cfg(not(unix))] std::fs::create_dir_all(&to)?;
    // What an earlier try left behind when the computer went off in the middle.
    for e in std::fs::read_dir(&to)?.flatten() { if e.file_name().to_str().is_some_and(|n| n.starts_with(".making-")) && e.file_type().is_ok_and(|t| t.is_file()) { let _ = std::fs::remove_file(e.path()); } }
    let size: u64 = ["mako.db", "mako.db-wal"].iter().filter_map(|f| std::fs::metadata(data.join(f)).ok()).map(|m| m.len()).sum();
    if stream::disk(&to).is_some_and(|d| d.free < size * 2 + (1 << 30)) { anyhow::bail!("the disk is nearly full"); }
    let half = to.join(format!(".making-{}.db", random_id(8)));
    let made = async {
        // Password hashes and keys are in it.
        #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&half)?; }
        sqlx::query("VACUUM INTO ?").bind(half.to_string_lossy().into_owned()).execute(db).await?;
        let mut c = sqlx::sqlite::SqliteConnectOptions::new().filename(&half).read_only(true).connect().await?;
        let word: String = sqlx::query_scalar("PRAGMA quick_check(1)").fetch_one(&mut c).await?; c.close().await?;
        if word != "ok" { anyhow::bail!("the copy is damaged: {word}"); }
        let h = half.clone(); tokio::task::spawn_blocking(move || std::fs::File::open(h)?.sync_all()).await??;
        let name = format!("mako-{}{}.db", before.map(|v| format!("before-{v}-")).unwrap_or_default(), chrono::Local::now().format("%Y-%m-%d-%H%M"));
        std::fs::rename(&half, to.join(&name))?; anyhow::Ok(name)
    }.await;
    if made.is_err() { let _ = std::fs::remove_file(&half); return made; }
    for n in old(&list(data)) { if let Err(e) = std::fs::remove_file(to.join(n)) { tracing::warn!("the old backup {n} could not be removed: {e}"); } }
    made
}
async fn make(app: &App) -> anyhow::Result<String> {
    let _one = app.backups.making.lock().await;
    let r = write(&app.db, &app.cfg.data, None).await;
    match &r { Ok(n) => tracing::info!("backed up the database: {n}"), Err(e) => tracing::warn!("the database could not be backed up: {e:#}") }
    *app.backups.failed.lock().unwrap() = r.as_ref().err().map(|e| e.to_string());
    r
}
/// Called before anything in the database is changed. A copy that fails does not keep Mako from starting.
pub async fn before_update(db: &Db, data: &Path) -> Option<String> {
    let used: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'settings'").fetch_one(db).await.unwrap_or(0);
    if used == 0 { return None; }
    let was: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'version'").fetch_optional(db).await.ok().flatten();
    if was.as_deref() == Some(VERSION) { return None; }
    match write(db, data, Some(VERSION)).await {
        Ok(n) => { tracing::info!("kept a copy of the database from before version {VERSION}: {n}"); None }
        Err(e) => { tracing::error!("there is no copy of the database from before version {VERSION}, it could not be made: {e:#}"); Some(e.to_string()) }
    }
}
/// Once everything has been changed.
pub async fn updated(db: &Db) -> anyhow::Result<()> { sqlx::query("INSERT INTO settings VALUES ('version', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value").bind(VERSION).execute(db).await?; Ok(()) }
pub fn state(failed: Option<String>) -> Backups { Backups { failed: Mutex::new(failed), ..Default::default() } }

pub async fn run(app: Arc<App>) {
    tokio::time::sleep(Duration::from_secs(300)).await;
    loop {
        if due(&list(&app.cfg.data), now()) { let _ = make(&app).await; }
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}

pub async fn all(State(app): S, _: Admin) -> Json<Value> { Json(json!({ "copies": list(&app.cfg.data), "failed": *app.backups.failed.lock().unwrap() })) }
pub async fn start(State(app): S, _: Admin) -> R<Json<Value>> {
    let name = make(&app).await.map_err(|e| E(axum::http::StatusCode::INTERNAL_SERVER_ERROR, format!("The backup could not be made: {e}.")))?;
    Ok(Json(json!({ "name": name })))
}
pub async fn one(State(app): S, _: Admin, P(name): P<String>) -> R<Response> {
    let c = list(&app.cfg.data).into_iter().find(|c| c.name == name).ok_or_else(E::not_found)?;
    let f = tokio::fs::File::open(dir(&app.cfg.data).join(&c.name)).await?;
    Ok(([(header::CONTENT_LENGTH, f.metadata().await?.len().to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", c.name))], body(f)).into_response())
}
/// The bytes of a database on their way to somebody's computer.
pub fn body(f: tokio::fs::File) -> impl IntoResponse {
    let all = futures::stream::try_unfold(f, |mut f| async move { use tokio::io::AsyncReadExt; let mut b = vec![0; 1 << 17]; let n = f.read(&mut b).await?; b.truncate(n); Ok::<_, std::io::Error>((n > 0).then_some((b, f))) });
    ([(header::CONTENT_TYPE, "application/vnd.sqlite3")], Body::from_stream(all))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Config;
    fn copies(names: &[&str]) -> Vec<Copy> { let mut v: Vec<Copy> = names.iter().map(|n| { let (stamp, before) = read(n).unwrap(); Copy { name: n.to_string(), at: 0, size: 1, before, stamp } }).collect(); v.sort_by(|a, b| b.stamp.cmp(&a.stamp)); v }
    fn place() -> PathBuf { let d = std::env::temp_dir().join(format!("mako-backup-{}", random_id(10))); std::fs::create_dir_all(&d).unwrap(); d }
    fn config(data: &Path) -> Config { Config { data: data.into(), port: 8470, tls_port: 8471, ffmpeg: "ffmpeg".into(), ffprobe: "ffprobe".into(), comskip: String::new() } }
    async fn open(p: &Path) -> Db { sqlx::SqlitePool::connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(p).create_if_missing(true)).await.unwrap() }

    #[test] fn own_names() {
        assert_eq!(read("mako-2026-12-31-1830.db"), Some(("2026-12-31-1830".into(), None)));
        assert_eq!(read("mako-before-0.14.0-beta.1-2026-12-31-1830.db"), Some(("2026-12-31-1830".into(), Some("0.14.0-beta.1".into()))));
        for n in ["mako.db", "mako-2026-12-31.db", "mako-2026-13-31-1830.db", "mako-2026-12-31-1830.db-wal", "my-mako-2026-12-31-1830.db", "mako-before-../x-2026-12-31-1830.db", "mako-before-0.1.0/../../x-2026-12-31-1830.db", ".making-abc.db", "mako-2026-12-31-1830.db\n"] { assert_eq!(read(n), None, "{n}"); }
    }
    #[test] fn when_and_how_many() {
        let c = |at| vec![Copy { at, ..copies(&["mako-2026-12-31-1830.db"])[0].clone() }];
        assert!(due(&[], 0) && !due(&c(1000), 1000 + DAY - 1) && due(&c(1000), 1000 + DAY) && due(&c(1_000_000), 0));
        // One from before an update is not the daily one.
        assert!(due(&copies(&["mako-before-0.14.0-2026-12-31-1830.db"]), 0));
        let all = copies(&["mako-2026-12-31-1830.db", "mako-2026-12-31-1829.db", "mako-2026-12-30-0100.db", "mako-2026-12-28-0100.db", "mako-2026-12-27-0100.db",
            "mako-before-0.16.0-2026-12-31-1000.db", "mako-before-0.15.0-2026-12-20-1000.db", "mako-before-0.14.0-2026-12-10-1000.db"]);
        assert_eq!(old(&all), ["mako-2026-12-31-1829.db", "mako-2026-12-27-0100.db", "mako-before-0.14.0-2026-12-10-1000.db"]);
    }
    #[tokio::test] async fn a_copy_before_the_format_changes() {
        let d = place();
        // A new server has nothing to keep.
        let app = App::new(config(&d)).await.unwrap(); assert!(list(&d).is_empty());
        // As an older version left it: no version, and a column missing.
        sqlx::raw_sql("DELETE FROM settings WHERE key = 'version'; ALTER TABLE users DROP COLUMN apart; INSERT INTO users (id, name, hash, admin, hue, created) VALUES (7, 'boss', '', 1, 0, 0)").execute(&app.db).await.unwrap();
        app.db.close().await; drop(app);
        let app = App::new(config(&d)).await.unwrap(); let all = list(&d);
        assert_eq!((all.len(), all[0].before.as_deref()), (1, Some(VERSION)));
        let has = async |db: &Db| sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'apart'").fetch_one(db).await.unwrap();
        let was = open(&dir(&d).join(&all[0].name)).await;
        assert_eq!((has(&was).await, has(&app.db).await), (0, 1));
        assert_eq!(sqlx::query_scalar::<_, String>("SELECT name FROM users WHERE id = 7").fetch_one(&was).await.unwrap(), "boss");
        was.close().await; app.db.close().await; drop(app);
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let mode = |p: PathBuf| std::fs::metadata(p).unwrap().permissions().mode() & 0o777; assert_eq!((mode(dir(&d)), mode(dir(&d).join(&all[0].name))), (0o700, 0o600)); }
        // The same version again changes nothing.
        let app = App::new(config(&d)).await.unwrap(); assert_eq!(list(&d).len(), 1);
        app.db.close().await; let _ = std::fs::remove_dir_all(d);
    }
    #[tokio::test] async fn only_its_own_files_and_no_halves() {
        let d = place(); let to = dir(&d); std::fs::create_dir_all(&to).unwrap();
        for n in ["mine.db", "mako-2020-01-01.db", ".making-old.db", "mako-2020-01-01-0000.db", "mako-2020-01-02-0000.db", "mako-2020-01-03-0000.db"] { std::fs::write(to.join(n), "x").unwrap(); }
        #[cfg(unix)] std::os::unix::fs::symlink(to.join("mine.db"), to.join("mako-2019-01-01-0000.db")).unwrap();
        let app = App::new(config(&d)).await.unwrap();
        let made = make(&app).await.unwrap();
        let names = || { let mut v: Vec<String> = std::fs::read_dir(&to).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect(); v.sort(); v };
        let mut want = vec!["mako-2020-01-01.db".to_string(), "mako-2020-01-02-0000.db".into(), "mako-2020-01-03-0000.db".into(), made, "mine.db".into()];
        #[cfg(unix)] want.push("mako-2019-01-01-0000.db".into());
        want.sort(); assert_eq!(names(), want);
        // A database that cannot be read leaves nothing behind, and says so.
        app.db.close().await; assert!(make(&app).await.is_err()); assert_eq!(names(), want); assert!(app.backups.failed.lock().unwrap().is_some());
        let _ = std::fs::remove_dir_all(d);
    }
    #[cfg(unix)]
    #[tokio::test] async fn starts_without_a_copy() {
        let d = place(); let app = App::new(config(&d)).await.unwrap();
        sqlx::query("DELETE FROM settings WHERE key = 'version'").execute(&app.db).await.unwrap(); app.db.close().await; drop(app);
        // Something else is in the way of the folder.
        std::fs::write(dir(&d), "x").unwrap();
        let app = App::new(config(&d)).await.unwrap(); assert!(app.backups.failed.lock().unwrap().is_some());
        app.db.close().await; let _ = std::fs::remove_dir_all(d);
    }
}
