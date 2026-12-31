//! Mako's Watch together API. Native apps and Jellyfin share the SyncPlay clock.
use crate::{
    app::{App, R, S},
    auth::User,
    jellyfin::native,
};
use axum::{
    Json,
    extract::{Path, State},
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct Start {
    pub kind: String,
    pub id: Value,
    #[serde(default)]
    pub position: f64,
    #[serde(default = "yes")]
    pub playing: bool,
}
fn yes() -> bool {
    true
}

pub async fn start(State(app): S, u: User, Json(b): Json<Start>) -> R<Json<Value>> {
    Ok(Json(json!({"code":native::start(&app,u,b).await?})))
}

pub async fn list(State(app): S, u: User) -> R<Json<Vec<Value>>> {
    Ok(Json(native::list(&app, &u).await?))
}

/// The Home row needs a card for recordings and channels as well as library titles.
pub async fn cards(app: &App, u: &User) -> R<Vec<Value>> {
    let mut out = vec![];
    for party in native::list(app, u).await? {
        let id = &party["id"];
        // Keep non-library cards stable when other groups join or leave.
        let card_id = || {
            -1 - party["code"]
                .as_str()
                .and_then(|s| s.get(..7))
                .and_then(|s| i64::from_str_radix(s, 16).ok())
                .unwrap_or_default()
        };
        let mut card = match party["kind"].as_str() {
            Some("movie" | "episode") => {
                let Some(n) = id.as_i64() else { continue };
                let title = if party["kind"] == "episode" {
                    let Some(t) = sqlx::query_scalar::<_, i64>("SELECT title_id FROM episodes WHERE id=?")
                        .bind(n)
                        .fetch_optional(&app.db)
                        .await?
                    else {
                        continue;
                    };
                    t
                } else {
                    n
                };
                let Some(c) = crate::catalog::fetch(app, u, &format!("AND t.id = {title}")).await?.pop() else {
                    continue;
                };
                c.json()
            }
            Some("channel") => {
                let ch = id.as_str().unwrap_or_default();
                let Ok(c) = crate::live::channel(app, ch).await else { continue };
                let poster = (!c.logo.is_empty()).then(|| format!("logo:{ch}"));
                json!({"id":card_id(),"kind":"movie","title":c.name,"poster":poster,"genres":[],"watched":false,"left":0})
            }
            Some("recording") => {
                let Some(title) =
                    sqlx::query_scalar::<_, String>("SELECT title FROM recordings WHERE id=? AND state='done'")
                        .bind(id.as_i64())
                        .fetch_optional(&app.db)
                        .await?
                else {
                    continue;
                };
                json!({"id":card_id(),"kind":"movie","title":title,"genres":[],"watched":false,"left":0})
            }
            _ => continue,
        };
        card["together"] = party;
        out.push(card);
    }
    Ok(out)
}

#[derive(Deserialize)]
pub struct Listen {
    me: String,
    rev: Option<u64>,
}
pub async fn listen(State(app): S, u: User, Path(code): Path<String>, Json(b): Json<Listen>) -> R<Json<Value>> {
    Ok(Json(native::listen(&app, u, &code, &b.me, b.rev).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
pub struct Tell {
    pub me: String,
    pub seen: u64,
    pub ready: bool,
    pub position: Option<f64>,
    #[serde(rename = "do")]
    pub order: String,
    pub to: Option<f64>,
    pub kind: Option<String>,
    pub id: Value,
    pub on: Value,
    pub on_kind: Option<String>,
}
pub async fn tell(State(app): S, u: User, Path(code): Path<String>, Json(b): Json<Tell>) -> R<Json<Value>> {
    Ok(Json(native::tell(&app, &u, &code, b).await?))
}
pub async fn leave(State(app): S, u: User, Path(code): Path<String>, Json(b): Json<Listen>) -> Json<Value> {
    native::leave(&app, &u, &code, &b.me);
    Json(json!({}))
}
