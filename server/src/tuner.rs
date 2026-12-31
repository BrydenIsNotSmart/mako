//! One connection per channel, however many people watch or record it.
//!
//! A tuner copies the channel into a rolling buffer on disk. Everything else reads that buffer from
//! wherever it likes: viewers at the live edge, viewers who rewound, converters and recordings.
//! Moments are on the channel's own timeline: seconds since 1970 when the tuner started, plus the time in the stream.
use std::{collections::{BTreeMap, HashMap, VecDeque}, io::SeekFrom, path::PathBuf, process::Stdio, sync::{Arc, Mutex, Weak, atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}}, time::{Duration, Instant}};

use axum::http::StatusCode;
use serde_json::{Value, json};
use tokio::{io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt}, process::Command, sync::watch};

use crate::{app::{App, E, R}, live::{self, Channel}, probe::{self, Probe}, quality, stream};

const CHUNK: u64 = 8 << 20;
/// How long a channel nobody watches stays tuned, so that coming straight back keeps the buffer.
const LINGER: Duration = Duration::from_secs(60);
/// How long an address that failed comes after the others of its channel. Providers take channels down for minutes at a time.
const DOWN: Duration = Duration::from_secs(300);
/// The longest a channel may send nothing.
const SILENT: Duration = Duration::from_secs(25);
/// The same for its first sign of life, when there is another address to try.
const HELLO: Duration = Duration::from_secs(10);
/// Rewinding must never fill the disk the library lives on.
const KEEP_FREE: u64 = 2 << 30;
const PACKET: usize = 188;
/// The least, the most, and until a channel is known the usual time a player starts behind the newest moment.
const CUSHION: (f64, f64, f64) = (8.0, 30.0, 24.0);
/// How long a channel's silences are remembered.
const RECENT: f64 = 300.0;
/// The most a provider sends again after a break, on the 90 kHz clock. A picture that looks the same as an older one is a coincidence:
/// a black frame, or a film that starts over. Taking it for a repeat would throw away everything new for just as long.
const REPEAT: i64 = 60 * 90_000;
/// Seconds between the little pictures for looking around in a channel. Picture n is from the middle of its stretch, counted from 1970.
pub const PICTURES: f64 = 10.0;
/// They must never slow down what somebody watches.
static PAINTERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

/* ---------- Reading the transport stream ---------- */

/// Clocks run at 90 kHz in 33 bits and start over after 26 hours.
const WRAP: i64 = 1 << 33;
fn stamp(b: &[u8]) -> i64 { ((b[0] as i64 >> 1) & 7) << 30 | (b[1] as i64) << 22 | (b[2] as i64 >> 1) << 15 | (b[3] as i64) << 7 | (b[4] as i64 >> 1) }
/// Follows a transport stream packet by packet, just closely enough to know where pictures start.
#[derive(Default)]
struct Ts { pat: Vec<u8>, pmt: Vec<u8>, pmt_pid: Option<u16>, video: Option<u16>, clock: Option<i64> }
#[derive(Debug, PartialEq)]
struct Picture { /// 90 kHz, never wraps
    pts: i64, key: bool }
impl Ts {
    fn head(&self) -> Vec<u8> { [&self.pat[..], &self.pmt[..]].concat() }
    /// Takes one whole packet. Answers when it begins a picture.
    fn packet(&mut self, p: &[u8]) -> Option<Picture> {
        let (pid, first) = (((p[1] & 0x1f) as u16) << 8 | p[2] as u16, p[1] & 0x40 != 0);
        let (extra, load) = (p[3] & 0x20 != 0, p[3] & 0x10 != 0);
        let body = if extra { 5 + p[4] as usize } else { 4 };
        if !load || body >= PACKET { return None; }
        let b = &p[body..];
        if pid == 0 {
            if first { self.pat = p.to_vec(); let s = b.get(1 + b[0] as usize..)?; self.pmt_pid = s.get(8..)?.chunks(4).find(|c| c.len() == 4 && (c[0], c[1]) != (0, 0)).map(|c| ((c[2] & 0x1f) as u16) << 8 | c[3] as u16); }
            return None;
        }
        if Some(pid) == self.pmt_pid {
            if !first { if !self.pmt.is_empty() && self.pmt.len() < PACKET * 8 { self.pmt.extend_from_slice(p); } return None; }
            self.pmt = p.to_vec();
            let s = b.get(1 + b[0] as usize..)?;
            let (end, info) = (3 + ((*s.get(1)? as usize & 0x0f) << 8 | *s.get(2)? as usize), (*s.get(10)? as usize & 0x0f) << 8 | *s.get(11)? as usize);
            let mut i = 12 + info;
            while i + 5 <= s.len().min(end.saturating_sub(4)) {
                let id = ((s[i + 1] & 0x1f) as u16) << 8 | s[i + 2] as u16;
                if matches!(s[i], 0x01 | 0x02 | 0x10 | 0x1b | 0x24 | 0x33 | 0x42 | 0xd1 | 0xea) { self.video = Some(id); return None; }
                i += 5 + ((s[i + 3] as usize & 0x0f) << 8 | s[i + 4] as usize);
            }
            // An unusual codec: the picture nearly always carries the clock.
            self.video = Some(((*s.get(8)? & 0x1f) as u16) << 8 | *s.get(9)? as u16);
            return None;
        }
        if Some(pid) != self.video || !first || b.len() < 14 || b[..3] != [0, 0, 1] || b[7] & 0x80 == 0 { return None; }
        let raw = stamp(&b[9..]);
        let pts = match self.clock { None => raw, Some(c) => { let d = (raw - c).rem_euclid(WRAP); c + if d > WRAP / 2 { d - WRAP } else { d } } };
        self.clock = Some(pts);
        Some(Picture { pts, key: extra && p[4] > 0 && p[5] & 0x40 != 0 })
    }
}

/* ---------- The buffer ---------- */

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark { pub t: f64, n: u64, at: u64 }
struct Chunk { n: u64, len: u64 }
#[derive(Default)]
struct Tape { chunks: VecDeque<Chunk>, /// Every place a reader can start
    marks: VecDeque<Mark>, edge: f64, head: Vec<u8>, dead: Option<String>,
    /// How far the edge fell behind the clock before more came in: the worst of each ten seconds
    lags: VecDeque<(f64, f64)>, since: Option<f64> }
impl Tape {
    fn from(&self) -> f64 { self.marks.front().map(|m| m.t).unwrap_or(self.edge) }
    fn find(&self, t: f64) -> Option<Mark> { let i = self.marks.partition_point(|m| m.t <= t); self.marks.get(i.saturating_sub(1)).copied() }
    /// The place nearest to `t`, before or after it.
    fn near(&self, t: f64) -> Option<Mark> { let i = self.marks.partition_point(|m| m.t <= t); let next = self.marks.get(i).copied(); self.find(t).map(|m| next.filter(|n| n.t - t < t - m.t).unwrap_or(m)) }
    /// More has come in, up to `edge`.
    fn reach(&mut self, edge: f64, now: f64) {
        if edge <= self.edge { return; }
        // Many providers begin with a rush of twenty seconds, which says nothing about the silences to come.
        if now - *self.since.get_or_insert(now) >= 5.0 {
            let lag = now - self.edge;
            match self.lags.back_mut() { Some(l) if now - l.0 < 10.0 => l.1 = l.1.max(lag), _ => self.lags.push_back((now, lag)) }
            while self.lags.front().is_some_and(|l| now - l.0 > RECENT) { self.lags.pop_front(); }
        }
        self.edge = edge;
    }
    /// The furthest the edge fell behind the clock lately.
    fn worst(&self) -> Option<f64> { self.lags.iter().map(|l| l.1).reduce(f64::max) }
    /// How far behind the edge a player should start. Internet channels often come in lumps with ten seconds of silence in between,
    /// so right after a lump there has to be enough left for the longest silence, and right before one, less.
    /// `piece` is how long the pieces are that a player gets it in. One only counts once it is complete, and players ask for news about once per piece.
    fn cushion(&self, now: f64, piece: f64) -> f64 {
        let room = piece.max(stream::LIVE_SEG) * 1.5 + 2.0; // 5 s for the usual pieces
        let Some(since) = self.since else { return CUSHION.0 };
        let need = self.worst().unwrap_or(f64::MIN) - (now - self.edge) + room;
        need.max(if now - since < 60.0 { CUSHION.2 } else { CUSHION.0 }).max(room + 3.0).min(CUSHION.1)
    }
    /// The longest time between two keyframes lately. The original picture can only be cut there.
    fn stride(&self) -> f64 { let v: Vec<f64> = self.marks.iter().rev().take(40).map(|m| m.t).collect(); v.windows(2).map(|x| x[0] - x[1]).fold(0.0, f64::max) }
    fn drop_first(&mut self) -> Option<u64> { let c = self.chunks.pop_front()?; while self.marks.front().is_some_and(|m| m.n <= c.n) { self.marks.pop_front(); } Some(c.n) }
}

pub struct Tuner {
    pub channel: String, pub name: String, source: i64, dir: PathBuf, tape: Mutex<Tape>, news: watch::Sender<u64>, quit: watch::Sender<bool>, task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    using: Mutex<Using>, probe: tokio::sync::Mutex<Option<Probe>>, /// What comes in, in words, and how it is going
    about: Mutex<String>, got: AtomicU64, before: AtomicU64, kbps: AtomicU64, drops: AtomicU64,
    /// Two people opening the channel together must not start the same conversion twice.
    pub gate: tokio::sync::Mutex<()>,
    /// Little pictures of what can be rewound to, by number
    pictures: Mutex<BTreeMap<i64, Arc<Vec<u8>>>>,
    /// How well the antenna gets it, for a channel from an antenna
    pub meter: Mutex<crate::signal::Meter>,
    /// It comes from another address than its own, where the picture may be of a different kind.
    borrowed: AtomicBool,
}
struct Using { viewing: usize, recording: usize, idle: Instant }
#[derive(Clone, Copy, PartialEq)]
pub enum Why { View, Record }
/// Keeps a channel tuned for as long as it exists.
pub struct Hold { pub tuner: Arc<Tuner>, why: Why }
impl Hold { fn new(t: &Arc<Tuner>, why: Why) -> Hold { { let mut u = t.using.lock().unwrap(); if why == Why::View { u.viewing += 1 } else { u.recording += 1 } } Hold { tuner: t.clone(), why } } }
impl Drop for Hold { fn drop(&mut self) { let mut u = self.tuner.using.lock().unwrap(); if self.why == Why::View { u.viewing -= 1 } else { u.recording -= 1 } u.idle = Instant::now(); } }

#[derive(serde::Serialize)]
pub struct Window { /// The oldest moment that can still be watched
    pub from: f64, pub edge: f64, /// The clock when the edge was at `edge`. The difference turns stream moments into clock times.
    pub now: f64 }
impl Window { /// Clock time minus stream time
    pub fn lag(&self) -> f64 { self.now - self.edge } }

/// Translate elapsed player time to the channel's timestamp. The first player
/// chooses the starting keyframe. A later join must not choose a new live edge.
/// A group alone never keeps a tuner (or its rolling buffer) alive.
#[derive(Default)]
pub(crate) struct LiveClock {
    anchor: Mutex<Option<(Weak<Tuner>, f64)>>,
}
impl LiveClock {
    pub fn origin(&self) -> Option<f64> { self.anchor.lock().unwrap().as_ref().map(|(_, origin)| *origin) }

    /// Native players already have an absolute timestamp from their HLS playlist.
    pub fn bind(&self, tuner: &Arc<Tuner>) -> f64 {
        let mut anchor = self.anchor.lock().unwrap();
        anchor.get_or_insert_with(|| (Arc::downgrade(tuner), tuner.window().from)).1
    }

    pub fn at(&self, tuner: &Arc<Tuner>, elapsed: f64) -> f64 {
        let mut anchor = self.anchor.lock().unwrap();
        let live = tuner.live(true);
        let origin = match &*anchor {
            Some((source, origin)) if source.ptr_eq(&Arc::downgrade(tuner)) => *origin,
            _ => {
                let origin = tuner.mark(live).map_or(live, |m| m.t) - elapsed;
                *anchor = Some((Arc::downgrade(tuner), origin));
                origin
            }
        };
        let (from, edge) = Self::range(tuner, origin);
        origin + elapsed.clamp(from, edge)
    }

    /// Paused content can fall out of the buffer. Cap forward seeks at the
    /// playable edge, allowing room for the encoder to finish its segments.
    pub fn bounds(&self) -> Option<(f64, f64)> {
        let (source, origin) = self.anchor.lock().unwrap().clone()?;
        let tuner = source.upgrade()?;
        Some(Self::range(&tuner, origin))
    }

    fn range(tuner: &Tuner, origin: f64) -> (f64, f64) {
        let w = tuner.window();
        let from = (w.from - origin).max(0.0);
        (from, (w.edge - 2.0 * stream::LIVE_SEG - origin).max(from))
    }
}

pub fn clock() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() }

impl Tuner {
    pub fn window(&self) -> Window { let t = self.tape.lock().unwrap(); Window { from: t.from(), edge: t.edge, now: clock() } }
    /// What players are told. The edge jumps ahead whenever a lump of video comes in; this one moves with the clock, at what is there even at the end of a silence.
    pub fn steady(&self) -> Window { let t = self.tape.lock().unwrap(); let now = clock(); Window { from: t.from(), edge: t.worst().map_or(t.edge, |w| (now - w).clamp(t.from(), t.edge.max(t.from()))), now } }
    /// The newest moment a player can start at and keep playing. `copy`: it gets the original picture.
    pub fn live(&self, copy: bool) -> f64 { let t = self.tape.lock().unwrap(); (t.edge - t.cushion(clock(), if copy { t.stride() } else { 0.0 })).max(t.from()) }
    pub fn borrowed(&self) -> bool { self.borrowed.load(Relaxed) }
    pub fn dead(&self) -> Option<String> { self.tape.lock().unwrap().dead.clone() }
    pub fn mark(&self, t: f64) -> Option<Mark> { self.tape.lock().unwrap().find(t) }
    /// Where somebody goes on who has seen everything up to `t`. A Roku says that a little too early or too late, and would see the last seconds again.
    pub fn onward(&self, t: f64) -> Option<Mark> { self.tape.lock().unwrap().near(t) }
    pub fn about(&self, v: &probe::Video) { *self.about.lock().unwrap() = format!("{}, {} × {}{}", quality::codec(&v.codec), v.width, v.height, if v.interlaced { ", interlaced" } else { "" }); }
    /// How often the connection to the channel broke since it was tuned.
    pub fn drops(&self) -> u64 { self.drops.load(Relaxed) }
    /// How the channel itself is doing. `silence` is the longest it sent nothing in the last minutes.
    pub fn report(&self, app: &App) -> Value {
        let (buffered, silence) = { let t = self.tape.lock().unwrap(); (t.edge - t.from(), t.worst().map(|w| w.max(0.0))) };
        json!({ "channel": self.channel, "name": self.name, "viewers": app.plays.watching(&self.channel), "recording": self.using.lock().unwrap().recording > 0, "buffered": buffered, "kbps": self.kbps.load(Relaxed), "drops": self.drops(), "silence": silence, "video": *self.about.lock().unwrap(), "signal": self.meter.lock().unwrap().json() })
    }
    fn idle(&self) -> Option<Instant> { let u = self.using.lock().unwrap(); (u.viewing + u.recording == 0).then_some(u.idle) }
    pub fn reader(self: &Arc<Self>, from: Mark) -> Reader { Reader { tuner: self.clone(), news: self.news.subscribe(), n: from.n, at: from.at, file: None, head: true } }

    /// The little picture `n`, and whether it stays like that: the newest one may still change.
    pub async fn picture(&self, app: &App, n: i64) -> Option<(Arc<Vec<u8>>, bool)> {
        let have = || self.pictures.lock().unwrap().get(&n).cloned();
        if let Some(p) = have() { return Some((p, true)); }
        let _turn = PAINTERS.acquire().await.ok()?;
        if let Some(p) = have() { return Some((p, true)); }
        let t = (n as f64 + 0.5) * PICTURES;
        let (from, to, sure) = { let k = self.tape.lock().unwrap();
            if t > k.edge + PICTURES || t < k.from() - PICTURES { return None; }
            let m = k.find(t)?; let i = k.marks.partition_point(|x| (x.n, x.at) <= (m.n, m.at));
            (m, k.marks.get(i).copied(), k.edge >= t) };
        let bytes = self.stretch(from, to).await;
        let p = Arc::new(paint(app, bytes).await?);
        if sure { let oldest = (self.tape.lock().unwrap().from() / PICTURES) as i64; let mut all = self.pictures.lock().unwrap(); *all = all.split_off(&oldest); all.insert(n, p.clone()); }
        Some((p, sure))
    }
    /// What the buffer holds from one place to another, without waiting for more.
    async fn stretch(&self, from: Mark, to: Option<Mark>) -> Vec<u8> {
        let mut out = self.tape.lock().unwrap().head.clone(); let (mut n, mut at) = (from.n, from.at);
        while out.len() < 12 << 20 {
            let Some(len) = self.tape.lock().unwrap().chunks.iter().find(|c| c.n == n).map(|c| c.len) else { break };
            let end = to.filter(|t| t.n == n).map_or(len, |t| t.at.min(len));
            if at < end {
                let Ok(mut f) = tokio::fs::File::open(self.dir.join(format!("{n}.ts"))).await else { break };
                let mut b = vec![0u8; (end - at).min(12 << 20) as usize];
                if f.seek(SeekFrom::Start(at)).await.is_err() || f.read_exact(&mut b).await.is_err() { break; }
                out.extend(b);
            }
            if to.is_none_or(|t| t.n <= n) { break; }
            n += 1; at = 0;
        }
        out
    }

    /// Waits for `secs` of picture.
    pub async fn ready(&self, secs: f64) -> R<()> {
        let mut news = self.news.subscribe();
        let wait = async { loop {
            { let t = self.tape.lock().unwrap();
              if !t.marks.is_empty() && t.edge - t.from() >= secs { return Ok(()); }
              if let Some(d) = &t.dead { return Err(E(StatusCode::BAD_GATEWAY, d.clone())); } }
            if news.changed().await.is_err() { return Err(E(StatusCode::BAD_GATEWAY, "The channel was closed.".into())); }
        } };
        tokio::time::timeout(Duration::from_secs(35), wait).await.map_err(|_| E(StatusCode::GATEWAY_TIMEOUT, "The channel is not sending any video.".into()))?
    }
    /// What the channel is made of, read from the buffer rather than from a second connection.
    pub async fn probe(&self, app: &App) -> R<Probe> {
        let mut known = self.probe.lock().await;
        if let Some(p) = &*known { return Ok(p.clone()); }
        self.ready(0.75).await?;
        let n = self.tape.lock().unwrap().chunks.back().map(|c| c.n).unwrap_or(0);
        // A chunk that was only just begun may not hold enough yet.
        let n = if n > 1 && self.tape.lock().unwrap().chunks.back().is_some_and(|c| c.len < 1 << 20) { n - 1 } else { n };
        let path = self.dir.join(format!("{n}.ts"));
        let early = probe::file(&app.cfg.ffprobe, &path).await;
        // Audio can start later than the first picture. Never cache a partial early probe.
        let p = match early {
            Ok(p) if p.video.as_ref().is_some_and(|v| v.width > 0 && v.height > 0 && v.fps > 0.0)
                && !p.audio.is_empty() && p.audio.iter().all(|a| a.channels > 0 && !a.codec.is_empty()) => p,
            _ => {
                self.ready(1.5).await?;
                probe::file(&app.cfg.ffprobe, &path).await.map_err(|_| E(StatusCode::BAD_GATEWAY, "This channel is not sending any video.".into()))?
            }
        };
        if p.video.is_some() {
            // What is remembered for the next time is what its own address sends.
            if !self.borrowed() { sqlx::query("UPDATE channels SET codecs = ? WHERE id = ?").bind(serde_json::to_string(&p)?).bind(&self.channel).execute(&app.db).await?; }
            *known = Some(p.clone());
        }
        Ok(p)
    }

    async fn stop(&self) {
        self.quit.send_replace(true);
        let task = self.task.lock().unwrap().take();
        if let Some(t) = task { let _ = tokio::time::timeout(Duration::from_secs(4), t).await; }
    }
    async fn run(self: Arc<Self>, app: Arc<App>) {
        let mut quit = self.quit.subscribe();
        let work = async {
            let (mut fails, mut ever, mut on) = (0u32, false, None::<String>);
            let mut w = Writer::new(self.clone());
            loop {
                let log = self.dir.join("ffmpeg.log");
                let c = match live::channel(&app, &self.channel).await { Ok(c) => c, Err(e) => { return e.1; } };
                let all = c.addresses(); let many = all.len() as u32;
                let blank = || self.tape.lock().unwrap().marks.is_empty();
                // Until there is a picture, each failure is the next address' turn. After that only the one it came from will do:
                // the picture of another may be of a different kind, and what is watching cannot change to that halfway.
                let url = match on.take().filter(|_| !blank()) { Some(u) => u, None => app.tuners.order(all).swap_remove(0) };
                if blank() { self.borrowed.store(url != c.url, Relaxed); if url != c.url { tracing::info!("{}: its own address is down, trying a backup", self.name); } }
                let got = self.pump(&app, &c, &url, &mut w, &log, !ever && fails == 0, if many > 1 && blank() && fails < many { HELLO } else { SILENT }).await.unwrap_or(0);
                ever |= got > 0; self.drops.fetch_add(1, Relaxed);
                let good = got > 500_000 && !blank();
                if good { fails = 0; } else { fails += 1; }
                app.tuners.mark(&url, good);
                let said = std::fs::read_to_string(&log).unwrap_or_default();
                tracing::debug!("{} dropped after {got} bytes: {}", self.name, stream::redact(said.lines().last().unwrap_or("no message")));
                // A provider can take a moment to notice that the last channel was closed, so the first refusal is not final.
                // With another address to go to, a channel that stays away halfway is let go sooner: whoever watches or records opens it again, and gets that one.
                let over = match (many > 1, blank()) { (true, true) => fails >= 3 * many, (true, false) => fails >= 4, _ => (!ever && fails >= 3) || fails >= 9 };
                if over {
                    let e = match crate::signal::excuse(&app, &url).await { Some(e) => e, None => stream::why(&said) };
                    tracing::warn!("{} stopped: {e} ({})", self.name, stream::redact(said.lines().last().unwrap_or("no message")));
                    return e;
                }
                // Everywhere it can be had is tried once before waiting.
                let round = if blank() { if fails % many != 0 { on = Some(url); continue; } fails / many } else { fails };
                on = Some(url);
                tokio::time::sleep(Duration::from_millis((400u64 << round.min(5)).min(8000))).await;
            }
        };
        let end = tokio::select! { e = work => e, _ = quit.wait_for(|q| *q) => "The channel was closed.".into() };
        self.tape.lock().unwrap().dead = Some(end);
        self.news.send_modify(|n| *n += 1);
        // Anyone still catching up gets what is left; the files go with the tuner itself.
    }
    async fn pump(&self, app: &App, c: &Channel, url: &str, w: &mut Writer, log: &PathBuf, first: bool, hello: Duration) -> anyhow::Result<u64> {
        let mut cmd = Command::new(&app.cfg.ffmpeg);
        // Damaged pictures are kept. Leaving one out breaks every picture made from it, up to the next keyframe, and many are only
        // called damaged because the provider switched between two feeds.
        cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-fflags", "+genpts", "-analyzeduration", if first { "900000" } else { "1500000" }, "-probesize", "3000000"]);
        if url.starts_with("http") {
            cmd.args(probe::net_args(&c.ua, &c.referer));
            // ffmpeg must not reconnect by itself: only the writer can tell what was sent before.
        } else { cmd.args(["-protocol_whitelist", probe::NET]); }
        cmd.args(["-i", url, "-map", "0:v:0", "-map", "0:a?", "-c", "copy", "-sn", "-dn", "-max_muxing_queue_size", "4096", "-muxdelay", "0", "-muxpreload", "0", "-flush_packets", "1", "-f", "mpegts", "pipe:1"]);
        let log = std::fs::File::create(log)?;
        let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(log).kill_on_drop(true).spawn()?;
        let mut pipe = child.stdout.take().unwrap();
        let (mut buf, mut got) = (vec![0u8; 1 << 16], 0u64);
        w.begin();
        while let Ok(Ok(n)) = tokio::time::timeout(if got == 0 { hello } else { SILENT }, pipe.read(&mut buf)).await {
            if n == 0 { break; }
            got += n as u64; self.got.fetch_add(n as u64, Relaxed);
            w.write(&buf[..n], app.settings().timeshift as f64 * 60.0).await?;
        }
        let _ = child.kill().await;
        Ok(got)
    }
}
/// One small picture from the first keyframe in a piece of a transport stream, always 16:9.
async fn paint(app: &App, bytes: Vec<u8>) -> Option<Vec<u8>> {
    let mut c = if cfg!(unix) { let mut c = Command::new("nice"); c.args(["-n", "19"]).arg(&app.cfg.ffmpeg); c } else { Command::new(&app.cfg.ffmpeg) };
    let (w, h) = (crate::previews::WIDTH, crate::previews::WIDTH * 9 / 16);
    let mut child = c.args(["-v", "error", "-threads", "1", "-analyzeduration", "500000", "-probesize", "5000000", "-f", "mpegts", "-i", "pipe:0", "-map", "0:v:0", "-an", "-sn", "-dn", "-frames:v", "1", "-vf"])
        .arg(format!("scale=iw*sar:ih:flags=fast_bilinear,setsar=1,scale={w}:{h}:force_original_aspect_ratio=decrease:flags=area,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,format=yuvj420p"))
        .args(["-q:v", "6", "-c:v", "mjpeg", "-f", "image2pipe", "pipe:1"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn().ok()?;
    let (mut to, mut from, mut out) = (child.stdin.take()?, child.stdout.take()?, vec![]);
    // It stops listening once it has its picture, which is no trouble.
    let feed = async move { let _ = to.write_all(&bytes).await; };
    tokio::time::timeout(Duration::from_secs(8), async { tokio::join!(feed, from.read_to_end(&mut out)) }).await.ok()?.1.ok()?;
    (out.len() > 100).then_some(out)
}
/// Makes the pictures as the channel goes by, while somebody watches: they have to be there the moment somebody looks for them.
async fn album(app: Arc<App>, tuner: Weak<Tuner>) {
    let mut last = 0;
    loop {
        tokio::time::sleep(Duration::from_secs(4)).await;
        let Some(t) = tuner.upgrade() else { return };
        if t.dead().is_some() { return; }
        if !app.settings().previews || t.using.lock().unwrap().viewing == 0 { continue; }
        let n = ((t.window().edge / PICTURES) - 0.5).floor() as i64;
        if n > last { last = n; t.picture(&app, n).await; }
    }
}
impl Drop for Tuner { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }

/// What was last written for one of the channel's tracks.
#[derive(Default)]
struct Track { count: u8, /// Decoding time on our clock, 33 bits
    time: Option<i64>, /// Waiting for a new connection to get past what is already there
    behind: bool }
/// The most of a channel that waits in memory for a picture to be complete.
const MOST: usize = 48 << 20;
/// The start of a new connection, held until its first keyframe is complete.
#[derive(Default)]
struct Lead { ts: Ts, all: Vec<u8>, frame: Vec<u8>, at: Option<i64>, /// Decoding time of that keyframe
    time: i64 }

struct Writer {
    tuner: Arc<Tuner>, ts: Ts, rest: Vec<u8>, file: Option<tokio::fs::File>, n: u64, len: u64, base: Option<f64>, marked: f64, last: f64,
    lead: Option<Lead>, shift: i64, top: Option<i64>, tracks: HashMap<u16, Track>, /// The picture being received
    held: Vec<u8>, pic: Option<(Picture, i64)>, /// When the first keyframe after a gap is shown. Pictures that belong before it need ones that never came.
    gap: Option<i64>, gapped: bool, /// Recent keyframes, to recognise what a new connection sends again
    keys: VecDeque<(u64, i64)>, out: Vec<u8>, marks: Vec<Mark>, edge: Option<f64>,
}
/// The data in a run of packets of one picture, whatever its timestamps say.
fn digest(packets: &[u8]) -> u64 {
    let mut b = Vec::with_capacity(packets.len());
    for (i, p) in packets.chunks_exact(PACKET).enumerate() {
        if p[3] & 0x10 == 0 { continue; }
        let mut at = if p[3] & 0x20 != 0 { 5 + p[4] as usize } else { 4 };
        if i == 0 { at += 9 + p.get(at + 8).copied().unwrap_or(0) as usize; }
        b.extend_from_slice(p.get(at..).unwrap_or_default());
    }
    let mut h = std::hash::DefaultHasher::new(); std::hash::Hash::hash(&b, &mut h); std::hash::Hasher::finish(&h)
}
/// Moves a packet's clocks. Answers with its decoding time if it has one.
fn shift(p: &mut [u8], by: i64) -> Option<i64> {
    let (extra, load) = (p[3] & 0x20 != 0, p[3] & 0x10 != 0);
    if extra && p[4] >= 7 && p[5] & 0x10 != 0 {
        let v = ((p[6] as i64) << 25 | (p[7] as i64) << 17 | (p[8] as i64) << 9 | (p[9] as i64) << 1 | p[10] as i64 >> 7) + by;
        let v = v.rem_euclid(WRAP); p[6] = (v >> 25) as u8; p[7] = (v >> 17) as u8; p[8] = (v >> 9) as u8; p[9] = (v >> 1) as u8; p[10] = p[10] & 0x7f | (v << 7) as u8;
    }
    let body = if extra { 5 + p[4] as usize } else { 4 };
    if !load || p[1] & 0x40 == 0 || body + 14 > PACKET || p[body..body + 3] != [0, 0, 1] || !matches!(p[body + 3], 0xbd | 0xc0..=0xef | 0xfd) || p[body + 7] & 0x80 == 0 { return None; }
    let mut time = None;
    for at in [body + 9, body + 14].into_iter().take(if p[body + 7] & 0x40 != 0 { 2 } else { 1 }) {
        if at + 5 > PACKET { break; }
        let v = (stamp(&p[at..]) + by).rem_euclid(WRAP);
        p[at] = p[at] & 0xf1 | ((v >> 30) as u8 & 7) << 1; p[at + 1] = (v >> 22) as u8; p[at + 2] = (v >> 14) as u8 | 1; p[at + 3] = (v >> 7) as u8; p[at + 4] = (v << 1) as u8 | 1;
        time = Some(v);
    }
    time
}
/// How far `a` is after `b` on a clock that starts over.
fn after(a: i64, b: i64) -> i64 { let d = (a - b).rem_euclid(WRAP); if d > WRAP / 2 { d - WRAP } else { d } }

impl Writer {
    fn new(tuner: Arc<Tuner>) -> Writer {
        Writer { tuner, ts: Ts::default(), rest: vec![], file: None, n: 0, len: 0, base: None, marked: 0.0, last: 0.0, lead: Some(Lead::default()), shift: 0, top: None, tracks: HashMap::new(), held: vec![], pic: None, gap: None, gapped: true, keys: VecDeque::new(), out: vec![], marks: vec![], edge: None }
    }
    /// A new connection. The picture that was coming in when the last one broke is incomplete, so it goes.
    fn begin(&mut self) {
        self.rest.clear(); self.held.clear(); self.pic = None; self.lead = Some(Lead::default());
        for t in self.tracks.values_mut() { t.behind = t.time.is_some(); }
    }
    async fn write(&mut self, b: &[u8], keep: f64) -> anyhow::Result<()> {
        self.rest.extend_from_slice(b);
        let data = std::mem::take(&mut self.rest);
        let mut i = 0;
        while i + PACKET <= data.len() {
            if data[i] != 0x47 { i += 1; continue; }
            let p = &data[i..i + PACKET]; i += PACKET;
            if self.lead.is_none() { self.put(p, keep).await?; continue; }
            if self.place(p) { let all = self.lead.take().unwrap().all; for p in all.chunks_exact(PACKET) { self.put(p, keep).await?; } }
        }
        self.rest = data[i.min(data.len())..].to_vec();
        self.flush().await
    }
    /// Works out where a new connection belongs. Providers often begin with the last seconds again, on a clock of their own;
    /// a keyframe that is already in the buffer tells exactly how the two line up. Without one, it simply carries on.
    fn place(&mut self, p: &[u8]) -> bool {
        let l = self.lead.as_mut().unwrap();
        if l.all.len() > MOST { *l = Lead::default(); }
        l.all.extend_from_slice(p);
        let pic = l.ts.packet(p);
        let video = l.ts.video == Some(((p[1] & 0x1f) as u16) << 8 | p[2] as u16);
        if let (Some(at), Some(_)) = (l.at, &pic) {
            let known = { let h = digest(&l.frame); self.keys.iter().rev().find(|k| k.0 == h && self.top.is_none_or(|t| after(t, k.1) <= REPEAT)).map(|k| k.1) };
            self.shift = match (known, self.top) { (Some(t), _) => t - at, (_, Some(top)) => {
                // Decoded after everything that is there, too, or the keyframe itself would be taken for old.
                let last = l.ts.video.and_then(|v| self.tracks.get(&v)?.time);
                (top + 3600 - at).max(last.map_or(i64::MIN, |t| { let new = l.time + top + 3600 - at; top + 3600 - at + (1500 - after(new, t)).max(0) }))
            }, _ => 90_000 };
            self.gapped = known.is_none();
            if self.top.is_some() { tracing::debug!("{} is back, {}", self.tuner.name, match known { Some(t) => format!("repeating {:.1} s", (self.top.unwrap() - t) as f64 / 90_000.0), None => "with nothing repeated".into() }); }
            return true;
        }
        // Some channels never flag a keyframe; a rough place to start beats none.
        if let Some(pic) = pic && l.at.is_none() && (pic.key || l.all.len() > 6 << 20) { l.at = Some(pic.pts); l.time = shift(&mut p.to_vec(), 0).unwrap_or(pic.pts); }
        if l.at.is_some() && video { l.frame.extend_from_slice(p); }
        false
    }
    async fn put(&mut self, p: &[u8], keep: f64) -> anyhow::Result<()> {
        let mut p: [u8; PACKET] = p.try_into()?;
        let pid = ((p[1] & 0x1f) as u16) << 8 | p[2] as u16;
        let time = shift(&mut p, self.shift);
        let video = self.ts.video == Some(pid);
        let t = self.tracks.entry(pid).or_default();
        if t.behind { if let (Some(new), Some(old)) = (time, t.time) && after(new, old) > 0 { t.behind = false; } else { return Ok(()); } }
        if !video && time.is_some() { t.time = time; }
        let pic = self.ts.packet(&p);
        if video {
            if let Some(pic) = pic { self.release(keep).await?; self.pic = Some((pic, time.unwrap_or(0))); }
            if self.pic.is_some() { self.held.extend_from_slice(&p); }
            // No picture is this large. What comes in is damaged, and is not collected for ever.
            if self.held.len() > MOST { self.held = vec![]; self.pic = None; self.gapped = true; }
        } else if self.file.is_some() { self.emit(p); }
        Ok(())
    }
    /// Numbers a packet to follow the last one of its track, or readers would take it for damaged.
    fn emit(&mut self, mut p: [u8; PACKET]) {
        let t = self.tracks.entry(((p[1] & 0x1f) as u16) << 8 | p[2] as u16).or_default();
        if p[3] & 0x10 != 0 { t.count = (t.count + 1) & 15; }
        p[3] = p[3] & 0xf0 | t.count; self.out.extend_from_slice(&p);
    }
    /// Writes the picture that has now been received completely.
    async fn release(&mut self, keep: f64) -> anyhow::Result<()> {
        let (Some((pic, time)), held) = (self.pic.take(), std::mem::take(&mut self.held)) else { return Ok(()) };
        if std::mem::take(&mut self.gapped) { self.gap = Some(pic.pts); }
        else if let Some(g) = self.gap { if pic.pts < g { return Ok(()); } self.gap = None; }
        let t = pic.pts as f64 / 90_000.0;
        let t = t + *self.base.get_or_insert_with(|| clock() - t);
        if self.file.is_some() && (pic.key || t - self.marked > 10.0) || self.file.is_none() && (pic.key || t - self.last > 10.0 && self.last > 0.0) {
            if self.file.is_none() || self.len + self.out.len() as u64 >= CHUNK { self.flush().await?; self.rotate(keep).await?; }
            self.marks.push(Mark { t, n: self.n, at: self.len + self.out.len() as u64 }); self.marked = t;
        }
        if self.last == 0.0 { self.last = t; }
        // Nothing before the first keyframe can be shown.
        if self.file.is_none() { return Ok(()); }
        self.edge = Some(self.edge.unwrap_or(t).max(t));
        self.top = Some(self.top.unwrap_or(pic.pts).max(pic.pts));
        if let Some(v) = self.ts.video { self.tracks.entry(v).or_default().time = Some(time); }
        if pic.key { if self.keys.len() >= 600 { self.keys.pop_front(); } self.keys.push_back((digest(&held), pic.pts)); }
        for p in held.chunks_exact(PACKET) { self.emit(p.try_into()?); }
        Ok(())
    }
    async fn flush(&mut self) -> anyhow::Result<()> {
        let Some(f) = self.file.as_mut() else { return Ok(()) };
        f.write_all(&self.out).await?; f.flush().await?;
        self.len += self.out.len() as u64; self.out.clear();
        {
            let mut t = self.tuner.tape.lock().unwrap();
            if let Some(c) = t.chunks.back_mut() { c.len = self.len; }
            t.marks.extend(self.marks.drain(..));
            if let Some(e) = self.edge.take() { t.reach(e, clock()); }
            t.head = self.ts.head();
        }
        self.tuner.news.send_modify(|n| *n += 1);
        Ok(())
    }
    async fn rotate(&mut self, keep: f64) -> anyhow::Result<()> {
        self.n += 1; self.len = 0;
        self.file = Some(tokio::fs::File::create(self.tuner.dir.join(format!("{}.ts", self.n))).await?);
        let full = stream::disk(&self.tuner.dir).is_some_and(|d| d.free < KEEP_FREE);
        let old: Vec<u64> = {
            let mut t = self.tuner.tape.lock().unwrap(); let mut old = vec![];
            t.chunks.push_back(Chunk { n: self.n, len: 0 });
            // The second chunk's start is the oldest moment left once the first one goes.
            while t.chunks.len() > 2 && { let next = t.chunks[1].n; t.marks.iter().find(|m| m.n == next).is_some_and(|m| m.t < t.edge - keep) } { old.extend(t.drop_first()); }
            if full { for _ in 0..2 { if t.chunks.len() > 3 { old.extend(t.drop_first()); } } }
            old
        };
        for n in old { let _ = tokio::fs::remove_file(self.tuner.dir.join(format!("{n}.ts"))).await; }
        Ok(())
    }
}

/// Follows the buffer from any point, waiting at the live edge for more.
pub struct Reader { tuner: Arc<Tuner>, news: watch::Receiver<u64>, n: u64, at: u64, file: Option<tokio::fs::File>, head: bool }
impl Reader {
    /// The moment this reader has reached.
    pub fn time(&self) -> f64 { let t = self.tuner.tape.lock().unwrap(); let i = t.marks.partition_point(|m| (m.n, m.at) <= (self.n, self.at)); if i == t.marks.len() { t.edge } else { t.marks.get(i.saturating_sub(1)).map(|m| m.t).unwrap_or(t.edge) } }
    /// None when the channel ended, or when the reader was so slow that its place is gone.
    pub async fn next(&mut self) -> Option<Vec<u8>> {
        loop {
            self.news.borrow_and_update();
            let (len, more) = {
                let t = self.tuner.tape.lock().unwrap();
                if self.head { self.head = false; return Some(t.head.clone()); }
                let len = t.chunks.iter().find(|c| c.n == self.n)?.len;
                (len, t.chunks.back()?.n > self.n)
            };
            if self.at < len {
                if self.file.is_none() { let mut f = tokio::fs::File::open(self.tuner.dir.join(format!("{}.ts", self.n))).await.ok()?; f.seek(SeekFrom::Start(self.at)).await.ok()?; self.file = Some(f); }
                let mut b = vec![0u8; (len - self.at).min(256 << 10) as usize];
                self.file.as_mut()?.read_exact(&mut b).await.ok()?;
                self.at += b.len() as u64;
                return Some(b);
            }
            if more { self.n += 1; self.at = 0; self.file = None; continue; }
            if self.tuner.dead().is_some() { return None; }
            self.news.changed().await.ok()?;
        }
    }
}

/* ---------- Sharing the connections ---------- */

#[derive(Default)]
pub struct Tuners { map: tokio::sync::Mutex<HashMap<String, Arc<Tuner>>>, /// Addresses that gave nothing, and when that was
    down: Mutex<HashMap<String, Instant>> }
impl Tuners {
    fn mark(&self, url: &str, works: bool) { let mut d = self.down.lock().unwrap(); d.retain(|_, t| t.elapsed() < DOWN); if works { d.remove(url); } else { d.insert(url.into(), Instant::now()); } }
    /// The best address first. Those that failed come last, the one that failed longest ago before the others, so asking for the first again and again goes round.
    fn order(&self, mut all: Vec<String>) -> Vec<String> { let d = self.down.lock().unwrap(); all.sort_by_key(|u| d.get(u).copied().filter(|t| t.elapsed() < DOWN)); all }
}

/// Joins the channel if it is on, or opens it if the source has a connection to spare.
pub async fn tune(app: &Arc<App>, channel: &str, why: Why) -> R<Hold> {
    let c = live::channel(app, channel).await?;
    let mut map = app.tuners.map.lock().await;
    if let Some(t) = map.get(channel) { if t.dead().is_none() { return Ok(Hold::new(t, why)); } let t = map.remove(channel).unwrap(); t.stop().await; }
    let (source, limit): (String, i64) = sqlx::query_as("SELECT name, COALESCE(streams_set, streams) FROM sources WHERE id = ?").bind(c.source_id).fetch_one(&app.db).await?;
    let same: Vec<Arc<Tuner>> = map.values().filter(|t| t.source == c.source_id && t.dead().is_none()).cloned().collect();
    let busy: Vec<&str> = same.iter().filter(|t| t.idle().is_none()).map(|t| t.name.as_str()).collect();
    if limit > 0 && busy.len() as i64 >= limit {
        return Err(E(StatusCode::CONFLICT, if limit == 1 { format!("{source} allows one channel at a time, and {} is on. You can join it, or wait until it is free.", busy[0]) } else { format!("{source} allows {limit} channels at a time, and they are all in use: {}. You can join one of those.", busy.join(", ")) }));
    }
    // Without a known limit, a channel nobody watches could be holding the only connection there is.
    // With one, other apps may be using the same account, so no more than one is left open.
    let spare = if limit > 0 { ((limit - 1) as usize - busy.len()).min(1) } else { 0 };
    let mut idle: Vec<(Instant, Arc<Tuner>)> = same.iter().filter_map(|t| Some((t.idle()?, t.clone()))).collect();
    idle.sort_by_key(|i| i.0);
    for (_, t) in idle.iter().take(idle.len().saturating_sub(spare)) { map.remove(&t.channel); t.stop().await; }
    let dir = app.cfg.data.join("cache").join(format!("tv-{}", crate::app::random_id(12)));
    tokio::fs::create_dir_all(&dir).await?;
    let t = Arc::new(Tuner { channel: channel.into(), name: c.name.clone(), source: c.source_id, dir, tape: Default::default(), news: watch::Sender::new(0), quit: watch::Sender::new(false), task: Mutex::new(None), using: Mutex::new(Using { viewing: 0, recording: 0, idle: Instant::now() }), probe: Default::default(), about: Default::default(), got: Default::default(), before: Default::default(), kbps: Default::default(), drops: Default::default(), gate: Default::default(), pictures: Default::default(), meter: Default::default(), borrowed: Default::default() });
    *t.task.lock().unwrap() = Some(tokio::spawn(t.clone().run(app.clone())));
    tokio::spawn(album(app.clone(), Arc::downgrade(&t)));
    if let Some(a) = crate::signal::aerial(&c.url) { tokio::spawn(crate::signal::follow(app.clone(), a, Arc::downgrade(&t))); }
    let hold = Hold::new(&t, why);
    map.insert(channel.into(), t);
    Ok(hold)
}
pub async fn tidy(app: &App) {
    let mut map = app.tuners.map.lock().await;
    let old: Vec<String> = map.values().filter(|t| t.idle().is_some_and(|i| i.elapsed() > LINGER || t.dead().is_some())).map(|t| t.channel.clone()).collect();
    for id in old { if let Some(t) = map.remove(&id) { t.stop().await; } }
}
pub async fn stop_all(app: &App) { for (_, t) in app.tuners.map.lock().await.drain() { t.stop().await; } }
pub async fn used(app: &App) -> HashMap<i64, usize> { let mut n = HashMap::new(); for t in app.tuners.map.lock().await.values().filter(|t| t.idle().is_none() && t.dead().is_none()) { *n.entry(t.source).or_default() += 1; } n }
pub async fn list(app: &App) -> Vec<Value> {
    let map = app.tuners.map.lock().await;
    let mut v: Vec<&Arc<Tuner>> = map.values().filter(|t| t.dead().is_none()).collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v.iter().map(|t| t.report(app)).collect()
}
/// How fast each channel comes in, smoothed: many arrive in lumps.
pub async fn rates(app: &App, secs: u64) { for t in app.tuners.map.lock().await.values() { let b = t.got.load(Relaxed); let now = (b - t.before.swap(b, Relaxed)) * 8 / 1000 / secs; let was = t.kbps.load(Relaxed); t.kbps.store(if was == 0 { now } else { (was * 5 + now) / 6 }, Relaxed); } }

#[cfg(test)]
mod tests {
    use super::*;
    fn wrap(pid: u16, first: bool, key: bool, body: &[u8]) -> Vec<u8> {
        let mut p = vec![0x47, if first { 0x40 } else { 0 } | (pid >> 8) as u8, pid as u8, 0x30];
        p.push((PACKET - 5 - body.len()) as u8); p.push(if key { 0x40 } else { 0 });
        p.resize(PACKET - body.len(), 0xff); p.extend_from_slice(body); p
    }
    fn tables() -> [Vec<u8>; 2] {
        [wrap(0, true, false, &[0, 0x00, 0xb0, 13, 0, 1, 0xc1, 0, 0, 0, 1, 0xf0, 0x00, 1, 2, 3, 4]),
         // Audio first, so that finding the picture is not luck.
         wrap(0x1000, true, false, &[0, 0x02, 0xb0, 23, 0, 1, 0xc1, 0, 0, 0xe1, 0x01, 0xf0, 0, 0x0f, 0xe1, 0x01, 0xf0, 0, 0x1b, 0xe1, 0x00, 0xf0, 0, 1, 2, 3, 4])]
    }
    fn pic(pts: i64, key: bool) -> Vec<u8> {
        let t = pts.rem_euclid(1 << 33);
        wrap(0x100, true, key, &[0, 0, 1, 0xe0, 0, 0, 0x80, 0x80, 5, 0x21 | ((t >> 30) as u8 & 7) << 1, (t >> 22) as u8, (t >> 14) as u8 | 1, (t >> 7) as u8, (t << 1) as u8 | 1, 9, 9])
    }
    #[test] fn finds_pictures() {
        let mut ts = Ts::default(); let [pat, pmt] = tables();
        assert_eq!(ts.packet(&pic(9000, true)), None);
        ts.packet(&pat); ts.packet(&pmt);
        assert_eq!((ts.pmt_pid, ts.video), (Some(0x1000), Some(0x100)));
        assert_eq!(ts.head().len(), PACKET * 2);
        assert_eq!(ts.packet(&pic(1_234_567, true)), Some(Picture { pts: 1_234_567, key: true }));
        assert_eq!(ts.packet(&pic(1_230_000, false)), Some(Picture { pts: 1_230_000, key: false }));
        assert_eq!(ts.packet(&wrap(0x101, true, true, &[0, 0, 1, 0xc0])), None);
    }
    #[test] fn clock_goes_past_26_hours() {
        let mut ts = Ts::default(); for t in tables() { ts.packet(&t); }
        let top = 1i64 << 33;
        ts.packet(&pic(top - 3000, true));
        assert_eq!(ts.packet(&pic(top + 600, false)).unwrap().pts, top + 600);
        assert_eq!(ts.packet(&pic(top - 100, false)).unwrap().pts, top - 100);
    }
    fn tuner() -> Arc<Tuner> {
        let dir = std::env::temp_dir().join(format!("mako-test-{}", crate::app::random_id(8))); std::fs::create_dir_all(&dir).unwrap();
        Arc::new(Tuner { channel: "a".into(), name: "A".into(), source: 1, dir, tape: Default::default(), news: watch::Sender::new(0), quit: watch::Sender::new(false), task: Mutex::new(None), using: Mutex::new(Using { viewing: 0, recording: 0, idle: Instant::now() }), probe: Default::default(), about: Default::default(), got: Default::default(), before: Default::default(), kbps: Default::default(), drops: Default::default(), gate: Default::default(), pictures: Default::default(), meter: Default::default(), borrowed: Default::default() })
    }
    /// A picture whose content depends on `n`, with sound next to it.
    fn frame(n: i64, clock: i64) -> Vec<u8> {
        let mut v = pic(n * 3600 + clock, n % 10 == 0); let l = v.len(); v[l - 2..].copy_from_slice(&(n as u16).to_be_bytes());
        let mut a = pic(n * 3600 + clock, false); a[1] = 0x41; a[2] = 0x01; let b = a.len() - 16; a[b + 3] = 0xc0;
        [v, a].concat()
    }
    #[tokio::test] async fn a_new_connection_repeats_nothing() {
        let t = tuner(); let mut w = Writer::new(t.clone());
        // Three connections. The second sends six seconds again on another clock, the third has missed a few.
        for (from, to, clock) in [(0, 500, 0), (350, 900, 7_000_000), (1000, 1200, WRAP - 1_000_000)] {
            w.begin(); w.write(&tables().concat(), 600.0).await.unwrap();
            let all: Vec<u8> = (from..to).flat_map(|n| frame(n, clock)).collect();
            // Broken off in the middle of a packet.
            for part in all[..all.len() - 100].chunks(1000) { w.write(part, 600.0).await.unwrap(); }
        }
        let mut r = t.reader(t.mark(0.0).unwrap()); let mut got = vec![];
        while let Ok(Some(b)) = tokio::time::timeout(Duration::from_millis(80), r.next()).await { got.extend(b); }
        let (mut seen, mut times, mut counts) = (vec![], vec![], HashMap::<u16, u8>::new());
        for p in got[2 * PACKET..].chunks(PACKET) {
            let pid = ((p[1] & 0x1f) as u16) << 8 | p[2] as u16;
            if let Some(c) = counts.insert(pid, p[3] & 15) { assert_eq!((c + 1) & 15, p[3] & 15, "a packet of {pid:#x} is missing"); }
            if pid == 0x100 { seen.push(u16::from_be_bytes([p[186], p[187]]) as i64); times.push(stamp(&p[PACKET - 16 + 9..])); }
        }
        let want: Vec<i64> = (0..899).chain(1000..1199).collect();
        assert_eq!(seen.len(), want.len()); assert_eq!(seen, want);
        assert!(times.windows(2).all(|x| x[1] - x[0] == 3600), "the clock has a seam");
        let sound = got.chunks(PACKET).filter(|p| p[1] & 0x1f == 1 && p[2] == 1).count();
        assert!((sound as i64 - want.len() as i64).abs() < 4, "{sound}");
    }
    /// Pictures the way broadcasters send them: decoded in another order than shown, also across keyframes, and long before they are shown.
    #[tokio::test] async fn a_gap_leaves_no_broken_pictures() {
        let t = tuner(); let mut w = Writer::new(t.clone());
        let part = |from: i64, to: i64, clock: i64| -> Vec<u8> { (from..to).flat_map(|i| {
            let (group, k) = (i / 9 * 9, i % 9); let shown = group + [2, 0, 1, 5, 3, 4, 8, 6, 7][k as usize];
            let (pts, dts) = (shown * 3600 + 5 * 3600 + clock, i * 3600 + clock);
            let mut b = vec![0, 0, 1, 0xe0, 0, 0, 0x80, 0xc0, 10];
            for (v, mark) in [(pts, 0x31u8), (dts, 0x11)] { b.extend([mark | ((v >> 30) as u8 & 7) << 1, (v >> 22) as u8, (v >> 14) as u8 | 1, (v >> 7) as u8, (v << 1) as u8 | 1]); }
            b.extend((shown as u16).to_be_bytes()); wrap(0x100, true, k == 0, &b)
        }).collect() };
        // The second connection has missed a while and begins between two keyframes.
        for (from, to, clock) in [(0, 99, 1_000_000), (202, 300, 77_000_000)] { w.begin(); w.write(&tables().concat(), 600.0).await.unwrap(); w.write(&part(from, to, clock), 600.0).await.unwrap(); }
        let mut r = t.reader(t.mark(0.0).unwrap()); let mut got = vec![];
        while let Ok(Some(b)) = tokio::time::timeout(Duration::from_millis(80), r.next()).await { got.extend(b); }
        let all: Vec<(i64, i64, i64)> = got.chunks(PACKET).filter(|p| p[1] & 0x1f == 1 && p[2] == 0).map(|p| (u16::from_be_bytes([p[186], p[187]]) as i64, stamp(&p[PACKET - 12..]), stamp(&p[PACKET - 7..]))).collect();
        assert_eq!(all[..4].iter().map(|x| x.0).collect::<Vec<_>>(), [2, 5, 3, 4]);
        let at = all.iter().position(|x| x.0 >= 200).unwrap();
        assert_eq!(all[at..at + 4].iter().map(|x| x.0).collect::<Vec<_>>(), [209, 212, 210, 211], "begins with the keyframe and what is shown after it");
        assert!(all[at..].iter().all(|x| x.1 > all[..at].iter().map(|y| y.1).max().unwrap()), "shown after everything from before");
        assert!(all.windows(2).all(|x| x[1].2 > x[0].2), "decoding times go up");
    }
    #[tokio::test] async fn an_old_picture_is_not_a_repeat() {
        let t = tuner(); let mut w = Writer::new(t.clone());
        // A hundred seconds, then a connection that begins with the very first picture again, like a film that loops.
        for (to, clock) in [(2500, 0), (500, 5_000_000)] {
            w.begin(); w.write(&tables().concat(), 600.0).await.unwrap();
            for n in 0..to { w.write(&frame(n, clock), 600.0).await.unwrap(); }
        }
        let x = t.window(); assert!((x.edge - x.from - 120.0).abs() < 0.5, "{}", x.edge - x.from);
    }
    #[test] fn live_clock_tracks_the_rolling_window() {
        let t = tuner();
        let timeline = LiveClock::default();
        let set_window = |from: i64, edge: i64| {
            let mut tape = t.tape.lock().unwrap();
            tape.edge = edge as f64;
            tape.marks = (from..edge).map(|s| Mark { t: s as f64, n: 0, at: 0 }).collect();
        };
        set_window(100, 150);
        let start = timeline.at(&t, 0.0);
        assert!(start > 100.0 && start < 150.0);
        set_window(130, 180);
        assert_eq!(timeline.at(&t, 3.0), start + 3.0);
        set_window(160, 200);
        assert_eq!(timeline.at(&t, 3.0), 160.0);
        assert_eq!(timeline.at(&t, 1000.0), 200.0 - 2.0 * stream::LIVE_SEG);
        drop(t);
        assert!(timeline.bounds().is_none());
    }
    #[test] fn leaves_room_for_silences() {
        // Arrives all the time, like an antenna: a little is enough once that is known.
        let mut t = Tape::default();
        for s in 0..600 { t.reach(1000.0 + s as f64 * 0.5, 1000.0 + s as f64 * 0.5); if s == 20 { assert_eq!(t.cushion(1010.0, 0.0), CUSHION.2); } }
        assert_eq!(t.cushion(1299.5, 0.0), CUSHION.0);
        // Twenty seconds at once, then twelve more every twelve seconds. Whenever somebody joins, they never run out.
        let mut t = Tape::default(); let edge = |now: f64| 1020.0 + ((now - 1000.0) / 12.0).floor() * 12.0;
        for s in 0..3000 { let now = 1000.0 + s as f64 * 0.1; t.reach(edge(now), now);
            if s > 700 { let at = t.edge - t.cushion(now, 0.0); assert!((0..600).all(|w| { let w = w as f64 * 0.1; at + w < edge(now + w) - 4.0 }), "joined at {now}"); assert!(t.edge - at < 20.0); } }
        // An outage does not push anyone further back than the most.
        t.reach(1400.0, 1500.0); assert_eq!(t.cushion(1500.0, 0.0), CUSHION.1);
        // And it is forgotten.
        for s in 0..700 { let now = 1500.0 + s as f64 * 0.5; t.reach(now - 100.0, now); }
        assert_eq!(t.cushion(1849.5, 0.0), CUSHION.0);
        // Keyframes far apart make long pieces, which take longer to complete.
        for k in [1748.0, 1750.0, 1754.5, 1758.5] { t.marks.push_back(Mark { t: k, n: 0, at: 0 }); }
        assert_eq!([1754.4, 1752.0, 1759.0, 1700.0].map(|x| t.near(x).unwrap().t), [1754.5, 1750.0, 1758.5, 1748.0]);
        assert_eq!(t.stride(), 4.5); let c = t.cushion(1849.5, t.stride()); assert!(c > 11.0 && c < 14.0, "{c}");
    }
    #[tokio::test] async fn rewinds_and_forgets() {
        let t = tuner(); let mut w = Writer::new(t.clone());
        w.write(&tables().concat(), 60.0).await.unwrap();
        // Two seconds a keyframe, a megabyte a second, for five minutes, handed over in awkward pieces.
        let filler = wrap(0x101, false, false, &[7; 100]).repeat(5500);
        for s in 0..300i64 {
            let mut b = pic(s * 90_000, s % 2 == 0); b.extend_from_slice(&filler);
            for part in b.chunks(65_001) { w.write(part, 60.0).await.unwrap(); }
        }
        let win = t.window();
        assert!((win.edge - win.from) >= 60.0 && (win.edge - win.from) < 85.0, "kept {}", win.edge - win.from);
        assert_eq!(std::fs::read_dir(&t.dir).unwrap().count(), t.tape.lock().unwrap().chunks.len());
        let m = t.mark(win.edge - 21.0).unwrap();
        assert!((win.edge - 21.0 - m.t) < 2.01);
        let mut r = t.reader(m);
        assert_eq!(r.next().await.unwrap(), tables().concat());
        let first = r.next().await.unwrap();
        let mut ts = Ts::default(); for x in tables() { ts.packet(&x); }
        assert!(ts.packet(&first[..PACKET]).unwrap().key);
        // Reads to the edge, then waits there, and sees the end.
        let mut got = first.len() as u64;
        while let Ok(Some(b)) = tokio::time::timeout(Duration::from_millis(80), r.next()).await { got += b.len() as u64; }
        assert!((got as f64 / filler.len() as f64 - 22.0).abs() < 1.5, "read {got}");
        // A picture counts once the next one shows that it is complete.
        w.write(&[pic(300 * 90_000, true), pic(301 * 90_000, false)].concat(), 60.0).await.unwrap();
        for _ in 0..2 { assert_eq!(r.next().await.unwrap().len(), PACKET); }
        t.tape.lock().unwrap().dead = Some("over".into());
        assert!(r.next().await.is_none());
        // A place that has been forgotten ends the reader instead of skipping silently.
        assert!(t.reader(Mark { t: 0.0, n: 1, at: 0 }).next().await.is_some());
        let mut lost = t.reader(Mark { t: 0.0, n: 1, at: 0 }); lost.next().await; assert!(lost.next().await.is_none());
    }
    #[test] fn goes_round_the_addresses() {
        let t = Tuners::default(); let all = || ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(t.order(all()), ["a", "b", "c"]);
        let mut tried = vec![]; for _ in 0..5 { let u = t.order(all()).swap_remove(0); t.mark(&u, false); tried.push(u); std::thread::sleep(Duration::from_millis(2)); }
        assert_eq!(tried, ["a", "b", "c", "a", "b"]);
        t.mark("b", true);
        assert_eq!(t.order(all())[0], "b");
    }
}
