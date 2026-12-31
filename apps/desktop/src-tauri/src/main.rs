#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Mako for the desktop: the web app in a window of its own, with a real video player behind it.
#[cfg(target_os = "linux")] mod frame; mod keys; #[cfg(target_os = "linux")] mod layer; mod link; mod mpv; mod sound; mod stage; mod update;

use std::sync::{Arc, Mutex};

use link::{Found, Link};
use mpv::{Order, Player};
use serde_json::{Value, json};
use tauri::{Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, http::{Response, StatusCode, header}, ipc::Channel};

/// What runs behind the page.
struct Desk { link: Arc<Link>, player: Mutex<Option<&'static Player>>, /// The music, once there is any
    sound: Mutex<Option<&'static sound::Sound>>, /// Windows can be laid over each other, which showing video needs
    layers: std::sync::atomic::AtomicBool, keys: keys::Keys }
type D<'a> = State<'a, Desk>;

/// Where things stand when the page opens: no server chosen, not reachable, or in.
#[tauri::command]
async fn start(d: D<'_>) -> Result<Value, ()> {
    // Without some of its plugins, the page's own player takes the whole page down on Linux.
    let player = d.player.lock().unwrap().is_some(); let lone = cfg!(target_os = "linux") && !player && std::env::var_os("MAKO_NO_MPV").is_none();
    let s = d.link.saved(); let place = if !d.layers.load(std::sync::atomic::Ordering::Relaxed) { "layers" } else if lone { "mpv" } else if s.is_none() { "connect" } else if d.link.base().is_some() || d.link.find().await { "in" } else { "lost" };
    Ok(json!({ "where": place, "name": s.map(|s| s.name), "device": device(), "player": player }))
}
#[tauri::command]
async fn scan(d: D<'_>, found: Channel<Found>) -> Result<(), ()> { d.link.scan(|f| { let _ = found.send(f); }).await; Ok(()) }
#[tauri::command]
async fn reach(d: D<'_>, text: String) -> Result<Option<Found>, ()> { Ok(d.link.reach(&text).await) }
/// Asked again here, so that what is remembered is what the server itself said.
#[tauri::command]
async fn connect(d: D<'_>, base: String) -> Result<bool, ()> { Ok(match d.link.ask(&base, 6000).await { Some(f) => { d.link.connect(f); true } None => false }) }
#[tauri::command]
fn forget(d: D) { d.link.forget(); }
/// The page names the video by its place on the server.
#[tauri::command]
fn play(d: D, mut order: Order) {
    if let Order::Load { url, .. } = &mut order { let Some(b) = d.link.base().filter(|_| url.starts_with("/api/stream/")) else { return }; *url = format!("{b}{url}"); }
    if let Some(p) = *d.player.lock().unwrap() { p.order(order); }
}
/// Music. Its player is only made once there is something to play.
#[tauri::command]
fn tune(app: tauri::AppHandle, d: D, mut order: sound::Tune) {
    let base = d.link.base(); let load = matches!(order, sound::Tune::Load { .. } | sound::Tune::Volume { .. }); for s in order.songs() { let Some(b) = base.as_ref().filter(|_| s.url.starts_with("/api/music/stream/")) else { return }; s.url = format!("{b}{}", s.url); }
    let mut s = d.sound.lock().unwrap(); if s.is_none() && load { *s = sound::Sound::new(move |b| { let _ = app.emit_to("main", "sound", b); }); }
    if let Some(s) = *s { s.order(order); }
}
/// Puts a file of the server, or a text of the page, in the Downloads folder. Says what it is called there.
#[tauri::command]
async fn save(app: tauri::AppHandle, d: D<'_>, url: Option<String>, name: String, text: String) -> Result<String, String> {
    let dir = app.path().download_dir().map_err(|e| e.to_string())?; std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let done = match url { Some(u) if u.starts_with("/api/") => d.link.fetch(&u, |n| free(&dir, n)).await, Some(_) => return Err("Not a file of the server".into()), None => { let p = free(&dir, &name); std::fs::write(&p, text).map(|_| p).map_err(Into::into) } };
    done.map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned()).map_err(|e| e.to_string())
}
/// What is on, for the keyboard's play key and the system's media panel. None when nothing is.
#[tauri::command]
async fn on(app: tauri::AppHandle, d: D<'_>, now: Option<keys::On>) -> Result<(), ()> {
    let art = now.as_ref().and_then(|n| n.art.clone()).filter(|a| a.starts_with("/api/image?")); let new = d.keys.set(now); let Some(art) = art.filter(|_| new) else { return Ok(()) };
    // The panel wants a file, and the picture is on the server.
    let Ok(dir) = app.path().app_cache_dir() else { return Ok(()) }; let Ok(q) = tauri::http::Request::get(format!("mako://localhost{art}")).body(vec![]) else { return Ok(()) };
    let r = d.link.pass(q).await; if r.status() != StatusCode::OK || std::fs::create_dir_all(&dir).is_err() { return Ok(()) }
    // Another name every time, because panels remember a picture by its name.
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); let i = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed); let p = dir.join(format!("playing-{i}.jpg"));
    if std::fs::write(&p, r.body()).is_ok() { if i > 1 { let _ = std::fs::remove_file(dir.join(format!("playing-{}.jpg", i - 2))); } d.keys.picture(&art, p); } Ok(())
}

/// The page has told the server where it stopped.
#[tauri::command]
fn gone(w: tauri::WebviewWindow) { let _ = w.destroy(); }

/// Which buttons windows have on this desktop, and where. Only Linux has a say in it.
#[tauri::command]
fn buttons() -> Option<String> { #[cfg(target_os = "linux")] return frame::buttons(); #[cfg(not(target_os = "linux"))] None }
/// The mouse has the window by its bar.
#[tauri::command]
fn drag(w: tauri::WebviewWindow) {
    #[cfg(target_os = "linux")] { let of = w.clone(); let _ = w.with_webview(move |v| if let Ok(g) = of.gtk_window() { frame::drag(&g, &v.inner()); }); }
    #[cfg(not(target_os = "linux"))] { let _ = w.start_dragging(); }
}
/// The system's own menu for the window, where a page can open it.
#[tauri::command]
fn menu(w: tauri::WebviewWindow) { #[cfg(target_os = "linux")] { let of = w.clone(); let _ = w.run_on_main_thread(move || if let Ok(g) = of.gtk_window() { frame::menu(&g); }); } #[cfg(not(target_os = "linux"))] let _ = w; }

fn device() -> String {
    let os = if cfg!(windows) { "Windows" } else if cfg!(target_os = "macos") { "Mac" } else { "Linux" };
    let name = std::env::var("COMPUTERNAME").ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok()).or_else(|| std::process::Command::new("hostname").output().ok().and_then(|o| String::from_utf8(o.stdout).ok())).map(|n| n.trim().trim_end_matches(".local").to_string()).filter(|n| !n.is_empty() && n != "localhost");
    name.map(|n| format!("{n} ({os})")).unwrap_or_else(|| format!("{os} computer"))
}
/// A name that no file there has yet.
fn free(d: &std::path::Path, name: &str) -> std::path::PathBuf {
    // Without what Windows does not take in a name, or takes for another drive. Names of devices are no names of files there either.
    let clean: String = name.rsplit(['/', '\\']).next().unwrap_or("").chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect(); let clean = clean.trim_start_matches('.').trim_end_matches(['.', ' ']);
    let stem = clean.split('.').next().unwrap_or("").to_ascii_uppercase(); let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT"));
    let name = if clean.is_empty() || device { format!("mako{}", if device { format!("-{clean}") } else { String::new() }) } else { clean.to_string() }; let name = name.as_str();
    let (a, b) = name.rsplit_once('.').map(|(a, b)| (a, format!(".{b}"))).unwrap_or((name, String::new()));
    (1..).map(|n| d.join(if n == 1 { name.to_string() } else { format!("{a} ({n}){b}") })).find(|p| !p.exists()).unwrap()
}
const CSP: &str = "default-src 'self'; img-src 'self' blob: data:; media-src 'self' blob: data:; style-src 'self' 'unsafe-inline'; connect-src 'self' ipc: http://ipc.localhost; worker-src 'self' blob:; object-src 'none'; base-uri 'none'; form-action 'self'; frame-src 'none'";
/// The page itself. Every address in it that is not a file is the page.
fn page(app: &tauri::AppHandle, path: &str) -> Response<Vec<u8>> {
    let r = app.asset_resolver(); let Some(a) = r.get(path.trim_start_matches('/').into()).or_else(|| r.get("index.html".into())) else { return link::reply(StatusCode::NOT_FOUND, "text/plain", b"The app was built without its pages.".to_vec()) };
    let mut out = link::reply(StatusCode::OK, &a.mime_type, a.bytes); out.headers_mut().insert(header::CONTENT_SECURITY_POLICY, CSP.parse().unwrap()); out
}

/// Mako is one page that never goes away, so there are no old ones to keep whole in memory.
#[cfg(target_os = "linux")]
fn thrifty(v: &webkit2gtk::WebView) {
    use webkit2gtk::{CacheModel, SettingsExt, WebContextExt, WebViewExt};
    if let Some(s) = WebViewExt::settings(v) { s.set_enable_page_cache(false); }
    if let Some(c) = v.context() { c.set_cache_model(CacheModel::DocumentBrowser); }
}

fn main() {
    // Some NVIDIA drivers show an empty window otherwise.
    #[cfg(target_os = "linux")] if std::path::Path::new("/proc/driver/nvidia").exists() && std::env::var_os("__NV_DISABLE_EXPLICIT_SYNC").is_none() { unsafe { std::env::set_var("__NV_DISABLE_EXPLICIT_SYNC", "1"); } }
    // The desktop finds the icon by this name: it is the name of the installed menu entry.
    #[cfg(target_os = "linux")] gtk::glib::set_prgname(Some("Mako"));
    let front = |app: &tauri::AppHandle| if let Some(w) = app.get_webview_window("main") { let _ = w.unminimize(); let _ = w.show(); let _ = w.set_focus(); };
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(move |app, _, _| front(app)))
        // Its own way with links asks for a permission the page does not have, and then nothing happens. `on_new_window` below opens them.
        .plugin(tauri_plugin_opener::Builder::new().open_js_links_on_click(false).build())
        .plugin(tauri_plugin_window_state::Builder::new().with_state_flags(if cfg!(target_os = "linux") { tauri_plugin_window_state::StateFlags::empty() } else { tauri_plugin_window_state::StateFlags::SIZE } | tauri_plugin_window_state::StateFlags::POSITION | tauri_plugin_window_state::StateFlags::MAXIMIZED).build())
        .register_asynchronous_uri_scheme_protocol("mako", |c, r, answer| {
            let app = c.app_handle().clone(); let path = r.uri().path().to_string();
            if !path.starts_with("/api/") { answer.respond(page(&app, &path)); return; }
            let l = app.state::<Desk>().link.clone(); tauri::async_runtime::spawn(async move { answer.respond(l.pass(r).await) });
        })
        .invoke_handler(tauri::generate_handler![start, scan, reach, connect, forget, play, tune, on, save, gone, buttons, drag, menu, update::latest, update::fetch_update, update::install_update, #[cfg(feature = "drive")] said])
        .setup(move |app| {
            mpv::points();
            let link = Arc::new(Link::new(app.path().app_config_dir()?.join("server.json")));
            app.manage(update::Update::default());
            app.manage(Desk { link, player: Mutex::new(None), sound: Mutex::new(None), layers: true.into(), keys: keys::Keys::new(app.handle().clone()) });
            // Only the page itself. What the server sends is never opened as a page of this program: it could give orders here.
            let own = |u: &tauri::Url| !u.path().starts_with("/api/") && u.port().is_none() && (u.scheme() == "mako" && u.host_str() == Some("localhost") || cfg!(windows) && u.scheme() == "http" && u.host_str() == Some("mako.localhost"));
            let b = WebviewWindowBuilder::new(app, "main", WebviewUrl::CustomProtocol("mako://localhost/".parse()?))
                .title("Mako").inner_size(1280.0, 800.0).min_inner_size(420.0, 420.0).transparent(true).background_color(tauri::window::Color(15, 22, 38, 0)).focused(true).theme(Some(tauri::Theme::Dark))
                // Links to other sites belong in the browser.
                .on_navigation(move |u| own(u) || u.scheme() == "about")
                .on_new_window({ let app = app.handle().clone(); move |u, _| { use tauri_plugin_opener::OpenerExt; if u.scheme() == "https" || u.scheme() == "http" { let _ = app.opener().open_url(u.as_str(), None::<&str>); } tauri::webview::NewWindowResponse::Deny } });
            // A new title makes macOS put its three lights back in the corner, and it does not show the title anyway.
            #[cfg(not(target_os = "macos"))] let b = b.on_document_title_changed(|w, t| { let _ = w.set_title(&t); });
            // The page draws the title bar. macOS keeps its three lights, and Linux gets a frame of GTK's before the window is seen.
            #[cfg(target_os = "macos")] let b = b.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true).traffic_light_position(tauri::LogicalPosition::new(20., 29.));
            #[cfg(windows)] let b = b.decorations(false).shadow(true);
            #[cfg(target_os = "linux")] let b = b.visible(false);
            let w = b.build()?;
            #[cfg(target_os = "linux")] { if let Ok(g) = w.gtk_window() { frame::dress(&g); frame::keep(&g, app.path().app_config_dir()?.join("window.json")); } w.with_webview(|v| { frame::cut(&v.inner()); thrifty(&v.inner()); })?; w.show()?; let _ = w.set_focus(); }
            let news = { let app = app.handle().clone(); move |n: mpv::News| { app.state::<Desk>().keys.awake(n.what); let _ = app.emit_to("main", "player", n); } };
            #[cfg(target_os = "linux")] { use gtk::prelude::*; if let Ok(g) = w.gtk_window() && let Some(s) = GtkWindowExt::screen(&g) { app.state::<Desk>().layers.store(s.is_composited(), std::sync::atomic::Ordering::Relaxed); } }
            if app.state::<Desk>().layers.load(std::sync::atomic::Ordering::Relaxed) { *app.state::<Desk>().player.lock().unwrap() = stage::mount(&w, news); }
            #[cfg(feature = "drive")] { let w = w.clone(); std::thread::spawn(move || for l in std::io::stdin().lines().map_while(Result::ok) { let _ = w.eval(l); }); }
            Ok(())
        })
        .on_window_event(|w, e| if let tauri::WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close(); let _ = w.hide(); let _ = w.emit("bye", ());
            // A page that hangs does not keep the program running.
            let w = w.clone(); std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_secs(3)); let _ = w.destroy(); });
        })
        .run(tauri::generate_context!()).expect("Mako could not start");
}
#[cfg(test)]
mod tests {
    #[test] fn names_of_files() {
        let d = std::env::temp_dir().join(format!("mako-free-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let n = |s: &str| super::free(&d, s).strip_prefix(&d).unwrap().to_string_lossy().into_owned();
        for (a, b) in [("Film.mkv", "Film.mkv"), ("../../.bashrc", "bashrc"), ("C:payload.bat", "C_payload.bat"), ("a\\b.txt", "b.txt"), ("nul.txt", "mako-nul.txt"), ("", "mako"), ("..", "mako"), ("Is it?.mkv", "Is it_.mkv")] { assert_eq!(n(a), b); }
        std::fs::write(d.join("Film.mkv"), "").unwrap(); assert_eq!(n("Film.mkv"), "Film (2).mkv"); let _ = std::fs::remove_dir_all(d);
    }
}
#[cfg(feature = "drive")] #[tauri::command] fn said(text: String) { println!("{text}"); }
