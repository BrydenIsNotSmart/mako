//! The keyboard's media keys and the system's media panel, and keeping the screen on while something plays.
use std::{sync::Mutex, time::Duration};

use serde::Deserialize;
use souvlaki::{MediaControlEvent as E, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use tauri::{AppHandle, Emitter};

#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct On { title: String, sub: String, paused: bool, position: f64, duration: f64 }
pub struct Keys { app: AppHandle, controls: Mutex<Option<MediaControls>>, last: Mutex<Option<On>>, awake: Mutex<Option<keepawake::KeepAwake>> }
// SAFETY: only used under its lock.
unsafe impl Send for Keys {}
unsafe impl Sync for Keys {}

impl Keys {
    pub fn new(app: AppHandle) -> Keys { Keys { app, controls: Mutex::new(None), last: Mutex::new(None), awake: Mutex::new(None) } }
    /// Only made once something plays, so that Mako does not sit in the panel for nothing.
    fn make(&self) -> Option<MediaControls> {
        #[cfg(windows)] let hwnd = { use tauri::Manager; Some(self.app.get_webview_window("main")?.hwnd().ok()?.0.cast()) };
        #[cfg(not(windows))] let hwnd = None;
        let mut c = MediaControls::new(PlatformConfig { dbus_name: "mako", display_name: "Mako", hwnd }).ok()?; let app = self.app.clone();
        c.attach(move |e| {
            let (what, by) = match e { E::Play => ("play", 0.0), E::Pause => ("pause", 0.0), E::Toggle => ("toggle", 0.0), E::Stop => ("stop", 0.0), E::Next => ("next", 0.0), E::Previous => ("previous", 0.0), E::Seek(d) => ("skip", if d == SeekDirection::Forward { 30.0 } else { -10.0 }), E::SeekBy(d, t) => ("skip", if d == SeekDirection::Forward { t.as_secs_f64() } else { -t.as_secs_f64() }), E::SetPosition(p) => ("seek", p.0.as_secs_f64()), _ => return };
            let _ = app.emit_to("main", "key", (what, by));
        }).ok()?;
        Some(c)
    }
    pub fn set(&self, now: Option<On>) {
        let mut c = self.controls.lock().unwrap(); let mut last = self.last.lock().unwrap();
        let Some(n) = now else { *last = None; if let Some(mut c) = c.take() { let _ = c.set_playback(MediaPlayback::Stopped); let _ = c.detach(); } *self.awake.lock().unwrap() = None; return };
        if c.is_none() { *c = self.make(); } let Some(c) = c.as_mut() else { return };
        if last.as_ref().is_none_or(|l| (&l.title, &l.sub, l.duration) != (&n.title, &n.sub, n.duration)) { let _ = c.set_metadata(MediaMetadata { title: Some(&n.title), artist: (!n.sub.is_empty()).then_some(n.sub.as_str()), duration: (n.duration > 0.0).then(|| Duration::from_secs_f64(n.duration)), ..Default::default() }); }
        let at = Some(MediaPosition(Duration::from_secs_f64(n.position.max(0.0))));
        let _ = c.set_playback(if n.paused { MediaPlayback::Paused { progress: at } } else { MediaPlayback::Playing { progress: at } }); *last = Some(n);
    }
    /// The screen stays on while the picture moves, and may go dark when it is paused.
    pub fn awake(&self, what: &str) {
        let on = match what { "playing" => true, "paused" | "ended" | "failed" => false, _ => return };
        let mut a = self.awake.lock().unwrap(); if on == a.is_some() { return; }
        *a = if on { keepawake::Builder::default().display(true).idle(true).reason("Watching a video").app_name("Mako").app_reverse_domain("app.mako.desktop").create().ok() } else { None };
    }
}
