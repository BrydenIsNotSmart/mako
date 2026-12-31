//! Jellyfin library views, item browsing, search, shows/seasons/episodes, music, playlists, live TV, and user data.
use std::collections::{HashMap, HashSet};

use axum::{Json, extract::{Path, RawQuery, State}, http::StatusCode};
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::{app::{App, E, R, S, now}, auth::User, listen, probe::Probe};
use super::{auth::JfUser, ids::{self, Id, iso_time, premiere_date, secs_to_ticks}};

/// Case-insensitive query parameter bag.
#[derive(Default, Debug)]
pub struct Params(pub(super) HashMap<String, String>);

impl Params {
    pub fn parse(raw: Option<&str>) -> Self {
        let mut map = HashMap::new();
        let Some(q) = raw else { return Params(map) };
        for pair in q.split('&') {
            if pair.is_empty() { continue; }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let k = decode(k).to_ascii_lowercase();
            let v = decode(v);
            map.entry(k).and_modify(|e: &mut String| { if !e.is_empty() && !v.is_empty() { e.push(','); e.push_str(&v); } else if e.is_empty() { *e = v.clone(); } }).or_insert(v);
        }
        Params(map)
    }
    pub fn get(&self, k: &str) -> Option<&str> { self.0.get(&k.to_ascii_lowercase()).map(String::as_str).filter(|s| !s.is_empty()) }
    pub fn bool(&self, k: &str) -> Option<bool> { self.get(k).and_then(|v| match v.to_ascii_lowercase().as_str() { "true" | "1" => Some(true), "false" | "0" => Some(false), _ => None }) }
    pub fn usize(&self, k: &str) -> Option<usize> { self.get(k).and_then(|v| v.parse().ok()) }
    pub fn i64(&self, k: &str) -> Option<i64> { self.get(k).and_then(|v| v.parse().ok()) }
    pub fn list(&self, k: &str) -> Vec<String> { self.get(k).map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default() }
}

fn decode(s: &str) -> String {
    let s = s.replace('+', " ");
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            // Counted in bytes: what follows a stray % can be half a letter.
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const ROOT: i64 = 0;
pub const VIRTUAL_BOXSETS: i64 = 1;
pub const VIRTUAL_PLAYLISTS: i64 = 2;
pub const VIRTUAL_LIVETV: i64 = 3;

/* ---------- BaseItemDto helpers ---------- */

fn image_tags(primary: Option<&str>, logo: Option<&str>) -> Value {
    let mut m = serde_json::Map::new();
    if let Some(p) = primary.filter(|s| !s.is_empty()) { m.insert("Primary".into(), json!(ids::image_tag(p))); }
    if let Some(l) = logo.filter(|s| !s.is_empty()) { m.insert("Logo".into(), json!(ids::image_tag(l))); }
    Value::Object(m)
}

fn backdrop_tags(backdrop: Option<&str>) -> Value {
    match backdrop.filter(|s| !s.is_empty()) {
        Some(b) => json!([ids::image_tag(b)]),
        None => json!([]),
    }
}

fn provider_ids(provider: Option<&str>, provider_id: Option<&str>) -> Value {
    let mut m = serde_json::Map::new();
    if let (Some(p), Some(id)) = (provider, provider_id) {
        if !id.is_empty() {
            match p {
                "tmdb" => { m.insert("Tmdb".into(), json!(id)); }
                "tvdb" => { m.insert("Tvdb".into(), json!(id)); }
                "imdb" => { m.insert("Imdb".into(), json!(id)); }
                "tvmaze" => { m.insert("TvMaze".into(), json!(id)); }
                _ => {}
            }
        }
    }
    Value::Object(m)
}

fn parse_people(raw: &str) -> Vec<Value> {
    let Ok(list) = serde_json::from_str::<Vec<Value>>(raw) else { return vec![] };
    list.into_iter().filter_map(|p| {
        let name = p["name"].as_str()?.to_string();
        let role = p["role"].as_str().unwrap_or("").to_string();
        let kind = match role.to_ascii_lowercase().as_str() {
            "director" => "Director",
            "writer" | "screenplay" => "Writer",
            "producer" => "Producer",
            _ => "Actor",
        };
        let mut o = json!({
            "Name": name,
            "Id": ids::named_guid("person", &name),
            "Role": role,
            "Type": kind
        });
        if let Some(img) = p["image"].as_str().filter(|s| !s.is_empty()) {
            o["PrimaryImageTag"] = json!(ids::image_tag(img));
        }
        Some(o)
    }).collect()
}

fn parse_genres(raw: &str) -> (Vec<String>, Vec<Value>) {
    let names: Vec<String> = serde_json::from_str(raw).unwrap_or_default();
    let items: Vec<Value> = names.iter().map(|g| json!({ "Name": g, "Id": ids::named_guid("genre", g) })).collect();
    (names, items)
}

fn user_data_dto(id: &str, played: bool, position_secs: f64, duration_secs: f64, favorite: bool, unplayed_count: Option<i64>, play_count: i64, updated: Option<i64>) -> Value {
    let ticks = secs_to_ticks(position_secs);
    let pct = if duration_secs > 0.0 && position_secs > 0.0 { Some(((position_secs / duration_secs) * 100.0).min(100.0)) } else { None };
    let mut v = json!({
        "PlaybackPositionTicks": ticks,
        "PlayCount": if play_count > 0 { play_count } else if played { 1 } else { 0 },
        "IsFavorite": favorite,
        "Played": played,
        "Key": id,
        "ItemId": id
    });
    if let Some(p) = pct { v["PlayedPercentage"] = json!(p); }
    if let Some(u) = unplayed_count { v["UnplayedItemCount"] = json!(u); }
    if let Some(ts) = updated.filter(|t| *t > 0) { v["LastPlayedDate"] = json!(iso_time(ts)); }
    v
}

/* ---------- DB Row types & DTO builders ---------- */

#[derive(FromRow, Clone)]
pub struct TitleRow {
    pub id: i64,
    pub library_id: i64,
    pub kind: String,
    pub title: String,
    pub sort: String,
    pub year: Option<i64>,
    pub overview: String,
    pub tagline: String,
    pub runtime: Option<i64>,
    pub rating: Option<f64>,
    pub certificate: Option<String>,
    pub genres: String,
    pub people: String,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub logo: Option<String>,
    pub provider: Option<String>,
    pub provider_id: Option<String>,
    pub added: i64,
    pub total: i64,
    pub seen: i64,
    pub position: Option<f64>,
    pub duration: Option<f64>,
    pub updated: Option<i64>,
    pub favorite: bool,
    pub likes: Option<bool>,
    pub file_duration: Option<f64>,
}

fn title_select(u: &User) -> String {
    let uid = u.id;
    format!(
        "SELECT t.id, t.library_id, t.kind, t.title, t.sort, t.year, t.overview, t.tagline, t.runtime, t.rating, t.certificate, \
         t.genres, t.people, t.poster, t.backdrop, t.logo, t.provider, t.provider_id, t.added, \
         CASE t.kind WHEN 'movie' THEN 1 ELSE (SELECT COUNT(*) FROM episodes e WHERE e.title_id = t.id AND e.season > 0) END AS total, \
         CASE t.kind WHEN 'movie' THEN COALESCE(p.watched, 0) ELSE (SELECT COUNT(*) FROM episodes e JOIN progress q ON q.kind = 'episode' AND q.item_id = e.id AND q.user_id = {uid} WHERE e.title_id = t.id AND e.season > 0 AND q.watched) END AS seen, \
         p.position, p.duration, p.updated, \
         (SELECT up FROM thumbs WHERE user_id = {uid} AND title_id = t.id) AS likes, \
         EXISTS(SELECT 1 FROM mylist m WHERE m.user_id = {uid} AND m.title_id = t.id) AS favorite, \
         (SELECT f.duration FROM files f WHERE f.title_id = t.id AND f.episode_id IS NULL ORDER BY f.size DESC LIMIT 1) AS file_duration \
         FROM titles t LEFT JOIN progress p ON p.user_id = {uid} AND p.kind = 'movie' AND p.item_id = t.id AND t.kind = 'movie'"
    )
}

fn title_dto(app: &App, u: &User, r: &TitleRow, detailed: bool) -> Value {
    let is_movie = r.kind == "movie";
    let jf_id = if is_movie { Id::Movie(r.id).encode() } else { Id::Series(r.id).encode() };
    let sid = ids::server_id(app);
    let dur = r.file_duration.or(r.duration).unwrap_or_else(|| r.runtime.unwrap_or(0) as f64 * 60.0);
    let (genres, genre_items) = parse_genres(&r.genres);
    let played = r.total > 0 && r.seen >= r.total;
    let unplayed = if is_movie { None } else { Some((r.total - r.seen).max(0)) };
    let mut v = json!({
        "Name": r.title,
        "SortName": r.sort,
        "ServerId": sid,
        "Id": jf_id,
        "ParentId": Id::Library(r.library_id).encode(),
        "Type": if is_movie { "Movie" } else { "Series" },
        "IsFolder": !is_movie,
        "MediaType": if is_movie { "Video" } else { "Unknown" },
        "LocationType": "FileSystem",
        "DateCreated": iso_time(r.added),
        "ProductionYear": r.year,
        "PremiereDate": premiere_date(None, r.year),
        "Overview": r.overview,
        "Taglines": if r.tagline.is_empty() { json!([]) } else { json!([r.tagline]) },
        "OfficialRating": r.certificate,
        "CommunityRating": r.rating,
        "Genres": genres,
        "GenreItems": genre_items,
        "ProviderIds": provider_ids(r.provider.as_deref(), r.provider_id.as_deref()),
        "ImageTags": image_tags(r.poster.as_deref(), r.logo.as_deref()),
        "BackdropImageTags": backdrop_tags(r.backdrop.as_deref()),
        "CanDownload": is_movie && u.may_download().is_ok(),
        "CanDelete": false,
        "UserData": user_data_dto(&jf_id, played, r.position.unwrap_or(0.0), dur, r.favorite, unplayed, i64::from(played), r.updated),
    });
    if dur > 0.0 { v["RunTimeTicks"] = json!(secs_to_ticks(dur)); }
    if let Some(likes) = r.likes { v["UserData"]["Likes"] = json!(likes); }
    if detailed {
        v["People"] = json!(parse_people(&r.people));
    }
    v
}

#[derive(FromRow, Clone)]
pub struct EpRow {
    pub id: i64,
    pub title_id: i64,
    pub show_title: String,
    pub show_poster: Option<String>,
    pub show_backdrop: Option<String>,
    pub season: i64,
    pub number: i64,
    pub name: String,
    pub overview: String,
    pub aired: Option<String>,
    pub still: Option<String>,
    pub runtime: Option<i64>,
    pub added: i64,
    pub file_id: Option<i64>,
    pub file_duration: Option<f64>,
    pub position: Option<f64>,
    pub watched: Option<bool>,
    pub updated: Option<i64>,
}

fn ep_select(u: &User) -> String {
    let uid = u.id;
    format!(
        "SELECT e.id, e.title_id, t.title AS show_title, t.poster AS show_poster, t.backdrop AS show_backdrop, \
         e.season, e.number, e.name, e.overview, e.aired, e.still, e.runtime, e.added, \
         (SELECT f.id FROM files f WHERE f.episode_id = e.id ORDER BY f.size DESC LIMIT 1) AS file_id, \
         (SELECT f.duration FROM files f WHERE f.episode_id = e.id ORDER BY f.size DESC LIMIT 1) AS file_duration, \
         p.position, p.watched, p.updated \
         FROM episodes e JOIN titles t ON t.id = e.title_id \
         LEFT JOIN progress p ON p.user_id = {uid} AND p.kind = 'episode' AND p.item_id = e.id"
    )
}

fn episode_dto(app: &App, u: &User, e: &EpRow) -> Value {
    let sid = ids::server_id(app);
    let series_id = Id::Series(e.title_id).encode();
    let season_id = Id::Season(e.title_id, e.season as i32).encode();
    let dur = e.file_duration.unwrap_or_else(|| e.runtime.unwrap_or(0) as f64 * 60.0);
    let still = e.still.clone().or_else(|| e.file_id.map(|f| format!("frame:{f}")));
    let ep_name = crate::parse::called(&e.name, e.season, e.number);
    let played = e.watched.unwrap_or(false);
    let mut v = json!({
        "Name": ep_name,
        "ServerId": sid,
        "Id": Id::Episode(e.id).encode(),
        "Type": "Episode",
        "IsFolder": false,
        "MediaType": "Video",
        "LocationType": "FileSystem",
        "SeriesId": series_id,
        "SeriesName": e.show_title,
        "SeasonId": season_id,
        "SeasonName": if e.season == 0 { "Specials".into() } else { format!("Season {}", e.season) },
        "ParentId": season_id,
        "ParentIndexNumber": e.season,
        "IndexNumber": e.number,
        "Overview": e.overview,
        "DateCreated": iso_time(e.added),
        "PremiereDate": premiere_date(e.aired.as_deref(), None),
        "ImageTags": image_tags(still.as_deref(), None),
        "BackdropImageTags": [],
        "ParentBackdropItemId": series_id,
        "ParentBackdropImageTags": backdrop_tags(e.show_backdrop.as_deref()),
        "SeriesPrimaryImageTag": e.show_poster.as_deref().map(ids::image_tag),
        "CanDownload": u.may_download().is_ok(),
        "CanDelete": false,
        "UserData": user_data_dto(&Id::Episode(e.id).encode(), played, e.position.unwrap_or(0.0), dur, false, None, i64::from(played), e.updated),
    });
    if dur > 0.0 { v["RunTimeTicks"] = json!(secs_to_ticks(dur)); }
    v
}

#[derive(FromRow, Clone)]
pub struct ArtistRow {
    pub id: i64,
    pub library_id: i64,
    pub name: String,
    pub sort: String,
    pub image: Option<String>,
    pub bio: String,
    pub mbid: Option<String>,
    pub added: i64,
    pub albums: i64,
    pub liked: bool,
}

pub fn artist_dto(app: &App, a: &ArtistRow) -> Value {
    let mut prov = serde_json::Map::new();
    if let Some(m) = a.mbid.as_deref().filter(|s| !s.is_empty()) { prov.insert("MusicBrainzArtist".into(), json!(m)); }
    json!({
        "Name": a.name,
        "SortName": a.sort,
        "ServerId": ids::server_id(app),
        "Id": Id::Artist(a.id).encode(),
        "ParentId": Id::Library(a.library_id).encode(),
        "Type": "MusicArtist",
        "MediaType": "Unknown",
        "IsFolder": true,
        "LocationType": "FileSystem",
        "Overview": a.bio,
        "DateCreated": iso_time(a.added),
        "AlbumCount": a.albums,
        "ProviderIds": prov,
        "ImageTags": image_tags(a.image.as_deref(), None),
        "BackdropImageTags": [],
        "UserData": user_data_dto(&Id::Artist(a.id).encode(), false, 0.0, 0.0, a.liked, None, 0, None),
    })
}

#[derive(FromRow, Clone)]
pub struct AlbumRow {
    pub id: i64,
    pub library_id: i64,
    pub artist_id: i64,
    pub artist: String,
    pub title: String,
    pub sort: String,
    pub year: Option<i64>,
    pub genres: String,
    pub cover: Option<String>,
    pub added: i64,
    pub songs: i64,
    pub duration: f64,
    pub liked: bool,
}

pub fn album_dto(app: &App, a: &AlbumRow) -> Value {
    let (genres, genre_items) = parse_genres(&a.genres);
    let artist_guid = Id::Artist(a.artist_id).encode();
    json!({
        "Name": a.title,
        "SortName": a.sort,
        "ServerId": ids::server_id(app),
        "Id": Id::Album(a.id).encode(),
        "ParentId": Id::Library(a.library_id).encode(),
        "Type": "MusicAlbum",
        "MediaType": "Unknown",
        "IsFolder": true,
        "LocationType": "FileSystem",
        "ProductionYear": a.year,
        "PremiereDate": premiere_date(None, a.year),
        "DateCreated": iso_time(a.added),
        "AlbumArtist": a.artist,
        "AlbumArtists": [{ "Name": a.artist, "Id": artist_guid }],
        "ArtistItems": [{ "Name": a.artist, "Id": artist_guid }],
        "Artists": [a.artist],
        "ChildCount": a.songs,
        "RunTimeTicks": secs_to_ticks(a.duration),
        "Genres": genres,
        "GenreItems": genre_items,
        "ImageTags": image_tags(a.cover.as_deref(), None),
        "BackdropImageTags": [],
        "UserData": user_data_dto(&Id::Album(a.id).encode(), false, 0.0, 0.0, a.liked, None, 0, None),
    })
}

#[derive(FromRow, Clone)]
pub struct TrackRow {
    pub id: i64,
    pub album_id: i64,
    pub artist_id: i64,
    pub title: String,
    pub sort: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub cover: Option<String>,
    pub year: Option<i64>,
    pub genres: String,
    pub disc: i64,
    pub number: i64,
    pub duration: f64,
    pub format: String,
    pub kbps: i64,
    pub rate: i64,
    pub channels: i64,
    pub size: i64,
    pub added: i64,
    pub liked: bool,
    pub plays: i64,
}

fn track_dto(app: &App, u: &User, t: &TrackRow) -> Value {
    let (genres, genre_items) = parse_genres(&t.genres);
    let album_guid = Id::Album(t.album_id).encode();
    let artist_guid = Id::Artist(t.artist_id).encode();
    let cover_tag = t.cover.as_deref().map(ids::image_tag);
    json!({
        "Name": t.title,
        "SortName": t.sort,
        "ServerId": ids::server_id(app),
        "Id": Id::Track(t.id).encode(),
        "ParentId": album_guid,
        "AlbumId": album_guid,
        "Album": t.album,
        "AlbumArtist": t.album_artist,
        "AlbumArtists": [{ "Name": t.album_artist, "Id": artist_guid }],
        "Artists": [if t.artist.is_empty() { &t.album_artist } else { &t.artist }],
        "ArtistItems": [{ "Name": if t.artist.is_empty() { &t.album_artist } else { &t.artist }, "Id": artist_guid }],
        "AlbumPrimaryImageTag": cover_tag,
        "Type": "Audio",
        "IsFolder": false,
        "MediaType": "Audio",
        "LocationType": "FileSystem",
        "Container": t.format,
        "IndexNumber": t.number,
        "ParentIndexNumber": t.disc,
        "ProductionYear": t.year,
        "DateCreated": iso_time(t.added),
        "RunTimeTicks": secs_to_ticks(t.duration),
        "Genres": genres,
        "GenreItems": genre_items,
        "ImageTags": image_tags(t.cover.as_deref(), None),
        "BackdropImageTags": [],
        "CanDownload": u.may_download().is_ok(),
        "CanDelete": false,
        "UserData": user_data_dto(&Id::Track(t.id).encode(), t.plays > 0, 0.0, t.duration, t.liked, None, t.plays, None),
    })
}

fn collection_folder_dto(app: &App, id: String, name: &str, collection_type: &str, child_count: i64) -> Value {
    let mut v = json!({
        "Name": name,
        "SortName": name.to_lowercase(),
        "ServerId": ids::server_id(app),
        "Id": id,
        "Type": "CollectionFolder",
        "ParentId": Id::Virtual(ROOT).encode(),
        "MediaType": "Unknown",
        "CollectionType": collection_type,
        "IsFolder": true,
        "LocationType": "FileSystem",
        "ChildCount": child_count,
        "ImageTags": {},
        "BackdropImageTags": [],
        "UserData": user_data_dto(&id, false, 0.0, 0.0, false, None, 0, None),
    });
    // Jellyfin leaves the type out for a folder with movies and shows, and strict clients know no word for it.
    if collection_type == "mixed" { v.as_object_mut().unwrap().remove("CollectionType"); }
    v
}

/* ---------- Views & Counts ---------- */

pub async fn user_views(State(app): S, u: JfUser) -> R<Json<Value>> {
    Ok(Json(view_page(views(&app, &u.user).await?, 0, usize::MAX)))
}

fn view_page(views: Vec<Value>, start: usize, limit: usize) -> Value {
    let total = views.len();
    let items: Vec<_> = views.into_iter().skip(start).take(limit).collect();
    json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start })
}

pub async fn grouping_options(State(app): S, u: JfUser) -> R<Json<Value>> {
    let libraries: Vec<(i64, String)> = sqlx::query_as("SELECT id, name FROM libraries ORDER BY id").fetch_all(&app.db).await?;
    let options = libraries.into_iter().filter(|(id, _)| u.user.may_open(*id))
        .map(|(id, name)| json!({ "Name": name, "Id": Id::Library(id).encode() })).collect();
    Ok(Json(Value::Array(options)))
}

fn root_dto(app: &App) -> Value {
    json!({ "Name": app.settings().name, "ServerId": ids::server_id(app), "Id": Id::Virtual(ROOT).encode(),
        "Type": "UserRootFolder", "MediaType": "Unknown", "IsFolder": true, "ImageTags": {}, "BackdropImageTags": [] })
}

pub async fn root(State(app): S, _u: JfUser) -> Json<Value> { Json(root_dto(&app)) }

pub async fn ancestors(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    let mut item = fetch_single_item(&app, &u.user, &id, false).await?;
    let mut parents = vec![];
    while let Some(parent) = item["ParentId"].as_str() {
        item = fetch_single_item(&app, &u.user, parent, false).await?;
        parents.push(item.clone());
    }
    Ok(Json(Value::Array(parents)))
}

async fn views(app: &App, u: &User) -> R<Vec<Value>> {
    let libs: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT id, name, kind FROM libraries ORDER BY CASE kind WHEN 'movie' THEN 0 WHEN 'show' THEN 1 ELSE 2 END, id"
    ).fetch_all(&app.db).await?;
    let mut items = vec![];
    for (id, name, kind) in libs {
        if !u.may_open(id) { continue; }
        let ctype = match kind.as_str() { "movie" => "movies", "show" => "tvshows", "music" => "music", _ => "mixed" };
        let cnt: i64 = if kind == "music" {
            sqlx::query_scalar(&format!("SELECT COUNT(*) FROM albums a WHERE a.library_id = ? AND {}", listen::sees_album(u))).bind(id).fetch_one(&app.db).await?
        } else {
            sqlx::query_scalar(&format!("SELECT COUNT(*) FROM titles t WHERE library_id = ? AND {}", u.sees())).bind(id).fetch_one(&app.db).await?
        };
        items.push(collection_folder_dto(app, Id::Library(id).encode(), &name, ctype, cnt));
    }
    let colls: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM collections c WHERE EXISTS (SELECT 1 FROM titles t WHERE t.set_key = c.key AND {})", u.sees())).fetch_one(&app.db).await?;
    if colls > 0 {
        items.push(collection_folder_dto(app, Id::Virtual(VIRTUAL_BOXSETS).encode(), "Collections", "boxsets", colls));
    }
    let pls: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM playlists WHERE user_id = ? OR shared").bind(u.id).fetch_one(&app.db).await?;
    if pls > 0 {
        items.push(collection_folder_dto(app, Id::Virtual(VIRTUAL_PLAYLISTS).encode(), "Playlists", "playlists", pls));
    }
    if u.live().is_ok() {
        let chs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM channels WHERE stale = 0").fetch_one(&app.db).await?;
        if chs > 0 {
            items.push(collection_folder_dto(app, Id::Virtual(VIRTUAL_LIVETV).encode(), "Live TV", "livetv", chs));
        }
    }
    Ok(items)
}

pub async fn virtual_folders(State(app): S, u: JfUser) -> R<Json<Value>> {
    let libs: Vec<(i64, String, String, String)> = sqlx::query_as("SELECT id, name, kind, paths FROM libraries ORDER BY id").fetch_all(&app.db).await?;
    let out: Vec<Value> = libs.into_iter().filter(|l| u.user.may_open(l.0)).map(|(id, name, kind, paths)| {
        let locs: Vec<String> = serde_json::from_str(&paths).unwrap_or_default();
        json!({
            "Name": name,
            "ItemId": Id::Library(id).encode(),
            "CollectionType": match kind.as_str() { "movie" => "movies", "show" => "tvshows", "music" => "music", _ => "unknown" },
            // Folder names can be private; only the owner sees them.
            "Locations": if u.user.admin { locs } else { vec![] }
        })
    }).collect();
    Ok(Json(json!(out)))
}

pub async fn item_counts(State(app): S, u: JfUser) -> R<Json<Value>> {
    let sees = u.user.sees();
    let movies: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM titles t WHERE t.kind = 'movie' AND {sees}")).fetch_one(&app.db).await?;
    let series: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM titles t WHERE t.kind = 'show' AND {sees}")).fetch_one(&app.db).await?;
    let episodes: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM episodes e JOIN titles t ON t.id = e.title_id WHERE {sees}")).fetch_one(&app.db).await?;
    let artists: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM music_artists m WHERE {}", listen::sees_artist(&u.user))).fetch_one(&app.db).await?;
    let albums: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM albums a WHERE {}", listen::sees_album(&u.user))).fetch_one(&app.db).await?;
    let songs: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM tracks k JOIN albums a ON a.id = k.album_id WHERE {}", listen::sees_album(&u.user))).fetch_one(&app.db).await?;
    let boxsets: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM collections c WHERE EXISTS (SELECT 1 FROM titles t WHERE t.set_key = c.key AND {sees})")).fetch_one(&app.db).await?;
    Ok(Json(json!({
        "MovieCount": movies,
        "SeriesCount": series,
        "EpisodeCount": episodes,
        "ArtistCount": artists,
        "AlbumCount": albums,
        "SongCount": songs,
        "BoxSetCount": boxsets,
        "ProgramCount": 0,
        "TrailerCount": 0,
        "MusicVideoCount": 0,
        "BookCount": 0,
        "ItemCount": movies + series + episodes + albums + songs
    })))
}

/* ---------- Single Item Lookup ---------- */

pub async fn get_item(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    Ok(Json(fetch_single_item(&app, &u.user, &id, true).await?))
}
pub async fn get_user_item(State(app): S, u: JfUser, Path((_uid, id)): Path<(String, String)>) -> R<Json<Value>> {
    Ok(Json(fetch_single_item(&app, &u.user, &id, true).await?))
}

pub async fn fetch_single_item(app: &App, u: &User, raw_id: &str, detailed: bool) -> R<Value> {
    let Some(id) = Id::decode(raw_id) else { return Err(E::not_found()); };
    match id {
        Id::Virtual(ROOT) => Ok(root_dto(app)),
        Id::Library(_) | Id::Virtual(_) => {
            let guid = id.encode();
            views(app, u).await?.into_iter().find(|v| v["Id"] == guid).ok_or_else(E::not_found)
        }
        Id::Movie(tid) | Id::Series(tid) => {
            let r: TitleRow = sqlx::query_as(&format!("{} WHERE t.id = ? AND {}", title_select(u), u.sees())).bind(tid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            let mut v = title_dto(app, u, &r, detailed);
            if r.kind == "movie" && detailed {
                if let Ok(ms) = super::playback::media_sources_for_video(app, u, "movie", tid).await {
                    if let Some(first) = ms.first() {
                        v["MediaStreams"] = first["MediaStreams"].clone();
                        v["Path"] = first["Path"].clone();
                        v["Container"] = first["Container"].clone();
                    }
                    v["MediaSources"] = json!(ms);
                }
                if let Ok(chaps) = video_chapters(app, "movie", tid).await { v["Chapters"] = json!(chaps); }
            }
            Ok(v)
        }
        Id::Season(tid, sn) => {
            let t: TitleRow = sqlx::query_as(&format!("{} WHERE t.id = ? AND t.kind = 'show' AND {}", title_select(u), u.sees())).bind(tid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            Ok(season_dto(app, u, &t, sn as i64).await?)
        }
        Id::Episode(eid) => {
            let e: EpRow = sqlx::query_as(&format!("{} WHERE e.id = ? AND {}", ep_select(u), u.sees())).bind(eid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            let mut v = episode_dto(app, u, &e);
            if detailed {
                if let Ok(ms) = super::playback::media_sources_for_video(app, u, "episode", eid).await {
                    if let Some(first) = ms.first() {
                        v["MediaStreams"] = first["MediaStreams"].clone();
                        v["Path"] = first["Path"].clone();
                        v["Container"] = first["Container"].clone();
                    }
                    v["MediaSources"] = json!(ms);
                }
                if let Ok(chaps) = video_chapters(app, "episode", eid).await { v["Chapters"] = json!(chaps); }
            }
            Ok(v)
        }
        Id::Artist(aid) => {
            let a: ArtistRow = sqlx::query_as(&format!(
                "SELECT m.id, m.library_id, m.name, m.sort, m.image, m.bio, m.mbid, m.added, \
                 (SELECT COUNT(*) FROM albums x WHERE x.artist_id = m.id) AS albums, \
                 EXISTS(SELECT 1 FROM hearts h WHERE h.user_id = {} AND h.kind = 'artist' AND h.item_id = m.id) AS liked \
                 FROM music_artists m WHERE m.id = ? AND {}", u.id, listen::sees_artist(u)
            )).bind(aid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            Ok(artist_dto(app, &a))
        }
        Id::Album(aid) => {
            let a: AlbumRow = sqlx::query_as(&format!(
                "SELECT a.id, a.library_id, a.artist_id, m.name AS artist, a.title, a.sort, a.year, a.genres, a.cover, a.added, \
                 (SELECT COUNT(*) FROM tracks x WHERE x.album_id = a.id) AS songs, \
                 COALESCE((SELECT SUM(x.duration) FROM tracks x WHERE x.album_id = a.id), 0.0) AS duration, \
                 EXISTS(SELECT 1 FROM hearts h WHERE h.user_id = {} AND h.kind = 'album' AND h.item_id = a.id) AS liked \
                 FROM albums a JOIN music_artists m ON m.id = a.artist_id WHERE a.id = ? AND {}", u.id, listen::sees_album(u)
            )).bind(aid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            Ok(album_dto(app, &a))
        }
        Id::Track(kid) => {
            let t = fetch_track_row(app, u, kid).await?.ok_or_else(E::not_found)?;
            let mut v = track_dto(app, u, &t);
            if detailed {
                if let Ok(ms) = super::playback::media_sources_for_audio(app, u, kid).await {
                    if let Some(first) = ms.first() { v["MediaStreams"] = first["MediaStreams"].clone(); }
                    v["MediaSources"] = json!(ms);
                }
            }
            Ok(v)
        }
        Id::BoxSet(cid) => {
            let row: (i64, String, String, Option<String>, Option<String>) = sqlx::query_as(
                &format!("SELECT c.id, c.name, c.overview, c.poster, c.backdrop FROM collections c WHERE c.id = ? AND EXISTS (SELECT 1 FROM titles t WHERE t.set_key = c.key AND {})", u.sees())
            ).bind(cid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            Ok(boxset_dto(app, row.0, &row.1, &row.2, row.3.as_deref(), row.4.as_deref()))
        }
        Id::Playlist(pid) => {
            let row: (i64, String, i64, bool) = sqlx::query_as(
                "SELECT id, name, updated, music FROM playlists WHERE id = ? AND (user_id = ? OR shared)"
            ).bind(pid).bind(u.id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            Ok(playlist_dto(app, row.0, &row.1, row.2, row.3))
        }
        Id::Program(ch, pid) => { u.live()?; super::guide::one(app, &ch, pid).await }
        Id::Channel(ch) => {
            u.live()?;
            let row: (String, i64, String, String, String) = sqlx::query_as(
                "SELECT id, num, name, logo, genre FROM channels WHERE id = ? AND stale = 0 LIMIT 1"
            ).bind(ch).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            Ok(channel_dto(app, u, &row.0, row.1, &row.2, &row.3, &row.4).await?)
        }
        Id::Recording(rid) => {
            u.live()?;
            let row: (i64, String, String, String, f64, i64, Option<i64>) = sqlx::query_as(
                "SELECT id, title, sub, descr, duration, start, library_id FROM recordings WHERE id = ? AND state = 'done'"
            ).bind(rid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            if !u.may_open(row.6.unwrap_or(0)) { return Err(E::not_found()); }
            Ok(recording_dto(app, row.0, &row.1, &row.2, &row.3, row.4, row.5))
        }
        Id::User(_) => Err(E::not_found()),
    }
}

async fn video_chapters(app: &App, kind: &str, id: i64) -> R<Vec<Value>> {
    let col = if kind == "movie" { "title_id = ? AND episode_id IS NULL" } else { "episode_id = ?" };
    let probe_json: Option<String> = sqlx::query_scalar(&format!("SELECT probe FROM files WHERE {col} ORDER BY size DESC LIMIT 1")).bind(id).fetch_optional(&app.db).await?;
    let Some(p) = probe_json.and_then(|s| serde_json::from_str::<Probe>(&s).ok()) else { return Ok(vec![]) };
    Ok(p.chapters.into_iter().map(|c| json!({
        "StartPositionTicks": secs_to_ticks(c.start),
        "Name": c.title
    })).collect())
}

pub async fn fetch_track_row(app: &App, u: &User, kid: i64) -> R<Option<TrackRow>> {
    let clean = if listen::clean(u) { "AND NOT k.explicit" } else { "" };
    Ok(sqlx::query_as(&format!(
        "SELECT k.id, k.album_id, a.artist_id, k.title, k.sort, k.artist, a.title AS album, m.name AS album_artist, \
         a.cover, a.year, a.genres, k.disc, k.number, k.duration, k.format, k.kbps, k.rate, k.channels, k.size, k.added, \
         EXISTS(SELECT 1 FROM hearts h WHERE h.user_id = {} AND h.kind = 'track' AND h.item_id = k.id) AS liked, \
         (SELECT COUNT(*) FROM spins s WHERE s.track_id = k.id AND s.user_id = {}) AS plays \
         FROM tracks k JOIN albums a ON a.id = k.album_id JOIN music_artists m ON m.id = a.artist_id \
         WHERE k.id = ? AND {} {clean}", u.id, u.id, listen::sees_album(u)
    )).bind(kid).fetch_optional(&app.db).await?)
}

async fn season_dto(app: &App, u: &User, show: &TitleRow, season: i64) -> R<Value> {
    let (total, seen): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(CASE WHEN p.watched THEN 1 ELSE 0 END), 0) FROM episodes e \
         LEFT JOIN progress p ON p.user_id = ? AND p.kind = 'episode' AND p.item_id = e.id WHERE e.title_id = ? AND e.season = ?"
    ).bind(u.id).bind(show.id).bind(season).fetch_one(&app.db).await?;
    let series_id = Id::Series(show.id).encode();
    Ok(json!({
        "Name": if season == 0 { "Specials".into() } else { format!("Season {season}") },
        "ServerId": ids::server_id(app),
        "Id": Id::Season(show.id, season as i32).encode(),
        "Type": "Season",
        "MediaType": "Unknown",
        "IsFolder": true,
        "IndexNumber": season,
        "SeriesId": series_id,
        "SeriesName": show.title,
        "ParentId": series_id,
        "ChildCount": total,
        "ImageTags": image_tags(show.poster.as_deref(), None),
        "BackdropImageTags": [],
        "ParentBackdropItemId": series_id,
        "ParentBackdropImageTags": backdrop_tags(show.backdrop.as_deref()),
        "SeriesPrimaryImageTag": show.poster.as_deref().map(ids::image_tag),
        "UserData": user_data_dto(&Id::Season(show.id, season as i32).encode(), total > 0 && seen >= total, 0.0, 0.0, false, Some((total - seen).max(0)), i64::from(total > 0 && seen >= total), None),
    }))
}

fn boxset_dto(app: &App, id: i64, name: &str, overview: &str, poster: Option<&str>, backdrop: Option<&str>) -> Value {
    json!({
        "Name": name,
        "SortName": name.to_lowercase(),
        "ServerId": ids::server_id(app),
        "Id": Id::BoxSet(id).encode(),
        "ParentId": Id::Virtual(VIRTUAL_BOXSETS).encode(),
        "Type": "BoxSet",
        "MediaType": "Unknown",
        "IsFolder": true,
        "LocationType": "FileSystem",
        "Overview": overview,
        "ImageTags": image_tags(poster, None),
        "BackdropImageTags": backdrop_tags(backdrop),
        "UserData": user_data_dto(&Id::BoxSet(id).encode(), false, 0.0, 0.0, false, None, 0, None),
    })
}

fn playlist_dto(app: &App, id: i64, name: &str, updated: i64, music: bool) -> Value {
    json!({
        "Name": name,
        "SortName": name.to_lowercase(),
        "ServerId": ids::server_id(app),
        "Id": Id::Playlist(id).encode(),
        "ParentId": Id::Virtual(VIRTUAL_PLAYLISTS).encode(),
        "Type": "Playlist",
        "MediaType": if music { "Audio" } else { "Video" },
        "IsFolder": true,
        "DateCreated": iso_time(updated),
        "ImageTags": {},
        "BackdropImageTags": [],
        "UserData": user_data_dto(&Id::Playlist(id).encode(), false, 0.0, 0.0, false, None, 0, None),
    })
}

async fn channel_dto(app: &App, u: &User, id: &str, num: i64, name: &str, logo: &str, genre: &str) -> R<Value> {
    let fav: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM favorites WHERE user_id = ? AND channel_id = ?)").bind(u.id).bind(id).fetch_one(&app.db).await?;
    let mut v = json!({
        "Name": name,
        "ServerId": ids::server_id(app),
        "Id": Id::Channel(id.into()).encode(),
        "Type": "TvChannel",
        "ChannelType": "TV",
        "MediaType": "Video",
        "IsFolder": false,
        "Number": num.to_string(),
        "ChannelNumber": num.to_string(),
        "Genres": if genre.is_empty() { json!([]) } else { json!([genre]) },
        "ImageTags": image_tags((!logo.is_empty()).then_some(logo), None),
        "BackdropImageTags": [],
        "UserData": user_data_dto(&Id::Channel(id.into()).encode(), false, 0.0, 0.0, fav, None, 0, None),
    });
    if let Some(program) = super::guide::current(app, id).await? { v["CurrentProgram"] = program; }
    Ok(v)
}

fn recording_dto(app: &App, id: i64, title: &str, sub: &str, descr: &str, duration: f64, start: i64) -> Value {
    let rec_art = format!("rec:{id}.{start}");
    json!({
        "Name": if sub.is_empty() { title.to_string() } else { format!("{title} - {sub}") },
        "ServerId": ids::server_id(app),
        "Id": Id::Recording(id).encode(),
        "Type": "Recording",
        "MediaType": "Video",
        "IsFolder": false,
        "Overview": descr,
        "DateCreated": iso_time(start),
        "RunTimeTicks": secs_to_ticks(duration),
        "ImageTags": image_tags(Some(&rec_art), None),
        "BackdropImageTags": [],
        "UserData": user_data_dto(&Id::Recording(id).encode(), false, 0.0, duration, false, None, 0, None),
    })
}

/* ---------- /Items Query Engine ---------- */

pub async fn query_items(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    Ok(Json(run_items_query(&app, &u.user, &Params::parse(raw.as_deref())).await?))
}
pub async fn query_user_items(State(app): S, u: JfUser, Path(_uid): Path<String>, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    Ok(Json(run_items_query(&app, &u.user, &Params::parse(raw.as_deref())).await?))
}

async fn run_items_query(app: &App, u: &User, p: &Params) -> R<Value> {
    // 1. Explicit Ids list
    let explicit_ids = p.list("ids");
    if !explicit_ids.is_empty() {
        let mut out = vec![];
        for id in &explicit_ids {
            if let Ok(v) = fetch_single_item(app, u, id, false).await { out.push(v); }
        }
        let total = out.len();
        return Ok(json!({ "Items": out, "TotalRecordCount": total, "StartIndex": 0 }));
    }

    let parent = p.get("parentid").and_then(Id::decode);
    let types: HashSet<String> = p.list("includeitemtypes").into_iter().map(|s| s.to_ascii_lowercase()).collect();
    let exclude: HashSet<String> = p.list("excludeitemtypes").into_iter().map(|s| s.to_ascii_lowercase()).collect();
    let recursive = p.bool("recursive").unwrap_or(false);
    let search = p.get("searchterm").unwrap_or("").trim().to_string();
    let genres = p.list("genres");
    let genre_ids = p.list("genreids").into_iter().map(|id| id.replace('-', "").to_ascii_lowercase()).collect::<HashSet<_>>();
    let years: Vec<i64> = p.list("years").into_iter().filter_map(|y| y.parse().ok()).collect();
    let filters: HashSet<String> = p.list("filters").into_iter().map(|s| s.to_ascii_lowercase()).collect();
    let is_favorite = p.bool("isfavorite").or_else(|| filters.contains("isfavorite").then_some(true));
    let is_played = p.bool("isplayed").or_else(|| {
        if filters.contains("isplayed") { Some(true) } else if filters.contains("isunplayed") { Some(false) } else { None }
    });
    let is_resumable = filters.contains("isresumable");
    let starts_with = p.get("namestartswith").or_else(|| p.get("namestartswithorgreater")).map(|s| s.to_ascii_lowercase());
    let start_idx = p.usize("startindex").unwrap_or(0);
    let limit = p.usize("limit").unwrap_or(200).min(1000);
    let sort_by = p.get("sortby").unwrap_or("SortName").split(',').next().unwrap_or("SortName").to_ascii_lowercase();
    let desc = p.get("sortorder").is_some_and(|s| s.eq_ignore_ascii_case("descending"));

    let artist_ids: Vec<i64> = p.list("artistids").into_iter().chain(p.list("albumartistids")).filter_map(|s| match Id::decode(&s) { Some(Id::Artist(id)) => Some(id), _ => None }).collect();
    let album_ids: Vec<i64> = p.list("albumids").into_iter().filter_map(|s| match Id::decode(&s) { Some(Id::Album(id)) => Some(id), _ => None }).collect();

    if !recursive && (types.is_empty() || types.contains("collectionfolder")) && search.is_empty()
        && matches!(parent, Some(Id::Virtual(ROOT))) {
        return Ok(view_page(views(app, u).await?, start_idx, limit));
    }

    // Direct parent-specific children
    match &parent {
        Some(Id::Series(tid)) if !recursive && (types.is_empty() || types.contains("season")) => {
            return seasons_of_show(app, u, *tid).await;
        }
        Some(Id::Season(tid, sn)) => {
            return episodes_of_show(app, u, *tid, Some(*sn as i64), start_idx, limit).await;
        }
        Some(Id::BoxSet(cid)) => {
            let key: Option<String> = sqlx::query_scalar("SELECT key FROM collections WHERE id = ?").bind(cid).fetch_optional(&app.db).await?;
            let Some(key) = key else { return Ok(json!({ "Items": [], "TotalRecordCount": 0, "StartIndex": 0 })); };
            let rows: Vec<TitleRow> = sqlx::query_as(&format!("{} WHERE t.set_key = ? AND {} ORDER BY t.year, t.sort", title_select(u), u.sees())).bind(key).fetch_all(&app.db).await?;
            let total = rows.len();
            let items: Vec<Value> = rows.into_iter().skip(start_idx).take(limit).map(|r| title_dto(app, u, &r, false)).collect();
            return Ok(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start_idx }));
        }
        Some(Id::Playlist(pid)) => {
            return playlist_items_inner(app, u, *pid, start_idx, limit).await;
        }
        Some(Id::Virtual(VIRTUAL_BOXSETS)) => {
            let rows: Vec<(i64, String, String, Option<String>, Option<String>)> = sqlx::query_as(
                &format!("SELECT c.id, c.name, c.overview, c.poster, c.backdrop FROM collections c WHERE EXISTS (SELECT 1 FROM titles t WHERE t.set_key = c.key AND {}) ORDER BY c.name", u.sees())
            ).fetch_all(&app.db).await?;
            let total = rows.len();
            let items: Vec<Value> = rows.into_iter().skip(start_idx).take(limit).map(|r| boxset_dto(app, r.0, &r.1, &r.2, r.3.as_deref(), r.4.as_deref())).collect();
            return Ok(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start_idx }));
        }
        Some(Id::Virtual(VIRTUAL_PLAYLISTS)) => {
            let rows: Vec<(i64, String, i64, bool)> = sqlx::query_as("SELECT id, name, updated, music FROM playlists WHERE user_id = ? OR shared ORDER BY updated DESC").bind(u.id).fetch_all(&app.db).await?;
            let total = rows.len();
            let items: Vec<Value> = rows.into_iter().skip(start_idx).take(limit).map(|r| playlist_dto(app, r.0, &r.1, r.2, r.3)).collect();
            return Ok(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start_idx }));
        }
        Some(Id::Virtual(VIRTUAL_LIVETV)) => {
            return live_channels_inner(app, u, start_idx, limit).await;
        }
        _ => {}
    }

    // Determine library scope if ParentId is a Library
    let mut scoped_user = u.clone();
    let mut lib_kind: Option<String> = None;
    if let Some(Id::Library(lid)) = &parent {
        if !u.may_open(*lid) { return Ok(json!({ "Items": [], "TotalRecordCount": 0, "StartIndex": 0 })); }
        scoped_user = u.clone().within(*lid);
        lib_kind = sqlx::query_scalar("SELECT kind FROM libraries WHERE id = ?").bind(lid).fetch_optional(&app.db).await?;
    }

    let want = |t: &str| {
        if exclude.contains(t) { return false; }
        if !types.is_empty() { return types.contains(t); }
        match lib_kind.as_deref() {
            Some("movie") => t == "movie",
            Some("show") => t == "series",
            Some("music") => if !album_ids.is_empty() || matches!(parent, Some(Id::Album(_))) { t == "audio" } else if !artist_ids.is_empty() || matches!(parent, Some(Id::Artist(_))) { t == "musicalbum" } else { t == "musicalbum" },
            Some("mixed") => t == "movie" || t == "series",
            None => match parent {
                Some(Id::Artist(_)) => t == "musicalbum",
                Some(Id::Album(_)) => t == "audio",
                Some(Id::Series(_)) => t == "episode",
                _ => t == "movie" || t == "series",
            },
            _ => false,
        }
    };

    let want_movies = want("movie");
    let want_series = want("series");
    let want_episodes = want("episode") && (types.contains("episode") || matches!(parent, Some(Id::Series(_))));
    let want_albums = want("musicalbum") || (matches!(parent, Some(Id::Artist(_))) && types.is_empty());
    let want_artists = want("musicartist") && types.contains("musicartist");
    let want_audio = want("audio") || (matches!(parent, Some(Id::Album(_))) && types.is_empty()) || !album_ids.is_empty();
    let want_boxsets = want("boxset") && types.contains("boxset");
    let want_playlists = want("playlist") && types.contains("playlist");

    let mut all: Vec<(String, i64, f64, Value)> = vec![]; // (sort_key, added, rating, dto)

    // Movies & Series
    if want_movies || want_series {
        let kind_cond = match (want_movies, want_series) {
            (true, true) => "1=1",
            (true, false) => "t.kind = 'movie'",
            (false, true) => "t.kind = 'show'",
            _ => "0=1",
        };
        let rows: Vec<TitleRow> = sqlx::query_as(&format!("{} WHERE {} AND {kind_cond}", title_select(&scoped_user), scoped_user.sees())).fetch_all(&app.db).await?;
        for r in rows {
            if !search.is_empty() && !matches_search(&r.title, &r.sort, &search) { continue; }
            if !matches_genres(&r.genres, &genres, &genre_ids) { continue; }
            if !years.is_empty() && !r.year.is_some_and(|y| years.contains(&y)) { continue; }
            let played = r.total > 0 && r.seen >= r.total;
            if let Some(f) = is_favorite && r.favorite != f { continue; }
            if let Some(pl) = is_played && played != pl { continue; }
            if is_resumable && r.position.unwrap_or(0.0) <= 0.0 { continue; }
            if let Some(sw) = &starts_with && !r.sort.starts_with(sw.as_str()) { continue; }
            let sort_val = match sort_by.as_str() {
                "datecreated" => format!("{:020}", r.added),
                "premieredate" | "productionyear" => format!("{:06}-{}", r.year.unwrap_or(0), r.sort),
                "communityrating" => format!("{:06.2}-{}", r.rating.unwrap_or(0.0), r.sort),
                "runtime" => format!("{:010}", r.file_duration.unwrap_or(0.0) as i64),
                _ => r.sort.clone(),
            };
            all.push((sort_val, r.added, r.rating.unwrap_or(0.0), title_dto(app, u, &r, false)));
        }
    }

    // Episodes (when explicitly requested)
    if want_episodes {
        let mut cond = scoped_user.sees();
        if let Some(Id::Series(tid)) = parent { cond += &format!(" AND e.title_id = {tid}"); }
        let rows: Vec<EpRow> = sqlx::query_as(&format!("{} WHERE {cond} ORDER BY t.sort, e.season, e.number", ep_select(&scoped_user))).fetch_all(&app.db).await?;
        for e in rows {
            if !search.is_empty() && !matches_search(&e.name, &e.show_title, &search) { continue; }
            let played = e.watched.unwrap_or(false);
            if let Some(pl) = is_played && played != pl { continue; }
            if is_resumable && e.position.unwrap_or(0.0) <= 0.0 { continue; }
            let sk = format!("{:06}-{:06}-{}", e.season, e.number, e.name.to_lowercase());
            all.push((sk, e.added, 0.0, episode_dto(app, u, &e)));
        }
    }

    // Music Artists
    if want_artists {
        let rows: Vec<ArtistRow> = sqlx::query_as(&format!(
            "SELECT m.id, m.library_id, m.name, m.sort, m.image, m.bio, m.mbid, m.added, \
             (SELECT COUNT(*) FROM albums x WHERE x.artist_id = m.id) AS albums, \
             EXISTS(SELECT 1 FROM hearts h WHERE h.user_id = {} AND h.kind = 'artist' AND h.item_id = m.id) AS liked \
             FROM music_artists m WHERE {}", scoped_user.id, listen::sees_artist(&scoped_user)
        )).fetch_all(&app.db).await?;
        for a in rows {
            if !search.is_empty() && !matches_search(&a.name, &a.sort, &search) { continue; }
            if let Some(f) = is_favorite && a.liked != f { continue; }
            if let Some(sw) = &starts_with && !a.sort.starts_with(sw.as_str()) { continue; }
            all.push((a.sort.clone(), a.added, 0.0, artist_dto(app, &a)));
        }
    }

    // Music Albums
    if want_albums {
        let mut cond = listen::sees_album(&scoped_user);
        if let Some(Id::Artist(aid)) = parent { cond += &format!(" AND a.artist_id = {aid}"); }
        else if !artist_ids.is_empty() {
            let list = artist_ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            cond += &format!(" AND a.artist_id IN ({list})");
        }
        let rows: Vec<AlbumRow> = sqlx::query_as(&format!(
            "SELECT a.id, a.library_id, a.artist_id, m.name AS artist, a.title, a.sort, a.year, a.genres, a.cover, a.added, \
             (SELECT COUNT(*) FROM tracks x WHERE x.album_id = a.id) AS songs, \
             COALESCE((SELECT SUM(x.duration) FROM tracks x WHERE x.album_id = a.id), 0.0) AS duration, \
             EXISTS(SELECT 1 FROM hearts h WHERE h.user_id = {} AND h.kind = 'album' AND h.item_id = a.id) AS liked \
             FROM albums a JOIN music_artists m ON m.id = a.artist_id WHERE {cond}", scoped_user.id
        )).fetch_all(&app.db).await?;
        for a in rows {
            if !search.is_empty() && !matches_search(&a.title, &a.artist, &search) { continue; }
            if !matches_genres(&a.genres, &genres, &genre_ids) { continue; }
            if !years.is_empty() && !a.year.is_some_and(|y| years.contains(&y)) { continue; }
            if let Some(f) = is_favorite && a.liked != f { continue; }
            if let Some(sw) = &starts_with && !a.sort.starts_with(sw.as_str()) { continue; }
            let sk = match sort_by.as_str() {
                "datecreated" => format!("{:020}", a.added),
                "premieredate" | "productionyear" => format!("{:06}-{}", a.year.unwrap_or(0), a.sort),
                "albumartist" => format!("{}-{:06}-{}", a.artist.to_lowercase(), a.year.unwrap_or(0), a.sort),
                _ => a.sort.clone(),
            };
            all.push((sk, a.added, 0.0, album_dto(app, &a)));
        }
    }

    // Audio Tracks
    if want_audio {
        let mut cond = listen::sees_album(&scoped_user);
        if listen::clean(&scoped_user) { cond += " AND NOT k.explicit"; }
        if let Some(Id::Album(aid)) = parent { cond += &format!(" AND k.album_id = {aid}"); }
        else if !album_ids.is_empty() {
            let list = album_ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            cond += &format!(" AND k.album_id IN ({list})");
        }
        if let Some(Id::Artist(aid)) = parent { cond += &format!(" AND a.artist_id = {aid}"); }
        else if !artist_ids.is_empty() {
            let list = artist_ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            cond += &format!(" AND a.artist_id IN ({list})");
        }
        let rows: Vec<TrackRow> = sqlx::query_as(&format!(
            "SELECT k.id, k.album_id, a.artist_id, k.title, k.sort, k.artist, a.title AS album, m.name AS album_artist, \
             a.cover, a.year, a.genres, k.disc, k.number, k.duration, k.format, k.kbps, k.rate, k.channels, k.size, k.added, \
             EXISTS(SELECT 1 FROM hearts h WHERE h.user_id = {} AND h.kind = 'track' AND h.item_id = k.id) AS liked, \
             (SELECT COUNT(*) FROM spins s WHERE s.track_id = k.id AND s.user_id = {}) AS plays \
             FROM tracks k JOIN albums a ON a.id = k.album_id JOIN music_artists m ON m.id = a.artist_id WHERE {cond}", scoped_user.id, scoped_user.id
        )).fetch_all(&app.db).await?;
        for t in rows {
            if !search.is_empty() && !matches_search(&t.title, &t.artist, &search) { continue; }
            if !matches_genres(&t.genres, &genres, &genre_ids) { continue; }
            if let Some(f) = is_favorite && t.liked != f { continue; }
            let sk = match sort_by.as_str() {
                "datecreated" => format!("{:020}", t.added),
                "playcount" => format!("{:010}", t.plays),
                "indexnumber" | "parentindexnumber" | "sortname" if matches!(parent, Some(Id::Album(_))) || !album_ids.is_empty() => format!("{:04}-{:06}-{}", t.disc, t.number, t.sort),
                _ => t.sort.clone(),
            };
            all.push((sk, t.added, 0.0, track_dto(app, u, &t)));
        }
    }

    // BoxSets
    if want_boxsets {
        let rows: Vec<(i64, String, String, Option<String>, Option<String>)> = sqlx::query_as(
            &format!("SELECT c.id, c.name, c.overview, c.poster, c.backdrop FROM collections c WHERE EXISTS (SELECT 1 FROM titles t WHERE t.set_key = c.key AND {})", scoped_user.sees())
        ).fetch_all(&app.db).await?;
        for r in rows {
            if !search.is_empty() && !matches_search(&r.1, &r.1, &search) { continue; }
            all.push((r.1.to_lowercase(), 0, 0.0, boxset_dto(app, r.0, &r.1, &r.2, r.3.as_deref(), r.4.as_deref())));
        }
    }

    // Playlists
    if want_playlists {
        let rows: Vec<(i64, String, i64, bool)> = sqlx::query_as("SELECT id, name, updated, music FROM playlists WHERE user_id = ? OR shared").bind(u.id).fetch_all(&app.db).await?;
        for r in rows {
            if !search.is_empty() && !matches_search(&r.1, &r.1, &search) { continue; }
            all.push((r.1.to_lowercase(), r.2, 0.0, playlist_dto(app, r.0, &r.1, r.2, r.3)));
        }
    }

    if sort_by == "random" {
        use rand::seq::SliceRandom;
        all.shuffle(&mut rand::rng());
    } else {
        all.sort_by(|a, b| if desc { b.0.cmp(&a.0) } else { a.0.cmp(&b.0) });
    }
    let total = all.len();
    let items: Vec<Value> = all.into_iter().skip(start_idx).take(limit).map(|x| x.3).collect();
    Ok(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start_idx }))
}

fn matches_search(a: &str, b: &str, q: &str) -> bool {
    let q = q.to_ascii_lowercase();
    a.to_ascii_lowercase().contains(&q) || b.to_ascii_lowercase().contains(&q)
}
fn matches_genres(json_genres: &str, want: &[String], genre_ids: &HashSet<String>) -> bool {
    if want.is_empty() && genre_ids.is_empty() { return true; }
    let list: Vec<String> = serde_json::from_str(json_genres).unwrap_or_default();
    (want.is_empty() || want.iter().any(|w| list.iter().any(|g| g.eq_ignore_ascii_case(w))))
        && (genre_ids.is_empty() || list.iter().any(|g| genre_ids.contains(&ids::named_guid("genre", g))))
}

/* ---------- Latest, Resume, NextUp, Seasons, Episodes ---------- */

pub async fn latest_items(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    Ok(Json(latest_inner(&app, &u.user, &Params::parse(raw.as_deref())).await?))
}
pub async fn user_latest_items(State(app): S, u: JfUser, Path(_uid): Path<String>, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    Ok(Json(latest_inner(&app, &u.user, &Params::parse(raw.as_deref())).await?))
}

async fn latest_inner(app: &App, u: &User, p: &Params) -> R<Value> {
    let limit = p.usize("limit").unwrap_or(20).min(100);
    let parent = p.get("parentid").and_then(Id::decode);
    let mut scoped = u.clone();
    let mut lib_kind: Option<String> = None;
    if let Some(Id::Library(lid)) = parent {
        if !u.may_open(lid) { return Ok(json!([])); }
        scoped = u.clone().within(lid);
        lib_kind = sqlx::query_scalar("SELECT kind FROM libraries WHERE id = ?").bind(lid).fetch_optional(&app.db).await?;
    }
    if lib_kind.as_deref() == Some("music") || p.list("includeitemtypes").iter().any(|t| t.eq_ignore_ascii_case("musicalbum") || t.eq_ignore_ascii_case("audio")) {
        let rows: Vec<AlbumRow> = sqlx::query_as(&format!(
            "SELECT a.id, a.library_id, a.artist_id, m.name AS artist, a.title, a.sort, a.year, a.genres, a.cover, a.added, \
             (SELECT COUNT(*) FROM tracks x WHERE x.album_id = a.id) AS songs, \
             COALESCE((SELECT SUM(x.duration) FROM tracks x WHERE x.album_id = a.id), 0.0) AS duration, \
             EXISTS(SELECT 1 FROM hearts h WHERE h.user_id = {} AND h.kind = 'album' AND h.item_id = a.id) AS liked \
             FROM albums a JOIN music_artists m ON m.id = a.artist_id WHERE {} ORDER BY a.added DESC, a.id DESC LIMIT {limit}", scoped.id, listen::sees_album(&scoped)
        )).fetch_all(&app.db).await?;
        return Ok(json!(rows.iter().map(|a| album_dto(app, a)).collect::<Vec<_>>()));
    }
    let kind_cond = match lib_kind.as_deref() {
        Some("movie") => "AND t.kind = 'movie'",
        Some("show") => "AND t.kind = 'show'",
        _ => "",
    };
    let rows: Vec<TitleRow> = sqlx::query_as(&format!("{} WHERE {} {kind_cond} ORDER BY t.added DESC, t.id DESC LIMIT {limit}", title_select(&scoped), scoped.sees())).fetch_all(&app.db).await?;
    Ok(json!(rows.iter().map(|r| title_dto(app, u, r, false)).collect::<Vec<_>>()))
}

pub async fn resume_items(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    Ok(Json(resume_inner(&app, &u.user, &Params::parse(raw.as_deref())).await?))
}
pub async fn user_resume_items(State(app): S, u: JfUser, Path(_uid): Path<String>, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    Ok(Json(resume_inner(&app, &u.user, &Params::parse(raw.as_deref())).await?))
}

async fn resume_inner(app: &App, u: &User, p: &Params) -> R<Value> {
    let limit = p.usize("limit").unwrap_or(20).min(100);
    let movies: Vec<TitleRow> = sqlx::query_as(&format!(
        "{} WHERE {} AND t.kind = 'movie' AND p.position > 0 AND COALESCE(p.watched, 0) = 0 ORDER BY p.updated DESC LIMIT {limit}", title_select(u), u.sees()
    )).fetch_all(&app.db).await?;
    let eps: Vec<EpRow> = sqlx::query_as(&format!(
        "{} WHERE {} AND p.position > 0 AND COALESCE(p.watched, 0) = 0 ORDER BY p.updated DESC LIMIT {limit}", ep_select(u), u.sees()
    )).fetch_all(&app.db).await?;
    let mut combined: Vec<(i64, Value)> = vec![];
    for m in movies { combined.push((m.updated.unwrap_or(0), title_dto(app, u, &m, false))); }
    for e in eps { combined.push((e.updated.unwrap_or(0), episode_dto(app, u, &e))); }
    combined.sort_by(|a, b| b.0.cmp(&a.0));
    combined.truncate(limit);
    let total = combined.len();
    let items: Vec<Value> = combined.into_iter().map(|x| x.1).collect();
    Ok(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": 0 }))
}

pub async fn next_up(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let p = Params::parse(raw.as_deref());
    let limit = p.usize("limit").unwrap_or(24).min(100);
    let series_filter = p.get("seriesid").and_then(Id::decode).and_then(|id| match id { Id::Series(t) => Some(t), _ => None });
    let shows: Vec<(i64, i64)> = if let Some(tid) = series_filter {
        vec![(tid, now())]
    } else {
        sqlx::query_as(&format!(
            "SELECT e.title_id, MAX(p.updated) AS at FROM progress p JOIN episodes e ON p.kind = 'episode' AND e.id = p.item_id \
             JOIN titles t ON t.id = e.title_id WHERE p.user_id = ? AND (p.position > 0 OR p.watched) AND {} \
             GROUP BY e.title_id ORDER BY at DESC LIMIT 50", u.user.sees()
        )).bind(u.user.id).fetch_all(&app.db).await?
    };
    let mut items = vec![];
    for (tid, _) in shows {
        if items.len() >= limit { break; }
        let eps: Vec<EpRow> = sqlx::query_as(&format!("{} WHERE e.title_id = ? AND e.season > 0 AND {} ORDER BY e.season, e.number", ep_select(&u.user), u.user.sees())).bind(tid).fetch_all(&app.db).await?;
        let last = eps.iter().enumerate().filter(|(_, e)| e.updated.is_some() && (e.watched == Some(true) || e.position.unwrap_or(0.0) > 0.0)).max_by_key(|(i, e)| (e.updated, *i));
        let pick = match last {
            None => eps.first(),
            Some((i, e)) if e.position.unwrap_or(0.0) > 0.0 && e.watched != Some(true) => eps.get(i),
            Some((i, _)) => eps[i + 1..].iter().find(|e| e.watched != Some(true)),
        };
        if let Some(ep) = pick { items.push(episode_dto(&app, &u.user, ep)); }
    }
    let total = items.len();
    Ok(Json(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": 0 })))
}

pub async fn show_seasons(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    let Some(Id::Series(tid)) = Id::decode(&id) else { return Err(E::not_found()); };
    Ok(Json(seasons_of_show(&app, &u.user, tid).await?))
}

async fn seasons_of_show(app: &App, u: &User, tid: i64) -> R<Value> {
    let show: TitleRow = sqlx::query_as(&format!("{} WHERE t.id = ? AND t.kind = 'show' AND {}", title_select(u), u.sees())).bind(tid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    let nums: Vec<i64> = sqlx::query_scalar("SELECT DISTINCT season FROM episodes WHERE title_id = ? ORDER BY season = 0, season").bind(tid).fetch_all(&app.db).await?;
    let mut items = vec![];
    for sn in nums { items.push(season_dto(app, u, &show, sn).await?); }
    let total = items.len();
    Ok(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": 0 }))
}

pub async fn show_episodes(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let Some(Id::Series(tid)) = Id::decode(&id) else { return Err(E::not_found()); };
    let p = Params::parse(raw.as_deref());
    let season = p.i64("season").or_else(|| p.get("seasonid").and_then(Id::decode).and_then(|x| match x { Id::Season(_, sn) => Some(sn as i64), _ => None }));
    let start = p.usize("startindex").unwrap_or(0);
    let limit = p.usize("limit").unwrap_or(500).min(1000);
    Ok(Json(episodes_of_show(&app, &u.user, tid, season, start, limit).await?))
}

async fn episodes_of_show(app: &App, u: &User, tid: i64, season: Option<i64>, start: usize, limit: usize) -> R<Value> {
    let extra = season.map(|s| format!("AND e.season = {s}")).unwrap_or_default();
    let rows: Vec<EpRow> = sqlx::query_as(&format!("{} WHERE e.title_id = ? AND {} {extra} ORDER BY e.season = 0, e.season, e.number", ep_select(u), u.sees())).bind(tid).fetch_all(&app.db).await?;
    let total = rows.len();
    let items: Vec<Value> = rows.into_iter().skip(start).take(limit).map(|e| episode_dto(app, u, &e)).collect();
    Ok(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start }))
}

/* ---------- Similar, Filters, Genres, Artists, Search, Playlists, Lyrics, Segments ---------- */

pub async fn similar_items(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let limit = Params::parse(raw.as_deref()).usize("limit").unwrap_or(12).min(50);
    let Some(decoded) = Id::decode(&id) else { return Ok(Json(json!({ "Items": [], "TotalRecordCount": 0, "StartIndex": 0 }))); };
    match decoded {
        Id::Movie(tid) | Id::Series(tid) => {
            let cur: Option<(String, String, Option<i64>)> = sqlx::query_as("SELECT kind, genres, year FROM titles WHERE id = ?").bind(tid).fetch_optional(&app.db).await?;
            let Some((kind, genres, year)) = cur else { return Ok(Json(json!({ "Items": [], "TotalRecordCount": 0, "StartIndex": 0 }))); };
            let rows: Vec<TitleRow> = sqlx::query_as(&format!(
                "{} WHERE {} AND t.kind = ?1 AND t.id != ?2 \
                 ORDER BY (SELECT COUNT(*) FROM json_each(t.genres) a JOIN json_each(?3) b ON a.value = b.value) DESC, ABS(COALESCE(t.year, 0) - ?4) LIMIT {limit}", title_select(&u.user), u.user.sees()
            )).bind(kind).bind(tid).bind(genres).bind(year.unwrap_or(0)).fetch_all(&app.db).await?;
            let total = rows.len();
            Ok(Json(json!({ "Items": rows.iter().map(|r| title_dto(&app, &u.user, r, false)).collect::<Vec<_>>(), "TotalRecordCount": total, "StartIndex": 0 })))
        }
        _ => Ok(Json(json!({ "Items": [], "TotalRecordCount": 0, "StartIndex": 0 }))),
    }
}

pub async fn empty_list() -> Json<Value> { Json(json!([])) }
pub async fn empty_query_result() -> Json<Value> { Json(json!({ "Items": [], "TotalRecordCount": 0, "StartIndex": 0 })) }
pub async fn theme_media() -> Json<Value> {
    Json(json!({
        "ThemeVideosResult": { "Items": [], "TotalRecordCount": 0, "StartIndex": 0 },
        "ThemeSongsResult": { "Items": [], "TotalRecordCount": 0, "StartIndex": 0 },
        "SoundtrackSongsResult": { "Items": [], "TotalRecordCount": 0, "StartIndex": 0 }
    }))
}

pub async fn filters(State(app): S, u: JfUser) -> R<Json<Value>> {
    let genres: Vec<String> = sqlx::query_scalar(&format!("SELECT DISTINCT g.value FROM titles t, json_each(t.genres) g WHERE {} ORDER BY g.value", u.user.sees())).fetch_all(&app.db).await?;
    let years: Vec<i64> = sqlx::query_scalar(&format!("SELECT DISTINCT t.year FROM titles t WHERE {} AND t.year IS NOT NULL ORDER BY t.year DESC", u.user.sees())).fetch_all(&app.db).await?;
    let ratings: Vec<String> = sqlx::query_scalar(&format!("SELECT DISTINCT t.certificate FROM titles t WHERE {} AND t.certificate IS NOT NULL AND t.certificate != '' ORDER BY t.certificate", u.user.sees())).fetch_all(&app.db).await?;
    Ok(Json(json!({ "Genres": genres, "Tags": [], "OfficialRatings": ratings, "Years": years })))
}

pub async fn filters2(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let p = Params::parse(raw.as_deref());
    let mut user = u.user;
    if let Some(Id::Library(lid)) = p.get("parentid").and_then(Id::decode) {
        if !user.may_open(lid) { return Err(E::not_found()); }
        user = user.within(lid);
    }
    let names: Vec<String> = sqlx::query_scalar(&format!(
        "SELECT DISTINCT g.value FROM titles t, json_each(t.genres) g WHERE {} ORDER BY g.value COLLATE NOCASE", user.sees()
    )).fetch_all(&app.db).await?;
    let genres: Vec<_> = names.iter().map(|g| json!({ "Name": g, "Id": ids::named_guid("genre", g) })).collect();
    Ok(Json(json!({ "Genres": genres, "Tags": [], "AudioLanguages": [], "SubtitleLanguages": [] })))
}

pub async fn genres_list(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let p = Params::parse(raw.as_deref());
    let start = p.usize("startindex").unwrap_or(0);
    let limit = p.usize("limit").unwrap_or(200).min(1000);
    let names: Vec<String> = sqlx::query_scalar(&format!("SELECT DISTINCT g.value FROM titles t, json_each(t.genres) g WHERE {} ORDER BY g.value COLLATE NOCASE", u.user.sees())).fetch_all(&app.db).await?;
    let total = names.len();
    let items: Vec<Value> = names.into_iter().skip(start).take(limit).map(|g| json!({
        "Name": g,
        "ServerId": ids::server_id(&app),
        "Id": ids::named_guid("genre", &g),
        "Type": "Genre",
        "MediaType": "Unknown",
        "IsFolder": true,
        "ImageTags": {},
        "BackdropImageTags": []
    })).collect();
    Ok(Json(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start })))
}

pub async fn music_genres_list(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let p = Params::parse(raw.as_deref());
    let start = p.usize("startindex").unwrap_or(0);
    let limit = p.usize("limit").unwrap_or(200).min(1000);
    let names: Vec<String> = sqlx::query_scalar(&format!("SELECT DISTINCT g.value FROM albums a, json_each(a.genres) g WHERE {} ORDER BY g.value COLLATE NOCASE", listen::sees_album(&u.user))).fetch_all(&app.db).await?;
    let total = names.len();
    let items: Vec<Value> = names.into_iter().skip(start).take(limit).map(|g| json!({
        "Name": g,
        "ServerId": ids::server_id(&app),
        "Id": ids::named_guid("genre", &g),
        "Type": "MusicGenre",
        "MediaType": "Unknown",
        "IsFolder": true,
        "ImageTags": {},
        "BackdropImageTags": []
    })).collect();
    Ok(Json(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start })))
}

pub async fn artists_list(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let p = Params::parse(raw.as_deref());
    let start = p.usize("startindex").unwrap_or(0);
    let limit = p.usize("limit").unwrap_or(200).min(1000);
    let search = p.get("searchterm").unwrap_or("").trim().to_string();
    let mut scoped = u.user.clone();
    if let Some(Id::Library(lid)) = p.get("parentid").and_then(Id::decode) { scoped = scoped.within(lid); }
    let rows: Vec<ArtistRow> = sqlx::query_as(&format!(
        "SELECT m.id, m.library_id, m.name, m.sort, m.image, m.bio, m.mbid, m.added, \
         (SELECT COUNT(*) FROM albums x WHERE x.artist_id = m.id) AS albums, \
         EXISTS(SELECT 1 FROM hearts h WHERE h.user_id = {} AND h.kind = 'artist' AND h.item_id = m.id) AS liked \
         FROM music_artists m WHERE {} ORDER BY m.sort", scoped.id, listen::sees_artist(&scoped)
    )).fetch_all(&app.db).await?;
    let filtered: Vec<ArtistRow> = rows.into_iter().filter(|a| search.is_empty() || matches_search(&a.name, &a.sort, &search)).collect();
    let total = filtered.len();
    let items: Vec<Value> = filtered.into_iter().skip(start).take(limit).map(|a| artist_dto(&app, &a)).collect();
    Ok(Json(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start })))
}

pub async fn search_hints(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let p = Params::parse(raw.as_deref());
    let term = p.get("searchterm").unwrap_or("").trim().to_string();
    let limit = p.usize("limit").unwrap_or(24).min(100);
    if term.is_empty() { return Ok(Json(json!({ "SearchHints": [], "TotalRecordCount": 0 }))); }
    let like = format!("%{}%", term.replace('%', ""));
    let mut hints = vec![];
    let titles: Vec<TitleRow> = sqlx::query_as(&format!("{} WHERE {} AND (t.title LIKE ?1 OR t.sort LIKE ?1) ORDER BY t.sort LIMIT {limit}", title_select(&u.user), u.user.sees())).bind(&like).fetch_all(&app.db).await?;
    for t in titles {
        hints.push(json!({
            "ItemId": if t.kind == "movie" { Id::Movie(t.id) } else { Id::Series(t.id) }.encode(),
            "Id": if t.kind == "movie" { Id::Movie(t.id) } else { Id::Series(t.id) }.encode(),
            "Name": t.title,
            "ProductionYear": t.year,
            "Type": if t.kind == "movie" { "Movie" } else { "Series" },
            "PrimaryImageTag": t.poster.as_deref().map(ids::image_tag),
            "MediaType": if t.kind == "movie" { "Video" } else { "Unknown" }
        }));
    }
    let albums: Vec<AlbumRow> = sqlx::query_as(&format!(
        "SELECT a.id, a.library_id, a.artist_id, m.name AS artist, a.title, a.sort, a.year, a.genres, a.cover, a.added, \
         (SELECT COUNT(*) FROM tracks x WHERE x.album_id = a.id) AS songs, \
         COALESCE((SELECT SUM(x.duration) FROM tracks x WHERE x.album_id = a.id), 0.0) AS duration, 0 AS liked \
         FROM albums a JOIN music_artists m ON m.id = a.artist_id WHERE {} AND (a.title LIKE ?1 OR m.name LIKE ?1) LIMIT 12", listen::sees_album(&u.user)
    )).bind(&like).fetch_all(&app.db).await?;
    for a in albums {
        hints.push(json!({
            "ItemId": Id::Album(a.id).encode(),
            "Id": Id::Album(a.id).encode(),
            "Name": a.title,
            "AlbumArtist": a.artist,
            "ProductionYear": a.year,
            "Type": "MusicAlbum",
            "PrimaryImageTag": a.cover.as_deref().map(ids::image_tag),
            "MediaType": "Audio"
        }));
    }
    hints.truncate(limit);
    let total = hints.len();
    Ok(Json(json!({ "SearchHints": hints, "TotalRecordCount": total })))
}

pub async fn playlist_items(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let Some(Id::Playlist(pid)) = Id::decode(&id) else { return Err(E::not_found()); };
    let p = Params::parse(raw.as_deref());
    Ok(Json(playlist_items_inner(&app, &u.user, pid, p.usize("startindex").unwrap_or(0), p.usize("limit").unwrap_or(200)).await?))
}

async fn playlist_items_inner(app: &App, u: &User, pid: i64, start: usize, limit: usize) -> R<Value> {
    let ok: Option<i64> = sqlx::query_scalar("SELECT id FROM playlists WHERE id = ? AND (user_id = ? OR shared)").bind(pid).bind(u.id).fetch_optional(&app.db).await?;
    if ok.is_none() { return Err(E::not_found()); }
    let entries: Vec<(i64, String, i64)> = sqlx::query_as("SELECT id, kind, item_id FROM playlist_items WHERE playlist_id = ? ORDER BY ord, id").bind(pid).fetch_all(&app.db).await?;
    let mut items = vec![];
    for (entry_id, kind, item_id) in entries {
        let jf_id = match kind.as_str() {
            "movie" => Id::Movie(item_id).encode(),
            "episode" => Id::Episode(item_id).encode(),
            "track" => Id::Track(item_id).encode(),
            _ => continue,
        };
        if let Ok(mut dto) = fetch_single_item(app, u, &jf_id, false).await {
            dto["PlaylistItemId"] = json!(entry_id.to_string());
            items.push(dto);
        }
    }
    let total = items.len();
    let page: Vec<Value> = items.into_iter().skip(start).take(limit).collect();
    Ok(json!({ "Items": page, "TotalRecordCount": total, "StartIndex": start }))
}

pub async fn audio_lyrics(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    let Some(Id::Track(kid)) = Id::decode(&id) else { return Err(E::not_found()); };
    let Some(_) = fetch_track_row(&app, &u.user, kid).await? else { return Err(E::not_found()); };
    let raw: Option<String> = sqlx::query_scalar("SELECT words FROM lyrics WHERE track_id = ?").bind(kid).fetch_optional(&app.db).await?;
    let Some(words) = raw.filter(|w| !w.trim().is_empty()) else { return Err(E::not_found()); };
    let mut lines = vec![];
    for line in words.lines() {
        let l = line.trim();
        if l.is_empty() { continue; }
        // Parse LRC `[mm:ss.xx] text` if timed.
        if let Some(rest) = l.strip_prefix('[') && let Some((ts, text)) = rest.split_once(']') {
            if let Some((m, s)) = ts.split_once(':') && let (Ok(m), Ok(s)) = (m.parse::<f64>(), s.parse::<f64>()) {
                lines.push(json!({ "Text": text.trim(), "Start": secs_to_ticks(m * 60.0 + s) }));
                continue;
            }
        }
        lines.push(json!({ "Text": l }));
    }
    Ok(Json(json!({ "Metadata": {}, "Lyrics": lines })))
}

pub async fn instant_mix(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let limit = Params::parse(raw.as_deref()).usize("limit").unwrap_or(50).min(200);
    let mut cond = listen::sees_album(&u.user);
    if listen::clean(&u.user) { cond += " AND NOT k.explicit"; }
    if let Some(Id::Artist(aid)) = Id::decode(&id) { cond += &format!(" AND a.artist_id = {aid}"); }
    let rows: Vec<TrackRow> = sqlx::query_as(&format!(
        "SELECT k.id, k.album_id, a.artist_id, k.title, k.sort, k.artist, a.title AS album, m.name AS album_artist, \
         a.cover, a.year, a.genres, k.disc, k.number, k.duration, k.format, k.kbps, k.rate, k.channels, k.size, k.added, \
         EXISTS(SELECT 1 FROM hearts h WHERE h.user_id = {} AND h.kind = 'track' AND h.item_id = k.id) AS liked, \
         (SELECT COUNT(*) FROM spins s WHERE s.track_id = k.id AND s.user_id = {}) AS plays \
         FROM tracks k JOIN albums a ON a.id = k.album_id JOIN music_artists m ON m.id = a.artist_id WHERE {cond} ORDER BY RANDOM() LIMIT {limit}", u.user.id, u.user.id
    )).fetch_all(&app.db).await?;
    let total = rows.len();
    Ok(Json(json!({ "Items": rows.iter().map(|t| track_dto(&app, &u.user, t)).collect::<Vec<_>>(), "TotalRecordCount": total, "StartIndex": 0 })))
}

pub async fn media_segments(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    let (file_id, probe_json): (i64, String) = match Id::decode(&id) {
        Some(Id::Movie(tid)) => sqlx::query_as(&format!("SELECT f.id, f.probe FROM files f JOIN titles t ON t.id = f.title_id WHERE t.id = ? AND f.episode_id IS NULL AND {} ORDER BY f.size DESC LIMIT 1", u.user.sees())).bind(tid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?,
        Some(Id::Episode(eid)) => sqlx::query_as(&format!("SELECT f.id, f.probe FROM files f JOIN titles t ON t.id = f.title_id WHERE f.episode_id = ? AND {} ORDER BY f.size DESC LIMIT 1", u.user.sees())).bind(eid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?,
        _ => return Ok(Json(json!({ "Items": [], "TotalRecordCount": 0, "StartIndex": 0 }))),
    };
    let probe: Probe = serde_json::from_str(&probe_json).unwrap_or_default();
    let marks = crate::marks::of(&app, file_id, &probe).await;
    let items: Vec<Value> = marks.into_iter().enumerate().map(|(i, m)| {
        let kind = match m.kind.as_str() {
            "intro" => "Intro",
            "recap" => "Recap",
            "credits" => "Outro",
            "ads" => "Commercial",
            _ => "Unknown",
        };
        json!({
            "Id": ids::named_guid("seg", &format!("{id}:{i}")),
            "ItemId": id,
            "Type": kind,
            "StartTicks": secs_to_ticks(m.start),
            "EndTicks": secs_to_ticks(m.end)
        })
    }).collect();
    let total = items.len();
    Ok(Json(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": 0 })))
}

/* ---------- Live TV ---------- */

pub async fn livetv_info(State(app): S, u: JfUser) -> R<Json<Value>> {
    let enabled = u.user.live().is_ok() && sqlx::query_scalar::<_, i64>("SELECT EXISTS(SELECT 1 FROM channels WHERE stale = 0)").fetch_one(&app.db).await? == 1;
    Ok(Json(json!({ "IsEnabled": enabled, "EnabledUsers": [Id::User(u.user.id).encode()], "Services": [] })))
}

pub async fn live_item(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    if !matches!(Id::decode(&id), Some(Id::Channel(_) | Id::Program(..) | Id::Recording(_))) { return Err(E::not_found()); }
    Ok(Json(fetch_single_item(&app, &u.user, &id, false).await?))
}

pub async fn livetv_channels(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let p = Params::parse(raw.as_deref());
    Ok(Json(live_channels_inner(&app, &u.user, p.usize("startindex").unwrap_or(0), p.usize("limit").unwrap_or(200)).await?))
}

async fn live_channels_inner(app: &App, u: &User, start: usize, limit: usize) -> R<Value> {
    u.live()?;
    let rows: Vec<(String, i64, String, String, String)> = sqlx::query_as(
        "SELECT id, num, name, logo, genre FROM channels WHERE stale = 0 ORDER BY ord, num, name"
    ).fetch_all(&app.db).await?;
    let total = rows.len();
    let mut items = vec![];
    for (id, num, name, logo, genre) in rows.into_iter().skip(start).take(limit) {
        items.push(channel_dto(app, u, &id, num, &name, &logo, &genre).await?);
    }
    Ok(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": start }))
}

pub async fn livetv_recordings(State(app): S, u: JfUser) -> R<Json<Value>> {
    u.user.live()?;
    let rows: Vec<(i64, String, String, String, f64, i64, Option<i64>)> = sqlx::query_as(
        "SELECT id, title, sub, descr, duration, start, library_id FROM recordings WHERE state = 'done' ORDER BY start DESC LIMIT 200"
    ).fetch_all(&app.db).await?;
    let items: Vec<Value> = rows.into_iter().filter(|r| u.user.may_open(r.6.unwrap_or(0))).map(|r| recording_dto(&app, r.0, &r.1, &r.2, &r.3, r.4, r.5)).collect();
    let total = items.len();
    Ok(Json(json!({ "Items": items, "TotalRecordCount": total, "StartIndex": 0 })))
}

/* ---------- UserData (Played / Favorite) ---------- */

pub async fn get_userdata(State(app): S, u: JfUser, Path((_uid, id)): Path<(String, String)>) -> R<Json<Value>> {
    read_data(&app, &u.user, &id).await
}

pub async fn mark_played(State(app): S, u: JfUser, Path((_uid, id)): Path<(String, String)>) -> R<Json<Value>> {
    set_played(&app, &u.user, &id, true).await
}
pub async fn mark_unplayed(State(app): S, u: JfUser, Path((_uid, id)): Path<(String, String)>) -> R<Json<Value>> {
    set_played(&app, &u.user, &id, false).await
}
pub async fn mark_played_short(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    set_played(&app, &u.user, &id, true).await
}
pub async fn mark_unplayed_short(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    set_played(&app, &u.user, &id, false).await
}

pub async fn mark_favorite(State(app): S, u: JfUser, Path((_uid, id)): Path<(String, String)>) -> R<Json<Value>> {
    set_favorite(&app, &u.user, &id, true).await
}
pub async fn unmark_favorite(State(app): S, u: JfUser, Path((_uid, id)): Path<(String, String)>) -> R<Json<Value>> {
    set_favorite(&app, &u.user, &id, false).await
}
pub async fn mark_favorite_short(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    set_favorite(&app, &u.user, &id, true).await
}
pub async fn unmark_favorite_short(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    set_favorite(&app, &u.user, &id, false).await
}

#[derive(Default, serde::Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct UserUpdate {
    #[serde(alias = "played")]
    played: Option<bool>,
    #[serde(alias = "playbackPositionTicks")]
    playback_position_ticks: Option<i64>,
    #[serde(alias = "isFavorite")]
    is_favorite: Option<bool>,
    #[serde(alias = "likes")]
    likes: Option<bool>,
}

pub async fn user_data(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    read_data(&app, &u.user, &id).await
}

async fn read_data(app: &App, u: &User, id: &str) -> R<Json<Value>> {
    let mut item = fetch_single_item(app, u, id, false).await?;
    if !item["UserData"].is_object() { return Err(E::not_found()); }
    Ok(Json(item["UserData"].take()))
}

pub async fn update_user_data(State(app): S, u: JfUser, Path(id): Path<String>, Json(update): Json<UserUpdate>) -> R<Json<Value>> {
    apply_update(&app, &u.user, &id, update, false).await
}

pub async fn rating(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let likes = Params::parse(raw.as_deref()).bool("likes").ok_or_else(|| E::bad("Missing likes."))?;
    apply_update(&app, &u.user, &id, UserUpdate { likes: Some(likes), ..Default::default() }, false).await
}

pub async fn clear_rating(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    apply_update(&app, &u.user, &id, UserUpdate::default(), true).await
}

async fn set_played(app: &App, u: &User, id: &str, played: bool) -> R<Json<Value>> {
    apply_update(app, u, id, UserUpdate { played: Some(played), ..Default::default() }, false).await
}

async fn set_favorite(app: &App, u: &User, id: &str, fav: bool) -> R<Json<Value>> {
    apply_update(app, u, id, UserUpdate { is_favorite: Some(fav), ..Default::default() }, false).await
}

// Validate visibility before writing, and apply combined client edits atomically.
async fn apply_update(app: &App, u: &User, raw: &str, update: UserUpdate, clear_rating: bool) -> R<Json<Value>> {
    let item = fetch_single_item(app, u, raw, false).await?;
    let id = Id::decode(raw).ok_or_else(E::not_found)?;
    if item["Id"] != id.encode() { return Err(E::not_found()); }
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    let video = matches!(id, Id::Movie(_) | Id::Episode(_));
    if update.played.is_some() || (video && update.playback_position_ticks.is_some()) {
        let (kind, ids): (&str, Vec<i64>) = match id {
            Id::Movie(id) => ("movie", vec![id]),
            Id::Episode(id) => ("episode", vec![id]),
            Id::Series(tid) => ("episode", sqlx::query_scalar("SELECT id FROM episodes WHERE title_id = ? AND season > 0").bind(tid).fetch_all(&mut *tx).await?),
            Id::Season(tid, sn) => ("episode", sqlx::query_scalar("SELECT id FROM episodes WHERE title_id = ? AND season = ?").bind(tid).bind(sn).fetch_all(&mut *tx).await?),
            _ => return Err(E::not_found()),
        };
        let watched = update.played.unwrap_or(item["UserData"]["Played"] == true);
        let position = if watched || !video { 0.0 }
            else { ids::ticks_to_secs(update.playback_position_ticks.unwrap_or(0)) };
        let duration = if video { ids::ticks_to_secs(item["RunTimeTicks"].as_i64().unwrap_or(0)) } else { 0.0 };
        for key in ids {
            if !watched && position == 0.0 {
                sqlx::query("DELETE FROM progress WHERE user_id = ? AND kind = ? AND item_id = ?")
                    .bind(u.id).bind(kind).bind(key).execute(&mut *tx).await?;
            } else {
                sqlx::query("INSERT INTO progress (user_id, kind, item_id, position, duration, watched, updated) VALUES (?,?,?,?,?,?,?)
                    ON CONFLICT DO UPDATE SET position = excluded.position, duration = excluded.duration, watched = excluded.watched, updated = excluded.updated")
                    .bind(u.id).bind(kind).bind(key).bind(position).bind(duration).bind(watched).bind(now()).execute(&mut *tx).await?;
            }
        }
    }
    if update.likes.is_some() || clear_rating {
        let (Id::Movie(tid) | Id::Series(tid)) = id else { return Err(E::not_found()); };
        if let Some(up) = update.likes {
            sqlx::query("INSERT INTO thumbs VALUES (?,?,?,?) ON CONFLICT DO UPDATE SET up = excluded.up, at = excluded.at")
                .bind(u.id).bind(tid).bind(up).bind(now()).execute(&mut *tx).await?;
        } else {
            sqlx::query("DELETE FROM thumbs WHERE user_id = ? AND title_id = ?").bind(u.id).bind(tid).execute(&mut *tx).await?;
        }
    }
    if let Some(fav) = update.is_favorite {
        match id {
            Id::Movie(tid) | Id::Series(tid) => {
                if fav { sqlx::query("INSERT OR IGNORE INTO mylist VALUES (?,?,?)").bind(u.id).bind(tid).bind(now()).execute(&mut *tx).await?; }
                else { sqlx::query("DELETE FROM mylist WHERE user_id = ? AND title_id = ?").bind(u.id).bind(tid).execute(&mut *tx).await?; }
            }
            Id::Artist(key) | Id::Album(key) | Id::Track(key) => {
                let kind = match id { Id::Artist(_) => "artist", Id::Album(_) => "album", _ => "track" };
                if fav { sqlx::query("INSERT OR IGNORE INTO hearts VALUES (?,?,?,?)").bind(u.id).bind(kind).bind(key).bind(now()).execute(&mut *tx).await?; }
                else { sqlx::query("DELETE FROM hearts WHERE user_id = ? AND kind = ? AND item_id = ?").bind(u.id).bind(kind).bind(key).execute(&mut *tx).await?; }
            }
            Id::Channel(cid) => {
                if fav { sqlx::query("INSERT OR IGNORE INTO favorites VALUES (?,?,?)").bind(u.id).bind(cid).bind(now()).execute(&mut *tx).await?; }
                else { sqlx::query("DELETE FROM favorites WHERE user_id = ? AND channel_id = ?").bind(u.id).bind(cid).execute(&mut *tx).await?; }
            }
            _ => return Err(E::not_found()),
        }
    }
    tx.commit().await?;
    read_data(app, u, raw).await
}

pub async fn create_playlist(State(app): S, u: JfUser, RawQuery(raw): RawQuery, body: Option<Json<Value>>) -> R<Json<Value>> {
    let p = Params::parse(raw.as_deref());
    let b = body.map(|j| j.0).unwrap_or(json!({}));
    let name = b["Name"].as_str().or_else(|| p.get("name")).unwrap_or("Playlist").trim().chars().take(80).collect::<String>();
    if name.is_empty() { return Err(E::bad("Playlist name is required.")); }
    let media_type = b["MediaType"].as_str().or_else(|| p.get("mediatype")).unwrap_or("Video");
    let music = media_type.eq_ignore_ascii_case("audio");
    let have: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM playlists WHERE user_id = ?").bind(u.user.id).fetch_one(&app.db).await?;
    if have >= 200 { return Err(E::bad("That is a lot of playlists. Remove one first.")); }
    let pid = sqlx::query("INSERT INTO playlists (user_id, name, shared, created, updated, music) VALUES (?1,?2,0,?3,?3,?4)")
        .bind(u.user.id).bind(name).bind(now()).bind(music).execute(&app.db).await?.last_insert_rowid();
    let ids: Vec<String> = b["Ids"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_else(|| p.list("ids"));
    add_to_playlist(&app, &u.user, pid, &ids).await?;
    Ok(Json(json!({ "Id": Id::Playlist(pid).encode() })))
}

pub async fn playlist_add_items(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery) -> R<StatusCode> {
    let Some(Id::Playlist(pid)) = Id::decode(&id) else { return Err(E::not_found()); };
    let owner: Option<i64> = sqlx::query_scalar("SELECT user_id FROM playlists WHERE id = ?").bind(pid).fetch_optional(&app.db).await?;
    if owner != Some(u.user.id) { return Err(E::denied("Only the playlist owner can edit it.")); }
    let ids = Params::parse(raw.as_deref()).list("ids");
    add_to_playlist(&app, &u.user, pid, &ids).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn playlist_remove_items(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery) -> R<StatusCode> {
    let Some(Id::Playlist(pid)) = Id::decode(&id) else { return Err(E::not_found()); };
    let owner: Option<i64> = sqlx::query_scalar("SELECT user_id FROM playlists WHERE id = ?").bind(pid).fetch_optional(&app.db).await?;
    if owner != Some(u.user.id) { return Err(E::denied("Only the playlist owner can edit it.")); }
    for entry in Params::parse(raw.as_deref()).list("entryids") {
        if let Ok(eid) = entry.parse::<i64>() {
            sqlx::query("DELETE FROM playlist_items WHERE playlist_id = ? AND id = ?").bind(pid).bind(eid).execute(&app.db).await?;
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn add_to_playlist(app: &App, u: &User, pid: i64, ids: &[String]) -> R<()> {
    let (music, mut have): (bool, i64) = sqlx::query_as("SELECT music, (SELECT COUNT(*) FROM playlist_items WHERE playlist_id = p.id) FROM playlists p WHERE id = ?").bind(pid).fetch_one(&app.db).await?;
    let mut ord: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(ord), 0) FROM playlist_items WHERE playlist_id = ?").bind(pid).fetch_one(&app.db).await?;
    for raw in ids {
        let pair = match Id::decode(raw) {
            Some(Id::Movie(id)) => ("movie", id),
            Some(Id::Episode(id)) => ("episode", id),
            Some(Id::Track(id)) => ("track", id),
            _ => continue,
        };
        // Only what they can open themselves, and songs only among songs.
        let ok = match pair { ("track", id) => music && fetch_track_row(app, u, id).await?.is_some(), ("movie", id) => !music && crate::catalog::seen(app, u, "t.kind = 'movie' AND t.id", id).await.is_ok(), (_, id) => !music && crate::catalog::seen(app, u, "t.id = (SELECT title_id FROM episodes WHERE id = ?1) AND ?1", id).await.is_ok() };
        if !ok || have >= if music { 5000 } else { 2000 } { continue; }
        ord += 1; have += 1;
        sqlx::query("INSERT OR IGNORE INTO playlist_items (playlist_id, ord, kind, item_id) VALUES (?,?,?,?)")
            .bind(pid).bind(ord).bind(pair.0).bind(pair.1).execute(&app.db).await?;
    }
    sqlx::query("UPDATE playlists SET updated = ? WHERE id = ?").bind(now()).bind(pid).execute(&app.db).await?;
    Ok(())
}
