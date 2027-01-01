use std::{net::IpAddr, path::PathBuf, sync::{Arc, RwLock}, time::{SystemTime, UNIX_EPOCH}};

use axum::{Json, http::StatusCode, response::{IntoResponse, Response}};
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

pub type Db = SqlitePool;
pub type R<T> = Result<T, E>;
pub type S = axum::extract::State<Arc<App>>;

/// An error the client can show to a person.
#[derive(Debug)]
pub struct E(pub StatusCode, pub String);
impl E {
    pub fn bad(m: impl Into<String>) -> Self { E(StatusCode::BAD_REQUEST, m.into()) }
    pub fn not_found() -> Self { E(StatusCode::NOT_FOUND, "That is not here any more.".into()) }
    pub fn denied(m: impl Into<String>) -> Self { E(StatusCode::FORBIDDEN, m.into()) }
}
impl IntoResponse for E {
    fn into_response(self) -> Response { (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response() }
}
impl<T: Into<anyhow::Error>> From<T> for E {
    fn from(e: T) -> Self {
        let e = e.into();
        tracing::error!("{e:#}");
        E(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on the server. Its log has the details.".into())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub id: String,
    pub name: String,
    pub language: String,
    pub tmdb_key: String,
    /// Remote access is off until an admin turns it on.
    pub remote: bool,
    pub upnp: bool,
    /// Domain name for the certificate. Empty means "use the public IP address".
    pub host: String,
    pub duckdns_token: String,
    pub external_port: u16,
    /// Set when a reverse proxy or tunnel is already in place.
    pub public_url: String,
    pub remote_kbps: u32,
    pub hardware: String,
    pub record_dir: String,
    pub pad_before: i64,
    pub pad_after: i64,
    /// Minutes of live TV kept for rewinding.
    pub timeshift: i64,
    /// Everyone at home may use their phone as the remote for every TV, not only for their own.
    pub share_tvs: bool,
    /// Offers the names of the people here when signing in at home.
    pub show_names: bool,
    /// Limits for the whole server. 0 is none.
    pub max_streams: i64,
    pub max_converts: i64,
    /// Days a finished recording is kept. 0 is forever.
    pub keep_days: i64,
    /// The libraries recordings go to unless someone picks another. 0 is the recordings folder.
    pub record_shows: i64,
    pub record_movies: i64,
    /// Look for commercials in new recordings.
    pub find_ads: bool,
    /// Look for intros and credits in the libraries.
    pub find_marks: bool,
    /// Make pictures for scrubbing.
    pub previews: bool,
    pub guide_hours: i64,
    /// Scores and logos of teams, from a public scoreboard.
    pub scores: bool,
    pub radarr: crate::arr::Arr,
    pub sonarr: crate::arr::Arr,
    pub lidarr: crate::arr::Arr,
    /// How much one person may ask for in a week. 0 is any number.
    pub request_limit: i64,
    /// Subtitles from OpenSubtitles.com: a key, and an account for more than a few a day.
    pub subs_key: String,
    pub subs_user: String,
    pub subs_password: String,
    /// Where messages go: Discord, ntfy, other web hooks.
    pub alerts: Vec<crate::alerts::Alert>,
    /// Optional Jellyfin-compatible API bridge for third-party Jellyfin clients.
    pub jellyfin: bool,
    /// Dedicated HTTP port for Jellyfin clients (0 disables the separate port and serves only at /jellyfin).
    pub jellyfin_port: u16,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            id: random_id(12), name: "Mako".into(), language: "en-US".into(), tmdb_key: String::new(), remote: false, upnp: true, host: String::new(),
            duckdns_token: String::new(), external_port: 443, public_url: String::new(), remote_kbps: 8000, hardware: "auto".into(),
            record_dir: String::new(), pad_before: 60, pad_after: 180, timeshift: 90, share_tvs: false, show_names: true, max_streams: 0, max_converts: 0, keep_days: 0, record_shows: 0, record_movies: 0, find_ads: false, find_marks: true, previews: true, guide_hours: 12, scores: true, radarr: Default::default(), sonarr: Default::default(), lidarr: Default::default(), request_limit: 0, subs_key: String::new(), subs_user: String::new(), subs_password: String::new(), alerts: vec![], jellyfin: false, jellyfin_port: 8096,
        }
    }
}

pub struct Config { pub data: PathBuf, pub port: u16, pub tls_port: u16, pub ffmpeg: String, pub ffprobe: String, /// Finds commercials. Empty when it is not installed
    pub comskip: String }

pub struct App {
    pub db: Db,
    pub cfg: Config,
    pub http: reqwest::Client,
    settings: RwLock<Settings>,
    /// Held while settings are read, changed and written, so that two changes at once do not undo each other.
    pub saving: tokio::sync::Mutex<()>,
    pub auth: crate::auth::Guards,
    pub backups: crate::backups::Backups,
    pub tasks: crate::library::Tasks,
    pub plays: crate::stream::Plays,
    pub remote: crate::remote::Remote,
    pub live: crate::live::Live,
    pub tuners: crate::tuner::Tuners,
    pub controls: crate::control::Controls,
    pub health: crate::insight::Health,
    pub arr: crate::arr::Watch,
    pub marks: crate::marks::Marks,
    pub ads: crate::ads::Ads,
    pub previews: crate::previews::Previews,
    pub picks: crate::picks::Picks,
    pub finds: crate::discover::Finds,
    pub signals: crate::signal::Signals,
    pub games: crate::games::Games,
    pub subtitles: crate::subtitles::Subtitles,
    pub downloads: crate::downloads::Downloads,
    pub listens: crate::listen::Listens,
    pub jellyfin: crate::jellyfin::Bridge,
    pub started: i64,
    /// Rings when the owner asks for a restart.
    pub again: tokio::sync::Notify,
}

/// Mako's own TMDB key, so nobody who runs a server has to get one. Empty until the project has a key.
const TMDB_KEY: &str = "";

impl App {
    /// The owner's key if there is one, else the one Mako came with.
    pub fn tmdb_key(&self) -> String {
        let own = self.settings().tmdb_key; if !own.is_empty() { return own; }
        std::env::var("MAKO_TMDB_KEY").ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).unwrap_or_else(|| TMDB_KEY.into())
    }
    pub async fn new(cfg: Config) -> anyhow::Result<Arc<App>> {
        for d in ["images/passing", "gpu", "cache", "subs/found", "tls", "recordings"] { std::fs::create_dir_all(cfg.data.join(d))?; }
        // Leftovers from a previous run are useless: every stream is per-process.
        let _ = std::fs::remove_dir_all(cfg.data.join("cache"));
        std::fs::create_dir_all(cfg.data.join("cache"))?;
        crate::stream::tables(&cfg.data.join("cache"))?;
        // Password hashes and keys are in it. One that is there already stays as the owner has it.
        #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; let _ = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(cfg.data.join("mako.db")); }
        let opts = sqlx::sqlite::SqliteConnectOptions::new().filename(cfg.data.join("mako.db")).create_if_missing(true)
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal).synchronous(sqlx::sqlite::SqliteSynchronous::Normal)
            .busy_timeout(std::time::Duration::from_secs(20)).foreign_keys(true).pragma("cache_size", "-8000");
        let db = sqlx::sqlite::SqlitePoolOptions::new().max_connections(12).connect_with(opts).await?;
        let unsaved = crate::backups::before_update(&db, &cfg.data).await;
        sqlx::raw_sql(include_str!("schema.sql")).execute(&db).await?;
        for (table, column, kind) in [
            ("sources", "streams", "INTEGER NOT NULL DEFAULT 0"), ("channels", "spares", "TEXT"), ("sources", "streams_set", "INTEGER"), ("libraries", "ads", "INTEGER NOT NULL DEFAULT 0"), ("playlists", "music", "INTEGER NOT NULL DEFAULT 0"),
            ("users", "remote", "INTEGER NOT NULL DEFAULT 1"), ("users", "record", "INTEGER NOT NULL DEFAULT 1"), ("users", "streams", "INTEGER NOT NULL DEFAULT 0"), ("users", "paused", "INTEGER NOT NULL DEFAULT 0"),
            ("invites", "remote", "INTEGER NOT NULL DEFAULT 1"), ("invites", "record", "INTEGER NOT NULL DEFAULT 1"), ("invites", "streams", "INTEGER NOT NULL DEFAULT 0"),
            ("users", "request", "INTEGER NOT NULL DEFAULT 1"), ("users", "look", "TEXT"), ("users", "apart", "INTEGER NOT NULL DEFAULT 0"), ("users", "face", "TEXT NOT NULL DEFAULT ''"), ("invites", "request", "INTEGER NOT NULL DEFAULT 1"),
            // How well it played. Empty where the app did not say.
            ("watches", "stalls", "INTEGER"), ("watches", "stalled", "REAL"), ("watches", "errors", "INTEGER"), ("watches", "startup", "REAL"), ("watches", "dropped", "INTEGER"), ("watches", "frames", "INTEGER"), ("watches", "facts", "TEXT"), ("watches", "events", "TEXT"),
            ("programmes", "season", "INTEGER"), ("programmes", "episode", "INTEGER"), ("programmes", "fresh", "INTEGER"), ("programmes", "movie", "INTEGER NOT NULL DEFAULT 0"), ("programmes", "date", "TEXT NOT NULL DEFAULT ''"), ("programmes", "pid", "TEXT NOT NULL DEFAULT ''"), ("programmes", "tag", "INTEGER NOT NULL DEFAULT 0"),
            ("recordings", "season", "INTEGER"), ("recordings", "episode", "INTEGER"), ("recordings", "fresh", "INTEGER"), ("recordings", "movie", "INTEGER NOT NULL DEFAULT 0"), ("recordings", "date", "TEXT NOT NULL DEFAULT ''"), ("recordings", "pid", "TEXT NOT NULL DEFAULT ''"),
            // Music is known by what MusicBrainz calls it. `placed` is when Lidarr was told.
            ("requests", "mbid", "TEXT"), ("requests", "artist", "TEXT NOT NULL DEFAULT ''"), ("requests", "albums", "TEXT"), ("requests", "placed", "INTEGER NOT NULL DEFAULT 0"),
            ("titles", "set_key", "TEXT"), ("titles", "pick", "TEXT"), ("titles", "edits", "TEXT"), ("users", "download", "INTEGER NOT NULL DEFAULT 1"), ("invites", "download", "INTEGER NOT NULL DEFAULT 1"), ("recordings", "library_id", "INTEGER"), ("recordings", "early", "INTEGER"), ("recordings", "late", "INTEGER"), ("recordings", "ads", "INTEGER"), ("recordings", "size", "INTEGER"), ("recordings", "clash", "TEXT"),
        ] {
            let there: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info(?) WHERE name = ?").bind(table).bind(column).fetch_one(&db).await?;
            if there == 0 { sqlx::raw_sql(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}")).execute(&db).await?; }
            // The guide on disk lacks what this column is for, so it is fetched again right away.
            if there == 0 && table == "programmes" && matches!(column, "pid" | "tag") { sqlx::query("UPDATE sources SET refreshed = NULL WHERE kind = 'guide'").execute(&db).await?; }
        }
        rebuild_rules(&db).await?;
        // What was matched by hand before the choice itself was kept, and what is left of titles that went before the triggers were there.
        sqlx::raw_sql("CREATE INDEX IF NOT EXISTS titles_set ON titles(set_key); CREATE INDEX IF NOT EXISTS titles_added ON titles(kind, added); CREATE INDEX IF NOT EXISTS titles_year ON titles(kind, year); CREATE INDEX IF NOT EXISTS files_stamp ON files(size, mtime);
            UPDATE titles SET pick = provider || ':' || provider_id WHERE state = 'fixed' AND pick IS NULL AND provider IS NOT NULL AND provider_id IS NOT NULL;
            DELETE FROM progress WHERE (kind = 'movie' AND item_id NOT IN (SELECT id FROM titles)) OR (kind = 'episode' AND item_id NOT IN (SELECT id FROM episodes))").execute(&db).await?;
        // Episodes known by their date were once stored with the time of day and the name of the show.
        for (id, name, season, number, show) in sqlx::query_as::<_, (i64, String, i64, i64, String)>("SELECT e.id, e.name, e.season, e.number, t.title FROM episodes e JOIN titles t ON t.id = e.title_id WHERE e.season >= 1900 AND e.aired IS NULL").fetch_all(&db).await? {
            sqlx::query("UPDATE episodes SET name = ?, aired = ? WHERE id = ?").bind(crate::parse::own_name(&name, &show, season)).bind(crate::parse::day_of(season, number).map(|d| d.to_string())).bind(id).execute(&db).await?;
        }
        let saved: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'settings'").fetch_optional(&db).await?;
        let settings: Settings = match saved.as_deref().map(serde_json::from_str) {
            Some(Ok(s)) => s, None => Settings::default(),
            // Nothing is thrown away over one field this version does not understand: what can be read stays, and the rest is kept as it was.
            Some(Err(e)) => { let was = saved.unwrap_or_default(); tracing::error!("some settings could not be read ({e}). They are kept in the database as settings.unread."); sqlx::query("INSERT INTO settings VALUES ('settings.unread', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value").bind(&was).execute(&db).await?; salvage(&was) }
        };
        let http = reqwest::Client::builder().user_agent("Mako/0.1").connect_timeout(std::time::Duration::from_secs(15)).build()?;
        let plays = crate::stream::Plays::default();
        crate::jellyfin::prepare(&db).await?;
        crate::backups::updated(&db).await?;
        let app = Arc::new(App { db, cfg, http, settings: RwLock::new(settings.clone()), saving: Default::default(), auth: Default::default(), backups: crate::backups::state(unsaved), tasks: Default::default(), plays, remote: Default::default(), live: Default::default(), tuners: Default::default(), controls: Default::default(), health: Default::default(), arr: Default::default(), marks: Default::default(), ads: Default::default(), previews: Default::default(), picks: Default::default(), finds: Default::default(), signals: Default::default(), games: Default::default(), subtitles: Default::default(), downloads: Default::default(), listens: Default::default(), jellyfin: Default::default(), started: now(), again: Default::default() });
        app.save_settings(settings).await?;
        Ok(app)
    }
    pub fn settings(&self) -> Settings { self.settings.read().unwrap().clone() }
    pub async fn save_settings(&self, s: Settings) -> anyhow::Result<()> {
        sqlx::query("INSERT INTO settings VALUES ('settings', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value").bind(serde_json::to_string(&s)?).execute(&self.db).await?;
        *self.settings.write().unwrap() = s;
        Ok(())
    }
    pub fn record_dir(&self) -> PathBuf {
        let d = self.settings().record_dir;
        if d.is_empty() { self.cfg.data.join("recordings") } else { PathBuf::from(d) }
    }
}

/// Before 25 December 2026 a rule was one show on one channel, which the table itself enforced. SQLite cannot drop that, so the table is made anew.
async fn rebuild_rules(db: &Db) -> anyhow::Result<()> {
    let there: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info('rules') WHERE name = 'anywhere'").fetch_one(db).await?;
    if there > 0 { return Ok(()); }
    let schema = include_str!("schema.sql"); let from = schema.find("CREATE TABLE IF NOT EXISTS rules (").expect("the rules table"); let to = from + schema[from..].find(";\nCREATE TABLE").expect("its end");
    let made = schema[from..to].replacen("IF NOT EXISTS rules", "rules_new", 1);
    // Recordings point at rules; without this the old table would take their links with it.
    let mut c = db.acquire().await?;
    sqlx::raw_sql(&format!("PRAGMA foreign_keys = OFF; BEGIN; {made}; INSERT INTO rules_new (id, user_id, channel_id, title, ord) SELECT id, user_id, channel_id, title, id FROM rules; DROP TABLE rules; ALTER TABLE rules_new RENAME TO rules; COMMIT; PRAGMA foreign_keys = ON;")).execute(&mut *c).await?;
    Ok(())
}

/// Every setting that still means something, and the usual value for the others.
fn salvage(was: &str) -> Settings {
    let mut good = serde_json::to_value(Settings::default()).unwrap_or_default();
    if let Ok(serde_json::Value::Object(old)) = serde_json::from_str(was) { for (k, v) in old {
        let mut next = good.clone(); next[&k] = v;
        if serde_json::from_value::<Settings>(next.clone()).is_ok() { good = next; }
    } }
    serde_json::from_value(good).unwrap_or_default()
}

pub fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64 }

/// Letters and digits only, from the operating system's random source.
pub fn random_id(len: usize) -> String {
    const A: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut r = rand::rng();
    (0..len).map(|_| A[r.random_range(0..A.len())] as char).collect()
}
pub fn sha(s: impl AsRef<[u8]>) -> String { Sha256::digest(s).iter().map(|b| format!("{b:02x}")).collect() }

/// True for devices on the home network. IPv6 neighbours with global addresses count as remote, which only costs convenience.
pub fn is_private(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v) => v.is_loopback() || v.is_private() || v.is_link_local(),
        IpAddr::V6(v) => v.is_loopback() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn one_odd_setting_does_not_cost_the_others() {
        let s = salvage(r#"{ "id": "abc", "name": "Home", "timeshift": "long", "remote_kbps": 5000, "from_the_future": [1] }"#);
        assert_eq!((s.id.as_str(), s.name.as_str(), s.timeshift, s.remote_kbps), ("abc", "Home", 90, 5000));
        assert_eq!(salvage("not json").timeshift, 90);
    }
}
