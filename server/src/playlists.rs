//! Playlists: films and episodes somebody put in order, and what comes next while one plays. Shuffling a show works the same way.
use axum::{Json, extract::{Path, Query, State}};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::{app::{App, E, R, S, now}, auth::User, catalog};

/// More than this is a library, not a list.
const MOST: i64 = 2000;

#[derive(FromRow)]
pub struct List { pub id: i64, pub user_id: i64, pub name: String, shared: bool, updated: i64, who: String }
pub const LISTS: &str = "SELECT l.id, l.user_id, l.name, l.shared, l.updated, u.name AS who FROM playlists l JOIN users u ON u.id = l.user_id";
impl List { pub fn json(&self, u: &User) -> Value { json!({ "id": self.id, "name": self.name, "shared": self.shared, "updated": self.updated, "mine": self.user_id == u.id, "by": self.who }) } }

#[derive(FromRow)]
struct Item { entry: i64, kind: String, item_id: i64, title_id: i64, title: String, year: Option<i64>, poster: Option<String>, backdrop: Option<String>, runtime: Option<i64>, season: Option<i64>, number: Option<i64>, name: Option<String>, still: Option<String>, file: Option<i64>, length: Option<f64>, position: Option<f64>, watched: Option<bool> }
impl Item {
    fn mins(&self) -> i64 { self.runtime.filter(|r| *r > 0).unwrap_or((self.length.unwrap_or(0.0) / 60.0).round() as i64) }
    fn json(&self) -> Value {
        let len = self.length.unwrap_or(0.0);
        json!({ "entry": self.entry, "kind": self.kind, "id": self.item_id, "titleId": self.title_id, "title": self.title, "year": self.year, "poster": self.poster, "backdrop": self.backdrop, "season": self.season, "number": self.number,
            "name": if self.kind == "movie" { self.title.clone() } else { crate::parse::called(self.name.as_deref().unwrap_or(""), self.season.unwrap_or(0), self.number.unwrap_or(0)) },
            "still": self.still.clone().or_else(|| if self.kind == "movie" { self.backdrop.clone() } else { self.file.map(|f| format!("frame:{f}")) }), "runtime": self.mins(), "watched": self.watched.unwrap_or(false),
            "progress": self.position.filter(|p| *p > 0.0 && len > 0.0).map(|p| (p / len).min(1.0)) })
    }
}
const COLS: &str = "t.id AS title_id, t.title, t.year, t.poster, t.backdrop, COALESCE(e.runtime, t.runtime) AS runtime, e.season, e.number, e.name, e.still, p.position, p.watched";

/// The films and episodes behind a queue that this person may see: `p12` is a playlist, `t34` a whole show.
async fn items(app: &App, u: &User, queue: &str) -> R<Vec<Item>> {
    let id = |s: &str| s.parse::<i64>().map_err(|_| E::not_found());
    let sql = if let Some(l) = queue.strip_prefix('p') {
        let l = id(l)?; list_of(app, u, l).await?;
        format!("SELECT i.id AS entry, i.kind, i.item_id, {COLS}, COALESCE((SELECT id FROM files WHERE episode_id = e.id LIMIT 1), (SELECT id FROM files WHERE i.kind = 'movie' AND title_id = t.id LIMIT 1)) AS file,
            COALESCE((SELECT duration FROM files WHERE episode_id = e.id LIMIT 1), (SELECT duration FROM files WHERE i.kind = 'movie' AND title_id = t.id LIMIT 1)) AS length
            FROM playlist_items i LEFT JOIN episodes e ON i.kind = 'episode' AND e.id = i.item_id JOIN titles t ON t.id = CASE i.kind WHEN 'movie' THEN i.item_id ELSE e.title_id END
            LEFT JOIN progress p ON p.user_id = {} AND p.kind = i.kind AND p.item_id = i.item_id WHERE i.playlist_id = {l} AND {} ORDER BY i.ord, i.id", u.id, u.sees())
    } else {
        let t = id(queue.strip_prefix('t').ok_or_else(E::not_found)?)?;
        format!("SELECT e.id AS entry, 'episode' AS kind, e.id AS item_id, {COLS}, (SELECT id FROM files WHERE episode_id = e.id LIMIT 1) AS file, (SELECT duration FROM files WHERE episode_id = e.id LIMIT 1) AS length
            FROM episodes e JOIN titles t ON t.id = e.title_id LEFT JOIN progress p ON p.user_id = {} AND p.kind = 'episode' AND p.item_id = e.id WHERE t.id = {t} AND e.season > 0 AND {} ORDER BY e.season, e.number", u.id, u.sees())
    };
    Ok(sqlx::query_as(&sql).fetch_all(&app.db).await?)
}
/// The same number always gives the same order, so nothing has to be remembered between two episodes.
fn shuffled(seed: i64, kind: &str, id: i64) -> u64 {
    let mut x = (seed as u64) ^ (id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ if kind == "movie" { 0x55 } else { 0 };
    for m in [0xBF58_476D_1CE4_E5B9u64, 0x94D0_49BB_1331_11EB] { x = (x ^ (x >> 30)).wrapping_mul(m); }
    x ^ (x >> 31)
}
/// What plays after `at` in a queue, or first when there is no `at`. A `seed` other than 0 shuffles.
pub async fn after(app: &App, u: &User, queue: &str, seed: i64, at: Option<(&str, i64)>) -> R<Option<Value>> {
    let mut all = items(app, u, queue).await?;
    if seed != 0 { all.sort_by_key(|i| shuffled(seed, &i.kind, i.item_id)); }
    let from = match at { Some((k, id)) => match all.iter().position(|i| i.kind == k && i.item_id == id) { Some(n) => n + 1, None => return Ok(None) }, None => 0 };
    Ok(all.get(from).map(Item::json))
}
#[derive(Deserialize)]
pub struct Start { queue: String, #[serde(default)] seed: i64 }
pub async fn first(State(app): S, u: User, Query(q): Query<Start>) -> R<Json<Value>> { Ok(Json(after(&app, &u, &q.queue, q.seed, None).await?.ok_or_else(|| E::bad("There is nothing in it to play."))?)) }

pub async fn list_of(app: &App, u: &User, id: i64) -> R<List> {
    sqlx::query_as(&format!("{LISTS} WHERE l.id = ? AND (l.user_id = ? OR l.shared)")).bind(id).bind(u.id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)
}
pub async fn mine(app: &App, u: &User, id: i64) -> R<List> { let l = list_of(app, u, id).await?; if l.user_id == u.id { Ok(l) } else { Err(E::denied(format!("Only {} can change this playlist.", l.who))) } }

#[derive(Deserialize)]
pub struct Holds { #[serde(default)] kind: String, #[serde(default)] id: i64 }
/// Your own first, then those of others here. With a film or an episode, says which of yours have it.
pub async fn list(State(app): S, u: User, Query(q): Query<Holds>) -> R<Json<Value>> {
    let all: Vec<List> = sqlx::query_as(&format!("{LISTS} WHERE l.music = 0 AND (l.user_id = ?1 OR l.shared) ORDER BY l.user_id != ?1, l.updated DESC")).bind(u.id).fetch_all(&app.db).await?;
    // Only what the list of lists shows. Reading everything about thousands of films and episodes would take most of a second.
    let rows: Vec<(i64, String, i64, Option<String>, i64)> = sqlx::query_as(&format!("SELECT i.playlist_id, i.kind, i.item_id, t.poster, CASE WHEN COALESCE(e.runtime, t.runtime, 0) > 0 THEN COALESCE(e.runtime, t.runtime)
            ELSE CAST(ROUND(COALESCE((SELECT duration FROM files WHERE i.kind = 'episode' AND episode_id = e.id LIMIT 1), (SELECT duration FROM files WHERE i.kind = 'movie' AND title_id = t.id LIMIT 1), 0) / 60.0) AS INTEGER) END
        FROM playlist_items i LEFT JOIN episodes e ON i.kind = 'episode' AND e.id = i.item_id JOIN titles t ON t.id = CASE i.kind WHEN 'movie' THEN i.item_id ELSE e.title_id END
        WHERE i.playlist_id IN (SELECT id FROM playlists l WHERE l.music = 0 AND (l.user_id = {} OR l.shared)) AND {} ORDER BY i.playlist_id, i.ord, i.id", u.id, u.sees())).fetch_all(&app.db).await?;
    let mut by: std::collections::HashMap<i64, Vec<_>> = Default::default(); for r in rows { by.entry(r.0).or_default().push(r); }
    let mut out = vec![];
    for l in all {
        let items = by.remove(&l.id).unwrap_or_default();
        // A list of which this person may see nothing is not worth a place.
        if items.is_empty() && l.user_id != u.id { continue; }
        let mut art: Vec<&String> = vec![]; for i in &items { if let Some(p) = &i.3 && !art.contains(&p) { art.push(p); } if art.len() == 4 { break; } }
        let mut v = l.json(&u); v["count"] = json!(items.len()); v["minutes"] = json!(items.iter().map(|i| i.4).sum::<i64>()); v["art"] = json!(art);
        v["holds"] = json!(items.iter().any(|i| i.1 == q.kind && i.2 == q.id)); out.push(v);
    }
    Ok(Json(json!(out)))
}
pub async fn one(State(app): S, u: User, Path(id): Path<i64>) -> R<Json<Value>> {
    let l = list_of(&app, &u, id).await?; let items = items(&app, &u, &format!("p{id}")).await?; let mut v = l.json(&u);
    v["count"] = json!(items.len()); v["minutes"] = json!(items.iter().map(Item::mins).sum::<i64>());
    // Where to go on: the one in progress, else the first that is not watched, else the start.
    v["next"] = json!(items.iter().find(|i| i.position.unwrap_or(0.0) > 0.0).or(items.iter().find(|i| i.watched != Some(true))).or(items.first()).map(Item::json));
    v["items"] = json!(items.iter().map(Item::json).collect::<Vec<_>>());
    Ok(Json(v))
}
fn named(n: &str) -> R<String> { let n: String = n.trim().chars().take(80).collect(); if n.is_empty() { Err(E::bad("Give the playlist a name.")) } else { Ok(n) } }
#[derive(Deserialize)]
pub struct New { name: String, #[serde(default)] shared: bool, /// For songs instead of videos
    #[serde(default)] music: bool }
pub async fn create(State(app): S, u: User, Json(b): Json<New>) -> R<Json<Value>> {
    let have: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM playlists WHERE user_id = ?").bind(u.id).fetch_one(&app.db).await?;
    if have >= 200 { return Err(E::bad("Two hundred playlists is the most. Delete one first.")); }
    let id = sqlx::query("INSERT INTO playlists (user_id, name, shared, created, updated, music) VALUES (?1,?2,?3,?4,?4,?5)").bind(u.id).bind(named(&b.name)?).bind(b.shared).bind(now()).bind(b.music).execute(&app.db).await?.last_insert_rowid();
    Ok(Json(json!({ "id": id })))
}
#[derive(Deserialize)]
pub struct Edit { name: Option<String>, shared: Option<bool> }
pub async fn edit(State(app): S, u: User, Path(id): Path<i64>, Json(b): Json<Edit>) -> R<Json<Value>> {
    mine(&app, &u, id).await?;
    if let Some(n) = b.name { sqlx::query("UPDATE playlists SET name = ? WHERE id = ?").bind(named(&n)?).bind(id).execute(&app.db).await?; }
    if let Some(s) = b.shared { sqlx::query("UPDATE playlists SET shared = ? WHERE id = ?").bind(s).bind(id).execute(&app.db).await?; }
    Ok(Json(json!({})))
}
pub async fn remove(State(app): S, u: User, Path(id): Path<i64>) -> R<Json<Value>> {
    mine(&app, &u, id).await?; sqlx::query("DELETE FROM playlists WHERE id = ?").bind(id).execute(&app.db).await?;
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Add { kind: String, id: i64, season: Option<i64> }
/// A film, an episode, a season or a whole show. What is in the list already stays where it is.
pub async fn add(State(app): S, u: User, Path(id): Path<i64>, Json(b): Json<Add>) -> R<Json<Value>> {
    mine(&app, &u, id).await?;
    if sqlx::query_scalar::<_, bool>("SELECT music FROM playlists WHERE id = ?").bind(id).fetch_one(&app.db).await? { return Err(E::bad("That playlist is for music.")); }
    let title = match b.kind.as_str() { "movie" | "show" => b.id, "episode" => sqlx::query_scalar("SELECT title_id FROM episodes WHERE id = ?").bind(b.id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?, _ => return Err(E::bad("Unknown item.")) };
    catalog::fetch(&app, &u, &format!("AND t.id = {title} AND t.kind = '{}'", if b.kind == "movie" { "movie" } else { "show" })).await?.first().ok_or_else(E::not_found)?;
    let (kind, ids): (&str, Vec<i64>) = match b.kind.as_str() {
        "movie" => ("movie", vec![b.id]), "episode" => ("episode", vec![b.id]),
        _ => ("episode", sqlx::query_scalar("SELECT id FROM episodes WHERE title_id = ?1 AND (season = ?2 OR (?2 IS NULL AND season > 0)) ORDER BY season, number").bind(b.id).bind(b.season).fetch_all(&app.db).await?),
    };
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?; let mut added = 0;
    let (mut ord, count): (i64, i64) = sqlx::query_as("SELECT COALESCE(MAX(ord), 0), COUNT(*) FROM playlist_items WHERE playlist_id = ?").bind(id).fetch_one(&mut *tx).await?;
    if count + ids.len() as i64 > MOST { return Err(E::bad(format!("A playlist holds up to {MOST} films and episodes."))); }
    for i in ids { ord += 1; added += sqlx::query("INSERT OR IGNORE INTO playlist_items (playlist_id, ord, kind, item_id) VALUES (?,?,?,?)").bind(id).bind(ord).bind(kind).bind(i).execute(&mut *tx).await?.rows_affected(); }
    sqlx::query("UPDATE playlists SET updated = ? WHERE id = ?").bind(now()).bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(json!({ "added": added })))
}
pub async fn take(State(app): S, u: User, Path((id, item)): Path<(i64, i64)>) -> R<Json<Value>> {
    mine(&app, &u, id).await?; sqlx::query("DELETE FROM playlist_items WHERE playlist_id = ? AND id = ?").bind(id).bind(item).execute(&app.db).await?;
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Order { ids: Vec<i64> }
pub async fn order(State(app): S, u: User, Path(id): Path<i64>, Json(b): Json<Order>) -> R<Json<Value>> {
    mine(&app, &u, id).await?; let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    for (n, i) in b.ids.iter().enumerate().take(5000) { sqlx::query("UPDATE playlist_items SET ord = ? WHERE playlist_id = ? AND id = ?").bind(n as i64 + 1).bind(id).bind(i).execute(&mut *tx).await?; }
    tx.commit().await?; Ok(Json(json!({})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn shuffles() {
        let order = |seed: i64| { let mut v: Vec<i64> = (1..=60).collect(); v.sort_by_key(|i| shuffled(seed, "episode", *i)); v };
        assert_eq!(order(7), order(7)); assert_ne!(order(7), order(8)); assert_ne!(order(7), (1..=60).collect::<Vec<_>>());
        // Neighbors should not stay together, or a shuffled show still tells its story in order.
        assert!(order(3).windows(2).filter(|w| w[1] == w[0] + 1).count() < 8);
    }
}
