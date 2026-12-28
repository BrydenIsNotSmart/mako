//! Titles, artwork and episode details from NFO files, TMDB or TVmaze.
use std::{path::{Path, PathBuf}, time::Duration};

use anyhow::{Context, bail};
use serde_json::{Value, json};

use crate::{app::App, images, parse::{age_of, fold}};

#[derive(Default, Debug, Clone)]
pub struct Meta {
    pub title: Option<String>, pub year: Option<i64>, pub overview: String, pub tagline: String, pub runtime: Option<i64>, pub rating: Option<f64>,
    pub certificate: Option<String>, pub genres: Vec<String>, pub people: Vec<Value>, pub poster: Option<String>, pub backdrop: Option<String>, pub logo: Option<String>,
    pub provider: Option<String>, pub provider_id: Option<String>, pub episodes: Vec<EpMeta>,
    /// The films it belongs with: a key (`tmdb:` and a number, or `nfo:` and a folded name) and the collection's name.
    pub set: Option<(String, String)>,
}
#[derive(Default, Debug, Clone)]
pub struct EpMeta { pub season: i64, pub number: i64, pub name: String, pub overview: String, pub aired: Option<String>, pub still: Option<String>, pub runtime: Option<i64> }
impl Meta {
    /// Fills only what is missing, so local files win over the internet.
    pub fn fill(&mut self, o: Meta) {
        macro_rules! opt { ($($f:ident),*) => { $( if self.$f.is_none() { self.$f = o.$f; } )* } }
        macro_rules! val { ($($f:ident),*) => { $( if self.$f.is_empty() { self.$f = o.$f; } )* } }
        opt!(title, year, runtime, rating, certificate, poster, backdrop, logo, provider, provider_id, set);
        val!(overview, tagline, genres, people, episodes);
    }
    pub fn age(&self) -> Option<i64> { self.certificate.as_deref().and_then(age_of) }
}

/// Providers disagree on names ("Sci-Fi & Fantasy", "Science-Fiction"); the library should not.
pub fn genres(raw: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for g in raw {
        for part in g.split(['&', '/', '|', ',']) {
            let p = match part.trim() { "" => continue, "Sci-Fi" | "Science-Fiction" | "SciFi" => "Science Fiction", "War" | "Politics" if g.contains('&') => part.trim(), "Children" | "Kids" => "Family", p => p }.to_string();
            if !out.contains(&p) { out.push(p); }
        }
    }
    out.truncate(5);
    out
}

pub async fn get(app: &App, url: &str, bearer: Option<&str>, query: &[(&str, &str)]) -> anyhow::Result<Value> {
    for wait in [1u64, 4, 10, 0] {
        let mut r = app.http.get(url).query(query).timeout(Duration::from_secs(20));
        if let Some(b) = bearer { r = r.bearer_auth(b); }
        // The URL can carry an API key, so it must not reach the log.
        match r.send().await.map_err(|e| e.without_url())? {
            x if x.status() == 429 && wait > 0 => tokio::time::sleep(Duration::from_secs(wait)).await,
            x if x.status() == 401 => bail!("the TMDB key was not accepted"),
            x if x.status() == 404 => bail!("not found"),
            x => return Ok(x.error_for_status().map_err(|e| e.without_url())?.json().await.map_err(|e| e.without_url())?),
        }
    }
    bail!("the metadata service is busy")
}
pub fn s(v: &Value) -> Option<String> { v.as_str().filter(|s| !s.is_empty()).map(str::to_string) }
pub fn year(v: &Value) -> Option<i64> { v.as_str().and_then(|s| s.get(..4)).and_then(|y| y.parse().ok()) }

#[derive(Clone, Debug)]
pub struct Candidate { pub provider: &'static str, pub id: String, pub title: String, pub year: Option<i64>, pub overview: String, pub poster: Option<String> }
impl Candidate { pub fn json(&self) -> Value { json!({ "provider": self.provider, "id": self.id, "title": self.title, "year": self.year, "overview": self.overview, "poster": self.poster }) } }

fn best(c: Vec<Candidate>, title: &str, year: Option<i64>) -> Option<Candidate> {
    let want = fold(title);
    c.into_iter().enumerate().filter_map(|(i, c)| {
        let mut score = -(i as i64);
        if fold(&c.title) == want { score += 50; } else if fold(&c.title).contains(&want) || want.contains(&fold(&c.title)) { score += 15; }
        match (year, c.year) { (Some(a), Some(b)) if a == b => score += 40, (Some(a), Some(b)) if (a - b).abs() <= 1 => score += 20, (Some(_), Some(_)) => score -= 40, _ => {} }
        // Better to leave a title unmatched than to dress it up as a different one.
        (score >= 30).then_some((score, c))
    }).max_by_key(|x| x.0).map(|x| x.1)
}

fn tmdb_base() -> String { std::env::var("MAKO_TMDB_URL").unwrap_or_else(|_| "https://api.themoviedb.org/3".into()) }
pub fn tvmaze_base() -> String { std::env::var("MAKO_TVMAZE_URL").unwrap_or_else(|_| "https://api.tvmaze.com".into()) }
pub async fn tmdb(app: &App, path: &str, q: &[(&str, &str)]) -> anyhow::Result<Value> {
    let (st, key) = (app.settings(), app.tmdb_key());
    let mut q = q.to_vec();
    q.push(("language", &st.language));
    // Long keys are v4 read tokens, short ones v3 keys. Both are shown on the same TMDB page.
    if key.len() > 40 { get(app, &format!("{}{path}", tmdb_base()), Some(&key), &q).await }
    else { q.push(("api_key", &key)); get(app, &format!("{}{path}", tmdb_base()), None, &q).await }
}
pub async fn check_tmdb(app: &App) -> anyhow::Result<()> { tmdb(app, "/configuration", &[]).await.map(|_| ()) }
fn pic(size: &str, v: &Value) -> Option<String> { s(v).map(|p| format!("https://image.tmdb.org/t/p/{size}{p}")) }

pub async fn search(app: &App, kind: &str, title: &str, year_: Option<i64>) -> anyhow::Result<Vec<Candidate>> {
    if !app.tmdb_key().is_empty() {
        let (path, tk, dk) = if kind == "movie" { ("/search/movie", "title", "release_date") } else { ("/search/tv", "name", "first_air_date") };
        let y = year_.map(|y| y.to_string());
        let mut out = vec![];
        // With the year first; files are sometimes named with the wrong one, so then without.
        for with_year in [true, false] {
            if with_year && y.is_none() { continue; }
            let mut q = vec![("query", title)];
            if with_year { q.push((if kind == "movie" { "year" } else { "first_air_date_year" }, y.as_deref().unwrap())); }
            let v = tmdb(app, path, &q).await?;
            out = v["results"].as_array().into_iter().flatten().take(12).map(|r| Candidate {
                provider: "tmdb", id: r["id"].to_string(), title: s(&r[tk]).unwrap_or_default(), year: year(&r[dk]), overview: s(&r["overview"]).unwrap_or_default(), poster: pic("w342", &r["poster_path"]),
            }).collect::<Vec<_>>();
            if !out.is_empty() { break; }
        }
        return Ok(out);
    }
    if kind == "movie" { return Ok(vec![]); }
    let v = get(app, &format!("{}/search/shows", tvmaze_base()), None, &[("q", title)]).await?;
    Ok(v.as_array().into_iter().flatten().map(|r| { let r = &r["show"]; Candidate {
        provider: "tvmaze", id: r["id"].to_string(), title: s(&r["name"]).unwrap_or_default(), year: year(&r["premiered"]), overview: plain(&s(&r["summary"]).unwrap_or_default()), poster: s(&r["image"]["medium"]),
    } }).collect())
}

pub async fn find(app: &App, kind: &str, title: &str, year: Option<i64>, hint: Option<&str>, seasons: &[i64]) -> anyhow::Result<Option<Meta>> {
    let keyed = !app.tmdb_key().is_empty();
    if let Some((p, id)) = hint.and_then(|h| h.split_once(':')) && id.chars().all(|c| c.is_ascii_digit()) {
        match p { "tmdb" if keyed => return fetch(app, kind, "tmdb", id, seasons).await.map(Some), "tvmaze" if kind == "show" => return fetch(app, kind, "tvmaze", id, seasons).await.map(Some), _ => {} }
    }
    if let Some(c) = best(search(app, kind, title, year).await?, title, year) { return fetch(app, kind, c.provider, &c.id, seasons).await.map(Some); }
    // Guides name the news and talk shows after whoever presents them now. The year is then that of the host.
    if kind == "show" && let Some(short) = crate::parse::without_host(title) && let Some(c) = best(search(app, kind, short, None).await?, short, None).filter(|c| fold(&c.title) == fold(short)) {
        let m = fetch(app, kind, c.provider, &c.id, seasons).await?;
        if m.genres.iter().any(|g| matches!(g.as_str(), "News" | "Talk")) { return Ok(Some(m)); }
    }
    Ok(None)
}

pub async fn fetch(app: &App, kind: &str, provider: &str, id: &str, seasons: &[i64]) -> anyhow::Result<Meta> {
    if !id.chars().all(|c| c.is_ascii_digit()) { bail!("bad id"); }
    let mut m = match (provider, kind) { ("tmdb", "movie") => tmdb_movie(app, id).await?, ("tmdb", _) => tmdb_show(app, id, seasons).await?, ("tvmaze", _) => tvmaze_show(app, id).await?, _ => bail!("unknown provider") };
    m.provider = Some(provider.into()); m.provider_id = Some(id.into());
    Ok(m)
}
fn people(cast: &Value, crew: &Value, role: impl Fn(&Value) -> String) -> Vec<Value> {
    let mut out: Vec<Value> = crew.as_array().into_iter().flatten().filter(|c| c["job"] == "Director").take(2).map(|c| json!({ "name": c["name"], "role": "Director", "image": pic("w185", &c["profile_path"]), "id": c["id"] })).collect();
    out.extend(cast.as_array().into_iter().flatten().take(18).map(|c| json!({ "name": c["name"], "role": role(c), "image": pic("w185", &c["profile_path"]), "id": c["id"] })));
    out
}
fn title_logo(v: &Value) -> Option<String> {
    let l = v["images"]["logos"].as_array()?;
    l.iter().find(|x| x["iso_639_1"] == "en" && x["file_path"].as_str().is_some_and(|p| p.ends_with(".png"))).and_then(|x| pic("w500", &x["file_path"]))
}
async fn tmdb_movie(app: &App, id: &str) -> anyhow::Result<Meta> {
    let v = tmdb(app, &format!("/movie/{id}"), &[("append_to_response", "credits,release_dates,images"), ("include_image_language", "en,null")]).await?;
    Ok(movie_of(app, &v))
}
/// The certificate where the server is, else the American one, from what TMDB lists under `results`.
pub fn cert(app: &App, kind: &str, results: &Value) -> Option<String> {
    let region = app.settings().language.split('-').nth(1).unwrap_or("US").to_string();
    let at = |r: &str| results.as_array().into_iter().flatten().find(|x| x["iso_3166_1"] == r).and_then(|x| if kind == "movie" { x["release_dates"].as_array()?.iter().find_map(|d| s(&d["certification"])) } else { s(&x["rating"]) });
    at(&region).or_else(|| at("US"))
}
pub fn movie_of(app: &App, v: &Value) -> Meta {
    Meta {
        title: s(&v["title"]), year: year(&v["release_date"]), overview: s(&v["overview"]).unwrap_or_default(), tagline: s(&v["tagline"]).unwrap_or_default(),
        runtime: v["runtime"].as_i64().filter(|r| *r > 0), rating: v["vote_average"].as_f64().filter(|r| *r > 0.0), certificate: cert(app, "movie", &v["release_dates"]["results"]),
        genres: genres(v["genres"].as_array().into_iter().flatten().filter_map(|g| s(&g["name"]))), people: people(&v["credits"]["cast"], &v["credits"]["crew"], |c| s(&c["character"]).unwrap_or_default()),
        poster: pic("w780", &v["poster_path"]), backdrop: pic("w1280", &v["backdrop_path"]), logo: title_logo(v), set: set_of(&v["belongs_to_collection"]), ..Default::default()
    }
}
/// TMDB's `belongs_to_collection`, when there is one.
pub fn set_of(c: &Value) -> Option<(String, String)> { Some((format!("tmdb:{}", c["id"].as_i64()?), s(&c["name"])?)) }
pub fn show_of(app: &App, v: &Value) -> Meta {
    Meta {
        title: s(&v["name"]), year: year(&v["first_air_date"]), overview: s(&v["overview"]).unwrap_or_default(), tagline: s(&v["tagline"]).unwrap_or_default(),
        runtime: v["episode_run_time"][0].as_i64(), rating: v["vote_average"].as_f64().filter(|r| *r > 0.0), certificate: cert(app, "show", &v["content_ratings"]["results"]),
        genres: genres(v["genres"].as_array().into_iter().flatten().filter_map(|g| s(&g["name"]))), people: people(&v["aggregate_credits"]["cast"], &Value::Null, |c| s(&c["roles"][0]["character"]).unwrap_or_default()),
        poster: pic("w780", &v["poster_path"]), backdrop: pic("w1280", &v["backdrop_path"]), logo: title_logo(v), ..Default::default()
    }
}
async fn tmdb_show(app: &App, id: &str, seasons: &[i64]) -> anyhow::Result<Meta> {
    let v = tmdb(app, &format!("/tv/{id}"), &[("append_to_response", "aggregate_credits,content_ratings,images"), ("include_image_language", "en,null")]).await?;
    let mut m = show_of(app, &v);
    for n in seasons {
        let Ok(v) = tmdb(app, &format!("/tv/{id}/season/{n}"), &[]).await else { continue };
        m.episodes.extend(v["episodes"].as_array().into_iter().flatten().map(|e| EpMeta { season: *n, number: e["episode_number"].as_i64().unwrap_or(0), name: s(&e["name"]).unwrap_or_default(), overview: s(&e["overview"]).unwrap_or_default(), aired: s(&e["air_date"]), still: pic("w500", &e["still_path"]), runtime: e["runtime"].as_i64() }));
    }
    Ok(m)
}
/// Every poster, backdrop and logo there is, the best liked first. `small` is for choosing, `src` for using.
pub async fn pictures(app: &App, kind: &str, provider: &str, id: &str) -> anyhow::Result<Value> {
    let one = |src: String, small: String| json!({ "src": src, "small": format!("{small}{}", images::PASSING) });
    if provider == "tvmaze" {
        let v = get(app, &format!("{}/shows/{id}/images", tvmaze_base()), None, &[]).await?;
        let of = |t: &str| v.as_array().into_iter().flatten().filter(|i| i["type"] == t).take(30).filter_map(|i| { let r = &i["resolutions"]; Some(one(s(&r["original"]["url"])?, s(&r["medium"]["url"]).or(s(&r["original"]["url"]))?)) }).collect::<Vec<_>>();
        return Ok(json!({ "poster": of("poster"), "backdrop": of("background"), "logo": [] }));
    }
    if provider != "tmdb" || app.tmdb_key().is_empty() { return Ok(json!({})); }
    let own = app.settings().language.split('-').next().unwrap_or("en").to_string();
    let v = tmdb(app, &format!("/{}/{id}/images", if kind == "movie" { "movie" } else { "tv" }), &[("include_image_language", &format!("{own},en,null"))]).await?;
    let of = |k: &str, big: &str, small: &str| v[k].as_array().into_iter().flatten().filter(|i| k != "logos" || i["file_path"].as_str().is_some_and(|p| p.ends_with(".png"))).take(40).filter_map(|i| Some(one(pic(big, &i["file_path"])?, pic(small, &i["file_path"])?))).collect::<Vec<_>>();
    Ok(json!({ "poster": of("posters", "w780", "w342"), "backdrop": of("backdrops", "w1280", "w780"), "logo": of("logos", "w500", "w300") }))
}
pub fn plain(html: &str) -> String {
    let mut out = String::new(); let mut tag = false;
    for c in html.chars() { match c { '<' => tag = true, '>' => tag = false, c if !tag => out.push(c), _ => {} } }
    out.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", " ").trim().to_string()
}
async fn tvmaze_show(app: &App, id: &str) -> anyhow::Result<Meta> {
    let v = get(app, &format!("{}/shows/{id}", tvmaze_base()), None, &[("embed[]", "episodes"), ("embed[]", "cast"), ("embed[]", "images")]).await?;
    let art = |kind: &str| v["_embedded"]["images"].as_array().into_iter().flatten().filter(|i| i["type"] == kind).max_by_key(|i| i["main"].as_bool().unwrap_or(false)).and_then(|i| s(&i["resolutions"]["original"]["url"]));
    Ok(Meta {
        title: s(&v["name"]), year: year(&v["premiered"]), overview: plain(&s(&v["summary"]).unwrap_or_default()), runtime: v["averageRuntime"].as_i64(), rating: v["rating"]["average"].as_f64(),
        genres: genres(v["genres"].as_array().into_iter().flatten().filter_map(s)),
        people: v["_embedded"]["cast"].as_array().into_iter().flatten().take(18).map(|c| json!({ "name": c["person"]["name"], "role": c["character"]["name"], "image": c["person"]["image"]["medium"] })).collect(),
        poster: s(&v["image"]["original"]), backdrop: art("background"),
        episodes: v["_embedded"]["episodes"].as_array().into_iter().flatten().map(|e| EpMeta { season: e["season"].as_i64().unwrap_or(0), number: e["number"].as_i64().unwrap_or(0), name: s(&e["name"]).unwrap_or_default(), overview: plain(&s(&e["summary"]).unwrap_or_default()), aired: s(&e["airdate"]), still: s(&e["image"]["original"]), runtime: e["runtime"].as_i64() }).collect(),
        ..Default::default()
    })
}

/* ---------- Local files ---------- */

pub fn nfo(path: &Path) -> anyhow::Result<Meta> {
    let text = String::from_utf8_lossy(&std::fs::read(path)?).into_owned();
    let mut r = quick_xml::Reader::from_str(&text);
    r.config_mut().check_end_names = false;
    let mut m = Meta::default();
    let (mut stack, mut buf, mut g, mut actor): (Vec<String>, String, Vec<String>, (String, String)) = Default::default();
    let mut ids: Vec<(String, String)> = vec![]; let mut id_type = String::new();
    use quick_xml::events::Event::*;
    loop {
        match r.read_event().context("bad NFO")? {
            Eof => break,
            Start(e) => {
                let n = String::from_utf8_lossy(e.name().as_ref()).to_lowercase();
                if n == "uniqueid" { id_type = e.try_get_attribute("type").ok().flatten().map(|a| String::from_utf8_lossy(&a.value).to_lowercase()).unwrap_or_default(); }
                stack.push(n); buf.clear();
            }
            Text(t) => buf += &t.decode().unwrap_or_default(),
            CData(t) => buf += &String::from_utf8_lossy(&t),
            GeneralRef(t) => { let n = String::from_utf8_lossy(&t).into_owned(); buf += match &*n { "amp" => "&", "lt" => "<", "gt" => ">", "quot" => "\"", "apos" => "'", _ => "" }; if let Ok(Some(c)) = t.resolve_char_ref() { buf.push(c); } }
            End(_) => {
                let n = stack.pop().unwrap_or_default(); let v = std::mem::take(&mut buf).trim().to_string(); let depth = stack.len();
                if n == "actor" { let (name, role) = std::mem::take(&mut actor); if !name.is_empty() { m.people.push(json!({ "name": name, "role": role, "image": null })); } }
                if v.is_empty() { continue; }
                match (depth, n.as_str()) {
                    (1, "title") => m.title = Some(v), (1, "year") => m.year = v.parse().ok(), (1, "premiered") if m.year.is_none() => m.year = v.get(..4).and_then(|y| y.parse().ok()),
                    (1, "plot") => m.overview = v, (1, "tagline") => m.tagline = v, (1, "runtime") => m.runtime = v.split(' ').next().and_then(|x| x.parse().ok()),
                    (1, "rating") => m.rating = v.parse().ok(), (3, "value") if m.rating.is_none() => m.rating = v.parse().ok(),
                    (1, "mpaa") => m.certificate = Some(v), (1, "genre") => g.push(v), (1, "director") => m.people.push(json!({ "name": v, "role": "Director", "image": null })),
                    (1, "tmdbid") => ids.push(("tmdb".into(), v)), (1, "uniqueid") => ids.push((id_type.clone(), v)),
                    (2, "name") if stack.last().is_some_and(|s| s == "actor") => actor.0 = v,
                    // Kodi writes `<set>Name</set>`, newer tools `<set><name>Name</name></set>`.
                    (1, "set") | (2, "name") if n == "set" || stack.last().is_some_and(|s| s == "set") => m.set = Some((format!("nfo:{}", fold(&v)), v)), (2, "role") => actor.1 = v,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    m.genres = genres(g);
    if let Some((_, id)) = ids.into_iter().find(|(t, id)| t == "tmdb" && id.chars().all(|c| c.is_ascii_digit())) { m.provider = Some("tmdb".into()); m.provider_id = Some(id); }
    Ok(m)
}
fn first(dir: &Path, stems: &[String]) -> Option<PathBuf> {
    stems.iter().flat_map(|s| ["jpg", "jpeg", "png", "webp"].map(|e| dir.join(format!("{s}.{e}")))).find(|p| p.is_file())
}
/// `solo` means the folder holds only this title, so plain names like poster.jpg belong to it.
pub async fn local(app: &App, dir: &Path, stem: Option<&str>, solo: bool) -> Meta {
    let mut nfos = vec![]; let (mut posters, mut backs, mut logos) = (vec![], vec![], vec![]);
    if let Some(s) = stem { nfos.push(format!("{s}.nfo")); posters.push(format!("{s}-poster")); backs.push(format!("{s}-fanart")); backs.push(format!("{s}-backdrop")); logos.push(format!("{s}-logo")); }
    if solo {
        nfos.extend([if stem.is_some() { "movie.nfo" } else { "tvshow.nfo" }.to_string()]);
        posters.extend(["poster", "folder", "cover"].map(String::from)); backs.extend(["fanart", "backdrop", "background"].map(String::from)); logos.extend(["logo", "clearlogo"].map(String::from));
    }
    let mut m = nfos.iter().map(|n| dir.join(n)).find(|p| p.is_file()).and_then(|p| nfo(&p).map_err(|e| tracing::warn!("{}: {e:#}", p.display())).ok()).unwrap_or_default();
    if let Some(p) = first(dir, &posters) { m.poster = images::keep(app, &p).await; }
    if let Some(p) = first(dir, &backs) { m.backdrop = images::keep(app, &p).await; }
    if let Some(p) = first(dir, &logos) { m.logo = images::keep(app, &p).await; }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(t: &str, y: i64) -> Candidate { Candidate { provider: "tmdb", id: "1".into(), title: t.into(), year: Some(y), overview: String::new(), poster: None } }
    #[test] fn picks() {
        assert_eq!(best(vec![c("Dune", 1984), c("Dune", 2021)], "Dune", Some(2021)).unwrap().year, Some(2021));
        assert!(best(vec![c("Something Else", 1999)], "My Holiday", None).is_none());
    }
    #[test] fn genre_names() { assert_eq!(genres(["Sci-Fi & Fantasy".to_string(), "Science-Fiction".to_string()]), ["Science Fiction", "Fantasy"]); }
    #[test] fn reads_nfo() {
        let p = std::env::temp_dir().join(format!("mako-{}.nfo", crate::app::random_id(8)));
        std::fs::write(&p, "<?xml version=\"1.0\"?><movie><title>Tom &amp; Co</title><year>2010</year><plot>One.</plot><genre>Drama</genre><mpaa>PG</mpaa><uniqueid type=\"tmdb\">42</uniqueid><ratings><rating name=\"x\"><value>7.5</value></rating></ratings><actor><name>A B</name><role>C</role></actor><set><name>Tom Films</name></set></movie>").unwrap();
        let m = nfo(&p).unwrap(); std::fs::remove_file(p).unwrap();
        assert_eq!(m.set, Some(("nfo:tom films".into(), "Tom Films".into())));
        assert_eq!((m.title.as_deref(), m.year, m.age(), m.rating, m.provider_id.as_deref(), m.people.len()), (Some("Tom & Co"), Some(2010), Some(10), Some(7.5), Some("42"), 1));
    }
}
