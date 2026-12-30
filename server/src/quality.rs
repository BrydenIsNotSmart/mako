//! How well something plays: what the video is made of, in words every app can show as they are, and what the player
//! says about waiting, dropped pictures and errors.
use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{app::now, probe::{Audio, Probe, Video}};

/* ---------- What the player says ---------- */

/// Counted since the stream began, except for what is true right now: `buffer`, `bandwidth` and the picture.
/// Apps differ in what they can know. Whatever is missing stays None.
#[derive(Clone, Default, Serialize)]
pub struct Heard {
    /// Times it had to wait, and for how many seconds together. The first start and jumps do not count.
    pub stalls: i64, pub stalled: f64, /// Trouble it got over by itself or by starting again
    pub errors: i64, pub startup: Option<f64>, pub dropped: Option<i64>, pub frames: Option<i64>, /// Seconds ready to play
    pub buffer: Option<f64>, /// kbit/s the connection manages
    pub bandwidth: Option<f64>, pub width: Option<i64>, pub height: Option<i64>, pub fps: Option<f64>, pub decoder: Option<String>,
}
impl Heard {
    /// Reads what a player sent. Anything odd is left out: a wrong number must not cost someone their place in a film.
    pub fn read(v: &Value) -> Option<Heard> {
        let v = v.as_object()?;
        let num = |k: &str, max: f64| v.get(k).and_then(Value::as_f64).filter(|x| *x >= 0.0).map(|x| x.min(max));
        let whole = |k: &str, max: f64| num(k, max).map(|x| x as i64);
        Some(Heard {
            stalls: whole("stalls", 1e5).unwrap_or(0), stalled: num("stalled", 1e6).unwrap_or(0.0), errors: whole("errors", 1e4).unwrap_or(0), startup: num("startup", 600.0),
            dropped: whole("dropped", 1e9), frames: whole("frames", 1e9), buffer: num("buffer", 36000.0), bandwidth: num("bandwidth", 1e8), width: whole("width", 1e5), height: whole("height", 1e5), fps: num("fps", 1000.0),
            decoder: v.get("decoder").and_then(Value::as_str).map(|s| s.chars().filter(|c| !c.is_control()).take(80).collect()).filter(|s: &String| !s.is_empty()),
        })
    }
    /// What went wrong since `was`.
    fn news(&self, was: &Heard) -> Vec<(&'static str, f64)> {
        let mut out = vec![];
        if self.stalls > was.stalls { out.push(("wait", (self.stalled - was.stalled).max(0.0))); }
        let (lost, shown) = (self.dropped.unwrap_or(0) - was.dropped.unwrap_or(0), self.frames.unwrap_or(0) - was.frames.unwrap_or(0));
        // One picture now and then is normal and nobody sees it.
        if lost >= 5 && lost * 100 >= shown { out.push(("drop", lost as f64)); }
        if self.errors > was.errors { out.push(("error", (self.errors - was.errors) as f64)); }
        out
    }
}

/// Something that went wrong, when, and at which place in the film. `kind` is wait, drop, error or source.
#[derive(Clone, Serialize, Deserialize)]
pub struct Event { pub t: i64, pub at: f64, pub kind: String, pub n: f64 }
/// One stream's rate and the player's reserve at one moment.
#[derive(Clone, Copy, Serialize)]
pub struct Point { pub t: i64, pub kbps: u64, pub buffer: Option<f64> }
const EVENTS: usize = 60;
const POINTS: usize = 120;

#[derive(Default)]
pub struct Diary { pub heard: Option<Heard>, pub events: Vec<Event>, pub past: VecDeque<Point>, /// How often the channel's own connection had dropped when last looked at
    source: Option<u64> }
impl Diary {
    pub fn note(&mut self, h: Heard, at: f64) {
        let none = Heard::default(); let was = self.heard.as_ref().unwrap_or(&none);
        // Still the same wait: that is one thing that happened, not one for every time the player says so.
        if h.stalls == was.stalls && h.stalled > was.stalled && let Some(e) = self.events.iter_mut().rev().find(|e| e.kind == "wait") { e.n = ((e.n + h.stalled - was.stalled) * 10.0).round() / 10.0; }
        for (kind, n) in h.news(was) { self.event(kind, at, n); }
        self.heard = Some(h);
    }
    /// The channel came in again after `drops` interruptions since it was tuned.
    pub fn source(&mut self, drops: u64, at: f64) { let was = *self.source.get_or_insert(drops); if drops > was { self.source = Some(drops); self.event("source", at, (drops - was) as f64); } }
    fn event(&mut self, kind: &str, at: f64, n: f64) { self.events.push(Event { t: now(), at, kind: kind.into(), n: (n * 10.0).round() / 10.0 }); keep_last(&mut self.events); }
    pub fn point(&mut self, kbps: u64) { if self.past.len() == POINTS { self.past.pop_front(); } self.past.push_back(Point { t: now(), kbps, buffer: self.heard.as_ref().and_then(|h| h.buffer) }); }
}
pub fn keep_last(v: &mut Vec<Event>) { if v.len() > EVENTS { v.drain(..v.len() - EVENTS); } }

/* ---------- What it is made of ---------- */

pub fn codec(c: &str) -> String {
    match c { "h264" => "H.264", "hevc" => "HEVC", "mpeg2video" => "MPEG-2", "mpeg1video" => "MPEG-1", "mpeg4" => "MPEG-4", "av1" => "AV1", "vp9" => "VP9", "vp8" => "VP8", "vc1" => "VC-1", "wmv3" => "WMV",
        "aac" => "AAC", "ac3" => "Dolby Digital", "eac3" => "Dolby Digital Plus", "truehd" => "Dolby TrueHD", "dts" => "DTS", "mp3" => "MP3", "mp2" => "MP2", "flac" => "FLAC", "opus" => "Opus", "vorbis" => "Vorbis", "alac" => "ALAC",
        x if x.starts_with("pcm") => "PCM", x => return x.to_uppercase() }.into()
}
fn channels(n: i64) -> String { match n { 1 => "mono".into(), 2 => "stereo".into(), 6 => "5.1".into(), 7 => "6.1".into(), 8 => "7.1".into(), n => format!("{n} channels") } }
fn container(p: &Probe, ext: &str) -> String {
    let f = &p.format;
    if f.contains("mp4") { if ext == "mov" { "MOV" } else { "MP4" }.into() } else if f.contains("matroska") { if ext == "webm" { "WebM" } else { "MKV" }.into() } else if f.contains("mpegts") { "MPEG-TS".into() } else { f.split(',').next().unwrap_or("").to_uppercase() }
}
fn video(v: &Video) -> String {
    let mut s = codec(&v.codec);
    if !v.profile.is_empty() && !v.profile.eq_ignore_ascii_case("unknown") { s += &format!(" {}", v.profile); }
    let level = match v.codec.as_str() { "h264" if v.level >= 9 => v.level as f64 / 10.0, "hevc" if v.level >= 30 => v.level as f64 / 30.0, _ => 0.0 };
    if level > 0.0 { s += &format!(", level {level:.1}"); }
    s
}
/// "23.976", "25"
fn rate(fps: f64) -> String { format!("{fps:.3}").trim_end_matches('0').trim_end_matches('.').to_string() }
fn picture(v: &Video) -> String {
    let mut s = format!("{} × {}", v.width, v.height);
    if v.fps > 0.0 { s += &format!(", {} fps", rate(v.fps)); }
    if v.bits > 8 { s += &format!(", {}-bit", v.bits); }
    if v.hdr { s += if v.hlg { ", HDR (HLG)" } else { ", HDR" }; }
    if v.interlaced { s += ", interlaced"; }
    s
}
fn audio(a: &Audio) -> String { format!("{} {}", codec(&a.codec), channels(a.channels)) }
pub fn mbps(kbps: i64) -> String { if kbps < 1000 { format!("{kbps} kbps") } else { format!("{:.1} Mbps", kbps as f64 / 1000.0).replace(".0 ", " ") } }

/// What leaves the server for one stream.
pub enum Sent<'a> { File, /// Same picture, new wrapping
    Same { ts: bool, sound: Sound }, Made { ts: bool, sound: Sound, w: i64, h: i64, kbps: i64, flat: bool, reduced: Option<u32>, encoder: &'a str } }
#[derive(Clone, Copy)]
pub enum Sound { None, Same, Made { channels: i64 } }
/// Everything about the source and what is made of it. Kept in the history as well, so words here may still be read in a year.
pub fn facts(p: &Probe, ext: &str, track: Option<usize>, sent: Sent<'_>, why: &str) -> Value {
    let v = p.video.as_ref(); let a = track.and_then(|i| p.audio.get(i));
    let sound = |s: Sound| match s { Sound::None => String::new(), Sound::Same => "Unchanged".into(), Sound::Made { channels: n } => format!("AAC {}, {} kbps", channels(n), if n > 2 { 384 } else { 192 }) };
    let wrap = |ts: bool| if ts { "HLS, MPEG-TS" } else { "HLS, MP4" };
    let out = match sent {
        Sent::File => json!({ "container": "The file itself", "video": "Unchanged", "audio": if a.is_some() { "Unchanged" } else { "" }, "encoder": "" }),
        Sent::Same { ts, sound: s } => json!({ "container": wrap(ts), "video": "Unchanged", "audio": sound(s), "encoder": "" }),
        Sent::Made { ts, sound: s, w, h, kbps, flat, reduced, encoder } => {
            let rate = reduced.map(|r| format!(", {r} fps (Auto)")).unwrap_or_default();
            json!({ "container": wrap(ts), "video": format!("H.264, {w} × {h}{rate}, up to {}{}", mbps(kbps), if flat { ", HDR turned into normal colors" } else { "" }), "audio": sound(s), "encoder": encoder })
        }
    };
    json!({ "why": why, "codec": v.map(|v| codec(&v.codec)), "height": v.map(|v| v.height), "sent": out,
        "source": { "container": container(p, ext), "video": v.map(video).unwrap_or_default(), "picture": v.map(picture).unwrap_or_default(), "kbps": p.kbps, "audio": a.map(audio).unwrap_or_default() } })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn says_what_it_is() {
        let p = Probe { format: "matroska,webm".into(), kbps: 18_400, video: Some(Video { codec: "hevc".into(), width: 3840, height: 1600, bits: 10, hdr: true, fps: 24000.0 / 1001.0, level: 153, profile: "Main 10".into(), ..Default::default() }), audio: vec![Audio { codec: "truehd".into(), channels: 8, ..Default::default() }], ..Default::default() };
        let f = facts(&p, "mkv", Some(0), Sent::Made { ts: false, sound: Sound::Made { channels: 2 }, w: 1920, h: 800, kbps: 12_000, flat: true, reduced: None, encoder: "VAAPI" }, "x");
        assert_eq!(f["source"], json!({ "container": "MKV", "video": "HEVC Main 10, level 5.1", "picture": "3840 × 1600, 23.976 fps, 10-bit, HDR", "kbps": 18_400, "audio": "Dolby TrueHD 7.1" }));
        assert_eq!(f["sent"], json!({ "container": "HLS, MP4", "video": "H.264, 1920 × 800, up to 12 Mbps, HDR turned into normal colors", "audio": "AAC stereo, 192 kbps", "encoder": "VAAPI" }));
        let r = facts(&p, "mkv", Some(0), Sent::Made { ts: false, sound: Sound::Made { channels: 2 }, w: 1920, h: 1080, kbps: 12_000, flat: true, reduced: Some(30), encoder: "Processor only" }, "x");
        assert_eq!(r["sent"]["video"], json!("H.264, 1920 × 1080, 30 fps (Auto), up to 12 Mbps, HDR turned into normal colors"));
        // A file nobody could read much about still gives an answer.
        assert_eq!(facts(&Probe::default(), "", Some(3), Sent::File, "")["source"]["video"], "");
    }
    #[test] fn reads_what_players_send() {
        let h = Heard::read(&json!({ "stalls": 2, "stalled": 3.5, "dropped": -4, "frames": "many", "buffer": 12.25, "decoder": "c2.x\n", "width": 1e99 })).unwrap();
        assert_eq!((h.stalls, h.stalled, h.dropped, h.frames, h.buffer, h.width, h.decoder.as_deref()), (2, 3.5, None, None, Some(12.25), Some(100_000), Some("c2.x")));
        assert!(Heard::read(&json!([1])).is_none() && Heard::read(&Value::Null).is_none());
    }
    #[test] fn keeps_a_diary() {
        let mut d = Diary::default(); let h = |stalls, stalled, dropped, frames| Heard { stalls, stalled, dropped: Some(dropped), frames: Some(frames), ..Default::default() };
        d.note(h(0, 0.0, 3, 240), 10.0); assert!(d.events.is_empty());
        d.note(h(1, 2.44, 4, 480), 20.0); d.note(h(1, 2.44, 40, 700), 30.0);
        // Still waiting: no new one, but longer.
        d.note(h(1, 9.0, 40, 700), 30.0);
        d.source(4, 0.0); d.source(4, 0.0); d.source(5, 31.0);
        assert_eq!(d.events.iter().map(|e| (e.kind.as_str(), e.at, e.n)).collect::<Vec<_>>(), [("wait", 20.0, 9.0), ("drop", 30.0, 36.0), ("source", 31.0, 1.0)]);
        for _ in 0..100 { d.event("error", 0.0, 1.0); } assert_eq!(d.events.len(), EVENTS);
    }
}
