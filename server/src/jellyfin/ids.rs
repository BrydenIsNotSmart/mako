//! Deterministic 32-char lowercase hex GUIDs for Jellyfin entities, plus tick & date helpers.
use crate::app::{App, sha};

/// Jellyfin represents durations and positions in .NET ticks (100 nanoseconds = 1e-7 s).
pub const TICKS_PER_SEC: i64 = 10_000_000;

pub fn secs_to_ticks(s: f64) -> i64 { (s.max(0.0) * TICKS_PER_SEC as f64).round() as i64 }
pub fn ticks_to_secs(t: i64) -> f64 { (t.max(0) as f64) / TICKS_PER_SEC as f64 }

pub fn server_id(app: &App) -> String { sha(&app.settings().id)[..32].to_string() }

/// Format a Unix timestamp (seconds) as ISO-8601 UTC (`2026-12-30T00:00:00.0000000Z`).
pub fn iso_time(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .unwrap_or_default()
        .format("%Y-%m-%dT%H:%M:%S.0000000Z")
        .to_string()
}

/// Format a year or `YYYY-MM-DD` string as ISO-8601 UTC for Jellyfin's `PremiereDate`.
pub fn premiere_date(aired: Option<&str>, year: Option<i64>) -> Option<String> {
    if let Some(d) = aired.filter(|s| s.len() >= 10) {
        return Some(format!("{}T00:00:00.0000000Z", &d[..10]));
    }
    year.filter(|y| *y > 1800).map(|y| format!("{y:04}-01-01T00:00:00.0000000Z"))
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Id {
    User(i64),
    Library(i64),
    Movie(i64),
    Series(i64),
    Season(i64, i32),
    Episode(i64),
    Artist(i64),
    Album(i64),
    Track(i64),
    BoxSet(i64),
    Playlist(i64),
    Recording(i64),
    /// Virtual folders: 1 = BoxSets (Collections), 2 = Playlists, 3 = Live TV, 4 = Music
    Virtual(i64),
    /// Live TV channel (hex hash or raw channel id mapped via hash).
    Channel(String),
    /// The same guide can be mapped to multiple channels.
    Program(String, i64),
}

const MAGIC: &str = "6d616b6f"; // "mako" in hex

fn pack_i64(tag: u8, n: i64) -> String {
    format!("{MAGIC}{tag:02x}000000{:016x}", n as u64)
}

impl Id {
    pub fn encode(&self) -> String {
        match self {
            Id::User(n) => pack_i64(0x01, *n),
            Id::Library(n) => pack_i64(0x02, *n),
            Id::Movie(n) => pack_i64(0x03, *n),
            Id::Series(n) => pack_i64(0x04, *n),
            Id::Season(t, s) => format!("{MAGIC}0500{:012x}{:08x}", (*t as u64) & 0xffff_ffff_ffff, *s as u32),
            Id::Episode(n) => pack_i64(0x06, *n),
            Id::Artist(n) => pack_i64(0x07, *n),
            Id::Album(n) => pack_i64(0x08, *n),
            Id::Track(n) => pack_i64(0x09, *n),
            Id::BoxSet(n) => pack_i64(0x0a, *n),
            Id::Playlist(n) => pack_i64(0x0b, *n),
            Id::Recording(n) => pack_i64(0x0d, *n),
            Id::Virtual(n) => pack_i64(0x0e, *n),
            Id::Program(ch, id) => format!("{MAGIC}0f{ch}{id:010x}"),
            Id::Channel(ch) => {
                // Mako channel IDs are 12-char lowercase hex (from sha), so embed directly!
                let clean: String = ch.chars().filter(|c| c.is_ascii_hexdigit()).take(22).collect();
                format!("{MAGIC}0c{:0<22}", clean.to_lowercase())
            }
        }
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let s: String = raw.trim().chars().filter(|c| *c != '-').map(|c| c.to_ascii_lowercase()).collect();
        if s.len() != 32 || !s.starts_with(MAGIC) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let tag = u8::from_str_radix(&s[8..10], 16).ok()?;
        let val = || u64::from_str_radix(&s[16..32], 16).ok().map(|v| v as i64);
        match tag {
            0x01 => Some(Id::User(val()?)),
            0x02 => Some(Id::Library(val()?)),
            0x03 => Some(Id::Movie(val()?)),
            0x04 => Some(Id::Series(val()?)),
            0x05 => {
                let t = u64::from_str_radix(&s[12..24], 16).ok()? as i64;
                let sn = u32::from_str_radix(&s[24..32], 16).ok()? as i32;
                Some(Id::Season(t, sn))
            }
            0x06 => Some(Id::Episode(val()?)),
            0x07 => Some(Id::Artist(val()?)),
            0x08 => Some(Id::Album(val()?)),
            0x09 => Some(Id::Track(val()?)),
            0x0a => Some(Id::BoxSet(val()?)),
            0x0b => Some(Id::Playlist(val()?)),
            0x0c => Some(Id::Channel(s[10..22].to_string())),
            0x0f => Some(Id::Program(s[10..22].to_owned(), i64::from_str_radix(&s[22..], 16).ok()?)),
            0x0d => Some(Id::Recording(val()?)),
            0x0e => Some(Id::Virtual(val()?)),
            _ => None,
        }
    }
}

/// Deterministic 32-char hex GUID for a named entity (genre, person, image tag, etc.).
pub fn named_guid(ns: &str, name: &str) -> String {
    sha(format!("mako:{ns}:{}", name.to_lowercase()))[..32].to_string()
}

/// Something only this server knows, so that a tag cannot be worked out from the number of an item.
static SALT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
pub fn salt(s: String) { let _ = SALT.set(s); }
/// Short cache-busting tag for an image reference. It also opens the picture for players that fetch it without a sign-in.
pub fn image_tag(src: &str) -> String {
    sha(format!("{}|{src}", SALT.get().map_or("", |s| s)))[..32].to_string()
}
