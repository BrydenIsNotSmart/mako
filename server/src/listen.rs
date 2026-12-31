//! Listening: what a music library shows, what plays after what, and the sound itself.
//! A player opens a key once and gets every song with it, so it can fetch the next one before this one ends.
use std::{collections::{HashMap, HashSet}, path::PathBuf, process::Stdio, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering::Relaxed}}, time::{Duration, Instant}};

use axum::{Json, body::Body, extract::{Path as P, Query, Request, State}, http::{StatusCode, header}, response::{IntoResponse, Response}};
use rand::Rng;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::FromRow;
use tokio::{io::{AsyncReadExt, AsyncSeekExt}, process::Command};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::{app::{App, E, R, S, now, random_id}, auth::{Admin, Origin, User}, images, music::{self, key}, parse::fold, playlists, stream};

/* ---------- What there is ---------- */

/// SQL that keeps a query to what this person may hear. `t` is the alias of a table with a library.
fn hears(u: &User, t: &str) -> String {
    let all = match u.libs() { Some(l) if !u.admin => format!("{t}.library_id IN ({})", l.iter().map(i64::to_string).collect::<Vec<_>>().join(",")), _ => "1".into() };
    if u.only > 0 { format!("{all} AND {t}.library_id = {}", u.only) } else { all }
}
/// Songs with strong words stay away from those who may not see films for grown-ups.
pub fn clean(u: &User) -> bool { !u.admin && u.max_age.is_some_and(|a| a < 17) }
fn sees_track(u: &User) -> String { format!("{}{}", hears(u, "k"), if clean(u) { " AND NOT k.explicit" } else { "" }) }
pub fn sees_album(u: &User) -> String { format!("{}{}", hears(u, "a"), if clean(u) { " AND EXISTS (SELECT 1 FROM tracks x WHERE x.album_id = a.id AND NOT x.explicit)" } else { "" }) }
pub fn sees_artist(u: &User) -> String { format!("{}{}", hears(u, "m"), if clean(u) { " AND EXISTS (SELECT 1 FROM tracks x JOIN albums y ON y.id = x.album_id WHERE y.artist_id = m.id AND NOT x.explicit)" } else { "" }) }

#[derive(FromRow, Clone)]
struct Artist { id: i64, name: String, image: Option<String>, hue: Option<i64>, albums: i64, liked: bool }
impl Artist { fn json(&self) -> Value { json!({ "id": self.id, "name": self.name, "image": self.image, "hue": self.hue, "albums": self.albums, "liked": self.liked }) } }
#[derive(FromRow, Clone)]
struct Album { id: i64, title: String, artist: String, artist_id: i64, year: Option<i64>, cover: Option<String>, hue: Option<i64>, kind: String, songs: i64, liked: bool }
impl Album { fn json(&self) -> Value { json!({ "id": self.id, "title": self.title, "artist": self.artist, "artistId": self.artist_id, "year": self.year, "cover": self.cover, "hue": self.hue, "kind": self.kind, "songs": self.songs, "liked": self.liked }) } }
#[derive(FromRow, Clone)]
pub struct Track { pub id: i64, title: String, artist: String, artist_id: Option<i64>, album: String, album_id: i64, by: String, cover: Option<String>, hue: Option<i64>, disc: i64, number: i64, duration: f64, format: String, kbps: i64, rate: i64, bits: i64, gain: Option<f64>, explicit: bool, liked: bool, plays: i64, #[sqlx(default)] entry: Option<i64> }
impl Track {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "title": self.title, "artist": self.artist, "artistId": self.artist_id, "album": self.album, "albumId": self.album_id, "by": self.by, "cover": self.cover, "hue": self.hue, "disc": self.disc, "number": self.number, "duration": self.duration,
            "format": self.format, "kbps": self.kbps, "rate": self.rate, "bits": self.bits, "gain": self.gain.unwrap_or(0.0), "explicit": self.explicit, "liked": self.liked, "plays": self.plays, "entry": self.entry })
    }
}
fn js(v: &[Track]) -> Vec<Value> { v.iter().map(Track::json).collect() }
fn liked(u: &User, kind: &str, id: &str) -> String { format!("EXISTS (SELECT 1 FROM hearts h WHERE h.user_id = {} AND h.kind = '{kind}' AND h.item_id = {id})", u.id) }
async fn artists(app: &App, u: &User, tail: &str) -> R<Vec<Artist>> { Ok(sqlx::query_as(&format!("SELECT m.id, m.name, m.image, m.hue, (SELECT COUNT(*) FROM albums x WHERE x.artist_id = m.id) AS albums, {} AS liked FROM music_artists m WHERE {} {tail}", liked(u, "artist", "m.id"), sees_artist(u))).fetch_all(&app.db).await?) }
fn album_sql(u: &User) -> String { format!("SELECT a.id, a.title, m.name AS artist, a.artist_id, a.year, a.cover, a.hue, a.kind, (SELECT COUNT(*) FROM tracks x WHERE x.album_id = a.id) AS songs, {} AS liked FROM albums a JOIN music_artists m ON m.id = a.artist_id", liked(u, "album", "a.id")) }
async fn albums(app: &App, u: &User, tail: &str) -> R<Vec<Album>> { Ok(sqlx::query_as(&format!("{} WHERE {} {tail}", album_sql(u), sees_album(u))).fetch_all(&app.db).await?) }
fn track_sql(u: &User, more: &str) -> String {
    // The first name between the bars of `people` is who a song is by. That can be somebody else than the album's artist.
    format!("SELECT k.id, k.title, k.artist, (SELECT z.id FROM music_artists z WHERE z.library_id = k.library_id AND z.key = SUBSTR(k.people, 2, INSTR(SUBSTR(k.people, 2), '|') - 1)) AS artist_id, a.title AS album, k.album_id, m.name AS by, a.cover, a.hue, k.disc, k.number, k.duration, k.format, k.kbps, k.rate, k.bits, k.gain, k.explicit,
        {} AS liked, (SELECT COUNT(*) FROM spins s WHERE s.track_id = k.id AND s.user_id = {}) AS plays{more} FROM tracks k JOIN albums a ON a.id = k.album_id JOIN music_artists m ON m.id = a.artist_id", liked(u, "track", "k.id"), u.id)
}
async fn tracks(app: &App, u: &User, tail: &str) -> R<Vec<Track>> { Ok(sqlx::query_as(&format!("{} WHERE {} {tail}", track_sql(u, ""), sees_track(u))).fetch_all(&app.db).await?) }
fn ids(v: impl IntoIterator<Item = i64>) -> String { v.into_iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",") }
fn list(s: &str) -> Vec<String> { serde_json::from_str(s).unwrap_or_default() }
const ORDER: &str = "ORDER BY a.year, a.sort, a.id, k.disc, k.number, k.sort, k.id";

/// What an artist here is called, and their number at MusicBrainz when that is known.
pub async fn name_of(app: &App, u: &User, id: i64) -> anyhow::Result<Option<(String, Option<String>)>> { Ok(sqlx::query_as(&format!("SELECT m.name, m.mbid FROM music_artists m WHERE m.id = ? AND {}", sees_artist(u))).bind(id).fetch_optional(&app.db).await?) }
pub async fn has(app: &App, u: &User) -> R<bool> { Ok(sqlx::query_scalar::<_, i64>(&format!("SELECT EXISTS (SELECT 1 FROM libraries l WHERE l.kind = 'music' AND {})", hears(u, "l").replace("l.library_id", "l.id"))).fetch_one(&app.db).await? == 1) }

#[derive(Deserialize)]
pub struct In { /// 0 is all of them
    #[serde(default)] library: i64 }
/// The front page. Rows that would be empty are left out.
pub async fn front(State(app): S, u: User, Query(q): Query<In>) -> R<Json<Value>> {
    let u = u.within(q.library);
    let (me, t) = (u.id, now()); let mut rows = vec![]; let row = |id: &str, title: &str, kind: &str, items: Vec<Value>| json!({ "id": id, "title": title, "kind": kind, "items": items });
    let count = |sql: String| { let db = app.db.clone(); async move { sqlx::query_scalar::<_, i64>(&sql).fetch_one(&db).await } };
    let (na, nb, nt) = tokio::try_join!(count(format!("SELECT COUNT(*) FROM music_artists m WHERE {}", sees_artist(&u))), count(format!("SELECT COUNT(*) FROM albums a WHERE {}", sees_album(&u))), count(format!("SELECT COUNT(*) FROM tracks k WHERE k.album_id IS NOT NULL AND {}", sees_track(&u))))?;
    let covers = |v: Vec<Album>| v.iter().map(Album::json).collect::<Vec<_>>();
    let again = albums(&app, &u, &format!("AND a.id IN (SELECT k.album_id FROM spins s JOIN tracks k ON k.id = s.track_id WHERE s.user_id = {me}) ORDER BY (SELECT MAX(s.at) FROM spins s JOIN tracks k ON k.id = s.track_id WHERE s.user_id = {me} AND k.album_id = a.id) DESC LIMIT 20")).await?;
    let new = albums(&app, &u, "ORDER BY a.added DESC, a.id DESC LIMIT 24").await?;
    let fans = artists(&app, &u, &format!("AND m.name != '{}' AND m.id IN (SELECT a.artist_id FROM spins s JOIN tracks k ON k.id = s.track_id JOIN albums a ON a.id = k.album_id WHERE s.user_id = {me} AND s.at > {}) ORDER BY (SELECT COUNT(*) FROM spins s JOIN tracks k ON k.id = s.track_id JOIN albums a ON a.id = k.album_id WHERE s.user_id = {me} AND a.artist_id = m.id AND s.at > {1}) DESC LIMIT 12", music::VARIOUS, t - 120 * 86400)).await?;
    if !again.is_empty() { rows.push(row("again", "Jump back in", "album", covers(again))); }
    if fans.len() > 1 { rows.push(row("mixes", "Made for you", "mix", fans.iter().take(8).map(|a| json!({ "from": format!("radio-artist:{}", a.id), "title": format!("{} mix", a.name), "note": "And others like it", "image": a.image, "hue": a.hue })).collect())); }
    if !new.is_empty() { rows.push(row("new", "New in your library", "album", covers(new))); }
    let top = tracks(&app, &u, &format!("AND k.id IN (SELECT track_id FROM spins WHERE user_id = {me} AND at > {0}) ORDER BY (SELECT COUNT(*) FROM spins s WHERE s.user_id = {me} AND s.track_id = k.id AND s.at > {0}) DESC, k.id LIMIT 12", t - 60 * 86400)).await?;
    if top.len() > 3 { rows.push(row("top", "On repeat", "track", js(&top))); }
    if fans.len() > 1 { rows.push(row("artists", "Your artists", "artist", fans.iter().map(Artist::json).collect())); }
    let hearts = albums(&app, &u, &format!("AND {} ORDER BY RANDOM() LIMIT 20", liked(&u, "album", "a.id"))).await?;
    if !hearts.is_empty() { rows.push(row("liked", "Albums you like", "album", covers(hearts))); }
    let long = albums(&app, &u, &format!("AND a.id IN (SELECT k.album_id FROM spins s JOIN tracks k ON k.id = s.track_id WHERE s.user_id = {me} GROUP BY k.album_id HAVING COUNT(*) > 3 AND MAX(s.at) < {}) ORDER BY RANDOM() LIMIT 20", t - 90 * 86400)).await?;
    if long.len() > 2 { rows.push(row("long", "It has been a while", "album", covers(long))); }
    // The same ones all day.
    let never = albums(&app, &u, &format!("AND NOT EXISTS (SELECT 1 FROM spins s JOIN tracks k ON k.id = s.track_id WHERE s.user_id = {me} AND k.album_id = a.id) ORDER BY (a.id * 7919 + {}) % 1009 LIMIT 20", t / 86400 * 31)).await?;
    if nb > 24 && never.len() > 2 { rows.push(row("never", "You have not played these yet", "album", covers(never))); }
    Ok(Json(json!({ "counts": { "artists": na, "albums": nb, "tracks": nt }, "rows": rows, "genres": genres(&app, &u).await? })))
}
/// Every genre with how many albums it has and the cover of one, no two alike as far as that goes.
async fn genres(app: &App, u: &User) -> R<Vec<Value>> {
    let v: Vec<(String, i64, i64, String, Option<i64>)> = sqlx::query_as(&format!("SELECT g.value, COUNT(*) OVER (PARTITION BY g.value COLLATE NOCASE), a.id, COALESCE(a.cover, ''), a.hue FROM albums a, json_each(a.genres) g WHERE {} ORDER BY 2 DESC, g.value COLLATE NOCASE, a.added DESC", sees_album(u))).fetch_all(&app.db).await?;
    let mut out: Vec<Value> = vec![]; let mut used: HashSet<String> = HashSet::new(); let mut at = String::new();
    for (g, n, _, cover, hue) in v {
        let k = g.to_lowercase(); if k != at { if out.len() >= 60 { break; } at = k; out.push(json!({ "name": g, "albums": n, "cover": null, "hue": hue })); }
        let o = out.last_mut().unwrap(); if o["cover"].is_null() && !cover.is_empty() && used.insert(cover.clone()) { o["cover"] = json!(cover); o["hue"] = json!(hue); }
    }
    Ok(out)
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Browse { sort: String, genre: String, liked: bool, decade: i64, offset: i64, limit: i64, library: i64 }
impl Browse { fn page(&self) -> String { format!("LIMIT {} OFFSET {}", if self.limit > 0 { self.limit.min(500) } else { 120 }, self.offset.max(0)) } }
/// `?` in a genre's place would need a bind in every query here, so its quotes are doubled instead.
fn quoted(s: &str) -> String { format!("'{}'", s.replace('\0', "").replace('\'', "''")) }
async fn letters(app: &App, sql: &str) -> R<Vec<(char, usize)>> { Ok(crate::catalog::letters(sqlx::query_scalar::<_, String>(sql).fetch_all(&app.db).await?.iter())) }
fn genre_is(g: &str) -> String { if g.is_empty() { String::new() } else { format!(" AND EXISTS (SELECT 1 FROM json_each(a.genres) WHERE value = {} COLLATE NOCASE)", quoted(g)) } }

pub async fn all_albums(State(app): S, u: User, Query(q): Query<Browse>) -> R<Json<Value>> {
    let u = u.within(q.library);
    let order = match q.sort.as_str() { "artist" => "m.sort, a.year, a.sort", "year" => "a.year IS NULL, a.year DESC, a.sort", "added" => "a.added DESC, a.id DESC", "random" => "RANDOM()", "played" => &format!("(SELECT COUNT(*) FROM spins s JOIN tracks k ON k.id = s.track_id WHERE s.user_id = {} AND k.album_id = a.id) DESC, a.sort", u.id), _ => "a.sort, a.year" };
    let mut w = genre_is(&q.genre); if q.liked { w += &format!(" AND {}", liked(&u, "album", "a.id")); } if q.decade > 0 { w += &format!(" AND a.year BETWEEN {} AND {}", q.decade, q.decade.saturating_add(9)); }
    let from = format!("FROM albums a JOIN music_artists m ON m.id = a.artist_id WHERE {} {w}", sees_album(&u));
    let total: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) {from}")).fetch_one(&app.db).await?;
    let by = match q.sort.as_str() { "" | "title" => "a.sort", "artist" => "m.sort", _ => "" };
    let letters = if by.is_empty() || total < 60 || q.offset > 0 { vec![] } else { letters(&app, &format!("SELECT SUBSTR({by}, 1, 1) {from} ORDER BY {order}")).await? };
    let decades: Vec<i64> = sqlx::query_scalar(&format!("SELECT DISTINCT a.year / 10 * 10 AS d FROM albums a WHERE {} AND a.year > 1800 ORDER BY d DESC", sees_album(&u))).fetch_all(&app.db).await?;
    let names: Vec<Value> = genres(&app, &u).await?.into_iter().map(|g| g["name"].clone()).collect();
    Ok(Json(json!({ "total": total, "items": albums(&app, &u, &format!("{w} ORDER BY {order} {}", q.page())).await?.iter().map(Album::json).collect::<Vec<_>>(), "letters": letters, "genres": names, "decades": decades })))
}
pub async fn all_artists(State(app): S, u: User, Query(q): Query<Browse>) -> R<Json<Value>> {
    let u = u.within(q.library);
    let order = match q.sort.as_str() { "added" => "m.added DESC, m.id DESC", "random" => "RANDOM()", "played" => &format!("(SELECT COUNT(*) FROM spins s JOIN tracks k ON k.id = s.track_id JOIN albums a ON a.id = k.album_id WHERE s.user_id = {} AND a.artist_id = m.id) DESC, m.sort", u.id), _ => "m.sort" };
    let mut w = String::new(); if q.liked { w += &format!(" AND {}", liked(&u, "artist", "m.id")); } if !q.genre.is_empty() { w += &format!(" AND EXISTS (SELECT 1 FROM albums a WHERE a.artist_id = m.id{})", genre_is(&q.genre)); }
    let from = format!("FROM music_artists m WHERE {} {w}", sees_artist(&u)); let total: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) {from}")).fetch_one(&app.db).await?;
    let letters = if !matches!(q.sort.as_str(), "" | "title") || total < 60 || q.offset > 0 { vec![] } else { letters(&app, &format!("SELECT SUBSTR(m.sort, 1, 1) {from} ORDER BY m.sort")).await? };
    Ok(Json(json!({ "total": total, "items": artists(&app, &u, &format!("{w} ORDER BY {order} {}", q.page())).await?.iter().map(Artist::json).collect::<Vec<_>>(), "letters": letters })))
}
pub async fn all_tracks(State(app): S, u: User, Query(q): Query<Browse>) -> R<Json<Value>> {
    let u = u.within(q.library);
    let order = match q.sort.as_str() { "artist" => "m.sort, a.year, a.sort, k.disc, k.number", "album" => "a.sort, a.id, k.disc, k.number", "added" => "k.added DESC, k.album_id, k.disc, k.number", "played" => "plays DESC, k.sort", "duration" => "k.duration, k.sort", "random" => "RANDOM()", "liked" => &format!("(SELECT added FROM hearts WHERE user_id = {} AND kind = 'track' AND item_id = k.id) DESC, k.sort", u.id), _ => "k.sort, k.id" };
    let mut w = genre_is(&q.genre); if q.liked { w += &format!(" AND {}", liked(&u, "track", "k.id")); } if q.decade > 0 { w += &format!(" AND a.year BETWEEN {} AND {}", q.decade, q.decade.saturating_add(9)); }
    let from = format!("FROM tracks k JOIN albums a ON a.id = k.album_id WHERE {} {w}", sees_track(&u)); let (total, secs): (i64, f64) = sqlx::query_as(&format!("SELECT COUNT(*), COALESCE(SUM(k.duration), 0.0) {from}")).fetch_one(&app.db).await?;
    let letters = if !matches!(q.sort.as_str(), "" | "title") || total < 60 || q.offset > 0 { vec![] } else { letters(&app, &format!("SELECT SUBSTR(k.sort, 1, 1) {from} ORDER BY k.sort, k.id")).await? };
    Ok(Json(json!({ "total": total, "duration": secs, "items": js(&tracks(&app, &u, &format!("{w} ORDER BY {order} {}", q.page())).await?), "letters": letters })))
}

pub async fn artist(State(app): S, u: User, P(id): P<i64>) -> R<Json<Value>> {
    let a = artists(&app, &u, &format!("AND m.id = {id}")).await?.into_iter().next().ok_or_else(E::not_found)?;
    let (k, bio, related, popular): (String, String, String, String) = sqlx::query_as("SELECT key, bio, related, popular FROM music_artists WHERE id = ?").bind(id).fetch_one(&app.db).await?;
    let own = albums(&app, &u, &format!("AND a.artist_id = {id} ORDER BY a.year IS NULL, a.year DESC, a.sort")).await?;
    let on = quoted(&format!("%|{}|%", k.replace(['%', '_'], " ")));
    let appears = albums(&app, &u, &format!("AND a.artist_id != {id} AND EXISTS (SELECT 1 FROM tracks k WHERE k.album_id = a.id AND k.people LIKE {on}) ORDER BY a.year DESC, a.sort LIMIT 40")).await?;
    let names = list(&related).iter().map(|n| quoted(&key(n))).collect::<Vec<_>>().join(",");
    let similar = if names.is_empty() { vec![] } else { let mut v = artists(&app, &u, &format!("AND m.id != {id} AND m.key IN ({names}) ORDER BY m.sort")).await?; let order: Vec<String> = list(&related).iter().map(|n| key(n)).collect(); v.sort_by_key(|x| order.iter().position(|o| *o == key(&x.name))); let mut seen = HashSet::new(); v.retain(|x| seen.insert(key(&x.name))); v };
    let mut v = a.json(); let top = best(&app, &u, id, &on, &list(&popular)).await?;
    let (songs, secs): (i64, f64) = sqlx::query_as(&format!("SELECT COUNT(*), COALESCE(SUM(k.duration), 0.0) FROM tracks k JOIN albums a ON a.id = k.album_id WHERE a.artist_id = {id} AND {}", sees_track(&u))).fetch_one(&app.db).await?;
    v["bio"] = json!(bio); v["discography"] = json!(own.iter().map(Album::json).collect::<Vec<_>>()); v["appears"] = json!(appears.iter().map(Album::json).collect::<Vec<_>>()); v["similar"] = json!(similar.iter().take(20).map(Artist::json).collect::<Vec<_>>());
    v["popular"] = json!(js(&top)); v["songs"] = json!(songs); v["duration"] = json!(secs);
    // Where Discover has them, to ask for more.
    if crate::requests::asks(&app, &u)["music"] == true && a.name != music::VARIOUS && a.name != "Unknown artist" { v["find"] = json!(format!("mako-{id}")); }
    Ok(Json(v))
}
/// An artist's best-known songs that are here, else those that are played most.
async fn best(app: &App, u: &User, id: i64, on: &str, popular: &[String]) -> R<Vec<Track>> {
    let all = tracks(app, u, &format!("AND (a.artist_id = {id} OR k.people LIKE {on}) ORDER BY plays DESC, a.kind = 'compilation', a.year, k.disc, k.number LIMIT 3000")).await?;
    let mut by: HashMap<String, &Track> = HashMap::new(); for t in &all { by.entry(music::plain(&t.title)).or_insert(t); }
    let mut out: Vec<Track> = vec![]; let mut had: HashSet<i64> = HashSet::new();
    for p in popular { if let Some(t) = by.get(p) && had.insert(t.id) { out.push((*t).clone()); } if out.len() >= 10 { return Ok(out); } }
    for t in all.iter().filter(|t| t.plays > 0) { if out.len() >= 10 { break; } if had.insert(t.id) { out.push(t.clone()); } }
    Ok(out)
}
pub async fn album(State(app): S, u: User, P(id): P<i64>) -> R<Json<Value>> {
    let a = albums(&app, &u, &format!("AND a.id = {id}")).await?.into_iter().next().ok_or_else(E::not_found)?;
    let (genres, label, added): (String, String, i64) = sqlx::query_as("SELECT genres, label, added FROM albums WHERE id = ?").bind(id).fetch_one(&app.db).await?;
    let songs = tracks(&app, &u, &format!("AND k.album_id = {id} ORDER BY k.disc, k.number, k.sort, k.id")).await?;
    let more = if a.artist == music::VARIOUS { vec![] } else { albums(&app, &u, &format!("AND a.artist_id = {} AND a.id != {id} ORDER BY a.year IS NULL, a.year DESC, a.sort LIMIT 30", a.artist_id)).await? };
    let mut v = a.json(); v["genres"] = json!(list(&genres)); v["label"] = json!(label); v["added"] = json!(added); v["duration"] = json!(songs.iter().map(|t| t.duration).sum::<f64>()); v["tracks"] = json!(js(&songs)); v["more"] = json!(more.iter().map(Album::json).collect::<Vec<_>>());
    // Folder names can be private; only the owner sees them.
    if u.admin { v["path"] = json!(sqlx::query_scalar::<_, String>("SELECT path FROM tracks WHERE album_id = ? ORDER BY disc, number LIMIT 1").bind(id).fetch_optional(&app.db).await?.and_then(|p| std::path::Path::new(&p).parent().map(|d| d.to_string_lossy().into_owned()))); }
    Ok(Json(v))
}
pub async fn words(State(app): S, u: User, P(id): P<i64>) -> R<Json<Value>> { tracks(&app, &u, &format!("AND k.id = {id}")).await?.first().ok_or_else(E::not_found)?; Ok(Json(music::words(&app, id).await?)) }

#[derive(Deserialize)]
pub struct Heart { kind: String, id: i64, on: bool }
pub async fn like(State(app): S, u: User, Json(b): Json<Heart>) -> R<Json<Value>> {
    let there = match b.kind.as_str() { "track" => !tracks(&app, &u, &format!("AND k.id = {}", b.id)).await?.is_empty(), "album" => !albums(&app, &u, &format!("AND a.id = {}", b.id)).await?.is_empty(), "artist" => !artists(&app, &u, &format!("AND m.id = {}", b.id)).await?.is_empty(), _ => false };
    if !there { return Err(E::not_found()); }
    sqlx::query(if b.on { "INSERT OR IGNORE INTO hearts VALUES (?,?,?,?)" } else { "DELETE FROM hearts WHERE user_id = ? AND kind = ? AND item_id = ? AND ? > 0" }).bind(u.id).bind(&b.kind).bind(b.id).bind(now()).execute(&app.db).await?;
    Ok(Json(json!({})))
}

/// What a search finds here. Every word has to be in the name, or in who it is by.
pub async fn search(app: &App, u: &User, q: &str) -> R<Value> {
    let f = fold(q); let words: Vec<&str> = f.split(' ').filter(|w| !w.is_empty()).take(6).collect(); if words.is_empty() { return Ok(json!({ "artists": [], "albums": [], "tracks": [] })); }
    let all = |hay: &str| words.iter().map(|w| format!("AND {hay} LIKE {}", quoted(&format!("%{w}%")))).collect::<Vec<_>>().join(" ");
    let first = |c: &str| format!("ORDER BY {c} = {} DESC, {c} LIKE {} DESC", quoted(&f), quoted(&format!("{f}%")));
    let a = artists(app, u, &format!("{} {}, m.sort LIMIT 12", all("m.key"), first("m.key"))).await?;
    let b = albums(app, u, &format!("{} {}, a.sort LIMIT 20", all("(a.key || ' ' || m.key)"), first("a.sort"))).await?;
    let t = tracks(app, u, &format!("{} {}, plays DESC, k.sort LIMIT 30", all("(k.sort || ' ' || k.people || ' ' || a.sort)"), first("k.sort"))).await?;
    Ok(json!({ "artists": a.iter().map(Artist::json).collect::<Vec<_>>(), "albums": b.iter().map(Album::json).collect::<Vec<_>>(), "tracks": js(&t) }))
}
/// How many albums there are, and the newest covers.
pub async fn shelf(app: &App, u: &User) -> R<(i64, Vec<(String, Option<i64>)>)> {
    let w = sees_album(u);
    Ok((sqlx::query_scalar(&format!("SELECT COUNT(*) FROM albums a WHERE {w}")).fetch_one(&app.db).await?, sqlx::query_as(&format!("SELECT a.cover, a.hue FROM albums a WHERE {w} AND a.cover IS NOT NULL GROUP BY a.cover ORDER BY MAX(a.added) DESC, a.id DESC LIMIT 4")).fetch_all(&app.db).await?))
}
/// For the home page: what was played last, and what is new.
pub async fn for_home(app: &App, u: &User) -> R<Value> {
    if !has(app, u).await? { return Ok(Value::Null); }
    let again = albums(app, u, &format!("AND a.id IN (SELECT k.album_id FROM spins s JOIN tracks k ON k.id = s.track_id WHERE s.user_id = {0}) ORDER BY (SELECT MAX(s.at) FROM spins s JOIN tracks k ON k.id = s.track_id WHERE s.user_id = {0} AND k.album_id = a.id) DESC LIMIT 14", u.id)).await?;
    let new = albums(app, u, "ORDER BY a.added DESC, a.id DESC LIMIT 20").await?;
    Ok(json!({ "again": again.iter().map(Album::json).collect::<Vec<_>>(), "new": new.iter().map(Album::json).collect::<Vec<_>>() }))
}

/* ---------- What plays ---------- */

const MOST: usize = 1000;
#[derive(Deserialize)]
pub struct From { from: String, #[serde(default)] shuffle: bool }
/// The songs behind anything with a play button: `album:3`, `artist:3`, `playlist:3`, `genre:Rock`, `liked`, `top`, `recent`, `new`, `all`, or a mix that begins with `radio-track:3`, `radio-album:3` or `radio-artist:3`. `all@12` and `genre@12:Rock` stay in library 12.
async fn behind(app: &App, u: &User, from: &str, shuffle: bool) -> R<(String, Vec<Track>)> {
    let (what, rest) = from.split_once(':').unwrap_or((from, "")); let (what, library) = what.split_once('@').unwrap_or((what, "0")); let u = &u.clone().within(library.parse().map_err(|_| E::not_found())?); let id = || rest.parse::<i64>().map_err(|_| E::not_found()); let me = u.id;
    let order = |o: &str| if shuffle { format!("ORDER BY RANDOM() LIMIT {MOST}") } else { format!("{o} LIMIT {MOST}") };
    let r = match what {
        "track" => { let t = tracks(app, u, &format!("AND k.id = {}", id()?)).await?; (t.first().map(|t| t.title.clone()).unwrap_or_default(), t) }
        "album" => { let t = tracks(app, u, &format!("AND k.album_id = {} {}", id()?, order("ORDER BY k.disc, k.number, k.sort, k.id"))).await?; (t.first().map(|t| t.album.clone()).unwrap_or_default(), t) }
        "artist" => { let t = tracks(app, u, &format!("AND a.artist_id = {} {}", id()?, order("ORDER BY a.year DESC, a.sort, a.id, k.disc, k.number, k.sort"))).await?; (t.first().map(|t| t.by.clone()).unwrap_or_default(), t) }
        "popular" => { let i = id()?; let (n, k, p): (String, String, String) = sqlx::query_as("SELECT name, key, popular FROM music_artists WHERE id = ?").bind(i).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?; (n, best(app, u, i, &quoted(&format!("%|{}|%", k.replace(['%', '_'], " "))), &list(&p)).await?) }
        "playlist" => { let l = playlists::list_of(app, u, id()?).await?; let mut t = entries(app, u, l.id).await?; t.truncate(2000); (l.name, t) }
        "genre" => (rest.to_string(), tracks(app, u, &format!("{} {}", genre_is(rest), order(ORDER))).await?),
        "liked" => ("Songs you like".into(), tracks(app, u, &format!("AND {} {}", liked(u, "track", "k.id"), order(&format!("ORDER BY (SELECT added FROM hearts WHERE user_id = {me} AND kind = 'track' AND item_id = k.id) DESC, k.id")))).await?),
        "top" => ("Most played".into(), tracks(app, u, &format!("AND k.id IN (SELECT track_id FROM spins WHERE user_id = {me}) ORDER BY plays DESC, k.id LIMIT 100")).await?),
        "recent" => ("Played recently".into(), tracks(app, u, &format!("AND k.id IN (SELECT track_id FROM spins WHERE user_id = {me}) ORDER BY (SELECT MAX(at) FROM spins WHERE user_id = {me} AND track_id = k.id) DESC LIMIT 200")).await?),
        "new" => ("New songs".into(), tracks(app, u, "ORDER BY k.added DESC, k.album_id, k.disc, k.number LIMIT 200").await?),
        "all" => ("All songs".into(), tracks(app, u, &order("ORDER BY m.sort, a.year, a.sort, a.id, k.disc, k.number")).await?),
        "radio-track" | "radio-album" | "radio-artist" => mix(app, u, &what[6..], id()?).await?,
        _ => return Err(E::not_found()),
    };
    if r.1.is_empty() { return Err(E::bad("There is nothing in it to play.")); }
    Ok(if shuffle && what != "all" && what != "playlist" { (r.0, apart(r.1)) } else { r })
}
/// Moves songs of one artist away from each other, as far as that goes. A shuffle that plays three in a row does not feel like one.
fn apart(v: Vec<Track>) -> Vec<Track> {
    let mut left: std::collections::VecDeque<Track> = v.into(); let mut out: Vec<Track> = Vec::with_capacity(left.len());
    while !left.is_empty() { let who = |t: &Track| t.artist_id.map_or(t.artist.clone(), |i| i.to_string()); let near: Vec<String> = out.iter().rev().take(2).map(who).collect(); let i = left.iter().take(60).position(|t| !near.contains(&who(t))).unwrap_or(0); let t = left.remove(i).unwrap(); out.push(t); }
    out
}
/// A mix around something: what is by the same artist, by others like that one, and of the same kind.
async fn mix(app: &App, u: &User, kind: &str, id: i64) -> R<(String, Vec<Track>)> {
    let seed = match kind { "track" => tracks(app, u, &format!("AND k.id = {id}")).await?, "album" => tracks(app, u, &format!("AND k.album_id = {id} ORDER BY RANDOM() LIMIT 1")).await?, _ => vec![] };
    // On a compilation the album is by nobody, so it goes by the song's own artist.
    let artist = if kind == "artist" { Some(id) } else { let s = seed.first().ok_or_else(E::not_found)?; match s.artist_id { Some(a) => Some(a), None => sqlx::query_scalar("SELECT artist_id FROM albums WHERE id = ? AND artist_id NOT IN (SELECT id FROM music_artists WHERE name = ?)").bind(s.album_id).bind(music::VARIOUS).fetch_optional(&app.db).await? } };
    let (name, related): (String, String) = match artist { Some(a) => sqlx::query_as(&format!("SELECT m.name, m.related FROM music_artists m WHERE m.id = ? AND {}", sees_artist(u))).bind(a).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?, None => (String::new(), "[]".into()) };
    let from = artist.unwrap_or(0); let names: Vec<String> = list(&related).iter().map(|n| key(n)).collect();
    let genres: Vec<String> = match seed.first() { Some(s) => sqlx::query_scalar("SELECT g.value FROM albums a, json_each(a.genres) g WHERE a.id = ?").bind(s.album_id).fetch_all(&app.db).await?, None => sqlx::query_scalar("SELECT g.value FROM albums a, json_each(a.genres) g WHERE a.artist_id = ? GROUP BY g.value ORDER BY COUNT(*) DESC LIMIT 2").bind(from).fetch_all(&app.db).await? };
    let mut pool: HashMap<i64, (Track, f64)> = HashMap::new(); let mut put = |v: Vec<Track>, w: f64| for t in v { let w = w * if t.liked { 1.6 } else { 1.0 } * if t.plays > 0 { 1.2 } else { 1.0 }; pool.entry(t.id).or_insert((t, w)); };
    put(tracks(app, u, &format!("AND a.artist_id = {from} ORDER BY RANDOM() LIMIT 40")).await?, 1.0);
    if !names.is_empty() { put(tracks(app, u, &format!("AND m.key IN ({}) ORDER BY RANDOM() LIMIT 200", names.iter().map(|n| quoted(n)).collect::<Vec<_>>().join(","))).await?, 1.0); }
    if pool.len() < 150 && !genres.is_empty() { let g = genres.iter().map(|g| quoted(g)).collect::<Vec<_>>().join(","); let v = tracks(app, u, &format!("AND EXISTS (SELECT 1 FROM json_each(a.genres) WHERE value COLLATE NOCASE IN ({g})) ORDER BY RANDOM() LIMIT 150")).await?; let mut put = |v: Vec<Track>, w: f64| for t in v { pool.entry(t.id).or_insert((t, w)); }; put(v, 0.4); }
    let mut v: Vec<(f64, Track)> = { let mut r = rand::rng(); pool.into_values().map(|(t, w)| (r.random::<f64>().powf(1.0 / w), t)).collect() }; v.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Track> = if kind == "track" { seed.clone() } else { vec![] }; let had = out.first().map(|t| t.id);
    out.extend(v.into_iter().map(|x| x.1).filter(|t| Some(t.id) != had).take(100)); let title = match kind { "track" => format!("{} mix", seed[0].title), "album" => format!("{} mix", seed[0].album), _ => format!("{name} mix") };
    if kind == "track" { let mut rest = apart(out.split_off(1)); out.append(&mut rest); Ok((title, out)) } else { Ok((title, apart(out))) }
}
pub async fn queue(State(app): S, u: User, Query(q): Query<From>) -> R<Json<Value>> { let (title, t) = behind(&app, &u, &q.from, q.shuffle).await?; Ok(Json(json!({ "title": title, "from": q.from, "tracks": js(&t) }))) }

/* ---------- Playlists ---------- */

async fn entries(app: &App, u: &User, id: i64) -> R<Vec<Track>> { Ok(sqlx::query_as(&format!("{} JOIN playlist_items i ON i.kind = 'track' AND i.item_id = k.id WHERE i.playlist_id = {id} AND {} ORDER BY i.ord, i.id", track_sql(u, ", i.id AS entry"), sees_track(u))).fetch_all(&app.db).await?) }
pub async fn lists(State(app): S, u: User) -> R<Json<Value>> {
    let all: Vec<playlists::List> = sqlx::query_as(&format!("{} WHERE l.music AND (l.user_id = ?1 OR l.shared) ORDER BY l.user_id != ?1, l.updated DESC", playlists::LISTS)).bind(u.id).fetch_all(&app.db).await?;
    let mut out = vec![];
    for l in all {
        let (n, secs): (i64, f64) = sqlx::query_as(&format!("SELECT COUNT(*), COALESCE(SUM(k.duration), 0.0) FROM playlist_items i JOIN tracks k ON k.id = i.item_id WHERE i.kind = 'track' AND i.playlist_id = ? AND {}", sees_track(&u))).bind(l.id).fetch_one(&app.db).await?;
        if n == 0 && l.user_id != u.id { continue; }
        let art: Vec<String> = sqlx::query_scalar(&format!("SELECT a.cover FROM playlist_items i JOIN tracks k ON k.id = i.item_id JOIN albums a ON a.id = k.album_id WHERE i.kind = 'track' AND i.playlist_id = ? AND a.cover IS NOT NULL AND {} GROUP BY a.cover ORDER BY MIN(i.ord) LIMIT 4", sees_track(&u))).bind(l.id).fetch_all(&app.db).await?;
        let mut v = l.json(&u); v["songs"] = json!(n); v["duration"] = json!(secs); v["art"] = json!(art); out.push(v);
    }
    let count = |w: String| { let db = app.db.clone(); let s = sees_track(&u); async move { sqlx::query_scalar::<_, i64>(&format!("SELECT COUNT(*) FROM tracks k WHERE {w} AND {s}")).fetch_one(&db).await } };
    let (hearts, heard) = tokio::try_join!(count(liked(&u, "track", "k.id")), count(format!("k.id IN (SELECT track_id FROM spins WHERE user_id = {})", u.id)))?;
    Ok(Json(json!({ "lists": out, "liked": hearts, "heard": heard })))
}
pub async fn one_list(State(app): S, u: User, P(id): P<i64>) -> R<Json<Value>> {
    let l = playlists::list_of(&app, &u, id).await?; let t = entries(&app, &u, id).await?; let mut v = l.json(&u); let mut art: Vec<&String> = vec![]; for x in &t { if let Some(c) = &x.cover && !art.contains(&c) { art.push(c); } if art.len() == 4 { break; } }
    v["art"] = json!(art); v["songs"] = json!(t.len()); v["duration"] = json!(t.iter().map(|t| t.duration).sum::<f64>()); v["tracks"] = json!(js(&t)); Ok(Json(v))
}
#[derive(Deserialize)]
pub struct Put { #[serde(default)] ids: Vec<i64>, #[serde(default)] from: String }
/// Adds songs, or all there is behind an album, an artist or a genre. What is in the list already stays where it is.
pub async fn put(State(app): S, u: User, P(id): P<i64>, Json(b): Json<Put>) -> R<Json<Value>> {
    playlists::mine(&app, &u, id).await?;
    let songs: Vec<i64> = if b.from.is_empty() { let may: HashSet<i64> = tracks(&app, &u, &format!("AND k.id IN ({})", ids(b.ids.iter().copied().take(2000)))).await?.iter().map(|t| t.id).collect(); b.ids.into_iter().filter(|i| may.contains(i)).collect() } else { behind(&app, &u, &b.from, false).await?.1.iter().map(|t| t.id).collect() };
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?; let mut added = 0;
    let (music, mut ord, count): (bool, i64, i64) = sqlx::query_as("SELECT l.music, COALESCE(MAX(i.ord), 0), COUNT(i.id) FROM playlists l LEFT JOIN playlist_items i ON i.playlist_id = l.id WHERE l.id = ?").bind(id).fetch_one(&mut *tx).await?;
    if !music { return Err(E::bad("That playlist is for videos.")); } if count as usize + songs.len() > 5000 { return Err(E::bad("A playlist holds up to 5000 songs.")); }
    for s in songs { ord += 1; added += sqlx::query("INSERT OR IGNORE INTO playlist_items (playlist_id, ord, kind, item_id) VALUES (?,?,'track',?)").bind(id).bind(ord).bind(s).execute(&mut *tx).await?.rows_affected(); }
    sqlx::query("UPDATE playlists SET updated = ? WHERE id = ?").bind(now()).bind(id).execute(&mut *tx).await?; tx.commit().await?;
    Ok(Json(json!({ "added": added })))
}

/* ---------- Changed by hand ---------- */

async fn change(app: &App, table: &str, id: i64, mut b: serde_json::Map<String, Value>) -> R<Json<Value>> {
    let pic = if table == "albums" { "cover" } else { "image" };
    let was: Option<String> = sqlx::query_scalar(&format!("SELECT edits FROM {table} WHERE id = ?")).bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    let mut e: serde_json::Map<String, Value> = was.and_then(|w| serde_json::from_str(&w).ok()).unwrap_or_default();
    if let Some(up) = b.remove("upload").and_then(|u| u.as_str().map(str::to_string)) { b.insert(pic.into(), json!(images::take_in(app, &up).await?)); }
    let mut fresh = false;
    for (k, v) in b {
        let text = match (table, k.as_str()) { ("albums", "title" | "cover") | ("music_artists", "image" | "bio") => true, ("albums", "year") => false, _ => continue };
        if v.is_null() { fresh |= e.remove(&k).is_some(); continue; }
        if text { let t: String = v.as_str().unwrap_or("").trim().chars().take(5000).collect(); if k != "bio" && t.is_empty() || k == pic && !images::known(&t) { return Err(E::bad("That does not work here.")); } e.insert(k, json!(t)); } else if let Some(y) = v.as_i64().filter(|y| (1000..2200).contains(y)) { e.insert(k, json!(y)); }
    }
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query(&format!("UPDATE {table} SET edits = ? WHERE id = ?")).bind((!e.is_empty()).then(|| Value::Object(e.clone()).to_string())).bind(id).execute(&mut *tx).await?; music::put_edits(&mut tx, table, id).await?; tx.commit().await?;
    // The page takes its color from the new picture.
    if let Some(p) = e.get(pic).and_then(|p| p.as_str()) { let h = images::hue(app, p).await; sqlx::query(&format!("UPDATE {table} SET hue = ? WHERE id = ?")).bind(h).bind(id).execute(&app.db).await?; }
    if fresh { look_again(app, table, id).await?; }
    Ok(Json(json!({})))
}
async fn look_again(app: &App, table: &str, id: i64) -> R<()> {
    let r = if table == "albums" { sqlx::query("UPDATE albums SET cover = NULL, hue = NULL WHERE id = ?").bind(id).execute(&app.db).await?; music::describe_album(app, id).await } else { sqlx::query("UPDATE music_artists SET image = NULL, hue = NULL WHERE id = ?").bind(id).execute(&app.db).await?; let r = music::describe_artist(app, id).await; app.listens.kick.notify_one(); r };
    r.map_err(|e| E::bad(format!("The details could not be fetched: {e:#}.")))
}
pub async fn edit_album(State(app): S, _: Admin, P(id): P<i64>, Json(b): Json<serde_json::Map<String, Value>>) -> R<Json<Value>> { change(&app, "albums", id, b).await }
pub async fn edit_artist(State(app): S, _: Admin, P(id): P<i64>, Json(b): Json<serde_json::Map<String, Value>>) -> R<Json<Value>> { change(&app, "music_artists", id, b).await }
pub async fn again_album(State(app): S, _: Admin, P(id): P<i64>) -> R<Json<Value>> { look_again(&app, "albums", id).await?; Ok(Json(json!({}))) }
pub async fn again_artist(State(app): S, _: Admin, P(id): P<i64>) -> R<Json<Value>> { look_again(&app, "music_artists", id).await?; Ok(Json(json!({}))) }

/* ---------- The sound ---------- */

#[derive(Default)]
pub struct Listens { map: Mutex<HashMap<String, Arc<Key>>>, made: Mutex<HashMap<(i64, i64), Arc<Made>>>, /// Something new to look up or to measure
    pub kick: tokio::sync::Notify }
/// One player. Its random name is all a request for a song needs, because players fetch those without cookies.
struct Key { id: String, user: User, local: bool, /// The most it gets away from home, 0 for anything
    limit: i64, at: AtomicI64, bytes: AtomicU64, before: AtomicU64, kbps: AtomicU64, may: Mutex<HashMap<i64, Arc<Song>>>, now: Mutex<Option<Now>> }
#[derive(FromRow)]
struct Song { path: String, size: i64, mtime: i64, duration: f64, format: String, kbps: i64, rate: i64, bits: i64, channels: i64, title: String, artist: String, cover: Option<String> }
/// What one of them plays, and for how long somebody has listened to it.
struct Now { id: i64, song: Arc<Song>, position: f64, paused: bool, secs: f64, counted: bool, since: Instant, started: i64, kbps: i64 }
impl Listens {
    fn get(&self, id: &str) -> R<Arc<Key>> { self.map.lock().unwrap().get(id).cloned().ok_or(E(StatusCode::GONE, "This player has to start over.".into())) }
    fn all(&self) -> Vec<Arc<Key>> { self.map.lock().unwrap().values().cloned().collect() }
    pub fn end_session(&self, s: i64) { self.map.lock().unwrap().retain(|_, k| k.user.session != s); }
    pub fn end_person(&self, u: i64) { self.map.lock().unwrap().retain(|_, k| k.user.id != u); }
    pub fn session_of(&self, id: &str) -> Option<i64> { self.map.lock().unwrap().get(id).map(|k| k.user.session) }
    /// The devices that play something right now, with whose they are.
    pub fn busy(&self) -> Vec<(i64, i64)> { let t = now(); self.all().iter().filter(|k| t - k.at.load(Relaxed) < 60 && k.now.lock().unwrap().as_ref().is_some_and(|n| !n.paused)).map(|k| (k.user.session, k.user.id)).collect() }
    pub fn rates(&self, secs: u64) { for k in self.all() { let b = k.bytes.load(Relaxed); let n = (b - k.before.swap(b, Relaxed)) * 8 / 1000 / secs; let was = k.kbps.load(Relaxed); k.kbps.store(if was == 0 { n } else { (was * 3 + n) / 4 }, Relaxed); } }
    /// For the owner, in the same words as videos.
    pub fn active(&self) -> Vec<Value> {
        let t = now();
        self.all().iter().filter_map(|k| { let n = k.now.lock().unwrap(); let n = n.as_ref()?; if t - k.at.load(Relaxed) > if n.paused { 900 } else { 60 } { return None; } let s = &n.song; let u = &k.user; let made = n.kbps > 0;
            let facts = json!({ "why": if !made { "" } else if k.limit > 0 && s.kbps > k.limit { "The speed limit away from home" } else { "The device cannot play it, or a lower quality was picked" }, "codec": null, "height": null,
                "sent": { "container": if made { "MP3" } else { "The file itself" }, "video": "", "audio": if made { format!("MP3 stereo, {} kbps", n.kbps) } else { "Unchanged".into() }, "encoder": "" }, "source": { "container": s.path.rsplit('.').next().unwrap_or("").to_uppercase(), "video": "", "picture": "", "kbps": s.kbps, "audio": s.says() } });
            Some(json!({ "facts": facts, "heard": null, "ahead": null, "behind": null, "session": u.session, "device": u.device, "platform": u.platform, "hue": u.hue, "face": u.face, "why": facts["why"], "kbps": k.kbps.load(Relaxed), "on": false, "height": null, "id": k.id, "user": u.name, "kind": "track", "item": n.id.to_string(), "label": format!("{} · {}", s.title, s.artist), "art": s.cover, "mode": if made { "transcode" } else { "direct" }, "local": k.local, "position": n.position, "duration": s.duration, "paused": n.paused, "started": n.started }))
        }).collect()
    }
}
impl Song {
    /// "FLAC 24-bit, 96 kHz".
    fn says(&self) -> String { let f = match self.format.as_str() { "aac" | "adts" => "AAC".into(), "vorbis" => "Ogg Vorbis".into(), "opus" => "Opus".into(), "alac" => "Apple Lossless".into(), f => f.split('-').next().unwrap_or(f).to_uppercase() }; format!("{f}{}, {} kHz{}", if self.bits > 0 { format!(" {}-bit", self.bits) } else { String::new() }, (self.rate as f64 / 100.0).round() / 10.0, if self.channels > 2 { format!(", {} channels", self.channels) } else { String::new() }) }
    fn mime(&self) -> &'static str { match self.format.as_str() { "mp3" => "audio/mpeg", "flac" => "audio/flac", "aac" | "alac" => "audio/mp4", "adts" => "audio/aac", "opus" | "vorbis" => "audio/ogg", "wav" => "audio/wav", "wma" => "audio/x-ms-wma", _ => "application/octet-stream" } }
}
const SONG: &str = "SELECT k.path, k.size, k.mtime, k.duration, k.format, k.kbps, k.rate, k.bits, k.channels, k.title, k.artist, a.cover FROM tracks k LEFT JOIN albums a ON a.id = k.album_id";
async fn song(app: &App, k: &Key, id: i64) -> R<Arc<Song>> {
    if let Some(s) = k.may.lock().unwrap().get(&id) { return Ok(s.clone()); }
    let s: Song = sqlx::query_as(&format!("{SONG} WHERE k.id = ? AND {}", sees_track(&k.user))).bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    let s = Arc::new(s); let mut m = k.may.lock().unwrap(); if m.len() > 500 { m.clear(); } m.insert(id, s.clone()); Ok(s)
}
/// Gives a player its key. What it may fetch is checked with every new song.
pub async fn open(State(app): S, u: User, from: Origin) -> R<Json<Value>> {
    if let Some(m) = stream::halted(&app, u.session, "track", "") { return Err(E::denied(m)); }
    stream::room(&app, &u)?; let limit = if from.local { 0 } else { app.settings().remote_kbps as i64 }; let session = u.session;
    let k = Arc::new(Key { id: random_id(24), user: u, local: from.local, limit, at: AtomicI64::new(now()), bytes: Default::default(), before: Default::default(), kbps: Default::default(), may: Default::default(), now: Default::default() });
    let mut m = app.listens.map.lock().unwrap(); let mut mine: Vec<(i64, String)> = m.values().filter(|k| k.user.session == session).map(|k| (k.at.load(Relaxed), k.id.clone())).collect(); mine.sort();
    // A browser can have a few tabs. More than that are leftovers.
    for (_, id) in mine.iter().take(mine.len().saturating_sub(5)) { m.remove(id); }
    let id = k.id.clone(); m.insert(id.clone(), k); Ok(Json(json!({ "key": id, "limit": limit })))
}
#[derive(Deserialize)]
pub struct Heard { id: i64, position: f64, #[serde(default)] paused: bool, /// The quality it is converted to, 0 for the file itself
    #[serde(default)] kbps: i64, /// The app closes
    #[serde(default)] bye: bool }
/// A player says what it plays, every few seconds and when something changes. Half a song, or four minutes of it, count as heard.
pub async fn heard(State(app): S, u: User, from: Origin, P(id): P<String>, Json(b): Json<Heard>) -> R<Json<Value>> {
    if let Some(m) = stream::halted(&app, u.session, "track", "") { return Err(E::denied(m)); }
    let k = app.listens.get(&id)?; if k.user.id != u.id { return Err(E::not_found()); }
    let s = song(&app, &k, b.id).await?; k.at.store(now(), Relaxed); let mut spun = None;
    { let mut g = k.now.lock().unwrap(); if let Some(n) = g.as_mut() {
        if !n.paused { n.secs += n.since.elapsed().as_secs_f64().min(30.0); }
        n.since = Instant::now();
        if !n.counted && n.secs >= (n.song.duration / 2.0).min(240.0) { n.counted = true; spun = Some(n.id); }
      }
      // The same song from the start again is another time.
      let on = g.as_ref().is_some_and(|n| n.id == b.id && !(n.counted && b.position + 15.0 < n.position && b.position < 15.0));
      if !on { *g = Some(Now { id: b.id, song: s, position: b.position, paused: b.paused, secs: 0.0, counted: false, since: Instant::now(), started: now(), kbps: b.kbps }); } else if let Some(n) = g.as_mut() { n.position = b.position; n.paused = b.paused; n.kbps = b.kbps; } }
    if let Some(t) = spun { let _ = sqlx::query("INSERT INTO spins VALUES (?,?,?)").bind(u.id).bind(t).bind(now()).execute(&app.db).await; }
    if b.bye { app.listens.map.lock().unwrap().remove(&id); }
    Ok(Json(json!({ "again": k.local != from.local && app.settings().remote_kbps > 0 })))
}
pub async fn close(State(app): S, u: User, P(id): P<String>) -> R<Json<Value>> { if app.listens.get(&id).is_ok_and(|k| k.user.id == u.id) { app.listens.map.lock().unwrap().remove(&id); } Ok(Json(json!({}))) }

pub(crate) async fn stream_track(app: &Arc<App>, u: &User, id: i64, kbps: i64, req: Request) -> R<Response> {
    let s: Song = sqlx::query_as(&format!("{SONG} WHERE k.id = ? AND {}", sees_track(u))).bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    let r = if kbps > 0 { made(app, id, &s, rung(kbps)).await?.send(&req)? } else {
        if !std::path::Path::new(&s.path).is_file() { return Err(E::not_found()); }
        ServeFile::new_with_mime(&s.path, &s.mime().parse()?).oneshot(req).await?.map(Body::new)
    };
    use futures::StreamExt;
    let app = app.clone();
    Ok(r.map(|b| Body::from_stream(b.into_data_stream().inspect(move |d| if let Ok(d) = d { app.health.sent.fetch_add(d.len() as u64, Relaxed); }))))
}
/// `12.flac` is the file itself, and `12-192.mp3` a copy at 192 kbps.
pub async fn file(State(app): S, P((id, name)): P<(String, String)>, req: Request) -> R<Response> {
    let k = app.listens.get(&id)?; k.at.store(now(), Relaxed);
    let stem = name.split('.').next().unwrap_or(""); let (id, kbps) = stem.split_once('-').unwrap_or((stem, "0")); let (id, mut kbps): (i64, i64) = (id.parse().map_err(|_| E::not_found())?, kbps.parse().map_err(|_| E::not_found())?);
    let s = song(&app, &k, id).await?;
    if k.limit > 0 && (if kbps > 0 { kbps } else { s.kbps }) > k.limit { kbps = k.limit; }
    let r = if kbps > 0 { made(&app, id, &s, rung(kbps)).await?.send(&req)? } else {
        if !std::path::Path::new(&s.path).is_file() { return Err(E::not_found()); }
        ServeFile::new_with_mime(&s.path, &s.mime().parse()?).oneshot(req).await?.map(Body::new)
    };
    use futures::StreamExt;
    Ok(r.map(|b| Body::from_stream(b.into_data_stream().inspect(move |d| if let Ok(d) = d { k.bytes.fetch_add(d.len() as u64, Relaxed); app.health.sent.fetch_add(d.len() as u64, Relaxed); }))))
}

/// The steps for copies. At 48 kHz each piece of these is a whole number of bytes, so how long a copy gets is known before it is made.
fn rung(kbps: i64) -> i64 { match kbps { 320.. => 320, 192.. => 192, 128.. => 128, _ => 96 } }
/// An MP3 copy that is sent while it is still being made.
struct Made { path: PathBuf, kbps: i64, total: u64, done: AtomicBool, failed: AtomicBool, used: AtomicI64 }
const FRAME: f64 = 1152.0 / 48000.0;
fn frame(kbps: i64) -> u64 { kbps as u64 * 3 }
/// So many songs are converted at a time. One takes seconds, so a queue is short.
static CONVERT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
async fn made(app: &Arc<App>, id: i64, s: &Song, kbps: i64) -> R<Arc<Made>> {
    let dir = app.cfg.data.join("cache/music");
    let (m, new) = { let mut g = app.listens.made.lock().unwrap(); match g.get(&(id, kbps)).filter(|m| !m.failed.load(Relaxed) && m.path.to_string_lossy().ends_with(&format!("-{}-{}.mp3", s.size, s.mtime))) { Some(m) => (m.clone(), false), None => {
        let m = Arc::new(Made { path: dir.join(format!("{}-{}-{}.mp3", random_id(8), s.size, s.mtime)), kbps, total: ((s.duration / FRAME).ceil() as u64 + 1) * frame(kbps), done: AtomicBool::new(false), failed: AtomicBool::new(false), used: AtomicI64::new(now()) });
        g.insert((id, kbps), m.clone()); (m, true)
    } } };
    m.used.store(now(), Relaxed);
    if new {
        tokio::fs::create_dir_all(&dir).await?; let (m, app, src) = (m.clone(), app.clone(), s.path.clone());
        tokio::spawn(async move {
            let Ok(_turn) = CONVERT.acquire().await else { return };
            // Whoever asked has skipped on by now, or there is no room for it.
            if now() - m.used.load(Relaxed) > 60 || stream::disk(&app.cfg.data.join("cache")).is_some_and(|d| d.free < 1 << 30) { m.failed.store(true, Relaxed); m.done.store(true, Relaxed); return; }
            let run = Command::new(&app.cfg.ffmpeg).args(["-v", "error", "-nostdin", "-i", &src, "-map", "0:a:0", "-map_metadata", "-1", "-ac", "2", "-ar", "48000", "-c:a", "libmp3lame", "-b:a", &format!("{}k", m.kbps), "-compression_level", "4", "-write_xing", "0", "-id3v2_version", "0", "-flush_packets", "1", "-f", "mp3", "-y"]).arg(&m.path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).status();
            let ok = tokio::time::timeout(Duration::from_secs(3600), run).await.is_ok_and(|s| s.is_ok_and(|s| s.success()));
            // A damaged end is no reason to lose the rest.
            if !ok && std::fs::metadata(&m.path).map(|x| x.len()).unwrap_or(0) == 0 { m.failed.store(true, Relaxed); }
            m.done.store(true, Relaxed);
        });
    }
    for _ in 0..200 { if m.failed.load(Relaxed) { return Err(E(StatusCode::BAD_GATEWAY, "This song could not be converted.".into())); } if m.done.load(Relaxed) || std::fs::metadata(&m.path).is_ok_and(|x| x.len() > 0) { return Ok(m); } tokio::time::sleep(Duration::from_millis(30)).await; }
    Err(E(StatusCode::SERVICE_UNAVAILABLE, "The server is busy converting other songs. Try again in a moment.".into()))
}
/// Reads `bytes=5-9`, `bytes=5-` and `bytes=-5` into where to begin and end. None is a place past the end.
fn range(h: &str, total: u64) -> Option<(u64, u64)> {
    let (a, b) = h.trim().strip_prefix("bytes=")?.split(',').next()?.split_once('-')?;
    let (from, to) = match (a.trim().parse::<u64>(), b.trim().parse::<u64>()) { (Ok(a), Ok(b)) => (a, b.min(total - 1)), (Ok(a), _) => (a, total - 1), (_, Ok(n)) => (total.saturating_sub(n), total - 1), _ => return None };
    (from <= to && from < total).then_some((from, to))
}
/// What fills up a copy that came out shorter than its file said: pieces of silence.
fn hush(kbps: i64, at: u64, len: usize) -> Vec<u8> {
    let n = frame(kbps); let head = [0xFF, 0xFB, match kbps { 320 => 0xE4, 192 => 0xB4, 128 => 0x94, _ => 0x74 }, 0x44];
    (at..at + len as u64).map(|i| head.get((i % n) as usize).copied().unwrap_or(0)).collect()
}
impl Made {
    fn send(self: Arc<Self>, req: &Request) -> R<Response> {
        let total = self.total; let ask = req.headers().get(header::RANGE).and_then(|h| h.to_str().ok()); let part = ask.map(|h| range(h, total));
        if part == Some(None) { return Ok((StatusCode::RANGE_NOT_SATISFIABLE, [(header::CONTENT_RANGE, format!("bytes */{total}"))]).into_response()); }
        let (from, to) = part.flatten().unwrap_or((0, total - 1));
        let body = Body::from_stream(futures::stream::try_unfold((self, None::<tokio::fs::File>, from), move |(m, f, at)| async move {
            if at > to { return Ok::<_, std::io::Error>(None); }
            let mut f = match f { Some(f) => f, None => tokio::fs::File::open(&m.path).await? }; let want = (to - at + 1).min(64 << 10) as usize; let mut b = vec![0; want];
            loop {
                // Whether it is finished is asked first: what comes after that is all there is.
                let done = m.done.load(Relaxed); f.seek(std::io::SeekFrom::Start(at)).await?; let n = f.read(&mut b).await?;
                if n > 0 { b.truncate(n); m.used.store(now(), Relaxed); return Ok(Some((axum::body::Bytes::from(b), (m, Some(f), at + n as u64)))); }
                if done { let b = hush(m.kbps, at, want); return Ok(Some((b.into(), (m, Some(f), at + want as u64)))); }
                tokio::time::sleep(Duration::from_millis(60)).await;
            }
        }));
        let mut r = Response::new(body); *r.status_mut() = if part.is_some() { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK }; let h = r.headers_mut();
        h.insert(header::CONTENT_TYPE, "audio/mpeg".parse()?); h.insert(header::ACCEPT_RANGES, "bytes".parse()?); h.insert(header::CONTENT_LENGTH, (to - from + 1).into()); if part.is_some() { h.insert(header::CONTENT_RANGE, format!("bytes {from}-{to}/{total}").parse()?); }
        Ok(r)
    }
}
/// Once a minute: players that are gone, and copies nobody asked for in a while.
pub async fn tidy(app: Arc<App>) {
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await; let t = now();
        app.listens.map.lock().unwrap().retain(|_, k| t - k.at.load(Relaxed) < 12 * 3600);
        let old: Vec<PathBuf> = { let mut g = app.listens.made.lock().unwrap(); let mut left: Vec<((i64, i64), i64)> = g.iter().filter(|x| x.1.done.load(Relaxed)).map(|(k, m)| (*k, m.used.load(Relaxed))).collect(); left.sort_by_key(|x| x.1);
            // Around 60 songs stay, which is a long album in both directions.
            let many = left.len().saturating_sub(60); left.iter().enumerate().filter(|(i, x)| t - x.1 > if *i < many { 120 } else { 1800 }).filter_map(|(_, x)| g.remove(&x.0)).map(|m| m.path.clone()).collect() };
        for p in old { let _ = tokio::fs::remove_file(p).await; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn reads_ranges() { assert_eq!(range("bytes=0-", 100), Some((0, 99))); assert_eq!(range("bytes=5-9", 100), Some((5, 9))); assert_eq!(range("bytes=90-500", 100), Some((90, 99))); assert_eq!(range("bytes=-10", 100), Some((90, 99))); assert_eq!(range("bytes=100-", 100), None); assert_eq!(range("lines=1-2", 100), None); }
    #[test] fn fills_up_with_silence() { let b = hush(320, 960 * 4 + 958, 6); assert_eq!(b, [0, 0, 0xFF, 0xFB, 0xE4, 0x44]); assert_eq!(frame(192) as f64, 192_000.0 / 8.0 * FRAME); }
    #[test] fn quotes() { assert_eq!(quoted("Rock 'n' Roll"), "'Rock ''n'' Roll'"); }
}
