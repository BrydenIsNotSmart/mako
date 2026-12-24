//! One connection per channel, however many people watch or record it.
//!
//! A tuner copies the channel into a rolling buffer on disk. Everything else reads that buffer from
//! wherever it likes: viewers at the live edge, viewers who rewound, converters and recordings.
//! Moments are on the channel's own timeline: seconds since 1970 when the tuner started, plus the time in the stream.
use std::{collections::{HashMap, VecDeque}, io::SeekFrom, path::PathBuf, process::Stdio, sync::{Arc, Mutex}, time::{Duration, Instant}};

use axum::http::StatusCode;
use serde_json::{Value, json};
use tokio::{io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt}, process::Command, sync::watch};

use crate::{app::{App, E, R}, live::{self, Channel}, probe::{self, Probe}, stream};

const CHUNK: u64 = 8 << 20;
/// How long a channel nobody watches stays tuned, so that coming straight back keeps the buffer.
const LINGER: Duration = Duration::from_secs(60);
/// Rewinding must never fill the disk the library lives on.
const KEEP_FREE: u64 = 2 << 30;
const PACKET: usize = 188;

/* ---------- Reading the transport stream ---------- */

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
        let raw = ((b[9] as i64 >> 1) & 7) << 30 | (b[10] as i64) << 22 | (b[11] as i64 >> 1) << 15 | (b[12] as i64) << 7 | (b[13] as i64 >> 1);
        // The counter is 33 bits and starts over after 26 hours.
        const WRAP: i64 = 1 << 33;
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
    marks: VecDeque<Mark>, edge: f64, head: Vec<u8>, dead: Option<String> }
impl Tape {
    fn from(&self) -> f64 { self.marks.front().map(|m| m.t).unwrap_or(self.edge) }
    fn find(&self, t: f64) -> Option<Mark> { let i = self.marks.partition_point(|m| m.t <= t); self.marks.get(i.saturating_sub(1)).copied() }
    fn drop_first(&mut self) -> Option<u64> { let c = self.chunks.pop_front()?; while self.marks.front().is_some_and(|m| m.n <= c.n) { self.marks.pop_front(); } Some(c.n) }
}

pub struct Tuner {
    pub channel: String, pub name: String, source: i64, dir: PathBuf, tape: Mutex<Tape>, news: watch::Sender<u64>, quit: watch::Sender<bool>, task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    using: Mutex<Using>, probe: tokio::sync::Mutex<Option<Probe>>,
    /// Two people opening the channel together must not start the same conversion twice.
    pub gate: tokio::sync::Mutex<()>,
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

pub fn clock() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() }

impl Tuner {
    pub fn window(&self) -> Window { let t = self.tape.lock().unwrap(); Window { from: t.from(), edge: t.edge, now: clock() } }
    pub fn edge(&self) -> f64 { self.tape.lock().unwrap().edge }
    pub fn dead(&self) -> Option<String> { self.tape.lock().unwrap().dead.clone() }
    pub fn mark(&self, t: f64) -> Option<Mark> { self.tape.lock().unwrap().find(t) }
    fn idle(&self) -> Option<Instant> { let u = self.using.lock().unwrap(); (u.viewing + u.recording == 0).then_some(u.idle) }
    pub fn reader(self: &Arc<Self>, from: Mark) -> Reader { Reader { tuner: self.clone(), news: self.news.subscribe(), n: from.n, at: from.at, file: None, head: true } }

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
        self.ready(1.5).await?;
        let n = self.tape.lock().unwrap().chunks.back().map(|c| c.n).unwrap_or(0);
        // A chunk that was only just begun may not hold enough yet.
        let n = if n > 1 && self.tape.lock().unwrap().chunks.back().is_some_and(|c| c.len < 1 << 20) { n - 1 } else { n };
        let p = probe::file(&app.cfg.ffprobe, &self.dir.join(format!("{n}.ts"))).await.map_err(|_| E(StatusCode::BAD_GATEWAY, "This channel is not sending any video.".into()))?;
        if p.video.is_some() { sqlx::query("UPDATE channels SET codecs = ? WHERE id = ?").bind(serde_json::to_string(&p)?).bind(&self.channel).execute(&app.db).await?; *known = Some(p.clone()); }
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
            let (mut fails, mut ever) = (0u32, false);
            let mut w = Writer::new(self.clone());
            loop {
                let log = self.dir.join("ffmpeg.log");
                let got = match live::channel(&app, &self.channel).await { Ok(c) => self.pump(&app, &c, &mut w, &log).await.unwrap_or(0), Err(e) => { return e.1; } };
                ever |= got > 0;
                if got > 500_000 { fails = 0; } else { fails += 1; }
                let said = std::fs::read_to_string(&log).unwrap_or_default();
                tracing::debug!("{} dropped after {got} bytes: {}", self.name, stream::redact(said.lines().last().unwrap_or("no message")));
                // A provider can take a moment to notice that the last channel was closed, so the first refusal is not final.
                if (!ever && fails >= 3) || fails >= 9 { return stream::why(&said); }
                tokio::time::sleep(Duration::from_millis((400u64 << fails.min(5)).min(8000))).await;
            }
        };
        let end = tokio::select! { e = work => e, _ = quit.wait_for(|q| *q) => "The channel was closed.".into() };
        self.tape.lock().unwrap().dead = Some(end);
        self.news.send_modify(|n| *n += 1);
        // Anyone still catching up gets what is left; the files go with the tuner itself.
    }
    async fn pump(&self, app: &App, c: &Channel, w: &mut Writer, log: &PathBuf) -> anyhow::Result<u64> {
        let mut cmd = Command::new(&app.cfg.ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-fflags", "+genpts+discardcorrupt", "-analyzeduration", "1500000", "-probesize", "3000000"]);
        if c.url.starts_with("http") {
            cmd.args(probe::net_args(&c.ua, &c.referer));
            if !c.url.contains(".m3u8") { cmd.args(["-reconnect", "1", "-reconnect_streamed", "1", "-reconnect_on_network_error", "1", "-reconnect_delay_max", "4"]); }
        } else { cmd.args(["-protocol_whitelist", probe::NET]); }
        cmd.args(["-i", &c.url, "-map", "0:v:0", "-map", "0:a?", "-c", "copy", "-sn", "-dn", "-max_muxing_queue_size", "4096", "-muxdelay", "0", "-muxpreload", "0", "-output_ts_offset", &format!("{:.3}", w.resume()), "-flush_packets", "1", "-f", "mpegts", "pipe:1"]);
        let log = std::fs::File::create(log)?;
        let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(log).kill_on_drop(true).spawn()?;
        let mut pipe = child.stdout.take().unwrap();
        let (mut buf, mut got) = (vec![0u8; 1 << 16], 0u64);
        w.begin();
        while let Ok(Ok(n)) = tokio::time::timeout(Duration::from_secs(25), pipe.read(&mut buf)).await {
            if n == 0 { break; }
            got += n as u64;
            w.write(&buf[..n], app.settings().timeshift as f64 * 60.0).await?;
        }
        let _ = child.kill().await;
        Ok(got)
    }
}
impl Drop for Tuner { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }

struct Writer { tuner: Arc<Tuner>, ts: Ts, rest: Vec<u8>, file: Option<tokio::fs::File>, n: u64, len: u64, base: Option<f64>, marked: f64, last: f64 }
impl Writer {
    fn new(tuner: Arc<Tuner>) -> Writer { Writer { tuner, ts: Ts::default(), rest: vec![], file: None, n: 0, len: 0, base: None, marked: 0.0, last: 0.0 } }
    /// Where the next connection's clock should start for the timeline to carry on without a seam.
    fn resume(&self) -> f64 { (self.ts.clock.unwrap_or(0) as f64 / 90_000.0 + 0.04) % 95_443.0 + if self.ts.clock.is_none() { 1.0 } else { 0.0 } }
    fn begin(&mut self) { self.rest.clear(); }
    async fn write(&mut self, b: &[u8], keep: f64) -> anyhow::Result<()> {
        self.rest.extend_from_slice(b);
        let data = std::mem::take(&mut self.rest);
        let (mut i, mut out, mut marks, mut edge) = (0, Vec::with_capacity(data.len()), vec![], None);
        while i + PACKET <= data.len() {
            if data[i] != 0x47 { i += 1; continue; }
            let p = &data[i..i + PACKET]; i += PACKET;
            if let Some(pic) = self.ts.packet(p) {
                let t = pic.pts as f64 / 90_000.0;
                let t = t + *self.base.get_or_insert_with(|| clock() - t);
                // Some channels never flag a keyframe; a rough place to start beats none.
                if self.file.is_some() && (pic.key || t - self.marked > 10.0) || self.file.is_none() && pic.key || self.file.is_none() && t - self.last > 10.0 && self.last > 0.0 {
                    if self.file.is_none() || self.len + out.len() as u64 >= CHUNK {
                        self.flush(&mut out, &mut marks, edge.take()).await?;
                        self.rotate(keep).await?;
                    }
                    marks.push(Mark { t, n: self.n, at: self.len + out.len() as u64 }); self.marked = t;
                }
                if self.last == 0.0 { self.last = t; }
                edge = Some(edge.unwrap_or(t).max(t));
            }
            // Nothing before the first keyframe can be shown.
            if self.file.is_some() { out.extend_from_slice(p); }
        }
        self.rest = data[i.min(data.len())..].to_vec();
        self.flush(&mut out, &mut marks, edge).await
    }
    async fn flush(&mut self, out: &mut Vec<u8>, marks: &mut Vec<Mark>, edge: Option<f64>) -> anyhow::Result<()> {
        let Some(f) = self.file.as_mut() else { return Ok(()) };
        f.write_all(out).await?; f.flush().await?;
        self.len += out.len() as u64; out.clear();
        {
            let mut t = self.tuner.tape.lock().unwrap();
            if let Some(c) = t.chunks.back_mut() { c.len = self.len; }
            t.marks.extend(marks.drain(..));
            if let Some(e) = edge { t.edge = t.edge.max(e); }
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
pub struct Tuners { map: tokio::sync::Mutex<HashMap<String, Arc<Tuner>>> }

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
    let spare = if limit > 0 { (limit - 1) as usize - busy.len() } else { 0 };
    let mut idle: Vec<(Instant, Arc<Tuner>)> = same.iter().filter_map(|t| Some((t.idle()?, t.clone()))).collect();
    idle.sort_by_key(|i| i.0);
    for (_, t) in idle.iter().take(idle.len().saturating_sub(spare)) { map.remove(&t.channel); t.stop().await; }
    let dir = app.cfg.data.join("cache").join(format!("tv-{}", crate::app::random_id(12)));
    tokio::fs::create_dir_all(&dir).await?;
    let t = Arc::new(Tuner { channel: channel.into(), name: c.name.clone(), source: c.source_id, dir, tape: Default::default(), news: watch::Sender::new(0), quit: watch::Sender::new(false), task: Mutex::new(None), using: Mutex::new(Using { viewing: 0, recording: 0, idle: Instant::now() }), probe: Default::default(), gate: Default::default() });
    *t.task.lock().unwrap() = Some(tokio::spawn(t.clone().run(app.clone())));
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
    v.iter().map(|t| { let w = t.window(); json!({ "channel": t.channel, "name": t.name, "viewers": app.plays.watching(&t.channel), "recording": t.using.lock().unwrap().recording > 0, "buffered": w.edge - w.from }) }).collect()
}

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
        Arc::new(Tuner { channel: "a".into(), name: "A".into(), source: 1, dir, tape: Default::default(), news: watch::Sender::new(0), quit: watch::Sender::new(false), task: Mutex::new(None), using: Mutex::new(Using { viewing: 0, recording: 0, idle: Instant::now() }), probe: Default::default(), gate: Default::default() })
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
        w.write(&pic(300 * 90_000, true), 60.0).await.unwrap();
        assert_eq!(r.next().await.unwrap().len(), PACKET);
        t.tape.lock().unwrap().dead = Some("over".into());
        assert!(r.next().await.is_none());
        // A place that has been forgotten ends the reader instead of skipping silently.
        assert!(t.reader(Mark { t: 0.0, n: 1, at: 0 }).next().await.is_some());
        let mut lost = t.reader(Mark { t: 0.0, n: 1, at: 0 }); lost.next().await; assert!(lost.next().await.is_none());
    }
}
