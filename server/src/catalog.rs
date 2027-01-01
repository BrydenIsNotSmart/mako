//! What people see: home, lists, titles, search, and their own watch state.
use std::collections::{HashMap, HashSet};

use axum::{Json, extract::{Path, Query, State}};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::{app::{App, E, R, S, now}, auth::User, probe::Probe};

/// Past this share of the running time it is only credits.
pub const DONE: f64 = 0.93;

#[derive(FromRow, Clone)]
pub(crate) struct Card { pub id: i64, pub kind: String, pub title: String, pub year: Option<i64>, pub poster: Option<String>, pub backdrop: Option<String>, logo: Option<String>, hue: Option<i64>, genres: String, certificate: Option<String>, runtime: Option<i64>, rating: Option<f64>, overview: String, pub total: i64, pub seen: i64, pub position: Option<f64>, duration: Option<f64> }
pub(crate) fn cards(user: &User) -> String {
    let u = user.id;
    format!("SELECT t.id, t.kind, t.title, t.sort, t.year, t.poster, t.backdrop, t.logo, t.hue, t.genres, t.certificate, t.runtime, t.rating, t.overview,
      CASE t.kind WHEN 'movie' THEN 1 ELSE (SELECT COUNT(*) FROM episodes e WHERE e.title_id = t.id AND e.season > 0) END AS total,
      CASE t.kind WHEN 'movie' THEN COALESCE(p.watched, 0) ELSE (SELECT COUNT(*) FROM episodes e JOIN progress q ON q.kind = 'episode' AND q.item_id = e.id AND q.user_id = {u} WHERE e.title_id = t.id AND e.season > 0 AND q.watched) END AS seen,
      p.position, p.duration FROM titles t LEFT JOIN progress p ON p.user_id = {u} AND p.kind = 'movie' AND p.item_id = t.id AND t.kind = 'movie'")
}
fn list(s: &str) -> Value { serde_json::from_str(s).unwrap_or(json!([])) }
impl Card {
    pub fn json(&self) -> Value {
        let part = match (self.position, self.duration) { (Some(p), Some(d)) if p > 0.0 && d > 0.0 => Some((p / d).min(1.0)), _ => None };
        json!({ "id": self.id, "kind": self.kind, "title": self.title, "year": self.year, "poster": self.poster, "backdrop": self.backdrop, "logo": self.logo, "hue": self.hue, "genres": list(&self.genres),
            "certificate": self.certificate, "runtime": self.runtime, "rating": self.rating, "watched": self.total > 0 && self.seen >= self.total, "left": self.total - self.seen, "progress": part })
    }
    pub fn full(&self) -> Value { let mut v = self.json(); v["overview"] = json!(self.overview); v }
}
pub(crate) async fn fetch(app: &App, u: &User, tail: &str) -> R<Vec<Card>> { Ok(sqlx::query_as(&format!("{} WHERE {} {tail}", cards(u), u.sees())).fetch_all(&app.db).await?) }

/// These titles, in this order. Whatever this person may not see is left out.
pub(crate) async fn in_order(app: &App, u: &User, ids: &[i64]) -> R<Vec<Card>> {
    if ids.is_empty() { return Ok(vec![]); }
    let at: HashMap<i64, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let mut v = fetch(app, u, &format!("AND t.id IN ({})", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(","))).await?;
    v.sort_by_key(|c| at.get(&c.id).copied()); Ok(v)
}

#[derive(FromRow)]
struct Ep { id: i64, title_id: i64, season: i64, number: i64, name: String, overview: String, aired: Option<String>, still: Option<String>, runtime: Option<i64>, file: Option<i64>, length: Option<f64>, position: Option<f64>, watched: Option<bool>, updated: Option<i64> }
impl Ep {
    fn json(&self) -> Value {
        let len = self.length.unwrap_or(0.0);
        json!({ "id": self.id, "titleId": self.title_id, "season": self.season, "number": self.number, "name": crate::parse::called(&self.name, self.season, self.number), "overview": self.overview, "aired": self.aired,
            "still": self.still.clone().or_else(|| self.file.map(|f| format!("frame:{f}"))), "runtime": self.runtime.or(Some((len / 60.0).round() as i64)), "watched": self.watched.unwrap_or(false),
            "progress": self.position.filter(|p| *p > 0.0 && len > 0.0).map(|p| (p / len).min(1.0)) })
    }
}
async fn episodes(app: &App, user: i64, titles: &[i64]) -> R<Vec<Ep>> {
    if titles.is_empty() { return Ok(vec![]); }
    let ids = titles.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    Ok(sqlx::query_as(&format!("SELECT e.id, e.title_id, e.season, e.number, e.name, e.overview, e.aired, e.still, e.runtime, (SELECT id FROM files WHERE episode_id = e.id ORDER BY size DESC, id ASC LIMIT 1) AS file, (SELECT duration FROM files WHERE episode_id = e.id ORDER BY size DESC, id ASC LIMIT 1) AS length, p.position, p.watched, p.updated
        FROM episodes e LEFT JOIN progress p ON p.kind = 'episode' AND p.item_id = e.id AND p.user_id = {user} WHERE e.title_id IN ({ids}) ORDER BY e.title_id, e.season = 0, e.season, e.number")).fetch_all(&app.db).await?)
}
/// Which of these shows are about today, like the news. The latest episode matters there, not the first.
async fn dailies(app: &App, titles: &[i64]) -> R<HashSet<i64>> {
    if titles.is_empty() { return Ok(HashSet::new()); }
    let ids = titles.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    Ok(sqlx::query_scalar(&format!("SELECT t.id FROM titles t WHERE t.id IN ({ids}) AND (EXISTS (SELECT 1 FROM json_each(t.genres) WHERE value IN ('News', 'Talk')) OR (t.genres = '[]' AND ' ' || LOWER(t.title) || ' ' LIKE '% news %') OR EXISTS (SELECT 1 FROM episodes e WHERE e.title_id = t.id AND e.season >= 1900))")).fetch_all(&app.db).await?.into_iter().collect())
}
/// The episode to offer: the one in progress, else the one after the last watched, else the first. Of a daily show the latest, until it was watched.
fn up_next(eps: &[Ep], daily: bool) -> Option<&Ep> {
    if daily && let Some(e) = eps.iter().rev().find(|e| e.season > 0) { return (e.watched != Some(true)).then_some(e); }
    let last = eps.iter().enumerate().filter(|(_, e)| e.updated.is_some() && (e.watched == Some(true) || e.position.unwrap_or(0.0) > 0.0)).max_by_key(|(i, e)| (e.updated, *i));
    match last {
        None => eps.first(),
        Some((i, e)) if e.position.unwrap_or(0.0) > 0.0 => eps.get(i),
        Some((i, _)) => eps[i + 1..].iter().find(|e| e.watched != Some(true)),
    }
}

/// Things in progress and the next episode of shows on the go, most recent first.
async fn continue_watching(app: &App, u: &User) -> R<Vec<Value>> {
    let recent: Vec<(i64, i64)> = sqlx::query_as(&format!("SELECT t.id, MAX(p.updated) AS at FROM progress p LEFT JOIN episodes e ON p.kind = 'episode' AND e.id = p.item_id JOIN titles t ON t.id = CASE p.kind WHEN 'movie' THEN p.item_id ELSE e.title_id END
        WHERE p.user_id = ? AND (p.position > 0 OR (p.kind = 'episode' AND p.watched)) AND NOT EXISTS (SELECT 1 FROM passed x WHERE x.user_id = p.user_id AND x.title_id = t.id AND x.at >= p.updated) AND {} GROUP BY t.id ORDER BY at DESC LIMIT 80", u.sees())).bind(u.id).fetch_all(&app.db).await?;
    let ids: Vec<i64> = recent.iter().map(|r| r.0).collect();
    if ids.is_empty() { return Ok(vec![]); }
    let map: HashMap<i64, Card> = fetch(app, u, &format!("AND t.id IN ({})", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(","))).await?.into_iter().map(|c| (c.id, c)).collect();
    let mut eps: HashMap<i64, Vec<Ep>> = HashMap::new();
    let daily = dailies(app, &ids).await?;
    for e in episodes(app, u.id, &ids).await? { eps.entry(e.title_id).or_default().push(e); }
    Ok(ids.iter().filter_map(|id| {
        let c = map.get(id)?;
        let mut v = c.full();
        if c.kind == "show" { let e = up_next(eps.get(id)?, daily.contains(id))?; v["episode"] = e.json(); v["progress"] = e.json()["progress"].clone(); }
        Some(v)
    }).take(24).collect())
}

pub async fn home(State(app): S, u: User) -> R<Json<Value>> {
    let all = async { Ok::<Vec<(i64, String)>, E>(sqlx::query_as(&format!("SELECT t.id, t.genres FROM titles t WHERE {}", u.sees())).fetch_all(&app.db).await?) };
    let (going, next, soon, (top, below), all) = tokio::try_join!(continue_watching(&app, &u), crate::collections::up_next(&app, &u), crate::soon::row(&app, &u), crate::picks::rows(&app, &u), all)?;
    let mut rows = vec![];
    let row = |id: &str, title: &str, items: Vec<Value>| json!({ "id": id, "title": title, "items": items });
    let js = |v: &[Card]| v.iter().map(Card::json).collect::<Vec<_>>();
    // Others are watching something together: that comes first, because it does not wait.
    let joins = crate::together::cards(&app, &u).await?;
    if !joins.is_empty() { rows.push(row("together", "Join them", joins)); }
    let mine = fetch(&app, &u, &format!("AND t.id IN (SELECT title_id FROM mylist WHERE user_id = {0}) ORDER BY (SELECT added FROM mylist WHERE user_id = {0} AND title_id = t.id) DESC LIMIT 30", u.id)).await?;
    if !mine.is_empty() { rows.push(row("list", "My list", js(&mine))); }
    if !next.is_empty() { rows.push(row("collections", "Next in your collections", next)); }
    let mut top = top.into_iter();
    rows.extend(top.next());
    let movies = fetch(&app, &u, "AND t.kind = 'movie' ORDER BY t.added DESC, t.id DESC LIMIT 24").await?;
    let split = split(&app, &u).await?;
    if !split.iter().any(|l| l.1 != "show") && !movies.is_empty() { rows.push(row("movies", "New movies", js(&movies))); }
    let shows = fetch(&app, &u, "AND t.kind = 'show' ORDER BY t.added DESC, t.id DESC LIMIT 24").await?;
    if !split.iter().any(|l| l.1 != "movie") && !shows.is_empty() { rows.push(row("shows", "New episodes", newest(&app, &shows).await?)); }
    for (id, kind, name) in &split {
        let v = fetch(&app, &u.clone().within(*id), &format!("{} ORDER BY t.added DESC, t.id DESC LIMIT 24", if kind == "mixed" { String::new() } else { format!("AND t.kind = '{kind}'") })).await?; if v.is_empty() { continue; }
        if kind == "movie" { rows.push(row(&format!("movies:{id}"), &format!("New in {name}"), js(&v))); } else { rows.push(row(&format!("{}:{id}", if kind == "mixed" { "mixed" } else { "shows" }), &format!("New in {name}"), newest(&app, &v).await?)); }
    }
    if !soon.is_empty() { rows.push(row("coming", "Coming up", soon)); }
    // What is about this person comes between the rows by genre, so that the page does not turn into one long list of genres.
    let mut below = top.chain(below); rows.extend(below.next()); rows.extend(below.next());
    // Rows by genre appear once there is enough to fill one.
    let mut by: HashMap<String, Vec<i64>> = HashMap::new();
    for (id, g) in &all { for g in serde_json::from_str::<Vec<String>>(g).unwrap_or_default() { by.entry(g).or_default().push(*id); } }
    let mut count: Vec<(String, Vec<i64>)> = by.into_iter().filter(|g| g.1.len() >= 6).collect(); count.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0))); count.truncate(6);
    let mut led: HashSet<i64> = HashSet::new();
    for (n, (g, mut ids)) in count.into_iter().enumerate() {
        // Another order every day and in every row. What leads one row goes to the end of the next ones, or they would all look the same.
        let day = (now() / 86400) * 31 + n as i64 * 257; ids.sort_by_key(|id| ((id * 7919 + day) % 1009, *id)); ids.dedup(); ids.truncate(48);
        let mut c = in_order(&app, &u, &ids).await?;
        c.sort_by_key(|c| led.contains(&c.id)); c.truncate(24); led.extend(c.iter().take(9).map(|c| c.id));
        rows.push(row(&format!("genre:{g}"), &g, js(&c)));
        if n % 2 == 1 { rows.extend(below.next()); }
    }
    rows.extend(below);
    // The hero leads with new things you have not seen that have real artwork.
    let mut hero: Vec<&Card> = movies.iter().chain(&shows).filter(|c| c.seen < c.total && c.backdrop.is_some()).collect();
    hero.sort_by_key(|c| (c.backdrop.as_deref().is_some_and(|b| b.starts_with("frame:")), c.overview.is_empty()));
    let hero: Vec<Value> = hero.into_iter().take(6).map(Card::full).collect();
    let empty = movies.is_empty() && shows.is_empty();
    Ok(Json(json!({ "continue": going, "hero": hero, "rows": rows, "empty": empty, "music": crate::listen::for_home(&app, &u).await? })))
}

/// The libraries this person may open: movies first, then shows, those with both, and music.
async fn libraries(app: &App, u: &User) -> R<Vec<(i64, String, String)>> {
    let all: Vec<(i64, String, String)> = sqlx::query_as("SELECT id, kind, name FROM libraries ORDER BY CASE kind WHEN 'movie' THEN 0 WHEN 'show' THEN 1 WHEN 'mixed' THEN 2 ELSE 3 END, id").fetch_all(&app.db).await?;
    Ok(all.into_iter().filter(|l| u.may_open(l.0)).collect())
}
/// The libraries of movies and shows that get rows of their own, for whoever keeps them separate. One that is alone in its kind does not need that.
async fn split(app: &App, u: &User) -> R<Vec<(i64, String, String)>> {
    if !u.apart { return Ok(vec![]); }
    let all: Vec<_> = libraries(app, u).await?.into_iter().filter(|l| l.1 != "music").collect();
    // One with both shares its movies and shows with every other library, so then each has a row.
    let mixed = all.len() > 1 && all.iter().any(|l| l.1 == "mixed");
    Ok(all.iter().filter(|l| mixed || all.iter().filter(|x| x.1 == l.1).count() > 1).cloned().collect())
}
#[derive(Deserialize)]
pub struct Shelves { /// Set by apps that know libraries with both movies and shows. Older ones get those as two, one for each
    mixed: Option<i64> }
/// What the Browse page shows: one tile for every kind, or for every library when this person keeps them separate.
/// A library with both movies and shows always has its own, and what is in it also counts for the kinds.
pub async fn shelves(State(app): S, u: User, Query(q): Query<Shelves>) -> R<Json<Value>> {
    let all = libraries(&app, &u).await?; let mut out = vec![]; let known = q.mixed == Some(1);
    let has = |k: &str| all.iter().any(|l| l.1 == k);
    let tiles: Vec<(i64, &str, String)> = if u.apart {
        all.iter().flat_map(|(id, kind, name)| if kind == "mixed" && !known { vec![(*id, "movie", format!("{name}: movies")), (*id, "show", format!("{name}: TV shows"))] } else { vec![(*id, kind.as_str(), name.clone())] }).collect()
    } else {
        let mut v = vec![];
        for (k, n) in [("movie", "Movies"), ("show", "TV shows")] { if has(k) || has("mixed") { v.push((0, k, n.to_string())); } }
        if known { v.extend(all.iter().filter(|l| l.1 == "mixed").map(|l| (l.0, "mixed", l.2.clone()))); }
        if has("music") { v.push((0, "music", "Music".into())); }
        v
    };
    for (only, kind, name) in tiles {
        let me = u.clone().within(only);
        let (count, art) = if kind == "music" { crate::listen::shelf(&app, &me).await? } else {
            let of = format!("FROM titles t WHERE {}{}", me.sees(), if kind == "mixed" { String::new() } else { format!(" AND t.kind = '{kind}'") });
            (sqlx::query_scalar(&format!("SELECT COUNT(*) {of}")).fetch_one(&app.db).await?, sqlx::query_as(&format!("SELECT t.poster, t.hue {of} AND t.poster IS NOT NULL ORDER BY t.added DESC, t.id DESC LIMIT 4")).fetch_all(&app.db).await?)
        };
        let count: i64 = count; let art: Vec<(String, Option<i64>)> = art;
        // There are movies only because a library may have both, but it has none.
        if count == 0 && only == 0 && !has(kind) { continue; }
        out.push(json!({ "library": only, "kind": kind, "name": name, "count": count, "art": art.iter().map(|a| &a.0).collect::<Vec<_>>(), "hue": art.iter().find_map(|a| a.1) }));
    }
    // Only then does it make a difference whether they are kept separate.
    let several = has("mixed") || all.iter().any(|l| all.iter().filter(|x| x.1 == l.1).count() > 1);
    Ok(Json(json!({ "items": out, "apart": u.apart, "several": several })))
}

/// Says under each show what is new about it: the last episode, or how many came in the last two weeks.
async fn newest(app: &App, shows: &[Card]) -> R<Vec<Value>> {
    let ids = shows.iter().map(|c| c.id.to_string()).collect::<Vec<_>>().join(",");
    let last: HashMap<i64, (i64, i64, i64)> = sqlx::query_as::<_, (i64, i64, i64, i64, i64)>(&format!("SELECT title_id, season, number, MAX(added * 100000 + season * 100 + number % 100), SUM(added > ?) FROM episodes WHERE title_id IN ({ids}) AND season > 0 GROUP BY title_id")).bind(now() - 14 * 86400).fetch_all(&app.db).await?.into_iter().map(|r| (r.0, (r.1, r.2, r.4))).collect();
    Ok(shows.iter().map(|c| { let mut v = c.json(); if let Some((s, n, new)) = last.get(&c.id) { v["note"] = json!(if *new > 1 { format!("{new} new episodes") } else if let Some(d) = crate::parse::day_of(*s, *n) { d.format("%B %-d").to_string() } else { format!("Season {s}, episode {n}") }); } v }).collect())
}

#[derive(Deserialize)]
#[serde(default)]
pub struct Browse { kind: String, genre: String, sort: String, unwatched: bool, list: bool, offset: i64, limit: i64, /// The first year of ten, like 1990
    decade: i64, /// For `random`: the same number gives the same order, so that parts of the list fit together
    seed: i64, /// "4k", "hd" or "sd"
    quality: String, /// 0 is all of them
    library: i64 }
impl Default for Browse { fn default() -> Self { Browse { kind: String::new(), genre: String::new(), sort: "title".into(), unwatched: false, list: false, offset: 0, limit: 120, decade: 0, seed: 0, quality: String::new(), library: 0 } } }
/// The place of the first title for each letter. Numbers and signs count as "#", and only those in front of the letters do.
pub fn letters<'a>(first: impl Iterator<Item = &'a String>) -> Vec<(char, usize)> {
    let mut l: Vec<(char, usize)> = vec![];
    for (i, s) in first.enumerate() {
        let c = s.chars().next().map(|c| c.to_ascii_uppercase()).filter(char::is_ascii_uppercase).unwrap_or('#');
        if l.iter().all(|x| x.0 != c) && (c != '#' || l.is_empty()) { l.push((c, i)); }
    }
    l
}
pub async fn titles(State(app): S, u: User, Query(q): Query<Browse>) -> R<Json<Value>> {
    let u = u.within(q.library);
    let order = match q.sort.as_str() { "added" => "t.added DESC, t.id DESC", "year" => "t.year DESC, t.sort, t.id", "rating" => "t.rating DESC, t.sort, t.id", "runtime" => "t.runtime IS NULL, t.runtime, t.sort, t.id", "random" if q.seed > 0 => &{ let x = format!("(t.id % 1000003 * {} % 1000003)", q.seed % 1_000_002 + 1); format!("{x} * {x} % 1000003 * {x} % 1000003, t.id") }, "random" => "RANDOM()", _ => "t.sort, t.year, t.id" };
    let mut w = u.sees();
    if q.kind == "movie" || q.kind == "show" { w += &format!(" AND t.kind = '{}'", q.kind); }
    if q.decade > 0 { w += &format!(" AND t.year BETWEEN {} AND {}", q.decade, q.decade.saturating_add(9)); }
    // Films are cropped to different heights, so the width tells what they are.
    if let Some(size) = match q.quality.as_str() { "4k" => Some(">= 2600"), "hd" => Some("BETWEEN 1200 AND 2599"), "sd" => Some("< 1200"), _ => None } { w += &format!(" AND (SELECT json_extract(f.probe, '$.video.width') FROM files f WHERE f.title_id = t.id ORDER BY f.size DESC LIMIT 1) {size}"); }
    if q.list { w += &format!(" AND t.id IN (SELECT title_id FROM mylist WHERE user_id = {})", u.id); }
    w += if q.genre.is_empty() { " AND ?1 = ''" } else { " AND EXISTS (SELECT 1 FROM json_each(t.genres) WHERE value = ?1)" };
    if q.unwatched { w += &format!(" AND CASE t.kind WHEN 'movie' THEN NOT EXISTS (SELECT 1 FROM progress q WHERE q.user_id = {0} AND q.kind = 'movie' AND q.item_id = t.id AND q.watched) ELSE EXISTS (SELECT 1 FROM episodes e WHERE e.title_id = t.id AND e.season > 0 AND NOT EXISTS (SELECT 1 FROM progress q WHERE q.user_id = {0} AND q.kind = 'episode' AND q.item_id = e.id AND q.watched)) END", u.id); }
    // First which ones, then everything about those that are shown: counting episodes for a whole library is what takes the time.
    let all: Vec<(i64, String)> = sqlx::query_as(&format!("SELECT t.id, SUBSTR(t.sort, 1, 1) FROM titles t WHERE {w} ORDER BY {order}")).bind(&q.genre).fetch_all(&app.db).await?;
    let total = all.len(); let page: Vec<i64> = all.iter().skip(q.offset.max(0) as usize).take(q.limit.clamp(1, 500) as usize).map(|t| t.0).collect();
    let items = in_order(&app, &u, &page).await?;
    // Where each letter begins, for jumping through a long library.
    let letters = if q.offset > 0 || q.sort != "title" || total < 60 { vec![] } else { letters(all.iter().map(|t| &t.1)) };
    let genres: Vec<String> = sqlx::query_scalar(&format!("SELECT g.value FROM titles t, json_each(t.genres) g WHERE {} AND (?1 = '' OR t.kind = ?1) GROUP BY g.value ORDER BY COUNT(*) DESC, g.value", u.sees())).bind(&q.kind).fetch_all(&app.db).await?;
    let decades: Vec<i64> = sqlx::query_scalar(&format!("SELECT DISTINCT t.year / 10 * 10 AS d FROM titles t WHERE {} AND (?1 = '' OR t.kind = ?1) AND t.year > 1800 ORDER BY d DESC", u.sees())).bind(&q.kind).fetch_all(&app.db).await?;
    Ok(Json(json!({ "total": total, "items": items.iter().map(Card::json).collect::<Vec<_>>(), "genres": genres, "decades": decades, "letters": letters })))
}

/// An edition named in the file itself (Director's Cut, Extended, ...), without exposing folder paths.
pub(crate) fn edition(path: &str) -> Option<String> {
    let base = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
    // Explicit tag such as `{edition-Director's Cut}` or `[edition-Extended]`.
    static TAG: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)[\[{]edition[-=:\s]+([^\]}]+)[\]}]").unwrap());
    if let Some(c) = TAG.captures(stem) {
        let s = c[1].replace(['.', '_'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
        let s: String = s.chars().take(40).collect();
        if !s.is_empty() { return Some(s); }
    }
    let clean = format!(" {} ", stem.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else if matches!(c, '\'' | '’') { '\'' } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "));
    let no_apos = clean.replace('\'', "");
    const KNOWN: &[(&str, &str)] = &[
        ("directors cut", "Director's Cut"), ("director cut", "Director's Cut"),
        ("extended cut", "Extended"), ("extended edition", "Extended"), ("extended", "Extended"),
        ("theatrical cut", "Theatrical"), ("theatrical edition", "Theatrical"), ("theatrical", "Theatrical"),
        ("final cut", "Final Cut"), ("ultimate cut", "Ultimate Cut"), ("ultimate edition", "Ultimate Edition"),
        ("special edition", "Special Edition"), ("collectors edition", "Collector's Edition"),
        ("unrated cut", "Unrated"), ("unrated edition", "Unrated"), ("unrated", "Unrated"),
        ("assembly cut", "Assembly Cut"), ("open matte", "Open Matte"), ("imax enhanced", "IMAX"), ("imax", "IMAX"),
        ("remastered", "Remastered"), ("uncut", "Uncut"), ("criterion", "Criterion"), ("redux", "Redux"), ("workprint", "Workprint"), ("3d", "3D"),
    ];
    KNOWN.iter().find_map(|(k, label)| no_apos.contains(&format!(" {k} ")).then(|| (*label).to_string()))
}

pub async fn title(State(app): S, u: User, Path(id): Path<i64>) -> R<Json<Value>> {
    let c = fetch(&app, &u, &format!("AND t.id = {id}")).await?.into_iter().next().ok_or_else(E::not_found)?;
    let (people, tagline, state): (String, String, String) = sqlx::query_as("SELECT people, tagline, state FROM titles WHERE id = ?").bind(id).fetch_one(&app.db).await?;
    let mut v = c.full();
    v["people"] = list(&people); v["tagline"] = json!(tagline); v["state"] = json!(state);
    v["listed"] = json!(sqlx::query_scalar::<_, i64>("SELECT EXISTS (SELECT 1 FROM mylist WHERE user_id = ? AND title_id = ?)").bind(u.id).bind(id).fetch_one(&app.db).await? == 1);
    let files: Vec<(i64, Option<i64>, String, i64, f64, String)> = sqlx::query_as("SELECT id, episode_id, path, size, duration, probe FROM files WHERE title_id = ? ORDER BY size DESC, id ASC").bind(id).fetch_all(&app.db).await?;
    let info = |(fid, _, path, size, dur, probe): &(i64, Option<i64>, String, i64, f64, String)| {
        let p: Probe = serde_json::from_str(probe).unwrap_or_default();
        let mut f = json!({ "id": fid, "size": size, "duration": dur, "video": p.video, "audio": p.audio, "subs": p.subs });
        if let Some(ed) = edition(path) { f["edition"] = json!(ed); }
        // Folder names can be private; only the owner sees them.
        if u.admin { f["path"] = json!(path); }
        f
    };
    if c.kind == "movie" {
        v["files"] = json!(files.iter().map(info).collect::<Vec<_>>());
        if c.runtime.is_none() { v["runtime"] = json!(files.first().map(|f| (f.4 / 60.0).round() as i64)); }
        v["position"] = json!(c.position.unwrap_or(0.0));
    } else {
        let mut by_ep: HashMap<i64, Vec<Value>> = HashMap::new();
        for f in &files { if let Some(eid) = f.1 { by_ep.entry(eid).or_default().push(info(f)); } }
        let ep_json = |e: &Ep| {
            let mut j = e.json();
            if let Some(list) = by_ep.get(&e.id) && list.len() > 1 { j["files"] = json!(list); }
            j
        };
        let mut eps = episodes(&app, u.id, &[id]).await?; let daily = !dailies(&app, &[id]).await?.is_empty();
        v["next"] = json!(up_next(&eps, daily).map(ep_json));
        if daily { eps.sort_by_key(|e| (e.season == 0, std::cmp::Reverse((e.season, e.number)))); }
        v["episodes"] = json!(eps.iter().map(ep_json).collect::<Vec<_>>());
        v["files"] = json!(files.iter().take(1).map(info).collect::<Vec<_>>());
        let (coming, over) = crate::soon::of(&app, id).await?; v["coming"] = json!(coming); v["over"] = json!(over);
        // Where to ask for the seasons that are not here.
        if crate::requests::asks(&app, &u)["show"] == true {
            let (p, pid): (Option<String>, Option<String>) = sqlx::query_as("SELECT provider, provider_id FROM titles WHERE id = ?").bind(id).fetch_one(&app.db).await?;
            v["find"] = json!(match (p.as_deref(), pid) { (Some("tmdb"), Some(i)) => Some(i), (Some("tvmaze"), Some(i)) => Some(format!("maze-{i}")), _ => None });
        }
    }
    let set = crate::collections::of_title(&app, &u, id).await?;
    // What the collection row already shows is not offered again below it.
    let shown: HashSet<i64> = set.as_ref().and_then(|s| s["items"].as_array()).into_iter().flatten().filter_map(|i| i["id"].as_i64()).collect();
    v["similar"] = json!(crate::picks::similar(&app, &u, id, &shown).await?.iter().map(Card::json).collect::<Vec<_>>());
    v["showings"] = json!(crate::soon::on_tv(&app, &u, &c.kind, &c.title, c.year).await?);
    v["thumb"] = json!(crate::picks::thumbed(&app, &u, id).await?);
    v["collection"] = json!(set);
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct Listed { listed: bool }
/// Whether something is here and for this person. `what` is the column the number belongs to.
pub(crate) async fn seen(app: &App, u: &User, what: &str, id: i64) -> R<()> {
    let n: i64 = sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM titles t WHERE {what} = ?1 AND {})", u.sees())).bind(id).fetch_one(&app.db).await?;
    if n == 1 { Ok(()) } else { Err(E::not_found()) }
}
pub async fn set_listed(State(app): S, u: User, Path(id): Path<i64>, Json(b): Json<Listed>) -> R<Json<Value>> {
    if b.listed { seen(&app, &u, "t.id", id).await?; }
    let q = if b.listed { "INSERT OR IGNORE INTO mylist VALUES (?, ?, ?)" } else { "DELETE FROM mylist WHERE user_id = ? AND title_id = ? AND ? > 0" };
    sqlx::query(q).bind(u.id).bind(id).bind(now()).execute(&app.db).await?;
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Watched { kind: String, id: i64, season: Option<i64>, watched: bool }
pub async fn set_watched(State(app): S, u: User, Json(b): Json<Watched>) -> R<Json<Value>> {
    let (kind, ids): (&str, Vec<i64>) = match b.kind.as_str() {
        "movie" => { seen(&app, &u, "t.kind = 'movie' AND t.id", b.id).await?; ("movie", vec![b.id]) }
        "episode" => { seen(&app, &u, "t.id = (SELECT title_id FROM episodes WHERE id = ?1) AND ?1", b.id).await?; ("episode", vec![b.id]) }
        "show" => { seen(&app, &u, "t.id", b.id).await?; ("episode", sqlx::query_scalar("SELECT id FROM episodes WHERE title_id = ?1 AND (season = ?2 OR (?2 IS NULL AND season > 0)) ORDER BY season, number").bind(b.id).bind(b.season).fetch_all(&app.db).await?) }
        _ => return Err(E::bad("Unknown item.")),
    };
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    for id in ids {
        if b.watched { sqlx::query("INSERT INTO progress (user_id, kind, item_id, position, watched, updated) VALUES (?,?,?,0,1,?) ON CONFLICT DO UPDATE SET position = 0, watched = 1, updated = excluded.updated").bind(u.id).bind(kind).bind(id).bind(now()).execute(&mut *tx).await?; }
        else { sqlx::query("DELETE FROM progress WHERE user_id = ? AND kind = ? AND item_id = ?").bind(u.id).bind(kind).bind(id).execute(&mut *tx).await?; }
    }
    tx.commit().await?;
    Ok(Json(json!({})))
}
pub async fn save_progress(app: &App, user: i64, kind: &str, id: i64, position: f64, duration: f64, over: Option<f64>) -> R<()> {
    if duration <= 0.0 || !position.is_finite() { return Ok(()); }
    // Whoever got to the names has seen it.
    let done = position / duration >= DONE || over.is_some_and(|t| position >= t);
    // Opening something for a few seconds should not put it in Continue watching.
    let pos = if done || position < 15.0_f64.min(duration * 0.05) { 0.0 } else { position };
    if pos == 0.0 && !done { return Ok(()); }
    sqlx::query("INSERT INTO progress (user_id, kind, item_id, position, duration, watched, updated) VALUES (?,?,?,?,?,?,?) ON CONFLICT DO UPDATE SET position = excluded.position, duration = excluded.duration, watched = MAX(watched, excluded.watched), updated = excluded.updated")
        .bind(user).bind(kind).bind(id).bind(pos).bind(duration).bind(done).bind(now()).execute(&app.db).await?;
    Ok(())
}

/// Takes a title out of Continue watching. What was watched stays as it is, and playing it brings it back.
pub async fn pass(State(app): S, u: User, Path(id): Path<i64>) -> R<Json<Value>> {
    fetch(&app, &u, &format!("AND t.id = {id}")).await?.first().ok_or_else(E::not_found)?;
    sqlx::query("INSERT INTO passed VALUES (?,?,?) ON CONFLICT DO UPDATE SET at = excluded.at").bind(u.id).bind(id).bind(now()).execute(&app.db).await?;
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Late { kind: String, id: i64, position: f64, duration: f64, /// When that was, by the phone's clock
    at: f64 }
/// What was watched without the server, from a phone that was away. Whatever is newer stays.
pub async fn late(State(app): S, u: User, Json(b): Json<Vec<Late>>) -> R<Json<Value>> {
    for l in b.iter().take(500) {
        let col = match l.kind.as_str() { "movie" => "t.kind = 'movie' AND t.id", "episode" => "e.id", _ => continue };
        let there: Option<i64> = sqlx::query_scalar(&format!("SELECT t.id FROM titles t LEFT JOIN episodes e ON e.title_id = t.id WHERE {col} = ? AND {} LIMIT 1", u.sees())).bind(l.id).fetch_optional(&app.db).await?;
        if there.is_none() { continue; }
        let was: Option<i64> = sqlx::query_scalar("SELECT updated FROM progress WHERE user_id = ? AND kind = ? AND item_id = ?").bind(u.id).bind(&l.kind).bind(l.id).fetch_optional(&app.db).await?;
        let at = (l.at as i64).clamp(0, now()); if was.is_some_and(|w| w >= at) { continue; }
        save_progress(&app, u.id, &l.kind, l.id, l.position, l.duration, None).await?;
        sqlx::query("UPDATE progress SET updated = ? WHERE user_id = ? AND kind = ? AND item_id = ? AND updated >= ?").bind(at).bind(u.id).bind(&l.kind).bind(l.id).bind(now() - 5).execute(&app.db).await?;
    }
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
pub struct Search { q: String }
pub async fn search(State(app): S, u: User, Query(q): Query<Search>) -> R<Json<Value>> {
    if crate::parse::fold(&q.q).is_empty() { return Ok(Json(json!({ "titles": [], "episodes": [], "channels": [], "programmes": [], "music": null }))); }
    let hits = crate::search::find(&app, &u, &q.q).await?;
    let titles = in_order(&app, &u, &hits.titles).await?;
    let eps: Vec<Value> = if hits.episodes.is_empty() { vec![] } else {
        let at: HashMap<i64, usize> = hits.episodes.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let ids = hits.episodes.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let mut rows: Vec<(i64, i64, i64, i64, String, String, Option<String>, Option<i64>)> = sqlx::query_as(&format!(
            "SELECT e.id, e.title_id, e.season, e.number, e.name, t.title, e.still, (SELECT id FROM files WHERE episode_id = e.id ORDER BY size DESC, id ASC LIMIT 1) FROM episodes e JOIN titles t ON t.id = e.title_id WHERE {} AND e.id IN ({ids})",
            u.sees()
        )).fetch_all(&app.db).await?;
        rows.sort_by_key(|r| at.get(&r.0).copied());
        rows.into_iter().map(|(id, t, s, n, name, show, still, file)| json!({ "id": id, "titleId": t, "season": s, "number": n, "name": crate::parse::called(&name, s, n), "show": show, "still": still.or_else(|| file.map(|f| format!("frame:{f}"))).unwrap_or_default() })).collect()
    };
    let (channels, programmes) = if u.live().is_ok() { crate::live::search(&app, &q.q).await? } else { (json!([]), json!([])) };
    Ok(Json(json!({ "titles": titles.iter().map(Card::json).collect::<Vec<_>>(), "episodes": eps,
        "channels": channels, "programmes": programmes, "music": crate::listen::search(&app, &u, &q.q).await? })))
}

#[cfg(test)]
mod tests {
    #[test]
    fn letters_begin_where_their_first_title_is() {
        let l: Vec<String> = ["1", "3", "a", "a", "c", "z", "é"].iter().map(|s| s.to_string()).collect();
        assert_eq!(super::letters(l.iter()), vec![('#', 0), ('A', 2), ('C', 4), ('Z', 5)]);
    }
    #[test]
    fn edition_from_filename_ignores_folder_path() {
        assert_eq!(super::edition("/private/directors-cut/Alien (1979).mkv"), None);
        assert_eq!(super::edition("/movies/Alien (1979) - Director's Cut.mkv").as_deref(), Some("Director's Cut"));
        assert_eq!(super::edition("/movies/LOTR.2001.Extended.2160p.mkv").as_deref(), Some("Extended"));
        assert_eq!(super::edition("/movies/Blade Runner (1982) {edition-Final Cut}.mkv").as_deref(), Some("Final Cut"));
        assert_eq!(super::edition("/movies/Dune.2021.IMAX.2160p.mkv").as_deref(), Some("IMAX"));
    }
}
