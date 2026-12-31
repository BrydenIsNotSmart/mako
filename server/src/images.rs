//! Artwork: fetched or grabbed once, kept on disk, resized on request.
use std::{path::{Path, PathBuf}, sync::LazyLock};

use axum::{extract::{Query, State}, http::header, response::{IntoResponse, Response}};
use image::{DynamicImage, GenericImageView, ImageFormat, ImageReader, imageops::FilterType};
use serde::Deserialize;
use tokio::sync::Semaphore;

use crate::{app::{App, E, R, S, sha}, auth::User};

static WORK: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(6));
static FRAMES: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(2));
const HOSTS: &[&str] = &["https://image.tmdb.org/", "https://static.tvmaze.com/", "https://artworks.thetvdb.com/", "https://i.ytimg.com/vi/", "https://cdn-images.dzcdn.net/", "https://e-cdns-images.dzcdn.net/", "https://coverartarchive.org/", "https://images.lidarr.audio/", "https://imagecache.lidarr.audio/", "https://assets.fanart.tv/", "https://a.espncdn.com/i/teamlogos/", "https://a.espncdn.com/combiner/i?img=/guid/"];
const WIDTHS: &[u32] = &[96, 200, 400, 780, 1280, 1920];
/// Waits for its turn, so many pictures at once do not take all the memory. Photos from a camera are large, so only two of those go at a time.
pub async fn busy() -> R<tokio::sync::SemaphorePermit<'static>> { Ok(WORK.acquire_many(3).await?) }
const MAX_BYTES: usize = 25_000_000;

/// Added to the address of artwork for things that are not on this server. It is only kept for a while.
pub const PASSING: &str = "#d";
/// An address with something after a question mark is one of any number for the same picture, so those do not stay either.
fn slot(app: &App, src: &str) -> PathBuf { let d = app.cfg.data.join("images"); if src.ends_with(PASSING) || src.starts_with("http") && src.contains('?') { d.join("passing") } else { d }.join(&sha(src)[..32]) }
/// Once a day, artwork of things people only looked at goes, and so do sign-ins that nobody uses.
pub async fn forget_passing(app: std::sync::Arc<App>) {
    loop {
        let d = app.cfg.data.join("images/passing");
        let _ = tokio::task::spawn_blocking(move || for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if f.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|a| a.as_secs() > 21 * 86400) { let _ = std::fs::remove_file(f.path()); }
        }).await;
        let _ = crate::auth::forget_unused(&app).await;
        tokio::time::sleep(std::time::Duration::from_secs(86400)).await;
    }
}

pub async fn download(app: &App, url: &str) -> anyhow::Result<Vec<u8>> {
    let mut r = app.http.get(url).timeout(std::time::Duration::from_secs(30)).send().await?.error_for_status()?;
    let mut out = Vec::new();
    while let Some(c) = r.chunk().await? { if out.len() + c.len() > MAX_BYTES { anyhow::bail!("image is too large"); } out.extend_from_slice(&c); }
    Ok(out)
}
async fn write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let tmp = path.with_extension(crate::app::random_id(6));
    tokio::fs::write(&tmp, bytes).await?;
    tokio::fs::rename(&tmp, path).await?;
    Ok(())
}
/// Copies local artwork in and returns its reference. The reference changes when the file does.
pub async fn keep(app: &App, path: &Path) -> Option<String> {
    let m = tokio::fs::metadata(path).await.ok()?;
    let src = format!("art:{}", &sha(format!("{}|{:?}|{}", path.display(), m.modified().ok()?, m.len()))[..32]);
    let to = slot(app, &src);
    if !to.exists() { let b = tokio::fs::read(path).await.ok()?; write(&to, &b).await.ok()?; }
    Some(src)
}
/// Keeps a picture that was inside another file. Whatever cannot be read as one is left out.
pub async fn keep_bytes(app: &App, b: Vec<u8>) -> Option<String> {
    if b.len() < 100 || b.len() > MAX_BYTES { return None; }
    let src = format!("art:{}", &sha(&b)[..32]); let to = slot(app, &src);
    if !to.exists() { image::guess_format(&b).ok()?; write(&to, &b).await.ok()?; }
    Some(src)
}

/// Whether a reference is one Mako can show: from a place it knows, or a picture it keeps.
pub fn known(src: &str) -> bool { HOSTS.iter().any(|h| src.starts_with(h)) || src.strip_prefix("art:").is_some_and(|k| k.len() == 32 && k.bytes().all(|b| b.is_ascii_hexdigit())) }
/// Keeps a picture somebody sent as a data address. It is written anew, so nothing else that was in the file stays.
pub async fn take_in(app: &App, data: &str) -> R<String> {
    use base64::Engine;
    let no = || E::bad("That picture cannot be read. Use a JPEG, PNG or WebP file.");
    let b = base64::prelude::BASE64_STANDARD.decode(data.split_once(',').map(|x| x.1).unwrap_or(data)).map_err(|_| no())?; if b.len() > MAX_BYTES { return Err(E::bad("That picture is too large. 25 MB is the most.")); }
    let _p = WORK.acquire().await?;
    let out = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
        let mut r = ImageReader::new(std::io::Cursor::new(b)).with_guessed_format()?; let mut l = image::Limits::default(); l.max_image_width = Some(12000); l.max_image_height = Some(12000); r.limits(l);
        let img = r.decode()?; Ok(encode(&if img.width() > 1920 { img.resize(1920, u32::MAX, FilterType::Triangle) } else { img })?.0)
    }).await?.map_err(|_| no())?;
    let src = format!("art:{}", &sha(&out)[..32]); write(&slot(app, &src), &out).await?; Ok(src)
}

/// Where a picture is kept. A still goes by what its file is, because a number can come to stand for another file.
/// With someone's name on it, only what they may open is found.
async fn still(app: &App, src: &str, u: Option<&User>) -> R<PathBuf> {
    if let Some(id) = src.strip_prefix("frame:").and_then(|i| i.parse::<i64>().ok()) {
        let (size, mtime): (i64, i64) = sqlx::query_as(&format!("SELECT f.size, f.mtime FROM files f JOIN titles t ON t.id = f.title_id WHERE f.id = ? AND {}", u.map_or("1".into(), User::sees))).bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
        return Ok(slot(app, &format!("{src}:{size}:{mtime}")));
    }
    if let Some(id) = src.strip_prefix("rec:").and_then(|i| i.split('.').next()?.parse::<i64>().ok()) {
        let library: Option<i64> = sqlx::query_scalar("SELECT library_id FROM recordings WHERE id = ?").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
        if let Some(u) = u { u.live()?; if !u.may_open(library.unwrap_or(0)) { return Err(E::not_found()); } }
    }
    if src.starts_with("guide:") { let icon = in_guide(app, src).await?; if let Some(u) = u { u.live()?; } return Ok(slot(app, &format!("{icon}{PASSING}"))); }
    Ok(slot(app, src))
}
/// The picture of a programme, for a page that shows what is on. Numbers in the guide are used again, so the reference also says which picture it was.
pub fn guide_ref(id: i64, icon: &str) -> Option<String> { icon.starts_with("http").then(|| format!("guide:{id}.{}", &sha(icon)[..8])) }
async fn in_guide(app: &App, src: &str) -> R<String> {
    let id = src.strip_prefix("guide:").and_then(|x| x.split('.').next()?.parse::<i64>().ok()).ok_or_else(E::not_found)?;
    let icon: String = sqlx::query_scalar("SELECT icon FROM programmes WHERE id = ?").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    if guide_ref(id, &icon).as_deref() == Some(src) { Ok(icon) } else { Err(E::not_found()) }
}
/// The original for a reference: `https://…` from a metadata provider, `art:` local artwork, `frame:` a still from a file, `rec:` a still from a recording.
async fn original(app: &App, src: &str) -> R<PathBuf> {
    let path = still(app, src, None).await?;
    if path.exists() { return Ok(path); }
    if HOSTS.iter().any(|h| src.starts_with(h)) {
        if crate::stream::disk(&app.cfg.data).is_some_and(|d| d.free < 1 << 30) { return Err(E(axum::http::StatusCode::INSUFFICIENT_STORAGE, "The server's disk is full.".into())); }
        let b = download(app, src).await.map_err(|_| E::not_found())?;
        write(&path, &b).await?;
        return Ok(path);
    }
    if src.starts_with("guide:") {
        // They come as large as 1920 by 2880, and nobody sees them bigger than a card.
        let b = download(app, &in_guide(app, src).await?).await.map_err(|_| E::not_found())?; let _p = WORK.acquire().await?;
        let small = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
            let mut r = ImageReader::new(std::io::Cursor::new(b)).with_guessed_format()?; let mut l = image::Limits::default(); l.max_image_width = Some(6000); l.max_image_height = Some(6000); r.limits(l);
            let img = r.decode()?; Ok(encode(&if img.width() > 780 { img.resize(780, u32::MAX, FilterType::Triangle) } else { img })?.0)
        }).await?.map_err(|_| E::not_found())?;
        write(&path, &small).await?; return Ok(path);
    }
    let (file, duration): (String, f64) = if let Some(id) = src.strip_prefix("frame:").and_then(|i| i.parse::<i64>().ok()) {
        sqlx::query_as("SELECT path, duration FROM files WHERE id = ?").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?
    } else if let Some(id) = src.strip_prefix("rec:").and_then(|i| i.split('.').next()?.parse::<i64>().ok()) {
        sqlx::query_as("SELECT path, duration FROM recordings WHERE id = ? AND path IS NOT NULL").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?
    } else { return Err(E::not_found()); };
    // One that gave nothing is left alone for a while: every look at the page would cost ffmpeg another try.
    static NOTHING: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>> = std::sync::LazyLock::new(Default::default);
    let blank = || NOTHING.lock().unwrap().get(src).is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(600));
    if blank() { return Err(E::not_found()); }
    let _p = FRAMES.acquire().await?;
    if path.exists() { return Ok(path); } if blank() { return Err(E::not_found()); }
    // A name of its own, because two may be at the same picture.
    let tmp = path.with_extension(format!("{}.jpg", crate::app::random_id(6)));
    // `thumbnail` picks the most typical of a few frames, which avoids fades and black. Only keyframes are read, and they are
    // shrunk first: whole 4K frames take gigabytes, and a server may have a hundred films to do.
    let ok = tokio::process::Command::new(&app.cfg.ffmpeg).args(["-v", "error", "-nostdin"]).args(crate::probe::quick(std::path::Path::new(&file)).await).args(["-threads", "2", "-skip_frame", "nokey", "-ss", &format!("{:.1}", duration * 0.22), "-i", &file, "-map", "0:V:0", "-vf", "scale=1280:-2,thumbnail=8", "-frames:v", "1", "-q:v", "4", "-y"]).arg(&tmp).kill_on_drop(true).status();
    let ok = tokio::time::timeout(std::time::Duration::from_secs(90), ok).await.is_ok_and(|s| s.is_ok_and(|s| s.success()));
    if !ok || !tmp.exists() {
        let _ = tokio::fs::remove_file(&tmp).await;
        let mut n = NOTHING.lock().unwrap(); if n.len() > 5000 { n.clear(); } n.insert(src.into(), std::time::Instant::now());
        return Err(E::not_found());
    }
    tokio::fs::rename(&tmp, &path).await?;
    Ok(path)
}

#[derive(Deserialize)]
pub struct Ask { s: String, #[serde(default)] w: Option<u32> }
pub async fn get(State(app): S, u: User, Query(q): Query<Ask>) -> R<Response> { render(&app, &q.s, q.w.unwrap_or(400), Some(&u)).await }
pub(crate) async fn render(app: &App, src: &str, want: u32, u: Option<&User>) -> R<Response> {
    let w = *WIDTHS.iter().find(|w| **w >= want).unwrap_or(&1920);
    let base = still(app, src, u).await?;
    let (jpg, png) = (base.with_extension(format!("{w}.jpg")), base.with_extension(format!("{w}.png")));
    for (p, t) in [(&jpg, "image/jpeg"), (&png, "image/png")] { if let Ok(b) = tokio::fs::read(p).await { return Ok(send(b, t)); } }
    let path = original(app, src).await?;
    let _p = WORK.acquire().await?;
    let (bytes, alpha) = tokio::task::spawn_blocking(move || -> anyhow::Result<(Vec<u8>, bool)> {
        let img = open(&path)?;
        let img = if img.width() > w { img.resize(w, u32::MAX, if w > 780 { FilterType::Triangle } else { FilterType::CatmullRom }) } else { img };
        encode(&img)
    }).await??;
    write(if alpha { &png } else { &jpg }, &bytes).await?;
    Ok(send(bytes, if alpha { "image/png" } else { "image/jpeg" }))
}
pub fn send(b: Vec<u8>, mime: &'static str) -> Response { ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "private, max-age=2592000, immutable")], b).into_response() }
fn open(p: &Path) -> anyhow::Result<DynamicImage> {
    let mut r = ImageReader::open(p)?.with_guessed_format()?;
    let mut l = image::Limits::default(); l.max_image_width = Some(12000); l.max_image_height = Some(12000); r.limits(l);
    Ok(r.decode()?)
}
fn encode(img: &DynamicImage) -> anyhow::Result<(Vec<u8>, bool)> {
    let alpha = img.color().has_alpha() && img.pixels().any(|p| p.2[3] < 250);
    let mut out = std::io::Cursor::new(Vec::new());
    if alpha { img.to_rgba8().write_to(&mut out, ImageFormat::Png)?; }
    else { image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 84).encode_image(&img.to_rgb8())?; }
    Ok((out.into_inner(), alpha))
}

/// How much of a logo can be seen on a colour, in hundredths of its whole square. A thin outline has about five, and a good logo more than fifteen. Nothing if it cannot be loaded.
pub async fn stands_out(app: &App, src: &str, back: [u8; 3]) -> Option<f32> {
    let path = original(app, src).await.ok()?; let _p = WORK.acquire().await.ok()?;
    tokio::task::spawn_blocking(move || Some(seen_on(&open(&path).ok()?, back))).await.ok()?
}
fn seen_on(img: &DynamicImage, back: [u8; 3]) -> f32 {
    let img = img.resize(100, 100, FilterType::Triangle).to_rgba8();
    let far = |p: &image::Rgba<u8>| [0.3, 0.59, 0.11].iter().enumerate().map(|(i, w)| (p[i] as f32 - back[i] as f32).powi(2) * w).sum::<f32>().sqrt() > 55.0;
    img.pixels().filter(|p| far(p)).map(|p| p[3] as f32 / 255.0).sum::<f32>() / 100.0
}

/// The hue (0-359, OKLab) a picture leans towards. Every client tints the page with it.
pub async fn hue(app: &App, src: &str) -> Option<i64> {
    let path = original(app, src).await.ok()?;
    tokio::task::spawn_blocking(move || leaning(&open(&path).ok()?)).await.ok()?
}
/// The same for a picture that is only looked at for its colour, from anywhere. It is not kept.
pub async fn passing_hue(app: &App, url: &str) -> Option<i64> {
    if !url.starts_with("http") { return None; }
    let b = tokio::time::timeout(std::time::Duration::from_secs(10), download(app, url)).await.ok()?.ok()?;
    let _p = WORK.acquire().await.ok()?;
    tokio::task::spawn_blocking(move || {
        let mut r = ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?;
        let mut l = image::Limits::default(); l.max_image_width = Some(6000); l.max_image_height = Some(6000); r.limits(l);
        leaning(&r.decode().ok()?)
    }).await.ok()?
}
fn leaning(img: &DynamicImage) -> Option<i64> {
    // Votes per 15 degree bucket, weighted by colourfulness, so one strong colour beats a grey average.
    let mut votes = [(0f32, 0f32, 0f32); 24];
    for p in img.thumbnail(64, 64).to_rgb8().pixels() {
        let (l, a, b) = oklab(p.0);
        let c = a.hypot(b);
        if l < 0.12 || c < 0.02 { continue; }
        let h = b.atan2(a).to_degrees().rem_euclid(360.0);
        let v = &mut votes[(h / 15.0) as usize % 24];
        v.0 += c; v.1 += a; v.2 += b;
    }
    let (i, total) = (0..24).map(|i| (i, votes[(i + 23) % 24].0 + votes[i].0 + votes[(i + 1) % 24].0)).max_by(|a, b| a.1.total_cmp(&b.1))?;
    if total < 1.0 { return None; }
    let (a, b) = [(i + 23) % 24, i, (i + 1) % 24].iter().fold((0.0, 0.0), |s, k| (s.0 + votes[*k].1, s.1 + votes[*k].2));
    Some(b.atan2(a).to_degrees().rem_euclid(360.0).round() as i64 % 360)
}
fn oklab(p: [u8; 3]) -> (f32, f32, f32) {
    let f = |c: u8| { let c = c as f32 / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } };
    let (r, g, b) = (f(p[0]), f(p[1]), f(p[2]));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    (0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s)
}

/// Channel logos vary wildly, and dark ones vanish on a dark page. Every client gets the same ready-made 248x160 tile.
pub async fn logo_tile(app: &App, url: &str) -> R<Vec<u8>> {
    let path = slot(app, &format!("logo:{url}")).with_extension("png");
    if let Ok(b) = tokio::fs::read(&path).await {
        if !b.is_empty() { return Ok(b); }
        // It failed before. Once a day is often enough to find out whether the host is back.
        if std::fs::metadata(&path).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|a| a.as_secs() < 86400)) { return Err(E::not_found()); }
    }
    let made = async {
        let _p = WORK.acquire().await?;
        let b = download(app, url).await?;
        tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
            let mut r = ImageReader::new(std::io::Cursor::new(b)).with_guessed_format()?;
            let mut l = image::Limits::default(); l.max_image_width = Some(6000); l.max_image_height = Some(6000); r.limits(l);
            let img = r.decode()?.resize(212, 124, FilterType::CatmullRom).to_rgba8();
            let (mut lum, mut a) = (0f32, 0f32);
            for p in img.pixels() { let w = p[3] as f32; a += w; lum += (p[0] as f32 * 0.3 + p[1] as f32 * 0.59 + p[2] as f32 * 0.11) * w; }
            let dark = a / (255.0 * (img.width() * img.height()) as f32) < 0.92 && lum / a.max(1.0) < 72.0;
            let mut tile = image::RgbaImage::from_pixel(248, 160, image::Rgba(if dark { [229, 233, 241, 255] } else { [255, 255, 255, 15] }));
            let (x, y) = ((248 - img.width()) / 2, (160 - img.height()) / 2);
            image::imageops::overlay(&mut tile, &img, x as i64, y as i64);
            let mut out = std::io::Cursor::new(Vec::new());
            tile.write_to(&mut out, ImageFormat::Png)?;
            Ok(out.into_inner())
        }).await?
    }.await;
    // A failed logo is remembered as an empty file, so a dead host is not asked again on every scroll.
    let bytes = made.unwrap_or_default();
    write(&path, &bytes).await?;
    if bytes.is_empty() { Err(E::not_found()) } else { Ok(bytes) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn leans_towards_the_strongest_colour() {
        let of = |f: fn(u32) -> [u8; 3]| leaning(&DynamicImage::ImageRgb8(image::RgbImage::from_fn(64, 36, |x, _| image::Rgb(f(x)))));
        assert!(of(|x| if x < 16 { [200, 30, 40] } else { [120, 120, 120] }).is_some_and(|h| !(40..350).contains(&h)), "a little red beats a lot of grey");
        assert_eq!(of(|_| [128, 128, 128]), None);
    }
    #[test] fn sees_a_logo_only_on_another_colour() {
        let half = DynamicImage::ImageRgba8(image::RgbaImage::from_fn(100, 100, |x, _| image::Rgba([200, 20, 40, if x < 50 { 255 } else { 0 }])));
        assert_eq!((seen_on(&half, [0, 30, 90]).round(), seen_on(&half, [210, 25, 45])), (50.0, 0.0));
    }
}
