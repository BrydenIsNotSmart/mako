//! Movies and shows that are not on this server: what is popular, search, and a page for each. Music is in `tunes`.
//! From TMDB when there is a key. Without one, from Radarr, Sonarr and TVmaze.
use std::{collections::{HashMap, HashSet}, sync::{Arc, Mutex}};

use axum::{Json, extract::{Path, Query, State}};
use futures::{StreamExt, future::join_all, stream};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{app::{App, E, R, S, now}, arr::{self, Known, Which}, auth::User, images, meta::{self, s, year}, parse::{age_of, fold}, requests::{self, Req}, tunes};

#[derive(Default)]
pub struct Finds { cache: Mutex<HashMap<String, (i64, Arc<Value>)>>, pub fresh: tunes::Fresh }
pub const HOUR: i64 = 3600;
impl Finds {
    pub async fn keep(&self, key: String, ttl: i64, get: impl Future<Output = anyhow::Result<Value>>) -> anyhow::Result<Arc<Value>> {
        if let Some((_, v)) = self.cache.lock().unwrap().get(&key).filter(|(t, _)| *t > now()) { return Ok(v.clone()); }
        let v = Arc::new(get.await?);
        let mut m = self.cache.lock().unwrap();
        let t = now(); m.retain(|_, (until, _)| *until > t);
        if m.len() >= 1500 { m.clear(); }
        m.insert(key, (now() + ttl, v.clone()));
        Ok(v)
    }
}
pub async fn tmdb(app: &App, path: &str, q: &[(&str, &str)], ttl: i64) -> anyhow::Result<Arc<Value>> { app.finds.keep(format!("{path}{q:?}{}", app.settings().language), ttl, meta::tmdb(app, path, q)).await }
pub async fn ask_arr(app: &App, w: Which, path: &str, q: &[(&str, &str)], ttl: i64) -> anyhow::Result<Arc<Value>> { let c = w.conf(app); app.finds.keep(format!("{}{path}{q:?}", c.url), ttl, arr::call(app, w, &c, Method::GET, path, q, None)).await }

/// Whether there is anything to show this person: for family only when things can be asked for.
pub fn may(app: &App, u: &User) -> bool {
    let c = app.settings(); let apps = c.radarr.on() || c.sonarr.on() || c.lidarr.on();
    if u.admin { apps || !app.tmdb_key().is_empty() } else { u.request > 0 && apps }
}
fn allowed(app: &App, u: &User) -> R<()> { if may(app, u) { Ok(()) } else if u.admin { Err(E::bad("Connect Radarr, Sonarr or Lidarr, or add a TMDB key, to discover movies, shows and music.")) } else { Err(E::denied("Discover is turned off for your account.")) } }

/// One movie or show out there. Known by its TMDB number, or a show by its TheTVDB number when that is all there is.
#[derive(Clone, Default, Debug)]
pub struct Item { pub kind: &'static str, pub tmdb: Option<i64>, pub tvdb: Option<i64>, pub title: String, pub year: Option<i64>, pub date: Option<String>, pub overview: String, pub poster: Option<String>, pub backdrop: Option<String>, pub rating: Option<f64>, pub genres: Vec<String>, pub age: Option<i64> }
pub fn reference(tmdb: Option<i64>, tvdb: Option<i64>) -> String { match (tmdb, tvdb) { (Some(t), _) => t.to_string(), (_, Some(t)) => format!("tvdb-{t}"), _ => String::new() } }
pub fn numbers(kind: &str, id: &str) -> R<(Option<i64>, Option<i64>)> {
    let n = |x: &str| x.parse::<i64>().ok().filter(|n| *n > 0).ok_or_else(E::not_found);
    match id.strip_prefix("tvdb-") { Some(t) if kind == "show" => Ok((None, Some(n(t)?))), Some(_) => Err(E::not_found()), None => Ok((Some(n(id)?), None)) }
}
pub fn kind_of(k: &str) -> R<&'static str> { match k { "movie" => Ok("movie"), "show" => Ok("show"), _ => Err(E::not_found()) } }

const MOVIE_GENRES: &[(i64, &str)] = &[(28, "Action"), (12, "Adventure"), (16, "Animation"), (35, "Comedy"), (80, "Crime"), (99, "Documentary"), (18, "Drama"), (10751, "Family"), (14, "Fantasy"), (36, "History"), (27, "Horror"), (10402, "Music"), (9648, "Mystery"), (10749, "Romance"), (878, "Science Fiction"), (53, "Thriller"), (10752, "War"), (37, "Western")];
const SHOW_GENRES: &[(i64, &str)] = &[(10759, "Action & Adventure"), (16, "Animation"), (35, "Comedy"), (80, "Crime"), (99, "Documentary"), (18, "Drama"), (10751, "Family"), (10762, "Kids"), (9648, "Mystery"), (10764, "Reality"), (10765, "Sci-Fi & Fantasy"), (10768, "War & Politics"), (37, "Western")];
fn genres_of(kind: &str) -> &'static [(i64, &'static str)] { if kind == "movie" { MOVIE_GENRES } else { SHOW_GENRES } }

/// Card pictures are small, and marked as passing so they do not pile up.
fn pic(size: &str, v: &Value) -> Option<String> { s(v).map(|p| format!("https://image.tmdb.org/t/p/{size}{p}{}", images::PASSING)) }
pub fn from_tmdb(v: &Value, kind: Option<&'static str>) -> Option<Item> {
    let kind = kind.or(match v["media_type"].as_str() { Some("movie") => Some("movie"), Some("tv") => Some("show"), _ => None })?;
    let (t, d) = if kind == "movie" { ("title", "release_date") } else { ("name", "first_air_date") };
    Some(Item {
        kind, tmdb: v["id"].as_i64(), title: s(&v[t])?, year: year(&v[d]), date: s(&v[d]), overview: s(&v["overview"]).unwrap_or_default(), poster: pic("w342", &v["poster_path"]), backdrop: pic("w1280", &v["backdrop_path"]),
        rating: v["vote_average"].as_f64().filter(|r| *r > 0.0), genres: meta::genres(v["genre_ids"].as_array().into_iter().flatten().filter_map(|g| genres_of(kind).iter().find(|x| Some(x.0) == g.as_i64())).map(|x| x.1.to_string())), ..Default::default()
    })
}
fn from_arr(v: &Value, kind: &'static str) -> Option<Item> {
    let art = |what: &str, size: &str| v["images"].as_array()?.iter().find(|i| i["coverType"] == what).and_then(|i| s(&i["remoteUrl"])).map(|u| format!("{}{}", u.replace("/t/p/original/", &format!("/t/p/{size}/")), images::PASSING));
    let id = |k: &str| v[k].as_i64().filter(|i| *i > 0);
    let (tmdb, tvdb) = (id("tmdbId"), id("tvdbId")); if tmdb.or(tvdb).is_none() { return None; }
    Some(Item {
        kind, tmdb, tvdb, title: s(&v["title"])?, year: v["year"].as_i64().filter(|y| *y > 0), date: s(&v[if kind == "movie" { "inCinemas" } else { "firstAired" }]).map(|d| d.chars().take(10).collect()), overview: s(&v["overview"]).unwrap_or_default(), poster: art("poster", "w342"), backdrop: art("fanart", "w1280"),
        rating: v["ratings"]["tmdb"]["value"].as_f64().or(v["ratings"]["value"].as_f64()).filter(|r| *r > 0.0), genres: meta::genres(v["genres"].as_array().into_iter().flatten().filter_map(s)), age: s(&v["certification"]).and_then(|c| age_of(&c)),
    })
}
/// Shows that are on television or a streaming service today, the best known first.
async fn airing(app: &App) -> anyhow::Result<Vec<Item>> {
    let day = |ago: i64| (chrono::Local::now() - chrono::Duration::days(ago)).format("%Y-%m-%d").to_string(); let base = meta::tvmaze_base(); let base = &base;
    let get = async |path: &str, day: String, country: bool| { let mut q = vec![("date", &*day)]; if country { q.push(("country", "US")); } app.finds.keep(format!("maze{path}{day}"), 6 * HOUR, meta::get(app, &format!("{base}{path}"), None, &q)).await };
    // A few days, because on some hardly anything comes out.
    let (a, b, c, d) = tokio::join!(get("/schedule/web", day(0), false), get("/schedule/web", day(1), false), get("/schedule/web", day(2), false), get("/schedule", day(0), true));
    if a.is_err() && d.is_err() { a?; return Ok(vec![]); }
    let web = [a, b, c].map(Result::unwrap_or_default); let air = d.unwrap_or_default();
    let mut seen = HashSet::new();
    let mut all: Vec<&Value> = web.iter().flat_map(|w| w.as_array().into_iter().flatten()).map(|e| &e["_embedded"]["show"]).chain(air.as_array().into_iter().flatten().map(|e| &e["show"]))
        .filter(|x| matches!(x["type"].as_str(), Some("Scripted" | "Animation" | "Documentary" | "Reality")) && x["language"] == "English" && x["externals"]["thetvdb"].is_i64() && !x["genres"].as_array().is_some_and(|g| g.iter().any(|g| g == "Adult")) && seen.insert(x["id"].as_i64())).collect();
    all.sort_by_key(|x| (-x["weight"].as_i64().unwrap_or(0), x["type"] != "Scripted"));
    Ok(all.into_iter().take(40).filter_map(|x| Some(Item {
        kind: "show", tvdb: x["externals"]["thetvdb"].as_i64(), title: s(&x["name"])?, year: year(&x["premiered"]), date: s(&x["premiered"]), overview: meta::plain(&s(&x["summary"]).unwrap_or_default()), poster: s(&x["image"]["original"]).map(|u| u + images::PASSING), rating: x["rating"]["average"].as_f64(),
        genres: meta::genres(x["genres"].as_array().into_iter().flatten().filter_map(s)), ..Default::default()
    })).collect())
}

struct Listed { title: String, items: Vec<Item>, pages: i64 }
/// What one row holds. The same names are used for the rows and for the pages behind "See all".
async fn row(app: &App, u: &User, id: &str, page: i64) -> anyhow::Result<Option<Listed>> {
    let p: Vec<&str> = id.split(':').collect(); let limit = u.max_age.filter(|_| !u.admin);
    if let ["app", what] = p[..] {
        let (title, items) = match what {
            "airing" => ("Shows on right now", airing(app).await?),
            _ => {
                let v = ask_arr(app, Which::Radarr, "/importlist/movie", &[("includeRecommendations", "true"), ("includeTrending", "true"), ("includePopular", "true")], 3 * HOUR).await?;
                let (t, flag) = match what { "trending" => ("Trending movies", "isTrending"), "popular" => ("Popular movies", "isPopular"), "suggested" => ("More like your movies", "isRecommendation"), _ => return Ok(None) };
                (t, v.as_array().into_iter().flatten().filter(|m| m[flag] == true).filter_map(|m| from_arr(m, "movie")).collect())
            }
        };
        return Ok(Some(Listed { title: title.into(), items, pages: 1 }));
    }
    let (at, kind) = (page.clamp(1, 500).to_string(), p.get(1).and_then(|k| kind_of(k).ok()));
    let day = |off: i64| (chrono::Local::now() + chrono::Duration::days(off)).format("%Y-%m-%d").to_string();
    let (today, ago, ahead, soon) = (day(0), day(-60), day(1), day(150));
    let mut q: Vec<(&str, &str)> = vec![("page", &at)];
    let mut find = |more: &[(&'static str, &'static str)]| q.extend(more);
    // Talk shows, news and soaps would fill every list of popular shows.
    const SERIES: (&str, &str) = ("without_genres", "10763,10767,10766");
    let (title, path) = match (p[0], kind) {
        ("trending", None) if p.len() == 1 => ("Trending this week".to_string(), "/trending/all/week".to_string()),
        ("trending", Some("movie")) => ("Trending movies".into(), "/trending/movie/week".into()), ("trending", Some(_)) => ("Trending shows".into(), "/trending/tv/week".into()),
        ("popular", Some("movie")) => { find(&[("sort_by", "popularity.desc"), ("vote_count.gte", "50")]); ("Popular movies".into(), "/discover/movie".into()) }
        ("popular", Some(_)) => { find(&[("sort_by", "popularity.desc"), ("vote_count.gte", "50"), SERIES]); ("Popular shows".into(), "/discover/tv".into()) }
        ("best", Some("movie")) => { find(&[("sort_by", "vote_average.desc"), ("vote_count.gte", "3000")]); ("Best rated movies".into(), "/discover/movie".into()) }
        ("best", Some(_)) => { find(&[("sort_by", "vote_average.desc"), ("vote_count.gte", "800"), SERIES]); ("Best rated shows".into(), "/discover/tv".into()) }
        ("new", Some("movie")) => { find(&[("sort_by", "popularity.desc"), ("with_release_type", "2|3|4")]); q.extend([("primary_release_date.gte", &*ago), ("primary_release_date.lte", &*today)]); ("New movies".into(), "/discover/movie".into()) }
        ("new", Some(_)) => { find(&[("sort_by", "popularity.desc"), SERIES]); q.extend([("first_air_date.gte", &*ago), ("first_air_date.lte", &*today)]); ("New shows".into(), "/discover/tv".into()) }
        ("soon", Some("movie")) => { find(&[("sort_by", "popularity.desc")]); q.extend([("primary_release_date.gte", &*ahead), ("primary_release_date.lte", &*soon)]); ("Coming soon".into(), "/discover/movie".into()) }
        ("genre", Some(k)) => {
            let Some((_, name)) = p.get(2).and_then(|g| g.parse::<i64>().ok()).and_then(|g| genres_of(k).iter().find(|x| x.0 == g)) else { return Ok(None) };
            find(&[("sort_by", "popularity.desc"), ("vote_count.gte", "20")]); q.push(("with_genres", p[2])); (name.to_string(), if k == "movie" { "/discover/movie" } else { "/discover/tv" }.into())
        }
        ("like", Some(k)) if p.len() == 3 && p[2].chars().all(|c| c.is_ascii_digit()) => {
            let name: Option<String> = sqlx::query_scalar(&format!("SELECT t.title FROM titles t WHERE t.kind = ? AND t.provider = 'tmdb' AND t.provider_id = ? AND {}", u.sees())).bind(k).bind(p[2]).fetch_optional(&app.db).await?;
            (name.map(|n| format!("Because you watched {n}")).unwrap_or("More like this".into()), format!("/{}/{}/recommendations", if k == "movie" { "movie" } else { "tv" }, p[2]))
        }
        _ => return Ok(None),
    };
    if let Some(a) = limit {
        // TMDB can leave out most of what will not be shown; each title is still checked below.
        if path == "/discover/movie" { q.extend([("certification_country", "US"), ("certification.lte", if a >= 18 { "R" } else if a >= 13 { "PG-13" } else if a >= 10 { "PG" } else { "G" })]); }
        if path == "/discover/tv" && a < 14 && p[0] != "genre" { q.push(("with_genres", "10762|10751|16")); }
    }
    let v = tmdb(app, &path, &q, 3 * HOUR).await?;
    Ok(Some(Listed { title, items: v["results"].as_array().into_iter().flatten().filter_map(|x| from_tmdb(x, kind)).filter(|i| i.poster.is_some()).collect(), pages: v["total_pages"].as_i64().unwrap_or(1).min(500) }))
}

/// Only what someone may watch. Unrated things stay hidden from people with an age limit, as they do in the library.
pub async fn suitable(app: &App, u: &User, items: Vec<Item>) -> Vec<Item> {
    let Some(a) = u.max_age.filter(|_| !u.admin) else { return items };
    stream::iter(items).map(async |mut i| {
        if i.age.is_none() && !app.tmdb_key().is_empty() && let Some(id) = i.tmdb {
            let path = if i.kind == "movie" { format!("/movie/{id}/release_dates") } else { format!("/tv/{id}/content_ratings") };
            i.age = tmdb(app, &path, &[], 7 * 24 * HOUR).await.ok().and_then(|v| meta::cert(app, i.kind, &v["results"])).and_then(|c| age_of(&c));
        }
        i.age.is_some_and(|x| x <= a).then_some(i)
    }).buffered(12).filter_map(async |x| x).collect().await
}

/// What is on the server, for telling what is not.
pub struct Shelf { by_id: HashMap<(bool, i64), (i64, bool)>, by_name: HashMap<(bool, String), Vec<(i64, Option<i64>, bool)>> }
impl Shelf {
    pub async fn load(app: &App, u: Option<&User>) -> anyhow::Result<Self> {
        let sees = u.map(User::sees).unwrap_or("1".into());
        let all: Vec<(i64, String, String, Option<i64>, Option<String>, Option<String>, bool)> = sqlx::query_as(&format!("SELECT t.id, t.kind, t.title, t.year, t.provider, t.provider_id, ({sees}) FROM titles t")).fetch_all(&app.db).await?;
        let mut m = Shelf { by_id: HashMap::new(), by_name: HashMap::new() };
        for (id, kind, title, year, provider, pid, ok) in all {
            let movie = kind == "movie";
            match pid.and_then(|p| p.parse().ok()).filter(|_| provider.as_deref() == Some("tmdb")) { Some(p) => { let e = m.by_id.entry((movie, p)).or_insert((id, ok)); if ok { *e = (id, ok); } } None => m.by_name.entry((movie, fold(&title))).or_default().push((id, year, ok)) }
        }
        Ok(m)
    }
    /// The title here, and whether this person may open it.
    pub fn find(&self, kind: &str, tmdb: Option<i64>, title: &str, year: Option<i64>) -> Option<(i64, bool)> {
        let movie = kind == "movie";
        if let Some(h) = tmdb.and_then(|t| self.by_id.get(&(movie, t))) { return Some(*h); }
        // Found without TMDB, so only the name and year can tell.
        self.by_name.get(&(movie, fold(title)))?.iter().find(|x| match (x.1, year) { (Some(a), Some(b)) => (a - b).abs() <= 1, _ => true }).map(|x| (x.0, x.2))
    }
}
pub struct Marks { shelf: Shelf, asked: Vec<Req>, known: Arc<Known> }
impl Marks {
    pub async fn load(app: &App, u: &User) -> anyhow::Result<Self> { Ok(Marks { shelf: Shelf::load(app, Some(u)).await?, asked: requests::open(app).await?, known: app.arr.known() }) }
    fn json(&self, i: &Item) -> Value {
        let here = self.shelf.find(i.kind, i.tmdb, &i.title, i.year); let mine: Vec<&Req> = self.asked.iter().filter(|r| r.is(i.kind, i.tmdb, i.tvdb)).collect();
        let coming = || if i.kind == "movie" { i.tmdb.and_then(|t| self.known.movies.get(&t)).is_some_and(|m| m.monitored || m.has_file) } else { self.known.show(i.tmdb, i.tvdb).is_some_and(|s| s.monitored && s.seasons.iter().any(|x| x.season_number > 0 && x.monitored)) };
        let state = if here.is_some() { "here" } else if mine.iter().any(|r| r.state == "approved") || coming() { "coming" } else if !mine.is_empty() { "waiting" } else { "" };
        json!({ "kind": i.kind, "id": reference(i.tmdb, i.tvdb), "title": i.title, "year": i.year, "date": i.date, "overview": i.overview, "poster": i.poster, "backdrop": i.backdrop, "rating": i.rating, "genres": i.genres,
            "titleId": here.filter(|h| h.1).map(|h| h.0), "state": state, "progress": mine.iter().find(|r| r.state == "approved").and_then(|r| r.progress) })
    }
    /// For the rows, which are about what is not here.
    pub fn away(&self, items: &[Item]) -> Vec<Value> { items.iter().map(|i| self.json(i)).filter(|v| v["state"] != "here").collect() }
}

#[derive(Deserialize)]
pub struct Front { #[serde(default)] kind: String, /// Apps from before there was music do not say this, and get none
    #[serde(default)] music: i64 }
pub async fn front(State(app): S, u: User, Query(q): Query<Front>) -> R<Json<Value>> {
    allowed(&app, &u)?;
    let (keyed, c) = (!app.tmdb_key().is_empty(), app.settings()); let tunes = c.lidarr.on() && (q.music == 1 || q.kind == "music"); let seen = keyed || c.radarr.on() || c.sonarr.on();
    let (movies, shows) = (seen && !matches!(&*q.kind, "show" | "music"), seen && !matches!(&*q.kind, "movie" | "music"));
    let mut ids: Vec<String> = vec![]; let mut add = |on: bool, id: &str| if on { ids.push(id.into()) };
    if !movies && !shows { if tunes { ids = tunes::rows(&app, &u).await?; } }
    else if keyed {
        add(true, match &*q.kind { "movie" => "trending:movie", "show" => "trending:show", _ => "trending" });
        let recent: Vec<(String, String)> = sqlx::query_as(&format!("SELECT t.kind, t.provider_id FROM progress p LEFT JOIN episodes e ON p.kind = 'episode' AND e.id = p.item_id JOIN titles t ON t.id = CASE p.kind WHEN 'movie' THEN p.item_id ELSE e.title_id END
            WHERE p.user_id = ? AND t.provider = 'tmdb' AND (t.kind = 'movie' AND ? OR t.kind = 'show' AND ?) AND {} GROUP BY t.id ORDER BY MAX(p.updated) DESC LIMIT 2", u.sees())).bind(u.id).bind(movies).bind(shows).fetch_all(&app.db).await?;
        add(tunes && q.kind.is_empty(), "music:top");
        let mut like = recent.iter().map(|(k, id)| format!("like:{k}:{id}"));
        add(movies, "new:movie"); if let Some(l) = like.next() { add(true, &l); }
        add(shows, "popular:show"); add(movies, "popular:movie"); add(shows, "new:show"); if let Some(l) = like.next() { add(true, &l); }
        add(movies, "soon:movie"); add(movies, "best:movie"); add(shows, "best:show");
    } else {
        for x in ["app:trending", "app:suggested", "app:popular"] { add(movies && c.radarr.on(), x); }
        add(shows, "app:airing"); add(tunes && q.kind.is_empty(), "music:top");
    }
    let air = if tunes { Some(tunes::Air::load(&app, &u).await?) } else { None }; let marks = Marks::load(&app, &u).await?;
    let rows = join_all(ids.iter().map(async |id| (id.clone(), match &air {
        Some(a) if id.starts_with("music:") => tunes::row(&app, &u, id, 1, a).await.map(Option::unwrap_or_default),
        _ => match row(&app, &u, id, 1).await { Ok(Some(l)) => Ok((l.title, marks.away(&suitable(&app, &u, l.items).await), l.pages)), Ok(None) => Ok(Default::default()), Err(e) => Err(e) }
    }))).await;
    let mut trouble = None;
    // Something at the top is not repeated in every row below.
    let mut lead = HashSet::new(); let mut out = vec![];
    for (n, (id, r)) in rows.into_iter().enumerate() {
        let (title, items, pages) = match r { Ok(x) => x, Err(e) => { tracing::warn!("discover: {e:#}"); trouble = Some(format!("{e:#}")); continue } };
        let list: Vec<Value> = items.into_iter().filter(|v| { let k = format!("{}{}", v["kind"], v["id"]); if n == 0 { lead.insert(k); true } else { !lead.contains(&k) } }).collect();
        if list.len() > 2 || (n == 0 && !list.is_empty()) { out.push(json!({ "id": id, "title": title, "items": list, "more": pages > 1 })); }
    }
    if out.is_empty() && let Some(t) = trouble { return Err(E::bad(format!("Nothing could be loaded: {}.", t.trim_end_matches('.')))); }
    let genres = |k: &str| genres_of(k).iter().map(|(id, n)| json!({ "row": format!("genre:{k}:{id}"), "name": n })).collect::<Vec<_>>();
    if !movies && !shows && tunes { return Ok(Json(json!({ "rows": out, "genres": tunes::GENRES.iter().map(|(id, n)| json!({ "row": format!("music:genre:{id}"), "name": n })).collect::<Vec<_>>(), "kinds": kinds(&app) }))); }
    Ok(Json(json!({ "rows": out, "kinds": kinds(&app), "genres": if keyed && q.kind == "movie" { genres("movie") } else if keyed && q.kind == "show" { genres("show") } else { vec![] } })))
}
/// What there is to look through.
fn kinds(app: &App) -> Vec<&'static str> { let c = app.settings(); let seen = !app.tmdb_key().is_empty() || c.radarr.on() || c.sonarr.on(); [("movie", seen), ("show", seen), ("music", c.lidarr.on())].into_iter().filter(|k| k.1).map(|k| k.0).collect() }
#[derive(Deserialize)]
pub struct Page { row: String, #[serde(default)] page: i64 }
pub async fn list(State(app): S, u: User, Query(q): Query<Page>) -> R<Json<Value>> {
    allowed(&app, &u)?;
    let page = q.page.max(1); let sorry = |e: anyhow::Error| E::bad(format!("That could not be loaded: {e:#}."));
    if q.row.starts_with("music:") && tunes::on(&app) {
        let (title, items, pages) = tunes::row(&app, &u, &q.row, page, &tunes::Air::load(&app, &u).await?).await.map_err(sorry)?.ok_or_else(E::not_found)?;
        return Ok(Json(json!({ "title": title, "items": items, "page": page, "pages": pages })));
    }
    let l = row(&app, &u, &q.row, page).await.map_err(sorry)?.ok_or_else(E::not_found)?;
    let items = suitable(&app, &u, l.items).await;
    Ok(Json(json!({ "title": l.title, "items": Marks::load(&app, &u).await?.away(&items), "page": page, "pages": l.pages })))
}
#[derive(Deserialize)]
pub struct Words { q: String, #[serde(default)] music: i64 }
pub async fn search(State(app): S, u: User, Query(q): Query<Words>) -> R<Json<Value>> {
    allowed(&app, &u)?;
    let q = (q.q.trim().chars().take(100).collect::<String>(), q.music == 1); if q.0.chars().count() < 2 { return Ok(Json(json!([]))); }
    let tunes = async { if q.1 && tunes::on(&app) { anyhow::Ok(tunes::search(&app, &u, &q.0, &tunes::Air::load(&app, &u).await?).await) } else { Ok(vec![]) } };
    let films = films(&app, &u, &q.0);
    let (films, tunes) = tokio::join!(films, tunes); let (mut films, mut tunes) = (films?, tunes?);
    // Somebody's name in full is about them, unless a film is called that as well.
    let first = tunes.first().is_some_and(|t| tunes::exactly(t, &q.0)) && !films.iter().any(|f| tunes::exactly(f, &q.0));
    if first { tunes.append(&mut films); films = tunes; } else { films.append(&mut tunes); } Ok(Json(json!(films)))
}
async fn films(app: &App, u: &User, q: &str) -> R<Vec<Value>> {
    let mut items: Vec<Item>;
    if !app.tmdb_key().is_empty() {
        let v = tmdb(app, "/search/multi", &[("query", q)], HOUR).await.map_err(|e| E::bad(format!("The search did not work: {e:#}.")))?;
        items = v["results"].as_array().into_iter().flatten().filter_map(|x| from_tmdb(x, None)).collect();
    } else {
        let one = async |w: Which, path: &str, kind: &'static str| { if !w.conf(app).on() { return vec![]; } match ask_arr(app, w, path, &[("term", q)], HOUR).await { Ok(v) => v.as_array().into_iter().flatten().filter_map(|x| from_arr(x, kind)).take(12).collect::<Vec<_>>(), Err(e) => { tracing::warn!("discover: {e}"); vec![] } } };
        let (m, t) = tokio::join!(one(Which::Radarr, "/movie/lookup", "movie"), one(Which::Sonarr, "/series/lookup", "show"));
        items = vec![]; let (mut m, mut t) = (m.into_iter(), t.into_iter());
        loop { match (m.next(), t.next()) { (None, None) => break, (a, b) => items.extend(a.into_iter().chain(b)) } }
    }
    items.truncate(24);
    let items = suitable(app, u, items).await; let marks = Marks::load(app, u).await?;
    Ok(items.iter().map(|i| marks.json(i)).collect())
}

/// Everything about one of them, before anything is added about this server.
pub struct Full { pub item: Item, pub meta: Value, pub seasons: Vec<Value>, similar: Vec<Item> }
pub async fn full(app: &App, kind: &'static str, tmdb_id: Option<i64>, tvdb_id: Option<i64>) -> R<Full> {
    let gone = |e: anyhow::Error| if e.to_string() == "not found" { E::not_found() } else { E::bad(format!("That could not be loaded: {}.", e.to_string().trim_end_matches('.'))) };
    if let Some(id) = tmdb_id.filter(|_| !app.tmdb_key().is_empty()) {
        let (path, more) = if kind == "movie" { (format!("/movie/{id}"), "credits,release_dates,images,recommendations,videos") } else { (format!("/tv/{id}"), "aggregate_credits,content_ratings,images,recommendations,videos,external_ids") };
        let v = tmdb(app, &path, &[("append_to_response", more), ("include_image_language", "en,null")], 12 * HOUR).await.map_err(gone)?;
        let m = if kind == "movie" { meta::movie_of(app, &v) } else { meta::show_of(app, &v) };
        let mark = |p: &Option<String>, a: &str, b: &str| p.as_ref().map(|p| format!("{}{}", p.replace(a, b), images::PASSING));
        let date = s(&v[if kind == "movie" { "release_date" } else { "first_air_date" }]);
        let item = Item { kind, tmdb: Some(id), tvdb: v["external_ids"]["tvdb_id"].as_i64(), title: m.title.clone().unwrap_or_default(), year: m.year, date, overview: m.overview.clone(), poster: mark(&m.poster, "/w780/", "/w342/"), backdrop: mark(&m.backdrop, "", ""), rating: m.rating, genres: m.genres.clone(), age: m.age() };
        let trailer = v["videos"]["results"].as_array().into_iter().flatten().filter(|x| x["site"] == "YouTube" && x["type"] == "Trailer").max_by_key(|x| x["official"] == true).and_then(|x| s(&x["key"]));
        let people: Vec<Value> = m.people.iter().map(|p| { let mut p = p.clone(); if let Some(i) = p["image"].as_str() { p["image"] = json!(format!("{i}{}", images::PASSING)); } p }).collect();
        let seasons = v["seasons"].as_array().into_iter().flatten().filter(|x| x["season_number"].as_i64().is_some_and(|n| n > 0)).map(|x| json!({ "number": x["season_number"], "episodes": x["episode_count"], "aired": x["air_date"] })).collect();
        return Ok(Full { meta: json!({ "tagline": m.tagline, "runtime": m.runtime, "certificate": m.certificate, "people": people, "logo": mark(&m.logo, "", ""), "trailer": trailer, "network": s(&v["networks"][0]["name"]) }), seasons, similar: v["recommendations"]["results"].as_array().into_iter().flatten().filter_map(|x| from_tmdb(x, Some(kind))).filter(|i| i.poster.is_some()).collect(), item });
    }
    let v = if kind == "movie" { ask_arr(app, Which::Radarr, "/movie/lookup/tmdb", &[("tmdbId", &tmdb_id.unwrap_or(0).to_string())], 12 * HOUR).await.map_err(gone)? }
        else { ask_arr(app, Which::Sonarr, "/series/lookup", &[("term", &tvdb_id.map(|t| format!("tvdb:{t}")).unwrap_or_else(|| format!("tmdb:{}", tmdb_id.unwrap_or(0))))], 12 * HOUR).await.map_err(gone)? };
    let v = if kind == "show" { &v[0] } else { &*v };
    let mut item = from_arr(v, kind).ok_or_else(E::not_found)?;
    if tmdb_id.is_none() { item.tmdb = None; }
    let seasons = v["seasons"].as_array().into_iter().flatten().filter(|x| x["seasonNumber"].as_i64().is_some_and(|n| n > 0)).map(|x| json!({ "number": x["seasonNumber"], "episodes": null, "aired": null })).collect();
    let logo = v["images"].as_array().and_then(|a| a.iter().find(|i| i["coverType"] == "clearlogo")).and_then(|i| s(&i["remoteUrl"])).map(|u| u + images::PASSING);
    Ok(Full { meta: json!({ "tagline": "", "runtime": v["runtime"].as_i64().filter(|r| *r > 0), "certificate": s(&v["certification"]), "people": [], "logo": logo, "trailer": s(&v["youTubeTrailerId"]), "network": s(&v["network"]) }), seasons, similar: vec![], item })
}
/// How much of each season is here or on its way.
pub async fn seasons(app: &App, i: &Item, all: &[Value], title: Option<i64>) -> R<Vec<Value>> {
    let have: HashMap<i64, i64> = match title { Some(t) => sqlx::query_as("SELECT e.season, COUNT(DISTINCT e.number) FROM episodes e JOIN files f ON f.episode_id = e.id WHERE e.title_id = ? GROUP BY e.season").bind(t).fetch_all(&app.db).await?.into_iter().collect(), None => HashMap::new() };
    let known = app.arr.known(); let series = known.show(i.tmdb, i.tvdb); let asked = requests::open(app).await?;
    let asked: Vec<&Req> = asked.iter().filter(|r| r.is("show", i.tmdb, i.tvdb)).collect();
    Ok(all.iter().map(|x| {
        let n = x["number"].as_i64().unwrap_or(0); let got = have.get(&n).copied().unwrap_or(0); let sn = series.and_then(|s| s.season(n));
        let caught_up = got > 0 && (x["episodes"].as_i64().is_some_and(|e| e > 0 && got >= e) || (x["episodes"].is_null() && sn.is_none()) || sn.is_some_and(|s| s.statistics.episode_count > 0 && got >= s.statistics.episode_count));
        let state = if caught_up { "here" } else if asked.iter().any(|r| r.state == "approved" && r.covers(n)) || (series.is_some_and(|s| s.monitored) && sn.is_some_and(|s| s.monitored)) { "coming" } else if asked.iter().any(|r| r.covers(n)) { "waiting" } else if got > 0 { "partly" } else { "" };
        json!({ "number": n, "episodes": x["episodes"], "aired": x["aired"], "have": got, "state": state })
    }).collect())
}
pub async fn about(State(app): S, u: User, Path((kind, id)): Path<(String, String)>) -> R<Json<Value>> {
    allowed(&app, &u)?;
    if matches!(&*kind, "album" | "artist") && tunes::on(&app) { return Ok(Json(tunes::about(&app, &u, &kind, &id).await?)); }
    let kind = kind_of(&kind)?;
    let (a, b) = match id.strip_prefix("maze-").and_then(|m| m.parse::<i64>().ok()) {
        // A show in the library that was recognised with TVmaze.
        Some(m) if kind == "show" => {
            let v = app.finds.keep(format!("maze{m}"), 24 * HOUR, meta::get(&app, &format!("{}/shows/{m}", meta::tvmaze_base()), None, &[])).await.map_err(|_| E::not_found())?;
            (None, Some(v["externals"]["thetvdb"].as_i64().ok_or_else(|| E::bad("This show cannot be looked up."))?))
        }
        _ => numbers(kind, &id)?,
    };
    let f = full(&app, kind, a, b).await?;
    if u.max_age.is_some_and(|x| !u.admin && f.item.age.is_none_or(|y| y > x)) { return Err(E::denied("This is not available for your account.")); }
    let (marks, similar) = tokio::join!(Marks::load(&app, &u), suitable(&app, &u, f.similar)); let marks = marks?;
    let mut v = marks.json(&f.item);
    for (k, x) in f.meta.as_object().unwrap() { v[k] = x.clone(); }
    let here = marks.shelf.find(kind, f.item.tmdb, &f.item.title, f.item.year);
    v["hue"] = json!(match f.item.poster.as_ref().or(f.item.backdrop.as_ref()) { Some(p) => images::hue(&app, p).await, None => None });
    v["seasons"] = json!(if kind == "show" { seasons(&app, &f.item, &f.seasons, here.map(|h| h.0)).await? } else { vec![] });
    let mine = marks.asked.iter().filter(|r| r.is(kind, f.item.tmdb, f.item.tvdb)).map(|r| r.json(&u, None)).collect::<Vec<_>>();
    v["requests"] = json!(mine); v["similar"] = json!(marks.away(&similar));
    v["may"] = requests::asks(&app, &u)[kind].clone();
    Ok(Json(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn references() {
        assert_eq!(numbers("show", "tvdb-5").ok(), Some((None, Some(5)))); assert_eq!(numbers("movie", "7").ok(), Some((Some(7), None)));
        for (k, x) in [("movie", "tvdb-5"), ("show", "../x"), ("show", "0"), ("show", "-3"), ("movie", "")] { assert!(numbers(k, x).is_err(), "{k} {x}"); }
        assert_eq!(reference(Some(7), Some(5)), "7"); assert_eq!(reference(None, Some(5)), "tvdb-5");
    }
    #[test] fn reads_both() {
        let t = from_tmdb(&json!({ "media_type": "tv", "id": 9, "name": "X", "first_air_date": "2020-02-01", "poster_path": "/a.jpg", "genre_ids": [10765] }), None).unwrap();
        assert_eq!((t.kind, t.tmdb, t.year, t.poster.as_deref(), t.genres.len()), ("show", Some(9), Some(2020), Some("https://image.tmdb.org/t/p/w342/a.jpg#d"), 2));
        assert!(from_tmdb(&json!({ "media_type": "person", "id": 9, "name": "X" }), None).is_none());
        let a = from_arr(&json!({ "title": "Y", "year": 2001, "tmdbId": 0, "tvdbId": 3, "certification": "TV-14", "images": [{ "coverType": "poster", "remoteUrl": "https://image.tmdb.org/t/p/original/b.jpg" }] }), "show").unwrap();
        assert_eq!((a.tmdb, a.tvdb, a.age, a.poster.as_deref()), (None, Some(3), Some(14), Some("https://image.tmdb.org/t/p/w342/b.jpg#d")));
    }
    #[test] fn shelf() {
        let s = Shelf { by_id: HashMap::from([((true, 1), (10, true))]), by_name: HashMap::from([((true, fold("Dune")), vec![(20, Some(1984), false)])]) };
        assert_eq!(s.find("movie", Some(1), "?", None), Some((10, true))); assert_eq!(s.find("show", Some(1), "?", None), None);
        assert_eq!(s.find("movie", Some(5), "Dune", Some(2021)), None); assert_eq!(s.find("movie", Some(5), "Dune", Some(1985)), Some((20, false)));
    }
}
