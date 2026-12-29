//! Direct RGBA software framebuffer renderer for Solar Sling.
//! Zero HTML/CSS parsing, zero external fonts, zero GPU driver pitfalls.

#[derive(Clone, Copy, Default)]
pub struct StarView {
    pub x: i32,
    pub y: i32,
    pub body_r: i32,
    pub orbit_r: i32,
    pub capture_r: i32,
    pub omega: i32,
    pub dir: i32,
    pub kind: i32,
    pub crumble_ticks: i32,
    pub eclipse_span: i32,
    pub eclipse_off: i32,
    pub shard_x: i32,
    pub shard_y: i32,
    pub sector: i32,
}

#[derive(Clone, Copy)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub life: f32,
    pub decay: f32,
    pub r: f32,
    pub color: (u8, u8, u8),
}

#[derive(Clone, Copy)]
pub struct Popup {
    pub x: f32,
    pub y: f32,
    pub life: f32,
    pub color: (u8, u8, u8),
    pub text: [u8; 20],
    pub len: usize,
}

impl Popup {
    pub fn new(x: f32, y: f32, color: (u8, u8, u8), s: &str) -> Self {
        let mut text = [0u8; 20];
        let b = s.as_bytes();
        let len = b.len().min(20);
        text[..len].copy_from_slice(&b[..len]);
        Self { x, y, life: 1.0, color, text, len }
    }
}

pub struct FrameState {
    pub phase: i32,
    pub mode: i32,
    pub tick: i32,
    pub score: i64,
    pub best: i64,
    pub sector: i32,
    pub combo: i32,
    pub max_combo: i32,
    pub perfects: i32,
    pub shards_got: i32,
    pub ai_mode: bool,
    pub fail_code: i32,
    pub px: f32,
    pub py: f32,
    pub avx: f32,
    pub avy: f32,
    pub orbit_ticks: i32,
    pub aligned: bool,
    pub shard_taken: bool,
    pub cam_x: f32,
    pub shake: f32,
    pub stars: [StarView; 5],
}

pub struct Canvas<'a> {
    pub buf: &'a mut [u8],
    pub w: i32,
    pub h: i32,
    pub stride_bytes: usize,
}

impl<'a> Canvas<'a> {
    #[inline]
    pub fn blend_px(&mut self, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a == 0 {
            return;
        }
        let off = (y as usize) * self.stride_bytes + (x as usize) * 4;
        if off + 3 >= self.buf.len() {
            return;
        }
        if a == 255 {
            self.buf[off] = r;
            self.buf[off + 1] = g;
            self.buf[off + 2] = b;
            self.buf[off + 3] = 255;
            return;
        }
        let af = a as u32;
        let inv = 255 - af;
        self.buf[off] = ((r as u32 * af + self.buf[off] as u32 * inv) / 255) as u8;
        self.buf[off + 1] = ((g as u32 * af + self.buf[off + 1] as u32 * inv) / 255) as u8;
        self.buf[off + 2] = ((b as u32 * af + self.buf[off + 2] as u32 * inv) / 255) as u8;
        self.buf[off + 3] = 255;
    }

    pub fn fill_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, r: u8, g: u8, b: u8, a: u8) {
        let sx = x0.max(0);
        let sy = y0.max(0);
        let ex = x1.min(self.w);
        let ey = y1.min(self.h);
        for y in sy..ey {
            for x in sx..ex {
                self.blend_px(x, y, r, g, b, a);
            }
        }
    }

    pub fn fill_round_rect(&mut self, x0: i32, y0: i32, w: i32, h: i32, rad: i32, col: (u8, u8, u8), a: u8) {
        let r = rad.min(w / 2).min(h / 2).max(0);
        for y in y0.max(0)..(y0 + h).min(self.h) {
            for x in x0.max(0)..(x0 + w).min(self.w) {
                let cx = if x < x0 + r {
                    x0 + r
                } else if x >= x0 + w - r {
                    x0 + w - r - 1
                } else {
                    x
                };
                let cy = if y < y0 + r {
                    y0 + r
                } else if y >= y0 + h - r {
                    y0 + h - r - 1
                } else {
                    y
                };
                let dx = x - cx;
                let dy = y - cy;
                if dx * dx + dy * dy <= r * r {
                    self.blend_px(x, y, col.0, col.1, col.2, a);
                }
            }
        }
    }

    pub fn stroke_rect(&mut self, x0: i32, y0: i32, w: i32, h: i32, col: (u8, u8, u8), a: u8) {
        self.fill_rect(x0, y0, x0 + w, y0 + 1, col.0, col.1, col.2, a);
        self.fill_rect(x0, y0 + h - 1, x0 + w, y0 + h, col.0, col.1, col.2, a);
        self.fill_rect(x0, y0, x0 + 1, y0 + h, col.0, col.1, col.2, a);
        self.fill_rect(x0 + w - 1, y0, x0 + w, y0 + h, col.0, col.1, col.2, a);
    }

    pub fn fill_circle_aa(&mut self, cx: f32, cy: f32, rad: f32, col: (u8, u8, u8), alpha: f32) {
        let x0 = ((cx - rad - 1.5).floor() as i32).max(0);
        let x1 = ((cx + rad + 1.5).ceil() as i32).min(self.w - 1);
        let y0 = ((cy - rad - 1.5).floor() as i32).max(0);
        let y1 = ((cy + rad + 1.5).ceil() as i32).min(self.h - 1);
        let max_d = rad + 1.0;
        let max_d2 = max_d * max_d;
        for y in y0..=y1 {
            let dy = y as f32 - cy;
            let dy2 = dy * dy;
            for x in x0..=x1 {
                let dx = x as f32 - cx;
                let d2 = dx * dx + dy2;
                if d2 > max_d2 {
                    continue;
                }
                let d = d2.sqrt();
                let cov = (rad + 0.5 - d).clamp(0.0, 1.0);
                let a = (cov * alpha * 255.0) as u8;
                self.blend_px(x, y, col.0, col.1, col.2, a);
            }
        }
    }

    pub fn fill_planet(&mut self, cx: f32, cy: f32, rad: f32, core: (u8, u8, u8), edge: (u8, u8, u8)) {
        let x0 = ((cx - rad - 1.5).floor() as i32).max(0);
        let x1 = ((cx + rad + 1.5).ceil() as i32).min(self.w - 1);
        let y0 = ((cy - rad - 1.5).floor() as i32).max(0);
        let y1 = ((cy + rad + 1.5).ceil() as i32).min(self.h - 1);
        let max_d2 = (rad + 1.0) * (rad + 1.0);
        let lx = cx - rad * 0.30;
        let ly = cy - rad * 0.30;
        for y in y0..=y1 {
            let dy = y as f32 - cy;
            let dy2 = dy * dy;
            for x in x0..=x1 {
                let dx = x as f32 - cx;
                let d2 = dx * dx + dy2;
                if d2 > max_d2 {
                    continue;
                }
                let d = d2.sqrt();
                let cov = (rad + 0.5 - d).clamp(0.0, 1.0);
                let ld = ((x as f32 - lx).powi(2) + (y as f32 - ly).powi(2)).sqrt() / (rad * 1.45);
                let t = ld.clamp(0.0, 1.0);
                let (r, g, b) = if t < 0.32 {
                    let k = t / 0.32;
                    (
                        (255.0 + (core.0 as f32 - 255.0) * k) as u8,
                        (247.0 + (core.1 as f32 - 247.0) * k) as u8,
                        (236.0 + (core.2 as f32 - 236.0) * k) as u8,
                    )
                } else {
                    let k = (t - 0.32) / 0.68;
                    (
                        (core.0 as f32 + (edge.0 as f32 - core.0 as f32) * k) as u8,
                        (core.1 as f32 + (edge.1 as f32 - core.1 as f32) * k) as u8,
                        (core.2 as f32 + (edge.2 as f32 - core.2 as f32) * k) as u8,
                    )
                };
                self.blend_px(x, y, r, g, b, (cov * 255.0) as u8);
            }
        }
    }

    pub fn fill_glow(&mut self, cx: f32, cy: f32, inner: f32, outer: f32, col: (u8, u8, u8), max_a: f32) {
        let x0 = ((cx - outer).floor() as i32).max(0);
        let x1 = ((cx + outer).ceil() as i32).min(self.w - 1);
        let y0 = ((cy - outer).floor() as i32).max(0);
        let y1 = ((cy + outer).ceil() as i32).min(self.h - 1);
        let outer2 = outer * outer;
        let span = (outer - inner).max(1.0);
        for y in y0..=y1 {
            let dy = y as f32 - cy;
            let dy2 = dy * dy;
            for x in x0..=x1 {
                let dx = x as f32 - cx;
                let d2 = dx * dx + dy2;
                if d2 >= outer2 {
                    continue;
                }
                let d = d2.sqrt();
                let t = ((outer - d) / span).clamp(0.0, 1.0);
                let a = (t * t * max_a * 255.0) as u8;
                self.blend_px(x, y, col.0, col.1, col.2, a);
            }
        }
    }

    pub fn stroke_ring(&mut self, cx: f32, cy: f32, rad: f32, thick: f32, col: (u8, u8, u8), alpha: f32, dashed: bool) {
        let half = thick * 0.5;
        let r_out = rad + half + 1.0;
        let r_in = (rad - half - 1.0).max(0.0);
        let r_out2 = r_out * r_out;
        let r_in2 = r_in * r_in;
        let x0 = ((cx - r_out).floor() as i32).max(0);
        let x1 = ((cx + r_out).ceil() as i32).min(self.w - 1);
        let y0 = ((cy - r_out).floor() as i32).max(0);
        let y1 = ((cy + r_out).ceil() as i32).min(self.h - 1);
        for y in y0..=y1 {
            let dy = y as f32 - cy;
            let dy2 = dy * dy;
            for x in x0..=x1 {
                let dx = x as f32 - cx;
                let d2 = dx * dx + dy2;
                if d2 > r_out2 || d2 < r_in2 {
                    continue;
                }
                if dashed {
                    let ang = dy.atan2(dx) + core::f32::consts::PI;
                    let bucket = (ang * 8.0) as i32;
                    if bucket % 2 == 1 {
                        continue;
                    }
                }
                let d = d2.sqrt();
                let cov = (half + 0.5 - (d - rad).abs()).clamp(0.0, 1.0);
                let a = (cov * alpha * 255.0) as u8;
                self.blend_px(x, y, col.0, col.1, col.2, a);
            }
        }
    }

    pub fn stroke_arc(&mut self, cx: f32, cy: f32, rad: f32, thick: f32, start_deg: f32, span_deg: f32, col: (u8, u8, u8), alpha: f32) {
        if span_deg <= 0.0 {
            return;
        }
        let steps = ((rad * span_deg.to_radians()).ceil() as i32).max(16).min(180);
        let r_dot = (thick * 0.5).max(1.0);
        for i in 0..=steps {
            let deg = start_deg + (span_deg * i as f32) / steps as f32;
            let a = deg.to_radians();
            self.fill_circle_aa(cx + a.cos() * rad, cy + a.sin() * rad, r_dot, col, alpha);
        }
    }

    pub fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thick: f32, col: (u8, u8, u8), alpha: f32, dashed: bool) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.5 {
            return;
        }
        let steps = (len / 1.5).ceil() as i32;
        let rad = (thick * 0.5).max(0.75);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            if dashed && (((t * len) / 8.0) as i32) % 2 == 1 {
                continue;
            }
            self.fill_circle_aa(x0 + dx * t, y0 + dy * t, rad, col, alpha);
        }
    }

    pub fn draw_diamond(&mut self, cx: f32, cy: f32, r: f32, col: (u8, u8, u8), alpha: f32) {
        let x0 = ((cx - r - 1.0).floor() as i32).max(0);
        let x1 = ((cx + r + 1.0).ceil() as i32).min(self.w - 1);
        let y0 = ((cy - r - 1.0).floor() as i32).max(0);
        let y1 = ((cy + r + 1.0).ceil() as i32).min(self.h - 1);
        let a = (alpha * 255.0) as u8;
        for y in y0..=y1 {
            let dy = (y as f32 - cy).abs();
            for x in x0..=x1 {
                let dx = (x as f32 - cx).abs();
                if dx + dy <= r {
                    self.blend_px(x, y, col.0, col.1, col.2, a);
                }
            }
        }
    }

    pub fn draw_text(&mut self, mut x: i32, y: i32, text: &str, scale: i32, col: (u8, u8, u8), alpha: u8) {
        for ch in text.bytes() {
            let glyph = glyph_5x7(ch);
            for (row, &bits) in glyph.iter().enumerate() {
                for c in 0..5 {
                    if (bits >> (4 - c)) & 1 != 0 {
                        self.fill_rect(
                            x + c * scale,
                            y + (row as i32) * scale,
                            x + (c + 1) * scale,
                            y + (row as i32 + 1) * scale,
                            col.0,
                            col.1,
                            col.2,
                            alpha,
                        );
                    }
                }
            }
            x += 6 * scale;
        }
    }

    pub fn text_width(text: &str, scale: i32) -> i32 {
        if text.is_empty() {
            return 0;
        }
        (text.len() as i32) * 6 * scale - scale
    }

    pub fn draw_text_centered(&mut self, cx: i32, y: i32, text: &str, scale: i32, col: (u8, u8, u8), alpha: u8) {
        let tw = Self::text_width(text, scale);
        self.draw_text(cx - tw / 2, y, text, scale, col, alpha);
    }
}

pub fn kind_colors(kind: i32) -> ((u8, u8, u8), (u8, u8, u8), &'static str) {
    match kind {
        1 => ((251, 113, 133), (159, 18, 57), "REV"),
        2 => ((230, 169, 107), (124, 74, 29), "CRUMBLE"),
        3 => ((246, 196, 83), (161, 98, 7), "PRISM 2X"),
        4 => ((167, 139, 250), (76, 29, 149), "ECLIPSE"),
        _ => ((45, 212, 191), (15, 118, 110), "STAR"),
    }
}

pub struct UiLayout {
    pub ai_btn: (i32, i32, i32, i32),
    pub reset_btn: (i32, i32, i32, i32),
}

pub fn ui_layout(w: i32, h: i32) -> UiLayout {
    let btn_h = (h / 12).clamp(40, 74);
    let btn_w = (btn_h * 21) / 10;
    let pad = (h / 32).max(14);
    let reset_x = w - pad - btn_w;
    let ai_x = reset_x - pad / 2 - btn_w;
    UiLayout {
        ai_btn: (ai_x, pad, btn_w, btn_h),
        reset_btn: (reset_x, pad, btn_w, btn_h),
    }
}

pub fn draw_frame(
    canvas: &mut Canvas<'_>,
    st: &FrameState,
    trail: &[(f32, f32)],
    particles: &[Particle],
    popups: &[Popup],
) {
    let w = canvas.w;
    let h = canvas.h;
    let scale = (h as f32) / 360.0;
    let view_w = (w as f32) / scale;

    // 1. Deep midnight-indigo vertical gradient sky (written directly per row)
    for y in 0..h {
        let t = y as f32 / h.max(1) as f32;
        let r = (9.0 + (19.0 - 9.0) * t) as u8;
        let g = (13.0 + (26.0 - 13.0) * t) as u8;
        let b = (31.0 + (52.0 - 31.0) * t) as u8;
        let row_off = (y as usize) * canvas.stride_bytes;
        let mut x = 0usize;
        while x < (w as usize) {
            let off = row_off + x * 4;
            if off + 3 < canvas.buf.len() {
                canvas.buf[off] = r;
                canvas.buf[off + 1] = g;
                canvas.buf[off + 2] = b;
                canvas.buf[off + 3] = 255;
            }
            x += 1;
        }
    }

    // 2. Parallax twinkling starfield
    for i in 0..56i32 {
        let p = 0.08 + ((i % 4) as f32) * 0.07;
        let bx = ((i * 197) % 1200) as f32;
        let by = ((i * 83 + 29) % 360) as f32;
        let sx = ((bx - st.cam_x * p).rem_euclid(view_w + 40.0)) - 20.0;
        let tw = ((st.tick as f32) * 0.04 + (i as f32) * 1.7).sin() * 0.5 + 0.5;
        let alpha = (0.25 + tw * 0.45) * 255.0;
        let sr = (0.8 + ((i % 3) as f32) * 0.5) * (scale * 0.45).max(1.0);
        canvas.fill_circle_aa(sx * scale, by * scale, sr, (244, 241, 234), alpha / 255.0);
    }

    let shake_x = if st.shake > 0.2 { ((st.tick * 37) % 7 - 3) as f32 * st.shake * 0.4 } else { 0.0 };
    let shake_y = if st.shake > 0.2 { ((st.tick * 53) % 7 - 3) as f32 * st.shake * 0.4 } else { 0.0 };
    let ox = -st.cam_x + shake_x;
    let oy = shake_y;

    let to_sx = |wx: f32| (wx + ox) * scale;
    let to_sy = |wy: f32| (wy + oy) * scale;

    // 3. Corridor tether between current and next star
    let cur = st.stars[0];
    let next = st.stars[1];
    canvas.draw_line(
        to_sx(cur.x as f32),
        to_sy(cur.y as f32),
        to_sx(next.x as f32),
        to_sy(next.y as f32),
        1.5,
        (244, 241, 234),
        0.10,
        true,
    );

    // 4. Draw visible stars (cur..next4)
    for (idx, s) in st.stars.iter().enumerate() {
        let (core, edge, label) = kind_colors(s.kind);
        let sx = to_sx(s.x as f32);
        let sy = to_sy(s.y as f32);
        if sx < -(s.capture_r as f32) * scale - 40.0 || sx > (w as f32) + (s.capture_r as f32) * scale + 40.0 {
            continue;
        }
        let is_cur = idx == 0;
        let is_next = idx == 1;

        canvas.fill_glow(sx, sy, (s.body_r as f32) * scale * 0.5, (s.capture_r as f32 + 12.0) * scale, core, if is_next || is_cur { 0.26 } else { 0.16 });
        canvas.stroke_ring(sx, sy, (s.capture_r as f32) * scale, if is_next { 2.2 } else { 1.4 }, (244, 241, 234), if is_next { 0.30 } else { 0.13 }, true);
        canvas.stroke_ring(sx, sy, (s.orbit_r as f32) * scale, if is_next { 2.8 } else { 1.8 }, core, if is_cur { 0.62 } else if is_next { 0.52 } else { 0.26 }, false);

        // Crumbling asteroid fuse arc
        if s.kind == 2 && is_cur && s.crumble_ticks > 0 && st.phase == 1 {
            let rem = (1.0 - (st.orbit_ticks as f32 / s.crumble_ticks as f32)).clamp(0.0, 1.0);
            let fc = if rem < 0.35 { (251, 113, 133) } else { (246, 196, 83) };
            canvas.stroke_arc(sx, sy, (s.body_r as f32 + 7.0) * scale, 3.6 * (scale * 0.5).max(1.0), -90.0, rem * 360.0, fc, 0.92);
        }

        // Eclipse rotating danger arc
        if s.kind == 4 && s.eclipse_span > 0 {
            let center = (s.eclipse_off + st.tick * 2).rem_euclid(360) as f32;
            canvas.stroke_arc(
                sx,
                sy,
                (s.orbit_r as f32) * scale,
                5.5 * (scale * 0.45).max(1.0),
                center - (s.eclipse_span as f32) * 0.5,
                s.eclipse_span as f32,
                (251, 113, 133),
                0.95,
            );
        }

        // Planet core
        canvas.fill_planet(sx, sy, (s.body_r as f32) * scale, core, edge);

        // Binary reverse indicator arc
        if s.kind == 1 {
            canvas.stroke_arc(sx, sy, (s.body_r as f32) * 0.52 * scale, 2.2, -(st.tick as f32) * 3.0, 210.0, (255, 255, 255), 0.78);
        }

        // Prism diamond frame
        if s.kind == 3 {
            let d = (s.body_r as f32 + 6.0) * scale;
            canvas.draw_line(sx, sy - d, sx + d, sy, 2.0, (255, 250, 220), 0.85, false);
            canvas.draw_line(sx + d, sy, sx, sy + d, 2.0, (255, 250, 220), 0.85, false);
            canvas.draw_line(sx, sy + d, sx - d, sy, 2.0, (255, 250, 220), 0.85, false);
            canvas.draw_line(sx - d, sy, sx, sy - d, 2.0, (255, 250, 220), 0.85, false);
        }

        // Drifting corridor shard before next star
        if idx >= 1 && !(is_next && st.shard_taken) {
            let bob = ((st.tick as f32) * 0.08 + idx as f32).sin() * 4.0;
            let shx = to_sx(s.shard_x as f32);
            let shy = to_sy(s.shard_y as f32 + bob);
            canvas.fill_glow(shx, shy, 2.0, 18.0 * scale, (246, 196, 83), 0.40);
            canvas.draw_diamond(shx, shy, 8.5 * scale, (246, 196, 83), 0.96);
        }

        // Type label
        if s.kind != 0 && idx <= 2 {
            let lsc = ((scale * 0.75) as i32).max(1);
            canvas.draw_text_centered(sx as i32, (sy + (s.capture_r as f32 + 7.0) * scale) as i32, label, lsc, core, 220);
        }
    }

    // 5. Diegetic dashed tangent sightline while orbiting
    if st.mode == 0 && st.phase != 2 {
        let px = to_sx(st.px);
        let py = to_sy(st.py);
        let norm = (st.avx * st.avx + st.avy * st.avy).sqrt().max(0.001);
        let len_w = if st.aligned {
            ((next.x as f32 - st.px).powi(2) + (next.y as f32 - st.py).powi(2)).sqrt()
        } else {
            95.0
        };
        let ex = px + (st.avx / norm) * len_w * scale;
        let ey = py + (st.avy / norm) * len_w * scale;
        let col = if st.aligned { (246, 196, 83) } else { (244, 241, 234) };
        canvas.draw_line(px, py, ex, ey, if st.aligned { 3.0 } else { 1.8 }, col, if st.aligned { 0.90 } else { 0.30 }, true);

        if st.aligned {
            let pulse = ((st.tick as f32) * 0.25).sin() * 2.5;
            canvas.stroke_ring(
                to_sx(next.x as f32),
                to_sy(next.y as f32),
                (next.orbit_r as f32 + 3.0 + pulse) * scale,
                3.0,
                (246, 196, 83),
                0.70,
                false,
            );
        }
    }

    // 6. Comet ribbon trail
    if trail.len() > 1 {
        let n = trail.len() as f32;
        for i in 1..trail.len() {
            let a = trail[i - 1];
            let b = trail[i];
            let t = i as f32 / n;
            canvas.draw_line(
                to_sx(a.0),
                to_sy(a.1),
                to_sx(b.0),
                to_sy(b.1),
                (1.2 + t * 4.5) * (scale * 0.45).max(1.0),
                (246, 196, 83),
                t * 0.65,
                false,
            );
        }
    }

    // 7. Probe
    if st.phase != 2 {
        let px = to_sx(st.px);
        let py = to_sy(st.py);
        canvas.fill_glow(px, py, 3.0, 20.0 * scale, (246, 196, 83), 0.55);
        canvas.fill_circle_aa(px, py, 6.2 * scale, (255, 249, 236), 1.0);
    }

    // 8. Particles
    for p in particles {
        canvas.fill_circle_aa(to_sx(p.x), to_sy(p.y), p.r * scale, p.color, p.life.clamp(0.0, 1.0));
    }

    // 9. Popups
    let psc = ((scale * 1.1) as i32).max(2);
    for p in popups {
        if let Ok(s) = core::str::from_utf8(&p.text[..p.len]) {
            canvas.draw_text_centered(
                to_sx(p.x) as i32,
                to_sy(p.y) as i32,
                s,
                psc,
                p.color,
                (p.life.clamp(0.0, 1.0) * 255.0) as u8,
            );
        }
    }

    // 10. Top HUD bar
    let pad = (h / 32).max(14);
    let hsc = (h / 180).clamp(2, 5);
    let bar_h = pad + hsc * 10 + pad / 2;
    canvas.fill_rect(0, 0, w, bar_h, 9, 13, 31, 165);
    canvas.fill_rect(0, bar_h, w, bar_h + 1, 255, 255, 255, 32);

    let mut hud = [0u8; 64];
    let hud_str = fmt_hud(&mut hud, st.score, st.sector + 1, st.best, st.combo);
    canvas.draw_text(pad, pad + hsc, hud_str, hsc, (244, 241, 234), 245);

    let ui = ui_layout(w, h);
    let ai_col = if st.ai_mode { (246, 196, 83) } else { (148, 163, 184) };
    canvas.fill_round_rect(ui.ai_btn.0, ui.ai_btn.1, ui.ai_btn.2, ui.ai_btn.3, 8, (18, 25, 48), 210);
    canvas.stroke_rect(ui.ai_btn.0, ui.ai_btn.1, ui.ai_btn.2, ui.ai_btn.3, ai_col, 200);
    let ai_lbl = if st.ai_mode { "AI ON" } else { "AI" };
    let bsc = (hsc - 1).max(2);
    canvas.draw_text_centered(ui.ai_btn.0 + ui.ai_btn.2 / 2, ui.ai_btn.1 + (ui.ai_btn.3 - 7 * bsc) / 2, ai_lbl, bsc, ai_col, 250);

    canvas.fill_round_rect(ui.reset_btn.0, ui.reset_btn.1, ui.reset_btn.2, ui.reset_btn.3, 8, (18, 25, 48), 210);
    canvas.stroke_rect(ui.reset_btn.0, ui.reset_btn.1, ui.reset_btn.2, ui.reset_btn.3, (148, 163, 184), 170);
    canvas.draw_text_centered(ui.reset_btn.0 + ui.reset_btn.2 / 2, ui.reset_btn.1 + (ui.reset_btn.3 - 7 * bsc) / 2, "RESET", bsc, (244, 241, 234), 235);

    // 11. Title / Game Over overlay card
    if st.phase != 1 {
        let cw = (w * 54 / 100).clamp(320, 760);
        let ch = (h * 30 / 100).clamp(110, 240);
        let cx0 = (w - cw) / 2;
        let cy0 = (h - ch) / 2;
        canvas.fill_round_rect(cx0, cy0, cw, ch, 16, (12, 17, 36), 215);
        canvas.stroke_rect(cx0, cy0, cw, ch, (246, 196, 83), 140);

        let tsc = (hsc + 1).min(6);
        let ssc = (hsc - 1).max(2);
        if st.phase == 0 {
            canvas.draw_text_centered(w / 2, cy0 + ch / 4, "SOLAR SLING", tsc, (246, 196, 83), 255);
            canvas.draw_text_centered(w / 2, cy0 + ch * 58 / 100, "TAP WHEN SIGHTLINE GLOWS GOLD", ssc, (226, 232, 240), 230);
            canvas.draw_text_centered(w / 2, cy0 + ch * 78 / 100, "PURE CRUSH CVM1 RUNTIME", (ssc - 1).max(1), (45, 212, 191), 210);
        } else {
            let title = match st.fail_code {
                1 => "CORE COLLISION",
                3 => "ASTEROID SHATTERED",
                4 => "ECLIPSE IMPACT",
                _ => "DRIFTED INTO VOID",
            };
            canvas.draw_text_centered(w / 2, cy0 + ch * 20 / 100, title, tsc - 1, (251, 113, 133), 255);
            let mut sb = [0u8; 64];
            let sline = fmt_stats(&mut sb, st.score, st.sector + 1, st.perfects, st.shards_got, st.max_combo);
            canvas.draw_text_centered(w / 2, cy0 + ch * 52 / 100, sline, ssc, (244, 241, 234), 240);
            canvas.draw_text_centered(w / 2, cy0 + ch * 76 / 100, "TAP TO FLY AGAIN", ssc, (246, 196, 83), 240);
        }
    }
}

fn push_bytes(out: &mut [u8], pos: &mut usize, s: &[u8]) {
    let avail = out.len().saturating_sub(*pos);
    let n = s.len().min(avail);
    out[*pos..*pos + n].copy_from_slice(&s[..n]);
    *pos += n;
}

fn push_i64(out: &mut [u8], pos: &mut usize, mut v: i64) {
    if v == 0 {
        push_bytes(out, pos, b"0");
        return;
    }
    if v < 0 {
        push_bytes(out, pos, b"-");
        v = -v;
    }
    let mut tmp = [0u8; 20];
    let mut i = 0;
    while v > 0 {
        tmp[i] = b'0' + (v % 10) as u8;
        v /= 10;
        i += 1;
    }
    while i > 0 {
        i -= 1;
        push_bytes(out, pos, &[tmp[i]]);
    }
}

fn fmt_hud<'a>(buf: &'a mut [u8; 64], score: i64, sec: i32, best: i64, combo: i32) -> &'a str {
    let mut p = 0;
    push_bytes(buf, &mut p, b"SCORE ");
    push_i64(buf, &mut p, score);
    push_bytes(buf, &mut p, b"  SEC ");
    push_i64(buf, &mut p, sec as i64);
    if combo > 1 {
        push_bytes(buf, &mut p, b"  X");
        push_i64(buf, &mut p, combo as i64);
    }
    push_bytes(buf, &mut p, b"  BEST ");
    push_i64(buf, &mut p, best);
    core::str::from_utf8(&buf[..p]).unwrap_or("")
}

fn fmt_stats<'a>(buf: &'a mut [u8; 64], score: i64, sec: i32, perf: i32, shards: i32, max_c: i32) -> &'a str {
    let mut p = 0;
    push_bytes(buf, &mut p, b"S ");
    push_i64(buf, &mut p, score);
    push_bytes(buf, &mut p, b"  SEC ");
    push_i64(buf, &mut p, sec as i64);
    push_bytes(buf, &mut p, b"  P ");
    push_i64(buf, &mut p, perf as i64);
    push_bytes(buf, &mut p, b"  SH ");
    push_i64(buf, &mut p, shards as i64);
    push_bytes(buf, &mut p, b"  MAX X");
    push_i64(buf, &mut p, max_c as i64);
    core::str::from_utf8(&buf[..p]).unwrap_or("")
}

/// Compact uppercase 5x7 bitmap font.
fn glyph_5x7(c: u8) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        b'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        b'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        b'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        b'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        b'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        b'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        b'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        b'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        b'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        b'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        b'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        b'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        b'N' => [0b10001, 0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001],
        b'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        b'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        b'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        b'S' => [0b01110, 0b10001, 0b10000, 0b01110, 0b00001, 0b10001, 0b01110],
        b'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        b'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        b'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        b'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        b'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        b'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        b'0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        b'1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        b'3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        b'4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        b'5' => [0b11111, 0b10000, 0b10000, 0b11110, 0b00001, 0b00001, 0b11110],
        b'6' => [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        b'7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        b'8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        b'9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        b'+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        b'-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        b'!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        b':' => [0b00000, 0b00100, 0b00000, 0b00000, 0b00000, 0b00100, 0b00000],
        b'.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100],
        _ => [0; 7],
    }
}
