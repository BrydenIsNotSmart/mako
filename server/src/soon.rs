//! What is coming: the next episode of the shows that are here, new films in collections, and when a title is on Live TV.
use std::{collections::{HashMap, HashSet}, sync::Arc, time::Duration};

use axum::{Json, extract::State};
use chrono::{Local, NaiveDate};
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::{app::{App, R, S, now}, auth::User, catalog, meta};

/// The episode after the ones that are out, as far as it is known. `date` is a day, like 2027-01-05.
#[derive(FromRow, Clone)]
struct Coming { title_id: i64, date: String, season: i64, number: i64, name: String, still: Option<String>, network: String }
const COLS: &str = "n.title_id, n.date, n.season, n.number, n.name, n.still, n.network";

fn today() -> NaiveDate { Local::now().date_naive() }
fn day(s: &str) -> Option<NaiveDate> { NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok() }
/// "Tomorrow", "Friday", "January 9" or "March 2028", the way people say it.
fn when(d: NaiveDate, today: NaiveDate) -> String {
    match (d - today).num_days() { 0 => "Today".into(), 1 => "Tomorrow".into(), 2..=6 => d.format("%A").to_string(), 7..=300 => d.format("%B %-d").to_string(), _ => d.format("%B %-d, %Y").to_string() }
}
impl Coming {
    fn json(&self) -> Value {
        json!({ "date": self.date, "when": day(&self.date).map(|d| when(d, today())), "season": self.season, "number": self.number, "name": crate::parse::called(&self.name, self.season, self.number), "still": self.still, "network": self.network })
    }
    /// The first episode of a season says so; that is what people wait for.
    fn note(&self) -> String {
        let at = day(&self.date).map(|d| when(d, today())).unwrap_or_default();
        if self.number == 1 { if self.season == 1 { format!("{at} · New show") } else { format!("{at} · Season {} starts", self.season) } } else { format!("{at} · S{} E{}", self.season, self.number) }
    }
}

/* ---------- Finding out ---------- */

pub async fn run(app: Arc<App>) {
    tokio::time::sleep(Duration::from_secs(120)).await;
    loop {
        if let Err(e) = refresh(&app).await { tracing::warn!("coming episodes: {e:#}"); }
        tokio::time::sleep(Duration::from_secs(1800)).await;
    }
}
/// Asks again soon when an episode was due, now and then for shows that go on, and hardly ever for those that ended.
async fn refresh(app: &App) -> anyhow::Result<()> {
    let (t, d) = (now(), today()); let keyed = !app.tmdb_key().is_empty();
    let todo: Vec<(i64, String, String)> = sqlx::query_as("SELECT t.id, t.provider, t.provider_id FROM titles t LEFT JOIN coming n ON n.title_id = t.id AND n.source = t.provider || ':' || t.provider_id
        WHERE t.kind = 'show' AND t.provider IN ('tmdb', 'tvmaze') AND t.provider_id IS NOT NULL AND (t.provider = 'tvmaze' OR ?1)
        AND (n.checked IS NULL OR n.checked < ?2 - CASE WHEN n.date <= ?3 THEN 43200 WHEN n.ended THEN 2592000 ELSE 259200 END) ORDER BY n.checked IS NOT NULL, n.checked LIMIT 300")
        .bind(keyed).bind(t).bind(d.to_string()).fetch_all(&app.db).await?;
    // The same show in two libraries is asked about once.
    let mut known: HashMap<String, Option<(Value, bool, String)>> = HashMap::new();
    for (id, provider, pid) in todo {
        if !pid.chars().all(|c| c.is_ascii_digit()) { continue; }
        let source = format!("{provider}:{pid}");
        if !known.contains_key(&source) {
            let got = match ask(app, &provider, &pid).await { Ok(v) => Some(v), Err(e) if e.to_string() == "not found" => None, Err(e) => return Err(e) };
            known.insert(source.clone(), got);
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        let (next, ended, network) = known[&source].clone().unwrap_or((Value::Null, true, String::new()));
        sqlx::query("INSERT INTO coming (title_id, source, date, season, number, name, still, network, ended, checked) VALUES (?,?,?,?,?,?,?,?,?,?) ON CONFLICT DO UPDATE SET source = excluded.source, date = excluded.date, season = excluded.season, number = excluded.number, name = excluded.name, still = excluded.still, network = excluded.network, ended = excluded.ended, checked = excluded.checked")
            .bind(id).bind(&source).bind(next["date"].as_str()).bind(next["season"].as_i64().unwrap_or(0)).bind(next["number"].as_i64().unwrap_or(0)).bind(next["name"].as_str().unwrap_or_default()).bind(next["still"].as_str()).bind(network).bind(ended).bind(t).execute(&app.db).await?;
    }
    Ok(())
}
/// The next episode, whether the show is over, and who airs it.
async fn ask(app: &App, provider: &str, id: &str) -> anyhow::Result<(Value, bool, String)> {
    Ok(if provider == "tmdb" { from_tmdb(&meta::tmdb(app, &format!("/tv/{id}"), &[]).await?) } else { from_maze(&meta::get(app, &format!("{}/shows/{id}", meta::tvmaze_base()), None, &[("embed", "nextepisode")]).await?) })
}
fn from_tmdb(v: &Value) -> (Value, bool, String) {
    let e = &v["next_episode_to_air"];
    let next = meta::s(&e["air_date"]).map(|d| json!({ "date": d, "season": e["season_number"], "number": e["episode_number"], "name": meta::s(&e["name"]), "still": meta::s(&e["still_path"]).map(|p| format!("https://image.tmdb.org/t/p/w500{p}")) })).unwrap_or(Value::Null);
    (next, matches!(v["status"].as_str(), Some("Ended" | "Canceled")), meta::s(&v["networks"][0]["name"]).unwrap_or_default())
}
fn from_maze(v: &Value) -> (Value, bool, String) {
    let e = &v["_embedded"]["nextepisode"];
    let next = meta::s(&e["airdate"]).map(|d| json!({ "date": d, "season": e["season"], "number": e["number"], "name": meta::s(&e["name"]), "still": meta::s(&e["image"]["original"]) })).unwrap_or(Value::Null);
    (next, v["status"] == "Ended", meta::s(&v["network"]["name"]).or_else(|| meta::s(&v["webChannel"]["name"])).unwrap_or_default())
}

/* ---------- Showing it ---------- */

/// What comes until this many days from now, the soonest first. An episode that is here already does not count.
async fn until(app: &App, u: &User, days: i64, only: &str) -> R<Vec<Coming>> {
    let d = today();
    Ok(sqlx::query_as(&format!("SELECT {COLS} FROM coming n JOIN titles t ON t.id = n.title_id WHERE {} {only} AND n.date BETWEEN ? AND ? AND NOT EXISTS (SELECT 1 FROM episodes e WHERE e.title_id = t.id AND e.season = n.season AND e.number = n.number) ORDER BY n.date, t.sort", u.sees()))
        .bind(d.to_string()).bind((d + chrono::Days::new(days as u64)).to_string()).fetch_all(&app.db).await?)
}
async fn dressed(app: &App, u: &User, list: &[Coming]) -> R<Vec<Value>> {
    if list.is_empty() { return Ok(vec![]); }
    let cards = catalog::fetch(app, u, &format!("AND t.id IN ({})", list.iter().map(|n| n.title_id.to_string()).collect::<Vec<_>>().join(","))).await?;
    let mut seen = HashSet::new();
    Ok(list.iter().filter_map(|n| {
        let c = cards.iter().find(|c| c.id == n.title_id)?; if !seen.insert((c.title.to_lowercase(), c.year)) { return None; }
        let mut v = c.json(); v["note"] = json!(n.note()); v["coming"] = n.json(); Some(v)
    }).collect())
}
/// For the home page: the shows this person watches or saved, two weeks ahead.
pub async fn row(app: &App, u: &User) -> R<Vec<Value>> {
    let mine = format!("AND (t.id IN (SELECT title_id FROM mylist WHERE user_id = {0}) OR EXISTS (SELECT 1 FROM progress p JOIN episodes e ON p.kind = 'episode' AND e.id = p.item_id WHERE p.user_id = {0} AND e.title_id = t.id))", u.id);
    dressed(app, u, &until(app, u, 14, &mine).await?).await
}
/// The page with everything that is coming to the shows and collections here.
pub async fn list(State(app): S, u: User) -> R<Json<Value>> {
    let mut out = dressed(&app, &u, &until(&app, &u, 120, "").await?).await?;
    out.extend(crate::collections::coming(&app, &u, &today().to_string(), &(today() + chrono::Days::new(365)).to_string()).await?.into_iter().map(|mut v| { let w = v["date"].as_str().and_then(day).map(|d| when(d, today())); v["coming"] = json!({ "date": v["date"], "when": w }); v["note"] = json!(w); v }));
    out.sort_by(|a, b| a["coming"]["date"].as_str().cmp(&b["coming"]["date"].as_str()));
    Ok(Json(json!(out)))
}
/// For the page of a show: what comes next, or that there will not be more.
pub async fn of(app: &App, id: i64) -> R<(Option<Value>, bool)> {
    let r: Option<Coming> = sqlx::query_as(&format!("SELECT {COLS} FROM coming n WHERE n.title_id = ? AND n.date >= ?")).bind(id).bind(today().to_string()).fetch_optional(&app.db).await?;
    let over: Option<bool> = sqlx::query_scalar("SELECT ended FROM coming WHERE title_id = ?").bind(id).fetch_optional(&app.db).await?;
    Ok((r.map(|r| r.json()), over.unwrap_or(false)))
}
/// When this title is on Live TV next, on the channels this person likes most first. One line for each showing, not for each copy of a channel.
pub async fn on_tv(app: &App, u: &User, kind: &str, title: &str, year: Option<i64>) -> R<Vec<Value>> {
    if u.live().is_err() || title.is_empty() { return Ok(vec![]); }
    type Row = (i64, i64, i64, String, Option<i64>, Option<i64>, Option<bool>, String, String, i64, bool, bool);
    let film = kind == "movie";
    // A film goes by its year too, or an old one would find its remake. Guides without a year are believed.
    let r: Vec<Row> = sqlx::query_as("SELECT p.id, p.start, p.stop, p.sub, p.season, p.episode, p.fresh, c.id, c.name, c.num, c.logo != '', EXISTS (SELECT 1 FROM favorites f WHERE f.user_id = ?1 AND f.channel_id = c.id) AS fav
        FROM programmes p JOIN channels c ON c.id = (SELECT x.id FROM channels x LEFT JOIN favorites f ON f.user_id = ?1 AND f.channel_id = x.id WHERE x.guide = p.ch ORDER BY f.added IS NULL, x.ord LIMIT 1)
        WHERE p.title = ?2 COLLATE NOCASE AND p.stop > ?3 AND (NOT ?4 AND p.movie = 0 OR ?4 AND (p.movie OR p.genre = 'movies') AND (?5 IS NULL OR p.date = '' OR ABS(CAST(SUBSTR(p.date, 1, 4) AS INTEGER) - ?5) <= 1)) ORDER BY p.start, fav DESC, c.ord LIMIT 80")
        .bind(u.id).bind(title).bind(now()).bind(film).bind(year).fetch_all(&app.db).await?;
    let mut seen = HashSet::new();
    Ok(r.into_iter().filter(|r| seen.insert((r.1, r.3.clone()))).take(8).map(|r| json!({ "id": r.0, "start": r.1, "stop": r.2, "sub": r.3, "season": r.4, "episode": r.5, "fresh": r.6, "channelId": r.7, "channel": r.8, "num": r.9, "logo": r.10 })).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> NaiveDate { day(s).unwrap() }
    #[test]
    fn days_are_said_the_way_people_say_them() {
        let t = d("2026-12-30");
        assert_eq!(["2026-12-30", "2026-12-31", "2027-01-02", "2027-01-09", "2028-03-01"].map(|x| when(d(x), t)), ["Today", "Tomorrow", "Saturday", "January 9", "March 1, 2028"]);
    }
    #[test]
    fn reads_both_sources() {
        let (n, over, net) = from_tmdb(&json!({ "status": "Returning Series", "networks": [{ "name": "HBO" }], "next_episode_to_air": { "air_date": "2027-01-05", "season_number": 3, "episode_number": 1, "name": "One", "still_path": "/a.jpg" } }));
        assert_eq!((n["season"].as_i64(), n["still"].as_str(), over, net.as_str()), (Some(3), Some("https://image.tmdb.org/t/p/w500/a.jpg"), false, "HBO"));
        let (n, over, net) = from_maze(&json!({ "status": "Ended", "network": null, "webChannel": { "name": "Netflix" } }));
        assert!(n.is_null() && over && net == "Netflix");
        let (n, ..) = from_maze(&json!({ "status": "Running", "_embedded": { "nextepisode": { "airdate": "2027-02-01", "season": 2, "number": 4, "name": "Four" } } }));
        assert_eq!((n["date"].as_str(), n["number"].as_i64()), (Some("2027-02-01"), Some(4)));
    }
    #[test]
    fn a_new_season_says_so() {
        let c = |s, n| Coming { title_id: 1, date: (today() + chrono::Days::new(1)).to_string(), season: s, number: n, name: String::new(), still: None, network: String::new() };
        assert_eq!([c(2, 1).note(), c(2, 5).note(), c(1, 1).note()], ["Tomorrow · Season 2 starts", "Tomorrow · S2 E5", "Tomorrow · New show"]);
    }
}
