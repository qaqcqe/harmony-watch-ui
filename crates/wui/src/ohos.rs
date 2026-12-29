//! The HarmonyOS host: a NAPI module whose ArkUI `XComponent` (`libraryname`) gets a wgpu surface, touch, frames on
//! vsync only while something changes, and a channel of events back to ArkTS.
//!
//! An app crate builds a `cdylib` and declares its module with [`crate::ohos_module!`]. ArkTS then sees:
//! `setModel(json)`, `setImage(id, width, height, rgba: ArrayBuffer)`, `crown(degrees)`, `back(): boolean`,
//! `onEvent(cb)`, `stats(): string`.

#![allow(non_camel_case_types, clippy::missing_safety_doc)]

use std::cell::RefCell;
use std::ffi::{c_char, c_void};
use std::ptr::{null_mut, NonNull};
use std::time::Instant;

use crate::input::Input;
use crate::render::Renderer;
use crate::round::Screen;
use crate::text::Fonts;
use crate::theme::Theme;
use crate::ui::Ui;

/// What an app gives the host.
pub trait App {
    /// New data from ArkTS.
    fn set_model(&mut self, json: &str);
    /// Draw one frame.
    fn frame(&mut self, ui: &mut Ui);
    /// The system's back gesture; `true` when the app handled it itself.
    fn back(&mut self) -> bool {
        false
    }
    fn theme(&self) -> Theme {
        Theme::dark()
    }
    /// Scroll areas to put back at their top after the last `set_model` (a new screen opened). Open rows close too.
    fn take_scroll_resets(&mut self) -> Vec<u64> {
        Vec::new()
    }
    /// The system's letter size setting (ArkUI `fp` per `vp`).
    fn font_scale(&self) -> f32 {
        1.0
    }
}

// ---------- NAPI and XComponent ----------
pub type napi_env = *mut c_void;
pub type napi_value = *mut c_void;
type napi_callback_info = *mut c_void;
type napi_callback = unsafe extern "C" fn(napi_env, napi_callback_info) -> napi_value;

#[repr(C)]
pub struct napi_module {
    pub nm_version: i32,
    pub nm_flags: u32,
    pub nm_filename: *const c_char,
    pub nm_register_func: unsafe extern "C" fn(napi_env, napi_value) -> napi_value,
    pub nm_modname: *const c_char,
    pub nm_priv: *mut c_void,
    pub reserved: [*mut c_void; 4],
}
unsafe impl Sync for napi_module {}

#[link(name = "ace_napi.z")]
unsafe extern "C" {
    pub fn napi_module_register(m: *const napi_module);
    fn napi_create_string_utf8(env: napi_env, s: *const c_char, len: usize, out: *mut napi_value) -> i32;
    fn napi_create_function(env: napi_env, name: *const c_char, len: usize, cb: napi_callback, data: *mut c_void, out: *mut napi_value) -> i32;
    fn napi_set_named_property(env: napi_env, obj: napi_value, name: *const c_char, v: napi_value) -> i32;
    fn napi_get_named_property(env: napi_env, obj: napi_value, name: *const c_char, out: *mut napi_value) -> i32;
    fn napi_unwrap(env: napi_env, obj: napi_value, out: *mut *mut c_void) -> i32;
    fn napi_get_cb_info(env: napi_env, info: napi_callback_info, argc: *mut usize, argv: *mut napi_value, this: *mut napi_value, data: *mut *mut c_void) -> i32;
    fn napi_create_reference(env: napi_env, v: napi_value, count: u32, out: *mut *mut c_void) -> i32;
    fn napi_delete_reference(env: napi_env, r: *mut c_void) -> i32;
    fn napi_get_reference_value(env: napi_env, r: *mut c_void, out: *mut napi_value) -> i32;
    fn napi_call_function(env: napi_env, recv: napi_value, f: napi_value, argc: usize, argv: *const napi_value, out: *mut napi_value) -> i32;
    fn napi_get_undefined(env: napi_env, out: *mut napi_value) -> i32;
    fn napi_get_boolean(env: napi_env, v: bool, out: *mut napi_value) -> i32;
    fn napi_get_value_double(env: napi_env, v: napi_value, out: *mut f64) -> i32;
    fn napi_get_value_string_utf8(env: napi_env, v: napi_value, buf: *mut c_char, size: usize, out: *mut usize) -> i32;
    fn napi_get_arraybuffer_info(env: napi_env, v: napi_value, data: *mut *mut c_void, len: *mut usize) -> i32;
    fn napi_open_handle_scope(env: napi_env, out: *mut *mut c_void) -> i32;
    fn napi_close_handle_scope(env: napi_env, s: *mut c_void) -> i32;
}

type OH_NativeXComponent = c_void;
#[repr(C)]
struct XCallback {
    on_surface_created: unsafe extern "C" fn(*mut OH_NativeXComponent, *mut c_void),
    on_surface_changed: unsafe extern "C" fn(*mut OH_NativeXComponent, *mut c_void),
    on_surface_destroyed: unsafe extern "C" fn(*mut OH_NativeXComponent, *mut c_void),
    dispatch_touch_event: unsafe extern "C" fn(*mut OH_NativeXComponent, *mut c_void),
}
static mut CALLBACK: XCallback = XCallback {
    on_surface_created: surface_created,
    on_surface_changed: surface_changed,
    on_surface_destroyed: surface_destroyed,
    dispatch_touch_event: touch,
};

#[link(name = "ace_ndk.z")]
unsafe extern "C" {
    fn OH_NativeXComponent_RegisterCallback(c: *mut OH_NativeXComponent, cb: *mut XCallback) -> i32;
    fn OH_NativeXComponent_GetTouchEvent(c: *mut OH_NativeXComponent, w: *const c_void, ev: *mut c_void) -> i32;
    fn OH_NativeXComponent_GetXComponentSize(c: *mut OH_NativeXComponent, w: *const c_void, width: *mut u64, height: *mut u64) -> i32;
    fn OH_NativeXComponent_RegisterOnFrameCallback(c: *mut OH_NativeXComponent, cb: unsafe extern "C" fn(*mut OH_NativeXComponent, u64, u64)) -> i32;
    fn OH_NativeXComponent_UnregisterOnFrameCallback(c: *mut OH_NativeXComponent) -> i32;
}

// ---------- the host ----------
struct Gpu {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
}

#[derive(Default)]
struct Stats {
    module_ms: f64,
    gpu_ms: f64,
    first_frame_ms: Option<f64>,
    frames: u64,
    frame_us_total: u128,
    frame_us_max: u128,
    last_frame_us: u128,
}

struct Host {
    app: Box<dyn App>,
    theme: Theme,
    input: Input,
    fonts: Option<Fonts>,
    gpu: Option<Gpu>,
    component: *mut OH_NativeXComponent,
    window: *mut c_void,
    frame_on: bool,
    start: Instant,
    env: napi_env,
    callback: *mut c_void,
    images: Vec<(u32, u32, u32, Vec<u8>)>,
    stats: Stats,
    side_vp: f32,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

fn with_host<R>(f: impl FnOnce(&mut Host) -> R) -> Option<R> {
    HOST.with(|h| h.try_borrow_mut().ok().and_then(|mut h| h.as_mut().map(f)))
}

fn load_fonts() -> Option<Fonts> {
    let text = std::fs::read("/system/fonts/HarmonyOS_Sans.ttf").ok()?;
    let symbols = std::fs::read("/system/fonts/HMSymbolVF.ttf").ok();
    Fonts::from_bytes(text, symbols).ok()
}

impl Host {
    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn request_frame(&mut self) {
        if !self.frame_on && !self.component.is_null() && self.gpu.is_some() {
            unsafe { OH_NativeXComponent_RegisterOnFrameCallback(self.component, on_frame) };
            self.frame_on = true;
        }
    }

    fn stop_frames(&mut self) {
        if self.frame_on && !self.component.is_null() {
            unsafe { OH_NativeXComponent_UnregisterOnFrameCallback(self.component) };
            self.frame_on = false;
        }
    }

    /// Draw a frame; returns the events it produced and whether more frames are wanted.
    fn draw(&mut self) -> (Vec<String>, bool) {
        let t0 = Instant::now();
        let now = self.now();
        self.input.tick(now);
        let (Some(fonts), Some(gpu)) = (self.fonts.as_ref(), self.gpu.as_mut()) else { return (Vec::new(), false) };
        let mut ui = Ui::new(&self.theme, fonts, Screen::round(self.side_vp), &mut self.input, now);
        ui.font_scale = self.app.font_scale();
        self.app.frame(&mut ui);
        let (scene, events, again) = ui.finish();
        let frame = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => {
                gpu.surface.configure(&gpu.device, &gpu.config);
                return (events, true);
            }
        };
        let view = frame.texture.create_view(&Default::default());
        gpu.renderer.draw(&gpu.device, &gpu.queue, &view, (gpu.config.width, gpu.config.height), fonts, &scene);
        gpu.queue.present(frame);
        let us = t0.elapsed().as_micros();
        self.stats.frames += 1;
        self.stats.frame_us_total += us;
        self.stats.frame_us_max = self.stats.frame_us_max.max(us);
        self.stats.last_frame_us = us;
        if self.stats.first_frame_ms.is_none() {
            self.stats.first_frame_ms = Some(self.now() * 1000.0);
            log_line(&format!("UIBENCH first-frame rust {} ms", process_ms().map_or(-1, |m| m as i64)));
        }
        (events, again)
    }
}

#[link(name = "hilog_ndk.z")]
/// Milliseconds since this process started (10 ms steps): `/proc/self/stat` start time against the boot clock.
fn process_ms() -> Option<f64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let after = &stat[stat.rfind(')')? + 2..];
    let start_ticks: f64 = after.split_whitespace().nth(19)?.parse().ok()?;
    // Seconds since boot, as the start time counts them (the app may not read /proc/uptime).
    #[repr(C)]
    struct Timespec {
        sec: i64,
        nsec: i64,
    }
    unsafe extern "C" {
        fn clock_gettime(clock: i32, ts: *mut Timespec) -> i32;
    }
    let mut ts = Timespec { sec: 0, nsec: 0 };
    const CLOCK_BOOTTIME: i32 = 7;
    if unsafe { clock_gettime(CLOCK_BOOTTIME, &mut ts) } != 0 {
        return None;
    }
    let up = ts.sec as f64 + ts.nsec as f64 / 1e9;
    Some((up - start_ticks / 100.0) * 1000.0)
}

unsafe extern "C" {
    fn OH_LOG_Print(kind: i32, level: i32, domain: u32, tag: *const c_char, fmt: *const c_char, ...) -> i32;
}

/// A line in hilog (domain 0x0wui, tag `WUI`), as `%{public}s`.
pub fn log_line(s: &str) {
    let mut c = s.replace('\0', " ").into_bytes();
    c.push(0);
    unsafe { OH_LOG_Print(0, 4, 0x0A11, c"WUI".as_ptr(), c"%{public}s".as_ptr(), c.as_ptr()) };
}

unsafe fn init_gpu(window: *mut c_void, w: u32, h: u32) -> Result<Gpu, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let rwh = raw_window_handle::RawWindowHandle::OhosNdk(raw_window_handle::OhosNdkWindowHandle::new(NonNull::new(window).ok_or("null window")?));
    let surface = unsafe {
        instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(raw_window_handle::RawDisplayHandle::Ohos(raw_window_handle::OhosDisplayHandle::new())),
            raw_window_handle: rwh,
        })
    }
    .map_err(|e| format!("surface: {e}"))?;
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .map_err(|e| format!("adapter: {e}"))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .map_err(|e| format!("device: {e}"))?;
    let caps = surface.get_capabilities(&adapter);
    // Blend in sRGB space, as the system's own UI does: prefer a format without the sRGB suffix.
    let format = caps.formats.iter().copied().find(|f| *f == f.remove_srgb_suffix()).unwrap_or(caps.formats[0]);
    let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) { wgpu::PresentMode::Mailbox } else { wgpu::PresentMode::Fifo };
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: w,
        height: h,
        present_mode,
        desired_maximum_frame_latency: 1,
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
        color_space: Default::default(),
    };
    surface.configure(&device, &config);
    let scale = w as f32 / 233.0;
    let renderer = Renderer::new(&device, format, scale);
    let info = adapter.get_info();
    log_line(&format!("gpu {:?} {} {:?} {:?}", info.backend, info.name, format, present_mode));
    Ok(Gpu { surface, device, queue, config, renderer })
}

/// Call the ArkTS event handler for each action, outside any borrow of the host.
unsafe fn deliver(events: Vec<String>) {
    if events.is_empty() {
        return;
    }
    let Some((env, cb)) = with_host(|h| (h.env, h.callback)) else { return };
    if env.is_null() || cb.is_null() {
        return;
    }
    unsafe {
        let mut scope = null_mut();
        napi_open_handle_scope(env, &mut scope);
        let (mut f, mut undef) = (null_mut(), null_mut());
        napi_get_reference_value(env, cb, &mut f);
        napi_get_undefined(env, &mut undef);
        for e in events {
            let mut arg = null_mut();
            let mut out = null_mut();
            napi_create_string_utf8(env, e.as_ptr().cast(), e.len(), &mut arg);
            napi_call_function(env, undef, f, 1, &arg, &mut out);
        }
        napi_close_handle_scope(env, scope);
    }
}

unsafe extern "C" fn on_frame(_: *mut OH_NativeXComponent, _: u64, _: u64) {
    let events = with_host(|h| {
        let (events, again) = h.draw();
        if !again && !h.input.needs_frame() {
            h.stop_frames();
        }
        events
    });
    if let Some(e) = events {
        unsafe { deliver(e) };
    }
}

unsafe extern "C" fn surface_created(c: *mut OH_NativeXComponent, window: *mut c_void) {
    let (mut w, mut h) = (0u64, 0u64);
    unsafe { OH_NativeXComponent_GetXComponentSize(c, window, &mut w, &mut h) };
    with_host(|host| {
        host.component = c;
        host.window = window;
        if host.fonts.is_none() {
            host.fonts = load_fonts();
            if host.fonts.is_none() {
                log_line("fonts: /system/fonts not readable");
            }
        }
        let t = Instant::now();
        match unsafe { init_gpu(window, w as u32, h as u32) } {
            Ok(mut g) => {
                for (id, iw, ih, px) in host.images.drain(..) {
                    g.renderer.set_image(&g.device, &g.queue, id, iw, ih, &px);
                }
                host.side_vp = w as f32 / g.renderer.scale;
                host.gpu = Some(g);
            }
            Err(e) => log_line(&format!("gpu failed: {e}")),
        }
        host.stats.gpu_ms = t.elapsed().as_secs_f64() * 1000.0;
        host.request_frame();
    });
}

unsafe extern "C" fn surface_changed(c: *mut OH_NativeXComponent, window: *mut c_void) {
    let (mut w, mut h) = (0u64, 0u64);
    unsafe { OH_NativeXComponent_GetXComponentSize(c, window, &mut w, &mut h) };
    with_host(|host| {
        if let Some(g) = host.gpu.as_mut() {
            g.config.width = w as u32;
            g.config.height = h as u32;
            g.surface.configure(&g.device, &g.config);
        }
        host.request_frame();
    });
}

unsafe extern "C" fn surface_destroyed(_: *mut OH_NativeXComponent, _: *mut c_void) {
    with_host(|host| {
        host.stop_frames();
        host.gpu = None;
        host.component = null_mut();
    });
}

unsafe extern "C" fn touch(c: *mut OH_NativeXComponent, window: *mut c_void) {
    // OH_NativeXComponent_TouchEvent begins: id i32, screenX, screenY, x, y f32, type i32 (0 down, 1 up, 2 move,
    // 3 cancel).
    let mut ev = [0u64; 1024];
    if unsafe { OH_NativeXComponent_GetTouchEvent(c, window, ev.as_mut_ptr().cast()) } != 0 {
        return;
    }
    let b = ev.as_ptr().cast::<u8>();
    let (x, y, kind) = unsafe { (*b.add(12).cast::<f32>(), *b.add(16).cast::<f32>(), *b.add(20).cast::<i32>()) };
    with_host(|h| {
        let s = h.gpu.as_ref().map_or(2.0, |g| g.renderer.scale);
        let (x, y, t) = (x / s, y / s, h.now());
        match kind {
            0 => h.input.down(x, y, t),
            1 | 3 => h.input.up(x, y, t),
            2 => h.input.moved(x, y, t),
            _ => {}
        }
        h.request_frame();
    });
}

// ---------- exports ----------
unsafe fn args<const N: usize>(env: napi_env, info: napi_callback_info) -> [napi_value; N] {
    let mut argc = N;
    let mut argv = [null_mut(); N];
    unsafe { napi_get_cb_info(env, info, &mut argc, argv.as_mut_ptr(), null_mut(), null_mut()) };
    argv
}

unsafe fn string(env: napi_env, v: napi_value) -> String {
    let mut len = 0usize;
    unsafe { napi_get_value_string_utf8(env, v, null_mut(), 0, &mut len) };
    let mut buf = vec![0u8; len + 1];
    unsafe { napi_get_value_string_utf8(env, v, buf.as_mut_ptr().cast(), len + 1, &mut len) };
    buf.truncate(len);
    String::from_utf8(buf).unwrap_or_default()
}

unsafe fn number(env: napi_env, v: napi_value) -> f64 {
    let mut out = 0.0;
    unsafe { napi_get_value_double(env, v, &mut out) };
    out
}

unsafe fn undefined(env: napi_env) -> napi_value {
    let mut u = null_mut();
    unsafe { napi_get_undefined(env, &mut u) };
    u
}

unsafe extern "C" fn js_set_model(env: napi_env, info: napi_callback_info) -> napi_value {
    let [v] = unsafe { args::<1>(env, info) };
    let json = unsafe { string(env, v) };
    with_host(|h| {
        h.app.set_model(&json);
        let resets = h.app.take_scroll_resets();
        if !resets.is_empty() {
            for id in resets {
                h.input.reset_scroll(id, 0.0);
            }
            h.input.close_swipes();
        }
        h.request_frame();
    });
    unsafe { undefined(env) }
}

unsafe extern "C" fn js_set_image(env: napi_env, info: napi_callback_info) -> napi_value {
    let [id, w, hgt, buf] = unsafe { args::<4>(env, info) };
    let (id, w, hgt) = unsafe { (number(env, id) as u32, number(env, w) as u32, number(env, hgt) as u32) };
    let mut data = null_mut();
    let mut len = 0usize;
    unsafe { napi_get_arraybuffer_info(env, buf, &mut data, &mut len) };
    if !data.is_null() && len >= (w * hgt * 4) as usize {
        let px = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len) }.to_vec();
        with_host(|h| {
            match h.gpu.as_mut() {
                Some(g) => g.renderer.set_image(&g.device, &g.queue, id, w, hgt, &px),
                None => h.images.push((id, w, hgt, px)),
            }
            h.request_frame();
        });
    }
    unsafe { undefined(env) }
}

unsafe extern "C" fn js_crown(env: napi_env, info: napi_callback_info) -> napi_value {
    let [d] = unsafe { args::<1>(env, info) };
    let d = unsafe { number(env, d) } as f32;
    with_host(|h| {
        let t = h.now();
        h.input.crown(d, t);
        h.request_frame();
    });
    unsafe { undefined(env) }
}

unsafe extern "C" fn js_back(env: napi_env, _: napi_callback_info) -> napi_value {
    let handled = with_host(|h| {
        let r = h.app.back();
        if r {
            h.request_frame();
        }
        r
    })
    .unwrap_or(false);
    let mut b = null_mut();
    unsafe { napi_get_boolean(env, handled, &mut b) };
    b
}

unsafe extern "C" fn js_on_event(env: napi_env, info: napi_callback_info) -> napi_value {
    let [f] = unsafe { args::<1>(env, info) };
    with_host(|h| {
        if !h.callback.is_null() {
            unsafe { napi_delete_reference(env, h.callback) };
        }
        let mut r = null_mut();
        unsafe { napi_create_reference(env, f, 1, &mut r) };
        h.callback = r;
        h.env = env;
    });
    unsafe { undefined(env) }
}

unsafe extern "C" fn js_stats(env: napi_env, _: napi_callback_info) -> napi_value {
    let s = with_host(|h| {
        let st = &h.stats;
        let avg = if st.frames > 0 { st.frame_us_total as f64 / st.frames as f64 / 1000.0 } else { 0.0 };
        format!(
            "{{\"moduleMs\":{:.1},\"gpuMs\":{:.1},\"firstFrameMs\":{:.1},\"frames\":{},\"frameAvgMs\":{:.2},\"frameMaxMs\":{:.2},\"lastFrameMs\":{:.2}}}",
            st.module_ms,
            st.gpu_ms,
            st.first_frame_ms.unwrap_or(-1.0),
            st.frames,
            avg,
            st.frame_us_max as f64 / 1000.0,
            st.last_frame_us as f64 / 1000.0
        )
    })
    .unwrap_or_default();
    let mut out = null_mut();
    unsafe { napi_create_string_utf8(env, s.as_ptr().cast(), s.len(), &mut out) };
    out
}

/// Module init: make the host with `make_app`, export the functions, and hook the XComponent if this load came
/// from one.
pub unsafe fn init(env: napi_env, exports: napi_value, make_app: fn() -> Box<dyn App>) -> napi_value {
    let created = HOST.with(|h| {
        let mut h = h.borrow_mut();
        if h.is_none() {
            let start = Instant::now();
            let app = make_app();
            let theme = app.theme();
            *h = Some(Host {
                app,
                theme,
                input: Input::default(),
                fonts: None,
                gpu: None,
                component: null_mut(),
                window: null_mut(),
                frame_on: false,
                start,
                env,
                callback: null_mut(),
                images: Vec::new(),
                stats: Stats::default(),
                side_vp: 233.0,
            });
            true
        } else {
            false
        }
    });
    let _ = created;
    let funcs: [(&std::ffi::CStr, napi_callback); 6] = [
        (c"setModel", js_set_model),
        (c"setImage", js_set_image),
        (c"crown", js_crown),
        (c"back", js_back),
        (c"onEvent", js_on_event),
        (c"stats", js_stats),
    ];
    unsafe {
        for (name, f) in funcs {
            let mut v = null_mut();
            napi_create_function(env, name.as_ptr(), name.count_bytes(), f, null_mut(), &mut v);
            napi_set_named_property(env, exports, name.as_ptr(), v);
        }
        let mut obj = null_mut();
        if napi_get_named_property(env, exports, c"__NATIVE_XCOMPONENT_OBJ__".as_ptr(), &mut obj) == 0 && !obj.is_null() {
            let mut comp: *mut c_void = null_mut();
            if napi_unwrap(env, obj, &mut comp) == 0 && !comp.is_null() {
                OH_NativeXComponent_RegisterCallback(comp, std::ptr::addr_of_mut!(CALLBACK));
            }
        }
    }
    exports
}

/// Declare the NAPI module `name` (the `.so` is `lib<name>.so`) whose app is made by `make_app`.
#[macro_export]
macro_rules! ohos_module {
    ($name:literal, $make_app:expr) => {
        unsafe extern "C" fn __wui_init(env: $crate::ohos::napi_env, exports: $crate::ohos::napi_value) -> $crate::ohos::napi_value {
            unsafe { $crate::ohos::init(env, exports, $make_app) }
        }
        static __WUI_MODULE: $crate::ohos::napi_module = $crate::ohos::napi_module {
            nm_version: 1,
            nm_flags: 0,
            nm_filename: ::std::ptr::null(),
            nm_register_func: __wui_init,
            nm_modname: $name.as_ptr(),
            nm_priv: ::std::ptr::null_mut(),
            reserved: [::std::ptr::null_mut(); 4],
        };
        #[used]
        #[unsafe(link_section = ".init_array")]
        static __WUI_REGISTER: unsafe extern "C" fn() = __wui_register;
        unsafe extern "C" fn __wui_register() {
            unsafe { $crate::ohos::napi_module_register(&__WUI_MODULE) };
        }
    };
}
