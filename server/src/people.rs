//! Somebody in front of or behind the camera: what is here with them, and what else they made.
use std::collections::HashSet;

use axum::{Json, extract::{Query, State}};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{app::{App, E, R, S}, auth::User, catalog, discover, images, meta::{self, s}, parse::fold};

#[derive(Deserialize)]
pub struct Who { name: String }
pub async fn one(State(app): S, u: User, Query(q): Query<Who>) -> R<Json<Value>> {
    let name = q.name.trim().chars().take(120).collect::<String>(); if name.is_empty() { return Err(E::not_found()); }
    // The quick look for the letters spares taking apart the cast of every title.
    let rows: Vec<(i64, String)> = sqlx::query_as(&format!("SELECT t.id, t.people FROM titles t WHERE instr(t.people, ?) > 0 AND {} ORDER BY COALESCE(t.year, 0) DESC, t.sort", u.sees())).bind(json!(name).to_string()).fetch_all(&app.db).await?;
    let mut roles: Vec<(i64, String)> = vec![]; let (mut image, mut number) = (None, None);
    for (id, people) in rows {
        let all: Vec<Value> = serde_json::from_str(&people).unwrap_or_default(); let mut mine: Vec<String> = vec![];
        for p in all.iter().filter(|p| p["name"] == name.as_str()) { if image.is_none() { image = s(&p["image"]); } if number.is_none() { number = p["id"].as_i64(); } if let Some(r) = s(&p["role"]) && !mine.contains(&r) { mine.push(r); } }
        if all.iter().any(|p| p["name"] == name.as_str()) { roles.push((id, mine.join(", "))); }
    }
    let cards = if roles.is_empty() { vec![] } else { catalog::fetch(&app, &u, &format!("AND t.id IN ({})", roles.iter().map(|r| r.0.to_string()).collect::<Vec<_>>().join(","))).await? };
    let here: Vec<Value> = roles.iter().filter_map(|(id, role)| { let mut v = cards.iter().find(|c| c.id == *id)?.json(); v["role"] = json!(role); Some(v) }).collect();
    let mut out = json!({ "name": name, "image": image, "bio": "", "born": null, "died": null, "place": null, "work": null, "here": here, "away": [] });
    if !app.tmdb_key().is_empty() { match about(&app, &u, &name, number).await { Ok(Some(more)) => for (k, v) in more.as_object().unwrap() { if !v.is_null() { out[k] = v.clone(); } }, Ok(None) => {} Err(e) => tracing::warn!("{name}: {e:#}") } }
    if here_or_known(&out) { Ok(Json(out)) } else { Err(E::not_found()) }
}
fn here_or_known(v: &Value) -> bool { v["here"].as_array().is_some_and(|a| !a.is_empty()) || v["away"].as_array().is_some_and(|a| !a.is_empty()) || v["bio"] != "" }

async fn about(app: &App, u: &User, name: &str, number: Option<i64>) -> anyhow::Result<Option<Value>> {
    let day = 24 * 3600;
    let id = match number { Some(n) => n, None => {
        // Titles matched before Mako kept numbers only have the name. The best known person with exactly that name it is, then.
        let v = discover::tmdb(app, "/search/person", &[("query", name)], 7 * day).await?;
        let Some(id) = v["results"].as_array().into_iter().flatten().filter(|p| p["name"].as_str().is_some_and(|n| fold(n) == fold(name))).max_by(|a, b| a["popularity"].as_f64().unwrap_or(0.0).total_cmp(&b["popularity"].as_f64().unwrap_or(0.0))).and_then(|p| p["id"].as_i64()) else { return Ok(None) }; id
    } };
    let v = discover::tmdb(app, &format!("/person/{id}"), &[("append_to_response", "combined_credits")], 2 * day).await?;
    let away = if discover::may(app, u) {
        let credits = &v["combined_credits"]; let director = v["known_for_department"].as_str().is_some_and(|d| d != "Acting"); let mut seen = HashSet::new();
        // Everybody famous was a guest on a hundred talk shows. Those are not what someone looks for here.
        let mut list: Vec<&Value> = credits[if director { "crew" } else { "cast" }].as_array().into_iter().flatten().filter(|c| c["poster_path"].is_string() && c["adult"] != true && !c["genre_ids"].as_array().is_some_and(|g| g.iter().any(|g| matches!(g.as_i64(), Some(10763 | 10767)))) && !c["character"].as_str().is_some_and(|r| r.to_lowercase().starts_with("self")) && seen.insert((c["media_type"].as_str(), c["id"].as_i64()))).collect();
        list.sort_by_key(|c| -c["vote_count"].as_i64().unwrap_or(0));
        let items = discover::suitable(app, u, list.into_iter().take(60).filter_map(|c| discover::from_tmdb(c, None)).collect()).await;
        discover::Marks::load(app, u).await?.away(&items).into_iter().take(40).collect()
    } else { vec![] };
    Ok(Some(json!({ "image": s(&v["profile_path"]).map(|p| format!("https://image.tmdb.org/t/p/h632{p}{}", images::PASSING)), "bio": s(&v["biography"]).map(|b| meta::plain(&b)), "born": s(&v["birthday"]), "died": s(&v["deathday"]), "place": s(&v["place_of_birth"]), "work": s(&v["known_for_department"]), "away": away })))
}
