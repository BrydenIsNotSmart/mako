//! The video on a surface of its own under the window, on Wayland. The window's page is drawn again only when the page changes,
//! and not for every picture of a film. The compositor puts the two together.
use std::{ffi::{c_char, c_int, c_void}, ptr, sync::{Condvar, Mutex, OnceLock, mpsc}, time::Duration};

use anyhow::{Context, Result, bail};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, backend::{Backend, ObjectId}, delegate_noop, globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_compositor::WlCompositor, wl_region::WlRegion, wl_registry::{self, WlRegistry}, wl_subcompositor::WlSubcompositor, wl_subsurface::WlSubsurface, wl_surface::WlSurface}};
use wayland_egl::WlEglSurface;
use wayland_protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};

use crate::{frame::Cutter, mpv::{Param, Player}, stage::linux::{Fbo, Init}};

/// Where the page is on the window's surface, in the window's units, how many real pixels one of those is, and how round its corners are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Room { pub x: i32, pub y: i32, pub w: i32, pub h: i32, pub scale: i32, pub round: i32 }
impl Room { fn real(&self) -> (i32, i32) { (self.w.max(1) * self.scale, self.h.max(1) * self.scale) } }

struct Wants { due: bool, over: bool, room: Room }
struct Bell { wants: Mutex<Wants>, ring: Condvar }
impl Bell { fn tell(&self, f: impl FnOnce(&mut Wants)) { f(&mut self.wants.lock().unwrap()); self.ring.notify_one(); } }

pub struct Layer { bell: &'static Bell, link: Connection, sub: WlSubsurface, room: Room, thread: Option<std::thread::JoinHandle<()>> }
impl Layer {
    /// # Safety
    /// Both have to be of this program's window, and the display has to outlive this.
    pub unsafe fn new(display: *mut c_void, window: *mut c_void, room: Room, p: &'static Player) -> Result<Layer> {
        if display.is_null() || window.is_null() { bail!("there is no window yet"); }
        let own = unsafe { Own::new(display, window, room)? }; let (link, sub) = (own.link.clone(), own.sub.clone());
        // Kept for good: mpv may still call `due` while this ends.
        let bell: &'static Bell = Box::leak(Box::new(Bell { wants: Mutex::new(Wants { due: true, over: false, room }), ring: Condvar::new() }));
        let (say, ready) = mpsc::channel();
        let thread = std::thread::Builder::new().name("video".into()).spawn(move || if let Err(e) = own.show(p, bell, room, &say) { let _ = say.send(Err(e)); })?;
        // Before it can draw, mpv would take a film for one without pictures.
        ready.recv_timeout(Duration::from_secs(5)).context("the video's surface does not answer")??;
        Ok(Layer { bell, link, sub, room, thread: Some(thread) })
    }
    /// Says whether the window has to be drawn again for it: a surface moves together with the one it belongs to.
    pub fn fit(&mut self, room: Room) -> bool {
        if room == self.room { return false; } let moved = (room.x, room.y) != (self.room.x, self.room.y); self.room = room;
        if moved { self.sub.set_position(room.x, room.y); let _ = self.link.flush(); } self.bell.tell(|w| { w.room = room; w.due = true; }); moved
    }
}
impl Drop for Layer { fn drop(&mut self) { self.bell.tell(|w| w.over = true); if let Some(t) = self.thread.take() { let _ = t.join(); } } }

/// mpv calls this from its own threads when there is a new picture.
unsafe extern "C" fn due(bell: *mut c_void) { unsafe { &*(bell as *const Bell) }.tell(|w| w.due = true); }

/// Mako's own part of the connection to the compositor. It has a queue of its own, so GTK never sees these events.
struct Own { link: Connection, queue: EventQueue<Quiet>, display: *mut c_void, surface: WlSurface, sub: WlSubsurface, view: Option<WpViewport>, maker: WlCompositor }
// SAFETY: libwayland may be used from any thread, and this moves to one thread once.
unsafe impl Send for Own {}
struct Quiet;
impl Dispatch<WlRegistry, GlobalListContents> for Quiet { fn event(_: &mut Self, _: &WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {} }
delegate_noop!(Quiet: ignore WlCompositor); delegate_noop!(Quiet: ignore WlSubcompositor); delegate_noop!(Quiet: ignore WlSubsurface); delegate_noop!(Quiet: ignore WlSurface); delegate_noop!(Quiet: ignore WlRegion);
delegate_noop!(Quiet: ignore WpViewporter); delegate_noop!(Quiet: ignore WpViewport);

impl Own {
    unsafe fn new(display: *mut c_void, window: *mut c_void, room: Room) -> Result<Own> {
        let link = Connection::from_backend(unsafe { Backend::from_foreign_display(display.cast()) });
        let (all, mut queue) = registry_queue_init::<Quiet>(&link)?; let q = queue.handle();
        let maker: WlCompositor = all.bind(&q, 3..=6, ())?; let subs: WlSubcompositor = all.bind(&q, 1..=1, ())?; let ports: Option<WpViewporter> = all.bind(&q, 1..=1, ()).ok();
        let window = WlSurface::from_id(&link, unsafe { ObjectId::from_ptr(WlSurface::interface(), window.cast()) }?)?;
        let surface = maker.create_surface(&q, ()); let sub = subs.get_subsurface(&surface, &window, &q, ());
        sub.set_position(room.x, room.y); sub.place_below(&window); sub.set_desync();
        // The mouse is for the page.
        let none = maker.create_region(&q, ()); surface.set_input_region(Some(&none)); none.destroy();
        let view = ports.map(|p| p.get_viewport(&surface, &q, ())); queue.roundtrip(&mut Quiet)?;
        let own = Own { link, queue, display, surface, sub, view, maker }; own.size(room); Ok(own)
    }
    fn size(&self, r: Room) {
        match &self.view { Some(v) => v.set_destination(r.w.max(1), r.h.max(1)), None => self.surface.set_buffer_scale(r.scale) }
        // All but the corners is solid, so the compositor need not look at what lies below.
        let solid = self.maker.create_region(&self.queue.handle(), ()); solid.add(0, r.round, r.w, r.h - 2 * r.round); solid.add(r.round, 0, r.w - 2 * r.round, r.h); self.surface.set_opaque_region(Some(&solid)); solid.destroy();
    }
    fn show(mut self, p: &'static Player, bell: &'static Bell, mut room: Room, say: &mpsc::Sender<Result<()>>) -> Result<()> {
        let (w, h) = room.real(); let native = WlEglSurface::new(self.surface.id(), w, h)?; let gl = Gl::new(self.display, native.ptr() as *mut c_void)?;
        let mut init = Init { get: find, ctx: ptr::null_mut() };
        // The kinds are API, how OpenGL is set up, and the Wayland display, which hardware decoding needs.
        let mut ps = [Param { kind: 1, data: c"opengl".as_ptr() as *mut c_void }, Param { kind: 2, data: (&raw mut init).cast() }, Param { kind: 9, data: self.display }, Param { kind: 0, data: ptr::null_mut() }];
        let mut r = ptr::null_mut();
        // SAFETY: `gl` made its context current on this thread, and only this thread draws.
        if unsafe { (p.lib.render_context_create)(&mut r, p.h, ps.as_mut_ptr()) } < 0 { bail!("mpv cannot draw with this OpenGL"); }
        unsafe { (p.lib.render_context_set_update_callback)(r, Some(due), bell as *const Bell as *mut c_void); }
        let cutter = if gl.alpha { Cutter::new(func) } else { None }; let mut said = false;
        loop {
            let (over, now) = { let mut b = bell.wants.lock().unwrap(); while !b.due && !b.over { b = bell.ring.wait(b).unwrap(); } b.due = false; (b.over, b.room) };
            if over { break; }
            if now != room { room = now; let (w, h) = room.real(); native.resize(w, h, 0, 0); self.size(room); }
            let (w, h) = room.real(); let mut to = Fbo { fbo: 0, w, h, format: 0 }; let (mut flip, mut wait) = (1 as c_int, 0 as c_int);
            let mut ps = [Param { kind: 3, data: (&raw mut to).cast() }, Param { kind: 4, data: (&raw mut flip).cast() }, Param { kind: 12, data: (&raw mut wait).cast() }, Param { kind: 0, data: ptr::null_mut() }];
            unsafe { (p.lib.render_context_render)(r, ps.as_mut_ptr()); } if let Some(c) = &cutter { c.solid(); if room.round > 0 { c.cut([0, 0, w, h], room.round * room.scale, &[[0, 0, w, h]]); } } gl.swap(); unsafe { (p.lib.render_context_report_swap)(r); }
            // The first one is black. Without it, the desktop would show through until a film begins.
            if !said { said = true; let _ = say.send(Ok(())); }
            // Someone else reads the connection. Only what came for this queue is taken out here.
            if self.queue.dispatch_pending(&mut Quiet).is_err() { break; }
        }
        unsafe { (p.lib.render_context_free)(r); }
        gl.end(); drop(native); if let Some(v) = &self.view { v.destroy(); } self.sub.destroy(); self.surface.destroy(); let _ = self.link.flush(); Ok(())
    }
}

macro_rules! egl { ($($name:ident: fn($($a:ty),*) -> $r:ty;)*) => {
    #[allow(non_snake_case)] struct Egl { $($name: unsafe extern "C" fn($($a),*) -> $r,)* _lib: libloading::Library }
    impl Egl { fn open() -> Result<Egl, libloading::Error> { unsafe { let l = libloading::Library::new("libEGL.so.1")?; Ok(Egl { $($name: *l.get(concat!(stringify!($name), "\0").as_bytes())?,)* _lib: l }) } } }
} }
egl! {
    eglGetProcAddress: fn(*const c_char) -> *mut c_void;
    eglGetPlatformDisplay: fn(u32, *mut c_void, *const isize) -> *mut c_void;
    eglInitialize: fn(*mut c_void, *mut c_int, *mut c_int) -> u32;
    eglBindAPI: fn(u32) -> u32;
    eglChooseConfig: fn(*mut c_void, *const c_int, *mut *mut c_void, c_int, *mut c_int) -> u32;
    eglGetConfigAttrib: fn(*mut c_void, *mut c_void, c_int, *mut c_int) -> u32;
    eglCreateContext: fn(*mut c_void, *mut c_void, *mut c_void, *const c_int) -> *mut c_void;
    eglCreateWindowSurface: fn(*mut c_void, *mut c_void, *mut c_void, *const c_int) -> *mut c_void;
    eglMakeCurrent: fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> u32;
    eglSwapInterval: fn(*mut c_void, c_int) -> u32;
    eglSwapBuffers: fn(*mut c_void, *mut c_void) -> u32;
    eglDestroySurface: fn(*mut c_void, *mut c_void) -> u32;
    eglDestroyContext: fn(*mut c_void, *mut c_void) -> u32;
}
fn egl() -> Option<&'static Egl> { static E: OnceLock<Option<Egl>> = OnceLock::new(); E.get_or_init(|| Egl::open().ok()).as_ref() }
unsafe extern "C" fn find(_: *mut c_void, name: *const c_char) -> *mut c_void { egl().map(|e| unsafe { (e.eglGetProcAddress)(name) }).unwrap_or(ptr::null_mut()) }

unsafe extern "C" fn func(name: *const c_char) -> *mut c_void { unsafe { find(ptr::null_mut(), name) } }

struct Gl { e: &'static Egl, d: *mut c_void, s: *mut c_void, c: *mut c_void, alpha: bool }
impl Gl {
    fn new(display: *mut c_void, native: *mut c_void) -> Result<Gl> {
        const WAYLAND: u32 = 0x31D8; const OPENGL: u32 = 0x30A2; const RED: c_int = 0x3024; const ALPHA: c_int = 0x3021;
        let e = egl().context("there is no EGL")?;
        // SAFETY: plain EGL, on a display and a window that outlive what is made here.
        unsafe {
            let d = (e.eglGetPlatformDisplay)(WAYLAND, display, ptr::null()); if d.is_null() || (e.eglInitialize)(d, ptr::null_mut(), ptr::null_mut()) == 0 { bail!("EGL does not start"); }
            if (e.eglBindAPI)(OPENGL) == 0 { bail!("there is no OpenGL"); }
            // A window that OpenGL draws on, eight bits for each colour, and as many to leave the corners out. EGL lists deeper ones first.
            let mut all = [ptr::null_mut(); 64]; let mut n = 0; let want = [0x3033, 4, 0x3040, 8, RED, 8, 0x3023, 8, 0x3022, 8, 0x3038];
            if (e.eglChooseConfig)(d, want.as_ptr(), all.as_mut_ptr(), 64, &mut n) == 0 || n < 1 { bail!("no fitting EGL setup"); }
            let is = |c, k| { let mut v = -1; (e.eglGetConfigAttrib)(d, c, k, &mut v); v }; let all = &all[..n as usize]; let c = all.iter().copied().find(|c| is(*c, RED) == 8 && is(*c, ALPHA) == 8).unwrap_or(all[0]);
            let ctx = (e.eglCreateContext)(d, c, ptr::null_mut(), [0x3098, 3, 0x30FB, 2, 0x30FD, 1, 0x3038].as_ptr()); if ctx.is_null() { bail!("OpenGL is too old"); }
            let s = (e.eglCreateWindowSurface)(d, c, native, ptr::null()); if s.is_null() || (e.eglMakeCurrent)(d, s, s, ctx) == 0 { bail!("the video's surface cannot be drawn on"); }
            // mpv decides when a picture is due. Waiting for the screen as well would stop it while the window is hidden.
            (e.eglSwapInterval)(d, 0); Ok(Gl { e, d, s, c: ctx, alpha: is(c, ALPHA) > 0 })
        }
    }
    fn swap(&self) { unsafe { (self.e.eglSwapBuffers)(self.d, self.s); } }
    fn end(self) { unsafe { (self.e.eglMakeCurrent)(self.d, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()); (self.e.eglDestroySurface)(self.d, self.s); (self.e.eglDestroyContext)(self.d, self.c); } }
}
