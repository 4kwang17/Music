//! The song's video drawn by libmpv straight into the window's GL context
//! (mpv's render API), following the song: small drift by speed, big by seeking.

use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use eframe::glow::{self, HasContext};

#[repr(C)]
struct MpvHandle {
    _private: [u8; 0],
}
#[repr(C)]
struct RenderContext {
    _private: [u8; 0],
}
#[repr(C)]
struct RenderParam {
    kind: c_int,
    data: *mut c_void,
}
#[repr(C)]
struct OpenGlInitParams {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    ctx: *mut c_void,
}
#[repr(C)]
struct OpenGlFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}
#[repr(C)]
struct Event {
    event_id: c_int,
}

const PARAM_API_TYPE: c_int = 1;
const PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const PARAM_OPENGL_FBO: c_int = 3;
const PARAM_FLIP_Y: c_int = 4;
const PARAM_WL_DISPLAY: c_int = 9;
const PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;
const UPDATE_FRAME: u64 = 1;
const FORMAT_STRING: c_int = 1;
const FORMAT_DOUBLE: c_int = 5;

#[link(name = "mpv")]
unsafe extern "C" {
    fn mpv_create() -> *mut MpvHandle;
    fn mpv_initialize(h: *mut MpvHandle) -> c_int;
    fn mpv_set_option_string(h: *mut MpvHandle, name: *const c_char, value: *const c_char) -> c_int;
    fn mpv_set_property_string(h: *mut MpvHandle, name: *const c_char, value: *const c_char) -> c_int;
    fn mpv_get_property(h: *mut MpvHandle, name: *const c_char, format: c_int, data: *mut c_void) -> c_int;
    fn mpv_command(h: *mut MpvHandle, args: *mut *const c_char) -> c_int;
    fn mpv_wait_event(h: *mut MpvHandle, timeout: c_double) -> *mut Event;
    fn mpv_free(data: *mut c_void);
    fn mpv_render_context_create(res: *mut *mut RenderContext, h: *mut MpvHandle, params: *mut RenderParam) -> c_int;
    fn mpv_render_context_set_update_callback(ctx: *mut RenderContext, cb: unsafe extern "C" fn(*mut c_void), data: *mut c_void);
    fn mpv_render_context_update(ctx: *mut RenderContext) -> u64;
    fn mpv_render_context_render(ctx: *mut RenderContext, params: *mut RenderParam) -> c_int;
    fn mpv_render_context_report_swap(ctx: *mut RenderContext);
    fn mpv_render_context_free(ctx: *mut RenderContext);
    fn mpv_terminate_destroy(h: *mut MpvHandle);
}

type ProcAddress = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

unsafe extern "C" fn get_proc_address(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    let lookup = unsafe { &*(ctx as *const ProcAddress) };
    lookup(unsafe { CStr::from_ptr(name) }) as *mut c_void
}

struct Wake {
    flag: AtomicBool,
    repaint: Box<dyn Fn() + Send + Sync>,
}

unsafe extern "C" fn on_update(data: *mut c_void) {
    let wake = unsafe { &*(data as *const Wake) };
    wake.flag.store(true, Ordering::Release);
    (wake.repaint)();
}

pub struct Player {
    mpv: *mut MpvHandle,
    render: *mut RenderContext,
    wake: &'static Wake,
    _lookup: Box<ProcAddress>,
    target: Option<(glow::Framebuffer, glow::Texture, i32, i32)>,
    aspect: f32,
    paused: Option<bool>,
    last_check: Instant,
    pub hwdec: String,
    /// Time inside mpv's draw call, and video frames drawn, since the last `take_timing`.
    render_time: Duration,
    renders: u32,
    new_frames: u32,
}

// The handles are only used from the GL thread (render) and the UI thread
// (follow), never at once: the Mutex around the Player sees to that.
unsafe impl Send for Player {}

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

impl Player {
    pub fn new(file: &Path, fast: bool, proc_address: ProcAddress, wl_display: Option<*mut c_void>, repaint: impl Fn() + Send + Sync + 'static) -> Option<Player> {
        unsafe {
            let mpv = mpv_create();
            if mpv.is_null() {
                return None;
            }
            for (k, v) in [("vo", "libmpv"), ("hwdec", "auto"), ("audio", "no"), ("keep-open", "yes"), ("pause", "yes"), ("terminal", "no")] {
                mpv_set_option_string(mpv, c(k).as_ptr(), c(v).as_ptr());
            }
            if fast {
                // Cheaper scaling and no dithering: less GPU per frame.
                mpv_set_option_string(mpv, c("profile").as_ptr(), c("fast").as_ptr());
            }
            if mpv_initialize(mpv) < 0 {
                return None;
            }
            let lookup: Box<ProcAddress> = Box::new(proc_address);
            let mut init = OpenGlInitParams { get_proc_address, ctx: &*lookup as *const ProcAddress as *mut c_void };
            let api = c("opengl");
            let mut params = [
                RenderParam { kind: PARAM_API_TYPE, data: api.as_ptr() as *mut c_void },
                RenderParam { kind: PARAM_OPENGL_INIT_PARAMS, data: &mut init as *mut _ as *mut c_void },
                // With the display, VA-API decodes into GPU memory the window draws from (no copy).
                RenderParam { kind: if wl_display.is_some() { PARAM_WL_DISPLAY } else { 0 }, data: wl_display.unwrap_or(std::ptr::null_mut()) },
                RenderParam { kind: 0, data: std::ptr::null_mut() },
            ];
            let mut render = std::ptr::null_mut();
            if mpv_render_context_create(&mut render, mpv, params.as_mut_ptr()) < 0 {
                eprintln!("mpv: no render context");
                return None;
            }
            // Leaked: mpv may call back until it is fully gone.
            let wake: &'static Wake = Box::leak(Box::new(Wake { flag: AtomicBool::new(true), repaint: Box::new(repaint) }));
            mpv_render_context_set_update_callback(render, on_update, wake as *const Wake as *mut c_void);
            let path = c(&file.to_string_lossy());
            let load = c("loadfile");
            let mut args = [load.as_ptr(), path.as_ptr(), std::ptr::null()];
            mpv_command(mpv, args.as_mut_ptr());
            Some(Player {
                mpv,
                render,
                wake,
                _lookup: lookup,
                target: None,
                aspect: 16.0 / 9.0,
                paused: None,
                last_check: Instant::now(),
                hwdec: String::new(),
                render_time: Duration::ZERO,
                renders: 0,
                new_frames: 0,
            })
        }
    }

    pub fn aspect(&self) -> f32 {
        self.aspect
    }

    fn number(&self, name: &str) -> Option<f64> {
        let mut value: c_double = 0.0;
        let ok = unsafe { mpv_get_property(self.mpv, c(name).as_ptr(), FORMAT_DOUBLE, &mut value as *mut _ as *mut c_void) };
        (ok >= 0).then_some(value)
    }

    fn text(&self, name: &str) -> Option<String> {
        let mut value: *mut c_char = std::ptr::null_mut();
        let ok = unsafe { mpv_get_property(self.mpv, c(name).as_ptr(), FORMAT_STRING, &mut value as *mut _ as *mut c_void) };
        if ok < 0 || value.is_null() {
            return None;
        }
        let text = unsafe { CStr::from_ptr(value) }.to_string_lossy().into_owned();
        unsafe { mpv_free(value as *mut c_void) };
        Some(text)
    }

    fn set(&self, name: &str, value: &str) {
        unsafe { mpv_set_property_string(self.mpv, c(name).as_ptr(), c(value).as_ptr()) };
    }

    /// Keep the video with the song at `position_s`.
    pub fn follow(&mut self, position_s: f64, playing: bool) {
        unsafe {
            loop {
                let event = mpv_wait_event(self.mpv, 0.0);
                if event.is_null() || (*event).event_id == 0 {
                    break;
                }
            }
        }
        if self.paused != Some(!playing) {
            self.set("pause", if playing { "no" } else { "yes" });
            self.paused = Some(!playing);
        }
        if self.last_check.elapsed() < Duration::from_millis(250) {
            return;
        }
        self.last_check = Instant::now();
        if let Some(aspect) = self.number("video-params/aspect") {
            self.aspect = aspect as f32;
        }
        if let Some(hwdec) = self.text("hwdec-current") {
            self.hwdec = hwdec;
        }
        let Some(at) = self.number("time-pos") else { return };
        let drift = position_s - at;
        if drift.abs() > 1.0 {
            self.set("speed", "1");
            let to = c(&format!("{:.3}", position_s + 0.3));
            let (seek, how) = (c("seek"), c("absolute+exact"));
            let mut args = [seek.as_ptr(), to.as_ptr(), how.as_ptr(), std::ptr::null()];
            unsafe { mpv_command(self.mpv, args.as_mut_ptr()) };
        } else {
            self.set("speed", &format!("{:.3}", 1.0 + (drift * 0.5).clamp(-0.1, 0.1)));
        }
    }

    /// Draw the newest frame into a `w`×`h` texture, if there's a new one, and return it.
    pub fn render(&mut self, gl: &glow::Context, w: i32, h: i32) -> Option<glow::Texture> {
        let (w, h) = (w.max(1), h.max(1));
        let resized = !matches!(self.target, Some((_, _, tw, th)) if (tw, th) == (w, h));
        if resized {
            unsafe {
                if let Some((fbo, tex, _, _)) = self.target.take() {
                    gl.delete_framebuffer(fbo);
                    gl.delete_texture(tex);
                }
                let tex = gl.create_texture().ok()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                let fbo = gl.create_framebuffer().ok()?;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
                self.target = Some((fbo, tex, w, h));
            }
        }
        let (fbo, tex, _, _) = self.target?;
        let woke = self.wake.flag.swap(false, Ordering::AcqRel);
        if woke || resized {
            let flags = unsafe { mpv_render_context_update(self.render) };
            if flags & UPDATE_FRAME != 0 || resized {
                let mut target = OpenGlFbo { fbo: fbo.0.get() as c_int, w, h, internal_format: 0 };
                let mut flip: c_int = 0;
                // Don't wait for the frame's due time: that would hold the window to the video's rate.
                let mut block: c_int = 0;
                let mut params = [
                    RenderParam { kind: PARAM_OPENGL_FBO, data: &mut target as *mut _ as *mut c_void },
                    RenderParam { kind: PARAM_FLIP_Y, data: &mut flip as *mut _ as *mut c_void },
                    RenderParam { kind: PARAM_BLOCK_FOR_TARGET_TIME, data: &mut block as *mut _ as *mut c_void },
                    RenderParam { kind: 0, data: std::ptr::null_mut() },
                ];
                let started = Instant::now();
                unsafe { mpv_render_context_render(self.render, params.as_mut_ptr()) };
                self.render_time += started.elapsed();
                self.renders += 1;
                if flags & UPDATE_FRAME != 0 {
                    self.new_frames += 1;
                }
            }
        }
        Some(tex)
    }

    /// Tell mpv the frame went to the screen (for its timing).
    pub fn swapped(&self) {
        unsafe { mpv_render_context_report_swap(self.render) };
    }

    /// (average ms in mpv's draw call, video frames drawn) since the last call.
    pub fn take_timing(&mut self) -> (f32, u32) {
        let avg = if self.renders > 0 { self.render_time.as_secs_f32() * 1000.0 / self.renders as f32 } else { 0.0 };
        let frames = self.new_frames;
        (self.render_time, self.renders, self.new_frames) = (Duration::ZERO, 0, 0);
        (avg, frames)
    }

    /// Close mpv; the GL context must be current.
    pub fn close(&mut self) {
        if self.render.is_null() {
            return;
        }
        unsafe {
            mpv_render_context_free(self.render);
            mpv_terminate_destroy(self.mpv);
        }
        self.render = std::ptr::null_mut();
    }
}
