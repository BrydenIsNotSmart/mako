//! Somebody's own year in watching: what, how much, when, and what that says about them. Any year, any time, live TV included.
//! It is made from the same history the owner's dashboard uses, and only ever shows a person their own.
use std::collections::{BTreeMap, HashMap};

use axum::{Json, extract::{Query, State}};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{app::{R, S}, auth::User};

#[derive(Deserialize)]
pub struct Ask { year: Option<i64>, /// Minutes east of UTC where the person is, so days and hours are theirs
    tz: Option<i64> }

#[derive(sqlx::FromRow, Clone, Debug)]
pub struct Sit { pub kind: String, pub title_id: Option<i64>, pub title: String, pub sub: String, pub art: Option<String>, pub secs: f64, pub started: i64 }

/// Day number and hour where the person is.
fn local(t: i64, tz: i64) -> (i64, i64) { let l = t + tz * 60; (l.div_euclid(86400), l.rem_euclid(86400) / 3600) }
/// Monday is 0.
fn weekday(day: i64) -> i64 { (day + 3).rem_euclid(7) }
/// Days since 1970 to month (0 to 11), the same arithmetic as for dates elsewhere.
fn month(day: i64) -> usize { let z = day + 719_468; let doe = z - z.div_euclid(146_097) * 146_097; let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; let mp = (5 * (doe - (365 * yoe + yoe / 4 - yoe / 100)) + 2) / 153; (if mp < 10 { mp + 2 } else { mp - 10 }) as usize }
/// Seconds since 1970 at the start of 1 January.
pub fn year_start(y: i64) -> i64 { let y1 = y - 1; (365 * (y - 1970) + (y1 / 4 - 1969 / 4) - (y1 / 100 - 1969 / 100) + (y1 / 400 - 1969 / 400)) * 86400 }

/// Everything worked out from one year's sittings. Kept apart from the database so it can be tested.
pub fn work(sits: &[Sit], tz: i64) -> Value {
    let sits: Vec<&Sit> = sits.iter().filter(|s| s.secs >= 60.0).collect();
    let total: f64 = sits.iter().map(|s| s.secs).sum();
    let mut kinds: HashMap<&str, f64> = HashMap::new();
    let (mut months, mut hours, mut days) = ([0f64; 12], [0f64; 24], [0f64; 7]);
    let mut per_day: BTreeMap<i64, f64> = BTreeMap::new();
    let mut binge: HashMap<(i64, i64), (usize, String)> = HashMap::new();
    struct Top { title: String, art: Option<String>, secs: f64, count: usize, kind: String, id: Option<i64> }
    let mut tops: HashMap<String, Top> = HashMap::new();
    for s in &sits {
        *kinds.entry(match s.kind.as_str() { "movie" => "movies", "episode" => "shows", "channel" => "live", _ => "recordings" }).or_default() += s.secs;
        let (day, hour) = local(s.started, tz);
        months[month(day)] += s.secs; hours[hour as usize] += s.secs; days[weekday(day) as usize] += s.secs; *per_day.entry(day).or_default() += s.secs;
        if s.kind == "episode" && let Some(t) = s.title_id { let b = binge.entry((t, day)).or_insert((0, s.title.clone())); b.0 += 1; }
        // Episodes count under their show, channels under their name.
        let key = match (s.kind.as_str(), s.title_id) { ("channel", _) => format!("c:{}", s.title), (_, Some(t)) => format!("t:{t}"), _ => format!("r:{}", s.title) };
        let t = tops.entry(key).or_insert(Top { title: s.title.clone(), art: s.art.clone(), secs: 0.0, count: 0, kind: s.kind.clone(), id: s.title_id });
        t.secs += s.secs; t.count += 1; if t.art.is_none() { t.art = s.art.clone(); }
    }
    let mut tops: Vec<Top> = tops.into_values().collect();
    tops.sort_by(|a, b| b.secs.total_cmp(&a.secs).then_with(|| a.title.cmp(&b.title)));
    let list = |want: &[&str], n: usize| tops.iter().filter(|t| want.contains(&t.kind.as_str())).take(n).map(|t| json!({ "title": t.title, "art": t.art, "hours": t.secs / 3600.0, "times": t.count, "id": t.id, "kind": t.kind })).collect::<Vec<_>>();
    // The longest run of days with at least ten minutes.
    let (mut streak, mut run, mut last) = (0, 0, i64::MIN);
    for (d, secs) in &per_day { if *secs < 600.0 { continue; } run = if *d == last + 1 { run + 1 } else { 1 }; last = *d; streak = streak.max(run); }
    let busiest = per_day.iter().max_by(|a, b| a.1.total_cmp(b.1)).map(|(d, s)| json!({ "day": d * 86400 - tz * 60, "hours": s / 3600.0 }));
    let most = binge.into_values().max_by_key(|b| (b.0, b.1.clone())).filter(|b| b.0 >= 3).map(|b| json!({ "title": b.1, "episodes": b.0 }));
    let peak = (0..24).max_by(|a, b| hours[*a].total_cmp(&hours[*b])).unwrap_or(20);
    let share = |k: &str| kinds.get(k).copied().unwrap_or(0.0) / total.max(1.0);
    let late: f64 = [22, 23, 0, 1, 2, 3].iter().map(|h| hours[*h]).sum::<f64>() / total.max(1.0);
    let early: f64 = (5..10).map(|h| hours[h]).sum::<f64>() / total.max(1.0);
    let weekend = (days[5] + days[6]) / total.max(1.0);
    // One word for how this person watches, from the clearest sign there is.
    let kind = if total < 3600.0 { "Just getting started" } else if most.as_ref().is_some_and(|b| b["episodes"].as_u64().unwrap_or(0) >= 6) { "Binge watcher" } else if share("live") > 0.5 { "Channel surfer" }
        else if late > 0.35 { "Night owl" } else if early > 0.25 { "Early bird" } else if weekend > 0.55 { "Weekend watcher" } else if share("movies") > 0.6 { "Film lover" } else if share("shows") > 0.6 { "Series devotee" } else { "All-rounder" };
    let count = |k: &str| sits.iter().filter(|s| s.kind == k).map(|s| (s.title_id, if k == "episode" { s.sub.clone() } else { String::new() })).collect::<std::collections::HashSet<_>>().len();
    json!({
        "hours": total / 3600.0, "sittings": sits.len(), "days": per_day.values().filter(|s| **s >= 600.0).count(), "streak": streak,
        "split": { "movies": share("movies"), "shows": share("shows"), "live": share("live"), "recordings": share("recordings") },
        "movies": count("movie"), "episodes": count("episode"), "shows": tops.iter().filter(|t| t.kind == "episode").count(), "channels": tops.iter().filter(|t| t.kind == "channel").count(),
        "topShows": list(&["episode"], 5), "topMovies": list(&["movie"], 5), "topChannels": list(&["channel"], 5),
        "months": months.map(|s| s / 3600.0), "hoursOfDay": hours.map(|s| s / 3600.0), "weekdays": days.map(|s| s / 3600.0),
        "peak": peak, "busiest": busiest, "binge": most, "kind": kind,
    })
}

pub async fn mine(State(app): S, u: User, Query(q): Query<Ask>) -> R<Json<Value>> {
    let tz = q.tz.unwrap_or(0).clamp(-14 * 60, 14 * 60);
    let years: Vec<i64> = sqlx::query_scalar("SELECT DISTINCT CAST(strftime('%Y', started + ? * 60, 'unixepoch') AS INTEGER) AS y FROM watches WHERE user_id = ? ORDER BY y DESC").bind(tz).bind(u.id).fetch_all(&app.db).await?;
    let year = q.year.map(|y| y.clamp(1970, 9999)).or(years.first().copied()).unwrap_or_else(|| 1970 + crate::app::now() / 31_556_952);
    let (from, to) = (year_start(year) - tz * 60, year_start(year + 1) - tz * 60);
    let get = |a: i64, b: i64| sqlx::query_as::<_, Sit>("SELECT w.kind, w.title_id, w.title, w.sub, CASE WHEN w.kind = 'channel' THEN 'logo:' || w.item ELSE COALESCE((SELECT poster FROM titles WHERE id = w.title_id), w.art) END AS art, w.secs, w.started FROM watches w WHERE w.user_id = ? AND w.started >= ? AND w.started < ?").bind(u.id).bind(a).bind(b).fetch_all(&app.db);
    let sits = get(from, to).await?;
    let mut v = work(&sits, tz);
    // Genres by time spent, from the titles that are still here.
    let mut genres: HashMap<String, f64> = HashMap::new();
    let ids: Vec<i64> = sits.iter().filter_map(|s| s.title_id).collect::<std::collections::HashSet<_>>().into_iter().collect();
    if !ids.is_empty() {
        let rows: Vec<(i64, String)> = sqlx::query_as(&format!("SELECT id, genres FROM titles WHERE id IN ({})", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(","))).fetch_all(&app.db).await?;
        let g: HashMap<i64, Vec<String>> = rows.into_iter().map(|(i, g)| (i, serde_json::from_str(&g).unwrap_or_default())).collect();
        for s in sits.iter().filter(|s| s.secs >= 60.0) { for x in s.title_id.and_then(|t| g.get(&t)).into_iter().flatten() { *genres.entry(x.clone()).or_default() += s.secs; } }
    }
    let mut g: Vec<(String, f64)> = genres.into_iter().collect(); g.sort_by(|a, b| b.1.total_cmp(&a.1));
    v["genres"] = json!(g.iter().take(5).map(|(n, s)| json!({ "name": n, "hours": s / 3600.0 })).collect::<Vec<_>>());
    let before: f64 = get(year_start(year - 1) - tz * 60, from).await?.iter().filter(|s| s.secs >= 60.0).map(|s| s.secs).sum();
    v["lastYear"] = json!(if before > 0.0 { Some(before / 3600.0) } else { None });
    v["year"] = json!(year); v["years"] = json!(years); v["name"] = json!(u.name);
    Ok(Json(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sit(kind: &str, t: Option<i64>, title: &str, sub: &str, secs: f64, at: i64) -> Sit { Sit { kind: kind.into(), title_id: t, title: title.into(), sub: sub.into(), art: None, secs, started: at } }
    #[test] fn dates() {
        assert_eq!(year_start(1970), 0); assert_eq!(year_start(2026), 1_767_225_600); assert_eq!(year_start(2025), 1_735_689_600);
        assert_eq!(month(year_start(2026) / 86400), 0); assert_eq!(month((year_start(2026) + 59 * 86400) / 86400), 2);
        assert_eq!(weekday(year_start(2026) / 86400), 3); // 1 January 2026 was a Thursday
    }
    #[test] fn a_year() {
        let d = year_start(2026) + 30 * 86400; // a Saturday
        let mut s = vec![sit("movie", Some(1), "Dune", "", 9000.0, d + 20 * 3600)];
        for i in 0..6 { s.push(sit("episode", Some(2), "The Bear", &format!("S1 E{i}"), 1800.0, d + 86400 + i * 1800 + 14 * 3600)); }
        s.push(sit("channel", None, "KZTV", "", 30.0, d)); // too short to count
        s.push(sit("channel", None, "KZTV", "", 3600.0, d + 2 * 86400 + 23 * 3600));
        let v = work(&s, 0);
        assert_eq!(v["sittings"], 8); assert_eq!(v["movies"], 1); assert_eq!(v["episodes"], 6); assert_eq!(v["shows"], 1); assert_eq!(v["channels"], 1);
        assert_eq!(v["streak"], 3); assert_eq!(v["binge"]["episodes"], 6); assert_eq!(v["kind"], "Binge watcher");
        assert_eq!(v["topShows"][0]["title"], "The Bear"); assert_eq!(v["topMovies"][0]["hours"], 2.5);
        assert_eq!(v["months"][0], 2.5); assert_eq!(v["months"][1], 4.0);
        // Where the person is decides the day: 23:00 in UTC is the next day at UTC+2.
        let w = work(&[sit("movie", Some(1), "Dune", "", 3600.0, d + 23 * 3600)], 120);
        assert_eq!(w["busiest"]["day"].as_i64().unwrap(), d + 86400 - 7200);
    }
}
