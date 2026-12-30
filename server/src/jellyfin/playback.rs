//! Jellyfin playback info, direct play, HLS transcoding (via Mako's stream engine), audio streaming, subtitles, images, and progress reporting.
use std::{path::PathBuf, sync::{Arc, atomic::Ordering::Relaxed}};

use axum::{Json, body::Body, extract::{Path, RawQuery, Request, State}, http::{StatusCode, header}, response::{IntoResponse, Response}};
use futures::StreamExt;
use serde::Deserialize;
use serde_json::{Value, json};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::{app::{App, E, R, S, now, random_id}, auth::User, catalog, images, listen, probe::Probe, stream, subtitles as online};
use super::{auth::{JfUser, JfUserOpt}, ids::{Id, secs_to_ticks, ticks_to_secs}, items::Params};

fn container_of(path: &std::path::Path, p: &Probe) -> String {
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        let e = e.to_ascii_lowercase();
        if !e.is_empty() { return e; }
    }
    if p.format.contains("mp4") { "mp4".into() }
    else if p.format.contains("matroska") { "mkv".into() }
    else if p.format.contains("mpegts") { "ts".into() }
    else { "mkv".into() }
}

fn video_mime(ext: &str) -> &'static str {
    match ext {
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "ts" | "m2ts" => "video/mp2t",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        _ => "application/octet-stream",
    }
}

/// Look up the primary video file for a movie, episode, or recording.
async fn video_file(app: &App, u: &User, kind: &str, id: i64) -> R<(i64, PathBuf, i64, Probe)> {
    match kind {
        "movie" | "episode" => {
            let col = if kind == "movie" { "t.id = ? AND f.episode_id IS NULL" } else { "f.episode_id = ?" };
            let row: (i64, String, i64, String) = sqlx::query_as(&format!(
                "SELECT f.id, f.path, f.size, f.probe FROM files f JOIN titles t ON t.id = f.title_id WHERE {col} AND {} ORDER BY f.size DESC LIMIT 1", u.sees()
            )).bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            let p: Probe = serde_json::from_str(&row.3).unwrap_or_default();
            Ok((row.0, PathBuf::from(row.1), row.2, p))
        }
        "recording" => {
            u.live()?;
            let row: (String, i64, String, Option<i64>) = sqlx::query_as(
                "SELECT path, COALESCE(size, 0), probe, library_id FROM recordings WHERE id = ? AND state = 'done' AND path IS NOT NULL"
            ).bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            if !u.may_open(row.3.unwrap_or(0)) { return Err(E::not_found()); }
            let p: Probe = serde_json::from_str(&row.2).unwrap_or_default();
            Ok((-id, PathBuf::from(row.0), row.1, p))
        }
        _ => Err(E::not_found()),
    }
}

/// Build Jellyfin `MediaSourceInfo` list for a movie, episode, or recording.
pub async fn media_sources_for_video(app: &App, u: &User, kind: &str, id: i64, play_session: Option<(&str, Option<&str>, i64)>) -> R<Vec<Value>> {
    let (file_id, path, size, p) = video_file(app, u, kind, id).await?;
    let ext = container_of(&path, &p);
    let item_guid = match kind {
        "movie" => Id::Movie(id).encode(),
        "episode" => Id::Episode(id).encode(),
        "recording" => Id::Recording(id).encode(),
        _ => return Err(E::not_found()),
    };
    let source_id = item_guid.clone();
    let mut streams = vec![];
    let mut idx: i64 = 0;

    if let Some(v) = &p.video {
        streams.push(json!({
            "Codec": v.codec,
            "Type": "Video",
            "Index": idx,
            "Width": v.width,
            "Height": v.height,
            "BitDepth": v.bits,
            "AverageFrameRate": v.fps,
            "RealFrameRate": v.fps,
            "IsInterlaced": v.interlaced,
            "Profile": v.profile,
            "Level": v.level,
            "VideoRange": if v.hdr { "HDR" } else { "SDR" },
            "VideoRangeType": if v.dolby > 0 { "DOVI" } else if v.hlg { "HLG" } else if v.hdr { "HDR10" } else { "SDR" },
            "IsDefault": true,
            "DisplayTitle": format!("{}p {}", v.height, v.codec.to_uppercase())
        }));
        idx += 1;
    }

    let mut default_audio: Option<i64> = None;
    for (ai, a) in p.audio.iter().enumerate() {
        if a.default && default_audio.is_none() { default_audio = Some(idx); }
        let title = if !a.title.is_empty() { a.title.clone() } else if !a.lang.is_empty() { format!("{} ({})", a.lang.to_uppercase(), a.codec.to_uppercase()) } else { format!("Audio {} ({})", ai + 1, a.codec.to_uppercase()) };
        streams.push(json!({
            "Codec": a.codec,
            "Language": if a.lang.is_empty() { Value::Null } else { json!(a.lang) },
            "Title": a.title,
            "DisplayTitle": title,
            "Type": "Audio",
            "Index": idx,
            "Channels": a.channels,
            "IsDefault": a.default
        }));
        idx += 1;
    }
    if default_audio.is_none() && !p.audio.is_empty() { default_audio = Some(if p.video.is_some() { 1 } else { 0 }); }

    // Embedded subtitles
    let mut default_sub: Option<i64> = None;
    for s in &p.subs {
        if (s.default || s.forced) && default_sub.is_none() { default_sub = Some(idx); }
        let mut o = json!({
            "Codec": if s.text { "vtt" } else { s.codec.as_str() },
            "Language": if s.lang.is_empty() { Value::Null } else { json!(s.lang) },
            "Title": s.title,
            "DisplayTitle": if !s.title.is_empty() { s.title.clone() } else if !s.lang.is_empty() { s.lang.to_uppercase() } else { "Subtitle".into() },
            "Type": "Subtitle",
            "Index": idx,
            "IsDefault": s.default,
            "IsForced": s.forced,
            "IsExternal": false,
            "IsTextSubtitleStream": s.text,
            "SupportsExternalStream": s.text,
            "DeliveryMethod": if s.text { "External" } else { "Embed" }
        });
        if s.text {
            o["DeliveryUrl"] = json!(format!("/Videos/{item_guid}/{source_id}/Subtitles/{idx}/Stream.vtt"));
        }
        streams.push(o);
        idx += 1;
    }

    // Sidecar subtitles
    let scan_path = path.clone();
    let sides = tokio::task::spawn_blocking(move || stream::sidecars(&scan_path)).await.unwrap_or_default();
    for s in sides {
        streams.push(json!({
            "Codec": "vtt",
            "Language": if s.lang.is_empty() { Value::Null } else { json!(s.lang) },
            "Title": s.title,
            "DisplayTitle": if !s.title.is_empty() { s.title.clone() } else if !s.lang.is_empty() { s.lang.to_uppercase() } else { "External".into() },
            "Type": "Subtitle",
            "Index": idx,
            "IsDefault": false,
            "IsForced": s.forced,
            "IsExternal": true,
            "IsTextSubtitleStream": true,
            "SupportsExternalStream": true,
            "DeliveryMethod": "External",
            "DeliveryUrl": format!("/Videos/{item_guid}/{source_id}/Subtitles/{idx}/Stream.vtt")
        }));
        idx += 1;
    }

    // Online found subtitles
    if file_id > 0 {
        if let Ok(found) = online::of(app, file_id).await {
            for (_fid, lang, title) in found {
                streams.push(json!({
                    "Codec": "vtt",
                    "Language": if lang.is_empty() { Value::Null } else { json!(lang) },
                    "Title": title,
                    "DisplayTitle": if !title.is_empty() { title } else { lang.to_uppercase() },
                    "Type": "Subtitle",
                    "Index": idx,
                    "IsDefault": false,
                    "IsForced": false,
                    "IsExternal": true,
                    "IsTextSubtitleStream": true,
                    "SupportsExternalStream": true,
                    "DeliveryMethod": "External",
                    "DeliveryUrl": format!("/Videos/{item_guid}/{source_id}/Subtitles/{idx}/Stream.vtt")
                }));
                idx += 1;
            }
        }
    }

    let mut ms = json!({
        "Protocol": "File",
        "Id": source_id,
        "Path": path.to_string_lossy(),
        "Type": "Default",
        "Container": ext,
        "Size": size,
        "Name": path.file_stem().and_then(|s| s.to_str()).unwrap_or("video"),
        "IsRemote": false,
        "RunTimeTicks": secs_to_ticks(p.duration),
        "Bitrate": (p.kbps.max(0) * 1000),
        "SupportsTranscoding": true,
        "SupportsDirectStream": true,
        "SupportsDirectPlay": true,
        "IsInfiniteStream": false,
        "RequiresOpening": false,
        "RequiresClosing": false,
        "RequiresLooping": false,
        "SupportsProbing": true,
        "MediaStreams": streams,
        "DefaultAudioStreamIndex": default_audio,
        "DefaultSubtitleStreamIndex": default_sub,
        "DirectStreamUrl": format!("/Videos/{item_guid}/stream.{ext}?static=true&mediaSourceId={source_id}"),
    });
    if let Some((ps_id, tok, max_bps)) = play_session {
        let mut turl = format!("/Videos/{item_guid}/master.m3u8?MediaSourceId={source_id}&PlaySessionId={ps_id}");
        if let Some(t) = tok { turl.push_str(&format!("&api_key={t}")); }
        if max_bps > 0 { turl.push_str(&format!("&VideoBitrate={max_bps}")); }
        ms["TranscodingUrl"] = json!(turl);
        ms["TranscodingSubProtocol"] = json!("hls");
        ms["TranscodingContainer"] = json!("mp4");
        if let Some(t) = tok {
            ms["DirectStreamUrl"] = json!(format!("/Videos/{item_guid}/stream.{ext}?static=true&mediaSourceId={source_id}&api_key={t}"));
        }
    }
    Ok(vec![ms])
}

pub async fn media_sources_for_audio(app: &App, u: &User, kid: i64) -> R<Vec<Value>> {
    let t = super::items::fetch_track_row(app, u, kid).await?.ok_or_else(E::not_found)?;
    let path: String = sqlx::query_scalar("SELECT path FROM tracks WHERE id = ?").bind(kid).fetch_one(&app.db).await?;
    let id_str = Id::Track(kid).encode();
    let container = t.format.to_ascii_lowercase();
    Ok(vec![json!({
        "Protocol": "File",
        "Id": id_str,
        "Path": path,
        "Type": "Default",
        "Container": container,
        "Size": t.size,
        "Name": t.title,
        "IsRemote": false,
        "RunTimeTicks": secs_to_ticks(t.duration),
        "Bitrate": t.kbps * 1000,
        "SupportsTranscoding": true,
        "SupportsDirectStream": true,
        "SupportsDirectPlay": true,
        "MediaStreams": [{
            "Codec": container,
            "Type": "Audio",
            "Index": 0,
            "Channels": t.channels,
            "SampleRate": t.rate,
            "BitRate": t.kbps * 1000,
            "IsDefault": true
        }],
        "DirectStreamUrl": format!("/Audio/{id_str}/stream.{container}?static=true"),
    })])
}

/* ---------- PlaybackInfo ---------- */

pub async fn playback_info(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery, body: Option<Json<Value>>) -> R<Json<Value>> {
    let p = Params::parse(raw.as_deref());
    let b = body.map(|j| j.0).unwrap_or(json!({}));
    let max_bps = b["MaxStreamingBitrate"].as_i64().or_else(|| p.i64("maxstreamingbitrate")).unwrap_or(0);
    let play_session_id = random_id(24).to_ascii_lowercase();
    let tok = u.client.token.as_deref();

    let sources = match Id::decode(&id) {
        Some(Id::Movie(tid)) => media_sources_for_video(&app, &u.user, "movie", tid, Some((&play_session_id, tok, max_bps))).await?,
        Some(Id::Episode(eid)) => media_sources_for_video(&app, &u.user, "episode", eid, Some((&play_session_id, tok, max_bps))).await?,
        Some(Id::Recording(rid)) => media_sources_for_video(&app, &u.user, "recording", rid, Some((&play_session_id, tok, max_bps))).await?,
        Some(Id::Track(kid)) => media_sources_for_audio(&app, &u.user, kid).await?,
        Some(Id::Channel(ch)) => {
            u.user.live()?;
            let full: String = sqlx::query_scalar("SELECT id FROM channels WHERE id LIKE ? AND stale = 0 LIMIT 1").bind(format!("{ch}%")).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            let mut turl = format!("/Videos/{id}/live.m3u8?PlaySessionId={play_session_id}");
            if let Some(t) = tok { turl.push_str(&format!("&api_key={t}")); }
            vec![json!({
                "Protocol": "Http",
                "Id": full,
                "Type": "Default",
                "Container": "ts",
                "IsInfiniteStream": true,
                "SupportsDirectPlay": false,
                "SupportsDirectStream": false,
                "SupportsTranscoding": true,
                "TranscodingUrl": turl,
                "TranscodingSubProtocol": "hls",
                "TranscodingContainer": "ts",
                "MediaStreams": []
            })]
        }
        _ => return Err(E::not_found()),
    };

    Ok(Json(json!({
        "MediaSources": sources,
        "PlaySessionId": play_session_id
    })))
}

/* ---------- Direct Video Stream & Download ---------- */

pub async fn video_stream(State(app): S, u: JfUser, Path(id): Path<String>, req: Request) -> R<Response> {
    serve_video_file(&app, &u.user, &id, req).await
}
pub async fn video_stream_ext(State(app): S, u: JfUser, Path((id, _ext)): Path<(String, String)>, req: Request) -> R<Response> {
    serve_video_file(&app, &u.user, &id, req).await
}

async fn serve_video_file(app: &Arc<App>, u: &User, raw_id: &str, req: Request) -> R<Response> {
    let (kind, id) = match Id::decode(raw_id) {
        Some(Id::Movie(tid)) => ("movie", tid),
        Some(Id::Episode(eid)) => ("episode", eid),
        Some(Id::Recording(rid)) => ("recording", rid),
        Some(Id::Track(kid)) => return listen::stream_track(app, u, kid, 0, req).await,
        _ => return Err(E::not_found()),
    };
    let (_, path, _, p) = video_file(app, u, kind, id).await?;
    if !path.is_file() { return Err(E::not_found()); }
    let ext = container_of(&path, &p);
    let r = ServeFile::new_with_mime(&path, &video_mime(&ext).parse()?).oneshot(req).await?.map(Body::new);
    let app = app.clone();
    Ok(r.map(|b| Body::from_stream(b.into_data_stream().inspect(move |d| if let Ok(d) = d { app.health.sent.fetch_add(d.len() as u64, Relaxed); }))))
}

/* ---------- HLS Transcode / Remux (delegating to Mako's stream engine) ---------- */

pub async fn video_hls_master(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery) -> R<Response> {
    let p = Params::parse(raw.as_deref());
    let ps_id = p.get("playsessionid").map(str::to_ascii_lowercase).unwrap_or_else(|| random_id(24).to_ascii_lowercase());
    let mako_id = ensure_mako_stream(&app, &u, &id, &ps_id, &p).await?;
    let tok = u.client.token.as_deref().map(|t| format!("?api_key={t}")).unwrap_or_default();
    let bw = p.i64("videobitrate").or_else(|| p.i64("maxstreamingbitrate")).unwrap_or(8_000_000).clamp(500_000, 40_000_000);
    let body = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-STREAM-INF:BANDWIDTH={bw},CODECS=\"avc1.640028,mp4a.40.2\"\nhls/{mako_id}/index.m3u8{tok}\n"
    );
    Ok(([(header::CONTENT_TYPE, "application/vnd.apple.mpegurl"), (header::CACHE_CONTROL, "no-store")], body).into_response())
}

pub async fn video_hls_main(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery, req: Request) -> R<Response> {
    let p = Params::parse(raw.as_deref());
    let ps_id = p.get("playsessionid").map(str::to_ascii_lowercase).unwrap_or_else(|| random_id(24).to_ascii_lowercase());
    let mako_id = ensure_mako_stream(&app, &u, &id, &ps_id, &p).await?;
    stream::serve_file(&app, &mako_id, "index.m3u8", req).await
}

pub async fn video_hls_segment(State(app): S, Path((_id, mako_id, file)): Path<(String, String, String)>, req: Request) -> R<Response> {
    let real_id = app.jellyfin.mako_id(&mako_id).unwrap_or(mako_id);
    stream::serve_file(&app, &real_id, &file, req).await
}

async fn ensure_mako_stream(app: &Arc<App>, u: &JfUser, raw_id: &str, ps_id: &str, p: &Params) -> R<String> {
    if app.jellyfin.mako_id(ps_id).is_some() {
        return Ok(ps_id.to_string());
    }
    let (kind, item_val) = match Id::decode(raw_id) {
        Some(Id::Movie(tid)) => ("movie".into(), json!(tid)),
        Some(Id::Episode(eid)) => ("episode".into(), json!(eid)),
        Some(Id::Recording(rid)) => ("recording".into(), json!(rid)),
        Some(Id::Channel(ch)) => {
            let full: String = sqlx::query_scalar("SELECT id FROM channels WHERE id LIKE ? AND stale = 0 LIMIT 1").bind(format!("{ch}%")).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            ("channel".into(), json!(full))
        }
        _ => return Err(E::not_found()),
    };
    let start = p.i64("starttimeticks").map(ticks_to_secs);
    let max_bps = p.i64("videobitrate").or_else(|| p.i64("maxstreamingbitrate")).unwrap_or(0);
    let quality = if max_bps > 0 {
        let kbps = max_bps / 1000;
        if kbps <= 1800 { 480 } else if kbps <= 4500 { 720 } else { 1080 }
    } else { 0 };
    let audio = p.usize("audiostreamindex").map(|i| i.saturating_sub(1));
    let mut caps = stream::Caps::default();
    caps.containers = vec!["mp4".into()];
    caps.video = vec!["h264".into()];
    caps.audio = vec!["aac".into(), "ac3".into(), "eac3".into()];
    caps.surround = true;
    let ask = stream::Ask {
        kind,
        id: item_val,
        start,
        audio,
        quality,
        mode: "remux".into(),
        caps,
        ..Default::default()
    };
    let Json(res) = stream::play(State(app.clone()), u.user.clone(), u.from, Json(ask)).await?;
    let mako_id = res["id"].as_str().ok_or_else(|| E::bad("Could not start stream."))?.to_string();
    app.jellyfin.bind_session(ps_id, &mako_id);
    Ok(ps_id.to_string())
}

/* ---------- Audio Streaming ---------- */

pub async fn audio_stream(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery, req: Request) -> R<Response> {
    serve_audio(&app, &u.user, &id, &Params::parse(raw.as_deref()), req).await
}
pub async fn audio_stream_ext(State(app): S, u: JfUser, Path((id, _ext)): Path<(String, String)>, RawQuery(raw): RawQuery, req: Request) -> R<Response> {
    serve_audio(&app, &u.user, &id, &Params::parse(raw.as_deref()), req).await
}

async fn serve_audio(app: &Arc<App>, u: &User, raw_id: &str, p: &Params, req: Request) -> R<Response> {
    let Some(Id::Track(kid)) = Id::decode(raw_id) else { return Err(E::not_found()); };
    let static_stream = p.bool("static").unwrap_or(false);
    let max_bps = p.i64("maxstreamingbitrate").or_else(|| p.i64("audiobitrate")).unwrap_or(0);
    let kbps = if static_stream || max_bps <= 0 { 0 } else { (max_bps / 1000).clamp(96, 320) };
    listen::stream_track(app, u, kid, kbps, req).await
}

/* ---------- Subtitles ---------- */

pub async fn subtitle_stream(State(app): S, u: JfUserOpt, Path((id, _ms, index, _fmt)): Path<(String, String, usize, String)>) -> R<Response> {
    serve_subtitle(&app, u.0.as_ref().map(|x| &x.user), &id, index).await
}
pub async fn subtitle_stream_pos(State(app): S, u: JfUserOpt, Path((id, _ms, index, _pos, _fmt)): Path<(String, String, usize, String, String)>) -> R<Response> {
    serve_subtitle(&app, u.0.as_ref().map(|x| &x.user), &id, index).await
}

async fn serve_subtitle(app: &App, u: Option<&User>, raw_id: &str, index: usize) -> R<Response> {
    // Allow subtitle fetch without auth if needed (matching Jellyfin's subtitle delivery URLs), or enforce user visibility if authenticated.
    let (file_id, path, p): (i64, PathBuf, Probe) = match Id::decode(raw_id) {
        Some(Id::Movie(tid)) => {
            let sees = u.map_or("1".into(), User::sees);
            let r: (i64, String, String) = sqlx::query_as(&format!("SELECT f.id, f.path, f.probe FROM files f JOIN titles t ON t.id = f.title_id WHERE t.id = ? AND f.episode_id IS NULL AND {sees} ORDER BY f.size DESC LIMIT 1")).bind(tid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            (r.0, PathBuf::from(r.1), serde_json::from_str(&r.2).unwrap_or_default())
        }
        Some(Id::Episode(eid)) => {
            let sees = u.map_or("1".into(), User::sees);
            let r: (i64, String, String) = sqlx::query_as(&format!("SELECT f.id, f.path, f.probe FROM files f JOIN titles t ON t.id = f.title_id WHERE f.episode_id = ? AND {sees} ORDER BY f.size DESC LIMIT 1")).bind(eid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            (r.0, PathBuf::from(r.1), serde_json::from_str(&r.2).unwrap_or_default())
        }
        _ => return Err(E::not_found()),
    };
    let base = usize::from(p.video.is_some()) + p.audio.len();
    if index < base { return Err(E::not_found()); }
    let rel = index - base;
    if rel < p.subs.len() {
        if !p.subs[rel].text { return Err(E::not_found()); }
        return stream::as_vtt(app, &path, &format!("0:s:{rel}"), false).await;
    }
    let rel = rel - p.subs.len();
    let scan_path = path.clone();
    let sides = tokio::task::spawn_blocking(move || stream::sidecars(&scan_path)).await.unwrap_or_default();
    if rel < sides.len() {
        return stream::as_vtt(app, &sides[rel].path, "0:s:0", true).await;
    }
    let rel = rel - sides.len();
    if file_id > 0 {
        let found = online::of(app, file_id).await.unwrap_or_default();
        if let Some((fid, _, _)) = found.get(rel) {
            return online::text(app, file_id, *fid).await;
        }
    }
    Err(E::not_found())
}

/* ---------- Images ---------- */

pub async fn item_image(State(app): S, u: JfUserOpt, Path((id, kind)): Path<(String, String)>, RawQuery(raw): RawQuery) -> R<Response> {
    serve_item_image(&app, u.0.as_ref().map(|x| &x.user), &id, &kind, &Params::parse(raw.as_deref())).await
}
pub async fn item_image_idx(State(app): S, u: JfUserOpt, Path((id, kind, _idx)): Path<(String, String, usize)>, RawQuery(raw): RawQuery) -> R<Response> {
    serve_item_image(&app, u.0.as_ref().map(|x| &x.user), &id, &kind, &Params::parse(raw.as_deref())).await
}

async fn serve_item_image(app: &App, u: Option<&User>, raw_id: &str, kind: &str, p: &Params) -> R<Response> {
    let want = p.i64("maxwidth").or_else(|| p.i64("width")).or_else(|| p.i64("fillwidth")).unwrap_or(600).clamp(64, 1920) as u32;
    let k = kind.to_ascii_lowercase();
    let src: Option<String> = match Id::decode(raw_id) {
        Some(Id::Movie(tid) | Id::Series(tid) | Id::Season(tid, _)) => {
            let row: Option<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as("SELECT poster, backdrop, logo FROM titles WHERE id = ?").bind(tid).fetch_optional(&app.db).await?;
            let Some((poster, backdrop, logo)) = row else { return Err(E::not_found()); };
            match k.as_str() {
                "backdrop" | "thumb" | "art" => backdrop.or(poster),
                "logo" => logo,
                _ => poster.or(backdrop),
            }
        }
        Some(Id::Episode(eid)) => {
            let row: Option<(Option<String>, Option<i64>, Option<String>)> = sqlx::query_as(
                "SELECT e.still, (SELECT id FROM files WHERE episode_id = e.id ORDER BY size DESC LIMIT 1), t.backdrop FROM episodes e JOIN titles t ON t.id = e.title_id WHERE e.id = ?"
            ).bind(eid).fetch_optional(&app.db).await?;
            let Some((still, file_id, backdrop)) = row else { return Err(E::not_found()); };
            match k.as_str() {
                "backdrop" => backdrop.or(still),
                _ => still.or_else(|| file_id.map(|f| format!("frame:{f}"))).or(backdrop),
            }
        }
        Some(Id::Artist(aid)) => sqlx::query_scalar::<_, Option<String>>("SELECT image FROM music_artists WHERE id = ?").bind(aid).fetch_optional(&app.db).await?.flatten(),
        Some(Id::Album(aid)) => sqlx::query_scalar::<_, Option<String>>("SELECT cover FROM albums WHERE id = ?").bind(aid).fetch_optional(&app.db).await?.flatten(),
        Some(Id::Track(kid)) => sqlx::query_scalar::<_, Option<String>>("SELECT a.cover FROM tracks k JOIN albums a ON a.id = k.album_id WHERE k.id = ?").bind(kid).fetch_optional(&app.db).await?.flatten(),
        Some(Id::BoxSet(cid)) => {
            let row: Option<(Option<String>, Option<String>)> = sqlx::query_as("SELECT poster, backdrop FROM collections WHERE id = ?").bind(cid).fetch_optional(&app.db).await?;
            row.and_then(|(po, ba)| if k == "backdrop" { ba.or(po) } else { po.or(ba) })
        }
        Some(Id::Recording(rid)) => {
            let start: Option<i64> = sqlx::query_scalar("SELECT start FROM recordings WHERE id = ? AND state = 'done'").bind(rid).fetch_optional(&app.db).await?;
            start.map(|s| format!("rec:{rid}.{s}"))
        }
        Some(Id::Channel(ch)) => {
            let logo: Option<String> = sqlx::query_scalar("SELECT logo FROM channels WHERE id LIKE ? AND stale = 0 LIMIT 1").bind(format!("{ch}%")).fetch_optional(&app.db).await?;
            let Some(logo) = logo.filter(|l| l.starts_with("http")) else { return Err(E::not_found()); };
            let bytes = images::download(app, &logo).await.map_err(|_| E::not_found())?;
            return Ok(images::send(bytes, "image/png"));
        }
        _ => None,
    };
    let Some(src) = src.filter(|s| !s.is_empty()) else { return Err(E::not_found()); };
    images::render(app, &src, want, u).await
}

pub async fn user_image(State(app): S, Path(id): Path<String>) -> R<Response> {
    let Some(Id::User(uid)) = Id::decode(&id) else { return Err(E::not_found()); };
    let face: Option<String> = sqlx::query_scalar("SELECT face FROM users WHERE id = ?").bind(uid).fetch_optional(&app.db).await?;
    let Some(fid) = face.as_deref().and_then(|f| f.strip_prefix("photo:")) else { return Err(E::not_found()); };
    let pic: Vec<u8> = sqlx::query_scalar("SELECT picture FROM faces WHERE id = ?").bind(fid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    Ok(images::send(pic, "image/jpeg"))
}

/* ---------- Playback Reporting & Sessions ---------- */

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct PlayReport {
    #[serde(alias = "ItemId", alias = "itemId")]
    item_id: String,
    #[serde(alias = "PositionTicks", alias = "positionTicks")]
    position_ticks: Option<i64>,
    #[serde(alias = "PlaySessionId", alias = "playSessionId")]
    play_session_id: Option<String>,
    #[serde(alias = "IsPaused", alias = "isPaused")]
    is_paused: bool,
}

pub async fn playing_start(State(app): S, u: JfUser, body: Option<Json<PlayReport>>) -> R<StatusCode> {
    if let Some(Json(r)) = body {
        save_report(&app, &u.user, &r, false).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn playing_progress(State(app): S, u: JfUser, body: Option<Json<PlayReport>>) -> R<StatusCode> {
    if let Some(Json(r)) = body {
        save_report(&app, &u.user, &r, false).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn playing_stopped(State(app): S, u: JfUser, body: Option<Json<PlayReport>>) -> R<StatusCode> {
    if let Some(Json(r)) = body {
        save_report(&app, &u.user, &r, true).await?;
        if let Some(ps) = &r.play_session_id {
            if let Some(mid) = app.jellyfin.take_session(ps) {
                stream::end(&app, &mid).await;
            }
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn stop_encodings(State(app): S, _u: JfUser, RawQuery(raw): RawQuery) -> R<StatusCode> {
    let p = Params::parse(raw.as_deref());
    if let Some(ps) = p.get("playsessionid") {
        if let Some(mid) = app.jellyfin.take_session(ps) {
            stream::end(&app, &mid).await;
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn save_report(app: &App, u: &User, r: &PlayReport, stopped: bool) -> R<()> {
    let pos = r.position_ticks.map(ticks_to_secs).unwrap_or(0.0);
    match Id::decode(&r.item_id) {
        Some(Id::Movie(tid)) => {
            let dur: f64 = sqlx::query_scalar("SELECT COALESCE(duration, 0) FROM files WHERE title_id = ? AND episode_id IS NULL ORDER BY size DESC LIMIT 1").bind(tid).fetch_optional(&app.db).await?.unwrap_or(0.0);
            if dur > 0.0 { catalog::save_progress(app, u.id, "movie", tid, pos, dur, None).await?; }
        }
        Some(Id::Episode(eid)) => {
            let dur: f64 = sqlx::query_scalar("SELECT COALESCE(duration, 0) FROM files WHERE episode_id = ? ORDER BY size DESC LIMIT 1").bind(eid).fetch_optional(&app.db).await?.unwrap_or(0.0);
            if dur > 0.0 { catalog::save_progress(app, u.id, "episode", eid, pos, dur, None).await?; }
        }
        Some(Id::Track(kid)) if stopped => {
            let dur: f64 = sqlx::query_scalar("SELECT duration FROM tracks WHERE id = ?").bind(kid).fetch_optional(&app.db).await?.unwrap_or(0.0);
            if dur > 0.0 && pos >= (dur / 2.0).min(240.0) {
                let _ = sqlx::query("INSERT INTO spins VALUES (?,?,?)").bind(u.id).bind(kid).bind(now()).execute(&app.db).await;
            }
        }
        _ => {}
    }
    Ok(())
}

pub async fn sessions_list(State(app): S, u: JfUser) -> Json<Value> {
    Json(json!([super::auth::session_dto(&app, &u.user, &u.client, u.from)]))
}
