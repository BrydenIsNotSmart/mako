//! Messages to the owner's Discord, ntfy or any other web hook: what is new on the server, requests, recordings, trouble.
//! New things are told in one message once a copy has settled, so a season that arrives file by file is one message, not twelve.
use std::{collections::{BTreeMap, HashMap, HashSet}, sync::Arc, time::Duration};

use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{app::{App, E, R, S, now}, auth::Admin};

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Alert {
    pub id: String, pub name: String, /// discord, ntfy or webhook
    pub kind: String, pub url: String, /// Which of EVENTS it is told about
    pub events: Vec<String>,
}
pub const EVENTS: [&str; 4] = ["added", "requests", "recordings", "problems"];

/// One message, before it is shaped for where it goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Note { pub event: &'static str, pub title: String, pub body: String, pub image: Option<String> }

/* ---------- Saying it ---------- */

pub fn check(a: &Alert) -> R<()> {
    if !["discord", "ntfy", "webhook"].contains(&a.kind.as_str()) { return Err(E::bad("Choose Discord, ntfy or a web hook.")); }
    let u = reqwest::Url::parse(a.url.trim()).map_err(|_| E::bad("That address is not complete. It starts with https://."))?;
    if !matches!(u.scheme(), "http" | "https") { return Err(E::bad("The address has to start with https:// or http://.")); }
    if a.kind == "discord" && !u.path().contains("/api/webhooks/") { return Err(E::bad("That is not a Discord web hook. In Discord: the channel's settings, Integrations, Webhooks, Copy Webhook URL.")); }
    if a.events.iter().any(|e| !EVENTS.contains(&e.as_str())) { return Err(E::bad("Unknown kind of message.")); }
    Ok(())
}
/// The body and headers for one kind of receiver.
pub fn shape(a: &Alert, n: &Note, server: &str, link: &str) -> (Value, Vec<(&'static str, String)>) {
    // Only addresses on the internet can be shown by Discord or a phone.
    let img = n.image.clone().filter(|i| i.starts_with("https://"));
    match a.kind.as_str() {
        "discord" => {
            let mut e = json!({ "title": n.title, "description": n.body, "color": 0x2f7bf5, "footer": { "text": server } });
            if !link.is_empty() { e["url"] = json!(link); }
            if let Some(i) = img { e["thumbnail"] = json!({ "url": i }); }
            (json!({ "username": server, "embeds": [e] }), vec![])
        }
        "ntfy" => {
            let mut h = vec![("Title", ascii(&format!("{server}: {}", n.title))), ("Tags", match n.event { "added" => "tv", "requests" => "inbox_tray", "recordings" => "red_circle", _ => "warning" }.into())];
            if n.event == "problems" { h.push(("Priority", "high".into())); }
            if !link.is_empty() { h.push(("Click", link.into())); }
            if let Some(i) = img { h.push(("Attach", i)); }
            (Value::String(n.body.clone()), h)
        }
        _ => (json!({ "event": n.event, "title": n.title, "body": n.body, "image": n.image, "link": link, "server": server, "time": now() }), vec![]),
    }
}
/// Headers only carry plain letters; ntfy reads `=?UTF-8?B?…?=` for the rest.
fn ascii(s: &str) -> String {
    if s.is_ascii() { return s.into(); }
    use base64::Engine; format!("=?UTF-8?B?{}?=", base64::engine::general_purpose::STANDARD.encode(s))
}
async fn send(app: &App, a: &Alert, n: &Note) -> anyhow::Result<()> {
    let st = app.settings(); let link = st.public_url.trim_end_matches('/').to_string();
    let (body, headers) = shape(a, n, &st.name, &link);
    let mut r = app.http.post(a.url.trim()).timeout(Duration::from_secs(20));
    for (k, v) in headers { r = r.header(k, v); }
    r = match body { Value::String(s) => r.body(s), v => r.json(&v) };
    // The address can hold a secret, so it must not reach the log.
    let res = r.send().await.map_err(|e| e.without_url())?;
    if !res.status().is_success() { anyhow::bail!("it answered {}", res.status()); }
    Ok(())
}
/// To everyone who wants this kind of message. Failures go to the log; a hook that is down must not stop the rest.
pub async fn tell(app: &App, n: Note) {
    for a in app.settings().alerts.iter().filter(|a| a.events.iter().any(|e| e == n.event)) {
        if let Err(e) = send(app, a, &n).await { tracing::warn!("message to {} not sent: {e:#}", if a.name.is_empty() { &a.kind } else { &a.name }); }
    }
}

#[derive(Deserialize)]
pub struct Try { kind: String, url: String }
pub async fn test(State(app): S, _: Admin, Json(b): Json<Try>) -> R<Json<Value>> {
    let a = Alert { kind: b.kind, url: b.url, events: vec![], ..Default::default() }; check(&a)?;
    let n = Note { event: "added", title: "Mako can reach you".into(), body: "Messages from your server will look like this.".into(), image: None };
    send(&app, &a, &n).await.map_err(|e| E::bad(format!("That did not arrive: {e:#}.")))?;
    Ok(Json(json!({})))
}

/* ---------- Noticing what to say ---------- */

#[derive(sqlx::FromRow, Clone)]
struct New { kind: String, title: String, year: Option<i64>, poster: Option<String>, season: Option<i64>, number: Option<i64>, added: i64 }

/// "Dune (2021)" or "The Bear: 3 new episodes (S3 E1 to E3)", one line each, the newest first.
pub fn added_note(rows: &[(String, String, Option<i64>, Option<String>, Option<(i64, i64)>)]) -> Option<Note> {
    let mut by: BTreeMap<(String, String), (Option<i64>, Option<String>, Vec<(i64, i64)>)> = BTreeMap::new();
    let mut order = vec![];
    for (kind, title, year, poster, ep) in rows {
        let k = (kind.clone(), title.clone());
        if !by.contains_key(&k) { order.push(k.clone()); }
        let e = by.entry(k).or_insert((*year, poster.clone(), vec![]));
        if let Some(x) = ep { e.2.push(*x); }
    }
    if order.is_empty() { return None; }
    let line = |k: &(String, String)| {
        let (year, _, eps) = &by[k];
        if k.0 == "movie" { return format!("{}{}", k.1, year.map(|y| format!(" ({y})")).unwrap_or_default()); }
        let mut eps = eps.clone(); eps.sort(); eps.dedup();
        match eps.as_slice() {
            [] => k.1.clone(),
            [(s, e)] => format!("{}: S{s} E{e}", k.1),
            [(s, a), .., (t, b)] if s == t => format!("{}: {} new episodes (S{s} E{a} to E{b})", k.1, eps.len()),
            _ => format!("{}: {} new episodes", k.1, eps.len()),
        }
    };
    let mut lines: Vec<String> = order.iter().take(12).map(line).collect();
    if order.len() > 12 { lines.push(format!("and {} more", order.len() - 12)); }
    let title = if order.len() == 1 { format!("New: {}", order[0].1) } else { format!("{} new on the server", order.len()) };
    Some(Note { event: "added", title, body: lines.join("\n"), image: by[&order[0]].1.clone() })
}

pub async fn run(app: Arc<App>) {
    // What is there when the server starts is not news.
    let mut since: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(added), 0) FROM files").fetch_one(&app.db).await.unwrap_or(0);
    let mut asked: HashMap<i64, (String, String)> = requests(&app).await.unwrap_or_default();
    let mut recs: HashSet<i64> = sqlx::query_scalar("SELECT id FROM recordings WHERE state IN ('done', 'failed')").fetch_all(&app.db).await.unwrap_or_default().into_iter().collect();
    let mut low = false;
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        // Whoever adds the first place wants to hear what happens from then on, not what already did.
        if app.settings().alerts.is_empty() {
            since = sqlx::query_scalar("SELECT COALESCE(MAX(added), 0) FROM files").fetch_one(&app.db).await.unwrap_or(since);
            if let Ok(a) = requests(&app).await { asked = a; }
            if let Ok(r) = sqlx::query_scalar::<_, i64>("SELECT id FROM recordings WHERE state IN ('done', 'failed')").fetch_all(&app.db).await { recs = r.into_iter().collect(); }
            continue;
        }
        // New files, once nothing has arrived for three minutes.
        let rows: Vec<New> = sqlx::query_as("SELECT t.kind, t.title, t.year, t.poster, e.season, e.number, f.added FROM files f JOIN titles t ON t.id = f.title_id LEFT JOIN episodes e ON e.id = f.episode_id WHERE f.added > ? ORDER BY f.added DESC").bind(since).fetch_all(&app.db).await.unwrap_or_default();
        if let Some(last) = rows.iter().map(|r| r.added).max() && last < now() - 180 {
            since = last;
            let list: Vec<_> = rows.iter().map(|r| (r.kind.clone(), r.title.clone(), r.year, r.poster.clone(), r.season.zip(r.number))).collect();
            if let Some(n) = added_note(&list) { tell(&app, n).await; }
        }
        // Requests that were made, answered or ran into trouble.
        if let Ok(now_asked) = requests(&app).await {
            for (id, (state, stage)) in &now_asked {
                let was = asked.get(id);
                if was == Some(&(state.clone(), stage.clone())) { continue; }
                let r: Option<(String, Option<i64>, Option<String>, String, String, String, String)> = sqlx::query_as("SELECT r.title, r.year, r.poster, u.name, r.detail, r.kind, r.artist FROM requests r JOIN users u ON u.id = r.user_id WHERE r.id = ?").bind(id).fetch_optional(&app.db).await.ok().flatten();
                let Some((title, year, poster, who, detail, kind, artist)) = r else { continue };
                let name = match &*kind { "album" => format!("{title} by {artist}"), "artist" => format!("albums by {title}"), _ => format!("{title}{}", year.map(|y| format!(" ({y})")).unwrap_or_default()) };
                let n = match (was, state.as_str(), stage.as_str()) {
                    (None, "waiting", _) => Some(("requests", format!("{who} asked for {name}"), "It waits for your answer under Requests.".to_string())),
                    (None, "approved", _) => Some(("requests", format!("{who} asked for {name}"), "It is on its way.".to_string())),
                    (_, "done", _) => Some(("requests", format!("Ready: {name}"), format!("Asked for by {who}, and now on the server."))),
                    (_, _, "problem") => Some(("problems", format!("A request is stuck: {name}"), if detail.is_empty() { format!("{} could not take it.", crate::arr::Which::of(&kind).name()) } else { detail })),
                    _ => None,
                };
                if let Some((event, title, body)) = n { tell(&app, Note { event, title, body, image: poster }).await; }
            }
            asked = now_asked;
        }
        // Recordings that finished or failed.
        let fin: Vec<(i64, String, String, String, String, Option<String>)> = sqlx::query_as("SELECT id, state, title, sub, channel, error FROM recordings WHERE state IN ('done', 'failed') ORDER BY stop DESC LIMIT 200").fetch_all(&app.db).await.unwrap_or_default();
        for (id, state, title, sub, channel, error) in fin {
            if !recs.insert(id) { continue; }
            let name = if sub.is_empty() { title } else { format!("{title}: {sub}") };
            let n = if state == "done" { Note { event: "recordings", title: format!("Recorded: {name}"), body: format!("From {channel}."), image: None } }
                else { Note { event: "problems", title: format!("Not recorded: {name}"), body: error.unwrap_or_else(|| format!("Recording from {channel} failed.")), image: None } };
            tell(&app, n).await;
        }
        // The disk filling up stops recordings and rewinding, so it is said once each time it happens.
        let free = crate::stream::disk(&app.cfg.data).map_or(f64::MAX, |d| d.free as f64);
        if free < 5e9 && !low { low = true; tell(&app, Note { event: "problems", title: "The server's disk is nearly full".into(), body: format!("{:.1} GB left where Mako keeps recordings and rewinding. Recordings stop when it runs out.", free / 1e9), image: None }).await; }
        if free > 8e9 { low = false; }
    }
}
async fn requests(app: &App) -> anyhow::Result<HashMap<i64, (String, String)>> {
    Ok(sqlx::query_as::<_, (i64, String, String)>("SELECT id, state, stage FROM requests WHERE NOT hidden").fetch_all(&app.db).await?.into_iter().map(|(i, a, b)| (i, (a, b))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ep(t: &str, s: i64, e: i64) -> (String, String, Option<i64>, Option<String>, Option<(i64, i64)>) { ("show".into(), t.into(), None, None, Some((s, e))) }
    #[test] fn one_message_for_a_season() {
        let n = added_note(&[ep("The Bear", 3, 3), ep("The Bear", 3, 1), ep("The Bear", 3, 2), ("movie".into(), "Dune".into(), Some(2021), Some("https://x/p.jpg".into()), None)]).unwrap();
        assert_eq!(n.title, "2 new on the server");
        assert_eq!(n.body, "The Bear: 3 new episodes (S3 E1 to E3)\nDune (2021)");
        let one = added_note(&[ep("Severance", 2, 5)]).unwrap();
        assert_eq!((one.title.as_str(), one.body.as_str()), ("New: Severance", "Severance: S2 E5"));
        assert!(added_note(&[]).is_none());
    }
    #[test] fn shapes() {
        let a = Alert { kind: "discord".into(), url: "https://discord.com/api/webhooks/1/x".into(), events: vec!["added".into()], ..Default::default() };
        assert!(check(&a).is_ok());
        let n = Note { event: "added", title: "New: Dune".into(), body: "Dune (2021)".into(), image: Some("frame:3".into()) };
        let (b, _) = shape(&a, &n, "Mako", "");
        assert_eq!(b["embeds"][0]["title"], "New: Dune"); assert!(b["embeds"][0].get("thumbnail").is_none());
        let (b, h) = shape(&Alert { kind: "ntfy".into(), ..a.clone() }, &n, "Café", "https://m.example");
        assert_eq!(b, json!("Dune (2021)")); assert!(h.iter().any(|(k, v)| *k == "Title" && v.starts_with("=?UTF-8?B?"))); assert!(h.iter().any(|(k, _)| *k == "Click"));
        assert!(check(&Alert { url: "https://example.com/hook".into(), ..a }).is_err());
    }
}
