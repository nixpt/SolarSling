//! Solar Sling — lean Android NativeActivity host executing pure Crush
//! bytecode (`solar_sling_app.cvm1`) directly on `crush-vm`'s `PortableVm`.
//!
//! Security & footprint:
//! - Ships NO `crush-frontend`, NO `crush-cast`, NO `regex`, NO `noonoo`.
//! - Grants ONLY one VM capability: `sling.frame`.
//! - Zero Android manifest permissions.

mod render;

use crush_vm::host::{HostCap, HostCaps};
use crush_vm::vm::{Quotas, Value};
use crush_vm::{PortableVm, Program};

use render::{Particle, Popup, StarView};

const BYTECODE: &[u8] = include_bytes!("../../solar_sling_app.cvm1");

#[inline]
fn val_i64(v: &Value) -> i64 {
    match v {
        Value::Int(n) => *n,
        Value::Float(f) => *f as i64,
        _ => 0,
    }
}

fn read_ints(v: &Value, out: &mut [i64]) {
    if let Value::Array(arr) = v {
        let borrow = arr.borrow();
        for (dst, src) in out.iter_mut().zip(borrow.iter()) {
            *dst = val_i64(src);
        }
    }
}

fn parse_star(v: &Value) -> StarView {
    let mut a = [0i64; 15];
    read_ints(v, &mut a);
    StarView {
        x: a[1] as i32,
        y: a[2] as i32,
        body_r: a[3] as i32,
        orbit_r: a[4] as i32,
        capture_r: a[5] as i32,
        omega: a[6] as i32,
        dir: a[7] as i32,
        kind: a[8] as i32,
        crumble_ticks: a[9] as i32,
        eclipse_span: a[10] as i32,
        eclipse_off: a[11] as i32,
        shard_x: a[12] as i32,
        shard_y: a[13] as i32,
        sector: a[14] as i32,
    }
}

struct FxState {
    cam_x: f32,
    cam_target_x: f32,
    shake: f32,
    best: i64,
    rng: u32,
    trail: Vec<(f32, f32)>,
    particles: Vec<Particle>,
    popups: Vec<Popup>,
}

impl FxState {
    fn new(best: i64) -> Self {
        Self {
            cam_x: 0.0,
            cam_target_x: 0.0,
            shake: 0.0,
            best,
            rng: 0x9e37_79b9,
            trail: Vec::with_capacity(28),
            particles: Vec::with_capacity(96),
            popups: Vec::with_capacity(12),
        }
    }

    fn rand01(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x as f32) / (u32::MAX as f32)
    }

    fn spawn_burst(&mut self, x: f32, y: f32, color: (u8, u8, u8), count: usize, speed: f32) {
        for i in 0..count {
            let a = (core::f32::consts::TAU * i as f32) / count as f32 + self.rand01() * 0.35;
            let sp = speed * (0.45 + self.rand01() * 0.85);
            if self.particles.len() < 160 {
                let decay = 0.025 + self.rand01() * 0.025;
                let r = 1.8 + self.rand01() * 2.2;
                self.particles.push(Particle {
                    x,
                    y,
                    vx: a.cos() * sp,
                    vy: a.sin() * sp,
                    life: 1.0,
                    decay,
                    r,
                    color,
                });
            }
        }
    }

    fn add_popup(&mut self, x: f32, y: f32, color: (u8, u8, u8), text: &str) {
        if self.popups.len() >= 12 {
            self.popups.remove(0);
        }
        self.popups.push(Popup::new(x, y, color, text));
    }

    fn step_and_build(&mut self, args: &[Value]) -> Option<(render::FrameState, bool)> {
        if args.len() < 6 {
            return None;
        }
        let mut hud = [0i64; 23];
        read_ints(&args[0], &mut hud);
        let stars = [
            parse_star(&args[1]),
            parse_star(&args[2]),
            parse_star(&args[3]),
            parse_star(&args[4]),
            parse_star(&args[5]),
        ];

        let phase = hud[0] as i32;
        let mode = hud[1] as i32;
        let tick = hud[2] as i32;
        let score = hud[3];
        let sector = hud[4] as i32;
        let combo = hud[5] as i32;
        let max_combo = hud[6] as i32;
        let perfects = hud[7] as i32;
        let shards_got = hud[8] as i32;
        let ai_mode = hud[9] != 0;
        let fail_code = hud[10] as i32;
        let px = hud[12] as f32 / 10.0;
        let py = hud[13] as f32 / 10.0;
        let orbit_ticks = hud[16] as i32;
        let aligned = hud[17] != 0;
        let last_event = hud[18] as i32;
        let last_gain = hud[19];
        let shard_taken = hud[20] != 0;
        let avx = hud[21] as f32;
        let avy = hud[22] as f32;

        let mut new_best = false;
        if score > self.best {
            self.best = score;
            new_best = true;
        }

        // Camera target tracks current star smoothly
        self.cam_target_x = (stars[0].x as f32) - 160.0;
        if (self.cam_x - self.cam_target_x).abs() > 450.0 {
            self.cam_x = self.cam_target_x;
            self.trail.clear();
        } else {
            self.cam_x += (self.cam_target_x - self.cam_x) * 0.11;
        }

        if self.shake > 0.0 {
            self.shake *= 0.86;
        }

        match last_event {
            1 => self.spawn_burst(px, py, (244, 241, 234), 8, 1.9),
            2 => {
                let (c, _, _) = render::kind_colors(stars[0].kind);
                self.spawn_burst(px, py, c, 12, 2.2);
                let mut tmp = [0u8; 20];
                let s = fmt_plus(&mut tmp, "+", last_gain);
                self.add_popup(
                    stars[0].x as f32,
                    (stars[0].y - stars[0].orbit_r - 14) as f32,
                    (226, 232, 240),
                    s,
                );
            }
            3 => {
                self.shake = 5.0;
                self.spawn_burst(stars[0].x as f32, stars[0].y as f32, (246, 196, 83), 22, 3.0);
                let mut tmp = [0u8; 20];
                let s = fmt_plus(&mut tmp, "PERF +", last_gain);
                self.add_popup(
                    stars[0].x as f32,
                    (stars[0].y - stars[0].orbit_r - 14) as f32,
                    (246, 196, 83),
                    s,
                );
            }
            4 => {
                self.spawn_burst(px, py, (246, 196, 83), 14, 2.4);
                self.add_popup(px, py - 14.0, (246, 196, 83), "SHARD!");
            }
            5 => {
                self.shake = 9.0;
                self.spawn_burst(px, py, (251, 113, 133), 28, 3.5);
            }
            _ => {}
        }

        let mut i = self.particles.len();
        while i > 0 {
            i -= 1;
            let p = &mut self.particles[i];
            p.x += p.vx;
            p.y += p.vy;
            p.vx *= 0.96;
            p.vy *= 0.96;
            p.life -= p.decay;
            if p.life <= 0.0 {
                self.particles.swap_remove(i);
            }
        }
        let mut j = self.popups.len();
        while j > 0 {
            j -= 1;
            let p = &mut self.popups[j];
            p.y -= 0.7;
            p.life -= 0.022;
            if p.life <= 0.0 {
                self.popups.swap_remove(j);
            }
        }
        if phase != 2 {
            self.trail.push((px, py));
            if self.trail.len() > 26 {
                self.trail.remove(0);
            }
        }

        let st = render::FrameState {
            phase,
            mode,
            tick,
            score,
            best: self.best,
            sector,
            combo,
            max_combo,
            perfects,
            shards_got,
            ai_mode,
            fail_code,
            px,
            py,
            avx,
            avy,
            orbit_ticks,
            aligned,
            shard_taken,
            cam_x: self.cam_x,
            shake: self.shake,
            stars,
        };
        Some((st, new_best))
    }
}

/// Choose a fast internal render resolution preserving the window's aspect ratio.
/// Caps height at 420px so software rendering stays silky 60 FPS on any phone.
pub fn pick_render_size(win_w: i32, win_h: i32) -> (i32, i32) {
    let w = win_w.max(1);
    let h = win_h.max(1);
    if h <= 420 && w <= 960 {
        return (w, h);
    }
    let scale_h = 420.0 / (h as f32);
    let scale_w = 960.0 / (w as f32);
    let s = scale_h.min(scale_w);
    let rw = ((w as f32 * s).round() as i32).max(160);
    let rh = ((h as f32 * s).round() as i32).max(120);
    (rw, rh)
}

/// Safely blit an internal RGBA_8888 scratch buffer into a locked native buffer
/// of format RGBA_8888 (1), RGBX_8888 (2), RGB_565 (4), or BGRA_8888 (5).
/// Returns `false` if the destination format/dimensions are unsupported.
pub fn blit_scaled(
    src: &[u8],
    src_w: i32,
    src_h: i32,
    dst: *mut u8,
    dst_w: i32,
    dst_h: i32,
    dst_stride_px: i32,
    format: i32,
) -> bool {
    if dst.is_null() || src_w <= 0 || src_h <= 0 || dst_w <= 0 || dst_h <= 0 || dst_stride_px < dst_w {
        return false;
    }
    if src.len() < (src_w as usize) * (src_h as usize) * 4 {
        return false;
    }
    let bpp = match format {
        1 | 2 | 5 => 4usize,
        4 => 2usize,
        _ => return false,
    };
    let stride_bytes = (dst_stride_px as usize) * bpp;
    let total_bytes = stride_bytes * (dst_h as usize);
    let dst_slice = unsafe { core::slice::from_raw_parts_mut(dst, total_bytes) };

    // Precompute source X indices once per frame
    let mut x_map = Vec::with_capacity(dst_w as usize);
    for dx in 0..dst_w {
        let sx = ((dx as i64 * src_w as i64) / dst_w as i64) as usize;
        x_map.push(sx.min(src_w as usize - 1) * 4);
    }

    for dy in 0..dst_h {
        let sy = (((dy as i64 * src_h as i64) / dst_h as i64) as usize).min(src_h as usize - 1);
        let src_row = sy * (src_w as usize) * 4;
        let dst_row = (dy as usize) * stride_bytes;

        match format {
            1 | 2 => {
                // RGBA_8888 / RGBX_8888
                for (dx, &sx_off) in x_map.iter().enumerate() {
                    let s = src_row + sx_off;
                    let d = dst_row + dx * 4;
                    dst_slice[d] = src[s];
                    dst_slice[d + 1] = src[s + 1];
                    dst_slice[d + 2] = src[s + 2];
                    dst_slice[d + 3] = 255;
                }
            }
            5 => {
                // BGRA_8888
                for (dx, &sx_off) in x_map.iter().enumerate() {
                    let s = src_row + sx_off;
                    let d = dst_row + dx * 4;
                    dst_slice[d] = src[s + 2];
                    dst_slice[d + 1] = src[s + 1];
                    dst_slice[d + 2] = src[s];
                    dst_slice[d + 3] = 255;
                }
            }
            4 => {
                // RGB_565 (little-endian)
                for (dx, &sx_off) in x_map.iter().enumerate() {
                    let s = src_row + sx_off;
                    let r = (src[s] as u16) >> 3;
                    let g = (src[s + 1] as u16) >> 2;
                    let b = (src[s + 2] as u16) >> 3;
                    let px = (r << 11) | (g << 5) | b;
                    let bytes = px.to_le_bytes();
                    let d = dst_row + dx * 2;
                    dst_slice[d] = bytes[0];
                    dst_slice[d + 1] = bytes[1];
                }
            }
            _ => return false,
        }
    }
    true
}

fn fmt_plus<'a>(buf: &'a mut [u8; 20], prefix: &str, mut v: i64) -> &'a str {
    let pb = prefix.as_bytes();
    let mut n = pb.len().min(20);
    buf[..n].copy_from_slice(&pb[..n]);
    if v == 0 {
        if n < 20 {
            buf[n] = b'0';
            n += 1;
        }
    } else {
        let mut tmp = [0u8; 16];
        let mut k = 0;
        if v < 0 {
            v = -v;
        }
        while v > 0 && k < 16 {
            tmp[k] = b'0' + (v % 10) as u8;
            v /= 10;
            k += 1;
        }
        while k > 0 && n < 20 {
            k -= 1;
            buf[n] = tmp[k];
            n += 1;
        }
    }
    core::str::from_utf8(&buf[..n]).unwrap_or("")
}

pub fn load_program() -> Result<Program, String> {
    Program::from_blob(BYTECODE).map_err(|e| format!("CVM1 load error: {e}"))
}

pub fn make_vm(cap: Box<dyn HostCap>) -> Result<PortableVm, String> {
    let prog = load_program()?;
    let mut vm = PortableVm::new(prog);
    let mut host_caps = HostCaps::new();
    host_caps.register(cap);
    vm.set_host_caps(host_caps);
    vm.set_quotas(Quotas {
        max_steps: usize::MAX,
        // Critical: Quotas::default() is 30_000 ms (30s), which kills a game loop!
        max_wall_time_ms: u64::MAX,
        allowed_caps: Some(vec!["sling.frame".to_string()]),
        ..Quotas::default()
    });
    Ok(vm)
}

#[cfg(target_os = "android")]
mod android {
    use super::*;
    use android_activity::input::{InputEvent, MotionAction};
    use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
    use crush_vm::host::HostCapSpec;
    use std::ffi::CString;
    use std::os::raw::c_char;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    const LOG_INFO: i32 = 4;
    const LOG_ERROR: i32 = 6;
    const WINDOW_FORMAT_RGBA_8888: i32 = 1;

    unsafe extern "C" {
        fn __android_log_write(prio: i32, tag: *const c_char, text: *const c_char) -> i32;
    }

    fn log_msg(prio: i32, msg: &str) {
        if let Ok(c) = CString::new(msg.replace('\0', " ")) {
            unsafe {
                __android_log_write(prio, c"SolarSling".as_ptr(), c.as_ptr());
            }
        }
    }

    fn log_info(msg: &str) {
        log_msg(LOG_INFO, msg);
    }

    fn log_err(msg: &str) {
        log_msg(LOG_ERROR, msg);
    }

    struct AndroidSlingCap {
        app: AndroidApp,
        inner: Mutex<AndroidInner>,
    }

    struct AndroidInner {
        fx: FxState,
        scratch: Vec<u8>,
        win_w: i32,
        win_h: i32,
        has_window: bool,
        paused: bool,
        logged_buf: bool,
        last_frame: Instant,
        best_path: Option<PathBuf>,
    }

    fn load_best(path: &Option<PathBuf>) -> i64 {
        path.as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| s.trim().parse::<i64>().ok())
            .unwrap_or(0)
    }

    fn save_best(path: &Option<PathBuf>, best: i64) {
        if let Some(p) = path {
            let _ = std::fs::write(p, best.to_string());
        }
    }

    fn in_rect(x: f32, y: f32, r: (i32, i32, i32, i32)) -> bool {
        let xi = x as i32;
        let yi = y as i32;
        xi >= r.0 && xi <= r.0 + r.2 && yi >= r.1 && yi <= r.1 + r.3
    }

    impl HostCap for AndroidSlingCap {
        fn spec(&self) -> HostCapSpec {
            HostCapSpec {
                name: "sling.frame".to_string(),
                argc: None,
                returns: true,
            }
        }

        fn call(&self, args: Vec<Value>) -> Result<Option<Value>, String> {
            let mut inner = self.inner.lock().map_err(|_| "lock poisoned".to_string())?;
            let mut action: i64 = 0;

            // Pump lifecycle events; block gently while paused or awaiting window
            loop {
                let sleeping = inner.paused || !inner.has_window;
                let timeout = if sleeping {
                    Some(Duration::from_millis(50))
                } else {
                    Some(Duration::ZERO)
                };
                let mut saw_event = false;
                self.app.poll_events(timeout, |ev| {
                    saw_event = true;
                    match ev {
                        PollEvent::Main(MainEvent::Destroy) => {
                            log_info("MainEvent::Destroy");
                            action |= 8;
                        }
                        PollEvent::Main(MainEvent::Pause) | PollEvent::Main(MainEvent::Stop) => {
                            inner.paused = true;
                        }
                        PollEvent::Main(MainEvent::Resume { .. }) => {
                            inner.paused = false;
                        }
                        PollEvent::Main(MainEvent::TerminateWindow { .. }) => {
                            log_info("MainEvent::TerminateWindow");
                            inner.has_window = false;
                        }
                        PollEvent::Main(MainEvent::InitWindow { .. })
                        | PollEvent::Main(MainEvent::WindowResized { .. }) => {
                            if let Some(win) = self.app.native_window() {
                                unsafe {
                                    ndk_sys::ANativeWindow_setBuffersGeometry(
                                        win.ptr().as_ptr(),
                                        0,
                                        0,
                                        WINDOW_FORMAT_RGBA_8888,
                                    );
                                }
                                inner.win_w = win.width().max(1);
                                inner.win_h = win.height().max(1);
                                inner.has_window = true;
                                inner.paused = false;
                                inner.logged_buf = false;
                                log_info(&format!("InitWindow/Resize {}x{}", inner.win_w, inner.win_h));
                            }
                        }
                        _ => {}
                    }
                });
                if (action & 8) != 0 || (!inner.paused && inner.has_window) || !saw_event {
                    break;
                }
            }

            if (action & 8) != 0 {
                return Ok(Some(Value::Int(action)));
            }

            // If still paused/no window, return 0 without advancing simulation
            if inner.paused || !inner.has_window {
                return Ok(Some(Value::Int(0)));
            }

            // Pump touch input using the same scaled coordinates as the renderer
            if let Ok(mut iter) = self.app.input_events_iter() {
                let (rw, rh) = pick_render_size(inner.win_w, inner.win_h);
                let ui = render::ui_layout(rw, rh);
                let sx = (rw as f32) / (inner.win_w.max(1) as f32);
                let sy = (rh as f32) / (inner.win_h.max(1) as f32);
                while iter.next(|event| {
                    if let InputEvent::MotionEvent(m) = event {
                        if m.action() == MotionAction::Down {
                            if let Some(pt) = m.pointers().next() {
                                let x = pt.x() * sx;
                                let y = pt.y() * sy;
                                if in_rect(x, y, ui.ai_btn) {
                                    action |= 2;
                                } else if in_rect(x, y, ui.reset_btn) {
                                    action |= 4;
                                } else {
                                    action |= 1;
                                }
                            }
                            return InputStatus::Handled;
                        }
                    }
                    InputStatus::Unhandled
                }) {}
            }

            // Render into safe internal RGBA scratch buffer, then blit/convert
            let built = inner.fx.step_and_build(&args);
            if let Some((st, new_best)) = built {
                if new_best {
                    save_best(&inner.best_path, inner.fx.best);
                }
                if let Some(win) = self.app.native_window() {
                    let mut buf = ndk_sys::ANativeWindow_Buffer {
                        width: 0,
                        height: 0,
                        stride: 0,
                        format: 0,
                        bits: core::ptr::null_mut(),
                        reserved: [0; 6],
                    };
                    let res = unsafe {
                        ndk_sys::ANativeWindow_lock(win.ptr().as_ptr(), &mut buf, core::ptr::null_mut())
                    };
                    if res == 0 && !buf.bits.is_null() && buf.width > 0 && buf.height > 0 && buf.stride >= buf.width {
                        inner.win_w = buf.width;
                        inner.win_h = buf.height;
                        let (rw, rh) = pick_render_size(buf.width, buf.height);
                        let needed = (rw as usize) * (rh as usize) * 4;
                        if inner.scratch.len() != needed {
                            inner.scratch.resize(needed, 0);
                        }
                        if !inner.logged_buf {
                            inner.logged_buf = true;
                            log_info(&format!(
                                "Buffer locked: {}x{} stride={} fmt={} (render {}x{})",
                                buf.width, buf.height, buf.stride, buf.format, rw, rh
                            ));
                        }
                        {
                            let inner_ref = &mut *inner;
                            let mut canvas = render::Canvas {
                                buf: &mut inner_ref.scratch,
                                w: rw,
                                h: rh,
                                stride_bytes: (rw as usize) * 4,
                            };
                            render::draw_frame(
                                &mut canvas,
                                &st,
                                &inner_ref.fx.trail,
                                &inner_ref.fx.particles,
                                &inner_ref.fx.popups,
                            );
                        }
                        let ok = blit_scaled(
                            &inner.scratch,
                            rw,
                            rh,
                            buf.bits as *mut u8,
                            buf.width,
                            buf.height,
                            buf.stride,
                            buf.format,
                        );
                        if !ok {
                            log_err(&format!("Unsupported buffer format: {}", buf.format));
                            unsafe {
                                ndk_sys::ANativeWindow_setBuffersGeometry(
                                    win.ptr().as_ptr(),
                                    0,
                                    0,
                                    WINDOW_FORMAT_RGBA_8888,
                                );
                            }
                        }
                        unsafe {
                            ndk_sys::ANativeWindow_unlockAndPost(win.ptr().as_ptr());
                        }
                    } else if res != 0 {
                        log_err(&format!("ANativeWindow_lock failed: {res}"));
                    }
                }
            }

            let target = Duration::from_micros(16_666);
            let elapsed = inner.last_frame.elapsed();
            if elapsed < target {
                std::thread::sleep(target - elapsed);
            }
            inner.last_frame = Instant::now();

            Ok(Some(Value::Int(action)))
        }
    }

    #[unsafe(no_mangle)]
    fn android_main(app: AndroidApp) {
        std::panic::set_hook(Box::new(|info| {
            log_err(&format!("PANIC: {info}"));
        }));
        log_info("android_main start (v1.0.1)");

        let best_path = app.internal_data_path().map(|d| d.join("best_score.txt"));
        let best = load_best(&best_path);
        let cap = Box::new(AndroidSlingCap {
            app,
            inner: Mutex::new(AndroidInner {
                fx: FxState::new(best),
                scratch: Vec::new(),
                win_w: 1280,
                win_h: 720,
                has_window: false,
                paused: true,
                logged_buf: false,
                last_frame: Instant::now(),
                best_path,
            }),
        });
        match make_vm(cap) {
            Ok(mut vm) => {
                log_info("CVM1 loaded; entering PortableVm::run()");
                match vm.run() {
                    Ok(_) => log_info("PortableVm exited cleanly"),
                    Err(e) => log_err(&format!("PortableVm error: {e}")),
                }
            }
            Err(e) => log_err(&format!("make_vm error: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crush_vm::host::HostCapSpec;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct SoakCap {
        frames: Arc<AtomicUsize>,
        max_sector: Arc<AtomicUsize>,
    }

    impl HostCap for SoakCap {
        fn spec(&self) -> HostCapSpec {
            HostCapSpec {
                name: "sling.frame".to_string(),
                argc: None,
                returns: true,
            }
        }
        fn call(&self, args: Vec<Value>) -> Result<Option<Value>, String> {
            let f = self.frames.fetch_add(1, Ordering::Relaxed);
            let mut hud = [0i64; 23];
            read_ints(&args[0], &mut hud);
            let sec = hud[4] as usize;
            self.max_sector.fetch_max(sec, Ordering::Relaxed);
            if f >= 5000 {
                return Ok(Some(Value::Int(8)));
            }
            if f == 2 {
                // Toggle AI ON
                return Ok(Some(Value::Int(2)));
            }
            if hud[0] == 2 {
                // Auto-retry after game over
                return Ok(Some(Value::Int(1)));
            }
            Ok(Some(Value::Int(0)))
        }
    }

    #[test]
    fn cvm1_soak_5000_frames_and_render_formats() {
        let frames = Arc::new(AtomicUsize::new(0));
        let max_sector = Arc::new(AtomicUsize::new(0));
        let mut vm = make_vm(Box::new(SoakCap {
            frames: frames.clone(),
            max_sector: max_sector.clone(),
        }))
        .expect("vm init");
        assert_eq!(vm.program().manifest.permissions, vec!["sling.frame".to_string()]);
        vm.run().expect("vm run");
        assert_eq!(frames.load(Ordering::Relaxed), 5001);
        assert!(max_sector.load(Ordering::Relaxed) >= 4);

        // Also test multi-resolution software render + RGBA/BGRA/RGB565 blit with padded stride
        let mut fx = FxState::new(1234);
        let hud = Value::Array(std::rc::Rc::new(std::cell::RefCell::new(
            vec![1, 0, 10, 500, 3, 2, 3, 1, 1, 0, 0, 900, 1200, 1800, 0, 0, 5, 1, 3, 370, 0, 60, 0]
                .into_iter()
                .map(Value::Int)
                .collect(),
        )));
        let mk_star = |x: i64, y: i64, kind: i64| {
            Value::Array(std::rc::Rc::new(std::cell::RefCell::new(
                vec![42, x, y, 20, 50, 72, 26, 1, kind, 120, 80, 90, x - 90, y, 1]
                    .into_iter()
                    .map(Value::Int)
                    .collect(),
            )))
        };
        let args = vec![hud, mk_star(120, 180, 2), mk_star(320, 170, 4), mk_star(520, 200, 3), mk_star(720, 160, 1), mk_star(920, 190, 0)];
        let (st, _) = fx.step_and_build(&args).unwrap();
        for &(win_w, win_h, stride, fmt, bpp) in &[
            (2400, 1080, 2432, 1, 4),
            (1280, 720, 1280, 2, 4),
            (1080, 2400, 1088, 5, 4),
            (800, 480, 832, 4, 2),
        ] {
            let (rw, rh) = pick_render_size(win_w, win_h);
            let mut src = vec![0u8; (rw * rh * 4) as usize];
            let mut canvas = render::Canvas {
                buf: &mut src,
                w: rw,
                h: rh,
                stride_bytes: (rw * 4) as usize,
            };
            render::draw_frame(&mut canvas, &st, &fx.trail, &fx.particles, &fx.popups);
            let mut dst = vec![0u8; (stride * win_h * bpp) as usize];
            assert!(blit_scaled(&src, rw, rh, dst.as_mut_ptr(), win_w, win_h, stride, fmt));
        }
    }
}
