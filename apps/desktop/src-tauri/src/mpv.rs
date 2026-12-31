//! The video player. It is mpv, found at run time: without it, the page plays video by itself and the server converts more.
use std::{ffi::{CStr, CString, c_char, c_int, c_void}, ptr, sync::{Mutex, OnceLock, mpsc}};

use libloading::Library;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type Handle = *mut c_void;
#[repr(C)] pub struct Event { id: c_int, error: c_int, reply: u64, data: *mut c_void }
#[repr(C)] struct EndFile { reason: c_int, error: c_int, entry: i64 }
#[repr(C)] pub struct Param { pub kind: c_int, pub data: *mut c_void }

macro_rules! lib { ($($name:ident: fn($($a:ty),*) $(-> $r:ty)?;)*) => {
    pub struct Lib { $(pub $name: unsafe extern "C" fn($($a),*) $(-> $r)?,)* _lib: Library }
    impl Lib { unsafe fn open(l: Library) -> Result<Lib, libloading::Error> { Ok(unsafe { Lib { $($name: *l.get(concat!("mpv_", stringify!($name), "\0").as_bytes())?,)* _lib: l } }) } }
} }
lib! {
    create: fn() -> Handle;
    initialize: fn(Handle) -> c_int;
    set_option_string: fn(Handle, *const c_char, *const c_char) -> c_int;
    set_property_string: fn(Handle, *const c_char, *const c_char) -> c_int;
    get_property_string: fn(Handle, *const c_char) -> *mut c_char;
    observe_property: fn(Handle, u64, *const c_char, c_int) -> c_int;
    command: fn(Handle, *const *const c_char) -> c_int;
    wait_event: fn(Handle, f64) -> *mut Event;
    error_string: fn(c_int) -> *const c_char;
    free: fn(*mut c_void);
    render_context_create: fn(*mut *mut c_void, Handle, *mut Param) -> c_int;
    render_context_set_update_callback: fn(*mut c_void, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void);
    render_context_render: fn(*mut c_void, *mut Param) -> c_int;
    render_context_report_swap: fn(*mut c_void);
    render_context_free: fn(*mut c_void);
}
/// mpv 0.35 and newer are called this, everywhere it is installed the usual way. On Windows it comes with Mako.
#[cfg(windows)] const NAMES: [&str; 1] = ["libmpv-2.dll"];
#[cfg(target_os = "macos")] const NAMES: [&str; 0] = [];
#[cfg(not(any(windows, target_os = "macos")))] const NAMES: [&str; 1] = ["libmpv.so.2"];
/// The one in use, if there is one.
pub fn lib() -> Option<&'static Lib> {
    static LIB: OnceLock<Option<Lib>> = OnceLock::new();
    LIB.get_or_init(|| {
        if std::env::var_os("MAKO_NO_MPV").is_some() { return None; }
        let near = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf()));
        NAMES.iter().flat_map(|n| [near.as_ref().map(|d| d.join(n).into_os_string()), Some(n.into())]).flatten()
            // SAFETY: this is mpv's library, and the names above are those of its public interface.
            .find_map(|n| unsafe { Lib::open(Library::new(n).ok()?).ok() })
    }).as_ref()
}
fn c(s: &str) -> CString { CString::new(s.replace('\0', "")).unwrap() }

/// What the page asks for. Times are seconds.
#[derive(Deserialize, Debug)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Order {
    /// `n` counts what was loaded, so news about an earlier video is not mistaken for this one's. `track` is the sound to pick in the file itself.
    Load { n: u64, url: String, hls: bool, live: bool, start: f64, track: Option<i64>, paused: bool },
    Play, Pause, Stop, Seek { to: f64 }, Rate { by: f64 }, Volume { to: f64, muted: bool },
    /// Another sound track of the file.
    Sound { track: i64 },
    /// A subtitle that is a picture, drawn by the player. None for no subtitle.
    Picture { track: Option<i64> },
    /// No black bars, with the edges of the picture cut off.
    Fill { on: bool },
    /// Where in the window the video goes, as shares of its size.
    Place { left: f64, top: f64, right: f64, bottom: f64 },
}
#[derive(Serialize, Clone, Debug, Default)]
pub struct News { pub n: u64, /// loaded, playing, paused, waiting, ended, failed, or time
    pub what: &'static str, pub t: f64, /// What is in memory begins at `first` and ends at `end`
    pub first: f64, pub end: f64, pub length: f64, pub gone: bool, pub why: String, pub stats: Option<Stats> }
#[derive(Serialize, Clone, Debug, Default)]
pub struct Stats { buffer: f64, bandwidth: f64, dropped: u64, frames: u64, width: u32, height: u32, fps: f64, decoder: String }

/// mpv refuses to start when numbers have a comma in them. GTK sets what the person uses while it starts, so this comes after that, and only once:
/// later on other threads read it.
pub fn points() { static ONCE: std::sync::Once = std::sync::Once::new(); ONCE.call_once(|| { /* SAFETY: `main` calls this on the window's thread, before there is a page or a player. */ #[cfg(unix)] unsafe { libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr()); } }); }
/// One mpv. The video has one, and the music has another.
pub struct Core { pub lib: &'static Lib, pub h: Handle }
// SAFETY: mpv's handle may be used from any thread.
unsafe impl Send for Core {}
unsafe impl Sync for Core {}
impl Core {
    /// `watch` are the properties whose changes wake up `wait_event`.
    pub fn new(options: &[(&str, &str)], watch: &[&str]) -> Option<Core> {
        let lib = lib()?;
        points();
        let h = unsafe { (lib.create)() }; if h.is_null() { return None; }
        // An option this version does not know is not worth failing for.
        for (k, v) in BASE.iter().chain(options).chain(if cfg!(feature = "drive") { &[("ao", "null")][..] } else { &[] }) { unsafe { (lib.set_option_string)(h, c(k).as_ptr(), c(v).as_ptr()); } }
        if unsafe { (lib.initialize)(h) } < 0 { return None; }
        for p in watch { unsafe { (lib.observe_property)(h, 0, c(p).as_ptr(), 0); } }
        Some(Core { lib, h })
    }
    pub fn set(&self, k: &str, v: &str) { unsafe { (self.lib.set_property_string)(self.h, c(k).as_ptr(), c(v).as_ptr()); } }
    pub fn get(&self, k: &str) -> Option<String> {
        // SAFETY: mpv gives back a string of its own that has to be freed by it, or null.
        unsafe { let s = (self.lib.get_property_string)(self.h, c(k).as_ptr()); if s.is_null() { return None; } let r = CStr::from_ptr(s).to_string_lossy().into_owned(); (self.lib.free)(s.cast()); Some(r) }
    }
    pub fn num(&self, k: &str) -> Option<f64> { self.get(k)?.parse().ok() }
    pub fn yes(&self, k: &str) -> bool { self.get(k).is_some_and(|v| v == "yes") }
    pub fn run(&self, a: &[&str]) -> c_int { let v: Vec<CString> = a.iter().map(|s| c(s)).collect(); let mut p: Vec<*const c_char> = v.iter().map(|s| s.as_ptr()).collect(); p.push(ptr::null()); unsafe { (self.lib.command)(self.h, p.as_ptr()) } }
    /// Waits a moment for something to happen: what it was, and for a file that began or ended which one, why, and with what error.
    pub fn wait(&self, secs: f64) -> (c_int, i64, c_int, String) {
        // SAFETY: the event stays valid until the next call, and each player has one thread that waits for them.
        let e = unsafe { &*(self.lib.wait_event)(self.h, secs) };
        match e.id {
            6 => (6, unsafe { *(e.data as *const i64) }, 0, String::new()),
            7 => { let end = unsafe { &*(e.data as *const EndFile) }; (7, end.entry, end.reason, if end.reason == 4 { unsafe { CStr::from_ptr((self.lib.error_string)(end.error)) }.to_string_lossy().into_owned() } else { String::new() }) }
            id => (id, 0, 0, String::new()),
        }
    }
}
/// What a film needed goes back to the system once it is over. Otherwise it would stay with Mako until it is closed.
fn give_back() {
    // SAFETY: it only looks for free memory, and any thread may ask for that.
    #[cfg(all(target_os = "linux", target_env = "gnu"))] unsafe { libc::malloc_trim(0); }
}
/// For every kind of player.
const BASE: [(&str, &str); 17] = [("config", "no"), ("load-scripts", "no"), ("ytdl", "no"), ("osc", "no"), ("osd-level", "0"), ("input-default-bindings", "no"), ("terminal", "no"), ("idle", "yes"), ("force-seekable", "no"), ("hr-seek", "yes"), ("cache", "yes"), ("stream-lavf-o", "reconnect=1,reconnect_streamed=1,reconnect_delay_max=5"),
    ("sid", "no"), ("audio-display", "no"), ("audio-client-name", "Mako"), ("volume-max", "100"), ("user-agent", "Mako Desktop")];

pub struct Player { core: Core, orders: Mutex<mpsc::Sender<Order>>, now: Mutex<Now> }
impl std::ops::Deref for Player { type Target = Core; fn deref(&self) -> &Core { &self.core } }
#[derive(Default)]
struct Now { n: u64, entry: i64, on: bool, loaded: bool, said: &'static str }

impl Player {
    /// `more` are the options for how pictures reach the window.
    pub fn new(more: &[(&str, &str)], news: impl Fn(News) + Send + 'static) -> Option<&'static Player> {
        let base = [("input-vo-keyboard", "no"), ("input-cursor", "no"), ("cursor-autohide", "no"), ("keep-open", "yes"), ("keep-open-pause", "no"), ("hwdec", "auto-safe"), ("deinterlace", "auto"), ("background", "color"), ("background-color", "#000000"),
            ("cache-pause-initial", "no"), ("cache-pause-wait", "2"), ("demuxer-max-bytes", "256MiB"), ("demuxer-max-back-bytes", "64MiB"), ("demuxer-readahead-secs", "60"), ("network-timeout", "40"),
            ("sub-auto", "no"), ("audio-file-auto", "no"), ("audio-channels", "auto-safe"), ("title", "Mako")];
        let core = Core::new(&[&base[..], more].concat(), &["pause", "core-idle", "paused-for-cache", "eof-reached", "seeking"])?;
        let (tx, rx) = mpsc::channel();
        let p: &'static Player = Box::leak(Box::new(Player { core, orders: Mutex::new(tx), now: Default::default() }));
        // Orders wait for mpv, and mpv waits for the window to draw. So they never run on the window's own thread.
        std::thread::spawn(move || while let Ok(o) = rx.recv() {
            let mut over = matches!(o, Order::Stop); p.obey(o);
            while over { match rx.recv_timeout(std::time::Duration::from_secs(2)) { Ok(o) => { over = matches!(o, Order::Stop); p.obey(o); } Err(mpsc::RecvTimeoutError::Timeout) => { give_back(); over = false; } Err(_) => return } }
        });
        std::thread::spawn(move || p.listen(news));
        Some(p)
    }
    pub fn order(&self, o: Order) { let _ = self.orders.lock().unwrap().send(o); }

    fn obey(&self, o: Order) {
        match o {
            Order::Load { n, url, hls, live, start, track, paused } => {
                // The lock is held until mpv's own number is known, or news about the one before would pass for news about this one.
                let mut x = self.now.lock().unwrap(); *x = Now { n, ..Default::default() };
                // The list of a stream that is still being made looks like a live one, which players join near its end.
                self.set("demuxer-lavf-o", if hls { "live_start_index=0,http_persistent=1" } else { "" });
                self.set("start", &if live || start < 0.1 { "none".into() } else { format!("{start:.3}") });
                self.set("aid", &track.map(|t| (t + 1).to_string()).unwrap_or("auto".into())); self.set("sid", "no");
                self.set("pause", if paused { "yes" } else { "no" }); self.set("speed", "1");
                self.run(&["loadfile", &url, "replace"]);
                if let Some(e) = self.num("playlist/0/id") { x.entry = e as i64; }
            }
            Order::Stop => { *self.now.lock().unwrap() = Now::default(); self.run(&["stop"]); }
            Order::Play => self.set("pause", "no"), Order::Pause => self.set("pause", "yes"),
            Order::Seek { to } => { self.run(&["seek", &format!("{to:.3}"), "absolute+exact"]); }
            Order::Rate { by } => self.set("speed", &format!("{by:.3}")),
            Order::Volume { to, muted } => { self.set("volume", &format!("{:.1}", to.clamp(0.0, 1.0) * 100.0)); self.set("mute", if muted { "yes" } else { "no" }); }
            Order::Sound { track } => self.set("aid", &(track + 1).to_string()),
            Order::Picture { track } => self.set("sid", &track.map(|t| (t + 1).to_string()).unwrap_or("no".into())),
            Order::Fill { on } => self.set("panscan", if on { "1" } else { "0" }),
            Order::Place { left, top, right, bottom } => for (k, v) in [("left", left), ("top", top), ("right", right), ("bottom", bottom)] { self.set(&format!("video-margin-ratio-{k}"), &format!("{:.5}", v.clamp(0.0, 1.0))); },
        }
    }
    fn listen(&self, news: impl Fn(News)) {
        let mut beat = std::time::Instant::now(); let mut count = 0u32;
        loop {
            // A new film wakes it up, so without one there is no need to look around.
            let (id, entry, reason, why) = self.wait(if self.now.lock().unwrap().n == 0 { 30.0 } else { 0.2 }); let mut look = id == 0;
            match id {
                1 => return,
                6 => { let mut x = self.now.lock().unwrap(); if x.entry == 0 { x.entry = entry; } if x.entry == entry { x.on = true; } }
                8 => { let n = { let mut x = self.now.lock().unwrap(); if !x.on { continue; } x.loaded = true; x.n }; news(News { n, what: "loaded", length: self.num("duration").unwrap_or(0.0), ..Default::default() }); look = true; }
                7 => {
                    let mut x = self.now.lock().unwrap();
                    // It led somewhere else, which gets a number of its own.
                    if reason == 5 && x.entry == entry { x.entry = 0; }
                    if reason == 4 && x.entry == entry && x.n > 0 {
                        let (n, gone) = (x.n, x.loaded); drop(x); *self.now.lock().unwrap() = Now::default(); news(News { n, what: "failed", gone, why, ..Default::default() });
                    }
                }
                21 | 22 => look = true,
                _ => {}
            }
            if !look { continue; }
            let (n, loaded, said) = { let x = self.now.lock().unwrap(); (x.n, x.loaded && x.on, x.said) };
            if n == 0 || !loaded { continue; }
            let is = if self.yes("eof-reached") { "ended" } else if self.yes("paused-for-cache") || self.yes("seeking") { "waiting" } else if self.yes("pause") { "paused" } else if !self.yes("core-idle") { "playing" } else { said };
            let turn = is != said && !is.is_empty();
            if turn { self.now.lock().unwrap().said = is; }
            if turn || beat.elapsed().as_millis() >= 190 {
                beat = std::time::Instant::now(); count += 1;
                let mut x = self.time(n); if turn || count % 5 == 0 { x.stats = Some(self.stats()); }
                if is != "waiting" { news(x.clone()); }
                if turn { news(News { what: is, ..x }); }
            }
        }
    }
    fn time(&self, n: u64) -> News {
        let t = self.num("time-pos").unwrap_or(0.0); let (mut first, mut end) = (t, t);
        if let Some(v) = self.get("demuxer-cache-state").and_then(|s| serde_json::from_str::<Value>(&s).ok()) && let Some(r) = v["seekable-ranges"].as_array() {
            for r in r { if let (Some(a), Some(b)) = (r["start"].as_f64(), r["end"].as_f64()) && a <= t + 1.0 && b >= t - 1.0 { first = a.min(t); end = b.max(t); } }
        }
        News { n, what: "time", t, first, end, length: self.num("duration").unwrap_or(0.0), ..Default::default() }
    }
    fn stats(&self) -> Stats {
        let n = |k| self.num(k).unwrap_or(0.0);
        let how = match self.get("hwdec-current").as_deref() { None | Some("no" | "") => String::new(), Some(h) => format!(" on the graphics card ({h})") };
        let drops = n("frame-drop-count") + n("decoder-frame-drop-count"); let fps = n("container-fps");
        Stats { buffer: n("demuxer-cache-duration"), bandwidth: n("cache-speed") * 8.0 / 1000.0, dropped: drops as u64, frames: 0, width: n("video-params/w") as u32, height: n("video-params/h") as u32, fps, decoder: self.get("current-tracks/video/codec").map(|c| format!("mpv, {c}{}", if how.is_empty() { " on the processor" } else { &how })).unwrap_or_default() }
    }
}
