//! Read-only Jellyfin guide backed by Mako's channel mappings and XMLTV listings.
use axum::{Json, extract::{RawQuery, State}};
use serde_json::{Value, json};

use crate::app::{App, E, R, S, now};
use super::{auth::JfUser, ids::{Id, iso_time, secs_to_ticks}, items::Params};

const FROM: &str = "FROM channels c JOIN programmes p ON p.ch = c.guide WHERE c.stale = 0";
const SELECT: &str = "SELECT c.id AS channel, c.name, p.id, p.start, p.stop, p.title, p.sub, p.descr, p.genre, p.movie, p.tag, p.season, p.episode";

#[derive(sqlx::FromRow)]
struct Program {
    channel: String, name: String, id: i64, start: i64, stop: i64, title: String,
    sub: String, descr: String, genre: String, movie: bool, tag: i64,
    season: Option<i64>, episode: Option<i64>,
}

impl Program {
    fn dto(self) -> Value {
        json!({
            "Id": Id::Program(self.channel.clone(), self.id).encode(),
            "ChannelId": Id::Channel(self.channel).encode(), "ChannelName": self.name,
            "Type": "Program", "MediaType": "Video", "IsFolder": false,
            "Name": self.title, "EpisodeTitle": self.sub, "Overview": self.descr,
            "StartDate": iso_time(self.start), "EndDate": iso_time(self.stop),
            "RunTimeTicks": secs_to_ticks((self.stop - self.start) as f64),
            "IndexNumber": self.episode, "ParentIndexNumber": self.season,
            "IsLive": self.tag == 1, "IsPremiere": self.tag == 2,
            "IsMovie": self.movie, "IsSeries": self.genre == "series" || self.episode.is_some(),
            "IsSports": self.genre == "sports", "IsNews": self.genre == "news", "IsKids": self.genre == "kids",
            "Genres": if self.genre.is_empty() { vec![] } else { vec![self.genre] }
        })
    }
}

pub async fn info(State(app): S, u: JfUser) -> R<Json<Value>> {
    u.user.live()?;
    let (start, end): (Option<i64>, Option<i64>) = sqlx::query_as(&format!("SELECT MIN(p.start), MAX(p.stop) {FROM}"))
        .fetch_one(&app.db).await?;
    let t = now();
    Ok(Json(json!({ "StartDate": iso_time(start.unwrap_or(t)), "EndDate": iso_time(end.unwrap_or(t)) })))
}

pub(super) async fn current(app: &App, channel: &str) -> R<Option<Value>> {
    let row: Option<Program> = sqlx::query_as(&format!(
        "{SELECT} {FROM} AND c.id = ?1 AND p.start <= ?2 AND p.stop > ?2 ORDER BY p.start DESC LIMIT 1"
    )).bind(channel).bind(now()).fetch_optional(&app.db).await?;
    Ok(row.map(Program::dto))
}

pub(super) async fn one(app: &App, channel: &str, id: i64) -> R<Value> {
    let row: Program = sqlx::query_as(&format!("{SELECT} {FROM} AND c.id = ? AND p.id = ?"))
        .bind(channel).bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    Ok(row.dto())
}

pub async fn programs(State(app): S, u: JfUser, RawQuery(raw): RawQuery, body: Option<Json<Value>>) -> R<Json<Value>> {
    u.user.live()?;
    let mut params = Params::parse(raw.as_deref());
    if let Some(Json(Value::Object(fields))) = body {
        for (key, value) in fields {
            let text = match value {
                Value::String(s) => s,
                Value::Array(a) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(","),
                Value::Number(_) | Value::Bool(_) => value.to_string(),
                _ => continue,
            };
            params.0.insert(key.to_ascii_lowercase(), text);
        }
    }
    let start = params.usize("startIndex").unwrap_or(0);
    let limit = params.usize("limit").unwrap_or(1000).min(5000);
    let channels = params.list("channelIds").iter().map(|id| match Id::decode(id) {
        Some(Id::Channel(ch)) => Ok(ch),
        _ => Err(E::bad("Invalid channel ID.")),
    }).collect::<R<Vec<_>>>()?;
    let mut from = FROM.to_string();
    if !channels.is_empty() { from += " AND c.id IN (SELECT value FROM json_each(?1))"; }
    for (key, column) in [("minStartDate", "p.start >="), ("maxStartDate", "p.start <="),
                          ("minEndDate", "p.stop >="), ("maxEndDate", "p.stop <=")] {
        if let Some(date) = params.get(key) {
            let t = chrono::DateTime::parse_from_rfc3339(date).map_err(|_| E::bad("Invalid guide date."))?.timestamp();
            from += &format!(" AND {column} {t}");
        }
    }
    let t = now();
    for (key, cond) in [
        ("isAiring", format!("p.start <= {t} AND p.stop > {t}")),
        ("hasAired", format!("p.stop <= {t}")),
        ("isMovie", "p.movie".into()), ("isSeries", "p.genre = 'series' OR p.episode IS NOT NULL".into()),
        ("isNews", "p.genre = 'news'".into()), ("isKids", "p.genre = 'kids'".into()), ("isSports", "p.genre = 'sports'".into()),
    ] {
        if let Some(yes) = params.bool(key) { from += &format!(" AND {}({cond})", if yes { "" } else { "NOT " }); }
    }
    let channels = (!channels.is_empty()).then(|| json!(channels).to_string());
    let sql = format!("SELECT COUNT(*) {from}");
    let mut count = sqlx::query_scalar::<_, i64>(&sql);
    if let Some(ids) = &channels { count = count.bind(ids); }
    let total = count.fetch_one(&app.db).await?;
    let sql = format!("{SELECT} {from} ORDER BY p.start, c.ord, c.id, p.id LIMIT {limit} OFFSET {start}");
    let mut rows = sqlx::query_as::<_, Program>(&sql);
    if let Some(ids) = &channels { rows = rows.bind(ids); }
    let items: Vec<_> = rows.fetch_all(&app.db).await?.into_iter().map(Program::dto).collect();
    Ok(Json(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start })))
}
