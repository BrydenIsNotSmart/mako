//! A one-time move. The only thing kept between preview and import is the set of local changes.
use std::{collections::HashMap, sync::{Arc, Mutex}, time::Duration};

use axum::{Extension, Json, Router, extract::State, routing::get};
use futures::TryStreamExt;
use reqwest::{Client, Url, header::HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Notify, oneshot};

use crate::{app::{App, E, R, S, now, random_id}, auth::{self, Admin, User}};

const PAGE: usize = 100;
const LIMIT: usize = 250_000;
const TOO_BIG: &str = "This library or history is too large to import.";
const INVALID: &str = "Plex gave an answer Mako could not read.";
const NETWORK: &str = "Could not reach Plex. Check its address and try again.";

fn number(v: &Value) -> Option<i64> { v.as_i64().or_else(|| v.as_str()?.parse().ok()).filter(|&x| x >= 0) }
fn list(v: &Value) -> &[Value] { v.as_array().map(Vec::as_slice).unwrap_or_default() }
fn label(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().chars().filter(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(100).collect()
}

struct Plex { http: Client, base: Url, token: HeaderValue }
impl Plex {
    fn new(address: &str, token: &str) -> R<Self> {
        let bad = || E::bad("Enter just the http:// or https:// address and port of your Plex server.");
        let base = Url::parse(address).map_err(|_| bad())?;
        if !matches!(base.scheme(), "http" | "https") || !base.has_host() || !base.username().is_empty() || base.password().is_some()
            || base.path() != "/" || base.query().is_some() || base.fragment().is_some() || address.contains(['@', '\\']) || address.chars().any(char::is_whitespace) { return Err(bad()); }
        if token.is_empty() || token.len() > 512 || !token.bytes().all(|b| b.is_ascii_graphic()) { return Err(E::bad("Enter your Plex token.")); }
        let mut token = HeaderValue::from_str(token).map_err(|_| E::bad("Check your Plex token."))?;
        token.set_sensitive(true);
        let http = Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(20)).build()?;
        Ok(Self { http, base, token })
    }
    // Only fixed paths and numeric section ids. Never follow Plex links or pass its errors to the log.
    async fn get(&self, path: &str) -> R<Value> {
        let url = self.base.join(path).map_err(|_| E::bad(INVALID))?;
        if url.origin() != self.base.origin() { return Err(E::bad(INVALID)); }
        let mut res = self.http.get(url).header("Accept", "application/json").header("X-Plex-Token", self.token.clone())
            .header("X-Plex-Client-Identifier", "mako-import").send().await.map_err(|_| E::bad(NETWORK))?;
        match res.status().as_u16() {
            200 => (),
            300..=399 => return Err(E::bad("Plex redirected the request. Enter its direct address.")),
            401 | 403 => return Err(E::bad("Plex refused access. Check the server owner’s token.")),
            _ => return Err(E::bad("Plex could not open this page.")),
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(|_| E::bad(NETWORK))? {
            if bytes.len() + chunk.len() > 4 << 20 { return Err(E::bad(TOO_BIG)); }
            bytes.extend_from_slice(&chunk);
        }
        let mut v: Value = serde_json::from_slice(&bytes).map_err(|_| E::bad(INVALID))?;
        // Even a successful response could echo the header in a title or an account name.
        fn echoes(v: &Value, token: &str) -> bool {
            match v {
                Value::String(s) => s.contains(token),
                Value::Object(m) => m.values().any(|x| echoes(x, token)),
                Value::Array(a) => a.iter().any(|x| echoes(x, token)),
                _ => false,
            }
        }
        if !v["MediaContainer"].is_object() || echoes(&v, self.token.to_str().unwrap()) { return Err(E::bad(INVALID)); }
        Ok(v["MediaContainer"].take())
    }
    async fn pages(&self, path: &str, status: &Shared, mut read: impl FnMut(&Value)) -> R<()> {
        let sep = if path.contains('?') { '&' } else { '?' };
        let mut start = 0;
        loop {
            let page = self.get(&format!("{path}{sep}X-Plex-Container-Start={start}&X-Plex-Container-Size={PAGE}")).await?;
            let rows = list(&page["Metadata"]);
            if rows.len() > PAGE || number(&page["offset"]).is_some_and(|n| n != start)
                || number(&page["size"]).is_some_and(|n| n != rows.len() as i64) { return Err(E::bad(INVALID)); }
            let total = number(&page["totalSize"]);
            if rows.is_empty() && total.is_some_and(|n| n > start) { return Err(E::bad(INVALID)); }
            {
                let mut job = status.lock().unwrap();
                job.view.checked += rows.len();
                if job.view.checked > 2 * LIMIT { return Err(E::bad(TOO_BIG)); }
            }
            for row in rows { read(row); }
            start += rows.len() as i64;
            if total.map_or(rows.len() < PAGE, |n| start >= n) { return Ok(()); }
        }
    }
}

#[derive(Serialize)]
struct Library { id: i64, name: String, shows: bool }
#[derive(Serialize)]
struct Account { id: i64, name: String }
#[derive(Default, Serialize)]
struct View {
    id: String, stage: &'static str, error: String, libraries: Vec<Library>, accounts: Vec<Account>, people: HashMap<i64, i64>,
    checked: usize, movies: usize, episodes: usize, resumes: usize, ratings: usize, missing: usize, examples: Vec<String>,
    total: usize, done: usize, changed: usize,
}
type People = HashMap<i64, i64>;
#[derive(Default)]
struct Job { view: View, cancel: Option<Arc<Notify>>, choose: Option<oneshot::Sender<People>>, approve: Option<oneshot::Sender<()>> }
type Shared = Arc<Mutex<Job>>;

pub fn routes() -> Router<Arc<App>> {
    Router::new().route("/plex", get(status).post(command)).layer(Extension(Shared::default()))
}
async fn status(_: Admin, Extension(job): Extension<Shared>) -> Json<Value> { Json(json!(job.lock().unwrap().view)) }

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum Command { Look { address: String, token: String }, Preview { people: Value }, Import, Cancel }

async fn command(State(app): S, _: Admin, Extension(shared): Extension<Shared>, Json(body): Json<Value>) -> R<Json<Value>> {
    let mut job = shared.lock().unwrap();
    let expired = || E::bad("This import has changed. Check its progress again.");
    if body["id"] != job.view.id { return Err(expired()); }
    match serde_json::from_value(body).map_err(|_| E::bad("Check the import details."))? {
        Command::Look { address, token } => {
            if job.cancel.is_some() { return Err(E::bad("A Plex import is already running.")); }
            let plex = Plex::new(address.trim(), token.trim())?;
            let cancel = Arc::new(Notify::new());
            *job = Job { view: View { id: random_id(16), stage: "looking", ..View::default() }, cancel: Some(cancel.clone()), ..Job::default() };
            let state = shared.clone();
            tokio::spawn(async move {
                let result = run(&app, plex, &state, &cancel).await;
                let mut job = state.lock().unwrap();
                job.view.stage = match result {
                    Ok(true) => "done", Ok(false) => "cancelled",
                    Err(e) => { job.view.error = e.1; "failed" }
                };
                job.cancel = None; job.choose = None; job.approve = None;
            });
        }
        Command::Preview { people } => {
            let people: People = serde_json::from_value(people).map_err(|_| E::bad("Check the accounts."))?;
            if people.is_empty() || people.iter().any(|(a, u)| *u <= 0 || !job.view.accounts.iter().any(|x| x.id == *a)) { return Err(E::bad("Choose who to import.")); }
            job.choose.take().ok_or_else(expired)?.send(people.clone()).map_err(|_| expired())?;
            job.view.people = people;
            job.view.stage = "checking";
        }
        Command::Import => {
            job.approve.take().ok_or_else(expired)?.send(()).map_err(|_| expired())?;
            job.view.stage = "importing";
        }
        Command::Cancel => { job.cancel.as_ref().ok_or_else(expired)?.notify_one(); job.view.stage = "stopping"; }
    }
    Ok(Json(json!(job.view)))
}

async fn run(app: &App, plex: Plex, state: &Shared, cancel: &Notify) -> R<bool> {
    let prepare = async {
        let sections = plex.get("/library/sections").await?;
        let accounts = plex.get("/accounts").await?;
        let mut libraries = Vec::new();
        for l in list(&sections["Directory"]) {
            if !matches!(l["type"].as_str(), Some("movie" | "show")) { continue; }
            let Some(id) = number(&l["key"]).filter(|&k| k > 0) else { continue };
            libraries.push(Library { id, name: label(&l["title"]), shows: l["type"] == "show" });
        }
        if libraries.is_empty() { return Err(E::bad("No movie or TV libraries found.")); }
        let mut users = Vec::new();
        for a in list(&accounts["Account"]) {
            // Account numbers make a round trip through the browser as JavaScript numbers.
            let Some(id) = number(&a["id"]).filter(|&k| k > 0 && k < 1 << 53) else { continue };
            if users.iter().any(|x: &Account| x.id == id) { return Err(E::bad(INVALID)); }
            let name = label(&a["name"]);
            // A name stripped of hidden characters must not automatically select another person.
            users.push(Account { id, name: if a["name"] == name { name } else { String::new() } });
            if users.len() > 256 { return Err(E::bad(TOO_BIG)); }
        }
        // Local account 1 is the server owner. Account 0 is a placeholder.
        if !users.iter().any(|x| x.id == 1) { users.insert(0, Account { id: 1, name: String::new() }); }
        if libraries.len() > 256 { return Err(E::bad(TOO_BIG)); }
        let paths: Vec<_> = libraries.iter().map(|l| format!("/library/sections/{}/all?type={}&includeGuids=1", l.id, if l.shows { 4 } else { 1 })).collect();
        let (send, choice) = oneshot::channel();
        {
            let mut job = state.lock().unwrap();
            job.view.libraries = libraries; job.view.accounts = users; job.choose = Some(send); job.view.stage = "choose";
        }
        let people = choice.await.map_err(|_| E::bad("Import stopped."))?;
        let plan = preview(app, &plex, state, paths, &people).await?;
        drop(plex);
        let (send, confirm) = oneshot::channel();
        {
            let mut job = state.lock().unwrap();
            plan.describe(&mut job.view);
            job.approve = Some(send); job.view.stage = "preview";
        }
        confirm.await.map_err(|_| E::bad("Import stopped."))?;
        Ok(plan)
    };
    let plan = tokio::select! {
        biased;
        _ = cancel.notified() => return Ok(false),
        _ = tokio::time::sleep(Duration::from_secs(1800)) => return Err(E::bad("The Plex preview timed out. Start again.")),
        p = prepare => p?,
    };
    plan.save(app, state, cancel).await
}

#[derive(PartialEq, Eq, Hash)]
enum Key { File(bool, String, i64), Provider(String, String), Movie(String, i64), Episode(String, i64, i64) }
fn filename(path: &str) -> String { path.rsplit(['/', '\\']).next().unwrap_or_default().to_lowercase() }

#[derive(Clone, Copy)]
struct Item { kind: &'static str, id: i64, file: i64, added: i64, size: i64, length: f64, library: i64, age: Option<i64> }
type Hit = Option<Item>;
fn agree(first: Hit, other: Hit) -> Hit { first.filter(|x| other.is_some_and(|y| x.kind == y.kind && x.id == y.id)) }

// An ambiguous key stays ambiguous, even if one of its matches appears again.
#[derive(Default)]
struct Index { keys: HashMap<Key, Hit>, plex: HashMap<i64, Hit> }
impl Index {
    fn add(&mut self, k: Key, item: Item) { self.keys.entry(k).and_modify(|v| *v = agree(*v, Some(item))).or_insert(Some(item)); }
    async fn load(app: &App) -> R<Self> {
        use sqlx::Row;
        let mut rows = sqlx::query("SELECT f.id, f.added, f.path, f.size, f.duration, t.library_id, t.age, t.id AS title_id, t.title, t.year, t.provider, t.provider_id, e.id AS episode, e.season, e.number
            FROM files f JOIN titles t ON t.id = f.title_id LEFT JOIN episodes e ON e.id = f.episode_id WHERE t.kind = 'movie' OR e.id IS NOT NULL").fetch(&app.db);
        let mut index = Self::default();
        let mut bytes = 0;
        let mut count = 0;
        while let Some(row) = rows.try_next().await? {
            let episode: Option<i64> = row.try_get("episode")?;
            let size = row.try_get("size")?;
            let item = Item { kind: if episode.is_some() { "episode" } else { "movie" }, id: episode.unwrap_or(row.try_get("title_id")?), file: row.try_get("id")?,
                added: row.try_get("added")?, size, length: row.try_get("duration")?, library: row.try_get("library_id")?, age: row.try_get("age")? };
            let file = filename(row.try_get("path")?);
            let title = row.try_get::<&str, _>("title")?.trim().to_lowercase();
            count += 1;
            bytes += file.len() + title.len();
            if count > LIMIT || bytes > 48 << 20 { return Err(E::bad(TOO_BIG)); }
            if size > 0 && !file.is_empty() { index.add(Key::File(episode.is_some(), file, size), item); }
            if episode.is_some() {
                index.add(Key::Episode(title, row.try_get("season")?, row.try_get("number")?), item);
            } else {
                if let Some(year) = row.try_get("year")? { index.add(Key::Movie(title, year), item); }
                if let (Some(p), Some(id)) = (row.try_get::<Option<String>, _>("provider")?, row.try_get::<Option<String>, _>("provider_id")?) {
                    bytes += p.len() + id.len();
                    index.add(Key::Provider(p, id), item);
                }
            }
        }
        Ok(index)
    }
    fn find(&self, row: &Value, episode: bool) -> Hit {
        let parts = list(&row["Media"]).iter().flat_map(|m| list(&m["Part"]));
        let files = parts.filter_map(|part| {
            let key = Key::File(episode, filename(part["file"].as_str()?), number(&part["size"])?);
            self.keys.get(&key).copied()
        });
        if let Some(hit) = files.reduce(agree) { return hit; }
        if episode {
            let show = row["grandparentTitle"].as_str()?.trim().to_lowercase();
            if show.is_empty() { return None; }
            return *self.keys.get(&Key::Episode(show, number(&row["parentIndex"])?, number(&row["index"])?))?;
        }
        let guids = list(&row["Guid"]).iter().map(|g| &g["id"]).chain([&row["guid"]]);
        let providers = guids.filter_map(|g| {
            let (p, id) = g.as_str()?.split_once("://")?;
            if id.is_empty() || !matches!(p, "tmdb" | "imdb" | "tvdb") { return None; }
            self.keys.get(&Key::Provider(p.into(), id.into())).copied()
        });
        if let Some(hit) = providers.reduce(agree) { return hit; }
        let title = row["title"].as_str()?.trim().to_lowercase();
        if title.is_empty() { return None; }
        *self.keys.get(&Key::Movie(title, number(&row["year"])?))?
    }
}

struct Change { user: i64, item: Item, watched: bool, at: i64, position: f64, duration: f64, thumb: Option<bool> }
struct Plan { users: HashMap<i64, (User, i64)>, changes: HashMap<(i64, &'static str, i64), Change>, missing: usize, examples: Vec<String> }

async fn preview(app: &App, plex: &Plex, state: &Shared, paths: Vec<String>, people: &People) -> R<Plan> {
    let mut plan = Plan { users: HashMap::new(), changes: HashMap::new(), missing: 0, examples: Vec::new() };
    for &id in people.values() {
        let user: User = sqlx::query_as(&format!("SELECT {} FROM users u WHERE u.id = ?", auth::COLS)).bind(id).fetch_optional(&app.db).await?.ok_or_else(|| E::bad("Choose a person still on this server."))?;
        let created = sqlx::query_scalar("SELECT created FROM users WHERE id = ?").bind(id).fetch_one(&app.db).await?;
        plan.users.insert(id, (user, created));
    }
    let mut index = Index::load(app).await?;
    for path in paths {
        plex.pages(&path, state, |row| {
            let Some(kind @ ("movie" | "episode")) = row["type"].as_str() else { return };
            let hit = index.find(row, kind == "episode");
            // History often has only a ratingKey. Index even the owner's unwatched items.
            if let Some(key) = number(&row["ratingKey"]).filter(|&k| k > 0) {
                index.plex.entry(key).and_modify(|old| *old = agree(*old, hit)).or_insert(hit);
            }
            if let Some(&user) = people.get(&1) { plan.record(user, row, hit, false); }
        }).await?;
    }
    if people.keys().any(|&id| id != 1) {
        plex.pages("/status/sessions/history/all", state, |row| {
            let Some(account) = number(&row["accountID"]).filter(|&a| a != 1) else { return };
            let Some(&user) = people.get(&account) else { return };
            let kind = row["type"].as_str();
            if kind.is_some_and(|k| !matches!(k, "movie" | "episode")) { return; }
            let hit = number(&row["ratingKey"]).and_then(|key| index.plex.get(&key).copied())
                .unwrap_or_else(|| index.find(row, kind? == "episode")).filter(|x| kind.is_none_or(|k| k == x.kind));
            plan.record(user, row, hit, true);
        }).await?;
    }
    Ok(plan)
}

impl Plan {
    fn record(&mut self, user: i64, row: &Value, hit: Hit, history: bool) {
        // Library fields are personal to the token. A history entry is evidence only of a watch.
        let watched = history || number(&row["viewCount"]).is_some_and(|n| n > 0);
        let at = number(&row[if history { "viewedAt" } else { "lastViewedAt" }]).filter(|&t| t <= now()).unwrap_or_default();
        let duration = number(&row["duration"]).filter(|&d| d > 0).map(|d| d as f64 / 1000.0).unwrap_or_else(|| hit.map_or(0.0, |x| x.length));
        let offset = number(&row["viewOffset"]).unwrap_or_default() as f64 / 1000.0;
        let position = if !history && offset < duration && duration <= 7.0 * 86400.0 { offset } else { 0.0 };
        let thumb = if !history && row["type"] == "movie" {
            row["userRating"].as_f64().filter(|&v| (1.0..=4.0).contains(&v) || (6.0..=10.0).contains(&v)).map(|v| v >= 6.0)
        } else { None };
        if !watched && position == 0.0 && thumb.is_none() { return; }
        let u = &self.users[&user].0;
        let Some(item) = hit.filter(|x| u.may_open(x.library) && (u.admin || u.max_age.is_none_or(|a| x.age.is_some_and(|age| age <= a)))) else {
            self.missing += 1;
            if self.examples.len() < 100 {
                let name = if row["type"] == "episode" && let (Some(s), Some(e)) = (number(&row["parentIndex"]), number(&row["index"])) { format!("{} S{s} E{e} {}", label(&row["grandparentTitle"]), label(&row["title"])) }
                    else { label(&row["title"]) };
                self.examples.push(if name.is_empty() { "Unknown title".into() } else { name.chars().take(160).collect() });
            }
            return;
        };
        let key = (user, item.kind, item.id);
        let change = self.changes.entry(key).or_insert(Change { user, item, watched, at, position, duration, thumb });
        if at > change.at && (watched || position > 0.0) { change.at = at; change.position = position; change.duration = duration; }
        change.watched |= watched;
        change.thumb = change.thumb.or(thumb);
    }
    fn describe(&self, v: &mut View) {
        v.missing = self.missing; v.examples.clone_from(&self.examples); v.total = self.changes.len();
        for c in self.changes.values() {
            if c.watched { if c.item.kind == "movie" { v.movies += 1; } else { v.episodes += 1; } }
            if c.position > 0.0 { v.resumes += 1; }
            if c.thumb.is_some() { v.ratings += 1; }
        }
    }
    async fn save(self, app: &App, state: &Shared, cancel: &Notify) -> R<bool> {
        let mut changes = self.changes.into_values();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(1800);
        while changes.len() > 0 {
            // Stop between commits so the count always describes what is already on disk.
            tokio::select! {
                biased;
                _ = cancel.notified() => return Ok(false),
                _ = tokio::time::sleep_until(deadline) => return Err(E::bad("The import timed out. You can safely run it again.")),
                _ = tokio::task::yield_now() => (),
            }
            let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
            let mut changed = 0;
            let batch = changes.len().min(50);
            for c in changes.by_ref().take(batch) {
                // A scan or an account change since preview could have freed an id for reuse.
                let (u, created) = &self.users[&c.user];
                let f = c.item;
                let present: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM files f JOIN titles t ON t.id = f.title_id JOIN users u ON u.id = ?
                    WHERE u.created = ? AND u.name = ? AND u.libraries IS ? AND u.max_age IS ? AND u.admin = ? AND f.id = ? AND f.added = ? AND f.size = ?
                    AND t.library_id = ? AND t.age IS ? AND COALESCE(f.episode_id, f.title_id) = ? AND (f.episode_id IS NOT NULL) = ?)")
                    .bind(c.user).bind(created).bind(&u.name).bind(&u.libraries).bind(u.max_age).bind(u.admin).bind(f.file).bind(f.added).bind(f.size)
                    .bind(f.library).bind(f.age).bind(f.id).bind(f.kind == "episode").fetch_one(&mut *tx).await?;
                if !present { return Err(E::bad("A library or account changed. Preview again.")); }
                let mut wrote = false;
                if c.watched || c.position > 0.0 {
                    // As in catalog::set_watched, completion means position zero. A rewatch can also have a new position.
                    wrote = sqlx::query("INSERT INTO progress (user_id, kind, item_id, position, duration, watched, updated) VALUES (?,?,?,?,?,?,?)
                        ON CONFLICT DO UPDATE SET watched = MAX(watched, excluded.watched),
                        position = CASE WHEN excluded.updated > updated THEN excluded.position ELSE position END,
                        duration = CASE WHEN excluded.updated > updated THEN excluded.duration ELSE duration END,
                        updated = MAX(updated, excluded.updated) WHERE excluded.watched > watched OR excluded.updated > updated")
                        .bind(c.user).bind(f.kind).bind(f.id).bind(c.position).bind(c.duration).bind(c.watched).bind(c.at).execute(&mut *tx).await?.rows_affected() > 0;
                }
                if let Some(up) = c.thumb {
                    wrote |= sqlx::query("INSERT OR IGNORE INTO thumbs (user_id, title_id, up, at) VALUES (?,?,?,?)").bind(c.user).bind(f.id).bind(up).bind(c.at).execute(&mut *tx).await?.rows_affected() > 0;
                }
                if wrote { changed += 1; }
            }
            tx.commit().await?;
            let mut job = state.lock().unwrap();
            job.view.done += batch; job.view.changed += changed;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::{Body, to_bytes}, extract::Query, http::{HeaderMap, Request, StatusCode, Uri}, response::{IntoResponse, Redirect, Response}};
    use crate::app::{Config, sha};
    use tower::ServiceExt;

    const ADDRESS: &str = "http://127.0.0.1:18950";
    const SECRET: &str = "fake-Plex-secret";
    #[test]
    fn addresses() {
        for address in ["file:///etc", "ftp://server", "http://user@host", "https://:secret@server", "http://server/?token=bad", "http://server/#fragment", "http://@host"] {
            assert!(Plex::new(address, SECRET).is_err());
        }
        assert!(Plex::new("http://192.168.0.2:32400/", SECRET).is_ok());
        assert!(Plex::new("https://[::1]:32400", SECRET).is_ok());
        assert!(Plex::new(ADDRESS, "evil\r\nHost: elsewhere").is_err());
    }

    async fn fake(uri: Uri, h: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
        assert_eq!(h["x-plex-token"], SECRET);
        assert!(!uri.to_string().contains(SECRET));
        let value = match uri.path() {
            "/redirect" => return Redirect::temporary("/accounts").into_response(),
            "/error" => return (StatusCode::FORBIDDEN, SECRET).into_response(),
            "/echo" => json!({"Account":[{"name":SECRET}]}),
            "/huge" => return "x".repeat((4 << 20) + 1).into_response(),
            "/accounts" => json!({"Account":[{"id":0},{"id":"1","name":"Boss"},{"id":8,"name":"Ann"},{"id":"bad"},{"id":9,"name":"Nobody"}]}),
            "/library/sections" => json!({"Directory":[{"key":"1","title":"Films","type":"movie"},{"key":2,"title":"TV","type":"show"},{"key":"//bad","type":"movie"},{"key":4,"type":"artist"}]}),
            "/library/sections/1/all" => {
                assert_eq!(q["type"], "1"); assert_eq!(q["includeGuids"], "1"); assert_eq!(q["X-Plex-Container-Size"], PAGE.to_string());
                match q["X-Plex-Container-Start"].as_str() {
                    "0" => json!({"totalSize":8,"offset":0,"Metadata":[
                        {"type":"movie","ratingKey":"11","Media":[{"Part":[{"file":"D:\\videos\\first.mkv","size":"900"}]}],"title":"Second","year":2000,"viewCount":1,"lastViewedAt":15,"userRating":8},
                        {"type":"movie","ratingKey":"12","Guid":[{"id":"tmdb://603"}],"viewCount":1,"lastViewedAt":20,"viewOffset":30000,"duration":100000,"userRating":2},
                        {"type":"movie","ratingKey":"13","title":"THIRD","year":"2001","viewOffset":55500,"duration":120000,"lastViewedAt":60}
                    ]}),
                    "3" => json!({"totalSize":8,"offset":3,"Metadata":[
                        {"type":"movie","title":"Twin","year":2002,"viewCount":1},
                        {"type":"movie","title":"Third","year":2001,"Media":[{"Part":[{"file":"twin.mkv","size":900}]}],"viewCount":1},
                        {"type":"movie","title":"<img onerror=bad>\u{202e}\n","viewCount":1,"year":{}},
                        {"type":"movie","ratingKey":"14","title":"Fourth","year":2002,"viewCount":0},
                        {"type":"movie","viewCount":-1,"viewOffset":"bad","Guid":[null],"title":[]}
                    ]}),
                    _ => panic!("wrong page"),
                }
            }
            "/library/sections/2/all" => {
                assert_eq!(q["type"], "4");
                json!({"Metadata":[{"type":"episode","grandparentTitle":"Show","parentIndex":1,"index":2,"viewCount":1,"lastViewedAt":90}]})
            }
            "/status/sessions/history/all" => json!({"Metadata":[
                {"type":"movie","accountID":"8","ratingKey":"14","viewedAt":101,"viewOffset":55500,"duration":120000,"userRating":8},
                {"type":"movie","accountID":8,"ratingKey":"14","viewedAt":90},
                {"type":"movie","accountID":1,"ratingKey":"14","viewedAt":100},
                {"type":"movie","accountID":9,"ratingKey":"11","viewedAt":105},
                {"type":"movie","ratingKey":"11","viewedAt":120}
            ]}),
            _ => return StatusCode::NOT_FOUND.into_response(),
        };
        Json(json!({"MediaContainer":value})).into_response()
    }

    struct Lab { app: Arc<App>, web: Router, server: tokio::task::JoinHandle<()> }
    impl Drop for Lab {
        fn drop(&mut self) { self.server.abort(); let _ = std::fs::remove_dir_all(&self.app.cfg.data); }
    }
    impl Lab {
        async fn new() -> Self {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:18950").await.unwrap();
            let server = tokio::spawn(async move { axum::serve(listener, Router::new().fallback(fake)).await.unwrap(); });
            let data = std::env::temp_dir().join(random_id(20));
            let app = App::new(Config { data, port: 18951, tls_port: 18952, ffmpeg: "ffmpeg".into(), ffprobe: "ffprobe".into(), comskip: String::new() }).await.unwrap();
            sqlx::raw_sql("INSERT INTO users(id,name,hash,admin,created) VALUES (1,'Boss','',1,0),(2,'Ann','',0,0);
                INSERT INTO libraries(id,name,kind,paths,created) VALUES (1,'Videos','mixed','[]',0);
                INSERT INTO titles(id,library_id,key,title,sort,year,kind,provider,provider_id,added) VALUES
                (1,1,'1','First','',1999,'movie',NULL,NULL,0),(2,1,'2','Second','',2000,'movie','tmdb','603',0),
                (3,1,'3','Third','',2001,'movie',NULL,NULL,0),(4,1,'4','Fourth','',2002,'movie',NULL,NULL,0),
                (5,1,'5','Twin','',2002,'movie',NULL,NULL,0),(6,1,'6','Twin','',2002,'movie',NULL,NULL,0),(7,1,'7','Show','',2003,'show',NULL,NULL,0);
                INSERT INTO episodes(id,title_id,season,number,added) VALUES (11,7,1,2,0),(12,7,1,3,0);
                INSERT INTO files(library_id,path,title_id,episode_id,size,mtime,duration,probe,added)
                    SELECT 1,'/' || t.id || '/' || lower(t.title) || COALESCE(e.number,'') || '.mkv',t.id,e.id,900,0,120,'{}',0 FROM titles t LEFT JOIN episodes e ON t.id = e.title_id;
                INSERT INTO progress VALUES (1,'movie',2,70,120,0,50),(1,'movie',3,0,120,1,10);
                INSERT INTO thumbs VALUES (1,1,0,5);").execute(&app.db).await.unwrap();
            for (id, token) in [(1, "boss"), (2, "ann")] {
                sqlx::query("INSERT INTO sessions(token,user_id,device,platform,ip,created,seen) VALUES (?,?,'','web','',0,?)").bind(sha(token)).bind(id).bind(now()).execute(&app.db).await.unwrap();
            }
            Self { web: crate::router(app.clone()), app, server }
        }
        async fn ask(&self, who: &str, body: Value, code: u16) -> Value {
            let r = Request::builder().uri("/api/plex").method(if body.is_null() { "GET" } else { "POST" }).header("authorization", format!("Bearer {who}"))
                .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap();
            let res = self.web.clone().oneshot(r).await.unwrap();
            let status = res.status();
            let bytes = to_bytes(res.into_body(), 1 << 20).await.unwrap();
            assert!(!String::from_utf8_lossy(&bytes).contains(SECRET));
            let v: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(status.as_u16(), code, "{v}"); v
        }
        async fn wait(&self, stage: &str) -> Value {
            tokio::time::timeout(Duration::from_secs(10), async { loop {
                let v = self.ask("boss", Value::Null, 200).await;
                assert_ne!(v["stage"], "failed", "{v}");
                if v["stage"] == stage { return v; }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }}).await.unwrap()
        }
    }

    #[tokio::test]
    async fn import() {
        let logs = Arc::new(Mutex::new(Vec::new()));
        struct Capture(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Capture {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.0.lock().unwrap().extend(b); Ok(b.len()) }
            fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        }
        let sink = logs.clone();
        let subscriber = tracing_subscriber::fmt().with_writer(move || Capture(sink.clone())).finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let lab = Lab::new().await;
        let plex = Plex::new(ADDRESS, SECRET).unwrap();
        for path in ["/redirect", "/error", "/echo", "/huge"] { assert!(!plex.get(path).await.unwrap_err().1.contains(SECRET)); }
        let look = |id: &Value| json!({"action":"look","id":id,"address":ADDRESS,"token":SECRET});
        let mut id = json!("");
        lab.ask("ann", Value::Null, 403).await;
        lab.ask("ann", look(&id), 403).await;
        for pass in 0..3 {
            id = lab.ask("boss", look(&id), 200).await["id"].clone();
            lab.ask("boss", look(&id), 400).await;
            let choice = lab.wait("choose").await;
            assert_eq!(list(&choice["libraries"]).len(), 2);
            assert_eq!(list(&choice["accounts"]).len(), 3);
            if pass == 0 {
                lab.ask("boss", json!({"id":id,"action":"preview","people":{"8":2}}), 200).await;
                let other = lab.wait("preview").await;
                assert_eq!(other["total"], 1);
                assert_eq!(other["resumes"], 0);
                assert_eq!(other["ratings"], 0);
                lab.ask("boss", json!({"id":id,"action":"cancel"}), 200).await;
                lab.wait("cancelled").await;
                lab.ask("boss", json!({"id":id,"action":"import"}), 400).await;
                continue;
            }
            lab.ask("boss", json!({"id":id,"action":"preview","people":{"1":1,"8":2}}), 200).await;
            let preview = lab.wait("preview").await;
            for (field, n) in [("checked",14),("movies",3),("episodes",1),("resumes",2),("ratings",2),("missing",3),("total",5)] { assert_eq!(preview[field], n, "{preview}"); }
            assert_eq!(preview["examples"][2], "<img onerror=bad>");
            if pass == 1 { assert_eq!(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM progress").fetch_one(&lab.app.db).await.unwrap(), 2); }
            lab.ask("boss", json!({"id":id,"action":"import"}), 200).await;
            let done = lab.wait("done").await;
            assert_eq!(done["changed"], if pass == 1 { 5 } else { 0 });
            let rows: Vec<(i64,i64,bool,f64,i64)> = sqlx::query_as("SELECT user_id,item_id,watched,position,updated FROM progress ORDER BY user_id,item_id").fetch_all(&lab.app.db).await.unwrap();
            assert_eq!(rows, vec![(1,1,true,0.0,15),(1,2,true,70.0,50),(1,3,true,55.5,60),(1,11,true,0.0,90),(2,4,true,0.0,101)]);
            let thumbs: Vec<(i64,i64,bool)> = sqlx::query_as("SELECT user_id,title_id,up FROM thumbs ORDER BY title_id").fetch_all(&lab.app.db).await.unwrap();
            assert_eq!(thumbs, vec![(1,1,false),(1,2,false)]);
            let boss = sqlx::query_as(&format!("SELECT {} FROM users u WHERE id = 1", auth::COLS)).fetch_one(&lab.app.db).await.unwrap();
            let home = crate::catalog::home(State(lab.app.clone()), boss).await.unwrap();
            assert_eq!(home["continue"][0]["episode"]["id"], 12);
        }
        assert!(!String::from_utf8_lossy(&logs.lock().unwrap()).contains(SECRET));
    }
}
