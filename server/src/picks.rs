//! Picks: what somebody may like next, from what they watched, saved and gave a thumb. It is worked out on this server and never leaves it.
//! Every title is a handful of traits (genres, who made it, who is in it, its decade), and a trait that few titles share says more than one they all have.
use std::{collections::{HashMap, HashSet}, sync::{Arc, Mutex}, time::{Duration, Instant}};

use axum::{Json, extract::{Path, State}};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{app::{App, E, R, S, now}, auth::User, catalog::{Card, fetch}};

/// What a title is made of, with how much each part weighs. The weights of one title have the length 1 together.
struct Made { id: i64, movie: bool, name: String, year: i64, rating: f64, runtime: i64, traits: Vec<(u32, f32)> }
pub struct Shelf { all: Vec<Made>, at: HashMap<i64, usize> }
/// The traits of the whole library. Reading them takes a moment, so they are kept until the library changes.
#[derive(Default)]
pub struct Picks { kept: Mutex<Option<(Instant, (i64, i64, i64), Arc<Shelf>)>> }

#[derive(Deserialize)]
struct Person { #[serde(default)] name: String, #[serde(default)] role: Option<String> }

/// One row of the library: id, kind, title, year, rating, runtime, genres, people.
type Row = (i64, String, String, Option<i64>, Option<f64>, Option<i64>, String, String);
fn shelf(rows: Vec<Row>) -> Shelf {
    let mut names: HashMap<String, u32> = HashMap::new(); let mut many: Vec<u32> = vec![];
    let mut all: Vec<Made> = rows.into_iter().map(|(id, kind, title, year, rating, runtime, genres, people)| {
        let mut own: Vec<(String, f32)> = serde_json::from_str::<Vec<String>>(&genres).unwrap_or_default().into_iter().map(|g| (format!("g:{g}"), 1.0)).collect();
        let people: Vec<Person> = serde_json::from_str(&people).unwrap_or_default(); let mut cast = 0;
        for p in people.into_iter().filter(|p| !p.name.is_empty()) {
            // Whoever made it says more than who is in it, and the first names more than the last.
            if matches!(p.role.as_deref(), Some("Director" | "Creator")) { own.push((format!("p:{}", p.name), 0.9)); }
            else if cast < 6 { own.push((format!("p:{}", p.name), 0.6 - cast as f32 * 0.06)); cast += 1; }
        }
        if let Some(y) = year.filter(|y| *y > 1800) { own.push((format!("y:{}", y / 10), 0.35)); }
        let mut traits: Vec<(u32, f32)> = vec![];
        for (n, w) in own {
            let i = *names.entry(n).or_insert_with(|| { many.push(0); many.len() as u32 - 1 });
            // Somebody who directs and plays in it counts once.
            if traits.iter().any(|t| t.0 == i) { continue; }
            many[i as usize] += 1; traits.push((i, w));
        }
        Made { id, movie: kind == "movie", name: crate::parse::fold(&title), year: year.unwrap_or(0), rating: rating.unwrap_or(0.0), runtime: runtime.unwrap_or(0), traits }
    }).collect();
    let n = all.len() as f32;
    for m in &mut all {
        for (i, w) in &mut m.traits { *w *= (1.0 + n / many[*i as usize] as f32).ln(); }
        let len = m.traits.iter().map(|t| t.1 * t.1).sum::<f32>().sqrt();
        if len > 0.0 { for t in &mut m.traits { t.1 /= len; } }
        m.traits.sort_by_key(|t| t.0);
    }
    Shelf { at: all.iter().enumerate().map(|(i, m)| (m.id, i)).collect(), all }
}
/// How much two titles have in common, from 0 to 1.
fn alike(a: &Made, b: &Made) -> f32 {
    let (mut i, mut j, mut sum) = (0, 0, 0.0);
    while i < a.traits.len() && j < b.traits.len() {
        match a.traits[i].0.cmp(&b.traits[j].0) { std::cmp::Ordering::Less => i += 1, std::cmp::Ordering::Greater => j += 1, _ => { sum += a.traits[i].1 * b.traits[j].1; i += 1; j += 1; } }
    }
    sum
}
/// Good ones first among equals. A title without a rating is treated as an average one.
fn liked(m: &Made) -> f32 { ((if m.rating > 0.0 { m.rating as f32 } else { 6.0 }) - 6.0).clamp(-3.0, 3.0) * 0.03 }

impl Shelf {
    fn get(&self, id: i64) -> Option<&Made> { self.at.get(&id).map(|i| &self.all[*i]) }
    /// The titles most like this one, best first. The same film in another library is not "like" it, it is it.
    fn like(&self, id: i64, may: impl Fn(&Made) -> bool, n: usize) -> Vec<i64> {
        let Some(one) = self.get(id) else { return vec![] };
        let mut v: Vec<(f32, &Made)> = self.all.iter().filter(|m| m.id != id && m.movie == one.movie && !(m.name == one.name && m.year == one.year) && may(m)).filter_map(|m| { let s = alike(one, m); (s > 0.08).then(|| (s + liked(m), m)) }).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0)); once(v.into_iter().map(|x| x.1), n)
    }
    /// What fits somebody's taste: `signs` are titles with how much they were liked, below zero for not at all.
    fn picks(&self, signs: &[(i64, f32)], may: impl Fn(&Made) -> bool, day: i64, n: usize) -> Vec<i64> {
        let mut taste: HashMap<u32, f32> = HashMap::new();
        for (m, w) in signs.iter().filter_map(|(id, w)| Some((self.get(*id)?, *w))) { for t in &m.traits { *taste.entry(t.0).or_default() += t.1 * w; } }
        let len = taste.values().map(|w| w * w).sum::<f32>().sqrt(); if len == 0.0 { return vec![]; }
        let mut v: Vec<(f32, &Made)> = self.all.iter().filter(|m| may(m)).filter_map(|m| {
            let s = m.traits.iter().map(|t| t.1 * taste.get(&t.0).copied().unwrap_or(0.0)).sum::<f32>() / len;
            // A little different every day, or the row would look the same until something is watched.
            (s > 0.02).then(|| (s + liked(m) + ((m.id * 7919 + day * 31) % 97) as f32 / 97.0 * 0.05, m))
        }).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Not ten of one kind in a row: what looks like the one before it waits a little.
        let mut out: Vec<&Made> = vec![]; let mut rest: Vec<(f32, &Made)> = v.into_iter().take(n * 5).collect();
        while out.len() < n && !rest.is_empty() {
            let best = rest.iter().enumerate().map(|(i, (s, m))| (i, s - 0.25 * out.iter().rev().take(4).map(|o| alike(o, m)).fold(0.0, f32::max))).max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0))).map_or(0, |b| b.0);
            let m = rest.remove(best).1; if !out.iter().any(|o| o.name == m.name && o.year == m.year) { out.push(m); }
        }
        out.iter().map(|m| m.id).collect()
    }
}
/// The first ones, without the same title from two libraries.
fn once<'a>(v: impl Iterator<Item = &'a Made>, n: usize) -> Vec<i64> {
    let mut seen = HashSet::new();
    v.filter(|m| seen.insert((&m.name, m.year))).take(n).map(|m| m.id).collect()
}

async fn all(app: &App) -> R<Arc<Shelf>> {
    let stamp: (i64, i64, i64) = sqlx::query_as("SELECT COUNT(*), COALESCE(MAX(id), 0), COALESCE(SUM(state = 'new'), 0) FROM titles").fetch_one(&app.db).await?;
    if let Some((at, s, v)) = &*app.picks.kept.lock().unwrap() && *s == stamp && at.elapsed() < Duration::from_secs(1800) { return Ok(v.clone()); }
    let rows: Vec<Row> = sqlx::query_as("SELECT id, kind, title, year, rating, runtime, genres, people FROM titles").fetch_all(&app.db).await?;
    let v = tokio::task::spawn_blocking(move || Arc::new(shelf(rows))).await.map_err(|e| E::from(anyhow::anyhow!("picks: {e}")))?;
    *app.picks.kept.lock().unwrap() = Some((Instant::now(), stamp, v.clone()));
    Ok(v)
}
/// These titles as cards, in this order.
async fn cards(app: &App, u: &User, ids: &[i64]) -> R<Vec<Card>> {
    if ids.is_empty() { return Ok(vec![]); }
    let mut v = fetch(app, u, &format!("AND t.id IN ({})", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(","))).await?;
    v.sort_by_key(|c| ids.iter().position(|i| *i == c.id)); Ok(v)
}
/// "More like this" for the page of a title.
pub async fn similar(app: &App, u: &User, id: i64, without: &HashSet<i64>) -> R<Vec<Card>> {
    let may: HashSet<i64> = sqlx::query_scalar(&format!("SELECT t.id FROM titles t WHERE {}", u.sees())).fetch_all(&app.db).await?.into_iter().collect();
    cards(app, u, &all(app).await?.like(id, |m| may.contains(&m.id) && !without.contains(&m.id), 18)).await
}

/// What somebody did with one title.
struct Did { id: i64, at: i64, done: bool, liked: f32 }
async fn did(app: &App, u: &User) -> R<Vec<Did>> {
    // Of a show it counts how many episodes were watched: one is a try, ten are a sign.
    let seen: Vec<(i64, i64, i64, bool)> = sqlx::query_as("SELECT t.id, MAX(p.updated), COUNT(*), CASE t.kind WHEN 'movie' THEN MAX(p.watched) ELSE SUM(p.watched) >= (SELECT COUNT(*) FROM episodes x WHERE x.title_id = t.id AND x.season > 0) END
        FROM progress p LEFT JOIN episodes e ON p.kind = 'episode' AND e.id = p.item_id JOIN titles t ON t.id = CASE p.kind WHEN 'movie' THEN p.item_id ELSE e.title_id END WHERE p.user_id = ? GROUP BY t.id").bind(u.id).fetch_all(&app.db).await?;
    let mut out: HashMap<i64, Did> = seen.into_iter().map(|(id, at, n, done)| (id, Did { id, at, done, liked: if done { 1.0 } else { (0.4 + n as f32 * 0.15).min(1.0) } })).collect();
    for (id, at) in sqlx::query_as::<_, (i64, i64)>("SELECT title_id, added FROM mylist WHERE user_id = ?").bind(u.id).fetch_all(&app.db).await? { out.entry(id).or_insert(Did { id, at, done: false, liked: 0.0 }).liked += 0.6; }
    for (id, up, at) in sqlx::query_as::<_, (i64, bool, i64)>("SELECT title_id, up, at FROM thumbs WHERE user_id = ?").bind(u.id).fetch_all(&app.db).await? {
        let d = out.entry(id).or_insert(Did { id, at, done: false, liked: 0.0 }); if up { d.liked += 1.5; } else { d.liked = -1.5; }
    }
    let now = now();
    // What was watched half a year ago says half as much.
    Ok(out.into_values().map(|mut d| { d.liked *= 0.5f32.powf((now - d.at).max(0) as f32 / (180.0 * 86400.0)); d }).collect())
}

/// The rows of the home page that are about this person: the ones for the top, and the ones for further down.
pub async fn rows(app: &App, u: &User) -> R<(Vec<Value>, Vec<Value>)> {
    let shelf = all(app).await?; let did = did(app, u).await?; let day = (now() + chrono::Local::now().offset().local_minus_utc() as i64) / 86400;
    let may: HashSet<i64> = sqlx::query_scalar(&format!("SELECT t.id FROM titles t WHERE {}", u.sees())).fetch_all(&app.db).await?.into_iter().collect();
    let by: HashMap<i64, &Did> = did.iter().map(|d| (d.id, d)).collect();
    // Copies of something watched count as watched, wherever they are.
    let known: HashSet<(&str, i64)> = did.iter().filter_map(|d| shelf.get(d.id)).map(|m| (m.name.as_str(), m.year)).collect();
    let fresh = |m: &Made| may.contains(&m.id) && !known.contains(&(m.name.as_str(), m.year));
    let row = |id: &str, title: &str, v: Vec<Card>| json!({ "id": id, "title": title, "items": v.iter().map(Card::json).collect::<Vec<_>>() });
    let (mut top, mut below) = (vec![], vec![]); let mut shown: HashSet<i64> = HashSet::new();
    let signs: Vec<(i64, f32)> = did.iter().map(|d| (d.id, d.liked)).collect();
    if signs.iter().filter(|s| s.1 > 0.0).count() >= 3 {
        let v = shelf.picks(&signs, fresh, day, 24);
        if v.len() >= 6 { shown.extend(v.iter().take(8)); top.push(row("picks", "Top picks for you", cards(app, u, &v).await?)); }
    }
    // Two of the last things they liked, other ones every day.
    let mut last: Vec<&Did> = did.iter().filter(|d| d.liked > 0.25 && may.contains(&d.id) && (d.done || d.liked > 0.6)).collect();
    last.sort_by_key(|d| std::cmp::Reverse(d.at)); last.truncate(8);
    if last.len() > 2 { let n = last.len(); last.rotate_left(day as usize % n); }
    for d in last {
        if top.len() + below.len() >= 3 { break; }
        let mut v = shelf.like(d.id, fresh, 30); if v.len() < 6 { continue; }
        // What a row above leads with goes further back here.
        v.sort_by_key(|id| shown.contains(id)); v.truncate(20); shown.extend(v.iter().take(8));
        let Some(name) = cards(app, u, &[d.id]).await?.first().map(|c| c.title.clone()) else { continue };
        let r = row(&format!("because:{}", d.id), &format!("Because you watched {name}"), cards(app, u, &v).await?);
        if below.is_empty() && top.len() < 2 { top.push(r); } else { below.push(r); }
    }
    let daily = |m: &&Made| (m.id * 7919 + day * 101) % 1009;
    // Only a few votes make a perfect score, so those are not believed.
    let mut good: Vec<&Made> = shelf.all.iter().filter(|m| (7.4..9.4).contains(&m.rating) && fresh(m)).collect();
    good.sort_by(|a, b| b.rating.total_cmp(&a.rating)); good.truncate(72); good.sort_by_key(daily);
    let good = once(good.into_iter(), 24); if good.len() >= 8 { below.push(row("rated", "Highly rated", cards(app, u, &good).await?)); }
    let mut short: Vec<&Made> = shelf.all.iter().filter(|m| m.movie && (45..95).contains(&m.runtime) && m.rating >= 6.0 && fresh(m)).collect();
    short.sort_by_key(daily);
    let short = once(short.into_iter(), 24); if short.len() >= 8 { below.push(row("short", "Films under 95 minutes", cards(app, u, &short).await?)); }
    let mut again: Vec<&Made> = shelf.all.iter().filter(|m| may.contains(&m.id) && by.get(&m.id).is_some_and(|d| d.done && d.liked > 0.0 && d.at < now() - 45 * 86400)).collect();
    again.sort_by(|a, b| (b.rating + by[&b.id].liked as f64).total_cmp(&(a.rating + by[&a.id].liked as f64))); again.truncate(48); again.sort_by_key(daily);
    let again = once(again.into_iter(), 24); if again.len() >= 6 { below.push(row("again", "Watch it again", cards(app, u, &again).await?)); }
    Ok((top, below))
}

#[derive(Deserialize)]
pub struct Thumb { /// Nothing takes it back
    up: Option<bool> }
/// A thumb up or down. It only changes what this person is offered.
pub async fn thumb(State(app): S, u: User, Path(id): Path<i64>, Json(b): Json<Thumb>) -> R<Json<Value>> {
    fetch(&app, &u, &format!("AND t.id = {id}")).await?.first().ok_or_else(E::not_found)?;
    match b.up {
        Some(up) => sqlx::query("INSERT INTO thumbs VALUES (?,?,?,?) ON CONFLICT DO UPDATE SET up = excluded.up, at = excluded.at").bind(u.id).bind(id).bind(up).bind(now()).execute(&app.db).await?,
        None => sqlx::query("DELETE FROM thumbs WHERE user_id = ? AND title_id = ?").bind(u.id).bind(id).execute(&app.db).await?,
    };
    Ok(Json(json!({ "thumb": b.up })))
}
pub async fn thumbed(app: &App, u: &User, id: i64) -> R<Option<bool>> { Ok(sqlx::query_scalar("SELECT up FROM thumbs WHERE user_id = ? AND title_id = ?").bind(u.id).bind(id).fetch_optional(&app.db).await?) }

#[cfg(test)]
mod tests {
    use super::*;
    fn row(id: i64, title: &str, year: i64, rating: f64, genres: &str, people: &[(&str, &str)]) -> Row {
        (id, "movie".into(), title.into(), Some(year), Some(rating), Some(100), json!(genres.split(' ').collect::<Vec<_>>()).to_string(), json!(people.iter().map(|p| json!({ "name": p.0, "role": p.1, "image": null })).collect::<Vec<_>>()).to_string())
    }
    fn small() -> Shelf {
        shelf(vec![
            row(1, "Space One", 1999, 7.0, "SciFi Action", &[("Ann Maker", "Director"), ("Bo Star", "Hero")]),
            row(2, "Space Two", 2003, 7.0, "SciFi Action", &[("Ann Maker", "Director"), ("Bo Star", "Hero")]),
            row(3, "Laughs", 2001, 7.0, "Comedy", &[("Cy Funny", "Director")]),
            row(4, "Other Space", 1998, 7.0, "SciFi Drama", &[("Di Else", "Director")]),
            row(5, "Space One", 1999, 7.0, "SciFi Action", &[("Ann Maker", "Director"), ("Bo Star", "Hero")]),
            row(6, "Action Hour", 2001, 7.0, "Action Comedy", &[("Bo Star", "Hero")]),
            row(7, "Quiet", 1950, 7.0, "Romance", &[("Ed Old", "Director")]),
        ])
    }
    #[test]
    fn the_same_people_and_genres_come_first_and_a_copy_is_not_similar() {
        let v = small().like(1, |_| true, 10);
        assert_eq!(v[0], 2); assert!(!v.contains(&5)); assert!(!v.contains(&7));
    }
    #[test]
    fn picks_follow_the_taste_and_leave_out_what_is_disliked() {
        let s = small();
        let v = s.picks(&[(1, 1.0)], |m| m.id != 1 && m.id != 5, 1, 10);
        assert_eq!(v[0], 2); assert!(!v.contains(&7));
        let v = s.picks(&[(4, 1.0), (3, -1.5)], |m| m.id > 4, 1, 10);
        assert!(!v.contains(&6), "a comedy is not offered to somebody who did not like one: {v:?}");
    }
    #[test]
    fn nothing_known_means_no_picks() { assert!(small().picks(&[], |_| true, 1, 10).is_empty()); }
}
