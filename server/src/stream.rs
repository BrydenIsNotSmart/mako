//! Playback. A client says what it can decode and gets the cheapest thing that works:
//! the file itself, a repackaged copy, or a transcode. The last two are HLS made by ffmpeg.
use std::{collections::{HashMap, VecDeque}, path::{Path, PathBuf}, process::Stdio, sync::{Arc, Mutex, OnceLock, atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed}}, time::{Duration, Instant}};

use axum::{Json, body::Body, extract::{Path as P, Request, State}, http::{StatusCode, header}, response::{IntoResponse, Response}};
use serde::{Deserialize, Serialize};
use futures::StreamExt;
use serde_json::{Value, json};
use tokio::{io::AsyncWriteExt, process::{Child, ChildStdin, Command}};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::{app::{App, E, R, S, now, random_id, sha}, auth::{Admin, Origin, User}, catalog, extras, insight, playlists, subtitles as online, probe::{Probe, Video}, quality::{self, Diary, Heard, Sent, Sound}, tuner::{self, Hold, Mark, Reader, Why}};

const SEG: f64 = 2.0;
// Two opening pieces still clear the reload interval and the 1.5 second safety margin.
const VOD_OPEN: f64 = 1.6;
pub const LIVE_SEG: f64 = 2.0;
// Open at 1.30 s. Publish at 2.15 s and every second thereafter, just ahead of each reload.
const OPEN_SEG: f64 = 0.65;
const OPEN_BUFFER: f64 = 1.2; // two pieces, allowing for frame rounding
/// Pictures right after the first keyframe can belong before it, and are made from ones that are not there. Copied along, they are a flash of
/// broken picture wherever somebody starts or skips to, on times that make no sense.
pub const CLEAN: &str = "noise=drop=lt(pts\\,startpts)*lt(n\\,100)*gt(pts\\,nopts)";
/// A live conversion stops working this far ahead of the person furthest along.
const LIVE_AHEAD: f64 = 120.0;
/// What a live stream keeps behind the person furthest back. Anything older is still in the tuner's buffer.
const LIVE_BEHIND: f64 = 600.0;
/// A Roku that finds a long list starts near its end, three pieces before it. It gets no more than that at first, and the rest once it is playing.
/// With one more, films with long pieces began ten seconds in.
const FEW: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub enum Hw { Off, Vaapi(String), Vulkan(String), Nvenc, Qsv, VideoToolbox, /// VAAPI or NVENC, with the card working out HDR colours too. Only for videos it can read itself.
    Tone(Box<Hw>) }
impl Hw { pub fn label(&self) -> &'static str { match self { Hw::Off => "Processor only", Hw::Vaapi(_) => "VAAPI", Hw::Vulkan(_) => "Vulkan", Hw::Nvenc => "NVIDIA NVENC", Hw::Qsv => "Intel Quick Sync", Hw::VideoToolbox => "VideoToolbox", Hw::Tone(h) => h.label() } } }

#[derive(Default)]
pub struct Plays { vulkan: Mutex<Option<String>>, /// Whether the card turned a test picture into the right colours
    tone: std::sync::atomic::AtomicBool, map: Mutex<HashMap<String, Arc<Play>>>, hw: Mutex<Option<Hw>>, /// Whether the graphics card also reads AV1. Older ones do not, and ffmpeg gives up instead of using the processor.
    av1: std::sync::atomic::AtomicBool, /// Streams the owner stopped on a device, until when and why: players try again by themselves
    halted: Mutex<HashMap<(i64, String, String), (i64, String)>>, /// What is being started right now: its number, whose device, and whether it is converted
    starting: Mutex<Vec<(u64, i64, bool)>> }
/// A place in line while something starts, which takes seconds. Many at once would otherwise all find that there is room.
struct Turn<'a>(&'a Plays, u64);
impl Plays {
    fn turn(&self, u: &User) -> R<Turn<'_>> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let mut s = self.starting.lock().unwrap(); let id = NEXT.fetch_add(1, Relaxed);
        if s.iter().filter(|x| x.1 == u.session).count() >= 6 { return Err(E(StatusCode::TOO_MANY_REQUESTS, "This device is starting too many videos at once.".into())); }
        s.push((id, u.session, false)); Ok(Turn(self, id))
    }
}
impl Drop for Turn<'_> { fn drop(&mut self) { self.0.starting.lock().unwrap().retain(|x| x.0 != self.1); } }
pub struct Play {
    pub id: String, user: i64, session: i64, name: String, device_local: bool, pub kind: String, item: String, item_id: i64, label: String, art: Option<String>, mode: &'static str,
    source: Option<Source>, stream: Option<Arc<Stream>>, duration: f64, /// Where the names begin
    over: Option<f64>, started: i64, state: Mutex<Seen>, /// The last piece this player asked for
    seg: AtomicUsize, /// When the playlist was first asked for
    opened: OnceLock<Instant>, /// The app carries on by itself after a silence, see Segs::playlist
    keen: bool, /// Has watched up to where this begins, and wants none of it again
    seen: bool, /// Starts with a short list, see FEW
    few: bool, note: Note, /// What it is made of, its file ending and the sound that was picked
    probe: Probe, ext: String, track: Option<usize>, diary: Mutex<Diary>,
}
/// For the owner: on what, why it is converted, and what goes into the history.
struct Note { device: String, platform: String, hue: i64, face: String, title: String, sub: String, title_id: Option<i64>, why: &'static str, bytes: AtomicU64, before: AtomicU64, kbps: AtomicU64, log: tokio::sync::Mutex<Log> }
struct Log { row: Option<insight::Row>, secs: f64, last: Instant, /// How many events and waits are written down already
    told: (usize, i64) }
impl Note {
    fn new(u: &User, title: &str, sub: &str, title_id: Option<i64>, why: &'static str) -> Note { Note { device: u.device.clone(), platform: u.platform.clone(), hue: u.hue, face: u.face.clone(), title: title.into(), sub: sub.into(), title_id, why, bytes: Default::default(), before: Default::default(), kbps: Default::default(), log: tokio::sync::Mutex::new(Log { row: None, secs: 0.0, last: Instant::now(), told: (0, 0) }) } }
}
#[derive(Clone)]
struct Source { path: PathBuf, probe: Probe, sides: Vec<Side>, /// Where its scrub pictures are
    previews: i64 }
struct Seen { at: i64, position: f64, paused: bool }
/// One ffmpeg and the folder it writes to.
pub struct Stream { dir: PathBuf, job: Job, child: tokio::sync::Mutex<Option<Child>>, recovery: tokio::sync::Mutex<()>, run: Mutex<Run>, live: Option<Air> }
/// Whoever asked for it can be gone before it is written down anywhere, and then nobody else would clean up.
impl Drop for Stream { fn drop(&mut self) { if let Some(c) = self.child.get_mut() { let _ = c.start_kill(); } let _ = std::fs::remove_dir_all(&self.dir); } }
struct Run { stopped: bool, asked: usize, encoder: Hw, reduced: Option<u32>, gone: bool, /// Seconds made that nobody has asked for yet
    ahead: f64 }
/// The live half of a stream: fed from a tuner's buffer and shared by everyone watching in the same format around the same moment.
struct Air { key: String, hold: Mutex<Option<Hold>>, from: Mark, updates: tokio::sync::watch::Sender<bool>, segs: Mutex<Segs> }
#[derive(Clone, Copy)]
struct Seg { n: usize, t: f64, len: f64 }
struct Segs { fast: bool, list: VecDeque<Seg>, next: usize, end: f64, longest: f64, over: bool }
impl Segs {
    /// Reads what ffmpeg has finished since the last look.
    fn collect(&mut self, playlist: &str) {
        let mut len = None;
        for l in playlist.lines() {
            if let Some(d) = l.strip_prefix("#EXTINF:") { len = d.trim_end_matches(',').parse::<f64>().ok(); }
            else if let (Some(n), Some(d)) = (l.strip_suffix(".m4s").or(l.strip_suffix(".ts")).and_then(|n| n.parse::<usize>().ok()), len) {
                len = None; if n < self.next { continue; }
                self.list.push_back(Seg { n, t: self.end, len: d }); self.next = n + 1; self.end += d; self.longest = self.longest.max(d);
            } else if l == "#EXT-X-ENDLIST" { self.over = true; }
        }
    }
    fn at(&self, t: f64) -> usize { let i = self.list.partition_point(|s| s.t <= t); self.list.get(i.saturating_sub(1)).map(|s| s.n).unwrap_or(0) }
    fn time(&self, n: usize) -> f64 { self.list.get(n.saturating_sub(self.list.front().map(|s| s.n).unwrap_or(0))).map(|s| s.t).unwrap_or(self.end) }
    /// Where in the list to begin for `at`. Can be one past the end: the piece that is to come.
    fn first(&self, at: f64, seen: bool) -> usize { let i = self.list.partition_point(|s| s.t + s.len <= at); if seen && self.list.get(i).is_some_and(|s| at - s.t > s.len / 2.0) { i + 1 } else { i } }
    /// Whether somebody who carries on at `at` has something new to see, and on a Roku (`ts`) enough not to run dry again right away.
    fn fresh(&self, at: f64, ts: bool, seen: bool) -> bool {
        if ts && seen { self.list.get(self.first(at, true)).is_some_and(|s| self.end - s.t >= 4.0) }
        else if self.fast && !seen && self.longest < 1.5 { self.end - at >= OPEN_BUFFER }
        else if self.fast && seen { self.end - at >= 3.0 }
        else { self.end - at > 1.5 }
    }
    fn buffered(&self, from: f64) -> bool {
        if self.over { return !self.list.is_empty(); }
        if self.fast && self.longest < 1.5 { self.list.len() >= 2 && self.end - from >= OPEN_BUFFER }
        else { self.end - from >= 3.0 }
    }
    fn covers(&self, t: f64) -> bool { !self.over && self.list.front().map(|s| s.t).unwrap_or(self.end) <= t + 1.0 && t <= self.end + 4.0 }
    /// The longest piece is told in whole seconds, rounded the way the HLS rules say. Players wait that long before they look again: told 3 for pieces
    /// of 2.002 s, they found the news so late that a channel stood still for a second shortly after it was opened.
    /// But they also give up after three and a half times that, and an app that is not `keen` would then show the last pieces again. It keeps the longer time.
    /// For a Roku (`ts`) the list begins at the moment that was asked for, because it ignores the hint about where to start.
    /// For somebody who has `seen` everything up to there, it is the piece that begins nearest, so that as little as possible comes twice.
    fn playlist(&self, at: Option<f64>, seen: bool, ts: bool, few: bool, keen: bool) -> String {
        use std::fmt::Write;
        let skip = if ts { self.first(at.unwrap_or(0.0), seen).min(self.list.len().saturating_sub(1)) } else { 0 };
        let Some(f) = self.list.get(skip) else { return String::new() };
        let mut p = format!("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{}\n#EXT-X-MEDIA-SEQUENCE:{}\n#EXT-X-INDEPENDENT-SEGMENTS\n", if self.fast { self.longest.round().max(1.0) } else if keen { self.longest.round().max(LIVE_SEG) } else { self.longest.ceil().max(LIVE_SEG) }, f.n);
        if let Some(t) = at.filter(|_| !ts) { let last = self.list.back().unwrap().t; let _ = writeln!(p, "#EXT-X-START:TIME-OFFSET={:.3},PRECISE=YES", (t.min(last) - f.t).max(0.0)); }
        // Players read this back to learn which moment they are showing.
        let when = chrono::DateTime::from_timestamp_millis((f.t * 1000.0) as i64).unwrap_or_default().format("%Y-%m-%dT%H:%M:%S%.3fZ");
        if !ts { p += "#EXT-X-MAP:URI=\"init.mp4\"\n"; }
        let _ = writeln!(p, "#EXT-X-PROGRAM-DATE-TIME:{when}");
        let ext = if ts { "ts" } else { "m4s" };
        for s in self.list.iter().skip(skip).take(if few { FEW } else { usize::MAX }) { let _ = write!(p, "#EXTINF:{:.6},\n{:06}.{ext}\n", s.len, s.n); }
        if self.over && !few { p += "#EXT-X-ENDLIST\n"; }
        p
    }
}

/// Which table turns the colours into ones every screen shows.
#[derive(Clone, Copy, PartialEq)]
enum Hdr { No, Pq, Hlg, /// Dolby Vision without a picture for other screens. Its three planes are not brightness and color.
    Dolby }
impl Hdr { fn of(v: &crate::probe::Video) -> Hdr { if v.dolby == 5 { Hdr::Dolby } else if !v.hdr { Hdr::No } else if v.hlg { Hdr::Hlg } else { Hdr::Pq } } }
#[derive(Clone)]
enum Vid { Copy { tag: Option<&'static str>, /// Profile 7 needs its second layer removed. Single-layer profiles can retain the configuration record.
    dolby: i64 }, Encode { w: i64, h: i64, kbps: i64, hdr: Hdr, /// What to call its colors, when it does not say so itself. Made smaller, it would be taken for the other kind.
    name: Option<&'static str>, deint: bool, /// 60 pictures a second from an interlaced 30, as a TV shows them, when a graphics card does the work
    fluid: bool, /// Has to be turned upright, or is AV1 on a graphics card that cannot read it
    slow: bool, /// The subtitle to draw in, and how wide the film was before scaling
    burn: Option<(usize, i64)> } }
#[derive(Clone)]
struct Job { uhd: bool, auto: bool, fps: f64, input: Vec<String>, src: String, seek: Option<Seek>, /// How far into the stream the player begins, because copied video starts on a keyframe
    lead: f64, video: Vid, audio: Option<usize>, copy_audio: bool, /// AAC as TV sends it, which MP4 does not take
    adts: bool, surround: bool, live: bool, /// MPEG-TS pieces: Roku cannot play fMP4 with picture and sound together
    ts: bool, /// One file to take along instead of a stream, and where to write how far it is
    whole: Option<(PathBuf, PathBuf)> }

impl Job {
    // Remuxed keyframes belong to the source. Roku uses its own playlist and buffer rules.
    fn fast_vod(&self) -> bool { !self.live && !self.ts && self.whole.is_none() && matches!(self.video, Vid::Encode { .. }) }
    // VAAPI and software tone mapping both run the 3D LUT on the host, and high-frame-rate UHD
    // software decoding is also heavy. Short opening pieces keep startup under two seconds.
    fn short_open(&self, hw: &Hw) -> bool {
        self.fast_vod() && matches!(hw, Hw::Off | Hw::Vaapi(_) | Hw::Tone(_))
            && matches!(self.video, Vid::Encode { deint: false, burn: None, .. })
            && (matches!(self.video, Vid::Encode { hdr: Hdr::Pq | Hdr::Hlg | Hdr::Dolby, .. })
                || (*hw == Hw::Off && self.uhd && self.fps >= 50.0))
    }
    fn reduced_rate(&self) -> Option<(u32, &'static str)> {
        if (59.9..=60.1).contains(&self.fps) {
            Some((30, if self.fps < 59.97 { "30000/1001" } else { "30" }))
        } else if (49.9..=50.1).contains(&self.fps) {
            Some((25, "25"))
        } else {
            None
        }
    }
    fn can_reduce_rate(&self, hw: &Hw) -> bool {
        self.auto && self.uhd && *hw == Hw::Off && self.short_open(hw) && self.reduced_rate().is_some()
    }
    fn fast_live(&self) -> bool { self.live && !self.ts && matches!(self.video, Vid::Encode { .. }) }
}

/// Where to start: ffmpeg goes to `from`, and what lies before `from + cut` is left out.
#[derive(Clone, Copy)]
struct Seek { from: f64, cut: f64, /// To the picture, for conversions. Copies begin at a keyframe.
    exact: bool }

impl Plays {
    fn get(&self, id: &str) -> R<Arc<Play>> { self.map.lock().unwrap().get(id).cloned().ok_or(E(StatusCode::GONE, "This stream has ended.".into())) }
    pub fn hw(&self) -> Hw { self.hw.lock().unwrap().clone().unwrap_or(Hw::Off) }
    /// Give even a direct stream time to fill its first buffer.
    pub fn busy(&self) -> bool { !self.starting.lock().unwrap().is_empty() || self.map.lock().unwrap().values().any(|p| p.mode == "transcode" || p.started > now() - 10) }
    pub fn converting(&self) -> bool { self.all().iter().any(|p| p.mode == "transcode") }
    pub fn on(&self, id: &str) -> bool { self.map.lock().unwrap().contains_key(id) }
    fn all(&self) -> Vec<Arc<Play>> { self.map.lock().unwrap().values().cloned().collect() }
    /// Adds someone to a live stream that already has the moment they want. Done under one lock, so the stream cannot end in between.
    fn join(&self, key: &str, at: f64, make: impl FnOnce(Arc<Stream>, usize) -> Play) -> bool {
        let mut m = self.map.lock().unwrap();
        let Some(s) = m.values().filter_map(|p| p.stream.as_ref()).find(|s| s.live.as_ref().is_some_and(|l| l.key == key && l.segs.lock().unwrap().covers(at)) && !s.run.lock().unwrap().gone).cloned() else { return false };
        let n = s.live.as_ref().unwrap().segs.lock().unwrap().at(at);
        let p = make(s, n); m.insert(p.id.clone(), Arc::new(p)); true
    }
    pub(crate) fn live_source(&self, session: i64, channel: &str) -> Option<Arc<tuner::Tuner>> {
        self.all().into_iter().find(|p| p.session == session && p.kind == "channel" && p.item == channel)?.tuner()
    }
    pub fn watching(&self, channel: &str) -> usize { self.map.lock().unwrap().values().filter(|p| p.kind == "channel" && p.item == channel).count() }
}

/// Working out HDR colours for every pixel is far too slow for 4K, so it happens once, for a table ffmpeg looks them up in.
/// Bright scenes are rolled off (Hable) from 1000 nits, the most that nearly all films use.
fn table(kind: Hdr) -> String {
    use std::fmt::Write;
    const N: usize = 33; const PEAK: f64 = 10.0;
    let pq = |e: f64| { let p = e.powf(32.0 / 2523.0); ((p - 0.8359375).max(0.0) / (18.8515625 - 18.6875 * p)).powf(16384.0 / 2610.0) * 100.0 };
    let film = |x: f64| (x * (x * 0.15 + 0.05) + 0.004) / (x * (x * 0.15 + 0.5) + 0.06) - 0.02 / 0.3;
    let scene = |e: f64| if e <= 0.5 { e * e / 3.0 } else { (((e - 0.55991073) / 0.17883277).exp() + 0.28466892) / 12.0 };
    // Dolby's own numbers: from its planes to the three kinds of cones in the eye, and from there to red, green and blue.
    let dolby = |[i, p, t]: [f64; 3]| {
        let (p, t) = (p - 0.5, t - 0.5);
        let l = [i + 0.097534 * p + 0.205200 * t, i - 0.113892 * p + 0.133179 * t, i + 0.032593 * p - 0.676880 * t].map(|x| pq(x.clamp(0.0, 1.0)));
        let s = l[0] + l[1] + l[2]; let l = l.map(|x| x * 1.063843 - s * 0.021301);
        [3.06441879 * l[0] - 2.16597676 * l[1] + 0.10155818 * l[2], -0.65612108 * l[0] + 1.78554118 * l[1] - 0.12943749 * l[2], 0.01736321 * l[0] - 0.04725154 * l[1] + 1.03004253 * l[2]]
    };
    let mut out = format!("LUT_3D_SIZE {N}\n");
    for i in 0..N * N * N {
        let e = [i % N, i / N % N, i / N / N].map(|x| x as f64 / (N - 1) as f64);
        let [r, g, b] = match kind { Hdr::Hlg => { let l = e.map(scene); let y = (0.2627 * l[0] + 0.678 * l[1] + 0.0593 * l[2]).powf(0.2); l.map(|x| x * y * PEAK) } Hdr::Dolby => dolby(e), _ => e.map(pq) };
        let c = [1.6605 * r - 0.5876 * g - 0.0728 * b, -0.1246 * r + 1.1329 * g - 0.0083 * b, -0.0182 * r - 0.1006 * g + 1.1187 * b];
        let top = c.iter().fold(1e-6f64, |a, x| a.max(*x)); let k = film(top.min(PEAK)) / film(PEAK) / top;
        let [r, g, b] = c.map(|x| (x * k).clamp(0.0, 1.0).powf(1.0 / 2.4));
        let _ = writeln!(out, "{r:.5} {g:.5} {b:.5}");
    }
    out
}
pub fn tables(cache: &Path) -> std::io::Result<()> { for (n, k) in [("pq", Hdr::Pq), ("hlg", Hdr::Hlg), ("dolby", Hdr::Dolby)] { std::fs::write(cache.join(format!("{n}.cube")), table(k))?; } Ok(()) }

/// Tries each encoder on a tiny clip; a driver that is listed but broken does not count.
pub async fn detect(app: &App) {
    let want = app.settings().hardware;
    let mut tries: Vec<Hw> = vec![];
    if want == "auto" || want == "nvenc" { tries.push(Hw::Nvenc); }
    if want == "auto" || want == "vaapi" { for n in 128..132 { let d = format!("/dev/dri/renderD{n}"); if Path::new(&d).exists() { tries.push(Hw::Vaapi(d)); } } }
    if want == "auto" || want == "qsv" { tries.push(Hw::Qsv); }
    if want == "auto" || want == "videotoolbox" { tries.push(Hw::VideoToolbox); }
    let mut found = Hw::Off;
    for hw in tries {
        let mut c = Command::new(&app.cfg.ffmpeg);
        c.args(["-v", "error", "-nostdin"]);
        if let Hw::Vaapi(d) = &hw { c.args(["-vaapi_device", d]); }
        c.args(["-f", "lavfi", "-i", "testsrc2=s=640x360:d=0.3"]);
        if matches!(hw, Hw::Vaapi(_)) { c.args(["-vf", "format=nv12,hwupload"]); }
        c.args(["-c:v", encoder(&hw), "-bf", "0", "-f", "null", "-"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
        if tokio::time::timeout(Duration::from_secs(10), c.status()).await.is_ok_and(|r| r.is_ok_and(|s| s.success())) { found = hw; break; }
    }
    tracing::info!("video encoding: {}", found.label());
    app.plays.av1.store(found != Hw::Off && reads_av1(app, &found).await, Relaxed);
    *app.plays.hw.lock().unwrap() = Some(found.clone());
    let tone = tones(app, &found).await;
    app.plays.tone.store(tone, Relaxed);
    if found != Hw::Off { tracing::info!("HDR colours: {}", if tone { "graphics card" } else { "processor" }); }
    let device = match found {
        Hw::Vaapi(d) if want == "auto" && supports_vulkan(app, &d).await => Some(d),
        _ => None,
    };
    *app.plays.vulkan.lock().unwrap() = device;
}

const SDR: &str = "colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=tv";
const NO_HDR_NOTES: &str = "sidedata=delete:type=MASTERING_DISPLAY_METADATA,sidedata=delete:type=CONTENT_LIGHT_LEVEL,sidedata=delete:type=DOVI_RPU_BUFFER,sidedata=delete:type=DOVI_METADATA";
/// What opens the card for both its video engine and its colours.
fn tone_devices(hw: &Hw) -> Option<[String; 6]> {
    let (card, vulkan) = match hw {
        Hw::Vaapi(d) => (format!("vaapi=gpu:{d}"), "vulkan=vk@gpu"),
        // NVIDIA's driver gives nothing but black pictures when Vulkan is derived from CUDA, and reports no error.
        Hw::Nvenc => ("cuda=gpu".into(), "vulkan=vk:NVIDIA"),
        _ => return None,
    };
    Some(["-init_hw_device".into(), card, "-init_hw_device".into(), vulkan.into(), "-filter_hw_device".into(), "vk".into()])
}
/// Shrunken HDR pictures go in and ordinary ones come out, both in normal memory: handing them over inside the card fails with many drivers.
fn tone_filter() -> String { format!("format=p010le,hwupload,libplacebo=format=nv12:{SDR}:peak_detect=0:apply_dolbyvision=0,hwdownload,format=nv12,{NO_HDR_NOTES}") }
/// Lets the card turn a few HDR pictures into ordinary ones and looks at the result, because a broken driver can report success over a black picture.
async fn tones(app: &App, hw: &Hw) -> bool {
    let Some(devices) = tone_devices(hw) else { return false };
    let mut c = Command::new(&app.cfg.ffmpeg);
    // From black to white, as a strip of 64 pixels.
    c.args(["-v", "error", "-nostdin"]).args(devices).args(["-f", "lavfi", "-i", "color=black:s=640x360:d=0.2:r=25,format=yuv420p10le,geq=lum='64+876*X/W':cb=512:cr=512,setparams=colorspace=bt2020nc:color_primaries=bt2020:color_trc=smpte2084:range=tv",
        "-vf", &format!("{},scale=64:2,format=gray", tone_filter()), "-f", "rawvideo", "-"]).env("MESA_SHADER_CACHE_DIR", app.cfg.data.join("gpu")).stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    tokio::time::timeout(Duration::from_secs(10), c.output()).await.is_ok_and(|r| r.is_ok_and(|o| o.status.success() && ramp(&o.stdout)))
}
/// Every picture has to get brighter from left to right.
fn ramp(gray: &[u8]) -> bool { gray.len() >= 128 && gray.len() % 128 == 0 && gray.chunks(64).all(|l| l[0] < 40 && l[63] > 150 && l.windows(2).all(|w| w[1].saturating_add(4) >= w[0])) }

fn vulkan_filter(w: i64, h: i64) -> String {
    format!("libplacebo=w={w}:h={h}:format=nv12:{SDR}:peak_detect=0:apply_dolbyvision=1,{NO_HDR_NOTES}")
}

// Probe the actual filter and rate control on the selected render node. Older FFmpeg
// builds and drivers may advertise Vulkan without supporting video encoding.
async fn supports_vulkan(app: &App, device: &str) -> bool {
    let mut c = Command::new(&app.cfg.ffmpeg);
    c.args(["-v", "error", "-nostdin", "-init_hw_device", &format!("vaapi=gpu:{device}"), "-init_hw_device", "vulkan=vk@gpu", "-filter_hw_device", "vk",
        "-f", "lavfi", "-i", "testsrc2=s=640x360:d=0.2", "-vf", &format!("format=p010le,hwupload,{}", vulkan_filter(320, 180)),
        "-c:v", "h264_vulkan", "-bf", "0", "-rc_mode", "vbr", "-b:v", "2000k", "-maxrate", "3000k", "-bufsize", "6000k", "-f", "null", "-"])
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    tokio::time::timeout(Duration::from_secs(5), c.status()).await.is_ok_and(|r| r.is_ok_and(|s| s.success()))
}

impl Hw {
    fn playback(self, job: &Job, source: &Video, vulkan: Option<&str>, tone: bool) -> Hw {
        if let Hw::Vaapi(d) = &self && vulkan == Some(d.as_str()) && job.fast_vod()
            && source.codec == "hevc" && source.bits == 10 && !source.fine
            && (source.fps >= 50.0 || matches!(source.dolby, 7 | 8))
            && matches!(job.video, Vid::Encode { hdr: Hdr::Pq | Hdr::Hlg, slow: false, burn: None, deint: false, .. }) {
            return Hw::Vulkan(d.clone());
        }
        if tone { self.toned(job) } else { self }
    }
    fn toned(self, job: &Job) -> Hw {
        // Dolby's own colours need its table.
        if matches!(self, Hw::Vaapi(_) | Hw::Nvenc) && matches!(job.video, Vid::Encode { hdr: Hdr::Pq | Hdr::Hlg, deint: false, slow: false, .. }) { Hw::Tone(Box::new(self)) } else { self }
    }
    fn fallback(&self) -> Option<Hw> {
        match self { Hw::Vulkan(d) => Some(Hw::Vaapi(d.clone())), Hw::Tone(h) => Some((**h).clone()), Hw::Off => None, _ => Some(Hw::Off) }
    }
}
/// Makes a tiny AV1 clip and lets the graphics card read it.
async fn reads_av1(app: &App, hw: &Hw) -> bool {
    let clip = app.cfg.data.join("cache").join(format!("{}.mkv", random_id(8)));
    let run = |a: Vec<String>| { let mut c = Command::new(&app.cfg.ffmpeg); c.args(["-v", "error", "-nostdin", "-y"]).args(a).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true); async move { tokio::time::timeout(Duration::from_secs(10), c.status()).await.is_ok_and(|r| r.is_ok_and(|s| s.success())) } };
    let mut ok = false;
    for e in ["libsvtav1", "libaom-av1"] {
        let p = clip.display().to_string();
        if !run(["-f", "lavfi", "-i", "testsrc2=s=640x360:d=0.2", "-pix_fmt", "yuv420p", "-c:v", e, &p].map(String::from).into()).await { continue; }
        let (kind, dev) = match hw { Hw::Vaapi(d) => ("vaapi", Some(d.clone())), Hw::Nvenc => ("cuda", None), Hw::Qsv => ("qsv", None), _ => ("videotoolbox", None) };
        let mut a: Vec<String> = ["-hwaccel", kind, "-hwaccel_output_format", if kind == "videotoolbox" { "videotoolbox_vld" } else { kind }].map(String::from).into();
        if let Some(d) = dev { a.extend(["-hwaccel_device".into(), d]); }
        a.extend(["-i", &p, "-f", "null", "-"].map(String::from)); ok = run(a).await; break;
    }
    let _ = tokio::fs::remove_file(clip).await; ok
}
fn encoder(hw: &Hw) -> &'static str { match hw { Hw::Off => "libx264", Hw::Vaapi(_) => "h264_vaapi", Hw::Vulkan(_) => "h264_vulkan", Hw::Nvenc => "h264_nvenc", Hw::Qsv => "h264_qsv", Hw::VideoToolbox => "h264_videotoolbox", Hw::Tone(h) => encoder(h) } }

fn args(j: &Job, hw: &Hw, dir: &Path, reduced: bool) -> Vec<String> {
    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "warning", "-nostdin"].map(String::from).into();
    macro_rules! push { ($($x:expr),* $(,)?) => {{ $( a.push($x.to_string()); )* }} }
    let short_open = j.short_open(hw);
    let (hw, placebo) = match hw { Hw::Tone(h) => (&**h, tone_devices(h)), h => (h, None) };
    let gpu_decode = matches!(&j.video, Vid::Encode { deint: false, slow: false, burn: None, .. });
    // The NVIDIA path only pays off for HDR, which has more to shrink.
    let tone = matches!(j.video, Vid::Encode { hdr: Hdr::Pq | Hdr::Hlg | Hdr::Dolby, deint: false, slow: false, .. });
    let hdr_movie = !j.live && j.whole.is_none() && matches!(j.video, Vid::Encode { hdr: Hdr::Pq | Hdr::Hlg, deint: false, .. });
    let cpu_hdr = hdr_movie && *hw == Hw::Off;
    let high_rate_cpu = short_open && *hw == Hw::Off && j.fps >= 50.0;
    let cores = if hdr_movie || high_rate_cpu { std::thread::available_parallelism().map_or(4, usize::from) } else { 4 };
    if let Vid::Encode { .. } = j.video {
        match hw {
            Hw::Vulkan(d) => push!("-init_hw_device", format!("vaapi=gpu:{d}"), "-init_hw_device", "vulkan=vk@gpu", "-filter_hw_device", "vk", "-hwaccel", "vulkan", "-hwaccel_device", "vk", "-hwaccel_output_format", "vulkan", "-threads:v", 1),
            Hw::Vaapi(_) | Hw::Nvenc if placebo.is_some() => {
                let kind = if *hw == Hw::Nvenc { "cuda" } else { "vaapi" };
                a.extend(placebo.iter().flatten().cloned()); push!("-hwaccel", kind, "-hwaccel_device", "gpu", "-hwaccel_output_format", kind);
            }
            Hw::Vaapi(d) if gpu_decode || tone => push!("-init_hw_device", format!("vaapi=gpu:{d}"), "-filter_hw_device", "gpu", "-hwaccel", "vaapi", "-hwaccel_device", "gpu", "-hwaccel_output_format", "vaapi"),
            Hw::Vaapi(d) => push!("-vaapi_device", d),
            Hw::Nvenc if tone => push!("-init_hw_device", "cuda=gpu", "-filter_hw_device", "gpu", "-hwaccel", "cuda", "-hwaccel_device", "gpu", "-hwaccel_output_format", "cuda"),
            // Interlaced channels are mostly the antenna's, whose damage the processor hides better. It has to take the picture lines apart anyway.
            Hw::Nvenc if j.live && !gpu_decode => {}
            _ if matches!(j.video, Vid::Encode { slow: true, .. }) => {}
            Hw::Nvenc => push!("-hwaccel", "cuda"),
            Hw::VideoToolbox => push!("-hwaccel", "videotoolbox"),
            _ => {}
        }
    }
    // The 3D LUT benefits from extra slices. Ordinary scaling gets slower with too many.
    let slices = cores.min(if reduced { 4 } else { 6 });
    push!("-filter_threads", slices, "-filter_complex_threads", slices);
    // Keep decoder threads bounded under load so frame threading neither queues too many
    // pictures ahead of the first IDR nor oversubscribes busy cores.
    if reduced { push!("-threads:v", cores.min(6)); }
    else if cpu_hdr || high_rate_cpu { push!("-threads:v", cores.min(if high_rate_cpu { 8 } else { 6 })); }
    if j.live { push!("-fflags", "+genpts", "-analyzeduration", "1000000", "-probesize", "3000000"); }
    // Frame threading queues input before the first picture reaches the encoder.
    let live_cpu = j.live && *hw == Hw::Off && matches!(j.video, Vid::Encode { .. });
    if live_cpu { push!("-threads:v", if j.fast_live() { 2 } else { 4 }); }
    // VAAPI already pipelines work on the device. CPU frame threads hold decoded surfaces back.
    if matches!(hw, Hw::Vaapi(_)) && (gpu_decode || tone) && j.whole.is_none() { push!("-threads:v", 1); }
    if let Some(s) = j.seek { if !s.exact { push!("-noaccurate_seek"); } push!("-ss", format!("{:.3}", s.from)); }
    a.extend(j.input.iter().cloned());
    push!("-i", j.src);
    // Subtitles that get drawn in are read separately. From the same input, together with TrueHD sound, ffmpeg runs far ahead
    // and keeps thousands of finished pictures in memory.
    if let Vid::Encode { burn: Some(_), .. } = j.video {
        if let Some(s) = j.seek { push!("-ss", format!("{:.3}", s.from)); }
        a.extend(j.input.iter().cloned()); push!("-i", j.src);
    }
    match &j.video {
        // A capital V leaves out cover pictures, which can come before the film.
        Vid::Copy { tag, dolby } => { push!("-map", "0:V:0", "-c:v", "copy", "-bsf:v", if *dolby == 7 { format!("dovi_rpu=strip=1,filter_units=remove_types=62-63,{CLEAN}") } else { CLEAN.into() }); if let Some(t) = tag { push!("-tag:v", t); } }
        Vid::Encode { w, h, kbps, hdr, name, deint, fluid, burn, .. } => {
            let mut f: Vec<String> = vec![];
            // Choose once before the first segment. Keep timestamps and the audio clock intact.
            if let Some((_, rate)) = reduced.then(|| j.reduced_rate()).flatten() { f.push(format!("fps={rate}")); }
            if *deint { f.push(if *fluid && *hw != Hw::Off { "bwdif=mode=send_field:deint=interlaced" } else { "yadif=deint=interlaced" }.into()); }
            let vaapi = matches!(hw, Hw::Vaapi(_));
            if let Some(n) = name { f.push(format!("setparams=colorspace={n}:color_primaries={n}:color_trc={}", if *n == "bt470bg" { "gamma28" } else { n })); }
            // Its real description means nothing to the filters that come next.
            if *hdr == Hdr::Dolby { f.push("setparams=colorspace=bt2020nc:color_primaries=bt2020:color_trc=smpte2084:range=tv".into()); }
            // Recordings can use the full range of brightness. TVs do not expect that, and show it too dark and too bright.
            if matches!(hw, Hw::Vulkan(_)) { f.push(vulkan_filter(*w, *h)); }
            else if vaapi && gpu_decode && !tone { f.push(format!("format=nv12|vaapi,hwupload,scale_vaapi=w={w}:h={h}:format=nv12:out_range=tv")); }
            else {
                if placebo.is_some() {
                    f.push(if vaapi { format!("scale_vaapi=w={w}:h={h}:format=p010") } else { format!("scale_cuda={w}:{h}:format=p010le") });
                    f.push(format!("hwdownload,{}", tone_filter()));
                }
                else if tone && vaapi { f.push(format!("format=p010le|vaapi,hwupload,scale_vaapi=w={w}:h={h}:format=p010,hwdownload,format=p010le")); }
                else if tone && *hw == Hw::Nvenc { f.push(format!("format=p010le|cuda,hwupload,scale_cuda={w}:{h}:format=p010le,hwdownload,format=p010le")); }
                else if !cpu_hdr {
                    let flags = if high_rate_cpu { ":flags=fast_bilinear" } else { "" };
                    f.push(format!("scale={w}:{h}{flags}{}", if *hdr == Hdr::No { ":out_range=tv" } else { "" }));
                }
                if *hdr != Hdr::No && placebo.is_none() {
                    // The planes of Dolby Vision go into its table as they are.
                    let file = match hdr {
                        Hdr::Dolby => {
                            f.push("format=yuv444p10le,mergeplanes=map0s=0:map0p=1:map1s=0:map1p=2:map2s=0:map2p=0:format=gbrp10le".into());
                            "dolby.cube"
                        }
                        _ => {
                            // On CPU, resize and convert to RGB in one pass over the full-resolution frame.
                            let size = if high_rate_cpu { format!("{w}:{h}:flags=fast_bilinear:") }
                                else if cpu_hdr { format!("{w}:{h}:flags=bilinear:") } else { String::new() };
                            let rgb = if hdr_movie { "gbrp16le" } else { "gbrp10le" };
                            f.push(format!("scale={size}in_color_matrix=bt2020:in_range=tv,format={rgb}"));
                            if *hdr == Hdr::Hlg { "hlg.cube" } else { "pq.cube" }
                        }
                    };
                    // The source's mastering display and peak brightness do not describe SDR.
                    let out_scale = if cpu_hdr { "flags=fast_bilinear:" } else { "" };
                    f.push(format!("lut3d=file={file}:interp=tetrahedral,scale={out_scale}out_color_matrix=bt709:out_range=tv,format=yuv420p,sidedata=delete:type=MASTERING_DISPLAY_METADATA,sidedata=delete:type=CONTENT_LIGHT_LEVEL,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=tv"));
                }
                f.push(if vaapi { if placebo.is_some() { "format=nv12,hwupload=derive_device=vaapi" } else { "format=nv12,hwupload" }.into() } else if matches!(hw, Hw::Qsv) { "format=nv12".into() } else { "format=yuv420p".to_string() });
            }
            match burn {
                // Discs draw subtitles for the full frame; lining up the bottoms keeps them visible on cropped films.
                // 4K discs still draw them at 1080p, so they are stretched to the film's width, unless the film was cropped at the sides.
                Some((s, from)) => {
                    let upload = if vaapi { f.pop() } else { None };
                    // White on an HDR disc is a grey that the TV makes bright. Drawn into a normal picture as it is, it could hardly be read.
                    let light = if *hdr != Hdr::No { "format=rgba,lutrgb=r=clip(val*1.5\\,0\\,255):g=clip(val*1.5\\,0\\,255):b=clip(val*1.5\\,0\\,255)," } else { "" };
                    push!("-filter_complex", format!("[0:V:0]{}[film];[1:s:{s}]{light}scale=w='if(gt(iw,{from}),iw*{w}/{from},{w})':h=-2[text];[film][text]overlay=(W-w)/2:H-h:eof_action=pass{}[v]", f.join(","), upload.map(|u| format!(",{u}")).unwrap_or_default()), "-map", "[v]")
                }
                None => push!("-map", "0:V:0", "-vf", f.join(",")),
            }
            push!("-c:v", encoder(hw));
            let (max, buf) = (format!("{kbps}k"), format!("{}k", kbps * 2));
            match hw {
                Hw::Tone(_) => {} // it is its card here, see above
                Hw::Off => push!("-preset", if reduced { "ultrafast" } else if high_rate_cpu || cpu_hdr { "superfast" } else { "veryfast" }, "-crf", "21", "-profile:v", "high", "-maxrate", max, "-bufsize", buf),
                // Some drivers for AMD put pictures that lean on later ones in the wrong place: motion jumps back and forth.
                Hw::Vaapi(_) | Hw::Vulkan(_) => push!("-bf", "0", "-rc_mode", if vaapi { "VBR" } else { "vbr" }, "-b:v", format!("{}k", kbps * 3 / 4), "-maxrate", max, "-bufsize", buf),
                // Without this, forced keyframes are not places to cut, and the first piece takes twelve seconds of film.
                Hw::Nvenc => push!("-forced-idr", "1", "-preset", "p4", "-rc", "vbr", "-cq", "23", "-b:v", "0", "-maxrate", max, "-bufsize", buf),
                Hw::Qsv => push!("-forced_idr", "1", "-b:v", format!("{}k", kbps * 3 / 4), "-maxrate", max, "-bufsize", buf),
                Hw::VideoToolbox => push!("-b:v", format!("{}k", kbps * 3 / 4), "-maxrate", max, "-bufsize", buf),
            }
            // Keep B frames and a short rate-control lookahead without an extra threaded queue.
            if reduced {
                // Slice threads avoid queueing several decoded frames ahead of the first IDR.
                push!("-threads:v", cores.min(4), "-tune", "zerolatency");
            } else if high_rate_cpu || cpu_hdr {
                push!("-threads:v", cores.min(6), "-x264-params", "rc-lookahead=2:sync-lookahead=0:bframes=2");
            } else if live_cpu && j.fast_live() {
                if *h <= 720 { push!("-threads:v", 4); }
                push!("-x264-params", "rc-lookahead=2:sync-lookahead=0:bframes=2");
            } else if live_cpu { push!("-x264-params", "rc-lookahead=5:sync-lookahead=0"); }
            let cadence = if j.fast_live() || short_open {
                let first = if reduced { OPEN_BUFFER / 2.0 } else { OPEN_SEG };
                format!("expr:gte(t,if(lt(n_forced,3),n_forced*{first},n_forced-0.85))")
            } else if j.fast_vod() {
                format!("expr:gte(t,min(n_forced,2)*{VOD_OPEN}+max(0,n_forced-2)*{SEG})")
            } else { format!("expr:gte(t,n_forced*{})", if j.live { LIVE_SEG } else { SEG }) };
            push!("-force_key_frames", cadence, "-g", "300", "-sc_threshold", "0");
            if *hw != Hw::Off { a.truncate(a.len() - 2); }
        }
    }
    if let Some(i) = j.audio {
        push!("-map", format!("0:a:{i}"));
        // Copied sound would otherwise begin at the keyframe, or before the place the file says it starts: seconds before the picture.
        if j.copy_audio { push!("-c:a", "copy"); if j.adts && !j.ts { push!("-bsf:a", "aac_adtstoasc"); } if !j.live && j.seek.is_none_or(|s| s.exact || s.cut > 0.0) { push!("-copypriorss:a", "0"); } }
        else if j.surround { push!("-c:a", "aac", "-b:a", "384k", "-af", "aresample=async=1000,aformat=channel_layouts=5.1"); }
        else { push!("-c:a", "aac", "-b:a", "192k", "-ac", "2", "-af", "aresample=async=1000"); }
    }
    if let Some(s) = j.seek.filter(|s| s.cut > 0.0) { push!("-ss", format!("{:.3}", s.cut)); }
    push!("-sn", "-dn", "-map_metadata", "-1", "-map_chapters", "-1", "-max_muxing_queue_size", "4096");
    if let Some((to, progress)) = &j.whole { push!("-movflags", "+faststart", "-f", "mp4", "-progress", progress.display(), "-y", to.display()); return a; }
    push!("-f", "hls");
    if j.ts { push!("-hls_segment_type", "mpegts"); } else { push!("-hls_segment_type", "fmp4", "-hls_fmp4_init_filename", "init.mp4"); }
    // The inner fragmented MP4 muxer otherwise omits dvcC/dvvC even when the RPU survives.
    if !j.ts && matches!(j.video, Vid::Copy { dolby: 5 | 8, .. }) {
        push!("-hls_segment_options", "strict=unofficial");
    }
    if j.live { push!("-hls_time", if j.fast_live() { OPEN_SEG } else { LIVE_SEG }, "-hls_list_size", "400", "-hls_flags", "independent_segments+temp_file"); }
    else { push!("-hls_time", if reduced { OPEN_BUFFER / 2.0 } else if short_open { OPEN_SEG } else if j.fast_vod() { VOD_OPEN } else { SEG }, "-hls_list_size", "0", "-hls_playlist_type", "event", "-hls_flags", "independent_segments+temp_file"); }
    push!("-hls_segment_filename", dir.join(if j.ts { "%06d.ts" } else { "%06d.m4s" }).display(), dir.join("index.m3u8").display());
    a
}

impl Stream {
    async fn start(app: &App, job: Job, source: &Video, live: Option<(String, Hold, Mark)>) -> anyhow::Result<Arc<Stream>> {
        let dir = app.cfg.data.join("cache").join(random_id(16));
        tokio::fs::create_dir_all(&dir).await?;
        let live = live.map(|(key, hold, from)| Air { key, hold: Mutex::new(Some(hold)), from, updates: tokio::sync::watch::Sender::new(false), segs: Mutex::new(Segs { fast: job.fast_live(), list: VecDeque::new(), next: 0, end: from.t, longest: 0.0, over: false }) });
        let hw = app.plays.hw().playback(&job, source, app.plays.vulkan.lock().unwrap().as_deref(), app.plays.tone.load(Relaxed));
        let s = Arc::new(Stream { dir, job, child: tokio::sync::Mutex::new(None), recovery: Default::default(), run: Mutex::new(Run { stopped: false, asked: 0, encoder: hw.clone(), reduced: None, gone: false, ahead: 0.0 }), live });
        s.spawn(app, &hw).await?;
        if s.live.is_some() { tokio::spawn(s.clone().follow()); }
        Ok(s)
    }
    async fn spawn(self: &Arc<Self>, app: &App, hw: &Hw) -> anyhow::Result<()> {
        let log = std::fs::File::create(self.dir.join("ffmpeg.log"))?;
        let reduced = if self.job.can_reduce_rate(hw) && insight::cpu_busy().await { self.job.reduced_rate().map(|(fps, _)| fps) } else { None };
        let a = args(&self.job, hw, &self.dir, reduced.is_some());
        tracing::debug!("ffmpeg {}", a.join(" "));
        let feed = self.live.as_ref().and_then(|l| Some(l.hold.lock().unwrap().as_ref()?.tuner.reader(l.from)));
        let mut child = Command::new(&app.cfg.ffmpeg).args(a).current_dir(app.cfg.data.join("cache")).env("CUDA_CACHE_PATH", app.cfg.data.join("gpu")).env("MESA_SHADER_CACHE_DIR", app.cfg.data.join("gpu")).stdin(if feed.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::null()).stderr(log).kill_on_drop(true).spawn()?;
        if let (Some(r), Some(i)) = (feed, child.stdin.take()) { tokio::spawn(self.clone().feed(r, i)); }
        {
            let mut run = self.run.lock().unwrap();
            run.encoder = hw.clone();
            run.reduced = reduced;
        }
        *self.child.lock().await = Some(child);
        Ok(())
    }
    /// Hands the tuner's buffer to ffmpeg, but no faster than somebody needs it.
    async fn feed(self: Arc<Self>, mut from: Reader, mut to: ChildStdin) {
        let Some(l) = &self.live else { return };
        while let Some(b) = from.next().await {
            loop {
                let asked = { let r = self.run.lock().unwrap(); if r.gone { return; } r.asked };
                if from.time() - l.segs.lock().unwrap().time(asked) < LIVE_AHEAD { break; }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            if to.write_all(&b).await.is_err() { return; }
        }
    }
    /// Notes each finished piece, and the end if there is one.
    async fn follow(self: Arc<Self>) {
        let l = self.live.as_ref().unwrap(); let path = self.dir.join("index.m3u8"); let mut seen = None;
        loop {
            // Detect each short piece within the margin before the next player reload.
            let delay = if l.updates.receiver_count() > 0 { 50 } else if self.job.fast_live() { 75 } else { 200 };
            tokio::time::sleep(Duration::from_millis(delay)).await;
            // A replacement encoder must not inherit the previous child's exit.
            let _recovery = self.recovery.lock().await;
            if self.run.lock().unwrap().gone { return; }
            let dead = match self.child.lock().await.as_mut() { Some(c) => c.try_wait().is_ok_and(|x| x.is_some()), None => false };
            let changed = tokio::fs::metadata(&path).await.and_then(|m| m.modified()).ok();
            if changed == seen && !dead { continue; }
            let playlist = tokio::fs::read_to_string(&path).await;
            let mut g = l.segs.lock().unwrap();
            if let Ok(p) = playlist { seen = changed; g.collect(&p); }
            if dead && !g.list.is_empty() { g.over = true; }
            l.updates.send_replace(dead);
            if g.over { return; }
        }
    }
    /// Forgets what nobody is near any more. `seen` holds the last piece each viewer asked for.
    fn trim(&self, seen: &[usize]) {
        let (Some(l), Some(first), Some(last)) = (&self.live, seen.iter().min(), seen.iter().max()) else { return };
        let mut g = l.segs.lock().unwrap();
        { let mut r = self.run.lock().unwrap(); r.asked = *last; r.ahead = (g.end - g.time(*last + 1)).max(0.0); }
        let keep = g.time(*first) - LIVE_BEHIND;
        while g.list.len() > 5 && g.list[0].t + g.list[0].len < keep { let s = g.list.pop_front().unwrap(); let _ = std::fs::remove_file(self.dir.join(format!("{:06}.{}", s.n, if self.job.ts { "ts" } else { "m4s" }))); }
    }
    async fn playlist(&self) -> Option<String> {
        // A few seconds of a live channel, or the player would stall right after its first picture.
        if let Some(l) = &self.live { let g = l.segs.lock().unwrap(); return g.buffered(l.from.t).then(String::new); }
        tokio::fs::read_to_string(self.dir.join("index.m3u8")).await.ok().filter(|p| p.contains("#EXTINF"))
    }
    /// The playlist, once there is something in it.
    async fn ready(self: &Arc<Self>, app: &App) -> R<String> {
        let mut first: Option<Instant> = None;
        let mut updates = self.live.as_ref().map(|l| l.updates.subscribe());
        let started = Instant::now();
        let deadline = started + Duration::from_secs(28);
        while Instant::now() < deadline {
            if self.run.lock().unwrap().gone { return Err(E(StatusCode::GONE, "This stream has ended.".into())); }
            if let Some(p) = self.playlist().await {
                if self.live.is_some() { return Ok(p); }
                let elapsed = first.get_or_insert_with(Instant::now).elapsed();
                let short = self.job.short_open(&self.run.lock().unwrap().encoder);
                if (short && opening_ready(&p, elapsed)) || enough(&p, self.job.lead) || elapsed > Duration::from_millis(2500) { return Ok(p); }
                tokio::time::sleep(Duration::from_millis(25)).await; continue;
            }
            let dead = { let mut c = self.child.lock().await; match c.as_mut() { Some(c) => c.try_wait()?.is_some(), None => true } };
            if dead {
                if let Some(news) = &mut updates {
                    // Only an update after exit guarantees the follower read the final short segment.
                    let _ = tokio::time::timeout(Duration::from_millis(500), news.wait_for(|dead| *dead)).await;
                }
                // Another viewer may already have restarted this shared encoder.
                let _recovery = self.recovery.lock().await;
                if self.run.lock().unwrap().gone { return Err(E(StatusCode::GONE, "This stream has ended.".into())); }
                if let Some(c) = self.child.lock().await.as_mut() && c.try_wait()?.is_none() { continue; }
                if let Some(p) = self.playlist().await { return Ok(p); }
                let log = tokio::fs::read_to_string(self.dir.join("ffmpeg.log")).await.unwrap_or_default();
                let previous = self.run.lock().unwrap().encoder.clone();
                if let Some(next) = previous.fallback() && matches!(self.job.video, Vid::Encode { .. }) {
                    tracing::warn!("{} failed, retrying with {}: {}", previous.label(), next.label(), redact(log.lines().last().unwrap_or("")));
                    self.spawn(app, &next).await?;
                    if let Some(l) = &self.live { l.updates.send_replace(false); }
                    continue;
                }
                tracing::warn!("ffmpeg stopped: {}", redact(log.lines().last().unwrap_or("no message")));
                return Err(E(StatusCode::BAD_GATEWAY, if self.job.live { "This channel could not be converted for playback.".into() } else { "This file could not be converted for playback.".into() }));
            }
            if let Some(news) = &mut updates {
                let _ = tokio::time::timeout(Duration::from_millis(500), news.changed()).await;
            } else {
                let delay = if started.elapsed() < Duration::from_secs(3) { 25 } else { 80 };
                // A failed encoder can exit long before the next playlist poll.
                // Wake immediately so successive hardware attempts do not each add a full interval.
                let interval = Duration::from_millis(delay);
                if let Ok(mut slot) = self.child.try_lock() && let Some(child) = slot.as_mut() {
                    let _ = tokio::time::timeout(interval, child.wait()).await;
                } else {
                    tokio::time::sleep(interval).await;
                }
            }
        }
        Err(E(StatusCode::GATEWAY_TIMEOUT, if self.job.live { "The channel is not sending any video.".into() } else { "The server is too busy to start this stream.".into() }))
    }
    /// Pauses ffmpeg when it is minutes ahead, so nobody's disk fills with a film they stopped watching.
    async fn throttle(&self) {
        if self.job.live { return; }
        let Some(p) = self.playlist().await else { return };
        let ahead = pieces(&p).skip(self.run.lock().unwrap().asked + 1).sum::<f64>();
        self.run.lock().unwrap().ahead = ahead;
        #[cfg(unix)]
        if let Some(pid) = self.child.lock().await.as_ref().and_then(|c| c.id()) {
            let mut r = self.run.lock().unwrap();
            let sig = if !r.stopped && ahead > 180.0 { r.stopped = true; libc::SIGSTOP } else if r.stopped && ahead < 90.0 { r.stopped = false; libc::SIGCONT } else { return };
            // SAFETY: plain signal to a child this process still owns.
            unsafe { libc::kill(pid as i32, sig); }
        }
        #[cfg(not(unix))]
        let _ = ahead;
    }
    async fn stop(&self) {
        self.run.lock().unwrap().gone = true;
        let _recovery = self.recovery.lock().await;
        if let Some(l) = &self.live { l.hold.lock().unwrap().take(); l.updates.send_replace(true); }
        if let Some(mut c) = self.child.lock().await.take() { let _ = c.kill().await; }
        let _ = tokio::fs::remove_dir_all(&self.dir).await;
    }
}
/// Provider addresses carry passwords, so they never reach the log.
pub fn redact(s: &str) -> String { static ADDRESS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"[a-z]+://[^\s'\x22]+").unwrap()); ADDRESS.replace_all(s, "<address>").into_owned() }
pub fn why(log: &str) -> String {
    // An address can have any number in it.
    let log = &redact(log);
    if log.contains("403") || log.contains("Forbidden") { "The provider refused this channel. It may be blocked in your country, or too many people are watching at once." }
    else if log.contains("404") || log.contains("Not Found") { "Your TV provider has this channel down right now. Try again in a few minutes." }
    else if log.contains("401") { "The provider did not accept your login." }
    else { "The channel’s server is not answering." }.into()
}

pub async fn tidy(app: Arc<App>) {
    loop {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let t = now();
        let gone: Vec<String> = app.plays.all().iter().filter(|p| t - p.state.lock().unwrap().at > if p.kind == "channel" { 40 } else { 90 }).map(|p| p.id.clone()).collect();
        for id in gone { end(&app, &id).await; }
        let mut live: Vec<(Arc<Stream>, Vec<usize>)> = vec![];
        for p in app.plays.all() { if let Some(s) = &p.stream {
            if s.live.is_none() { s.throttle().await; continue; }
            let n = p.seg.load(Relaxed);
            match live.iter_mut().find(|x| Arc::ptr_eq(&x.0, s)) { Some(x) => x.1.push(n), None => live.push((s.clone(), vec![n])) }
        } }
        for (s, seen) in live { s.trim(&seen); }
        tuner::tidy(&app).await; crate::downloads::tidy(&app);
    }
}
pub(crate) fn keep_alive(app: &App, id: &str) {
    if let Ok(p) = app.plays.get(id) { p.state.lock().unwrap().at = now(); }
}

pub(crate) async fn end(app: &App, id: &str) {
    app.jellyfin.forget(id);
    let last = {
        let mut m = app.plays.map.lock().unwrap();
        let Some(s) = m.remove(id).and_then(|p| p.stream.clone()) else { return };
        if m.values().any(|o| o.stream.as_ref().is_some_and(|x| Arc::ptr_eq(x, &s))) { return; }
        s.run.lock().unwrap().gone = true; s
    };
    last.stop().await;
}
/// Everything one person has open, on every device.
pub async fn end_person(app: &App, user: i64) { app.jellyfin.disconnect(None, Some(user)); app.listens.end_person(user); for p in app.plays.all() { if p.user == user { end(app, &p.id).await; } } }
/// Signed out, so what it was playing ends too.
pub async fn end_session(app: &App, session: i64) { app.jellyfin.disconnect(Some(session), None); app.listens.end_session(session); app.downloads.end_session(session); for p in app.plays.all() { if p.session == session { end(app, &p.id).await; } } }
pub async fn end_all(app: &App) { for p in app.plays.all() { end(app, &p.id).await; } tuner::stop_all(app).await; }

/* ---------- Subtitles that sit next to the file ---------- */

#[derive(Clone)]
pub(crate) struct Side { pub path: PathBuf, pub lang: String, pub title: String, pub forced: bool }
pub(crate) fn sidecars(video: &Path) -> Vec<Side> {
    let (Some(dir), Some(stem)) = (video.parent(), video.file_stem().and_then(|s| s.to_str())) else { return vec![] };
    let mut out = vec![];
    for d in [dir.to_path_buf(), dir.join("Subs"), dir.join("subs"), dir.join("Subtitles")] {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if !p.extension().and_then(|x| x.to_str()).is_some_and(|x| ["srt", "vtt", "ass", "ssa"].contains(&x.to_lowercase().as_str())) { continue; }
            let Some(rest) = p.file_stem().and_then(|s| s.to_str()).and_then(|s| s.strip_prefix(stem)) else { continue };
            // "Movie 2.srt" is not a subtitle for "Movie".
            if !rest.is_empty() && !rest.starts_with(['.', '_', '-']) { continue; }
            let parts: Vec<&str> = rest.split(['.', '_', '-']).filter(|s| !s.is_empty()).collect();
            let forced = parts.iter().any(|p| p.eq_ignore_ascii_case("forced"));
            let lang = parts.iter().find(|p| (2..=3).contains(&p.len()) && !p.eq_ignore_ascii_case("sdh")).map(|s| s.to_lowercase()).unwrap_or_default();
            out.push(Side { lang, title: parts.iter().filter(|p| p.len() > 3 || p.eq_ignore_ascii_case("sdh")).copied().collect::<Vec<_>>().join(" "), forced, path: p });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path)); out.dedup_by(|a, b| a.path == b.path);
    out
}

/* ---------- Deciding ---------- */

#[derive(Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Caps { pub containers: Vec<String>, pub video: Vec<String>, pub audio: Vec<String>, pub hdr: bool, pub surround: bool, pub ts: bool, /// The most it manages of each kind of video. Older apps leave it out.
    most: HashMap<String, Most>, /// Shows Dolby Vision itself
    pub dolby: bool, /// Plays anything in a file by itself: every sound track, 10-bit and interlaced pictures
    pub whole: bool }
/// `rate` is in pixels per second.
#[derive(Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase", default)]
struct Most { width: i64, height: i64, rate: f64, bits: i64 }
impl Caps {
    /// A film that is too large or too fast for a device would stutter, or stay black with only its sound playing.
    fn manages(&self, v: &Video) -> bool {
        let Some(m) = self.most.get(&v.codec) else { return true };
        let (long, short) = (v.width.max(v.height), v.width.min(v.height));
        // Sizes are rounded up to whole blocks, so 1088 lines are still 1080.
        (m.width == 0 || long <= m.width.max(m.height) + 16 && short <= m.width.min(m.height) + 16) && (m.rate <= 0.0 || (v.width * v.height) as f64 * v.fps.max(24.0) <= m.rate * 1.05) && (m.bits == 0 || v.bits <= m.bits)
    }
    /// Half the pictures of an interlaced channel are enough for a slow line and a device that manages no more.
    fn fluid(&self, w: i64, h: i64, kbps: i64) -> bool { kbps >= 4000 && self.manages(&Video { codec: "h264".into(), width: w, height: h, bits: 8, fps: 60.0, ..Default::default() }) }
    /// Whether the picture can go there the way it is.
    fn shows(&self, v: &Video) -> bool {
        has(&self.video, &v.codec) && (!v.hdr || self.hdr) && (v.dolby != 5 || self.dolby)
            && (self.whole || !v.interlaced && !v.fine && !(v.codec == "h264" && v.bits > 8) && self.manages(v))
    }
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Ask {
    pub kind: String, pub id: Value, #[serde(default)] pub file: Option<i64>, #[serde(default)] pub start: Option<f64>, /// Live only: what this person has seen already, so that carrying on repeats nothing. 0 at first; older apps leave it out.
    #[serde(default)] pub seen: Option<f64>, #[serde(default)] pub caps: Caps,
    #[serde(default)] pub audio: Option<usize>, /// The language this person chose last time
    #[serde(default)] pub lang: String, /// Index of a picture-based subtitle to draw into the video
    #[serde(default)] pub burn: Option<usize>, /// 0 means original
    #[serde(default)] pub quality: i64, /// "remux" or "transcode" after the simpler way failed
    #[serde(default)] pub mode: String,
    /// The player is keeping the previous stream until the new one is ready.
    pub overlap: bool,
    /// Client bandwidth cap supplied by the Jellyfin playback profile.
    #[serde(skip)] pub max_kbps: i64,
    /// Jellyfin measures live playback from the start of a viewing session.
    #[serde(skip)] pub(crate) live_clock: Option<Arc<tuner::LiveClock>>, /// The playlist or show this belongs to, and how it is shuffled. See playlists::after.
    #[serde(default)] pub queue: String, #[serde(default)] pub seed: i64,
}

/// The last try is the plainest there is: the sound can be what went wrong before.
impl Ask { fn surround(&self) -> bool { self.caps.surround && self.mode != "transcode" } }
fn has(list: &[String], x: &str) -> bool { list.iter().any(|c| c == x) }
/// AAC with more than six channels plays almost nowhere: browsers refuse the whole video over it.
fn common(a: Option<&crate::probe::Audio>) -> bool { a.is_none_or(|a| a.codec != "aac" || a.channels <= 6) }
/// The lines of a 16:9 screen this fills. Wide films have fewer of their own: 1920x800 is 1080p.
fn lines(v: &Video) -> i64 { v.height.max((v.width * 9 + 8) / 16) }
fn tier(quality: i64) -> (i64, i64) { match quality { 1.. => match quality { ..=480 => (480, 1500), ..=720 => (720, 4000), _ => (1080, 8000) }, _ => (1080, 12000) } }
fn colors(v: &Video) -> Option<&'static str> { (v.vague && !v.hdr && v.dolby != 5).then(|| if v.height.max(v.width * 9 / 16) > 576 { "bt709" } else if v.height == 576 { "bt470bg" } else { "smpte170m" }) }
fn fit(v: &Video, max_h: i64) -> (i64, i64) {
    let (w, h) = (v.width.max(2) as f64, v.height.max(2) as f64);
    let k = (max_h as f64 / h).min(max_h as f64 * 16.0 / 9.0 / w).min(1.0);
    (((w * k / 2.0).round() as i64) * 2, ((h * k / 2.0).round() as i64) * 2)
}
#[derive(Debug, PartialEq)]
enum Way { Direct, Remux, Transcode }
fn decide(p: &Probe, ext: &str, a: &Ask, limit: i64) -> Way {
    let Some(v) = &p.video else { return Way::Transcode };
    let quality_ok = a.quality == 0 || lines(v) <= a.quality + a.quality / 8;
    let rate_ok = limit == 0 || p.kbps <= limit;
    let video_ok = a.caps.shows(v) && a.burn.is_none() && quality_ok && rate_ok;
    if !video_ok || a.mode == "transcode" { return Way::Transcode; }
    let container = if p.format.contains("mp4") { "mp4" } else if p.format.contains("matroska") { if ext == "webm" { "webm" } else { "mkv" } } else { "other" };
    let first = p.audio.iter().position(|x| x.default).unwrap_or(0);
    let audio_ok = p.audio.is_empty() || (has(&a.caps.audio, &p.audio[first.min(p.audio.len() - 1)].codec) && (a.caps.whole || common(p.audio.get(first))) && (a.caps.whole || a.audio.is_none_or(|i| i == first)));
    // The second layer of a Dolby Vision disc makes Android play the sound over a black picture, so it is taken out.
    if a.mode != "remux" && has(&a.caps.containers, container) && audio_ok && (v.dolby != 7 && !p.parts || a.caps.whole) { return Way::Direct; }
    // AVI does not say when a picture is due, and the pieces of a stream cannot say which side is up.
    if p.format == "avi" || v.turned { Way::Transcode } else { Way::Remux }
}

/// Copied video can only start on a keyframe. This asks ffmpeg which one it picks for the same seek,
/// because its choice differs between containers and a wrong guess puts subtitles out of step.
async fn copy_start(app: &App, path: &Path, p: &Probe, t: f64, quick: &[&str]) -> f64 {
    let out = Command::new(&app.cfg.ffmpeg).args(["-v", "error", "-nostdin"]).args(quick).args(["-noaccurate_seek", "-ss", &format!("{t:.3}"), "-i"]).arg(path).args(["-map", "0:V:0", "-c", "copy", "-copyts", "-frames:v", "1", "-f", "framecrc", "-"]).stdin(Stdio::null()).kill_on_drop(true).output();
    let Ok(Ok(o)) = tokio::time::timeout(Duration::from_secs(15), out).await else { return t };
    first_pts(&String::from_utf8_lossy(&o.stdout)).map(|k| (k - p.start).max(0.0)).unwrap_or(t)
}
/// The last keyframe of a TV recording up to `t`. Jumping there lands somewhere between two keyframes. The picture would then stand still
/// until the next one, for seconds, while the sound goes on. Gives the moment it is read, just before the one it is shown.
async fn key_before(app: &App, path: &Path, p: &Probe, t: f64) -> Option<f64> {
    for back in [6.0, 45.0] {
        let from = (t - back).max(0.0);
        let out = Command::new(&app.cfg.ffprobe).args(["-v", "error", "-select_streams", "V:0", "-show_entries", "packet=pts_time,dts_time,flags", "-of", "csv=p=0", "-read_intervals", &format!("{:.3}%{:.3}", p.start + from, p.start + t + 0.2), "-i"]).arg(path).stdin(Stdio::null()).kill_on_drop(true).output();
        let Ok(Ok(o)) = tokio::time::timeout(Duration::from_secs(15), out).await else { return None };
        let k = last_key(&String::from_utf8_lossy(&o.stdout), p.start + t).map(|k| (k - p.start).max(0.0));
        if k.is_some() || from == 0.0 { return k; }
    }
    None
}
fn last_key(packets: &str, t: f64) -> Option<f64> { packets.lines().filter_map(|l| { let mut f = l.split(','); let (pts, dts, flags) = (f.next()?.parse::<f64>().ok()?, f.next()?.parse::<f64>().ok(), f.next()?); (flags.starts_with('K') && pts <= t + 0.01).then_some(dts.unwrap_or(pts).min(pts)) }).reduce(f64::max) }
fn first_pts(crc: &str) -> Option<f64> {
    let (n, d) = crc.lines().find_map(|l| l.strip_prefix("#tb 0: "))?.trim().split_once('/')?;
    let pts: f64 = crc.lines().find(|l| !l.starts_with('#'))?.split(',').nth(2)?.trim().parse().ok()?;
    Some(pts * n.parse::<f64>().ok()? / d.parse::<f64>().ok()?)
}

fn describe_audio(p: &Probe) -> Vec<Value> { p.audio.iter().enumerate().map(|(i, a)| json!({ "index": i, "lang": a.lang, "title": a.title, "codec": a.codec, "channels": a.channels, "default": a.default })).collect() }

/// What made converting necessary, in words for the owner.
fn reason(v: &Video, a: &Ask, limit: i64, kbps: i64) -> &'static str {
    if a.burn.is_some() { "Its subtitles are drawn into the picture" }
    else if a.quality > 0 && v.height > a.quality + a.quality / 8 { "A lower quality was picked" }
    else if limit > 0 && kbps > limit { "The speed limit away from home" }
    else if v.hdr && !a.caps.hdr { "The device cannot show HDR" }
    else if v.interlaced { "The video is interlaced" }
    else if has(&a.caps.video, &v.codec) && !a.caps.manages(v) { "The video is too large or too fast for the device" }
    else if v.turned { "The video has to be turned upright" }
    else if !has(&a.caps.video, &v.codec) || v.bits > 8 || v.fine || v.dolby == 5 { "The device cannot play this kind of video" }
    else { "Playing the original failed" }
}
/// Why this device may not start this stream again for the moment, if so.
pub fn halted(app: &App, session: i64, kind: &str, item: &str) -> Option<String> {
    let mut h = app.plays.halted.lock().unwrap();
    if h.is_empty() { return None; }
    h.retain(|_, (t, _)| *t > now());
    h.get(&(session, kind.into(), item.into())).map(|x| x.1.clone())
}
fn item_key(kind: &str, id: &Value) -> String {
    if kind == "channel" { id.as_str().unwrap_or("").into() }
    else if kind == "extra" { "0".into() }
    else { id.as_i64().map(|n| n.to_string()).unwrap_or_default() }
}
/// The limits the owner set. This device's own streams do not count: they are about to end.
pub fn room(app: &App, u: &User) -> R<()> {
    let s = app.settings(); let full = |m: String| Err(E(StatusCode::TOO_MANY_REQUESTS, m));
    let mut mine = std::collections::HashSet::new(); let mut all = std::collections::HashSet::new();
    for p in app.plays.all() { if p.session == u.session { continue; } all.insert(p.session); if p.user == u.id { mine.insert(p.session); } }
    for (session, user) in app.listens.busy() { if session == u.session { continue; } all.insert(session); if user == u.id { mine.insert(session); } }
    if !u.admin && u.streams > 0 && mine.len() as i64 >= u.streams { return full(if u.streams == 1 { "You are already watching on another device.".into() } else { format!("You are already watching on {} devices.", mine.len()) }); }
    if !u.admin && s.max_streams > 0 && all.len() as i64 >= s.max_streams { return full("The server is busy: as many people are watching as its owner allows. Try again later.".into()); }
    Ok(())
}
pub fn room_to_convert(app: &App, u: &User) -> R<()> { find_room(app, u, None) }
fn find_room(app: &App, u: &User, turn: Option<&Turn>) -> R<()> {
    let max = app.settings().max_converts; let mut starting = app.plays.starting.lock().unwrap();
    if !u.admin && max > 0 && (app.plays.all().iter().filter(|p| p.mode == "transcode" && p.session != u.session).count() + starting.iter().filter(|x| x.2 && x.1 != u.session).count()) as i64 >= max { return Err(E(StatusCode::TOO_MANY_REQUESTS, "The server is already converting as many videos as its owner allows. Try again later, or pick Original quality.".into())); }
    if let Some(t) = turn && let Some(x) = starting.iter_mut().find(|x| x.0 == t.1) { x.2 = true; }
    Ok(())
}

pub async fn play(State(app): S, u: User, from: Origin, Json(mut a): Json<Ask>) -> R<Json<Value>> {
    if let Some(m) = halted(&app, u.session, &a.kind, &item_key(&a.kind, &a.id)) { return Err(E::denied(m)); }
    room(&app, &u)?; let turn = app.plays.turn(&u)?;
    // One device plays one thing. One that keeps starting more loses its own oldest, and does not lock out the rest of the account.
    let mine = { let mut v: Vec<_> = app.plays.all().into_iter().filter(|p| p.user == u.id && p.session == u.session).collect(); v.sort_by_key(|p| p.started); v };
    for p in mine.iter().take(mine.len().saturating_sub(3)) { end(&app, &p.id).await; }
    if app.plays.all().iter().filter(|p| p.user == u.id).count() > 40 { return Err(E(StatusCode::TOO_MANY_REQUESTS, "Too many streams are open on this account.".into())); }
    let limit = if from.local { 0 } else { app.settings().remote_kbps as i64 };
    let limit = if a.max_kbps > 0 && (limit == 0 || a.max_kbps < limit) { a.max_kbps } else { limit };
    if a.kind == "channel" { return play_channel(&app, u, from, a, limit, &turn).await; }
    let id = if a.kind == "extra" { 0 } else { a.id.as_i64().ok_or_else(|| E::bad("Unknown item."))? };
    let (path, probe_json, file_id, label, sub, art, title_id): (String, String, i64, String, String, Option<String>, Option<i64>);
    let (mut next, mut saved) = (Value::Null, 0.0);
    if a.kind == "recording" {
        u.live()?;
        let lib: Option<i64> = sqlx::query_scalar("SELECT library_id FROM recordings WHERE id = ?").bind(id).fetch_optional(&app.db).await?.flatten();
        if !u.may_open(lib.unwrap_or(0)) { return Err(E::not_found()); }
        let start: i64;
        (path, probe_json, label, sub, start) = sqlx::query_as("SELECT path, probe, title, sub, start FROM recordings WHERE id = ? AND state = 'done'").bind(id).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
        (file_id, art, title_id) = (-id, Some(format!("rec:{id}.{start}")), None);
    } else if a.kind == "extra" {
        let (e, title, back, t) = extras::find(&app, &u, a.id.as_str().unwrap_or("")).await?;
        // Nobody asked what is in it before now.
        let p = crate::probe::file(&app.cfg.ffprobe, &e.path).await.map_err(|_| E(StatusCode::UNPROCESSABLE_ENTITY, "This video cannot be read. The file is probably damaged.".into()))?;
        (path, probe_json, file_id, label, sub, art, title_id) = (e.path.to_string_lossy().into_owned(), serde_json::to_string(&p)?, 0, title, e.name, back, Some(t));
    } else if a.kind == "movie" || a.kind == "episode" {
        let (col, season) = if a.kind == "movie" { ("t.id", "NULL, NULL, NULL") } else { ("e.id", "e.season, e.number, e.name") };
        type Row = (String, String, i64, String, Option<String>, i64, Option<i64>, Option<i64>, Option<String>);
        // The version somebody picked can be gone, for example because a better one replaced it. The largest takes its place.
        let r: Row = sqlx::query_as(&format!("SELECT f.path, f.probe, f.id, t.title, t.backdrop, t.id, {season} FROM files f JOIN titles t ON t.id = f.title_id LEFT JOIN episodes e ON e.id = f.episode_id WHERE {col} = ?1 AND {} ORDER BY f.id IS ?2 DESC, f.size DESC, f.id LIMIT 1", u.sees()))
            .bind(id).bind(a.file).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
        (path, probe_json, file_id, label, art, title_id) = (r.0, r.1, r.2, r.3, r.4, Some(r.5));
        sub = match (r.6, r.7) { (Some(s), Some(n)) if crate::parse::day_of(s, n).is_some() => crate::parse::called(r.8.as_deref().unwrap_or(""), s, n), (Some(s), Some(n)) => format!("S{s} E{n}{}", r.8.filter(|x| !x.is_empty()).map(|x| format!(" · {x}")).unwrap_or_default()), _ => String::new() };
        if !a.queue.is_empty() { next = json!(playlists::after(&app, &u, &a.queue, a.seed, Some((&a.kind, id))).await?); }
        else if a.kind == "episode" {
            let n: Option<(i64, i64, i64, String, Option<String>, i64)> = sqlx::query_as("SELECT e.id, e.season, e.number, e.name, e.still, (SELECT id FROM files WHERE episode_id = e.id LIMIT 1) FROM episodes e JOIN episodes c ON c.id = ? WHERE e.title_id = c.title_id AND (e.season, e.number) > (c.season, c.number) AND c.season > 0 ORDER BY e.season, e.number LIMIT 1").bind(id).fetch_optional(&app.db).await?;
            if let Some((i, s, n, name, still, f)) = n { next = json!({ "id": i, "season": s, "number": n, "name": crate::parse::called(&name, s, n), "still": still.unwrap_or(format!("frame:{f}")) }); }
        }
        saved = sqlx::query_scalar("SELECT position FROM progress WHERE user_id = ? AND kind = ? AND item_id = ?").bind(u.id).bind(&a.kind).bind(id).fetch_optional(&app.db).await?.unwrap_or(0.0);
    } else { return Err(E::bad("Unknown item.")); }

    let path = PathBuf::from(path);
    if !tokio::fs::metadata(&path).await.is_ok_and(|m| m.is_file()) { return Err(E(StatusCode::NOT_FOUND, "The file is not where it used to be. Is the drive connected?".into())); }
    let mut p: Probe = serde_json::from_str(&probe_json)?;
    if p.read < crate::probe::READS && let Ok(new) = crate::probe::file(&app.cfg.ffprobe, &path).await {
        let (table, key) = if a.kind == "recording" { ("recordings", id) } else { ("files", file_id) };
        sqlx::query(&format!("UPDATE {table} SET probe = ? WHERE id = ?")).bind(serde_json::to_string(&new)?).bind(key).execute(&app.db).await?; p = new;
    }
    let v = p.video.clone().unwrap_or_default();
    if v.width == 0 || v.height == 0 { return Err(E(StatusCode::UNPROCESSABLE_ENTITY, "The picture in this file cannot be read. The file is probably damaged.".into())); }
    let start = a.start.unwrap_or(saved).clamp(0.0, (p.duration - 1.0).max(0.0));
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if a.audio.is_none() && !a.lang.is_empty() { a.audio = p.audio.iter().position(|x| x.lang == a.lang && x.default).or_else(|| p.audio.iter().position(|x| x.lang == a.lang)); }
    let way = decide(&p, &ext, &a, limit);
    let why = if way == Way::Transcode {
        find_room(&app, &u, Some(&turn))?;
        // The normal limit assumes this device stops first. Count it too while our turn holds the new place.
        let max = app.settings().max_converts;
        if a.overlap && max > 0 {
            let starting = app.plays.starting.lock().unwrap();
            let used = app.plays.all().iter().filter(|p| p.mode == "transcode").count() + starting.iter().filter(|x| x.2 && x.0 != turn.1).count();
            if used as i64 >= max { return Err(E(StatusCode::CONFLICT, "Stop the previous conversion first.".into())); }
        }
        reason(&v, &a, limit, p.kbps)
    } else { "" };
    let audio = if p.audio.is_empty() { None } else { Some(a.audio.unwrap_or_else(|| p.audio.iter().position(|x| x.default).unwrap_or(0)).min(p.audio.len() - 1)) };
    let codec = audio.map(|i| p.audio[i].codec.as_str()).unwrap_or("");
    let scan_path = path.clone();
    let scan = tokio::task::spawn_blocking(move || sidecars(&scan_path));
    let quick = if way == Way::Direct { &[][..] } else { crate::probe::quick(&path).await };
    let mut job = Job { uhd: v.width > 1920 || v.height > 1080, auto: a.quality == 0, fps: v.fps, input: ["-protocol_whitelist", "file"].iter().chain(quick).map(|x| x.to_string()).collect(), src: path.to_string_lossy().into_owned(), seek: None, lead: 0.0, video: Vid::Copy { tag: (v.codec == "hevc" && !a.caps.ts).then_some("hvc1"), dolby: if v.dolby == 7 || a.caps.dolby { v.dolby } else { 0 } }, audio, copy_audio: a.mode != "transcode" && matches!(codec, "aac" | "eac3" | "ac3") && has(&a.caps.audio, codec) && common(audio.map(|i| &p.audio[i])), adts: codec == "aac" && p.ts(), surround: a.surround() && audio.is_some_and(|i| p.audio[i].channels > 2), live: false, ts: a.caps.ts && !matches!(v.codec.as_str(), "av1" | "vp9" | "vp8"), whole: None };
    let (mode, offset) = match way {
        Way::Direct => ("direct", 0.0),
        Way::Remux => {
            let found = if start > 0.5 && p.ts() { key_before(&app, &path, &p, start).await } else { None };
            let k = match found { Some(k) => k, None if start > 0.5 => copy_start(&app, &path, &p, start, quick).await, None => 0.0 };
            // From a second before the keyframe, and then exactly at it, picture and sound.
            if k > 0.0 { job.seek = Some(match found { Some(k) => { let from = (k - 1.0).max(0.0); Seek { from, cut: (k - from - 0.005).max(0.0), exact: false } } None => Seek { from: start, cut: 0.0, exact: false } }); }
            job.lead = (start - k).max(0.0);
            ("remux", k)
        }
        Way::Transcode => {
            let (mut h, mut kbps) = tier(a.quality);
            if limit > 0 && kbps > limit { kbps = limit.max(500); h = if kbps < 1200 { 480 } else if kbps < 3500 { h.min(720) } else { h }; }
            let (w, h) = fit(&v, h); let fluid = a.caps.fluid(w, h, kbps);
            if p.kbps > 0 { kbps = kbps.min((p.kbps * 2).max(2500)); }
            job.video = Vid::Encode { w, h, kbps, hdr: Hdr::of(&v), name: colors(&v), deint: v.interlaced, fluid, slow: v.turned || v.codec == "av1" && !app.plays.av1.load(Relaxed), burn: a.burn.filter(|b| *b < p.subs.len()).map(|b| (b, v.width)) };
            if start > 0.0 {
                let from = if p.ts() { (key_before(&app, &path, &p, start).await.unwrap_or(start - 10.0) - 0.7).max(0.0) } else { start };
                job.seek = Some(Seek { from, cut: start - from, exact: true });
            }
            ("transcode", start)
        }
    };
    let stream = if mode == "direct" { None } else { Some(Stream::start(&app, job, &v, None).await?) };
    let pid = random_id(24);
    let (sides, tracks, (markers, over), previews) = tokio::join!(
        scan,
        async { if file_id > 0 { online::of(&app, file_id).await } else { Ok(vec![]) } },
        async {
            let mut markers = if a.kind == "recording" || a.kind == "extra" { vec![] } else { crate::marks::of(&app, file_id, &p).await };
            let over = crate::marks::over(&markers, p.duration);
            markers.extend(crate::ads::of(&app, file_id, &path, &markers).await);
            (markers, over)
        },
        crate::previews::about(&app, file_id, &pid),
    );
    let sides = sides?;
    let mut subs: Vec<Value> = sides.iter().enumerate().map(|(i, s)| json!({ "id": format!("x{i}"), "lang": s.lang, "title": s.title, "forced": s.forced, "default": false, "text": true, "url": format!("/api/stream/{pid}/sub/x{i}.vtt") })).collect();
    subs.extend(tracks?.iter().map(|(i, l, t)| online::track(*i, l, t, &format!("/api/stream/{pid}"))));
    subs.extend(p.subs.iter().enumerate().map(|(i, s)| json!({ "id": i.to_string(), "lang": s.lang, "title": s.title, "forced": s.forced, "default": s.default, "text": s.text, "index": i, "url": if s.text { Some(format!("/api/stream/{pid}/sub/{i}.vtt")) } else { None } })));
    let full = if sub.is_empty() { label.clone() } else { format!("{label} · {sub}") };
    let res = json!({
        "id": pid, "mode": mode, "url": format!("/api/stream/{pid}/{}", if mode == "direct" { format!("file.{ext}") } else { "index.m3u8".into() }), "hls": mode != "direct",
        "offset": offset, "start": start, "duration": p.duration, "title": label, "subtitle": sub, "titleId": title_id, "file": (file_id > 0).then_some(file_id), "art": art, "next": next,
        "audio": describe_audio(&p), "audioIndex": audio, "subs": subs, "markers": markers, "chapters": p.chapters, "height": lines(&v),
        "previews": previews, "local": from.local, "kbps": p.kbps, "overlap": true,
    });
    let note = Note::new(&u, &label, &sub, title_id, why);
    app.plays.map.lock().unwrap().insert(pid.clone(), Arc::new(Play { id: pid, user: u.id, session: u.session, name: u.name, device_local: from.local, kind: a.kind, item: id.to_string(), item_id: id, label: full, art, mode, source: Some(Source { path, probe: p.clone(), sides, previews: file_id }), stream, duration: p.duration, over, started: now(), state: Mutex::new(Seen { at: now(), position: start, paused: false }), seg: AtomicUsize::new(0), opened: OnceLock::new(), keen: a.seen.is_some(), seen: a.seen.is_some_and(|s| s > 0.0), few: !a.caps.whole, note, probe: p, ext, track: audio, diary: Default::default() }));
    Ok(Json(res))
}

async fn play_channel(app: &Arc<App>, u: User, from: Origin, a: Ask, limit: i64, turn: &Turn<'_>) -> R<Json<Value>> {
    u.live()?;
    let id = a.id.as_str().unwrap_or("").to_string();
    let c = crate::live::channel(app, &id).await?;
    let hold = tuner::tune(app, &id, Why::View).await?;
    let t = hold.tuner.clone();
    t.ready(0.0).await?;
    let _one = t.gate.lock().await;
    let probe = match c.codecs.as_deref().and_then(|c| serde_json::from_str::<Probe>(c).ok()).filter(|_| a.mode.is_empty() && !t.borrowed()) { Some(p) => p, None => t.probe(app).await? };
    let v = probe.video.clone().ok_or_else(|| E(StatusCode::BAD_GATEWAY, "This channel is not sending any video.".into()))?;
    let copy = a.caps.shows(&v) && a.mode != "transcode" && limit == 0 && (a.quality == 0 || lines(&v) <= a.quality + a.quality / 8);
    if !copy { find_room(app, &u, Some(turn))?; }
    let why = if copy { "" } else { reason(&v, &a, limit, i64::MAX) };
    let video = if copy { Vid::Copy { tag: (v.codec == "hevc" && !a.caps.ts).then_some("hvc1"), dolby: 0 } } else {
        let (mut h, mut k) = tier(a.quality);
        if limit > 0 && k > limit { k = limit.max(500); h = if k < 1200 { 480 } else if k < 3500 { h.min(720) } else { h }; }
        let (w, h) = fit(&v, h);
        Vid::Encode { w, h, kbps: k, hdr: Hdr::of(&v), name: colors(&v), deint: v.interlaced, fluid: a.caps.fluid(w, h, k), slow: false, burn: None }
    };
    let audio = if probe.audio.is_empty() { None } else { Some(a.audio.or_else(|| probe.audio.iter().position(|x| !a.lang.is_empty() && x.lang == a.lang)).unwrap_or(0).min(probe.audio.len() - 1)) };
    let surround = a.surround() && audio.is_some_and(|i| probe.audio[i].channels > 2);
    let key = format!("{id}|{}|{audio:?}|{surround}|{}", if a.caps.ts { "ts" } else { "mp4" }, match &video { Vid::Copy { .. } => "copy".into(), Vid::Encode { h, kbps, fluid, .. } => format!("{h}-{kbps}-{fluid}") });
    let w = t.window();
    let live = t.live(copy);
    let at = if let Some(clock) = &a.live_clock {
        clock.at(&t, a.start.unwrap_or(0.0))
    } else {
        let limit = if a.start.is_some_and(|s| s > live) {
            crate::jellyfin::native::live_edge(app, u.session, &id).unwrap_or(live).min(w.edge)
        } else { live };
        a.start.map(|s| s.clamp(w.from, limit.max(w.from))).unwrap_or(live).max(a.seen.map_or(f64::MIN, |s| s.min(w.edge)))
    };
    let pid = random_id(24);
    let mode = if copy { "remux" } else { "transcode" };
    t.about(&v);
    let make = |stream: Arc<Stream>, seg: usize| Play { id: pid.clone(), user: u.id, session: u.session, name: u.name.clone(), device_local: from.local, kind: "channel".into(), item: id.clone(), item_id: 0, label: c.name.clone(), art: None, mode, source: None, stream: Some(stream), duration: 0.0, over: None, started: now(), state: Mutex::new(Seen { at: now(), position: at, paused: false }), seg: AtomicUsize::new(seg), opened: OnceLock::new(), keen: a.seen.is_some(), seen: a.seen.is_some_and(|s| s > 0.0), few: !a.caps.whole, note: Note::new(&u, &c.name, "", None, why), probe: probe.clone(), ext: String::new(), track: audio, diary: Default::default() };
    if !app.plays.join(&key, at, make) {
        let mark = if a.caps.ts && a.seen.is_some_and(|s| s > 0.0) { t.onward(at) } else { t.mark(at) }.ok_or_else(|| E(StatusCode::BAD_GATEWAY, "This channel is not sending any video.".into()))?;
        let s = Stream::start(app, Job { uhd: false, auto: false, fps: v.fps, input: ["-f", "mpegts"].map(String::from).into(), src: "pipe:0".into(), seek: None, lead: 0.0, video, audio, copy_audio: false, adts: false, surround, live: true, ts: a.caps.ts, whole: None }, &v, Some((key, hold, mark))).await?;
        app.plays.map.lock().unwrap().insert(pid.clone(), Arc::new(make(s, 0)));
    }
    // Numbered from 1970, so there is no last one.
    let pictures = app.settings().previews.then(|| json!({ "every": tuner::PICTURES, "count": i32::MAX, "width": crate::previews::WIDTH, "height": crate::previews::WIDTH * 9 / 16, "url": format!("/api/stream/{pid}/preview/") }));
    Ok(Json(json!({ "id": pid, "previews": pictures, "mode": mode, "url": format!("/api/stream/{pid}/index.m3u8?at={at:.3}"), "hls": true, "live": true, "window": t.steady(), "signal": t.meter.lock().unwrap().json(), "offset": 0, "start": at, "duration": 0, "title": c.name, "subtitle": "", "art": format!("logo:{id}"), "audio": describe_audio(&probe), "audioIndex": audio, "subs": [], "markers": [], "chapters": [], "height": v.height })))
}

#[derive(Deserialize)]
pub struct Ping { position: f64, #[serde(default)] paused: bool, /// What the player counted. Older apps leave it out.
    #[serde(default)] stats: Value }
pub async fn ping(State(app): S, u: User, from: Origin, P(id): P<String>, Json(b): Json<Ping>) -> R<Json<Value>> {
    let p = app.plays.get(&id)?;
    if p.user != u.id { return Err(E::not_found()); }
    {
        let drops = p.tuner().map(|t| t.drops()); let mut d = p.diary.lock().unwrap();
        if let Some(h) = Heard::read(&b.stats) { d.note(h, b.position); }
        if let Some(n) = drops { d.source(n, b.position); }
    }
    record(&app, &p, !b.paused && !p.state.lock().unwrap().paused).await;
    { let mut s = p.state.lock().unwrap(); *s = Seen { at: now(), position: b.position, paused: b.paused }; }
    // Whoever left the house or came home with a video has other limits now, so the app asks for it anew.
    let again = p.device_local != from.local && app.settings().remote_kbps > 0;
    if let Some(l) = p.stream.as_ref().and_then(|s| s.live.as_ref()) { let tuner = l.hold.lock().unwrap().as_ref().map(|h| h.tuner.clone()); return Ok(Json(json!({ "again": again, "window": tuner.as_ref().map(|t| t.steady()), "signal": tuner.as_ref().and_then(|t| t.meter.lock().unwrap().json()) }))); }
    if p.kind == "movie" || p.kind == "episode" { catalog::save_progress(&app, u.id, &p.kind, p.item_id, b.position, p.duration, p.over).await?; }
    // No pieces in reserve can mean the conversion itself is holding up playback.
    Ok(Json(json!({ "again": again, "ahead": p.ahead() })))
}
/// Adds the time since the last word from the player to the history.
async fn record(app: &App, p: &Play, watching: bool) {
    if p.kind == "extra" { return; }
    let n = &p.note; let mut l = n.log.lock().await;
    let gap = l.last.elapsed().as_secs_f64().min(25.0); l.last = Instant::now();
    if watching { l.secs += gap; }
    // Looking into something for a moment is not watching it.
    if l.secs < 20.0 { return; }
    let (heard, events) = { let d = p.diary.lock().unwrap(); (d.heard.clone(), d.events.clone()) };
    // Trouble right before a pause counts too.
    let told = (events.len(), heard.as_ref().map(|h| h.stalls).unwrap_or(0));
    if !watching && told == l.told { return; }
    l.told = told;
    let r = async {
        if l.row.is_none() { l.row = Some(insight::begin(app, insight::Sitting { user: p.user, kind: &p.kind, item: &p.item, title_id: n.title_id, title: &n.title, sub: &n.sub, art: p.art.as_deref(), device: &n.device, platform: &n.platform, local: p.device_local, mode: p.mode, duration: p.duration }, l.secs).await?); }
        insight::carry_on(app, l.row.as_ref().unwrap(), insight::Sofar { secs: l.secs, bytes: n.bytes.load(Relaxed) as i64, mode: p.mode, heard: heard.as_ref(), events: &events, facts: &p.facts() }).await
    }.await;
    if let Err(e) = r { tracing::warn!("history: {e:#}"); }
}
/// How fast each stream goes, smoothed: pieces are fetched in bursts.
pub fn rates(app: &App, secs: u64) { app.listens.rates(secs); for p in app.plays.all() { let n = &p.note; let b = n.bytes.load(Relaxed); let now = (b - n.before.swap(b, Relaxed)) * 8 / 1000 / secs; let was = n.kbps.load(Relaxed); let k = if was == 0 { now } else { (was * 3 + now) / 4 }; n.kbps.store(k, Relaxed); p.diary.lock().unwrap().point(k); } }
#[derive(Deserialize)]
pub struct Bye { #[serde(default)] message: String }
/// The owner stops someone's stream. It stays stopped for a minute, or the player would simply start it again.
pub async fn end_for(State(app): S, _: Admin, P(id): P<String>, Json(b): Json<Bye>) -> R<Json<Value>> {
    let (session, kind, item) = match app.listens.session_of(&id) {
        Some(s) => (s, "track".into(), String::new()),
        None => { let p = app.plays.get(&id)?; (p.session, p.kind.clone(), p.item.clone()) }
    };
    let m: String = b.message.trim().chars().take(200).collect();
    { let mut h = app.plays.halted.lock().unwrap(); h.retain(|_, (t, _)| *t > now()); h.insert((session, kind, item), (now() + 60, if m.is_empty() { "The owner of this server stopped this stream.".into() } else { m })); }
    end_session(&app, session).await;
    Ok(Json(json!({})))
}
pub async fn stop(State(app): S, u: User, P(id): P<String>) -> R<Json<Value>> {
    if let Ok(p) = app.plays.get(&id) && (p.user == u.id || u.admin) { end(&app, &id).await; }
    Ok(Json(json!({})))
}
/// Everything about one stream, for the panel in the player and for the owner. Asked for every few seconds while someone looks at it.
pub async fn look(State(app): S, u: User, P(id): P<String>) -> R<Json<Value>> {
    let p = app.plays.get(&id)?;
    if p.user != u.id && !u.admin { return Err(E::not_found()); }
    let mut v = p.facts();
    let d = p.diary.lock().unwrap();
    v["mode"] = json!(p.mode); v["kbps"] = json!(p.note.kbps.load(Relaxed)); v["bytes"] = json!(p.note.bytes.load(Relaxed)); v["started"] = json!(p.started); v["ahead"] = json!(p.ahead());
    v["channel"] = json!(p.tuner().map(|t| t.report(&app)));
    v["heard"] = json!(d.heard); v["events"] = json!(d.events); v["past"] = json!(d.past);
    Ok(Json(v))
}
impl Play {
    fn tuner(&self) -> Option<Arc<tuner::Tuner>> { Some(self.stream.as_ref()?.live.as_ref()?.hold.lock().unwrap().as_ref()?.tuner.clone()) }
    /// Seconds the server has ready beyond what the player asked for. Close to nothing means that it cannot keep up.
    /// Nothing of a live channel can be made in advance.
    fn ahead(&self) -> Option<f64> { self.stream.as_ref().filter(|s| s.live.is_none()).map(|s| s.run.lock().unwrap().ahead) }
    fn facts(&self) -> Value {
        let from = self.track.and_then(|i| self.probe.audio.get(i)).map(|a| a.channels);
        let sent = match &self.stream { None => Sent::File, Some(s) => {
            let j = &s.job; let ts = j.ts;
            let sound = match from { None => Sound::None, Some(_) if j.copy_audio => Sound::Same, Some(n) => Sound::Made { channels: if j.surround { n.min(6) } else { 2 } } };
            let run = s.run.lock().unwrap();
            match j.video { Vid::Copy { .. } => Sent::Same { ts, sound }, Vid::Encode { w, h, kbps, hdr, .. } => Sent::Made { ts, sound, w, h, kbps, flat: hdr != Hdr::No, encoder: run.encoder.label(), reduced: run.reduced } }
        } };
        quality::facts(&self.probe, &self.ext, self.track, sent, self.note.why)
    }
}
pub async fn active(State(app): S, _: Admin) -> R<Json<Value>> { Ok(Json(json!(active_list(&app)))) }
pub fn active_list(app: &App) -> Vec<Value> {
    let mut v = app.plays.all();
    v.sort_by_key(|p| p.started);
    let mut out: Vec<Value> = v.iter().map(|p| { let facts = p.facts(); let heard = p.diary.lock().unwrap().heard.clone(); let s = p.state.lock().unwrap(); let behind = p.stream.as_ref().and_then(|s| s.live.as_ref()).and_then(|l| Some((l.hold.lock().unwrap().as_ref()?.tuner.steady().edge - s.position).max(0.0))); json!({ "facts": facts, "heard": heard, "ahead": p.ahead(), "behind": behind, "session": p.session, "device": p.note.device, "platform": p.note.platform, "hue": p.note.hue, "face": p.note.face, "why": p.note.why, "kbps": p.note.kbps.load(Relaxed), "on": app.controls.on(p.session), "height": p.probe.video.as_ref().map(|v| v.height), "id": p.id, "user": p.name, "kind": p.kind, "item": p.item, "label": p.label, "art": p.art, "mode": p.mode, "local": p.device_local, "position": s.position, "duration": p.duration, "paused": s.paused, "started": p.started }) }).collect(); out.extend(app.listens.active()); out
}

pub(crate) async fn serve_file(app: &Arc<App>, id: &str, name: &str, req: Request) -> R<Response> {
    let p = app.plays.get(id)?;
    p.state.lock().unwrap().at = now();
    let r = piece(app, &p, name, req).await?;
    let app = app.clone();
    Ok(r.map(|b| Body::from_stream(b.into_data_stream().inspect(move |d| if let Ok(d) = d { p.note.bytes.fetch_add(d.len() as u64, Relaxed); app.health.sent.fetch_add(d.len() as u64, Relaxed); }))))
}
/// The random play id is the key here: players fetch these without cookies or headers.
pub async fn file(State(app): S, P((id, name)): P<(String, String)>, req: Request) -> R<Response> {
    serve_file(&app, &id, &name, req).await
}
async fn piece(app: &App, p: &Play, name: &str, req: Request) -> R<Response> {
    if let Some(n) = name.strip_prefix("sub/") { return subtitle(app, p, n).await; }
    if let (Some(n), Some(t)) = (name.strip_prefix("preview/").and_then(|n| n.strip_suffix(".jpg")), p.tuner()) {
        let (b, sure) = t.picture(app, n.parse().map_err(|_| E::not_found())?).await.ok_or_else(E::not_found)?;
        return Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, if sure { "private, max-age=86400" } else { "no-store" })], b.to_vec()).into_response());
    }
    if name == "previews.bif" || name.starts_with("preview/") {
        let s = p.source.as_ref().ok_or_else(E::not_found)?; let bif = crate::previews::path(app, s.previews);
        if name == "previews.bif" { return Ok(ServeFile::new_with_mime(bif, &"application/octet-stream".parse()?).oneshot(req).await?.map(Body::new)); }
        let n: usize = name.trim_start_matches("preview/").trim_end_matches(".jpg").parse().map_err(|_| E::not_found())?;
        let b = crate::previews::picture(&bif, n).await.map_err(|_| E::not_found())?;
        return Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=86400")], b).into_response());
    }
    if name.starts_with("file.") {
        let s = p.source.as_ref().filter(|_| p.mode == "direct").ok_or_else(E::not_found)?;
        let mut r = ServeFile::new(&s.path).oneshot(req).await?.map(Body::new);
        if name.ends_with(".mkv") { r.headers_mut().insert(header::CONTENT_TYPE, "video/x-matroska".parse()?); }
        return Ok(r);
    }
    let s = p.stream.as_ref().ok_or_else(E::not_found)?;
    if name == "index.m3u8" {
        let mut t = s.ready(app).await?;
        let at = req.uri().query().and_then(|q| q.strip_prefix("at=")).and_then(|t| t.parse().ok());
        // Somebody who carries on where the channel fell silent waits for something new, instead of seeing the last piece again and again.
        if let (Some(l), Some(at)) = (&s.live, at) {
            let mut news = l.updates.subscribe();
            let wait = async {
                loop {
                    { let g = l.segs.lock().unwrap(); if g.over || g.fresh(at, s.job.ts, p.seen) { break; } }
                    if s.run.lock().unwrap().gone || news.changed().await.is_err() { break; }
                }
            };
            let _ = tokio::time::timeout(Duration::from_secs(35), wait).await;
        }
        // Whoever just ran dry would again at the next silence like it, so a little more is put by first, once.
        if let (Some(l), Some(at), true, None) = (&s.live, at, p.seen && s.job.ts, p.opened.get()) { for _ in 0..20 { let short = l.hold.lock().unwrap().as_ref().is_some_and(|h| at > h.tuner.live(true)); if !short { break; } tokio::time::sleep(Duration::from_millis(100)).await; } }
        let few = p.few && s.job.ts && p.opened.get_or_init(Instant::now).elapsed() < Duration::from_millis(2500);
        if let Some(l) = &s.live { t = l.segs.lock().unwrap().playlist(at, p.seen, s.job.ts, few, p.keen); }
        else if few { t = head(&t); }
        else { t = t.replacen("#EXT-X-PLAYLIST-TYPE:EVENT", "#EXT-X-PLAYLIST-TYPE:EVENT\n#EXT-X-START:TIME-OFFSET=0,PRECISE=YES", 1); }
        return Ok(([(header::CONTENT_TYPE, "application/vnd.apple.mpegurl"), (header::CACHE_CONTROL, "no-store")], t).into_response());
    }
    let stem = name.strip_suffix(".m4s").or(name.strip_suffix(".mp4")).or(name.strip_suffix(".ts")).ok_or_else(E::not_found)?;
    if !stem.bytes().all(|b| b.is_ascii_alphanumeric()) { return Err(E::not_found()); }
    if let Ok(n) = stem.parse::<usize>() { p.seg.store(n, Relaxed); let mut r = s.run.lock().unwrap(); r.asked = if s.live.is_some() { r.asked.max(n) } else { n }; }
    let path = s.dir.join(name);
    for _ in 0..if s.live.is_some() { 1 } else { 100 } { if path.exists() { break; } tokio::time::sleep(Duration::from_millis(100)).await; }
    Ok(ServeFile::new_with_mime(path, &if name.ends_with(".ts") { "video/mp2t" } else { "video/mp4" }.parse()?).oneshot(req).await?.map(Body::new))
}

/// How long each piece is.
fn pieces(playlist: &str) -> impl Iterator<Item = f64> + '_ { playlist.lines().filter_map(|l| l.strip_prefix("#EXTINF:")?.split(',').next()?.parse().ok()) }
// Require two complete pieces and enough video to outlast a one-second playlist reload.
fn opening_ready(playlist: &str, since_first: Duration) -> bool {
    let mut lengths = pieces(playlist);
    let (Some(a), Some(b)) = (lengths.next(), lengths.next()) else { return false };
    if a + b < OPEN_BUFFER || !playlist.lines().any(|l| l == "#EXT-X-TARGETDURATION:1") { return false; }
    // If making the second piece took longer than playing it, keep an extra
    // piece in reserve. Allow two polling ticks for scheduling jitter.
    since_first.as_secs_f64() <= b + 0.08 || lengths.next().is_some_and(|c| a + b + c >= 2.0)
}
/// Whether a player that begins `lead` seconds in has enough to go on. It looks for new pieces only once the time of its longest piece has passed,
/// and stands still when that comes after the last one it knows of.
fn enough(playlist: &str, lead: f64) -> bool {
    let (sum, most) = pieces(playlist).fold((0.0, 0f64), |(s, m), x| (s + x, m.max(x)));
    playlist.contains("#EXT-X-ENDLIST") || sum - lead > most + 1.5
}
/// The first few pieces of a playlist, as if the rest did not exist yet.
fn head(playlist: &str) -> String { let mut n = 0; playlist.split_inclusive('\n').filter(|l| *l != "#EXT-X-ENDLIST\n").take_while(|l| { if l.starts_with("#EXTINF") { n += 1; } n <= FEW }).collect() }

async fn subtitle(app: &App, p: &Play, name: &str) -> R<Response> {
    let s = p.source.as_ref().ok_or_else(E::not_found)?;
    let which = name.strip_suffix(".vtt").ok_or_else(E::not_found)?;
    if let Some(i) = which.strip_prefix('f') { return online::text(app, s.previews, i.parse().map_err(|_| E::not_found())?).await; }
    if let Some(i) = which.strip_prefix('x') { return as_vtt(app, &s.sides.get(i.parse::<usize>()?).ok_or_else(E::not_found)?.path, "0:s:0", true).await; }
    let i: usize = which.parse()?;
    if !s.probe.subs.get(i).is_some_and(|x| x.text) { return Err(E::not_found()); }
    as_vtt(app, &s.path, &format!("0:s:{i}"), false).await
}
/// Turns subtitles into the kind every player reads, and keeps them. `alone` is a file with nothing else in it.
pub async fn as_vtt(app: &App, src: &Path, map: &str, alone: bool) -> R<Response> {
    let m = tokio::fs::metadata(src).await?;
    let out = app.cfg.data.join("subs").join(format!("{}.vtt", &sha(format!("{}|{map}|{}|{:?}", src.display(), m.len(), m.modified().ok()))[..32]));
    if !out.exists() {
        let mut c = Command::new(&app.cfg.ffmpeg);
        c.args(["-v", "error", "-nostdin"]);
        // Old subtitle files are often Windows-1252 rather than UTF-8.
        if alone && std::str::from_utf8(&tokio::fs::read(src).await?).is_err() { c.args(["-sub_charenc", "CP1252"]); }
        let tmp = out.with_extension(random_id(6));
        c.args(crate::probe::quick(src).await).arg("-i").arg(src).args(["-map", map, "-f", "webvtt", "-y"]).arg(&tmp).stdin(Stdio::null()).kill_on_drop(true);
        if !c.status().await?.success() { let _ = tokio::fs::remove_file(&tmp).await; return Err(E(StatusCode::UNPROCESSABLE_ENTITY, "These subtitles could not be read.".into())); }
        tokio::fs::rename(&tmp, &out).await?;
    }
    Ok(([(header::CONTENT_TYPE, "text/vtt; charset=utf-8"), (header::CACHE_CONTROL, "private, max-age=86400")], tokio::fs::read(out).await?).into_response())
}

/* ---------- Videos to take along ---------- */

/// What a download is made from, and what the app has to know to play it without the server.
pub struct Taken { pub path: PathBuf, pub ext: String, pub name: String, pub long: f64, pub size: i64, pub about: Value, probe: Probe }
pub async fn to_take(app: &App, u: &User, kind: &str, id: i64, file: Option<i64>, key: &str) -> R<Taken> {
    let (col, more) = match kind { "movie" => ("t.kind = 'movie' AND t.id", "NULL, NULL, NULL, NULL"), "episode" => ("e.id", "e.season, e.number, e.name, e.still"), _ => return Err(E::bad("Movies and episodes can be downloaded.")) };
    type Row = (String, String, i64, i64, i64, String, Option<i64>, Option<String>, Option<String>, Option<i64>, Option<i64>, Option<String>, Option<String>);
    let r: Row = sqlx::query_as(&format!("SELECT f.path, f.probe, f.id, f.size, t.id, t.title, t.year, t.poster, t.backdrop, {more} FROM files f JOIN titles t ON t.id = f.title_id LEFT JOIN episodes e ON e.id = f.episode_id WHERE {col} = ?1 AND {} ORDER BY f.id IS ?2 DESC, f.size DESC, f.id LIMIT 1", u.sees())).bind(id).bind(file).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
    let path = PathBuf::from(&r.0); if !path.is_file() { return Err(E(StatusCode::NOT_FOUND, "The file is not where it used to be. Is the drive connected?".into())); }
    let probe: Probe = serde_json::from_str(&r.1)?; let mut markers = crate::marks::of(app, r.2, &probe).await;
    let ads = crate::ads::of(app, r.2, &path, &markers).await; markers.extend(ads);
    // Only text can be taken along on its own. Pictures of text stay in the file.
    let at = format!("/api/downloads/{key}/sub"); let mut subs: Vec<Value> = sidecars(&path).iter().enumerate().map(|(i, s)| json!({ "id": format!("x{i}"), "lang": s.lang, "title": s.title, "forced": s.forced, "url": format!("{at}/x{i}.vtt") })).collect();
    subs.extend(online::of(app, r.2).await?.iter().map(|(i, l, t)| json!({ "id": format!("f{i}"), "lang": l, "title": t, "forced": false, "url": format!("{at}/f{i}.vtt") })));
    subs.extend(probe.subs.iter().enumerate().filter(|(_, s)| s.text).map(|(i, s)| json!({ "id": i.to_string(), "lang": s.lang, "title": s.title, "forced": s.forced, "url": format!("{at}/{i}.vtt") })));
    let code = match (r.9, r.10) { (Some(s), Some(n)) => format!(" S{s:02}E{n:02}"), _ => r.6.map(|y| format!(" ({y})")).unwrap_or_default() };
    let about = json!({ "kind": kind, "item": id, "file": r.2, "titleId": r.4, "title": r.5, "year": r.6, "poster": r.7, "backdrop": r.8, "season": r.9, "number": r.10, "name": r.11, "still": r.12.or(r.9.map(|_| format!("frame:{}", r.2))), "subs": subs, "markers": markers, "over": crate::marks::over(&markers, probe.duration), "chapters": probe.chapters });
    Ok(Taken { ext: path.extension().and_then(|e| e.to_str()).unwrap_or("mkv").to_lowercase(), name: format!("{}{code}", r.5), long: probe.duration, size: r.3, about, path, probe })
}
/// The words of a download, by the same names the player uses.
pub async fn taken_sub(app: &App, path: &Path, file: i64, probe: &Value, name: &str) -> R<Response> {
    let which = name.strip_suffix(".vtt").ok_or_else(E::not_found)?;
    if let Some(i) = which.strip_prefix('f') { return online::text(app, file, i.parse().map_err(|_| E::not_found())?).await; }
    if let Some(i) = which.strip_prefix('x') { return as_vtt(app, &sidecars(path).get(i.parse::<usize>()?).ok_or_else(E::not_found)?.path, "0:s:0", true).await; }
    if !probe.as_array().is_some_and(|s| s.iter().any(|x| x["id"] == which)) { return Err(E::not_found()); }
    as_vtt(app, path, &format!("0:s:{}", which.parse::<usize>()?), false).await
}
/// ffmpeg for a smaller copy: one film in one MP4 that every phone plays.
pub fn copy_of(app: &App, t: &Taken, quality: i64, to: &Path, progress: &Path, hw: &Hw) -> Command {
    let p = &t.probe; let v = p.video.clone().unwrap_or_default(); let (h, kbps) = tier(quality); let (w, h) = fit(&v, h);
    let video = Vid::Encode { w, h, kbps: if p.kbps > 0 { kbps.min((p.kbps * 2).max(1500)) } else { kbps }, hdr: Hdr::of(&v), name: colors(&v), deint: v.interlaced, fluid: false, slow: v.turned || v.codec == "av1" && !app.plays.av1.load(Relaxed), burn: None };
    let audio = (!p.audio.is_empty()).then(|| p.audio.iter().position(|x| x.default).unwrap_or(0));
    let job = Job { uhd: false, auto: false, fps: v.fps, input: ["-protocol_whitelist", "file"].map(String::from).into(), src: t.path.to_string_lossy().into_owned(), seek: None, lead: 0.0, video, audio, copy_audio: false, adts: false, surround: false, live: false, ts: false, whole: Some((to.into(), progress.into())) };
    let hw = if app.plays.tone.load(Relaxed) { &hw.clone().toned(&job) } else { hw };
    let mut c = Command::new(&app.cfg.ffmpeg); c.args(args(&job, hw, Path::new("."), false)).current_dir(app.cfg.data.join("cache")).env("CUDA_CACHE_PATH", app.cfg.data.join("gpu")).env("MESA_SHADER_CACHE_DIR", app.cfg.data.join("gpu")).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    c
}

#[derive(Serialize)]
pub struct Disk { pub free: u64, pub total: u64 }
#[cfg(unix)]
pub fn disk(p: &Path) -> Option<Disk> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs only writes to the struct it is given, and the path is a valid C string.
    unsafe { let mut s: libc::statvfs = std::mem::zeroed(); (libc::statvfs(c.as_ptr(), &mut s) == 0).then(|| Disk { free: s.f_bavail as u64 * s.f_frsize as u64, total: s.f_blocks as u64 * s.f_frsize as u64 }) }
}
#[cfg(not(unix))]
pub fn disk(_: &Path) -> Option<Disk> { None }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe::Audio;
    fn file(v: &str, a: &str, f: &str) -> Probe { Probe { format: f.into(), duration: 100.0, kbps: 5000, video: Some(Video { codec: v.into(), width: 1920, height: 1080, bits: 8, ..Default::default() }), audio: vec![Audio { codec: a.into(), channels: 6, default: true, ..Default::default() }, Audio { codec: "aac".into(), ..Default::default() }], ..Default::default() } }
    fn ask() -> Ask { Ask { kind: "movie".into(), id: json!(1), file: None, start: None, seen: None, queue: String::new(), seed: 0, caps: Caps { containers: vec!["mp4".into()], video: vec!["h264".into()], audio: vec!["aac".into()], ..Default::default() }, audio: None, lang: String::new(), burn: None, quality: 0, overlap: false, max_kbps: 0, live_clock: None, mode: String::new() } }
    #[test] fn opening_segments_and_encoder_queues() {
        let mut job = Job { uhd: false, auto: false, fps: 24.0, input: vec![], src: "pipe:0".into(), seek: None, lead: 0.0,
            video: Vid::Encode { w: 1280, h: 720, kbps: 4000, hdr: Hdr::No, name: None, deint: false, fluid: false, slow: false, burn: None },
            audio: Some(0), copy_audio: false, adts: false, surround: false, live: true, ts: false, whole: None };
        let flags = |job: &Job, hw| args(job, &hw, Path::new("cache"), false).join(" ");
        let live = flags(&job, Hw::Off);
        assert!(live.contains("-threads:v 2 -i pipe:0"));
        assert!(live.contains("-x264-params rc-lookahead=2:sync-lookahead=0:bframes=2"));
        assert!(live.contains("-hls_time 0.65 ") && live.contains("if(lt(n_forced,3),n_forced*0.65,n_forced-0.85)"));
        job.ts = true;
        assert!(flags(&job, Hw::Off).contains("-hls_time 2 "));
        job.ts = false;
        let unchanged = |s: String| assert!(!s.contains("-threads:v") && !s.contains("-x264-params"));
        unchanged(flags(&job, Hw::Nvenc));
        job.live = false;
        let vod = flags(&job, Hw::Off);
        assert!(vod.contains("-hls_time 1.6 ") && vod.contains("min(n_forced,2)*1.6+max(0,n_forced-2)*2"));
        assert!(flags(&job, Hw::Vaapi("gpu".into())).contains("-threads:v 1 -i"));
        unchanged(vod);
        job.live = true;
        job.video = Vid::Copy { tag: None, dolby: 0 };
        unchanged(flags(&job, Hw::Off));
    }
    #[test] fn fallback_playlist_waits_for_a_safe_reload() {
        let list = |target, lengths: &[f64]| format!("#EXTM3U\n#EXT-X-TARGETDURATION:{target}\n{}",
            lengths.iter().enumerate().map(|(i, d)| format!("#EXTINF:{d},\n{i:06}.m4s\n")).collect::<String>());
        assert!(!opening_ready(&list(1, &[0.65]), Duration::ZERO));
        assert!(!opening_ready(&list(1, &[0.5, 0.5]), Duration::ZERO));
        assert!(!opening_ready(&list(2, &[0.65, 0.65]), Duration::ZERO));
        let first = list(1, &[0.65, 0.65]);
        assert!(opening_ready(&first, Duration::from_millis(680)));
        assert!(!opening_ready(&first, Duration::from_millis(850)));
        assert!(opening_ready(&list(1, &[0.65, 0.65, 0.85]), Duration::from_millis(1800)));
        assert!(!enough(&first, 0.0));
    }
    #[test] fn hdr_movie_conversion() {
        let mut job = Job { uhd: false, auto: false, fps: 24.0, input: vec![], src: "movie.mp4".into(), seek: None, lead: 0.0,
            video: Vid::Encode { w: 1920, h: 1080, kbps: 12000, hdr: Hdr::Pq, name: None, deint: false, fluid: false, slow: false, burn: None },
            audio: None, copy_audio: false, adts: false, surround: false, live: false, ts: false, whole: None };
        let flags = |job: &Job, hw| args(job, &hw, Path::new("cache"), false).join(" ");
        let cpu = flags(&job, Hw::Off);
        assert!(cpu.contains("scale=1920:1080:flags=bilinear:in_color_matrix=bt2020:in_range=tv,format=gbrp16le,lut3d=file=pq.cube"));
        assert!(cpu.contains("sidedata=delete:type=MASTERING_DISPLAY_METADATA,sidedata=delete:type=CONTENT_LIGHT_LEVEL,setparams=colorspace=bt709"));
        if let Vid::Encode { hdr, .. } = &mut job.video { *hdr = Hdr::Hlg; }
        let gpu = flags(&job, Hw::Vaapi("gpu".into()));
        assert!(gpu.contains("scale_vaapi=w=1920:h=1080:format=p010") && gpu.contains("lut3d=file=hlg.cube") && !gpu.contains("flags=bilinear"));
        job.whole = Some(("out.mp4".into(), "progress".into()));
        assert!(!flags(&job, Hw::Off).contains("-x264-params"));
        job.video = Vid::Copy { tag: Some("hvc1"), dolby: 0 };
        assert!(!flags(&job, Hw::Off).contains("sidedata=delete"));
        job.whole = None;
        for dolby in [0, 5, 7, 8] {
            job.video = Vid::Copy { tag: Some("hvc1"), dolby };
            let copy = flags(&job, Hw::Off);
            assert_eq!(copy.contains("-hls_segment_options strict=unofficial"), matches!(dolby, 5 | 8));
            assert_eq!(copy.contains("dovi_rpu=strip=1"), dolby == 7);
        }
    }
    #[test] fn busy_auto_software_output() {
        let mut job = Job { uhd: true, auto: true, fps: 60.0, input: vec![], src: "movie.mp4".into(), seek: None, lead: 0.0,
            video: Vid::Encode { w: 1920, h: 1080, kbps: 12000, hdr: Hdr::Pq, name: None, deint: false, fluid: true, slow: false, burn: None },
            audio: Some(0), copy_audio: false, adts: false, surround: false, live: false, ts: false, whole: None };
        let flags = |job: &Job, busy| args(job, &Hw::Off, Path::new("cache"), job.can_reduce_rate(&Hw::Off) && busy).join(" ");
        assert!(job.can_reduce_rate(&Hw::Off));
        assert!(!job.can_reduce_rate(&Hw::Vaapi("card".into())));
        let busy = flags(&job, true);
        assert!(busy.contains("-vf fps=30,scale=1920:1080") && busy.contains("-preset ultrafast") && busy.contains("-tune zerolatency") && busy.contains("-hls_time 0.6 "));
        assert!(busy.contains("scale=flags=fast_bilinear:out_color_matrix=bt709"));
        assert!(!flags(&job, false).contains("fps="));
        job.fps = 60000.0 / 1001.0;
        assert!(flags(&job, true).contains("fps=30000/1001,scale="));
        job.fps = 50.0;
        assert!(flags(&job, true).contains("fps=25,scale="));
        job.fps = 60.0;
        job.video = Vid::Encode { w: 1920, h: 1080, kbps: 12000, hdr: Hdr::No, name: None, deint: false, fluid: true, slow: false, burn: None };
        assert!(job.short_open(&Hw::Off) && !job.short_open(&Hw::Vaapi("card".into())));
        assert!(job.can_reduce_rate(&Hw::Off) && flags(&job, true).contains("-vf fps=30,scale=1920:1080:flags=fast_bilinear:out_range=tv"));
        job.auto = false;
        assert!(!flags(&job, true).contains("fps="));
        job.auto = true;
        job.fps = 24.0;
        assert!(!job.can_reduce_rate(&Hw::Off));
        job.fps = 60.0;
        job.live = true;
        assert!(!job.can_reduce_rate(&Hw::Off));
    }
    #[test] fn accelerated_hdr_playback_and_recovery() {
        let mut job = Job { uhd: true, auto: false, fps: 24.0, input: vec![], src: "movie.mkv".into(), seek: None, lead: 0.0,
            video: Vid::Encode { w: 1920, h: 1080, kbps: 12000, hdr: Hdr::Pq, name: None, deint: false, fluid: true, slow: false, burn: None },
            audio: None, copy_audio: false, adts: false, surround: false, live: false, ts: false, whole: None };
        let mut v = Video { codec: "hevc".into(), width: 3840, height: 2160, bits: 10, fps: 59.94, hdr: true, ..Default::default() };
        let va = Hw::Vaapi("card".into());
        let vk = Hw::Vulkan("card".into());
        let choose = |job: &Job, v: &Video| va.clone().playback(job, v, Some("card"), false);
        job.fps = v.fps;
        assert_eq!(choose(&job, &v), vk);
        assert!(!job.short_open(&vk));
        for hw in [&va, &Hw::Off] {
            assert!(job.short_open(hw));
            let flags = args(&job, hw, Path::new("cache"), false).join(" ");
            assert!(flags.contains("-hls_time 0.65 ") && flags.contains("n_forced-0.85"));
            assert!(!flags.contains("-r ") && !flags.contains("fps="));
            if *hw == Hw::Off { assert!(flags.contains("-preset superfast") && flags.contains("flags=fast_bilinear")); }
        }
        job.ts = true;
        assert!(!job.short_open(&va));
        job.ts = false;
        assert_eq!(va.clone().playback(&job, &v, None, false), va);
        assert_eq!(va.clone().playback(&job, &v, Some("another"), false), va);
        let flags = args(&job, &vk, Path::new("cache"), false).join(" ");
        assert!(flags.contains("libplacebo=w=1920:h=1080") && flags.contains("apply_dolbyvision=1") && flags.contains("-c:v h264_vulkan"));
        assert!(!flags.contains("hwdownload") && !flags.contains("lut3d") && !flags.contains("-r "));
        v.fps = 24.0;
        assert_eq!(choose(&job, &v), va);
        for profile in [7, 8] { v.dolby = profile; assert_eq!(choose(&job, &v), vk); }
        if let Vid::Encode { burn, .. } = &mut job.video { *burn = Some((0, 1920)); }
        assert_eq!(choose(&job, &v), va);
        assert!(!job.short_open(&Hw::Off));
        assert_eq!(vk.fallback(), Some(va.clone()));
        assert_eq!(va.fallback(), Some(Hw::Off));
        assert_eq!(Hw::Off.fallback(), None);
    }
    #[test] fn hdr_colors_on_the_card() {
        let mut job = Job { uhd: true, auto: false, fps: 24.0, input: vec![], src: "movie.mkv".into(), seek: None, lead: 0.0,
            video: Vid::Encode { w: 1920, h: 1080, kbps: 12000, hdr: Hdr::Pq, name: None, deint: false, fluid: true, slow: false, burn: None },
            audio: None, copy_audio: false, adts: false, surround: false, live: false, ts: false, whole: None };
        let v = Video { codec: "hevc".into(), width: 3840, height: 2160, bits: 10, fps: 24.0, hdr: true, ..Default::default() };
        let flags = |job: &Job, hw: &Hw| args(job, hw, Path::new("cache"), false).join(" ");
        for (hw, shrink, code) in [(Hw::Vaapi("card".into()), "-vf scale_vaapi=w=1920:h=1080:format=p010,hwdownload,", "h264_vaapi"), (Hw::Nvenc, "-vf scale_cuda=1920:1080:format=p010le,hwdownload,", "h264_nvenc")] {
            let tone = hw.clone().playback(&job, &v, None, true);
            assert_eq!((&tone, tone.fallback(), tone.label()), (&Hw::Tone(Box::new(hw.clone())), Some(hw.clone()), hw.label()));
            assert!(job.short_open(&tone));
            let f = flags(&job, &tone);
            assert!(f.contains(shrink) && f.contains("libplacebo=") && f.contains(code) && !f.contains("lut3d") && !f.contains("scale=1920"), "{f}");
            // Black pictures, see tone_devices.
            assert!(hw != Hw::Nvenc || !f.contains("vulkan=vk@gpu"));
            assert_eq!(hw.clone().playback(&job, &v, None, false), hw);
            assert!(flags(&job, &hw).contains("lut3d"));
        }
        let va = Hw::Vaapi("card".into());
        if let Vid::Encode { burn, .. } = &mut job.video { *burn = Some((0, 1920)); }
        let f = flags(&job, &va.clone().toned(&job));
        assert!(f.contains("libplacebo=") && f.contains("[text]overlay") && f.contains("eof_action=pass,format=nv12,hwupload=derive_device=vaapi[v]"), "{f}");
        for kind in [Hdr::No, Hdr::Dolby] { if let Vid::Encode { hdr, .. } = &mut job.video { *hdr = kind; } assert_eq!(va.clone().toned(&job), va); }
        if let Vid::Encode { hdr, slow, .. } = &mut job.video { (*hdr, *slow) = (Hdr::Pq, true); }
        assert_eq!((va.clone().toned(&job), Hw::Off.toned(&job)), (va, Hw::Off));
        // A card that reports success over black pictures is not used.
        let good: Vec<u8> = (0..64u8).map(|x| x * 4).collect();
        assert!(ramp(&good.repeat(4)) && !ramp(&[0; 256]) && !ramp(&[128; 256]) && !ramp(&[]) && !ramp(&[good, vec![0; 64]].concat()));
    }
    #[test] fn wide_films_count_by_their_width() {
        let mut p = file("h264", "aac", "mov,mp4,m4a,3gp,3g2,mj2"); let v = p.video.as_mut().unwrap(); (v.width, v.height) = (1920, 800);
        let at = |quality| decide(&p, "mp4", &Ask { quality, ..ask() }, 0);
        assert_eq!((at(0), at(1080), at(720), at(480)), (Way::Direct, Way::Direct, Way::Transcode, Way::Transcode));
        let size = |w, h| lines(&Video { width: w, height: h, ..Default::default() });
        assert_eq!((size(1920, 800), size(3840, 1600), size(1440, 1080), size(1280, 536), size(1920, 1088)), (1080, 2160, 1080, 720, 1088));
    }
    #[test] fn ways() {
        let mp4 = "mov,mp4,m4a,3gp,3g2,mj2"; let mkv = "matroska,webm";
        assert_eq!(decide(&file("h264", "aac", mp4), "mp4", &ask(), 0), Way::Direct);
        assert_eq!(decide(&file("h264", "aac", mkv), "mkv", &ask(), 0), Way::Remux);
        assert_eq!(decide(&file("h264", "dts", mp4), "mp4", &ask(), 0), Way::Remux);
        assert_eq!(decide(&file("hevc", "aac", mp4), "mp4", &ask(), 0), Way::Transcode);
        assert_eq!(decide(&file("h264", "aac", mp4), "mp4", &ask(), 3000), Way::Transcode);
        assert_eq!(decide(&file("h264", "aac", mp4), "mp4", &Ask { audio: Some(1), ..ask() }, 0), Way::Remux);
        let whole = Ask { audio: Some(1), caps: Caps { whole: true, ..ask().caps }, ..ask() }; let mut deep = file("h264", "aac", mp4); deep.video.as_mut().unwrap().bits = 10;
        assert_eq!((decide(&file("h264", "aac", mp4), "mp4", &whole, 0), decide(&deep, "mp4", &whole, 0), decide(&deep, "mp4", &ask(), 0)), (Way::Direct, Way::Direct, Way::Transcode));
        assert_eq!(decide(&file("h264", "aac", mp4), "mp4", &Ask { quality: 720, ..ask() }, 0), Way::Transcode);
        assert_eq!(decide(&file("h264", "aac", mp4), "mp4", &Ask { mode: "remux".into(), ..ask() }, 0), Way::Remux);
    }
    #[test] fn fast_live_opening() {
        let mut g = Segs { fast: true, list: VecDeque::new(), next: 0, end: 0.0, longest: 0.0, over: false };
        g.collect("#EXTINF:0.633333,\n000000.m4s\n");
        assert!(!g.buffered(0.0));
        g.collect("#EXTINF:0.633333,\n000001.m4s\n");
        assert!(g.buffered(0.0) && g.fresh(0.0, false, false));
        assert!(!g.fresh(0.0, false, true) && !g.fresh(0.5, false, false));
        assert!(g.playlist(None, false, false, false, false).contains("TARGETDURATION:1\n"));
        g.collect("#EXTINF:0.866667,\n000002.m4s\n");
        assert!(g.playlist(None, false, false, false, false).contains("TARGETDURATION:1\n"));
        assert!(!g.fresh(0.0, false, true));
        g.fast = false;
        assert!(!g.buffered(0.0));
        g.fast = true;
        g.collect("#EXTINF:1.001,\n000003.m4s\n");
        assert!(g.fresh(0.0, false, true));
        assert!(g.playlist(None, false, false, false, false).contains("TARGETDURATION:1\n"));
    }
    #[test] fn live_playlists() {
        let mut g = Segs { fast: false, list: VecDeque::new(), next: 0, end: 1_800_000_000.0, longest: 0.0, over: false };
        g.collect("#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:2.000000,\n000000.m4s\n#EXTINF:2.500000,\n000001.m4s\n");
        g.collect("#EXTM3U\n#EXTINF:2.500000,\n000001.m4s\n#EXTINF:2.000000,\n000002.m4s\n");
        assert_eq!((g.list.len(), g.end, g.at(1_800_000_003.0), g.time(2)), (3, 1_800_000_006.5, 1, 1_800_000_004.5));
        assert!(g.covers(1_800_000_001.0) && !g.covers(1_799_999_900.0) && !g.covers(1_800_000_020.0));
        g.list.pop_front();
        assert_eq!(g.time(2), 1_800_000_004.5);
        let p = g.playlist(Some(1_800_000_004.0), false, false, false, false);
        assert!(p.contains("MEDIA-SEQUENCE:1\n") && p.contains("TARGETDURATION:3\n") && p.contains("TIME-OFFSET=2.000,") && p.contains("DATE-TIME:2027-01-15T08:00:02.000Z\n") && !p.contains("ENDLIST"), "{p}");
        g.longest = 2.002; assert!(g.playlist(None, false, false, false, true).contains("TARGETDURATION:2\n") && g.playlist(None, false, false, false, false).contains("TARGETDURATION:3\n"));
        g.collect("#EXT-X-ENDLIST\n"); assert!(!g.covers(1_800_000_005.0) && g.playlist(None, false, false, false, false).ends_with("ENDLIST\n"));
    }
    #[test] fn playlists_for_roku() {
        let mut g = Segs { fast: false, list: VecDeque::new(), next: 0, end: 1_800_000_000.0, longest: 0.0, over: false };
        g.collect(&(0..40).map(|n| format!("#EXTINF:2.000000,\n{n:06}.ts\n")).collect::<String>());
        // It starts with the piece that holds the moment, says when that is, and first shows only a few.
        let p = g.playlist(Some(1_800_000_020.5), false, true, true, false);
        assert!(p.contains("MEDIA-SEQUENCE:10\n") && p.contains("DATE-TIME:2027-01-15T08:00:20.000Z\n") && p.contains("000010.ts") && !p.contains("MAP") && !p.contains("START"), "{p}");
        assert_eq!((p.matches("#EXTINF").count(), g.playlist(Some(1_800_000_020.5), false, true, false, false).matches("#EXTINF").count()), (FEW, 30));
        assert_eq!(g.playlist(Some(1_900_000_000.0), false, true, false, false).matches("#EXTINF").count(), 1);
        // Somebody who ran dry in the middle of a piece goes on where the nearest one begins, once there is enough of it.
        let first = |at: f64| g.playlist(Some(at), true, true, false, false).lines().find(|l| l.ends_with(".ts")).unwrap().to_string();
        assert_eq!((first(1_800_000_020.5), first(1_800_000_021.5), first(1_800_000_022.0)), ("000010.ts".into(), "000011.ts".into(), "000011.ts".into()));
        assert!(g.fresh(1_800_000_076.0, true, true) && !g.fresh(1_800_000_077.5, true, true) && !g.fresh(1_800_000_080.0, true, true) && g.fresh(1_800_000_077.5, false, true));
        let v = format!("#EXTM3U\n#EXT-X-PLAYLIST-TYPE:EVENT\n{}#EXT-X-ENDLIST\n", (0..9).map(|n| format!("#EXTINF:3.0,\n{n:06}.ts\n")).collect::<String>());
        assert!(head(&v).ends_with("000002.ts\n") && head(&v).starts_with("#EXTM3U"), "{}", head(&v));
    }
    #[test] fn what_a_device_manages() {
        let most = HashMap::from([("hevc".to_string(), Most { width: 1920, height: 1080, rate: 1920.0 * 1080.0 * 30.0, bits: 8 })]);
        let caps = Caps { video: vec!["h264".into(), "hevc".into()], most, ..Default::default() };
        let v = |f: &dyn Fn(&mut Video)| { let mut v = Video { codec: "hevc".into(), width: 1920, height: 1088, bits: 8, fps: 24.0, ..Default::default() }; f(&mut v); caps.shows(&v) };
        assert!(v(&|_| {}) && v(&|v| (v.width, v.height) = (1080, 1920)));
        assert!(!v(&|v| v.bits = 10) && !v(&|v| v.fps = 60.0) && !v(&|v| (v.width, v.height) = (3840, 2160)));
        // Kinds the app says nothing about are trusted, as with older apps.
        assert!(v(&|v| (v.codec, v.width, v.height) = ("h264".into(), 3840, 2160)));
        assert!(!v(&|v| v.interlaced = true) && !v(&|v| v.fine = true) && !v(&|v| v.dolby = 5) && v(&|v| v.dolby = 8));
    }
    #[test] fn waits_for_enough_pieces() {
        let l = |n: &[f64], end: bool| format!("#EXTM3U\n#EXT-X-TARGETDURATION:8\n{}{}", n.iter().map(|x| format!("#EXTINF:{x:.6},\nx.m4s\n")).collect::<String>(), if end { "#EXT-X-ENDLIST\n" } else { "" });
        assert!(!enough(&l(&[8.3], false), 5.2) && enough(&l(&[8.3], true), 5.2) && !enough(&l(&[8.3, 6.6], false), 5.2) && enough(&l(&[8.3, 6.6, 8.3], false), 5.2));
        assert!(!enough(&l(&[4.0], false), 0.0) && enough(&l(&[4.0, 4.0], false), 0.0));
    }
    #[test] fn odd_files() {
        let edit = |f: &dyn Fn(&mut Probe), ext: &str| { let mut p = file("h264", "aac", "mov,mp4,m4a,3gp,3g2,mj2"); f(&mut p); decide(&p, ext, &ask(), 0) };
        assert_eq!(edit(&|p| p.format = "avi".into(), "avi"), Way::Transcode);
        assert_eq!(edit(&|p| p.audio[0].channels = 8, "mp4"), Way::Remux);
        assert_eq!(edit(&|p| p.parts = true, "mp4"), Way::Remux);
        assert_eq!(edit(&|p| p.video.as_mut().unwrap().dolby = 7, "mp4"), Way::Remux);
        // The file itself says which side is up, a stream of it cannot.
        assert_eq!(edit(&|p| p.video.as_mut().unwrap().turned = true, "mp4"), Way::Direct);
        assert_eq!(edit(&|p| { p.video.as_mut().unwrap().turned = true; p.audio[0].codec = "dts".into(); }, "mp4"), Way::Transcode);
    }
    #[test] fn finds_the_last_keyframe() {
        let l = "10.0,9.9,K__,\n10.1,10.0,___,\n12.0,11.9,K__,\n11.95,N/A,___\n14.0,13.9,K__,\n";
        assert_eq!((last_key(l, 12.0), last_key(l, 11.0), last_key(l, 9.0), last_key("5.0,N/A,K__\n", 6.0)), (Some(11.9), Some(9.9), None, Some(5.0)));
    }
    #[test] fn reads_start() { assert_eq!(first_pts("#software: x\n#tb 0: 1/24000\n#media_type 0: video\n0,  2301000, 2304000, 1000, 5, 0x1\n"), Some(96.0)); }
    #[test] fn tables_go_from_black_to_white() {
        for t in [table(Hdr::Pq), table(Hdr::Hlg)] {
            let v: Vec<Vec<f64>> = t.lines().skip(1).map(|l| l.split(' ').map(|x| x.parse().unwrap()).collect()).collect();
            assert_eq!(v.len(), 33 * 33 * 33); assert!(v[0].iter().all(|x| *x < 0.02)); assert!(v.last().unwrap().iter().all(|x| *x > 0.99));
            // Greys stay grey and get brighter all the way.
            let grey: Vec<&Vec<f64>> = (0..33).map(|i| &v[i * (1 + 33 + 33 * 33)]).collect();
            assert!(grey.iter().all(|g| (g[0] - g[2]).abs() < 0.01) && grey.windows(2).all(|w| w[1][1] >= w[0][1]));
        }
    }
    #[test] fn sizes() {
        assert_eq!(fit(&Video { width: 3840, height: 1600, ..Default::default() }, 1080), (1920, 800));
        assert_eq!(fit(&Video { width: 640, height: 480, ..Default::default() }, 1080), (640, 480));
    }
    #[test] fn hides_addresses() { assert_eq!(redact("http://host/live/user/pass/1.ts: failed"), "<address> failed"); }
}
