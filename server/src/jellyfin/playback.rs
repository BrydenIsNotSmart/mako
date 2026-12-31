//! Jellyfin playback info, direct play, HLS transcoding (via Mako's stream engine), audio streaming, subtitles, images, and progress reporting.
use std::{path::PathBuf, sync::{Arc, atomic::Ordering::Relaxed}};

use axum::{Json, body::Body, extract::{Path, RawQuery, Request, State}, http::{StatusCode, header}, response::{IntoResponse, Response}};
use futures::StreamExt;
use serde::Deserialize;
use serde_json::{Value, json};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::{app::{App, E, R, S, now, random_id}, auth::{Origin, User}, catalog, images, listen, probe::Probe, stream, subtitles as online};
use super::{auth::{JfUser, JfUserOpt}, ids::{Id, image_tag, secs_to_ticks, ticks_to_secs}, items::Params};

/// Folder names can be private; only the owner sees them.
fn place(u: &User, p: &std::path::Path) -> String { if u.admin { p.to_string_lossy() } else { p.file_name().unwrap_or_default().to_string_lossy() }.into_owned() }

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
pub async fn media_sources_for_video(app: &App, u: &User, kind: &str, id: i64) -> R<Vec<Value>> {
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

    let ms = json!({
        "Protocol": "File",
        "Id": source_id,
        "Path": place(u, &path),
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
    Ok(vec![media_source(ms)])
}

pub async fn media_sources_for_audio(app: &App, u: &User, kid: i64) -> R<Vec<Value>> {
    let t = super::items::fetch_track_row(app, u, kid).await?.ok_or_else(E::not_found)?;
    let path: String = sqlx::query_scalar("SELECT path FROM tracks WHERE id = ?").bind(kid).fetch_one(&app.db).await?;
    let id_str = Id::Track(kid).encode();
    let container = t.format.to_ascii_lowercase();
    Ok(vec![media_source(json!({
        "Protocol": "File",
        "Id": id_str,
        "Path": place(u, std::path::Path::new(&path)),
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
    }))])
}

/* ---------- PlaybackInfo ---------- */

// Keep non-nullable fields present even when the probe has no value for them.
// Generated clients can reject a whole playback response on a missing boolean.
fn media_source(mut source: Value) -> Value {
    for key in ["ReadAtNativeFramerate", "IgnoreDts", "IgnoreIndex", "GenPtsInput", "IsInfiniteStream",
                "UseMostCompatibleTranscodingProfile", "RequiresOpening", "RequiresClosing", "RequiresLooping",
                "SupportsProbing", "HasSegments"] {
        if source[key].is_null() { source[key] = json!(false); }
    }
    if source["TranscodingSubProtocol"].is_null() { source["TranscodingSubProtocol"] = json!("http"); }
    if let Some(streams) = source["MediaStreams"].as_array_mut() {
        for stream in streams {
            for key in ["IsInterlaced", "IsDefault", "IsForced", "IsHearingImpaired", "IsOriginal", "IsExternal",
                        "IsTextSubtitleStream", "SupportsExternalStream"] {
                if stream[key].is_null() { stream[key] = json!(false); }
            }
            for key in ["VideoRange", "VideoRangeType"] {
                if stream[key].is_null() { stream[key] = json!("Unknown"); }
            }
            stream["AudioSpatialFormat"] = json!("None");
        }
    }
    source
}

use super::sessions::field;

fn direct_profile(profile: &Value, source: &Value, audio: bool, track: Option<i64>) -> bool {
    let Some(profiles) = field(profile, "DirectPlayProfiles").as_array() else { return true; };
    let streams = source["MediaStreams"].as_array().map(Vec::as_slice).unwrap_or_default();
    let codec = |kind: &str, index: Option<i64>| streams.iter()
        .find(|s| s["Type"] == kind && index.is_none_or(|i| s["Index"] == i))
        .and_then(|s| s["Codec"].as_str());
    let video = codec("Video", None);
    let sound = codec("Audio", track.or_else(|| source["DefaultAudioStreamIndex"].as_i64()));
    profiles.iter().any(|p| {
        let supports = |key: &str, value: Option<&str>| {
            let allowed = field(p, key).as_str().unwrap_or("");
            allowed.is_empty() || value.is_none_or(|v| allowed.split(',').any(|x| x.trim().eq_ignore_ascii_case(v)))
        };
        supports("Type", Some(if audio { "Audio" } else { "Video" }))
            && supports("Container", source["Container"].as_str())
            && supports("VideoCodec", video) && supports("AudioCodec", sound)
    })
}

pub async fn playback_info(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery, body: Option<Json<Value>>) -> R<Json<Value>> {
    let p = Params::parse(raw.as_deref());
    let b = body.map(|j| j.0).unwrap_or(Value::Null);
    let number = |key: &str| p.i64(key).or_else(|| field(&b, key).as_i64());
    let enabled = |key: &str| p.bool(key).or_else(|| field(&b, key).as_bool()).unwrap_or(true);
    let profile = field(&b, "DeviceProfile");
    let max_bps = [number("MaxStreamingBitrate"), field(profile, "MaxStreamingBitrate").as_i64(),
        (!u.from.local).then(|| i64::from(app.settings().remote_kbps) * 1000)]
        .into_iter().flatten().filter(|n| *n > 0).min().unwrap_or(0);
    let play_session_id = format!("{:032x}", rand::random::<u128>());
    let token = u.client.token.as_deref().unwrap_or_default();
    let item = Id::decode(&id).ok_or_else(E::not_found)?;
    let id = item.encode();
    let audio = matches!(item, Id::Track(_));
    let live = matches!(item, Id::Channel(_));
    let mut sources = match item {
        Id::Movie(tid) => media_sources_for_video(&app, &u.user, "movie", tid).await?,
        Id::Episode(eid) => media_sources_for_video(&app, &u.user, "episode", eid).await?,
        Id::Recording(rid) => media_sources_for_video(&app, &u.user, "recording", rid).await?,
        Id::Track(kid) => media_sources_for_audio(&app, &u.user, kid).await?,
        Id::Channel(ch) => {
            u.user.live()?;
            let full: String = sqlx::query_scalar("SELECT id FROM channels WHERE id = ? AND stale = 0").bind(ch).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            vec![media_source(json!({ "Protocol": "Http", "Id": full, "Type": "Default", "Container": "ts",
                "IsInfiniteStream": true, "IsRemote": true, "MediaStreams": [] }))]
        }
        _ => return Err(E::not_found()),
    };
    for source in &mut sources {
        let track = number("AudioStreamIndex").filter(|i| *i >= 0);
        let direct = !live && (max_bps == 0 || source["Bitrate"].as_i64().unwrap_or(0) <= max_bps)
            && direct_profile(profile, source, audio, track);
        source["SupportsDirectPlay"] = json!(direct && enabled("EnableDirectPlay"));
        source["SupportsDirectStream"] = json!(direct && enabled("EnableDirectStream"));
        source["SupportsTranscoding"] = json!(enabled("EnableTranscoding"));
        if let Some(url) = source["DirectStreamUrl"].as_str() {
            source["DirectStreamUrl"] = json!(format!("{url}&api_key={token}"));
        }
        if let Some(streams) = source["MediaStreams"].as_array_mut() {
            for stream in streams {
                if let Some(url) = stream["DeliveryUrl"].as_str() {
                    stream["DeliveryUrl"] = json!(format!("{url}?api_key={token}"));
                }
            }
        }
        if !enabled("EnableTranscoding") { continue; }
        let mut url = if audio {
            let rate = if max_bps > 0 { max_bps.clamp(96000, 320000) } else { 320000 };
            format!("/Audio/{id}/stream.mp3?AudioBitrate={rate}")
        } else {
            let playlist = if live { "live" } else { "master" };
            let mut url = format!("/Videos/{id}/{playlist}.m3u8?MediaSourceId={id}");
            if max_bps > 0 { url.push_str(&format!("&VideoBitrate={max_bps}")); }
            if let Some(start) = number("StartTimeTicks") { url.push_str(&format!("&StartTimeTicks={start}")); }
            if let Some(i) = track { url.push_str(&format!("&AudioStreamIndex={i}")); }
            if !enabled("AllowVideoStreamCopy") { url.push_str("&AllowVideoStreamCopy=false"); }
            if !enabled("AllowAudioStreamCopy") { url.push_str("&AllowAudioStreamCopy=false"); }
            url
        };
        url.push_str(&format!("&PlaySessionId={play_session_id}&api_key={token}"));
        source["TranscodingUrl"] = json!(url);
        source["TranscodingSubProtocol"] = json!(if audio { "http" } else { "hls" });
        source["TranscodingContainer"] = json!(if audio { "mp3" } else { "mp4" });
    }
    Ok(Json(json!({ "MediaSources": sources, "PlaySessionId": play_session_id })))
}

/* ---------- Direct Video Stream & Download ---------- */

pub async fn download(State(app): S, u: JfUser, Path(id): Path<String>, req: Request) -> R<Response> {
    u.user.may_download()?;
    serve_video_file(&app, &u.user, &id, req).await
}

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
    let ps_id = p.get("playsessionid").map(str::to_owned).unwrap_or_else(|| random_id(24));
    let playlist = ensure_mako_stream(&app, &u, &id, &ps_id, &p).await?;
    let bw = p.i64("videobitrate").or_else(|| p.i64("maxstreamingbitrate")).unwrap_or(8_000_000).clamp(500_000, 40_000_000);
    let body = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-STREAM-INF:BANDWIDTH={bw}\n{playlist}\n"
    );
    Ok(([(header::CONTENT_TYPE, "application/vnd.apple.mpegurl"), (header::CACHE_CONTROL, "no-store")], body).into_response())
}

pub async fn video_hls_main(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery) -> R<Response> {
    let p = Params::parse(raw.as_deref());
    let ps_id = p.get("playsessionid").map(str::to_owned).unwrap_or_else(|| random_id(24));
    let playlist = ensure_mako_stream(&app, &u, &id, &ps_id, &p).await?;
    // Resolve the media playlist's relative segment paths in its own directory.
    Ok(axum::response::Redirect::temporary(&playlist).into_response())
}

pub async fn video_hls_segment(State(app): S, Path((id, key, file)): Path<(String, String, String)>, req: Request) -> R<Response> {
    let item = Id::decode(&id).ok_or_else(E::not_found)?;
    let real_id = app.jellyfin.sessions.lock().unwrap().get(&key)
        .filter(|s| s.item == item).map(|s| s.mako_id.clone()).ok_or_else(E::not_found)?;
    stream::serve_file(&app, &real_id, &file, req).await
}

async fn ensure_mako_stream(app: &Arc<App>, u: &JfUser, raw_id: &str, ps_id: &str, p: &Params) -> R<String> {
    let item = Id::decode(raw_id).ok_or_else(E::not_found)?;
    let owner = u.user.session;
    let group = if matches!(item, Id::Channel(_)) {
        app.jellyfin.hub.lock().unwrap().live_playback(&u.key(), &item)
    } else { None };
    let requested = p.i64("starttimeticks");
    let previous = app.jellyfin.sessions.lock().unwrap().iter()
        .find(|(_, s)| s.owner == owner && s.play_session.eq_ignore_ascii_case(ps_id))
        .map(|(key, s)| {
            let reuse = s.item == item && s.live.as_ref().is_none_or(|live| {
                group.as_ref().is_none_or(|(clock, _, seek)| Arc::ptr_eq(clock, &live.clock) && *seek == live.seek)
                    && (requested.is_none() || live.requested == requested)
            });
            (s.playlist(key), s.mako_id.clone(), reuse)
        });
    if let Some((path, old, reuse)) = previous {
        if reuse && app.plays.on(&old) { return Ok(path); }
        stream::end(app, &old).await;
    }
    let (kind, item_val) = match &item {
        Id::Movie(tid) => ("movie".into(), json!(tid)),
        Id::Episode(eid) => ("episode".into(), json!(eid)),
        Id::Recording(rid) => ("recording".into(), json!(rid)),
        Id::Channel(ch) => ("channel".into(), json!(ch)),
        _ => return Err(E::not_found()),
    };
    // A channel has no file offset. Ordinary viewers tune in live. A group
    // uses its own clock, even if the joining client requests position zero.
    let (live_clock, start, seek) = match group {
        Some((clock, position, seek)) => (Some(clock), Some(ticks_to_secs(position)), seek),
        None if matches!(item, Id::Channel(_)) => (Some(Arc::default()), None, 0),
        None => (None, Some(ticks_to_secs(requested.unwrap_or(0))), 0),
    };
    let max_bps = p.i64("videobitrate").or_else(|| p.i64("maxstreamingbitrate")).unwrap_or(0);
    let quality = if max_bps > 0 {
        let kbps = max_bps / 1000;
        if kbps <= 1800 { 480 } else if kbps <= 4500 { 720 } else { 1080 }
    } else { 0 };
    let audio = p.usize("audiostreamindex").map(|i| i.saturating_sub(1));
    let mut caps = stream::Caps::default();
    caps.containers = vec!["mp4".into()];
    caps.video = vec!["h264".into()];
    if p.bool("allowaudiostreamcopy") != Some(false) { caps.audio = vec!["aac".into()]; }
    let ask = stream::Ask {
        kind,
        id: item_val,
        live_clock: live_clock.clone(),
        start,
        audio,
        quality,
        max_kbps: max_bps / 1000,
        mode: if p.bool("allowvideostreamcopy") == Some(false) { "transcode" } else { "remux" }.into(),
        caps,
        ..Default::default()
    };
    let Json(res) = stream::play(State(app.clone()), u.user.clone(), u.from, Json(ask)).await?;
    let mako_id = res["id"].as_str().ok_or_else(|| E::bad("Could not start stream."))?.to_string();
    let key = format!("{:032x}", rand::random::<u128>());
    let live = live_clock.map(|clock| super::LivePlayback {
        clock, at: res["start"].as_f64().unwrap_or_default(), requested, seek,
    });
    let session = super::HlsSession { owner, play_session: ps_id.into(), item, mako_id, live };
    let playlist = session.playlist(&key);
    app.jellyfin.sessions.lock().unwrap().insert(key, session);
    Ok(playlist)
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

pub async fn subtitle_stream(State(app): S, u: JfUser, Path((id, _ms, index, _fmt)): Path<(String, String, usize, String)>) -> R<Response> {
    serve_subtitle(&app, &u.user, &id, index).await
}
pub async fn subtitle_stream_pos(State(app): S, u: JfUser, Path((id, _ms, index, _pos, _fmt)): Path<(String, String, usize, String, String)>) -> R<Response> {
    serve_subtitle(&app, &u.user, &id, index).await
}

async fn serve_subtitle(app: &App, u: &User, raw_id: &str, index: usize) -> R<Response> {
    let (kind, id) = match Id::decode(raw_id) {
        Some(Id::Movie(id)) => ("movie", id),
        Some(Id::Episode(id)) => ("episode", id),
        Some(Id::Recording(id)) => ("recording", id),
        _ => return Err(E::not_found()),
    };
    let (file_id, path, _, p) = video_file(app, u, kind, id).await?;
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

/// Who asks for a picture. Many players do so without a sign-in, so at home that is fine, and away the tag from the item's own page opens it.
enum Asks<'a> { Someone(&'a User), Home, Away }
impl<'a> Asks<'a> { fn new(u: &'a JfUserOpt, from: Origin) -> Self { match &u.0 { Some(u) => Asks::Someone(&u.user), None if from.local => Asks::Home, None => Asks::Away } } }

pub async fn item_image(State(app): S, u: JfUserOpt, from: Origin, Path((id, kind)): Path<(String, String)>, RawQuery(raw): RawQuery) -> R<Response> {
    serve_item_image(&app, Asks::new(&u, from), &id, &kind, &Params::parse(raw.as_deref())).await
}
pub async fn item_image_idx(State(app): S, u: JfUserOpt, from: Origin, Path((id, kind, _idx)): Path<(String, String, usize)>, RawQuery(raw): RawQuery) -> R<Response> {
    serve_item_image(&app, Asks::new(&u, from), &id, &kind, &Params::parse(raw.as_deref())).await
}

async fn serve_item_image(app: &App, by: Asks<'_>, raw_id: &str, kind: &str, p: &Params) -> R<Response> {
    let want = p.i64("maxwidth").or_else(|| p.i64("width")).or_else(|| p.i64("fillwidth")).unwrap_or(600).clamp(64, 1920) as u32;
    let k = kind.to_ascii_lowercase();
    let u = match by { Asks::Someone(u) => Some(u), _ => None };
    let sees = |f: fn(&User) -> String| u.map_or("1".to_string(), f);
    let src: Option<String> = match Id::decode(raw_id) {
        Some(Id::Movie(tid) | Id::Series(tid) | Id::Season(tid, _)) => {
            let row: Option<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(&format!("SELECT t.poster, t.backdrop, t.logo FROM titles t WHERE t.id = ? AND {}", sees(User::sees))).bind(tid).fetch_optional(&app.db).await?;
            let Some((poster, backdrop, logo)) = row else { return Err(E::not_found()); };
            match k.as_str() {
                "backdrop" | "thumb" | "art" => backdrop.or(poster),
                "logo" => logo,
                _ => poster.or(backdrop),
            }
        }
        Some(Id::Episode(eid)) => {
            let row: Option<(Option<String>, Option<i64>, Option<String>)> = sqlx::query_as(&format!(
                "SELECT e.still, (SELECT id FROM files WHERE episode_id = e.id ORDER BY size DESC LIMIT 1), t.backdrop FROM episodes e JOIN titles t ON t.id = e.title_id WHERE e.id = ? AND {}", sees(User::sees)
            )).bind(eid).fetch_optional(&app.db).await?;
            let Some((still, file_id, backdrop)) = row else { return Err(E::not_found()); };
            match k.as_str() {
                "backdrop" => backdrop.or(still),
                _ => still.or_else(|| file_id.map(|f| format!("frame:{f}"))).or(backdrop),
            }
        }
        Some(Id::Artist(aid)) => sqlx::query_scalar::<_, Option<String>>(&format!("SELECT m.image FROM music_artists m WHERE m.id = ? AND {}", sees(listen::sees_artist))).bind(aid).fetch_optional(&app.db).await?.flatten(),
        Some(Id::Album(aid)) => sqlx::query_scalar::<_, Option<String>>(&format!("SELECT a.cover FROM albums a WHERE a.id = ? AND {}", sees(listen::sees_album))).bind(aid).fetch_optional(&app.db).await?.flatten(),
        Some(Id::Track(kid)) => sqlx::query_scalar::<_, Option<String>>(&format!("SELECT a.cover FROM tracks k JOIN albums a ON a.id = k.album_id WHERE k.id = ? AND {}", sees(listen::sees_album))).bind(kid).fetch_optional(&app.db).await?.flatten(),
        Some(Id::BoxSet(cid)) => {
            let row: Option<(Option<String>, Option<String>)> = sqlx::query_as(&format!("SELECT c.poster, c.backdrop FROM collections c WHERE c.id = ? AND EXISTS (SELECT 1 FROM titles t WHERE t.set_key = c.key AND {})", sees(User::sees))).bind(cid).fetch_optional(&app.db).await?;
            row.and_then(|(po, ba)| if k == "backdrop" { ba.or(po) } else { po.or(ba) })
        }
        Some(Id::Recording(rid)) => {
            let start: Option<i64> = sqlx::query_scalar("SELECT start FROM recordings WHERE id = ? AND state = 'done'").bind(rid).fetch_optional(&app.db).await?;
            start.map(|s| format!("rec:{rid}.{s}"))
        }
        Some(Id::Channel(ch)) => {
            let logo: Option<String> = sqlx::query_scalar("SELECT logo FROM channels WHERE id = ? AND stale = 0 LIMIT 1").bind(ch).fetch_optional(&app.db).await?;
            let Some(logo) = logo.filter(|l| l.starts_with("http")) else { return Err(E::not_found()); };
            if let Some(u) = u { u.live()?; }
            if !tagged(&by, p, &logo) { return Err(E::not_found()); }
            // Made into a picture of Mako's own and kept, rather than passing on whatever that address answers.
            return Ok(images::send(images::logo_tile(app, &logo).await?, "image/png"));
        }
        _ => None,
    };
    let Some(src) = src.filter(|s| !s.is_empty()) else { return Err(E::not_found()); };
    if !tagged(&by, p, &src) { return Err(E::not_found()); }
    images::render(app, &src, want, u).await
}
/// Whether somebody away from home without a sign-in was given this picture's tag.
fn tagged(by: &Asks, p: &Params, src: &str) -> bool { !matches!(by, Asks::Away) || p.get("tag").is_some_and(|t| t == image_tag(src)) }

pub async fn user_image(State(app): S, u: JfUserOpt, from: Origin, Path(way): Path<Vec<(String, String)>>, RawQuery(raw): RawQuery) -> R<Response> {
    let Some(Id::User(uid)) = way.first().and_then(|w| Id::decode(&w.1)) else { return Err(E::not_found()); };
    let face: Option<String> = sqlx::query_scalar("SELECT face FROM users WHERE id = ?").bind(uid).fetch_optional(&app.db).await?;
    let Some(fid) = face.as_deref().and_then(|f| f.strip_prefix("photo:")) else { return Err(E::not_found()); };
    // As in Mako itself, who has an account here is only shown at home, if the owner wants that.
    if u.0.is_none() && !(from.local && app.settings().show_names) && Params::parse(raw.as_deref()).get("tag").is_none_or(|t| t != image_tag(face.as_deref().unwrap_or(""))) { return Err(E::not_found()); }
    let pic: Vec<u8> = sqlx::query_scalar("SELECT picture FROM faces WHERE id = ?").bind(fid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    Ok(images::send(pic, "image/jpeg"))
}

/* ---------- Playback Reporting & Sessions ---------- */

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct PlayReport {
    #[serde(alias = "ItemId", alias = "itemId")]
    pub(super) item_id: String,
    #[serde(alias = "PositionTicks", alias = "positionTicks")]
    position_ticks: Option<i64>,
    #[serde(alias = "PlaySessionId", alias = "playSessionId")]
    pub(super) play_session_id: Option<String>,
    #[serde(alias = "IsPaused", alias = "isPaused")]
    is_paused: bool,
    #[serde(alias = "IsMuted", alias = "isMuted")]
    is_muted: Option<bool>,
    #[serde(alias = "VolumeLevel", alias = "volumeLevel")]
    volume_level: Option<i32>,
    #[serde(alias = "CanSeek", alias = "canSeek")]
    can_seek: Option<bool>,
    #[serde(alias = "AudioStreamIndex", alias = "audioStreamIndex")]
    audio_stream_index: Option<i32>,
    #[serde(alias = "SubtitleStreamIndex", alias = "subtitleStreamIndex")]
    subtitle_stream_index: Option<i32>,
    #[serde(alias = "PlayMethod", alias = "playMethod")]
    play_method: Option<String>,
    #[serde(alias = "RepeatMode", alias = "repeatMode")]
    repeat_mode: Option<String>,
    #[serde(alias = "PlaybackOrder", alias = "playbackOrder")]
    playback_order: Option<String>,
    #[serde(alias = "NowPlayingQueue", alias = "nowPlayingQueue")]
    pub(super) now_playing_queue: Option<Vec<Value>>,
    #[serde(alias = "PlaylistItemId", alias = "playlistItemId")]
    pub(super) playlist_item_id: Option<String>,
}

impl PlayReport {
    pub(super) fn state(&self) -> Value {
        json!({
            "PositionTicks": self.position_ticks.unwrap_or_default().max(0),
            "IsPaused": self.is_paused,
            "IsMuted": self.is_muted,
            "VolumeLevel": self.volume_level.map(|n| n.clamp(0, 100)),
            "CanSeek": self.can_seek,
            "AudioStreamIndex": self.audio_stream_index,
            "SubtitleStreamIndex": self.subtitle_stream_index,
            "PlayMethod": self.play_method.as_deref().filter(|s| s.len() < 64),
            "RepeatMode": self.repeat_mode.as_deref().filter(|s| s.len() < 64),
            "PlaybackOrder": self.playback_order.as_deref().filter(|s| s.len() < 64)
        })
    }
}

pub async fn playing_ping(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> StatusCode {
    let p = Params::parse(raw.as_deref());
    if let Some(ps) = p.get("playsessionid") && let Some(id) = app.jellyfin.stream_id(u.user.session, ps) {
        stream::keep_alive(&app, &id);
    }
    StatusCode::NO_CONTENT
}

pub async fn playing_start(State(app): S, u: JfUser, body: Option<Json<PlayReport>>) -> R<StatusCode> {
    if let Some(Json(r)) = body {
        save_report(&app, &u, &r, false).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn playing_progress(State(app): S, u: JfUser, body: Option<Json<PlayReport>>) -> R<StatusCode> {
    if let Some(Json(r)) = body {
        save_report(&app, &u, &r, false).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn playing_stopped(State(app): S, u: JfUser, body: Option<Json<PlayReport>>) -> R<StatusCode> {
    if let Some(Json(r)) = body {
        save_report(&app, &u, &r, true).await?;
        if let Some(ps) = &r.play_session_id {
            if let Some(mid) = app.jellyfin.stream_id(u.user.session, ps) {
                stream::end(&app, &mid).await;
            }
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn stop_encodings(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<StatusCode> {
    let p = Params::parse(raw.as_deref());
    if let Some(ps) = p.get("playsessionid") {
        if let Some(mid) = app.jellyfin.stream_id(u.user.session, ps) {
            stream::end(&app, &mid).await;
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn save_report(app: &App, client: &JfUser, r: &PlayReport, stopped: bool) -> R<()> {
    super::sessions::report(app, client, r, stopped).await?;
    let u = &client.user;
    if let Some(ps) = &r.play_session_id && let Some(id) = app.jellyfin.stream_id(u.session, ps) {
        stream::keep_alive(app, &id);
    }
    let Some(pos) = r.position_ticks.map(ticks_to_secs) else { return Ok(()); };
    match Id::decode(&r.item_id) {
        Some(item @ (Id::Movie(_) | Id::Episode(_))) => {
            let (kind, key, filter) = match item {
                Id::Movie(id) => ("movie", id, "t.id = ? AND f.episode_id IS NULL"),
                Id::Episode(id) => ("episode", id, "f.episode_id = ?"),
                _ => unreachable!(),
            };
            let duration: Option<f64> = sqlx::query_scalar(&format!(
                "SELECT COALESCE(f.duration, 0) FROM files f JOIN titles t ON t.id = f.title_id WHERE {filter} AND {} ORDER BY f.size DESC LIMIT 1", u.sees()
            )).bind(key).fetch_optional(&app.db).await?;
            if let Some(dur) = duration.filter(|d| *d > 0.0) { catalog::save_progress(app, u.id, kind, key, pos, dur, None).await?; }
        }
        Some(Id::Track(kid)) if stopped => {
            if let Some(track) = super::items::fetch_track_row(app, u, kid).await?
                && track.duration > 0.0 && pos >= (track.duration / 2.0).min(240.0) {
                sqlx::query("INSERT INTO spins VALUES (?,?,?)").bind(u.id).bind(kid).bind(now()).execute(&app.db).await?;
            }
        }
        _ => {}
    }
    Ok(())
}
