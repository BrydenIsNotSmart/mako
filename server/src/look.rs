//! What every person chose for themselves: the look of the app and their picture. It lives with the account, so it is the same on all their devices.
use std::io::Cursor;

use axum::{Json, extract::{Path, Query, State}, response::Response};
use base64::{Engine, prelude::BASE64_STANDARD};
use image::{DynamicImage, ImageDecoder, ImageReader, imageops::FilterType};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{app::{App, E, R, S, now, random_id}, auth::User, images};

/// Empty fields are Mako's own look. A hue of -1 is grey.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Look {
    /// The colour of the app itself
    hue: Option<i64>, /// Buttons, progress and what is selected
    accent: Option<i64>, /// The water in the logo, as #rrggbb
    logo: Option<String>, back: Back, corners: Corners, /// Pages take on the colour of the artwork on them
    art: bool, /// The guide in colours by kind of programme
    guide: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
enum Back { #[default] Deep, Soft, Black }
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
enum Corners { Square, Soft, #[default] Round, Extra }
impl Default for Look { fn default() -> Look { Look { hue: None, accent: None, logo: None, back: Back::Deep, corners: Corners::Round, art: true, guide: false } } }
impl Look {
    pub fn read(s: Option<&str>) -> Look { s.and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default() }
    /// Changes only what is named. Anything unknown is refused, so every app can rely on what it gets.
    fn with(&self, change: &Value) -> R<Look> {
        let no = || E::bad("That look is not one Mako knows.");
        let (mut v, c) = (json!(self), change.as_object().ok_or_else(no)?);
        for (k, x) in c { if v.get(k).is_none() { return Err(no()); } v[k] = x.clone(); }
        let l: Look = serde_json::from_value(v).map_err(|_| no())?;
        let hue = |h: Option<i64>| h.is_none_or(|h| (-1..360).contains(&h));
        if !hue(l.hue) || !hue(l.accent) || !l.logo.as_deref().is_none_or(|c| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())) { return Err(no()); }
        Ok(l)
    }
}
/// `null` goes back to Mako's own look.
pub async fn edit(app: &App, u: &User, change: &Value) -> R<()> {
    let l = if change.is_null() { None } else { Some(json!(Look::read(u.look.as_deref()).with(change)?).to_string()) };
    sqlx::query("UPDATE users SET look = ? WHERE id = ?").bind(l).bind(u.id).execute(&app.db).await?;
    Ok(())
}
/// The TVs this person is signed in on show the change right away.
pub async fn tell(app: &App, u: &User) -> R<()> {
    for id in sqlx::query_scalar::<_, i64>("SELECT id FROM sessions WHERE user_id = ? AND platform = 'tv'").bind(u.id).fetch_all(&app.db).await? { app.controls.renew(id); }
    Ok(())
}

/// The name of a drawing the apps have, or nothing for the first letters of the name.
pub async fn face(app: &App, u: &User, name: &str) -> R<()> {
    if name == u.face { return Ok(()); }
    if name.len() > 24 || !name.bytes().all(|b| b.is_ascii_lowercase()) { return Err(E::bad("That picture is not one Mako knows.")); }
    sqlx::query("UPDATE users SET face = ? WHERE id = ?").bind(name).bind(u.id).execute(&app.db).await?;
    sqlx::query("DELETE FROM faces WHERE user_id = ?").bind(u.id).execute(&app.db).await?;
    Ok(())
}
const SIDE: u32 = 384;
/// The middle of a photo as a small square. Written anew, so where and with what it was taken does not stay in it.
fn square(b: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut r = ImageReader::new(Cursor::new(b)).with_guessed_format()?;
    let mut l = image::Limits::default(); l.max_image_width = Some(12000); l.max_image_height = Some(12000); l.max_alloc = Some(400 << 20); r.limits(l);
    let mut d = r.into_decoder()?;
    let turn = d.orientation()?;
    let mut img = DynamicImage::from_decoder(d)?;
    img.apply_orientation(turn);
    let s = img.width().min(img.height()); if s < 16 { anyhow::bail!("too small"); }
    let img = img.crop_imm((img.width() - s) / 2, (img.height() - s) / 2, s, s).resize_exact(SIDE, SIDE, FilterType::CatmullRom).to_rgba8();
    // See-through parts would come out black.
    let mut flat = image::RgbImage::new(SIDE, SIDE);
    for (to, p) in flat.pixels_mut().zip(img.pixels()) { let a = p[3] as u32; *to = image::Rgb([0, 1, 2].map(|i| ((p[i] as u32 * a + 40 * (255 - a)) / 255) as u8)); }
    let mut out = Vec::new(); image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86).encode_image(&flat)?;
    Ok(out)
}
fn disc(jpg: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut img = image::load_from_memory(jpg)?.resize_exact(208, 208, FilterType::CatmullRom).to_rgba8();
    for (x, y, p) in img.enumerate_pixels_mut() { let d = (x as f32 - 103.5).hypot(y as f32 - 103.5); p[3] = ((104.0 - d).clamp(0.0, 1.0) * 255.0) as u8; }
    let mut out = Cursor::new(Vec::new()); img.write_to(&mut out, image::ImageFormat::Png)?; Ok(out.into_inner())
}
#[derive(Deserialize)]
pub struct Photo { /// In Base64, which every kind of app can send
    picture: String }
pub async fn photo(State(app): S, u: User, Json(b): Json<Photo>) -> R<Json<Value>> {
    let bad = || E::bad("That picture could not be read. Try a JPEG or PNG.");
    let b = BASE64_STANDARD.decode(b.picture.as_bytes()).map_err(|_| bad())?;
    if b.len() > 25_000_000 { return Err(E::bad("That picture is too large.")); }
    let _one = images::busy().await?;
    let jpg = tokio::task::spawn_blocking(move || square(&b)).await?.map_err(|_| bad())?;
    let id = random_id(24);
    let mut tx = app.db.begin().await?;
    sqlx::query("DELETE FROM faces WHERE user_id = ?").bind(u.id).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO faces (id, user_id, picture, created) VALUES (?,?,?,?)").bind(&id).bind(u.id).bind(jpg).bind(now()).execute(&mut *tx).await?;
    let face = format!("photo:{id}");
    sqlx::query("UPDATE users SET face = ? WHERE id = ?").bind(&face).bind(u.id).execute(&mut *tx).await?;
    tx.commit().await?;
    tell(&app, &u).await?;
    Ok(Json(json!({ "face": face })))
}
/// The random id is the key: "Who is watching?" shows these before anybody has signed in, and only devices at home learn the ids.
#[derive(Deserialize)]
pub struct Shape { /// A Roku cannot round a picture itself
    #[serde(default)] round: u8 }
pub async fn picture(State(app): S, Path(id): Path<String>, Query(q): Query<Shape>) -> R<Response> {
    let b: Vec<u8> = sqlx::query_scalar("SELECT picture FROM faces WHERE id = ?").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    if q.round == 1 { return Ok(images::send(tokio::task::spawn_blocking(move || disc(&b)).await??, "image/png")); }
    Ok(images::send(b, "image/jpeg"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn a_look_changes_only_what_is_named() {
        let l = Look::default().with(&json!({ "hue": 162, "corners": "square" })).unwrap();
        let l = l.with(&json!({ "guide": true, "logo": "#ff8800" })).unwrap();
        assert_eq!(json!(l), json!({ "hue": 162, "accent": null, "logo": "#ff8800", "back": "deep", "corners": "square", "art": true, "guide": true }));
        assert_eq!(l.with(&json!({ "hue": null })).unwrap().hue, None);
        for bad in [json!({ "hue": 360 }), json!({ "hue": "red" }), json!({ "logo": "red" }), json!({ "logo": "#12345é" }), json!({ "corners": "wavy" }), json!({ "font": "x" }), json!([1])] { assert!(l.with(&bad).is_err(), "{bad}"); }
        assert_eq!(Look::read(Some("broken")), Look::default());
        assert!(Look::read(Some("{\"guide\":true}")).guide && Look::read(Some("{\"hue\":25}")).art, "what an older server saved is filled up");
    }
    #[test] fn a_photo_becomes_a_small_square() {
        let mut png = Cursor::new(Vec::new());
        image::RgbaImage::from_fn(900, 300, |x, _| if (300..600).contains(&x) { image::Rgba([200, 30, 30, 255]) } else { image::Rgba([0, 0, 255, 255]) }).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let out = image::load_from_memory(&square(png.get_ref()).unwrap()).unwrap().to_rgb8();
        assert_eq!(out.dimensions(), (SIDE, SIDE));
        let p = out.get_pixel(SIDE / 2, SIDE / 2); assert!(p[0] > 180 && p[2] < 60, "the middle is kept: {p:?}");
        let round = image::load_from_memory(&disc(&square(png.get_ref()).unwrap()).unwrap()).unwrap().to_rgba8(); assert_eq!((round.get_pixel(0, 0)[3], round.get_pixel(104, 104)[3]), (0, 255));
        assert!(square(b"not a picture").is_err());
    }
}
