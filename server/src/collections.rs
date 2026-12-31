//! Films that belong together: from TMDB, which also knows the parts that are not here yet, or from the `<set>` in NFO files.
//! Shown in story order, with the next one to watch, and the missing ones a tap away from a request.
use std::{collections::{HashMap, HashSet}, sync::Arc, time::Duration};

use axum::{Json, extract::{Path, State}};
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::{app::{App, E, R, S, now}, auth::User, catalog::{self, Card}, meta};

#[derive(FromRow, Clone)]
struct Coll { id: i64, key: String, name: String, overview: String, poster: Option<String>, backdrop: Option<String>, parts: String }

/// One film TMDB lists in a collection, here or not.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct Part { pub tmdb: i64, pub title: String, pub date: String, pub poster: Option<String>, pub overview: String }

/// Released ones by date; those without a date are not out yet and go last.
pub fn in_order(mut p: Vec<Part>) -> Vec<Part> { p.sort_by(|a, b| (a.date.is_empty(), &a.date).cmp(&(b.date.is_empty(), &b.date))); p }

/// What a person sees of one collection: the films in order, and which to watch next.
struct Seen { items: Vec<Value>, next: Option<Card>, have: usize, total: usize, watched: usize, first: Option<Card> }

async fn look(app: &App, u: &User, c: &Coll) -> R<Seen> { Ok(look_all(app, u, &[c], true).await?.remove(0)) }
/// The same for many at once. With hundreds of collections, asking for each on its own takes far longer. Without `asked`, nothing
/// says what was asked for, which only the page of a collection shows.
async fn look_all(app: &App, u: &User, all: &[&Coll], asked: bool) -> R<Vec<Seen>> {
    if all.is_empty() { return Ok(vec![]); }
    let which = format!("IN (SELECT key FROM collections WHERE id IN ({}))", all.iter().map(|c| c.id.to_string()).collect::<Vec<_>>().join(","));
    let cards = catalog::fetch(app, u, &format!("AND t.set_key {which} ORDER BY t.year, t.sort")).await?;
    let ids: Vec<(i64, String, Option<String>, Option<String>)> = sqlx::query_as(&format!("SELECT id, set_key, provider, provider_id FROM titles WHERE set_key {which}")).fetch_all(&app.db).await?;
    let set: HashMap<i64, &str> = ids.iter().map(|i| (i.0, i.1.as_str())).collect();
    let mut owned: HashMap<&str, Vec<Card>> = HashMap::new(); let mut found: HashMap<&str, Vec<(i64, Option<String>)>> = HashMap::new();
    for c in cards { if let Some(k) = set.get(&c.id) { owned.entry(k).or_default().push(c); } }
    for i in &ids { if i.2.as_deref() == Some("tmdb") { found.entry(&i.1).or_default().push((i.0, i.3.clone())); } }
    let mut out = vec![];
    for c in all { out.push(put_together(app, u, c, owned.remove(c.key.as_str()).unwrap_or_default(), found.remove(c.key.as_str()).unwrap_or_default(), asked).await?); }
    Ok(out)
}
async fn put_together(app: &App, u: &User, c: &Coll, owned: Vec<Card>, ids: Vec<(i64, Option<String>)>, asked: bool) -> R<Seen> {
    let by_tmdb: HashMap<i64, i64> = ids.into_iter().filter_map(|(id, p)| Some((p?.parse().ok()?, id))).collect();
    let cards: HashMap<i64, &Card> = owned.iter().map(|c| (c.id, c)).collect();
    let parts: Vec<Part> = serde_json::from_str(&c.parts).unwrap_or_default();
    // The same film can be in two libraries; it is shown once, from the first.
    let (mut order, mut used): (Vec<Result<&Card, &Part>>, HashSet<i64>) = (vec![], HashSet::new());
    for p in &parts {
        match by_tmdb.get(&p.tmdb).and_then(|id| cards.get(id)) { Some(c) if used.insert(c.id) => order.push(Ok(c)), Some(_) => {}, None => order.push(Err(p)) }
    }
    for c in &owned { if used.insert(c.id) { order.push(Ok(c)); } }
    // Age limits hold for what is not here too: TMDB's list says nothing about ages, so those stay hidden.
    if u.max_age.is_some() && !u.admin { order.retain(|x| x.is_ok()); }
    let asked: HashMap<i64, Value> = {
        let missing: Vec<String> = order.iter().filter_map(|x| x.err()).map(|p| p.tmdb.to_string()).collect();
        if missing.is_empty() || !asked { HashMap::new() } else {
            let rows: Vec<(i64, String, String, String, Option<f64>, String, i64)> = sqlx::query_as(&format!("SELECT tmdb, state, stage, detail, progress, note, user_id FROM requests WHERE kind = 'movie' AND NOT hidden AND tmdb IN ({}) ORDER BY id", missing.join(","))).fetch_all(&app.db).await?;
            // What went wrong is for the owner, and what somebody was told is theirs.
            rows.into_iter().map(|(t, state, stage, detail, progress, note, by)| (t, json!({ "state": state, "detail": if stage != "problem" || u.admin { detail } else { String::new() }, "stage": stage, "progress": progress, "note": if u.admin || by == u.id { note } else { String::new() } }))).collect()
        }
    };
    let today = chrono_today();
    let items = order.iter().map(|x| match x {
        Ok(c) => { let mut v = c.json(); v["here"] = json!(true); v }
        Err(p) => json!({ "here": false, "tmdb": p.tmdb, "title": p.title, "year": p.date.get(..4).and_then(|y| y.parse::<i64>().ok()), "poster": p.poster, "overview": p.overview,
            "soon": p.date.is_empty() || p.date.as_str() > today.as_str(), "date": p.date, "request": asked.get(&p.tmdb) }),
    }).collect();
    let here: Vec<&Card> = order.iter().filter_map(|x| x.as_ref().ok().copied()).collect();
    let last = here.iter().rposition(|c| c.seen >= c.total && c.total > 0);
    let next = last.and_then(|i| here[i + 1..].iter().find(|c| c.seen < c.total)).map(|c| (*c).clone());
    Ok(Seen { items, next, have: here.len(), total: order.len(), watched: here.iter().filter(|c| c.seen >= c.total && c.total > 0).count(), first: here.first().map(|c| (*c).clone()) })
}

/// Today as TMDB writes dates, so release dates compare as text.
fn chrono_today() -> String {
    let d = now() / 86400 + 719_468; let era = d.div_euclid(146_097); let doe = d - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{month:02}-{day:02}", yoe + era * 400 + i64::from(month <= 2))
}

fn summary(c: &Coll, s: &Seen) -> Value {
    json!({ "id": c.id, "name": c.name, "poster": c.poster.clone().or_else(|| s.first.as_ref().and_then(|f| f.poster.clone())), "backdrop": c.backdrop.clone().or_else(|| s.first.as_ref().and_then(|f| f.backdrop.clone())),
        "have": s.have, "total": s.total, "watched": s.watched })
}
/// Collections this person can see at least one film of, and that are more than one film.
async fn visible(app: &App, u: &User) -> R<Vec<Coll>> {
    Ok(sqlx::query_as(&format!("SELECT c.id, c.key, c.name, c.overview, c.poster, c.backdrop, c.parts FROM collections c WHERE EXISTS (SELECT 1 FROM titles t WHERE t.set_key = c.key AND {}) ORDER BY c.name", u.sees())).fetch_all(&app.db).await?)
}

pub async fn list(State(app): S, u: User) -> R<Json<Value>> {
    let all = visible(&app, &u).await?; let seen = look_all(&app, &u, &all.iter().collect::<Vec<_>>(), false).await?;
    Ok(Json(json!(all.iter().zip(&seen).filter(|(_, s)| s.total >= 2).map(|(c, s)| summary(c, s)).collect::<Vec<_>>())))
}
pub async fn one(State(app): S, u: User, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = visible(&app, &u).await?.into_iter().find(|c| c.id == id).ok_or_else(E::not_found)?;
    let s = look(&app, &u, &c).await?;
    let mut v = summary(&c, &s);
    v["overview"] = json!(c.overview); v["items"] = json!(s.items);
    // Where to start: the next after the last one watched, else the first that is here.
    v["next"] = json!(s.next.as_ref().or(s.first.as_ref()).filter(|c| c.seen < c.total).map(Card::json));
    v["ask"] = crate::requests::asks(&app, &u)["movie"].clone();
    Ok(Json(v))
}
/// For a title's page: the collection it is in, with its films.
pub async fn of_title(app: &App, u: &User, title: i64) -> R<Option<Value>> {
    let c: Option<Coll> = sqlx::query_as("SELECT c.id, c.key, c.name, c.overview, c.poster, c.backdrop, c.parts FROM collections c JOIN titles t ON t.set_key = c.key WHERE t.id = ?").bind(title).fetch_optional(&app.db).await?;
    let Some(c) = c else { return Ok(None) };
    let s = look(app, u, &c).await?;
    if s.total < 2 { return Ok(None); }
    let mut v = summary(&c, &s); v["items"] = json!(s.items); v["ask"] = crate::requests::asks(app, u)["movie"].clone();
    Ok(Some(v))
}
/// For the home page: in each collection someone has started, the next film, unless it is already under Continue watching.
pub async fn up_next(app: &App, u: &User) -> R<Vec<Value>> {
    let started: Vec<i64> = sqlx::query_scalar(&format!("SELECT c.id FROM collections c JOIN titles t ON t.set_key = c.key JOIN progress p ON p.user_id = ? AND p.kind = 'movie' AND p.item_id = t.id AND p.watched WHERE {} GROUP BY c.id ORDER BY MAX(p.updated) DESC LIMIT 20", u.sees())).bind(u.id).fetch_all(&app.db).await?;
    let all: HashMap<i64, Coll> = visible(app, u).await?.into_iter().map(|c| (c.id, c)).collect();
    let mut out = vec![]; let started: Vec<&Coll> = started.iter().filter_map(|id| all.get(id)).collect();
    for (c, s) in started.iter().zip(look_all(app, u, &started, false).await?) {
        if let Some(n) = s.next.filter(|n| n.position.unwrap_or(0.0) <= 0.0) { let mut v = n.json(); v["partOf"] = json!(c.name); out.push(v); }
    }
    Ok(out)
}

/// Films that are on their way in the collections somebody has here.
pub async fn coming(app: &App, u: &User, from: &str, to: &str) -> R<Vec<Value>> {
    let mut out = vec![];
    // As on the page of a collection: nothing says for what age these are.
    if u.max_age.is_some() && !u.admin { return Ok(out); }
    for c in visible(app, u).await? {
        for p in serde_json::from_str::<Vec<Part>>(&c.parts).unwrap_or_default() {
            if p.date.as_str() < from || p.date.as_str() > to { continue; }
            out.push(json!({ "kind": "movie", "title": p.title, "year": p.date.get(..4).and_then(|y| y.parse::<i64>().ok()), "poster": p.poster, "overview": p.overview, "date": p.date, "tmdb": p.tmdb, "collection": c.id, "partOf": c.name }));
        }
    }
    Ok(out)
}

/* ---------- Keeping them up to date ---------- */

pub async fn run(app: Arc<App>) {
    tokio::time::sleep(Duration::from_secs(90)).await;
    loop {
        if !app.tmdb_key().is_empty() {
            if let Err(e) = backfill(&app).await { tracing::warn!("collections: {e:#}"); }
            if let Err(e) = refresh(&app).await { tracing::warn!("collections: {e:#}"); }
        }
        let _ = sqlx::query("DELETE FROM collections WHERE NOT EXISTS (SELECT 1 FROM titles WHERE set_key = collections.key)").execute(&app.db).await;
        tokio::time::sleep(Duration::from_secs(1800)).await;
    }
}
/// Films matched before collections existed are asked about once, gently.
async fn backfill(app: &App) -> anyhow::Result<()> {
    let todo: Vec<(i64, String)> = sqlx::query_as("SELECT id, provider_id FROM titles WHERE kind = 'movie' AND provider = 'tmdb' AND provider_id IS NOT NULL AND set_key IS NULL LIMIT 400").fetch_all(&app.db).await?;
    for (id, pid) in todo {
        if !pid.chars().all(|c| c.is_ascii_digit()) { continue; }
        let set = match meta::tmdb(app, &format!("/movie/{pid}"), &[]).await {
            Ok(v) => meta::set_of(&v["belongs_to_collection"]),
            Err(e) if e.to_string() == "not found" => None,
            Err(e) => return Err(e),
        };
        if let Some((k, name)) = &set { sqlx::query("INSERT INTO collections (key, name) VALUES (?, ?) ON CONFLICT(key) DO NOTHING").bind(k).bind(name).execute(&app.db).await?; }
        sqlx::query("UPDATE titles SET set_key = ? WHERE id = ?").bind(set.map(|s| s.0).unwrap_or_default()).bind(id).execute(&app.db).await?;
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    Ok(())
}
/// TMDB's list of the films in each collection, again every week, so new ones show up.
async fn refresh(app: &App) -> anyhow::Result<()> {
    let todo: Vec<(i64, String)> = sqlx::query_as("SELECT id, key FROM collections WHERE key LIKE 'tmdb:%' AND (refreshed IS NULL OR refreshed < ?) AND EXISTS (SELECT 1 FROM titles WHERE set_key = collections.key) LIMIT 200").bind(now() - 7 * 86400).fetch_all(&app.db).await?;
    let pic = |size: &str, v: &Value| meta::s(v).map(|p| format!("https://image.tmdb.org/t/p/{size}{p}"));
    for (id, key) in todo {
        let n = key.trim_start_matches("tmdb:");
        let v = match meta::tmdb(app, &format!("/collection/{n}"), &[]).await { Ok(v) => v, Err(e) if e.to_string() == "not found" => { sqlx::query("UPDATE collections SET refreshed = ? WHERE id = ?").bind(now()).bind(id).execute(&app.db).await?; continue } Err(e) => return Err(e) };
        let parts = in_order(v["parts"].as_array().into_iter().flatten().filter_map(|p| Some(Part { tmdb: p["id"].as_i64()?, title: meta::s(&p["title"])?, date: meta::s(&p["release_date"]).unwrap_or_default(), poster: pic("w342", &p["poster_path"]), overview: meta::s(&p["overview"]).unwrap_or_default() })).collect());
        // TMDB names them "… Collection"; the word adds nothing on a page that says it is one.
        let name = meta::s(&v["name"]).map(|n| n.strip_suffix(" Collection").map(str::to_string).unwrap_or(n));
        sqlx::query("UPDATE collections SET name = COALESCE(?, name), overview = ?, poster = ?, backdrop = ?, parts = ?, refreshed = ? WHERE id = ?")
            .bind(name).bind(meta::s(&v["overview"]).unwrap_or_default()).bind(pic("w780", &v["poster_path"])).bind(pic("w1280", &v["backdrop_path"])).bind(serde_json::to_string(&parts)?).bind(now()).bind(id).execute(&app.db).await?;
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(t: &str, d: &str) -> Part { Part { tmdb: 1, title: t.into(), date: d.into(), poster: None, overview: String::new() } }
    #[test] fn order() {
        let o = in_order(vec![p("Soon", ""), p("Two", "2004-05-01"), p("One", "2001-12-19")]);
        assert_eq!(o.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["One", "Two", "Soon"]);
    }
    #[test] fn today() { let t = chrono_today(); assert_eq!(t.len(), 10); assert!(t.as_str() > "2025-01-01"); }
}
