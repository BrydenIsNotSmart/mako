//! Reminders: a word on somebody's TVs when a programme they asked about begins. Browsers and phones look at the same list and speak up themselves.
use std::{sync::Arc, time::Duration};

use axum::{Json, extract::{Path, State}};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::{app::{App, E, R, S, now}, auth::User};

/// How many seconds before it begins people are told.
const EARLY: i64 = 60;

#[derive(FromRow)]
struct Reminder { id: i64, user_id: i64, channel_id: String, start: i64, stop: i64, title: String, sub: String, name: String, num: i64, logo: bool }
const ALL: &str = "SELECT r.id, r.user_id, r.channel_id, r.start, r.stop, r.title, r.sub, c.name, c.num, c.logo != '' AS logo FROM reminders r JOIN channels c ON c.id = r.channel_id";

pub async fn list(State(app): S, u: User) -> R<Json<Value>> {
    if u.live().is_err() { return Ok(Json(json!([]))); }
    let all: Vec<Reminder> = sqlx::query_as(&format!("{ALL} WHERE r.user_id = ? AND r.stop > ? ORDER BY r.start")).bind(u.id).bind(now()).fetch_all(&app.db).await?;
    Ok(Json(json!(all.iter().map(|r| json!({ "id": r.id, "channelId": r.channel_id, "channel": r.name, "num": r.num, "logo": r.logo, "start": r.start, "stop": r.stop, "title": r.title, "sub": r.sub })).collect::<Vec<_>>())))
}
#[derive(Deserialize)]
pub struct Ask { channel: String, on: bool }
/// Turns a reminder for a programme on or off.
pub async fn set(State(app): S, u: User, Path(id): Path<i64>, Json(b): Json<Ask>) -> R<Json<Value>> {
    u.live()?;
    let (start, stop, title, sub): (i64, i64, String, String) = sqlx::query_as("SELECT p.start, p.stop, p.title, p.sub FROM programmes p JOIN channels c ON c.guide = p.ch WHERE p.id = ? AND c.id = ?").bind(id).bind(&b.channel).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    if !b.on { sqlx::query("DELETE FROM reminders WHERE user_id = ? AND channel_id = ? AND start = ?").bind(u.id).bind(&b.channel).bind(start).execute(&app.db).await?; return Ok(Json(json!({ "on": false }))); }
    if start <= now() { return Err(E::bad("That is on already.")); }
    sqlx::query("INSERT OR IGNORE INTO reminders (user_id, channel_id, start, stop, title, sub) VALUES (?,?,?,?,?,?)").bind(u.id).bind(&b.channel).bind(start).bind(stop).bind(title).bind(sub).execute(&app.db).await?;
    Ok(Json(json!({ "on": true })))
}
pub async fn drop_one(State(app): S, u: User, Path(id): Path<i64>) -> R<Json<Value>> {
    sqlx::query("DELETE FROM reminders WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&app.db).await?; Ok(Json(json!({})))
}

pub async fn run(app: Arc<App>) {
    loop {
        tokio::time::sleep(Duration::from_secs(15)).await;
        if let Err(e) = tick(&app).await { tracing::warn!("reminders: {}", e.1); }
    }
}
async fn tick(app: &App) -> R<()> {
    let t = now();
    sqlx::query("DELETE FROM reminders WHERE stop < ?").bind(t).execute(&app.db).await?;
    follow(&app.db).await?;
    let due: Vec<Reminder> = sqlx::query_as(&format!("{ALL} WHERE r.told = 0 AND r.start <= ?")).bind(t + EARLY).fetch_all(&app.db).await?;
    for r in due {
        sqlx::query("UPDATE reminders SET told = 1 WHERE id = ?").bind(r.id).execute(&app.db).await?;
        let say = words(&r, t);
        for s in sqlx::query_scalar::<_, i64>("SELECT id FROM sessions WHERE user_id = ? AND platform = 'tv'").bind(r.user_id).fetch_all(&app.db).await? { app.controls.say(s, &say); }
    }
    Ok(())
}
/// Programmes move when a game runs long: a reminder goes along with the one it was for.
async fn follow(db: &sqlx::SqlitePool) -> sqlx::Result<()> {
    let moved: Vec<(i64, i64, i64, i64)> = sqlx::query_as("SELECT r.id, r.start, p.start, p.stop FROM reminders r JOIN channels c ON c.id = r.channel_id JOIN programmes p ON p.ch = c.guide AND p.title = r.title AND p.sub = r.sub AND p.start BETWEEN r.start - 14399 AND r.start + 14399
        WHERE r.told = 0 ORDER BY r.id, ABS(p.start - r.start)").fetch_all(db).await?;
    let mut last = 0;
    // The nearest one comes first. Mostly that is the same moment, and nothing moved.
    for (id, was, start, stop) in moved { if id == last { continue; } last = id; if start != was { sqlx::query("UPDATE OR IGNORE reminders SET start = ?, stop = ? WHERE id = ?").bind(start).bind(stop).bind(id).execute(db).await?; } }
    Ok(())
}
fn words(r: &Reminder, t: i64) -> String { format!("{} {} on {}, channel {}.", r.title, if r.start > t + 20 { "is about to begin" } else { "has begun" }, r.name, r.num) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn says_what_begins_where() {
        let r = Reminder { id: 1, user_id: 1, channel_id: "a".into(), start: 1000, stop: 2000, title: "Jeopardy!".into(), sub: String::new(), name: "ABC".into(), num: 7, logo: false };
        assert_eq!(words(&r, 940), "Jeopardy! is about to begin on ABC, channel 7."); assert_eq!(words(&r, 1010), "Jeopardy! has begun on ABC, channel 7.");
    }
    #[tokio::test]
    async fn goes_along_with_a_programme_that_moves() {
        let db = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE channels (id TEXT, guide INTEGER); CREATE TABLE programmes (ch INTEGER, start INTEGER, stop INTEGER, title TEXT, sub TEXT);
            CREATE TABLE reminders (id INTEGER PRIMARY KEY, user_id INTEGER, channel_id TEXT, start INTEGER, stop INTEGER, title TEXT, sub TEXT, told INTEGER DEFAULT 0, UNIQUE (user_id, channel_id, start));
            INSERT INTO channels VALUES ('a', 1); INSERT INTO programmes VALUES (1, 51800, 55400, 'News', ''), (1, 90000, 93600, 'News', ''), (1, 60000, 63600, 'Quiz', '');
            INSERT INTO reminders (user_id, channel_id, start, stop, title, sub) VALUES (1, 'a', 50000, 53600, 'News', ''), (1, 'a', 60000, 63600, 'Quiz', ''), (1, 'a', 70000, 73600, 'Gone', '');").execute(&db).await.unwrap();
        follow(&db).await.unwrap();
        let now: Vec<(i64, i64)> = sqlx::query_as("SELECT start, stop FROM reminders ORDER BY id").fetch_all(&db).await.unwrap();
        assert_eq!(now, [(51800, 55400), (60000, 63600), (70000, 73600)]);
    }
}
