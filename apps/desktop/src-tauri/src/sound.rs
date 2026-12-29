//! Plays music: a second mpv without a picture. It has the next song ready, so that an album goes on without a gap.
use std::sync::{Mutex, mpsc};

use serde::{Deserialize, Serialize};

use crate::mpv::Core;

/// One song. `n` counts what was handed over, `level` makes up for how loud it is, and `length` is how long the server says it is.
#[derive(Deserialize, Debug)]
pub struct Song { n: u64, pub url: String, level: f64, length: f64 }
#[derive(Deserialize, Debug)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Tune { Load { now: Song, next: Option<Song>, start: f64, paused: bool }, Next { next: Option<Song> }, Play, Pause, Stop, Seek { to: f64 }, Volume { to: f64, muted: bool } }
impl Tune { pub fn songs(&mut self) -> Vec<&mut Song> { match self { Tune::Load { now, next, .. } => std::iter::once(now).chain(next).collect(), Tune::Next { next } => next.iter_mut().collect(), _ => vec![] } } }
/// playing, paused, waiting, moved, ended, failed, or time.
#[derive(Serialize, Clone, Debug)]
pub struct Beat { pub n: u64, pub what: &'static str, pub t: f64 }

/// What mpv has: the song that is on and the one after it, each with mpv's own number for it.
#[derive(Default)]
struct Deck { now: Option<Put>, next: Option<Put>, said: &'static str, at: f64, /// How much was left when a song broke off
    cut: f64 }
#[derive(Clone, Copy)]
struct Put { n: u64, entry: i64, length: f64 }
pub struct Sound { core: Core, orders: Mutex<mpsc::Sender<Tune>>, deck: Mutex<Deck> }

impl Sound {
    pub fn new(news: impl Fn(Beat) + Send + 'static) -> Option<&'static Sound> {
        let core = Core::new(&[("vid", "no"), ("gapless-audio", "weak"), ("prefetch-playlist", "yes"), ("keep-open", "no"), ("replaygain", "no"), ("cache-pause-wait", "1"), ("demuxer-max-bytes", "96MiB"), ("demuxer-readahead-secs", "120"), ("network-timeout", "20")], &["pause", "core-idle", "paused-for-cache", "seeking"])?;
        let (tx, rx) = mpsc::channel(); let s: &'static Sound = Box::leak(Box::new(Sound { core, orders: Mutex::new(tx), deck: Default::default() }));
        std::thread::spawn(move || for o in rx { s.obey(o); }); std::thread::spawn(move || s.listen(news)); Some(s)
    }
    pub fn order(&self, o: Tune) { let _ = self.orders.lock().unwrap().send(o); }

    /// Hands a song to mpv and says what mpv calls it.
    fn put(&self, s: &Song, how: &str, start: f64) -> Put {
        // This gain is a part of the file, so it changes exactly when the song does.
        let with = format!("replaygain-fallback={:.2}{}", 20.0 * s.level.clamp(0.01, 1.0).log10(), if start > 0.1 { format!(",start={start:.3}") } else { String::new() });
        // Before 0.38 mpv had no place for a position here.
        if self.core.run(&["loadfile", &s.url, how, "-1", &with]) < 0 { self.core.run(&["loadfile", &s.url, how, &with]); }
        let last = self.core.num("playlist-count").unwrap_or(1.0) as i64 - 1;
        Put { n: s.n, entry: self.core.num(&format!("playlist/{}/id", last.max(0))).unwrap_or(0.0) as i64, length: s.length }
    }
    fn obey(&self, o: Tune) {
        match o {
            // The lock is held until mpv's own numbers are known, or news about them could come too early.
            Tune::Load { now, next, start, paused } => { let mut d = self.deck.lock().unwrap(); self.core.set("pause", if paused { "yes" } else { "no" }); let a = self.put(&now, "replace", start); let b = next.map(|s| self.put(&s, "append", 0.0)); *d = Deck { now: Some(a), next: b, at: start, cut: d.cut, said: "" }; }
            Tune::Next { next } => { let mut d = self.deck.lock().unwrap(); if d.now.is_none() { return; } self.core.run(&["playlist-clear"]); d.next = next.map(|s| self.put(&s, "append", 0.0)); }
            Tune::Stop => { *self.deck.lock().unwrap() = Deck::default(); self.core.run(&["stop"]); }
            Tune::Play => self.core.set("pause", "no"), Tune::Pause => self.core.set("pause", "yes"),
            Tune::Seek { to } => { self.core.run(&["seek", &format!("{to:.3}"), "absolute+exact"]); }
            Tune::Volume { to, muted } => { self.core.set("volume", &format!("{:.1}", to.clamp(0.0, 1.0) * 100.0)); self.core.set("mute", if muted { "yes" } else { "no" }); }
        }
    }
    fn listen(&self, news: impl Fn(Beat)) {
        let mut beat = std::time::Instant::now();
        loop {
            // A new song wakes it up.
            let (id, entry, reason, _) = self.core.wait(if self.deck.lock().unwrap().now.is_none() { 30.0 } else { 0.2 });
            match id {
                1 => return,
                6 => { let mut d = self.deck.lock().unwrap(); if let Some(x) = d.next.filter(|x| x.entry == entry) { d.now = d.next.take(); d.at = 0.0; d.said = "playing"; drop(d); self.core.run(&["playlist-remove", "0"]); news(Beat { n: x.n, what: "moved", t: 0.0 }); } continue; }
                7 => {
                    let mut d = self.deck.lock().unwrap(); let Some(x) = d.now.filter(|x| x.entry == entry) else {
                        // The one that was only waiting could not be opened.
                        if reason == 4 && let Some(x) = d.next.filter(|x| x.entry == entry) { d.next = None; drop(d); news(Beat { n: x.n, what: "failed", t: 0.0 }); }
                        continue };
                    // A connection that breaks for good looks like the end. A file that is shorter than it says ends at the same place again.
                    let left = x.length - d.at; let broke = reason == 0 && left > 15.0 && (left - d.cut).abs() > 3.0;
                    if reason == 4 || broke { let t = d.at; *d = Deck { cut: if broke { left } else { 0.0 }, ..Default::default() }; drop(d); self.core.run(&["stop"]); news(Beat { n: x.n, what: "failed", t }); }
                    else if reason == 0 && d.next.is_none() { *d = Deck::default(); drop(d); news(Beat { n: x.n, what: "ended", t: x.length }); }
                    continue;
                }
                0 | 21 | 22 => {}
                _ => continue,
            }
            let mut d = self.deck.lock().unwrap(); let Some(x) = d.now else { continue }; let Some(t) = self.core.num("time-pos") else { continue };
            let is = if self.core.yes("paused-for-cache") || self.core.yes("seeking") { "waiting" } else if self.core.yes("pause") { "paused" } else if !self.core.yes("core-idle") { "playing" } else { d.said };
            let turn = is != d.said && !is.is_empty(); d.said = is; d.at = t; drop(d);
            if turn || beat.elapsed().as_millis() >= 240 { beat = std::time::Instant::now(); if is != "waiting" { news(Beat { n: x.n, what: "time", t }); } if turn { news(Beat { n: x.n, what: is, t }); } }
        }
    }
}
