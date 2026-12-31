//! Where the picture goes: behind the page, which leaves a hole for it.
use tauri::WebviewWindow;

use crate::mpv::{News, Player};

#[cfg(target_os = "linux")]
pub fn mount(w: &WebviewWindow, news: impl Fn(News) + Send + 'static) -> Option<&'static Player> {
    let p = Player::new(&[("vo", "libmpv")], news)?;
    w.with_webview(move |v| linux::mount(&v.inner(), p)).ok()?;
    Some(p)
}
/// Windows puts mpv's own window inside ours, underneath the page.
#[cfg(windows)]
pub fn mount(w: &WebviewWindow, news: impl Fn(News) + Send + 'static) -> Option<&'static Player> { Player::new(&[("vo", "gpu"), ("wid", &(w.hwnd().ok()?.0 as i64).to_string())], news) }
#[cfg(not(any(windows, target_os = "linux")))]
pub fn mount(_: &WebviewWindow, _: impl Fn(News) + Send + 'static) -> Option<&'static Player> { None }

#[cfg(target_os = "linux")]
pub mod linux {
    use std::{cell::{Cell, RefCell}, ffi::{CStr, c_char, c_int, c_void}, ptr, rc::Rc, sync::{OnceLock, atomic::{AtomicBool, Ordering::SeqCst}}};

    use gtk::{glib, prelude::*};
    use webkit2gtk::WebView;

    use crate::{frame, layer::{Layer, Room}, mpv::{Param, Player}};

    #[repr(C)] pub struct Init { pub get: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void, pub ctx: *mut c_void }
    #[repr(C)] pub struct Fbo { pub fbo: c_int, pub w: c_int, pub h: c_int, pub format: c_int }
    type Find = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    /// Finds OpenGL functions the way the window's own drawing was set up.
    pub unsafe extern "C" fn find(_: *mut c_void, name: *const c_char) -> *mut c_void {
        static BY: OnceLock<Option<(libloading::Library, Find)>> = OnceLock::new();
        let by = BY.get_or_init(|| unsafe {
            let egl = libloading::Library::new("libEGL.so.1").ok();
            let on = egl.as_ref().and_then(|l| Some((*l.get::<unsafe extern "C" fn() -> *mut c_void>(b"eglGetCurrentContext\0").ok()?)())).is_some_and(|c| !c.is_null());
            let (l, n) = if on { (egl?, &b"eglGetProcAddress\0"[..]) } else { (libloading::Library::new("libGL.so.1").ok()?, &b"glXGetProcAddressARB\0"[..]) };
            let f = *l.get::<Find>(n).ok()?; Some((l, f))
        });
        by.as_ref().map(|(_, f)| unsafe { f(name) }).unwrap_or(ptr::null_mut())
    }
    static DUE: AtomicBool = AtomicBool::new(false);
    /// mpv calls this from its own threads when there is a new picture.
    unsafe extern "C" fn due(_: *mut c_void) { if !DUE.swap(true, SeqCst) { glib::idle_add_full(glib::Priority::HIGH_IDLE, || { DUE.store(false, SeqCst); AREA.with(|a| if let Some(a) = a.take() { a.queue_render(); a_put(a); }); glib::ControlFlow::Break }); } }
    thread_local! { static AREA: Cell<Option<gtk::GLArea>> = const { Cell::new(None) }; }
    fn a_put(a: gtk::GLArea) { AREA.with(|x| x.set(Some(a))); }

    /// On Wayland the video gets a surface of its own. Everywhere else, and when that does not work, it is a part of the window.
    pub fn mount(page: &WebView, p: &'static Player) {
        if std::env::var_os("MAKO_VIDEO_INSIDE").is_some() || !page.display().type_().name().contains("Wayland") { inside(page, p); return; }
        let layer: Rc<RefCell<Option<Layer>>> = Rc::default(); let l = layer.clone(); let within: Rc<Cell<bool>> = Rc::default(); let (own, again) = (within.clone(), Cell::new(false)); let inside = move |page: &WebView| { own.set(true); inside(page, p); };
        let begin = move |page: &WebView| {
            let (Some(top), Some(room)) = (page.toplevel(), room(page)) else { inside(page); return }; let window = top.window().map(|w| ask(c"gdk_wayland_window_get_wl_surface", w.as_ptr().cast())).unwrap_or(ptr::null_mut());
            // SAFETY: the window is there, and `unmap` ends this before the display goes.
            match unsafe { Layer::new(ask(c"gdk_wayland_display_get_wl_display", page.display().as_ptr().cast()), window, room, p) } {
                // It appears together with the next picture of the window.
                // What plays lost its picture with the surface before this one. Asked for somewhere else, because mpv may wait for this thread.
                Ok(x) => { l.replace(Some(x)); top.queue_draw(); if again.replace(true) { std::thread::spawn(move || { p.set("vid", "no"); p.set("vid", "auto"); }); } }
                Err(e) => { eprintln!("the video is drawn inside the window: {e:#}"); inside(page); }
            }
        };
        // Its window has no surface before it is shown, and gets another one each time it was hidden.
        if page.is_mapped() { begin(page); }
        let l = layer.clone(); page.connect_map(move |page| if l.borrow().is_none() && !within.get() { begin(page); });
        let l = layer.clone(); let fit = Rc::new(move |page: &WebView| if let (Some(l), Some(r)) = (&mut *l.borrow_mut(), room(page)) && l.fit(r) && let Some(t) = page.toplevel() { t.queue_draw(); });
        // At the side of the screen the corners are square, also when the size stays the same.
        if let Some(t) = page.toplevel() { let (page, fit) = (page.clone(), fit.clone()); t.connect_window_state_event(move |_, _| { fit(&page); glib::Propagation::Proceed }); }
        page.connect_size_allocate(move |page, _| fit(page));
        page.connect_unmap(move |_| { layer.take(); });
    }
    fn room(page: &WebView) -> Option<Room> { let (x, y) = page.translate_coordinates(&page.toplevel()?, 0, 0)?; Some(Room { x, y, w: page.allocated_width(), h: page.allocated_height(), scale: page.scale_factor(), round: page.toplevel().and_then(|t| t.downcast().ok()).map_or(0, |t| frame::round(&t)) }) }
    /// Asks GDK for what lies under one of its things.
    fn ask(f: &CStr, of: *mut c_void) -> *mut c_void { unsafe { libloading::Library::new("libgdk-3.so.0").ok().and_then(|l| Some((*l.get::<unsafe extern "C" fn(*mut c_void) -> *mut c_void>(f.to_bytes_with_nul()).ok()?)(of))).unwrap_or(ptr::null_mut()) } }

    fn inside(page: &WebView, p: &'static Player) {
        let Some(home) = page.parent().and_then(|x| x.downcast::<gtk::Box>().ok()) else { return };
        let area = gtk::GLArea::new(); area.set_auto_render(false); area.set_has_alpha(false); area.set_hexpand(true); area.set_vexpand(true);
        let ctx: Rc<Cell<*mut c_void>> = Rc::new(Cell::new(ptr::null_mut()));
        let c = ctx.clone();
        area.connect_realize(move |a| {
            a.make_current(); if a.error().is_some() { return; }
            let mut init = Init { get: find, ctx: ptr::null_mut() };
            let (kind, screen) = display(a);
            // The kinds are API, how OpenGL is set up, and the X11 or Wayland display, which hardware decoding needs.
            let mut ps = [Param { kind: 1, data: c"opengl".as_ptr() as *mut c_void }, Param { kind: 2, data: (&raw mut init).cast() }, Param { kind: if screen.is_null() { 0 } else { kind }, data: screen }, Param { kind: 0, data: ptr::null_mut() }];
            let mut r = ptr::null_mut();
            // SAFETY: the context made current above is the one this is for.
            unsafe { if (p.lib.render_context_create)(&mut r, p.h, ps.as_mut_ptr()) >= 0 { c.set(r); (p.lib.render_context_set_update_callback)(r, Some(due), ptr::null_mut()); } }
        });
        let c = ctx.clone();
        area.connect_unrealize(move |a| { a.make_current(); let r = c.replace(ptr::null_mut()); if !r.is_null() { unsafe { (p.lib.render_context_free)(r); } } });
        area.connect_render(move |a, _| {
            let r = ctx.get(); if r.is_null() { return glib::Propagation::Stop; }
            let k = a.scale_factor(); let mut fbo = 0;
            // SAFETY: GTK has made its context current and bound the picture this area shows.
            unsafe { let get = find(ptr::null_mut(), c"glGetIntegerv".as_ptr()); if !get.is_null() { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, *mut c_int)>(get)(0x8CA6, &mut fbo); } }
            let mut to = Fbo { fbo, w: a.allocated_width() * k, h: a.allocated_height() * k, format: 0 }; let (mut flip, mut wait) = (1 as c_int, 0 as c_int);
            let mut ps = [Param { kind: 3, data: (&raw mut to).cast() }, Param { kind: 4, data: (&raw mut flip).cast() }, Param { kind: 12, data: (&raw mut wait).cast() }, Param { kind: 0, data: ptr::null_mut() }];
            unsafe { (p.lib.render_context_render)(r, ps.as_mut_ptr()); (p.lib.render_context_report_swap)(r); }
            glib::Propagation::Stop
        });
        let pile = gtk::Overlay::new();
        home.remove(page); pile.add(&area); pile.add_overlay(page); home.pack_start(&pile, true, true, 0);
        a_put(area); pile.show_all(); page.grab_focus();
    }
    fn display(a: &gtk::GLArea) -> (c_int, *mut c_void) {
        let d = a.display(); let name = d.type_().name(); let raw = d.as_ptr() as *mut c_void;
        if name.contains("Wayland") { (9, ask(c"gdk_wayland_display_get_wl_display", raw)) } else if name.contains("X11") { (8, ask(c"gdk_x11_display_get_xdisplay", raw)) } else { (0, ptr::null_mut()) }
    }
}
