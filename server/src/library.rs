use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::{Arc, Mutex}, time::Duration};

use axum::{Json, extract::{Path as P, Query, State}};
use futures::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::{app::{App, E, R, S, now}, auth::Admin, images, meta::{self, Meta}, parse, probe};

#[derive(Serialize, Clone, Default)]
pub struct Task { pub stage: &'static str, pub done: usize, pub total: usize, pub running: bool, pub problems: Vec<String>, #[serde(skip)] again: bool }
#[derive(Default)]
pub struct Tasks { map: Mutex<HashMap<i64, Task>>, pub rewatch: tokio::sync::Notify }
impl Tasks {
    pub fn get(&self, id: i64) -> Option<Task> { self.map.lock().unwrap().get(&id).cloned() }
    pub fn edit(&self, id: i64, f: impl FnOnce(&mut Task)) { f(self.map.lock().unwrap().entry(id).or_default()) }
    pub fn stage(&self, id: i64, stage: &'static str, total: usize) { self.edit(id, |t| { t.stage = stage; t.done = 0; t.total = total; }) }
}

#[derive(FromRow, Clone)]
pub struct Library { pub id: i64, pub name: String, pub kind: String, pub paths: String, pub scanned: Option<i64>, /// Look for commercials in its files
    pub ads: bool }
impl Library { pub fn roots(&self) -> Vec<PathBuf> { serde_json::from_str::<Vec<PathBuf>>(&self.paths).unwrap_or_default() } }

/// Whether Mako may put files there. A folder that is shared with a container for reading only says no.
#[cfg(unix)]
pub fn writable(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    // SAFETY: access only reads the path, which is a valid C string.
    std::ffi::CString::new(p.as_os_str().as_bytes()).is_ok_and(|c| unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0)
}
#[cfg(not(unix))]
pub fn writable(p: &Path) -> bool { std::fs::metadata(p).is_ok_and(|m| !m.permissions().readonly()) }

/// Starts a scan, or asks the running one to go around again.
pub fn scan(app: &Arc<App>, id: i64) {
    let mut busy = false;
    app.tasks.edit(id, |t| { if t.running { t.again = true; busy = true; } else { *t = Task { running: true, stage: "Looking for files", ..Default::default() }; } });
    if busy { return; }
    let app = app.clone();
    tokio::spawn(async move {
        loop {
            if let Err(e) = run(&app, id).await { tracing::error!("scan of library {id}: {e:#}"); app.tasks.edit(id, |t| t.problems.push(format!("{e:#}"))); }
            let mut again = false;
            app.tasks.edit(id, |t| { again = t.again; t.again = false; if !again { t.running = false; t.stage = ""; } });
            if !again { break; }
        }
    });
}

pub struct Found { pub path: PathBuf, pub dirs: Vec<String>, pub stem: String, pub size: i64, pub mtime: i64 }
/// Folders that a NAS or a system keeps for itself. In a music library an album may well be called Extras.
fn passed_over(name: &str, music: bool) -> bool { if music { name.starts_with('.') || matches!(name.to_lowercase().as_str(), "@eadir" | "#recycle" | "$recycle.bin" | "lost+found") } else { parse::skip_dir(name) } }
pub fn walk(roots: Vec<PathBuf>, music: bool) -> (Vec<Found>, Vec<PathBuf>, bool) {
    let (mut out, mut gone, mut fresh) = (vec![], vec![], false);
    for root in roots {
        // An unplugged drive looks like an empty folder. Its titles are kept until files can be seen again.
        if std::fs::read_dir(&root).map(|mut d| d.next().is_none()).unwrap_or(true) { gone.push(root); continue; }
        let it = walkdir::WalkDir::new(&root).follow_links(true).into_iter().filter_entry(|e| e.depth() == 0 || !(e.file_type().is_dir() && passed_over(&e.file_name().to_string_lossy(), music)));
        for e in it {
            // A folder that cannot be read for a moment, as on a network drive, says nothing about what is in it.
            let e = match e { Ok(e) => e, Err(e) => { if let (Some(p), Some(io)) = (e.path(), e.io_error()) && io.kind() != std::io::ErrorKind::NotFound { gone.push(p.to_path_buf()); } continue } };
            if !e.file_type().is_file() { continue; }
            let p = e.path();
            let (Some(stem), Some(ext)) = (p.file_stem().and_then(|s| s.to_str()), p.extension().and_then(|s| s.to_str())) else { continue };
            if !(if music { crate::music::AUDIO } else { parse::VIDEO }).contains(&ext.to_lowercase().as_str()) || stem.starts_with('.') || !music && parse::skip_file(stem) { continue; }
            let Ok(m) = e.metadata() else { if p.exists() { gone.push(p.to_path_buf()); } continue };
            let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
            // Still being copied: leave it for the next pass.
            if now() - mtime < 10 && now() >= mtime { fresh = true; continue; }
            let dirs = p.parent().and_then(|d| d.strip_prefix(&root).ok()).map(|d| d.iter().map(|x| x.to_string_lossy().into_owned()).collect()).unwrap_or_default();
            out.push(Found { dirs, stem: stem.to_string(), size: m.len() as i64, mtime, path: p.to_path_buf() });
        }
    }
    (out, gone, fresh)
}

async fn run(app: &Arc<App>, id: i64) -> anyhow::Result<()> {
    let Some(lib): Option<Library> = sqlx::query_as("SELECT * FROM libraries WHERE id = ?").bind(id).fetch_optional(&app.db).await? else { return Ok(()) };
    app.tasks.edit(id, |t| t.problems.clear());
    app.tasks.stage(id, "Looking for files", 0);
    if lib.kind == "music" { return crate::music::scan(app, &lib).await; }
    let roots = lib.roots();
    let (found, gone, fresh) = tokio::task::spawn_blocking(move || walk(roots, false)).await?;
    for g in gone.iter().take(200) { app.tasks.edit(id, |t| t.problems.push(format!("{} is empty or cannot be read. Anything already added from it was kept.", g.display()))); }
    let known: HashMap<String, (i64, i64)> = sqlx::query_as::<_, (String, i64, i64)>("SELECT path, size, mtime FROM files WHERE library_id = ?").bind(id).fetch_all(&app.db).await?.into_iter().map(|(p, s, m)| (p, (s, m))).collect();
    let here: HashSet<String> = found.iter().map(|f| f.path.to_string_lossy().into_owned()).collect();
    let new: Vec<Found> = found.into_iter().filter(|f| known.get(&*f.path.to_string_lossy()) != Some(&(f.size, f.mtime))).collect();

    app.tasks.stage(id, "Reading files", new.len());
    let mut probed = stream::iter(new).map(|f| async { let p = probe::file(&app.cfg.ffprobe, &f.path).await; (f, p) }).buffer_unordered(4);
    while let Some((f, p)) = probed.next().await {
        let r = match p { Ok(p) if p.video.is_some() => add(app, &lib, &f, p).await, Ok(_) => Err(anyhow::anyhow!("has no video")), Err(e) => Err(e) };
        app.tasks.edit(id, |t| { t.done += 1; if let Err(e) = r { if t.problems.len() < 200 { t.problems.push(format!("{}: {e:#}", f.path.file_name().unwrap_or_default().to_string_lossy())); } } });
    }
    drop(probed);
    for p in known.keys().filter(|p| !here.contains(*p) && !gone.iter().any(|g| Path::new(p).starts_with(g))) {
        // A file skipped only because it was just modified is not a missing file.
        if fresh && Path::new(p).exists() { continue; }
        sqlx::query("DELETE FROM files WHERE library_id = ? AND path = ?").bind(id).bind(p).execute(&app.db).await?;
    }
    sqlx::query("DELETE FROM episodes WHERE title_id IN (SELECT id FROM titles WHERE library_id = ?) AND id NOT IN (SELECT episode_id FROM files WHERE episode_id IS NOT NULL)").bind(id).execute(&app.db).await?;
    sqlx::query("DELETE FROM titles WHERE library_id = ? AND id NOT IN (SELECT title_id FROM files)").bind(id).execute(&app.db).await?;

    let todo: Vec<i64> = sqlx::query_scalar("SELECT id FROM titles WHERE library_id = ? AND state = 'new' ORDER BY added DESC, sort").bind(id).fetch_all(&app.db).await?;
    app.tasks.stage(id, "Finding artwork and details", todo.len());
    let mut jobs = stream::iter(todo).map(|t| async move { (t, describe(app, t, None).await) }).buffer_unordered(4);
    while let Some((t, r)) = jobs.next().await {
        app.tasks.edit(id, |x| { x.done += 1; if let Err(e) = &r { let m = format!("Details could not be fetched: {e:#}"); if !x.problems.contains(&m) { x.problems.push(m); } } });
        if let Err(e) = r { tracing::warn!("title {t}: {e:#}"); }
    }
    date_episodes(app, id).await?;
    sqlx::query("UPDATE libraries SET scanned = ? WHERE id = ?").bind(now()).bind(id).execute(&app.db).await?;
    if fresh { let app = app.clone(); tokio::spawn(async move { tokio::time::sleep(Duration::from_secs(20)).await; scan(&app, id); }); }
    Ok(())
}

/// Gives a day to the episodes that nobody else dates, like the news: from Mako's own recording, else from the file of another recorder. One without a name is then called after its day.
async fn date_episodes(app: &App, lib: i64) -> anyhow::Result<()> {
    type Row = (i64, String, String, String, String, i64, f64, Option<i64>, Option<bool>, Option<String>);
    let rows: Vec<Row> = sqlx::query_as("SELECT e.id, e.name, t.title, t.key, f.path, f.mtime, f.duration, r.start, r.fresh, r.date FROM episodes e JOIN titles t ON t.id = e.title_id JOIN files f ON f.episode_id = e.id LEFT JOIN recordings r ON r.path = f.path WHERE t.library_id = ? AND e.aired IS NULL GROUP BY e.id").bind(lib).fetch_all(&app.db).await?;
    for (id, name, title, key, path, mtime, duration, start, fresh, date) in rows {
        // A repeat was first on some other day, which the guide often knows.
        let first = date.as_deref().filter(|_| fresh == Some(false)).and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y%m%d").ok());
        let on = first.or_else(|| Some(chrono::DateTime::from_timestamp(start?, 0)?.with_timezone(&chrono::Local).date_naive())).or_else(|| parse::taped(&path, mtime, duration));
        let Some(on) = on else { continue };
        let n = parse::fold(&name); let bare = n.is_empty() || n == parse::fold(&title) || key.split('|').next() == Some(&n);
        sqlx::query("UPDATE episodes SET aired = ?, name = ? WHERE id = ?").bind(on.to_string()).bind(if bare { on.format("%A, %b %-d").to_string() } else { name }).bind(id).execute(&app.db).await?;
    }
    Ok(())
}

async fn add(app: &App, lib: &Library, f: &Found, p: probe::Probe) -> anyhow::Result<()> {
    let dirs: Vec<&str> = f.dirs.iter().map(String::as_str).collect();
    let (named, eps) = if lib.kind == "movie" { (parse::movie(&dirs, &f.stem), None) } else {
        let e = parse::episode(&dirs, &f.stem).ok_or_else(|| anyhow::anyhow!("no season and episode number in the name"))?;
        (e.show.clone(), Some(e))
    };
    let key = format!("{}|{}", parse::fold(&named.title), named.year.map(|y| y.to_string()).unwrap_or_default());
    let t = now();
    // Newness follows the file's age, so a first scan of an old library is not all "just added".
    let added = f.mtime.min(t);
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    let title: i64 = sqlx::query_scalar("INSERT INTO titles (library_id, kind, key, title, sort, year, hint, added) VALUES (?,?,?,?,?,?,?,?) ON CONFLICT(library_id, key) DO UPDATE SET added = MAX(added, excluded.added) RETURNING id")
        .bind(lib.id).bind(&lib.kind).bind(&key).bind(&named.title).bind(parse::sort_key(&named.title)).bind(named.year).bind(&named.hint).bind(added).fetch_one(&mut *tx).await?;
    let mut episode = None;
    if let Some(e) = eps {
        // A double episode is one file; it is listed under its first number.
        let name = if e.last > e.number { format!("{}{}Episodes {}-{}", e.name, if e.name.is_empty() { "" } else { " · " }, e.number, e.last) } else { e.name };
        let (id, fresh): (i64, i64) = sqlx::query_as("INSERT INTO episodes (title_id, season, number, name, added, aired) VALUES (?,?,?,?,?,?) ON CONFLICT(title_id, season, number) DO UPDATE SET added = added RETURNING id, (overview = '' AND (aired IS NULL OR season >= 1900))")
            .bind(title).bind(e.season).bind(e.number).bind(name).bind(added).bind(parse::day_of(e.season, e.number).map(|d| d.to_string())).fetch_one(&mut *tx).await?;
        // What was picked and changed by hand is kept apart, so looking again does not undo it.
        if fresh == 1 { sqlx::query("UPDATE titles SET state = 'new' WHERE id = ?").bind(title).execute(&mut *tx).await?; }
        episode = Some(id);
    }
    sqlx::query("INSERT INTO files (library_id, path, title_id, episode_id, size, mtime, duration, probe, added) VALUES (?,?,?,?,?,?,?,?,?) ON CONFLICT(library_id, path) DO UPDATE SET title_id=excluded.title_id, episode_id=excluded.episode_id, size=excluded.size, mtime=excluded.mtime, duration=excluded.duration, probe=excluded.probe")
        .bind(lib.id).bind(f.path.to_string_lossy()).bind(title).bind(episode).bind(f.size).bind(f.mtime).bind(p.duration).bind(serde_json::to_string(&p)?).bind(t).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

#[derive(FromRow)]
struct Row { library_id: i64, kind: String, title: String, year: Option<i64>, hint: Option<String>, provider: Option<String>, provider_id: Option<String>, pick: Option<String>, edits: Option<String> }

/// Fills in one title. `pick` is a match an admin chose by hand.
pub async fn describe(app: &App, id: i64, pick: Option<(String, String)>) -> anyhow::Result<()> {
    let Some(r): Option<Row> = sqlx::query_as("SELECT library_id, kind, title, year, hint, provider, provider_id, pick, edits FROM titles WHERE id = ?").bind(id).fetch_optional(&app.db).await? else { return Ok(()) };
    let files: Vec<(i64, String)> = sqlx::query_as("SELECT f.id, f.path FROM files f LEFT JOIN episodes e ON e.id = f.episode_id WHERE f.title_id = ? ORDER BY e.season = 0, e.season, e.number, f.id").bind(id).fetch_all(&app.db).await?;
    let Some((first_id, first_path)) = files.first().cloned() else { return Ok(()) };
    let lib: Library = sqlx::query_as("SELECT * FROM libraries WHERE id = ?").bind(r.library_id).fetch_one(&app.db).await?;
    let path = PathBuf::from(&first_path);
    let dir = path.parent().unwrap_or(Path::new("/")).to_path_buf();
    let roots = lib.roots();
    let mut m = if r.kind == "movie" {
        let videos = std::fs::read_dir(&dir).map(|d| d.flatten().filter(|e| e.path().extension().and_then(|x| x.to_str()).is_some_and(|x| parse::VIDEO.contains(&x.to_lowercase().as_str()))).count()).unwrap_or(0);
        let solo = !roots.contains(&dir) && videos <= files.len();
        meta::local(app, &dir, path.file_stem().and_then(|s| s.to_str()), solo).await
    } else {
        // The show's own folder is the one directly under a library root.
        match roots.iter().find_map(|root| path.strip_prefix(root).ok().and_then(|p| p.iter().next()).map(|n| root.join(n))) { Some(top) if top.is_dir() => meta::local(app, &top, None, true).await, _ => Meta::default() }
    };
    let seasons: Vec<i64> = sqlx::query_scalar("SELECT DISTINCT season FROM episodes WHERE title_id = ?").bind(id).fetch_all(&app.db).await?;
    // Once chosen by hand it stays that one, also when new episodes come.
    let pick = pick.or_else(|| r.pick.as_deref().and_then(|p| p.split_once(':')).map(|(p, i)| (p.to_string(), i.to_string())));
    let picked = pick.is_some(); let chosen = pick.as_ref().map(|(p, i)| format!("{p}:{i}"));
    let had = picked || r.provider.is_some();
    let again = match (r.provider, r.provider_id) { (Some(p), Some(i)) => Some(format!("{p}:{i}")), _ => None };
    let hint = m.provider_id.as_ref().map(|i| format!("tmdb:{i}")).or(r.hint).or(again);
    let online = match pick {
        Some((p, i)) => meta::fetch(app, &r.kind, &p, &i, &seasons).await.map(Some),
        None => meta::find(app, &r.kind, m.title.as_deref().unwrap_or(&r.title), m.year.or(r.year), hint.as_deref(), &seasons).await,
    };
    let problem = online.as_ref().err().map(|e| format!("{e:#}"));
    // What is known already is worth more than nothing. It stays 'new', so the next scan tries again.
    if let Some(p) = &problem && had { anyhow::bail!("{p}"); }
    // TMDB knows the films of a collection that are not here yet, so its collection wins over the name in an NFO.
    let online_set = online.as_ref().ok().and_then(|o| o.as_ref()).and_then(|o| o.set.clone());
    match online { Ok(Some(o)) if picked => { let l = std::mem::replace(&mut m, o); m.fill(l); } Ok(Some(o)) => m.fill(o), _ => {} }

    if online_set.is_some() { m.set = online_set; }
    if r.kind != "movie" { m.set = None; }
    if m.backdrop.is_none() { m.backdrop = Some(format!("frame:{first_id}")); }
    let mut hue = None;
    for src in [m.poster.as_deref().filter(|_| m.backdrop.as_deref().is_some_and(|b| b.starts_with("frame:"))), m.backdrop.as_deref(), m.poster.as_deref()].into_iter().flatten() {
        hue = images::hue(app, src).await;
        if hue.is_some() { break; }
    }
    let age = m.age();
    let title = m.title.clone().unwrap_or(r.title);
    // A failed lookup stays 'new' so the next scan tries again.
    let state = if problem.is_some() { "new" } else if picked { "fixed" } else if m.provider.is_some() { "matched" } else { "local" };
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    // Empty means it was looked up and belongs to none; a failed lookup leaves it unknown for the collections to try again.
    let set = match &m.set { Some((k, _)) => Some(k.clone()), None if problem.is_none() && r.kind == "movie" => Some(String::new()), None => None };
    if let Some((k, name)) = &m.set { sqlx::query("INSERT INTO collections (key, name) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET name = CASE WHEN collections.refreshed IS NULL THEN excluded.name ELSE collections.name END").bind(k).bind(name).execute(&mut *tx).await?; }
    sqlx::query("UPDATE titles SET title=?, sort=?, year=?, overview=?, tagline=?, runtime=?, rating=?, certificate=?, age=?, genres=?, people=?, poster=?, backdrop=?, logo=?, hue=?, provider=?, provider_id=?, state=?, set_key=COALESCE(?, set_key), pick=? WHERE id=?")
        .bind(&title).bind(parse::sort_key(&title)).bind(m.year.or(r.year)).bind(&m.overview).bind(&m.tagline).bind(m.runtime).bind(m.rating).bind(&m.certificate).bind(age).bind(json!(m.genres).to_string()).bind(json!(m.people).to_string())
        .bind(&m.poster).bind(&m.backdrop).bind(&m.logo).bind(hue).bind(&m.provider).bind(&m.provider_id).bind(state).bind(set).bind(if problem.is_some() { r.pick } else { chosen }).bind(id).execute(&mut *tx).await?;
    for e in &m.episodes {
        sqlx::query("UPDATE episodes SET name = CASE WHEN ? != '' THEN ? ELSE name END, overview = ?, aired = COALESCE(?, aired), still = ?, runtime = ? WHERE title_id = ? AND season = ? AND number = ?")
            .bind(&e.name).bind(&e.name).bind(&e.overview).bind(&e.aired).bind(&e.still).bind(e.runtime).bind(id).bind(e.season).bind(e.number).execute(&mut *tx).await?;
    }
    if let Some(e) = r.edits.as_deref().and_then(|e| serde_json::from_str::<Value>(e).ok()) { put_edits(&mut tx, id, &e).await?; }
    tx.commit().await?;
    match problem { Some(p) => anyhow::bail!(p), None => Ok(()) }
}

/* ---------- Watching folders ---------- */

pub async fn watch(app: Arc<App>) {
    use notify::Watcher;
    // Movies that were left without details get another try, because Mako may have come with a key since.
    if !app.tmdb_key().is_empty() { let _ = sqlx::query("UPDATE titles SET state = 'new' WHERE state = 'local' AND kind = 'movie' AND provider IS NULL").execute(&app.db).await; }
    // Shows that go by their host in a guide can be found since 0.5.3.
    let _ = sqlx::query("UPDATE titles SET state = 'new' WHERE state = 'local' AND kind = 'show' AND provider IS NULL AND (title LIKE '% with %' OR title LIKE '% starring %')").execute(&app.db).await;
    loop {
        let libs: Vec<Library> = sqlx::query_as("SELECT * FROM libraries").fetch_all(&app.db).await.unwrap_or_default();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<PathBuf>();
        let made = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
            if let Ok(e) = e && !matches!(e.kind, notify::EventKind::Access(_)) { for p in e.paths { let _ = tx.send(p); } }
        });
        let mut watcher = match made { Ok(w) => Some(w), Err(e) => { tracing::warn!("folders cannot be watched: {e}"); None } };
        let roots: Vec<(i64, PathBuf)> = libs.iter().flat_map(|l| l.roots().into_iter().map(|r| (l.id, r))).collect();
        if let Some(w) = watcher.as_mut() { for (_, r) in &roots { if let Err(e) = w.watch(r, notify::RecursiveMode::Recursive) { tracing::warn!("{} is not watched: {e}", r.display()); } } }
        let mut dirty: HashSet<i64> = HashSet::new();
        let mut full = tokio::time::interval(Duration::from_secs(6 * 3600));
        loop {
            tokio::select! {
                _ = app.tasks.rewatch.notified() => break,
                _ = full.tick() => for l in &libs { scan(&app, l.id) },
                Some(p) = rx.recv(), if watcher.is_some() => { for (id, r) in &roots { if p.starts_with(r) { dirty.insert(*id); } } }
                // Quiet for a while: whatever was being copied has probably finished.
                _ = tokio::time::sleep(Duration::from_secs(12)), if !dirty.is_empty() => for id in dirty.drain() { scan(&app, id) },
            }
        }
    }
}

/* ---------- Requests ---------- */

pub async fn list(State(app): S, _: Admin) -> R<Json<Value>> {
    let libs: Vec<Library> = sqlx::query_as("SELECT * FROM libraries ORDER BY id").fetch_all(&app.db).await?;
    let mut out = vec![];
    for l in libs {
        let (titles, files, size): (i64, i64, i64) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM titles WHERE library_id = ?1), COUNT(*), COALESCE(SUM(size), 0) FROM files WHERE library_id = ?1").bind(l.id).fetch_one(&app.db).await?;
        let (titles, files, size) = if l.kind != "music" { (titles, files, size) } else { sqlx::query_as("SELECT (SELECT COUNT(*) FROM albums WHERE library_id = ?1), COUNT(*), COALESCE(SUM(size), 0) FROM tracks WHERE library_id = ?1").bind(l.id).fetch_one(&app.db).await? };
        out.push(json!({ "id": l.id, "name": l.name, "kind": l.kind, "paths": l.roots(), "scanned": l.scanned, "titles": titles, "files": files, "size": size, "task": app.tasks.get(l.id), "ads": l.ads, "adsFound": if l.ads { crate::ads::progress(&app, l.id).await? } else { Value::Null } }));
    }
    Ok(Json(json!(out)))
}
#[derive(Deserialize)]
pub struct Body { name: String, #[serde(default)] kind: String, paths: Vec<String>, /// Not said by an app from before there was a choice
    ads: Option<bool> }
fn check(paths: &[String]) -> R<()> {
    if paths.is_empty() { return Err(E::bad("Choose at least one folder.")); }
    for p in paths { if !Path::new(p).is_absolute() || std::fs::read_dir(p).is_err() { return Err(E::bad(format!("The server cannot open {p}. Check that the folder exists and that Mako may read it."))); } }
    Ok(())
}
pub async fn create(State(app): S, _: Admin, Json(b): Json<Body>) -> R<Json<Value>> {
    if !["movie", "show", "music"].contains(&b.kind.as_str()) { return Err(E::bad("Choose Movies, TV shows or Music.")); }
    check(&b.paths)?;
    let name = if b.name.trim().is_empty() { match b.kind.as_str() { "movie" => "Movies", "music" => "Music", _ => "TV shows" } } else { b.name.trim() };
    let id = sqlx::query("INSERT INTO libraries (name, kind, paths, created, ads) VALUES (?,?,?,?,?)").bind(name).bind(&b.kind).bind(json!(b.paths).to_string()).bind(now()).bind(b.ads.unwrap_or(false)).execute(&app.db).await?.last_insert_rowid();
    app.tasks.rewatch.notify_one();
    scan(&app, id);
    Ok(Json(json!({ "id": id })))
}
pub async fn edit(State(app): S, _: Admin, P(id): P<i64>, Json(b): Json<Body>) -> R<Json<Value>> {
    check(&b.paths)?;
    sqlx::query("UPDATE libraries SET name = ?, paths = ?, ads = COALESCE(?, ads) WHERE id = ?").bind(b.name.trim()).bind(json!(b.paths).to_string()).bind(b.ads).bind(id).execute(&app.db).await?;
    // Titles from folders that were taken out go with them.
    let files: Vec<(i64, String)> = sqlx::query_as("SELECT id, path FROM files WHERE library_id = ?").bind(id).fetch_all(&app.db).await?;
    for (f, p) in files { if !b.paths.iter().any(|r| Path::new(&p).starts_with(r)) { sqlx::query("DELETE FROM files WHERE id = ?").bind(f).execute(&app.db).await?; } }
    let songs: Vec<(i64, String)> = sqlx::query_as("SELECT id, path FROM tracks WHERE library_id = ?").bind(id).fetch_all(&app.db).await?;
    for (f, p) in songs { if !b.paths.iter().any(|r| Path::new(&p).starts_with(r)) { sqlx::query("DELETE FROM tracks WHERE id = ?").bind(f).execute(&app.db).await?; } }
    app.tasks.rewatch.notify_one(); app.ads.kick.notify_one();
    scan(&app, id);
    Ok(Json(json!({})))
}
pub async fn remove(State(app): S, _: Admin, P(id): P<i64>) -> R<Json<Value>> {
    sqlx::query("DELETE FROM libraries WHERE id = ?").bind(id).execute(&app.db).await?;
    app.tasks.rewatch.notify_one();
    Ok(Json(json!({})))
}
pub async fn rescan(State(app): S, _: Admin, P(id): P<i64>) -> R<Json<Value>> {
    sqlx::query("UPDATE titles SET state = 'new' WHERE library_id = ? AND state = 'local'").bind(id).execute(&app.db).await?;
    // What has no picture yet gets another try.
    sqlx::query("UPDATE albums SET state = 'new' WHERE library_id = ? AND cover IS NULL").bind(id).execute(&app.db).await?;
    sqlx::query("UPDATE music_artists SET state = 'new' WHERE library_id = ? AND (image IS NULL OR bio = '') AND state = 'done'").bind(id).execute(&app.db).await?;
    scan(&app, id);
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Dir { #[serde(default)] path: String }
pub async fn browse(State(_): S, _: Admin, Query(q): Query<Dir>) -> R<Json<Value>> {
    let path = if q.path.is_empty() { std::env::var("HOME").unwrap_or_else(|_| "/".into()) } else { q.path };
    let p = PathBuf::from(&path);
    let mut dirs: Vec<String> = std::fs::read_dir(&p).map_err(|_| E::bad("The server cannot open that folder."))?.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect();
    dirs.sort_by_key(|d| d.to_lowercase());
    Ok(Json(json!({ "path": path, "parent": p.parent(), "dirs": dirs })))
}

#[derive(Deserialize)]
pub struct Find { #[serde(default)] q: String, year: Option<i64> }
pub async fn matches(State(app): S, _: Admin, P(id): P<i64>, Query(q): Query<Find>) -> R<Json<Value>> {
    let (kind, title, year): (String, String, Option<i64>) = sqlx::query_as("SELECT kind, title, year FROM titles WHERE id = ?").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    if kind == "movie" && app.tmdb_key().is_empty() { return Err(E::bad("Add a TMDB key under Settings to look up movies.")); }
    let (t, y) = if q.q.trim().is_empty() { (title, year) } else { (q.q, q.year) };
    let c = meta::search(&app, &kind, &t, y).await.map_err(|e| E::bad(format!("The lookup failed: {e:#}.")))?;
    Ok(Json(json!(c.iter().map(|c| c.json()).collect::<Vec<_>>())))
}
#[derive(Deserialize)]
pub struct Pick { provider: String, id: String }
pub async fn set_match(State(app): S, _: Admin, P(id): P<i64>, Json(b): Json<Pick>) -> R<Json<Value>> {
    describe(&app, id, Some((b.provider, b.id))).await.map_err(|e| E::bad(format!("The details could not be fetched: {e:#}.")))?;
    Ok(Json(json!({})))
}

/* ---------- Changed by hand ---------- */

const TEXTS: &[(&str, usize)] = &[("title", 300), ("overview", 5000), ("tagline", 300), ("certificate", 20), ("poster", 500), ("backdrop", 500), ("logo", 500)];
/// Lays what the owner changed over what was found. Only names from the lists here get into the query.
async fn put_edits(c: &mut sqlx::SqliteConnection, id: i64, e: &Value) -> anyhow::Result<()> {
    for (k, _) in TEXTS { if let Some(v) = e[k].as_str() { sqlx::query(&format!("UPDATE titles SET {k} = ? WHERE id = ?")).bind(v).bind(id).execute(&mut *c).await?; } }
    if let Some(t) = e["title"].as_str() { sqlx::query("UPDATE titles SET sort = ? WHERE id = ?").bind(parse::sort_key(t)).bind(id).execute(&mut *c).await?; }
    if let Some(t) = e["sort"].as_str() { sqlx::query("UPDATE titles SET sort = ? WHERE id = ?").bind(parse::fold(t)).bind(id).execute(&mut *c).await?; }
    if let Some(t) = e["certificate"].as_str() { sqlx::query("UPDATE titles SET age = ? WHERE id = ?").bind(parse::age_of(t)).bind(id).execute(&mut *c).await?; }
    if let Some(y) = e["year"].as_i64() { sqlx::query("UPDATE titles SET year = ? WHERE id = ?").bind(y).bind(id).execute(&mut *c).await?; }
    if e["genres"].is_array() { sqlx::query("UPDATE titles SET genres = ? WHERE id = ?").bind(e["genres"].to_string()).bind(id).execute(&mut *c).await?; }
    Ok(())
}
/// Changes a title's details. A field that is `null` goes back to what was found. `upload` is a picture from the owner's own device.
pub async fn edit_title(State(app): S, _: Admin, P(id): P<i64>, Json(b): Json<serde_json::Map<String, Value>>) -> R<Json<Value>> {
    let (old, kind): (Option<String>, String) = sqlx::query_as("SELECT edits, kind FROM titles WHERE id = ?").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    let mut e: serde_json::Map<String, Value> = old.and_then(|o| serde_json::from_str(&o).ok()).unwrap_or_default(); let mut back = false;
    for (k, v) in b {
        if k == "upload" {
            let (what, data) = (v["what"].as_str().unwrap_or(""), v["picture"].as_str().unwrap_or("")); if !["poster", "backdrop", "logo"].contains(&what) { return Err(E::bad("Unknown picture.")); }
            e.insert(what.into(), json!(images::take_in(&app, data).await?)); continue;
        }
        if v.is_null() { back |= e.remove(&k).is_some(); continue; }
        let v = match k.as_str() {
            "year" => json!(v.as_i64().filter(|y| (1850..=2200).contains(y)).ok_or_else(|| E::bad("Enter a year such as 1999."))?),
            "genres" => json!(v.as_array().into_iter().flatten().filter_map(Value::as_str).map(|g| g.trim().chars().take(40).collect::<String>()).filter(|g| !g.is_empty()).take(8).collect::<Vec<_>>()),
            "sort" => json!(v.as_str().unwrap_or("").chars().take(300).collect::<String>()),
            _ => { let most = TEXTS.iter().find(|t| t.0 == k).ok_or_else(|| E::bad("That cannot be changed."))?.1; json!(v.as_str().unwrap_or("").trim().chars().take(most).collect::<String>()) }
        };
        if k == "title" && v == "" { return Err(E::bad("Enter a title.")); }
        if ["poster", "backdrop", "logo"].contains(&&*k) && !v.as_str().is_some_and(images::known) { return Err(E::bad("That picture cannot be used.")); }
        e.insert(k, v);
    }
    let e = Value::Object(e); let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("UPDATE titles SET edits = ? WHERE id = ?").bind(if e.as_object().is_some_and(|o| o.is_empty()) { None } else { Some(e.to_string()) }).bind(id).execute(&mut *tx).await?;
    put_edits(&mut tx, id, &e).await?; tx.commit().await?;
    // What was found before is not kept, so going back means looking again.
    if back { describe(&app, id, None).await.map_err(|e| E::bad(format!("The original details could not be fetched: {e:#}.")))?; }
    let (poster, backdrop): (Option<String>, Option<String>) = sqlx::query_as("SELECT poster, backdrop FROM titles WHERE id = ?").bind(id).fetch_one(&app.db).await?;
    let mut hue = None; for p in [backdrop.as_deref().filter(|b| !b.starts_with("frame:")), poster.as_deref(), backdrop.as_deref()].into_iter().flatten() { hue = images::hue(&app, p).await; if hue.is_some() { break; } }
    sqlx::query("UPDATE titles SET hue = ? WHERE id = ?").bind(hue).bind(id).execute(&app.db).await?; let _ = kind;
    Ok(Json(json!({})))
}
/// What can be chosen for a title: its pictures from the same place as its details, and which fields were changed by hand.
pub async fn art(State(app): S, _: Admin, P(id): P<i64>) -> R<Json<Value>> {
    let (kind, p, pid, edits, sort): (String, Option<String>, Option<String>, Option<String>, String) = sqlx::query_as("SELECT kind, provider, provider_id, edits, sort FROM titles WHERE id = ?").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    let found = match (p.as_deref(), pid) { (Some(p), Some(i)) => meta::pictures(&app, &kind, p, &i).await.unwrap_or_else(|e| { tracing::warn!("pictures of {id}: {e:#}"); json!({}) }), _ => json!({}) };
    let edits: Value = edits.and_then(|e| serde_json::from_str(&e).ok()).unwrap_or(json!({}));
    let list = |k: &str| found[k].as_array().cloned().unwrap_or_default();
    Ok(Json(json!({ "poster": list("poster"), "backdrop": list("backdrop"), "logo": list("logo"), "edited": edits.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()), "sort": sort })))
}
