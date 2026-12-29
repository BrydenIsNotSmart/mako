//! The window's own frame on Linux. The page draws the title bar, so the system draws none. GTK still gives the window its shadow
//! and the edges to resize it by, and here the corners of what it shows are cut round.
use std::{cell::RefCell, ffi::{CStr, c_char, c_int, c_uint, c_void}, ptr};

use gtk::{cairo, gdk, glib, prelude::*};

/// How round a corner is, in the window's units.
const ROUND: i32 = 12;
/// The shadow belongs to GTK's `decoration`. The second one is for the bits next to a round corner, which the page was drawn over.
const STYLE: &[u8] = b"
window.mako decoration, mako-edge { background: none; border: none; border-radius: 12px; box-shadow: 0 0 0 1px rgba(255,255,255,.1), 0 3px 10px rgba(0,0,0,.34), 0 10px 30px rgba(0,0,0,.36); }
window.mako decoration { margin: 10px; } window.mako:backdrop decoration, mako-edge:backdrop { box-shadow: 0 0 0 1px rgba(255,255,255,.07), 0 3px 10px rgba(0,0,0,.24), 0 10px 30px rgba(0,0,0,.1); }
window.mako.tiled decoration, window.mako.tiled-top decoration, window.mako.tiled-right decoration, window.mako.tiled-bottom decoration, window.mako.tiled-left decoration { border-radius: 0; box-shadow: 0 0 0 1px rgba(255,255,255,.1), 0 0 0 10px transparent; }
window.mako.maximized decoration, window.mako.fullscreen decoration { border-radius: 0; box-shadow: none; margin: 0; }";

thread_local! { static EDGE: RefCell<Option<gtk::StyleContext>> = const { RefCell::new(None) }; static PRESS: RefCell<Option<gdk::Event>> = const { RefCell::new(None) }; }

/// Keeps the size from one time to the next in `file`. Tauri's own way counts the shadow, so the window would grow every time.
pub fn keep(w: &gtk::ApplicationWindow, file: std::path::PathBuf) {
    if let Some((w0, h0)) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<(i32, i32)>(&t).ok()) { w.resize(w0.max(420), h0.max(420)); }
    let was = std::cell::Cell::new((0, 0)); w.connect_size_allocate(move |w, _| {
        // Only the size it has when it floats. Maximized or at the side of the screen, that is the size to go back to.
        let now = w.size(); if round(w.upcast_ref()) == 0 || was.replace(now) == now { return; }
        // Written once it has stayed the same for a moment.
        let (w, file) = (w.clone(), file.clone()); glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || if w.size() == now && round(w.upcast_ref()) > 0 { let _ = std::fs::write(&file, serde_json::to_string(&now).unwrap_or_default()); });
    });
}
/// Has to come before the window is shown for the first time.
pub fn dress(w: &gtk::ApplicationWindow) {
    let css = gtk::CssProvider::new(); if css.load_from_data(STYLE).is_err() { return; }
    if let Some(s) = GtkWindowExt::screen(w) { gtk::StyleContext::add_provider_for_screen(&s, &css, gtk::STYLE_PROVIDER_PRIORITY_USER); }
    // A title bar of GTK's, even one that is never seen, is what makes the frame GTK's and not the system's.
    let bar = gtk::EventBox::new(); bar.set_no_show_all(true); w.set_titlebar(Some(&bar)); bar.hide(); w.style_context().add_class("mako");
    let path = gtk::WidgetPath::new(); path.append_type(gtk::Widget::static_type()); path.iter_set_object_name(0, Some("mako-edge"));
    let edge = gtk::StyleContext::new(); edge.set_path(&path); edge.add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_USER); EDGE.set(Some(edge));
}
/// How round the corners are now. A window that touches the sides of the screen has square ones.
pub fn round(w: &gtk::Window) -> i32 {
    use gdk::WindowState as S; let square = S::MAXIMIZED | S::FULLSCREEN | S::TILED | S::TOP_TILED | S::RIGHT_TILED | S::BOTTOM_TILED | S::LEFT_TILED;
    if w.style_context().has_class("csd") && w.window().is_some_and(|g| !g.state().intersects(square)) { ROUND } else { 0 }
}
/// The buttons of the window and their order, as everywhere else on this desktop. "icon:minimize,maximize,close" for example.
pub fn buttons() -> Option<String> { gtk::Settings::default()?.gtk_decoration_layout().map(Into::into) }

/// Cuts the corners off every picture of the window, after the page has been drawn.
pub fn cut(page: &webkit2gtk::WebView) {
    let Some(top) = page.toplevel().and_then(|t| t.downcast::<gtk::Window>().ok()) else { return }; let page = page.clone();
    // The menu of the window opens with the press that asked for it, and moving it begins with one.
    page.connect_button_press_event(|_, e| { PRESS.set(Some((**e).clone())); glib::Propagation::Proceed });
    let tool: RefCell<Option<(gdk::GLContext, Option<Cutter>)>> = RefCell::new(None);
    top.connect_local("draw", true, move |a| {
        let (Ok(top), Ok(cr)) = (a[0].get::<gtk::Window>(), a[1].get::<cairo::Context>()) else { return Some(false.to_value()) };
        let r = round(&top); let (Some((x, y)), Some(g)) = (page.translate_coordinates(&top, 0, 0), top.window()) else { return Some(false.to_value()) }; if r == 0 { return Some(false.to_value()); }
        let (w, h, k) = (page.allocated_width(), page.allocated_height(), top.scale_factor());
        // The page is drawn with OpenGL, straight on the window. Without a graphics card it is in GTK's own picture.
        // What was current last may be the video's own context. The window's is the one that was shared with it.
        if let Some(c) = gdk::GLContext::current().map(|c| c.shared_context().unwrap_or(c)).filter(|c| c.window().as_ref() == Some(&g)) {
            c.make_current(); let mut t = tool.borrow_mut(); if t.as_ref().is_none_or(|(of, _)| *of != c) { *t = Some((c, Cutter::new(find))); }
            let full = g.height() * k; let clip: Vec<[c_int; 4]> = cr.copy_clip_rectangle_list().map(|l| l.iter().map(|c| [(c.x() * k as f64).floor() as c_int, full - ((c.y() + c.height()) * k as f64).ceil() as c_int, (c.width() * k as f64).ceil() as c_int, (c.height() * k as f64).ceil() as c_int]).collect()).unwrap_or_default();
            if let Some((_, Some(t))) = &*t { t.cut([x * k, full - (y + h) * k, w * k, h * k], r * k, &clip); }
        }
        let (x, y, w, h, r) = (x as f64, y as f64, w as f64, h as f64, r as f64); use std::f64::consts::{FRAC_PI_2 as Q, PI};
        let _ = cr.save(); cr.new_path(); for (a, b) in [(x, y), (x + w - r, y), (x, y + h - r), (x + w - r, y + h - r)] { cr.rectangle(a, b, r, r); } cr.clip();
        // Otherwise GTK leaves out what is painted where OpenGL was.
        g.mark_paint_from_clip(&cr); cr.set_fill_rule(cairo::FillRule::EvenOdd); cr.rectangle(x, y, w, h);
        cr.new_sub_path(); cr.arc(x + w - r, y + r, r, -Q, 0.); cr.arc(x + w - r, y + h - r, r, 0., Q); cr.arc(x + r, y + h - r, r, Q, PI); cr.arc(x + r, y + r, r, PI, PI + Q); cr.close_path();
        cr.clip(); cr.set_operator(cairo::Operator::Clear); let _ = cr.paint(); cr.set_operator(cairo::Operator::Over);
        EDGE.with_borrow(|e| if let Some(e) = e { e.set_state(top.state_flags() & gtk::StateFlags::BACKDROP); gtk::render_background(e, &cr, x, y, w, h); });
        let _ = cr.restore(); Some(false.to_value())
    });
}
/// Lets the mouse move the window. From here on the desktop has the mouse, so the page would wait for the button to come up, and miss the next press.
pub fn drag(w: &gtk::ApplicationWindow, page: &webkit2gtk::WebView) {
    let Some(mut e) = PRESS.take() else { return }; let Some((x, y)) = e.root_coords() else { return }; w.begin_move_drag(1, x as i32, y as i32, e.time());
    // SAFETY: a copy of a press of a button, which is laid out like its release.
    unsafe { let e: *mut gdk::ffi::GdkEvent = glib::translate::ToGlibPtrMut::to_glib_none_mut(&mut e).0; (*e).type_ = gdk::ffi::GDK_BUTTON_RELEASE; (*e).button.state |= gdk::ffi::GDK_BUTTON1_MASK; }
    page.event(&e);
}
/// The system's menu for a window: keep above others, move to another desktop.
pub fn menu(w: &gtk::ApplicationWindow) { if let (Some(mut e), Some(g)) = (PRESS.take(), w.window()) { g.show_window_menu(&mut e); } }

unsafe extern "C" fn find(name: *const c_char) -> *mut c_void { unsafe { crate::stage::linux::find(ptr::null_mut(), name) } }

macro_rules! gl { ($($name:ident: fn($($a:ty),*) $(-> $r:ty)?;)*) => { #[allow(non_snake_case)] struct Calls { $($name: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
    impl Calls { unsafe fn new(find: unsafe extern "C" fn(*const c_char) -> *mut c_void) -> Option<Calls> { Some(Calls { $($name: { let p = unsafe { find(concat!(stringify!($name), "\0").as_ptr().cast()) }; if p.is_null() { return None; } unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($a),*) $(-> $r)?>(p) } },)* }) } } } }
gl! {
    glGetString: fn(c_uint) -> *const c_char; glGetIntegerv: fn(c_uint, *mut c_int); glIsEnabled: fn(c_uint) -> u8; glEnable: fn(c_uint); glDisable: fn(c_uint);
    glCreateShader: fn(c_uint) -> c_uint; glShaderSource: fn(c_uint, c_int, *const *const c_char, *const c_int); glCompileShader: fn(c_uint); glDeleteShader: fn(c_uint);
    glCreateProgram: fn() -> c_uint; glAttachShader: fn(c_uint, c_uint); glLinkProgram: fn(c_uint); glGetProgramiv: fn(c_uint, c_uint, *mut c_int); glUseProgram: fn(c_uint);
    glGetUniformLocation: fn(c_uint, *const c_char) -> c_int; glUniform4f: fn(c_int, f32, f32, f32, f32); glUniform1f: fn(c_int, f32);
    glGenVertexArrays: fn(c_int, *mut c_uint); glBindVertexArray: fn(c_uint); glBindFramebuffer: fn(c_uint, c_uint); glDrawArrays: fn(c_uint, c_int, c_int); glClearColor: fn(f32, f32, f32, f32); glClear: fn(c_uint);
    glBlendFuncSeparate: fn(c_uint, c_uint, c_uint, c_uint); glBlendEquationSeparate: fn(c_uint, c_uint); glScissor: fn(c_int, c_int, c_int, c_int); glViewport: fn(c_int, c_int, c_int, c_int); glColorMask: fn(u8, u8, u8, u8);
}
const BLEND: c_uint = 0xBE2; const SCISSOR: c_uint = 0xC11; const DEPTH: c_uint = 0xB71; const CULL: c_uint = 0xB44; const STENCIL: c_uint = 0xB90;

/// Takes what is outside of round corners off a picture that OpenGL has just drawn. It belongs to the context that was current when it was made.
pub struct Cutter { gl: Calls, program: c_uint, array: c_uint, at: c_int, round: c_int }
impl Cutter {
    pub fn new(find: unsafe extern "C" fn(*const c_char) -> *mut c_void) -> Option<Cutter> {
        // SAFETY: plain OpenGL in the context that is current.
        unsafe {
            let gl = Calls::new(find)?; let v = (gl.glGetString)(0x1F02); if v.is_null() { return None; }
            let head = if CStr::from_ptr(v).to_bytes().starts_with(b"OpenGL ES") { "#version 300 es\nprecision highp float;\n" } else { "#version 150\n" };
            let shader = |kind, text: &str| { let s = (gl.glCreateShader)(kind); let t = format!("{head}{text}"); let (p, n) = (t.as_ptr().cast::<c_char>(), t.len() as c_int); (gl.glShaderSource)(s, 1, &p, &n); (gl.glCompileShader)(s); s };
            let a = shader(0x8B31, "void main() { gl_Position = vec4(gl_VertexID == 1 ? 3. : -1., gl_VertexID == 2 ? 3. : -1., 0., 1.); }");
            let b = shader(0x8B30, "uniform vec4 at; uniform float round; out vec4 color; void main() { vec2 q = abs(gl_FragCoord.xy - at.xy - at.zw * .5) - at.zw * .5 + round; color = vec4(0., 0., 0., clamp(length(max(q, 0.)) - round + .5, 0., 1.)); }");
            let program = (gl.glCreateProgram)(); (gl.glAttachShader)(program, a); (gl.glAttachShader)(program, b); (gl.glLinkProgram)(program); (gl.glDeleteShader)(a); (gl.glDeleteShader)(b);
            let mut ok = 0; (gl.glGetProgramiv)(program, 0x8B82, &mut ok); if ok == 0 { eprintln!("the corners stay square: OpenGL does not take the program"); return None; }
            let mut array = 0; (gl.glGenVertexArrays)(1, &mut array); let (at, round) = ((gl.glGetUniformLocation)(program, c"at".as_ptr()), (gl.glGetUniformLocation)(program, c"round".as_ptr()));
            Some(Cutter { gl, program, array, at, round })
        }
    }
    /// Nothing of the picture can be seen through, whatever its player left there.
    pub fn solid(&self) { let g = &self.gl; unsafe { (g.glDisable)(SCISSOR); (g.glColorMask)(0, 0, 0, 1); (g.glClearColor)(0., 0., 0., 1.); (g.glClear)(0x4000); (g.glColorMask)(1, 1, 1, 1); (g.glClearColor)(0., 0., 0., 0.); } }
    /// `at` is what gets the corners, as left, bottom, width and height in real pixels. Only what lies in `clip` was drawn anew, and a corner may not be cut twice.
    pub fn cut(&self, at: [c_int; 4], r: c_int, clip: &[[c_int; 4]]) {
        let [x, y, w, h] = at; let bits: Vec<[c_int; 4]> = [(x, y), (x + w - r, y), (x, y + h - r), (x + w - r, y + h - r)].into_iter().flat_map(|(a, b)| clip.iter().filter_map(move |&[l, d, cw, ch]| { let (x0, y0, x1, y1) = (a.max(l), b.max(d), (a + r).min(l + cw), (b + r).min(d + ch)); (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0]) })).collect();
        if bits.is_empty() { return; } let g = &self.gl;
        // SAFETY: the context is current, and all that is changed here is put back.
        unsafe {
            let one = |k| { let mut v = 0; (g.glGetIntegerv)(k, &mut v); v }; let four = |k| { let mut v = [0; 4]; (g.glGetIntegerv)(k, v.as_mut_ptr()); v };
            let on = [BLEND, SCISSOR, DEPTH, CULL, STENCIL].map(|k| (k, (g.glIsEnabled)(k) != 0)); let (program, array, frame) = (one(0x8B8D), one(0x85B5), one(0x8CA6)); let (view, cutout) = (four(0xBA2), four(0xC10));
            let mix = [0x80C9, 0x80C8, 0x80CB, 0x80CA].map(one); let how = [0x8009, 0x883D].map(one);
            (g.glBindFramebuffer)(0x8CA9, 0); (g.glViewport)(0, 0, x + w, y + h); (g.glColorMask)(1, 1, 1, 1); for k in [DEPTH, CULL, STENCIL] { (g.glDisable)(k); } (g.glEnable)(BLEND); (g.glEnable)(SCISSOR);
            (g.glBlendEquationSeparate)(0x8006, 0x8006); (g.glBlendFuncSeparate)(0, 0x303, 0, 0x303); (g.glUseProgram)(self.program); (g.glBindVertexArray)(self.array);
            (g.glUniform4f)(self.at, x as f32, y as f32, w as f32, h as f32); (g.glUniform1f)(self.round, r as f32);
            for [x, y, w, h] in bits { (g.glScissor)(x, y, w, h); (g.glDrawArrays)(4, 0, 3); }
            (g.glBindVertexArray)(array as c_uint); (g.glUseProgram)(program as c_uint); (g.glBlendEquationSeparate)(how[0] as c_uint, how[1] as c_uint); (g.glBlendFuncSeparate)(mix[0] as c_uint, mix[1] as c_uint, mix[2] as c_uint, mix[3] as c_uint);
            (g.glScissor)(cutout[0], cutout[1], cutout[2], cutout[3]); (g.glViewport)(view[0], view[1], view[2], view[3]); (g.glBindFramebuffer)(0x8CA9, frame as c_uint); for (k, was) in on { if was { (g.glEnable)(k) } else { (g.glDisable)(k) } }
        }
    }
}
