//! Subtitles from OpenSubtitles.com, picked in the player. They are kept by Mako, so nothing is written next to the videos.
use std::{io::{Read, Seek, SeekFrom}, path::{Path, PathBuf}, sync::Mutex, time::Duration};

use axum::{Json, extract::{Path as P, Query, State}};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{app::{App, E, R, S, now}, auth::{Admin, User}, meta::s, stream};

/// The token of the signed-in account, where to use it, and until when.
#[derive(Default)]
pub struct Subtitles { token: Mutex<Option<(String, String, String, i64)>>, door: tokio::sync::Mutex<()> }

fn base() -> String { std::env::var("MAKO_SUBS_URL").unwrap_or_else(|_| "https://api.opensubtitles.com/api/v1".into()) }
pub fn on(app: &App) -> bool { !app.settings().subs_key.is_empty() }
pub fn file_of(app: &App, id: i64) -> PathBuf { app.cfg.data.join("subs/found").join(format!("{id}.srt")) }

/// How OpenSubtitles knows a video: its size and the first and last 64 KB, added up. Subtitles made for the very same file fit to the moment.
fn hash(p: &Path) -> std::io::Result<String> {
    const N: u64 = 65536; let mut f = std::fs::File::open(p)?; let len = f.metadata()?.len(); if len < N * 2 { return Err(std::io::ErrorKind::InvalidData.into()); }
    let (mut sum, mut b) = (len, vec![0u8; N as usize]);
    for at in [0, len - N] { f.seek(SeekFrom::Start(at))?; f.read_exact(&mut b)?; for w in b.chunks_exact(8) { sum = sum.wrapping_add(u64::from_le_bytes(w.try_into().unwrap())); } }
    Ok(format!("{sum:016x}"))
}

async fn ask(app: &App, key: &str, how: Method, at: &str, path: &str, q: &[(&str, String)], body: Option<Value>, token: Option<&str>) -> R<Value> {
    let mut r = app.http.request(how, format!("{at}{path}")).header("Api-Key", key).header("Accept", "application/json").header(reqwest::header::USER_AGENT, concat!("Mako v", env!("CARGO_PKG_VERSION"))).query(q).timeout(Duration::from_secs(20));
    if let Some(t) = token { r = r.bearer_auth(t); }
    if let Some(b) = body { r = r.json(&b); }
    let r = r.send().await.map_err(|_| E::bad("OpenSubtitles could not be reached. Try again in a moment."))?; let code = r.status().as_u16();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    match code {
        200..=299 => Ok(v),
        401 => Err(E::bad("OpenSubtitles did not accept the key or the account. The owner can check them under Settings, Playback.")),
        403 => Err(E::bad("OpenSubtitles refused. The owner can check the key under Settings, Playback.")),
        406 => Err(E::bad(s(&v["reset_time"]).map(|t| format!("That was the last download OpenSubtitles allows today. It goes on in {t}.")).unwrap_or("That was the last download OpenSubtitles allows today.".into()))),
        429 => Err(E::bad("OpenSubtitles is busy. Try again in a moment.")),
        _ => Err(E::bad(format!("OpenSubtitles answered {code}. Try again later."))),
    }
}
async fn login(app: &App, key: &str, user: &str, password: &str) -> R<(String, String)> {
    let v = ask(app, key, Method::POST, &base(), "/login", &[], Some(json!({ "username": user, "password": password })), None).await?;
    let token = s(&v["token"]).ok_or_else(|| E::bad("OpenSubtitles did not accept the account."))?;
    // Paying members get another address. Only their own ones count, because the token goes there.
    let at = match v["base_url"].as_str() { Some(h) if h.ends_with(".opensubtitles.com") && !h.contains('/') && std::env::var("MAKO_SUBS_URL").is_err() => format!("https://{h}/api/v1"), _ => base() };
    Ok((token, at))
}
async fn token(app: &App) -> R<Option<(String, String)>> {
    let c = app.settings(); if c.subs_user.is_empty() { return Ok(None); }
    let _one = app.subtitles.door.lock().await; let who = format!("{}|{}", c.subs_user, c.subs_password);
    if let Some((w, t, at, until)) = &*app.subtitles.token.lock().unwrap() && *w == who && *until > now() { return Ok(Some((t.clone(), at.clone()))); }
    let (t, at) = login(app, &c.subs_key, &c.subs_user, &c.subs_password).await?;
    *app.subtitles.token.lock().unwrap() = Some((who, t.clone(), at.clone(), now() + 12 * 3600));
    Ok(Some((t, at)))
}

struct Video { file: i64, path: String, movie: bool, title: String, year: Option<i64>, tmdb: Option<i64>, season: Option<i64>, number: Option<i64> }
/// The file that plays for this film or episode, if this person may see it.
async fn video(app: &App, u: &User, kind: &str, id: i64, file: Option<i64>) -> R<Video> {
    let col = match kind { "movie" => "t.kind = 'movie' AND t.id", "episode" => "e.id", _ => return Err(E::bad("Subtitles can be found for movies and episodes.")) };
    type Row = (i64, String, String, Option<i64>, Option<String>, Option<String>, Option<i64>, Option<i64>);
    let r: Row = sqlx::query_as(&format!("SELECT f.id, f.path, t.title, t.year, t.provider, t.provider_id, e.season, e.number FROM files f JOIN titles t ON t.id = f.title_id LEFT JOIN episodes e ON e.id = f.episode_id WHERE {col} = ?1 AND {} AND (?2 IS NULL OR f.id = ?2) ORDER BY f.size DESC LIMIT 1", u.sees())).bind(id).bind(file).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    Ok(Video { file: r.0, path: r.1, movie: kind == "movie", title: r.2, year: r.3, tmdb: r.5.filter(|_| r.4.as_deref() == Some("tmdb")).and_then(|p| p.parse().ok()), season: r.6, number: r.7 })
}
/// Two or three letters, perhaps with a country: `en`, `pt-br`.
fn language(l: &str) -> R<String> { let l = l.trim().to_lowercase(); if (2..=5).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') { Ok(l) } else { Err(E::bad("Choose a language.")) } }

#[derive(Deserialize)]
pub struct Wish { kind: String, id: i64, file: Option<i64>, lang: String }
pub async fn search(State(app): S, u: User, Query(q): Query<Wish>) -> R<Json<Value>> {
    let v = video(&app, &u, &q.kind, q.id, q.file).await?; let key = app.settings().subs_key; let lang = language(&q.lang)?;
    if key.is_empty() { return Err(E::bad(if u.admin { "Add an OpenSubtitles key under Settings, Playback to find subtitles." } else { "The owner of this server has not set up subtitles from the internet." })); }
    let path = PathBuf::from(&v.path); let sum = tokio::task::spawn_blocking(move || hash(&path).ok()).await?;
    // In alphabetical order and lower case, or OpenSubtitles sends us elsewhere first.
    let mut p: Vec<(&str, String)> = vec![("languages", lang.clone())];
    if let Some(h) = sum { p.push(("moviehash", h)); }
    match (v.movie, v.tmdb) {
        (true, Some(t)) => p.push(("tmdb_id", t.to_string())), (false, Some(t)) => p.push(("parent_tmdb_id", t.to_string())),
        (true, None) => { p.push(("query", v.title.to_lowercase())); p.push(("type", "movie".into())); if let Some(y) = v.year { p.push(("year", y.to_string())); } }
        (false, None) => { p.push(("query", v.title.to_lowercase())); p.push(("type", "episode".into())); }
    }
    if let (Some(s), Some(n)) = (v.season, v.number) { p.push(("season_number", s.to_string())); p.push(("episode_number", n.to_string())); }
    p.sort_by_key(|x| x.0);
    let r = ask(&app, &key, Method::GET, &base(), "/subtitles", &p, None, None).await?;
    let mut all: Vec<&Value> = r["data"].as_array().into_iter().flatten().map(|d| &d["attributes"]).filter(|a| a["files"].as_array().is_some_and(|f| f.len() == 1)).collect();
    // First what was made for this very file, then what most people took.
    all.sort_by_key(|a| (a["moviehash_match"] != true, a["ai_translated"] == true || a["machine_translated"] == true, -a["download_count"].as_i64().unwrap_or(0)));
    let have: Vec<String> = sqlx::query_scalar("SELECT source FROM found_subs WHERE file_id = ?").bind(v.file).fetch_all(&app.db).await?;
    Ok(Json(json!(all.iter().take(40).map(|a| { let f = &a["files"][0]; let n = f["file_id"].as_i64().unwrap_or(0);
        json!({ "id": n, "lang": s(&a["language"]).unwrap_or(lang.clone()), "name": s(&a["release"]).or(s(&f["file_name"])).unwrap_or("Subtitles".into()), "downloads": a["download_count"], "exact": a["moviehash_match"] == true, "sdh": a["hearing_impaired"] == true, "foreign": a["foreign_parts_only"] == true, "machine": a["ai_translated"] == true || a["machine_translated"] == true, "trusted": a["from_trusted"] == true, "here": have.contains(&n.to_string()) }) }).collect::<Vec<_>>())))
}

#[derive(Deserialize)]
pub struct Take { kind: String, id: i64, file: Option<i64>, sub: i64, lang: String, #[serde(default)] name: String, /// What is playing right now, to show them there at once
    #[serde(default)] play: String }
pub async fn add(State(app): S, u: User, Json(b): Json<Take>) -> R<Json<Value>> {
    let v = video(&app, &u, &b.kind, b.id, b.file).await?; let key = app.settings().subs_key; let lang = language(&b.lang)?; if key.is_empty() { return Err(E::not_found()); }
    let name: String = b.name.trim().chars().take(120).collect();
    let old: Option<i64> = sqlx::query_scalar("SELECT id FROM found_subs WHERE file_id = ? AND source = ?").bind(v.file).bind(b.sub.to_string()).fetch_optional(&app.db).await?;
    let id = match old.filter(|i| file_of(&app, *i).exists()) { Some(i) => i, None => {
        let t = token(&app).await?; let (token, at) = t.map(|(t, a)| (Some(t), a)).unwrap_or((None, base()));
        let r = ask(&app, &key, Method::POST, &at, "/download", &[], Some(json!({ "file_id": b.sub, "sub_format": "srt" })), token.as_deref()).await?;
        let link = s(&r["link"]).filter(|l| l.starts_with("https://") || std::env::var("MAKO_SUBS_URL").is_ok()).ok_or_else(|| E::bad("OpenSubtitles did not send the file. Try another one."))?;
        let bytes = crate::images::download(&app, &link).await.map_err(|_| E::bad("The subtitles could not be downloaded. Try another one."))?;
        if bytes.len() > 5_000_000 || !String::from_utf8_lossy(&bytes).contains("-->") { return Err(E::bad("That file has no subtitles in it. Try another one.")); }
        let id: i64 = sqlx::query_scalar("INSERT INTO found_subs (file_id, lang, title, source, user_id, added) VALUES (?,?,?,?,?,?) ON CONFLICT(file_id, source) DO UPDATE SET lang = excluded.lang, title = excluded.title RETURNING id").bind(v.file).bind(&lang).bind(&name).bind(b.sub.to_string()).bind(u.id).bind(now()).fetch_one(&app.db).await?;
        tokio::fs::write(file_of(&app, id), bytes).await?; id
    } };
    Ok(Json(json!({ "track": track(id, &lang, &name, &format!("/api/stream/{}", b.play)) })))
}
pub fn track(id: i64, lang: &str, name: &str, at: &str) -> Value { json!({ "id": format!("f{id}"), "lang": lang, "title": name, "forced": false, "default": false, "text": true, "found": true, "url": format!("{at}/sub/f{id}.vtt") }) }
/// What was found earlier for a file.
pub async fn of(app: &App, file: i64) -> R<Vec<(i64, String, String)>> { Ok(sqlx::query_as("SELECT id, lang, title FROM found_subs WHERE file_id = ? ORDER BY added DESC").bind(file).fetch_all(&app.db).await?.into_iter().filter(|x: &(i64, String, String)| file_of(app, x.0).exists()).collect()) }
/// Whoever found them, or the owner, can throw them out again.
pub async fn remove(State(app): S, u: User, P(id): P<i64>) -> R<Json<Value>> {
    if sqlx::query("DELETE FROM found_subs WHERE id = ? AND (user_id = ? OR ?)").bind(id).bind(u.id).bind(u.admin).execute(&app.db).await?.rows_affected() == 0 { return Err(E::denied("Only the person who found these subtitles or the owner can remove them.")); }
    let _ = tokio::fs::remove_file(file_of(&app, id)).await; Ok(Json(json!({})))
}

#[derive(Deserialize)]
pub struct Account { key: String, #[serde(default)] user: String, #[serde(default)] password: String }
/// Tries a key and an account before they are kept. An empty key turns it off.
pub async fn check(State(app): S, _: Admin, Json(b): Json<Account>) -> R<Json<Value>> {
    let c = app.settings(); let (key, user) = (b.key.trim().to_string(), b.user.trim().to_string());
    // The key is never shown again, so leaving it empty next to a name means the one that is there.
    let key = if key.is_empty() && !user.is_empty() { c.subs_key.clone() } else { key };
    if !key.is_empty() {
        ask(&app, &key, Method::GET, &base(), "/subtitles", &[("languages", "en".into()), ("tmdb_id", "603".into())], None, None).await?;
        if !user.is_empty() { login(&app, &key, &user, &b.password).await?; }
    }
    // Read again: asking took a while, and something else may have been changed since.
    let _one = app.saving.lock().await; let mut c = app.settings();
    c.subs_user = if key.is_empty() { String::new() } else { user }; c.subs_password = if c.subs_user.is_empty() { String::new() } else { b.password }; c.subs_key = key;
    app.save_settings(c).await?; *app.subtitles.token.lock().unwrap() = None;
    Ok(Json(json!({})))
}
/// The text itself, the way players read it.
pub async fn text(app: &App, file: i64, id: i64) -> R<axum::response::Response> {
    let there: Option<i64> = sqlx::query_scalar("SELECT id FROM found_subs WHERE id = ? AND file_id = ?").bind(id).bind(file).fetch_optional(&app.db).await?;
    there.ok_or_else(E::not_found)?; stream::as_vtt(app, &file_of(app, id), "0:s:0", true).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn sums_up_a_file() {
        let p = std::env::temp_dir().join(format!("mako-{}.bin", crate::app::random_id(8)));
        // All zeros leaves only the size, which is easy to check by hand.
        std::fs::write(&p, vec![0u8; 200_000]).unwrap(); assert_eq!(hash(&p).unwrap(), format!("{:016x}", 200_000));
        let mut b = vec![0u8; 200_000]; b[0] = 1; b[199_999] = 1; std::fs::write(&p, b).unwrap(); assert_eq!(hash(&p).unwrap(), format!("{:016x}", 200_001u64 + (1u64 << 56)));
        std::fs::write(&p, "short").unwrap(); assert!(hash(&p).is_err()); std::fs::remove_file(p).unwrap();
    }
    #[test] fn languages() { assert_eq!(language(" PT-br ").unwrap(), "pt-br"); for l in ["", "e", "en,fr", "../en"] { assert!(language(l).is_err(), "{l}"); } }
}
