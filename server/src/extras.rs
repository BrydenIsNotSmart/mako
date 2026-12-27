//! Trailers and extras: videos that lie with a title ("Movie-trailer.mkv", a folder "Featurettes"), and the trailers TMDB knows.
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{LazyLock, Mutex}};

use axum::{Json, extract::{Path as P, State}};
use serde_json::{Value, json};

use crate::{app::{App, E, R, S, now, sha}, auth::User, catalog, discover, meta::s, parse};

#[derive(Clone)]
pub struct Extra { pub key: String, pub name: String, pub what: &'static str, pub path: PathBuf }
/// Looking through a folder on a sleeping drive takes seconds, so it is not done for every visit.
static SEEN: LazyLock<Mutex<HashMap<i64, (i64, Vec<Extra>)>>> = LazyLock::new(Default::default);

fn what(word: &str) -> &'static str {
    let w = word.to_lowercase();
    if w.contains("trailer") { "Trailer" } else if w.contains("behind") { "Behind the scenes" } else if w.contains("deleted") { "Deleted scene" } else if w.contains("interview") { "Interview" } else if w.contains("featurette") { "Featurette" } else if w.starts_with("short") { "Short" } else if w.starts_with("scene") { "Scene" } else { "Extra" }
}
fn videos(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut v: Vec<(PathBuf, String)> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().and_then(|x| x.to_str()).is_some_and(|x| parse::VIDEO.contains(&x.to_lowercase().as_str())) && p.is_file()).filter_map(|p| { let s = p.file_stem()?.to_str()?.to_string(); (!s.starts_with('.')).then_some((p, s)) }).collect();
    v.sort(); v
}
/// `dir` is the title's folder. `alone` means nothing else lives there, so every extra in it is this title's. `stem` is the name of its video.
fn look(dir: &Path, stem: &str, alone: bool) -> Vec<Extra> {
    let mut out = vec![]; let mut add = |p: PathBuf, name: String, w: &'static str| out.push(Extra { key: sha(p.to_string_lossy().as_bytes())[..16].to_string(), name, what: w, path: p });
    for (p, s) in videos(dir) {
        if !parse::skip_file(&s) { continue; }
        // What comes after the last dash says what it is.
        let Some((_, word)) = s.rsplit_once(['-', '.', '_', ' ']) else { if alone { let w = what(&s); add(p, w.into(), w); } continue }; let w = what(word);
        if w == "Extra" { continue; }
        if alone || s.starts_with(stem) { let own = s[..s.len() - word.len() - 1].trim_end_matches(['-', '.', '_', ' ']).to_string(); add(p, if own.is_empty() || own == stem { w.into() } else { own.trim_start_matches(stem).trim_matches(['-', '.', '_', ' ']).to_string() }, w); }
    }
    if alone { for d in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
        let n = d.file_name().to_string_lossy().into_owned(); let low = n.to_lowercase();
        if !parse::skip_dir(&n) || low.starts_with(['.', '@', '#', '$']) || ["sample", "samples", "theme-music", "backdrops", "lost+found"].contains(&&*low) { continue; }
        let w = what(&n); for (p, s) in videos(&d.path()) { add(p, s.trim_end_matches(&format!("-{}", low.trim_end_matches('s'))).replace(['.', '_'], " "), w); }
    } }
    for e in &mut out { if e.name.is_empty() { e.name = e.what.into(); } }
    out.sort_by_key(|e| e.what != "Trailer"); out.truncate(60); out
}
async fn local(app: &App, id: i64) -> R<Vec<Extra>> {
    if let Some((_, v)) = SEEN.lock().unwrap().get(&id).filter(|(t, _)| *t > now()) { return Ok(v.clone()); }
    let Some((kind, path, roots)): Option<(String, String, String)> = sqlx::query_as("SELECT t.kind, f.path, l.paths FROM titles t JOIN files f ON f.title_id = t.id JOIN libraries l ON l.id = t.library_id WHERE t.id = ? ORDER BY f.id LIMIT 1").bind(id).fetch_optional(&app.db).await? else { return Ok(vec![]) };
    let others: i64 = sqlx::query_scalar("SELECT COUNT(DISTINCT title_id) FROM files WHERE path LIKE ? ESCAPE '\\'").bind(format!("{}/%", Path::new(&path).parent().unwrap_or(Path::new("/")).to_string_lossy().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))).fetch_one(&app.db).await?;
    let v = tokio::task::spawn_blocking(move || {
        let p = PathBuf::from(&path); let roots: Vec<PathBuf> = serde_json::from_str(&roots).unwrap_or_default(); let dir = p.parent().unwrap_or(Path::new("/")).to_path_buf(); let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
        // A show's extras lie in the show's own folder, right under the library's.
        if kind == "show" { return match roots.iter().find_map(|r| p.strip_prefix(r).ok().and_then(|x| x.iter().next()).map(|n| r.join(n))) { Some(top) if top.is_dir() => look(&top, &stem, true), _ => vec![] }; }
        look(&dir, &stem, others < 2 && !roots.contains(&dir))
    }).await?;
    let mut m = SEEN.lock().unwrap(); if m.len() > 500 { m.clear(); } m.insert(id, (now() + 900, v.clone()));
    Ok(v)
}
/// The file behind an extra, for the player. `key` is the title and the extra: `12:ab34…`.
pub async fn find(app: &App, u: &User, key: &str) -> R<(Extra, String, Option<String>, i64)> {
    let (t, k) = key.split_once(':').ok_or_else(E::not_found)?; let t: i64 = t.parse().map_err(|_| E::not_found())?;
    let c = catalog::fetch(app, u, &format!("AND t.id = {t}")).await?.into_iter().next().ok_or_else(E::not_found)?;
    let e = local(app, t).await?.into_iter().find(|e| e.key == k).ok_or_else(E::not_found)?;
    Ok((e, c.title.clone(), c.backdrop.clone(), t))
}
pub async fn list(State(app): S, u: User, P(id): P<i64>) -> R<Json<Value>> {
    let c = catalog::fetch(&app, &u, &format!("AND t.id = {id}")).await?.into_iter().next().ok_or_else(E::not_found)?;
    let here: Vec<Value> = local(&app, id).await?.into_iter().map(|e| json!({ "id": format!("{id}:{}", e.key), "name": e.name, "what": e.what })).collect();
    let (p, pid): (Option<String>, Option<String>) = sqlx::query_as("SELECT provider, provider_id FROM titles WHERE id = ?").bind(id).fetch_one(&app.db).await?;
    let mut web = vec![];
    if let (Some("tmdb"), Some(pid), false) = (p.as_deref(), pid, app.tmdb_key().is_empty()) && let Ok(v) = discover::tmdb(&app, &format!("/{}/{pid}/videos", if c.kind == "movie" { "movie" } else { "tv" }), &[], 24 * 3600).await {
        let mut all: Vec<&Value> = v["results"].as_array().into_iter().flatten().filter(|x| x["site"] == "YouTube" && matches!(x["type"].as_str(), Some("Trailer" | "Teaser" | "Featurette" | "Behind the Scenes" | "Clip"))).collect();
        all.sort_by_key(|x| (x["type"] != "Trailer", x["official"] != true, x["type"] != "Teaser"));
        web = all.into_iter().take(12).filter_map(|x| { let k = s(&x["key"])?; Some(json!({ "image": format!("https://i.ytimg.com/vi/{k}/mqdefault.jpg{}", crate::images::PASSING), "youtube": k, "name": s(&x["name"])?, "what": x["type"] })) }).collect();
    }
    Ok(Json(json!({ "here": here, "web": web })))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn finds_extras() {
        let d = std::env::temp_dir().join(format!("mako-{}", crate::app::random_id(8))); std::fs::create_dir_all(d.join("Featurettes")).unwrap(); std::fs::create_dir_all(d.join("Sample")).unwrap();
        for f in ["Dune (2021).mkv", "Dune (2021)-trailer.mp4", "Making the worm-behindthescenes.mkv", "Featurettes/The.sand.mkv", "Sample/x.mkv", "Dune (2021).srt"] { std::fs::write(d.join(f), "x").unwrap(); }
        let names = |alone| look(&d, "Dune (2021)", alone).into_iter().map(|e| (e.name, e.what)).collect::<Vec<_>>();
        assert_eq!(names(true), [("Trailer".to_string(), "Trailer"), ("Making the worm".into(), "Behind the scenes"), ("The sand".into(), "Featurette")]);
        // Between other films only what carries its name is this one's.
        assert_eq!(names(false), [("Trailer".to_string(), "Trailer")]);
        std::fs::remove_dir_all(d).unwrap();
    }
}
