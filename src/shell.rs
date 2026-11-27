use std::sync::OnceLock;

use crate::ppu::{glyph_5x7, SCREEN_H, SCREEN_W};

/// Window width in pixels.
pub const WIN_W: usize = 1040;
/// Window height in pixels.
pub const WIN_H: usize = 600;

/// Scale factor of the 240x160 game screen inside the shell.
const SCREEN_SCALE: usize = 3;
const SCREEN_X: usize = 160;
const SCREEN_Y: usize = 44;

/// Gamepad bitmask constants (matches `PAD_STATE` @ `0x1000_0008`).
pub const PAD_UP: u32 = 1 << 0;
pub const PAD_DOWN: u32 = 1 << 1;
pub const PAD_LEFT: u32 = 1 << 2;
pub const PAD_RIGHT: u32 = 1 << 3;
pub const PAD_A: u32 = 1 << 4;
pub const PAD_B: u32 = 1 << 5;
pub const PAD_START: u32 = 1 << 6;
pub const PAD_SELECT: u32 = 1 << 7;

/// Live telemetry passed to `render_shell` when `--debug` is enabled.
#[derive(Debug, Clone)]
pub struct DebugInfo {
    pub fps: f32,
    pub pc: u32,
    pub cycles_frame: u32,
    pub frame_count: u32,
    pub regs: [u32; 32],
    pub pad_mask: u32,
}

fn static_shell_bg() -> &'static [u32] {
    static BG: OnceLock<Vec<u32>> = OnceLock::new();
    BG.get_or_init(|| {
        let mut bg = vec![0u32; WIN_W * WIN_H];
        draw_console_body(&mut bg);
        draw_screen_bezel(&mut bg);
        draw_power_led(&mut bg, 40, 78);
        draw_left_grip_lines(&mut bg);
        draw_speaker_grille(&mut bg, 922, 408);
        draw_chiquitoboy_logo(&mut bg, 520, 544);
        bg
    })
}

/// Renders the retro ChiquitoBoy handheld shell, 3x scaled 240x160 screen, active button
/// highlights, and optional top debug telemetry bar into `win_buf`.
pub fn render_shell(
    win_buf: &mut [u32],
    screen_argb: &[u32],
    pad_mask: u32,
    debug: Option<&DebugInfo>,
) {
    render_shell_sized(win_buf, screen_argb, SCREEN_W, SCREEN_H, pad_mask, debug);
}

/// Renders the retro ChiquitoBoy handheld shell with an arbitrarily sized `frame_argb`
/// (`frame_w x frame_h`) aspect-preserved and centered inside the 720x480 screen bezel.
pub fn render_shell_sized(
    win_buf: &mut [u32],
    frame_argb: &[u32],
    frame_w: usize,
    frame_h: usize,
    pad_mask: u32,
    debug: Option<&DebugInfo>,
) {
    if win_buf.len() < WIN_W * WIN_H {
        return;
    }

    win_buf[..WIN_W * WIN_H].copy_from_slice(static_shell_bg());
    blit_sized_screen(win_buf, frame_argb, frame_w, frame_h);

    // Left wing: D-Pad
    draw_dpad(win_buf, 75, 290, pad_mask);

    // Right wing: A/B buttons
    draw_action_button(win_buf, 992, 266, 22.0, "A", (pad_mask & PAD_A) != 0);
    draw_action_button(win_buf, 934, 312, 22.0, "B", (pad_mask & PAD_B) != 0);

    // Bottom bezel: SELECT, START
    draw_pill_button(
        win_buf,
        250,
        552,
        56,
        16,
        "SELECT",
        (pad_mask & PAD_SELECT) != 0,
    );
    draw_pill_button(
        win_buf,
        790,
        552,
        56,
        16,
        "START",
        (pad_mask & PAD_START) != 0,
    );

    if let Some(dbg) = debug {
        draw_debug_hud(win_buf, dbg);
    }
}

#[inline]
fn rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[inline]
fn lerp_channel(a: u8, b: u8, t: f32) -> u8 {
    let t = t.clamp(0.0, 1.0);
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

#[inline]
fn lerp_color(c0: u32, c1: u32, t: f32) -> u32 {
    let r0 = ((c0 >> 16) & 0xFF) as u8;
    let g0 = ((c0 >> 8) & 0xFF) as u8;
    let b0 = (c0 & 0xFF) as u8;
    let r1 = ((c1 >> 16) & 0xFF) as u8;
    let g1 = ((c1 >> 8) & 0xFF) as u8;
    let b1 = (c1 & 0xFF) as u8;
    rgb(
        lerp_channel(r0, r1, t),
        lerp_channel(g0, g1, t),
        lerp_channel(b0, b1, t),
    )
}

#[inline]
fn blend_pixel(buf: &mut [u32], x: i32, y: i32, color: u32, alpha: f32) {
    if x < 0 || y < 0 || x >= WIN_W as i32 || y >= WIN_H as i32 || alpha <= 0.0 {
        return;
    }
    let idx = y as usize * WIN_W + x as usize;
    if alpha >= 1.0 {
        buf[idx] = color;
    } else {
        buf[idx] = lerp_color(buf[idx], color, alpha);
    }
}

/// Signed distance to an axis-aligned rounded rectangle. Negative inside.
#[inline]
fn sd_rounded_rect(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = (x1 - x0) * 0.5 - r;
    let hy = (y1 - y0) * 0.5 - r;
    let dx = (px - cx).abs() - hx;
    let dy = (py - cy).abs() - hy;
    let out = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    let inn = dx.max(dy).min(0.0);
    out + inn - r
}

fn fill_rounded_rect(
    buf: &mut [u32],
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    r: f32,
    color: u32,
    alpha: f32,
) {
    let min_x = (x0.floor() as i32 - 1).max(0);
    let max_x = (x1.ceil() as i32 + 1).min(WIN_W as i32 - 1);
    let min_y = (y0.floor() as i32 - 1).max(0);
    let max_y = (y1.ceil() as i32 + 1).min(WIN_H as i32 - 1);

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let d = sd_rounded_rect(x as f32 + 0.5, y as f32 + 0.5, x0, y0, x1, y1, r);
            if d < 0.75 {
                let cov = (0.75 - d).clamp(0.0, 1.0) * alpha;
                blend_pixel(buf, x, y, color, cov);
            }
        }
    }
}

fn draw_circle_filled(
    buf: &mut [u32],
    cx: f32,
    cy: f32,
    radius: f32,
    color: u32,
    alpha: f32,
) {
    let min_x = ((cx - radius).floor() as i32 - 1).max(0);
    let max_x = ((cx + radius).ceil() as i32 + 1).min(WIN_W as i32 - 1);
    let min_y = ((cy - radius).floor() as i32 - 1).max(0);
    let max_y = ((cy + radius).ceil() as i32 + 1).min(WIN_H as i32 - 1);

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let d = (dx * dx + dy * dy).sqrt() - radius;
            if d < 0.75 {
                let cov = (0.75 - d).clamp(0.0, 1.0) * alpha;
                blend_pixel(buf, x, y, color, cov);
            }
        }
    }
}

fn draw_radial_glow(
    buf: &mut [u32],
    cx: f32,
    cy: f32,
    radius: f32,
    color: u32,
    peak_alpha: f32,
) {
    let min_x = ((cx - radius).floor() as i32).max(0);
    let max_x = ((cx + radius).ceil() as i32).min(WIN_W as i32 - 1);
    let min_y = ((cy - radius).floor() as i32).max(0);
    let max_y = ((cy + radius).ceil() as i32).min(WIN_H as i32 - 1);

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < radius {
                let t = 1.0 - dist / radius;
                let a = t * t * peak_alpha;
                blend_pixel(buf, x, y, color, a);
            }
        }
    }
}

fn draw_console_body(buf: &mut [u32]) {
    let outer_bg = rgb(10, 9, 20);
    let top_purple = rgb(78, 54, 146);
    let mid_purple = rgb(52, 35, 108);
    let bot_purple = rgb(32, 20, 74);
    let grip_dark = rgb(20, 12, 48);
    let bevel_hi = rgb(132, 104, 212);
    let bevel_lo = rgb(18, 10, 42);

    for y in 0..WIN_H {
        let fy = y as f32 + 0.5;
        let vt = y as f32 / WIN_H as f32;
        let base_v = if vt < 0.45 {
            lerp_color(top_purple, mid_purple, vt / 0.45)
        } else {
            lerp_color(mid_purple, bot_purple, (vt - 0.45) / 0.55)
        };

        for x in 0..WIN_W {
            let fx = x as f32 + 0.5;
            let d = sd_rounded_rect(fx, fy, 4.0, 4.0, WIN_W as f32 - 4.0, WIN_H as f32 - 4.0, 36.0);
            let idx = y * WIN_W + x;

            if d > 0.75 {
                buf[idx] = outer_bg;
                continue;
            }

            // Darker ergonomic grip shading toward left/right outer edges
            let edge_dist = (fx - 4.0).min((WIN_W as f32 - 4.0) - fx);
            let grip_t = (1.0 - (edge_dist / 52.0).clamp(0.0, 1.0)).powi(2);
            let mut c = lerp_color(base_v, grip_dark, grip_t * 0.65);

            // Subtle metallic bevel around the shell rim
            if d > -3.5 {
                let rim_t = ((d + 3.5) / 3.5).clamp(0.0, 1.0);
                if fy < WIN_H as f32 * 0.45 {
                    c = lerp_color(c, bevel_hi, rim_t * 0.45);
                } else {
                    c = lerp_color(c, bevel_lo, rim_t * 0.55);
                }
            }

            // Subtle wing divider grooves around x = 148 and x = 892
            if (x == 147 || x == 892) && y > 40 && y < 584 {
                c = lerp_color(c, bevel_lo, 0.5);
            } else if (x == 148 || x == 893) && y > 40 && y < 584 {
                c = lerp_color(c, bevel_hi, 0.2);
            }

            if d > -0.75 {
                let cov = (0.75 - d).clamp(0.0, 1.0);
                buf[idx] = lerp_color(outer_bg, c, cov);
            } else {
                buf[idx] = c;
            }
        }
    }
}

fn draw_screen_bezel(buf: &mut [u32]) {
    let bx0 = 150.0;
    let by0 = 36.0;
    let bx1 = 890.0;
    let by1 = 590.0;

    // Outer metallic rim around bezel
    fill_rounded_rect(buf, bx0 - 2.0, by0 - 2.0, bx1 + 2.0, by1 + 2.0, 18.0, rgb(22, 14, 52), 1.0);

    // Glossy dark bezel with subtle vertical sheen
    for y in (by0 as usize)..=(by1 as usize) {
        let fy = y as f32 + 0.5;
        let vt = (fy - by0) / (by1 - by0);
        let bezel_base = lerp_color(rgb(26, 26, 42), rgb(15, 15, 25), vt);

        for x in (bx0 as usize)..=(bx1 as usize) {
            let fx = x as f32 + 0.5;
            let d = sd_rounded_rect(fx, fy, bx0, by0, bx1, by1, 16.0);
            if d < 0.75 {
                let mut c = bezel_base;
                // Subtle diagonal glass highlight across upper bezel
                let diag = (fx - bx0) * 0.35 + (fy - by0);
                if diag < 220.0 {
                    let sheen = (1.0 - diag / 220.0) * 0.06;
                    c = lerp_color(c, rgb(180, 190, 255), sheen);
                }
                // Inner border highlight
                if d > -2.0 {
                    c = lerp_color(c, rgb(74, 62, 128), 0.35);
                }
                let cov = (0.75 - d).clamp(0.0, 1.0);
                blend_pixel(buf, x as i32, y as i32, c, cov);
            }
        }
    }

    // Recessed inner screen frame around 720x480 area
    let sx0 = SCREEN_X as f32 - 3.0;
    let sy0 = SCREEN_Y as f32 - 3.0;
    let sx1 = (SCREEN_X + SCREEN_W * SCREEN_SCALE) as f32 + 3.0;
    let sy1 = (SCREEN_Y + SCREEN_H * SCREEN_SCALE) as f32 + 3.0;
    fill_rounded_rect(buf, sx0, sy0, sx1, sy1, 4.0, rgb(6, 6, 12), 1.0);
}

fn blit_sized_screen(buf: &mut [u32], frame_argb: &[u32], frame_w: usize, frame_h: usize) {
    let bezel_w = SCREEN_W * SCREEN_SCALE;
    let bezel_h = SCREEN_H * SCREEN_SCALE;

    for dy in 0..bezel_h {
        let dst_row = (SCREEN_Y + dy) * WIN_W + SCREEN_X;
        buf[dst_row..dst_row + bezel_w].fill(0x0000_0000);
    }

    if frame_w == 0 || frame_h == 0 || frame_argb.len() < frame_w * frame_h {
        return;
    }

    let (dst_w, dst_h) = if frame_w * bezel_h >= bezel_w * frame_h {
        (bezel_w, (bezel_w * frame_h) / frame_w)
    } else {
        ((bezel_h * frame_w) / frame_h, bezel_h)
    };
    if dst_w == 0 || dst_h == 0 {
        return;
    }

    let x_off = (bezel_w - dst_w) / 2;
    let y_off = (bezel_h - dst_h) / 2;

    for dy in 0..dst_h {
        let sy = (dy * frame_h) / dst_h;
        let src_row = &frame_argb[sy * frame_w..(sy + 1) * frame_w];
        let dst_row = (SCREEN_Y + y_off + dy) * WIN_W + SCREEN_X + x_off;
        for dx in 0..dst_w {
            let sx = (dx * frame_w) / dst_w;
            buf[dst_row + dx] = src_row[sx] & 0x00FF_FFFF;
        }
    }
}

fn draw_power_led(buf: &mut [u32], cx: i32, cy: i32) {
    let fcx = cx as f32;
    let fcy = cy as f32;
    // Soft green halo
    draw_radial_glow(buf, fcx, fcy, 22.0, rgb(40, 255, 130), 0.45);
    // Dark bezel ring
    draw_circle_filled(buf, fcx, fcy, 8.0, rgb(18, 12, 38), 1.0);
    // Bright green LED body
    draw_circle_filled(buf, fcx, fcy, 5.5, rgb(42, 240, 118), 1.0);
    // Hot specular core
    draw_circle_filled(buf, fcx - 1.5, fcy - 1.5, 2.2, rgb(195, 255, 220), 0.95);

    // "PWR" label next to the LED
    draw_text(buf, cx + 16, cy - 7, "PWR", 2, rgb(210, 200, 245));
}

fn draw_dpad(buf: &mut [u32], cx: i32, cy: i32, pad_mask: u32) {
    let fcx = cx as f32;
    let fcy = cy as f32;

    // Circular recessed well
    draw_circle_filled(buf, fcx, fcy, 58.0, rgb(24, 15, 56), 1.0);
    draw_circle_filled(buf, fcx, fcy, 55.0, rgb(32, 20, 70), 1.0);

    let idle_fill = rgb(44, 42, 62);
    let idle_hi = rgb(78, 74, 104);
    let idle_lo = rgb(22, 20, 34);

    let glow_gold = rgb(255, 216, 77);
    let glow_cyan = rgb(77, 232, 255);

    let arm_half = 16;
    let arm_len = 48;

    // Glow halos behind active arms
    if (pad_mask & PAD_UP) != 0 {
        draw_radial_glow(buf, fcx, fcy - 32.0, 26.0, glow_cyan, 0.55);
    }
    if (pad_mask & PAD_DOWN) != 0 {
        draw_radial_glow(buf, fcx, fcy + 32.0, 26.0, glow_cyan, 0.55);
    }
    if (pad_mask & PAD_LEFT) != 0 {
        draw_radial_glow(buf, fcx - 32.0, fcy, 26.0, glow_cyan, 0.55);
    }
    if (pad_mask & PAD_RIGHT) != 0 {
        draw_radial_glow(buf, fcx + 32.0, fcy, 26.0, glow_cyan, 0.55);
    }

    // Center hub
    fill_rounded_rect(
        buf,
        (cx - arm_half) as f32,
        (cy - arm_half) as f32,
        (cx + arm_half) as f32,
        (cy + arm_half) as f32,
        2.0,
        idle_fill,
        1.0,
    );

    // Helper closure for each D-pad arm
    let mut draw_arm = |x0: i32, y0: i32, x1: i32, y1: i32, active: bool| {
        let base = if active { glow_gold } else { idle_fill };
        let rim = if active { glow_cyan } else { idle_lo };
        fill_rounded_rect(buf, x0 as f32 - 1.0, y0 as f32 - 1.0, x1 as f32 + 1.0, y1 as f32 + 1.0, 4.0, rim, 1.0);
        fill_rounded_rect(buf, x0 as f32, y0 as f32, x1 as f32, y1 as f32, 3.0, base, 1.0);
        if !active {
            // Subtle top highlight
            fill_rounded_rect(buf, x0 as f32 + 2.0, y0 as f32 + 1.0, x1 as f32 - 2.0, y0 as f32 + 3.0, 1.0, idle_hi, 0.7);
        }
    };

    // Up, Down, Left, Right arms
    draw_arm(cx - arm_half, cy - arm_len, cx + arm_half, cy - arm_half + 2, (pad_mask & PAD_UP) != 0);
    draw_arm(cx - arm_half, cy + arm_half - 2, cx + arm_half, cy + arm_len, (pad_mask & PAD_DOWN) != 0);
    draw_arm(cx - arm_len, cy - arm_half, cx - arm_half + 2, cy + arm_half, (pad_mask & PAD_LEFT) != 0);
    draw_arm(cx + arm_half - 2, cy - arm_half, cx + arm_len, cy + arm_half, (pad_mask & PAD_RIGHT) != 0);

    // Re-draw center hub cleanly over arm joins + concave thumb dish
    fill_rounded_rect(
        buf,
        (cx - arm_half + 1) as f32,
        (cy - arm_half + 1) as f32,
        (cx + arm_half - 1) as f32,
        (cy + arm_half - 1) as f32,
        2.0,
        idle_fill,
        1.0,
    );
    draw_circle_filled(buf, fcx, fcy, 10.0, rgb(32, 30, 46), 1.0);
    draw_circle_filled(buf, fcx, fcy + 1.0, 8.5, rgb(38, 36, 54), 1.0);

    // Directional arrows on each arm
    let arrow_idle = rgb(120, 116, 152);
    let arrow_on = rgb(24, 24, 40);
    draw_triangle_dir(buf, cx, cy - 34, 7, 0, if (pad_mask & PAD_UP) != 0 { arrow_on } else { arrow_idle });
    draw_triangle_dir(buf, cx, cy + 34, 7, 1, if (pad_mask & PAD_DOWN) != 0 { arrow_on } else { arrow_idle });
    draw_triangle_dir(buf, cx - 34, cy, 7, 2, if (pad_mask & PAD_LEFT) != 0 { arrow_on } else { arrow_idle });
    draw_triangle_dir(buf, cx + 34, cy, 7, 3, if (pad_mask & PAD_RIGHT) != 0 { arrow_on } else { arrow_idle });
}

/// dir: 0=up, 1=down, 2=left, 3=right
fn draw_triangle_dir(buf: &mut [u32], cx: i32, cy: i32, size: i32, dir: u8, color: u32) {
    for dy in -size..=size {
        for dx in -size..=size {
            let inside = match dir {
                0 => dy >= -size / 2 && dy <= size / 2 && dx.abs() <= (dy + size / 2),
                1 => dy >= -size / 2 && dy <= size / 2 && dx.abs() <= (size / 2 - dy),
                2 => dx >= -size / 2 && dx <= size / 2 && dy.abs() <= (dx + size / 2),
                _ => dx >= -size / 2 && dx <= size / 2 && dy.abs() <= (size / 2 - dx),
            };
            if inside {
                blend_pixel(buf, cx + dx, cy + dy, color, 1.0);
            }
        }
    }
}

fn draw_left_grip_lines(buf: &mut [u32]) {
    for i in 0..4 {
        let y = 426.0 + i as f32 * 14.0;
        fill_rounded_rect(buf, 34.0, y, 112.0, y + 5.0, 2.5, rgb(22, 13, 52), 0.9);
        fill_rounded_rect(buf, 35.0, y + 4.0, 111.0, y + 6.0, 1.0, rgb(86, 62, 152), 0.35);
    }
}

fn draw_action_button(
    buf: &mut [u32],
    cx: i32,
    cy: i32,
    radius: f32,
    label: &str,
    active: bool,
) {
    let fcx = cx as f32;
    let fcy = cy as f32;

    if active {
        draw_radial_glow(buf, fcx, fcy, radius + 18.0, rgb(255, 196, 64), 0.7);
    }

    // Recessed bezel ring
    draw_circle_filled(buf, fcx, fcy, radius + 4.0, rgb(22, 13, 52), 1.0);

    let (body_top, body_bot, rim_hi, text_col) = if active {
        (rgb(255, 224, 96), rgb(255, 114, 68), rgb(255, 248, 190), rgb(44, 18, 28))
    } else {
        (rgb(198, 42, 108), rgb(134, 20, 68), rgb(236, 108, 162), rgb(255, 228, 240))
    };

    let min_x = ((fcx - radius).floor() as i32 - 1).max(0);
    let max_x = ((fcx + radius).ceil() as i32 + 1).min(WIN_W as i32 - 1);
    let min_y = ((fcy - radius).floor() as i32 - 1).max(0);
    let max_y = ((fcy + radius).ceil() as i32 + 1).min(WIN_H as i32 - 1);

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let dx = x as f32 + 0.5 - fcx;
            let dy = y as f32 + 0.5 - fcy;
            let d = (dx * dx + dy * dy).sqrt() - radius;
            if d < 0.75 {
                let vt = ((dy + radius) / (2.0 * radius)).clamp(0.0, 1.0);
                let mut c = lerp_color(body_top, body_bot, vt);
                // Top-left specular arc
                if d > -3.5 && dy < 0.0 {
                    c = lerp_color(c, rim_hi, 0.45);
                }
                let cov = (0.75 - d).clamp(0.0, 1.0);
                blend_pixel(buf, x, y, c, cov);
            }
        }
    }

    // Center 2x letter (5*2 = 10px wide, 7*2 = 14px tall)
    draw_text(buf, cx - 5, cy - 7, label, 2, text_col);
}

fn draw_speaker_grille(buf: &mut [u32], x0: i32, y0: i32) {
    // 5 angled capsule slots
    for i in 0..5 {
        let sx = x0 + i * 18;
        let sy = y0 + (i % 2) * 3;
        draw_angled_slot(buf, sx, sy, 28, 6);
    }
}

fn draw_angled_slot(buf: &mut [u32], x0: i32, y0: i32, len: i32, thickness: i32) {
    let x1 = x0 + len / 2;
    let y1 = y0 + len;
    let half_t = thickness as f32 * 0.5;
    let ax = x0 as f32;
    let ay = y0 as f32;
    let bx = x1 as f32;
    let by = y1 as f32;
    let abx = bx - ax;
    let aby = by - ay;
    let ab_len2 = abx * abx + aby * aby;

    let min_x = (x0 - thickness - 2).max(0);
    let max_x = (x1 + thickness + 2).min(WIN_W as i32 - 1);
    let min_y = (y0 - thickness - 2).max(0);
    let max_y = (y1 + thickness + 2).min(WIN_H as i32 - 1);

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let t = (((px - ax) * abx + (py - ay) * aby) / ab_len2).clamp(0.0, 1.0);
            let proj_x = ax + abx * t;
            let proj_y = ay + aby * t;
            let dist = ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt() - half_t;
            if dist < 0.75 {
                let cov = (0.75 - dist).clamp(0.0, 1.0);
                blend_pixel(buf, x, y, rgb(12, 8, 28), cov);
            } else if dist < 2.0 && py > proj_y {
                blend_pixel(buf, x, y, rgb(92, 68, 160), 0.35);
            }
        }
    }
}

fn draw_pill_button(
    buf: &mut [u32],
    cx: i32,
    cy: i32,
    w: i32,
    h: i32,
    label: &str,
    active: bool,
) {
    let x0 = (cx - w / 2) as f32;
    let y0 = (cy - h / 2) as f32;
    let x1 = (cx + w / 2) as f32;
    let y1 = (cy + h / 2) as f32;
    let r = h as f32 * 0.5;

    if active {
        draw_radial_glow(buf, cx as f32, cy as f32, w as f32 * 0.75, rgb(110, 255, 128), 0.55);
    }

    // Recessed slot
    fill_rounded_rect(buf, x0 - 2.0, y0 - 2.0, x1 + 2.0, y1 + 2.0, r + 2.0, rgb(8, 8, 16), 1.0);

    let (fill, hi, lbl_col) = if active {
        (rgb(96, 248, 124), rgb(255, 224, 96), rgb(255, 232, 110))
    } else {
        (rgb(64, 66, 92), rgb(96, 98, 130), rgb(156, 152, 190))
    };

    fill_rounded_rect(buf, x0, y0, x1, y1, r, fill, 1.0);
    fill_rounded_rect(buf, x0 + 3.0, y0 + 2.0, x1 - 3.0, y0 + 4.5, 1.5, hi, 0.75);

    let text_w = label.len() as i32 * 6 - 1;
    draw_text(buf, cx - text_w / 2, cy + h / 2 + 5, label, 1, lbl_col);
}

fn draw_chiquitoboy_logo(buf: &mut [u32], cx: i32, y: i32) {
    let text = "ChiquitoBoy";
    let scale = 3;
    let char_step = 6 * scale;
    let total_w = text.len() as i32 * char_step - scale;
    let x0 = cx - total_w / 2;

    // Drop shadow
    draw_text(buf, x0 + 2, y + 2, text, scale, rgb(6, 5, 14));

    // Gold-to-purple vertical gradient per pixel row of the 5x7 font
    let row_colors = [
        rgb(255, 240, 120), // row 0: bright gold
        rgb(255, 214, 72),  // row 1: gold
        rgb(255, 168, 60),  // row 2: warm amber
        rgb(246, 114, 118), // row 3: coral-pink
        rgb(218, 76, 168),  // row 4: magenta
        rgb(172, 74, 218),  // row 5: violet
        rgb(126, 72, 232),  // row 6: deep purple
    ];

    for (ci, ch) in text.chars().enumerate() {
        let glyph = glyph_5x7(ch);
        let gx = x0 + ci as i32 * char_step;
        for (row, &bits) in glyph.iter().enumerate() {
            let color = row_colors[row];
            for col in 0..5 {
                if (bits & (1 << (4 - col))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            blend_pixel(buf, gx + col * scale + sx, y + row as i32 * scale + sy, color, 1.0);
                        }
                    }
                }
            }
        }
    }
}

fn draw_debug_hud(buf: &mut [u32], dbg: &DebugInfo) {
    // Sleek dark telemetry bar at y: 4..34
    fill_rounded_rect(buf, 28.0, 4.0, 1012.0, 34.0, 7.0, rgb(12, 10, 24), 0.92);
    // Subtle top/bottom highlight border
    fill_rounded_rect(buf, 29.0, 4.0, 1011.0, 5.5, 1.0, rgb(92, 68, 168), 0.65);
    fill_rounded_rect(buf, 29.0, 32.5, 1011.0, 34.0, 1.0, rgb(56, 40, 108), 0.65);

    let segments = [
        (format!("FPS:{:4.1}", dbg.fps), rgb(88, 248, 152)),
        (format!("PC:{:08X}", dbg.pc), rgb(255, 216, 77)),
        (format!("CYC:{}", dbg.cycles_frame), rgb(224, 228, 248)),
        (format!("FRM:{}", dbg.frame_count), rgb(200, 210, 240)),
        (format!("$v0:{:08X}", dbg.regs[2]), rgb(118, 222, 255)),
        (format!("$a0:{:08X}", dbg.regs[4]), rgb(118, 222, 255)),
        (format!("$sp:{:08X}", dbg.regs[29]), rgb(180, 172, 255)),
        (format!("$ra:{:08X}", dbg.regs[31]), rgb(180, 172, 255)),
        (
            format!("PAD:{:02X}", dbg.pad_mask & 0xFF),
            if dbg.pad_mask != 0 {
                rgb(255, 216, 77)
            } else {
                rgb(156, 152, 186)
            },
        ),
    ];

    let total_chars: usize = segments.iter().map(|(s, _)| s.len()).sum::<usize>() + (segments.len() - 1) * 2;
    let total_w = total_chars as i32 * 6 - 1;
    let mut cursor_x = (WIN_W as i32 - total_w) / 2;
    let text_y = 16;

    for (idx, (text, color)) in segments.iter().enumerate() {
        draw_text(buf, cursor_x, text_y, text, 1, *color);
        cursor_x += text.len() as i32 * 6;
        if idx + 1 < segments.len() {
            cursor_x += 12; // 2-space gap between telemetry fields
        }
    }
}

fn draw_text(buf: &mut [u32], x: i32, y: i32, text: &str, scale: i32, color: u32) {
    let step = 6 * scale;
    for (i, ch) in text.chars().enumerate() {
        let glyph = glyph_5x7(ch);
        let gx = x + i as i32 * step;
        for (row, &bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits & (1 << (4 - col))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            blend_pixel(
                                buf,
                                gx + col * scale + sx,
                                y + row as i32 * scale + sy,
                                color,
                                1.0,
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Duration of the ChiquitoBoy boot splash screen in frames (2.0s @ 60 FPS).
pub const BOOT_SPLASH_FRAMES: u32 = 120;

const SPLASH_PNG_BYTES: &[u8] = include_bytes!("../assets/chiquito_splash.png");

fn decoded_splash_image() -> &'static (usize, usize, Vec<u32>) {
    static IMG: OnceLock<(usize, usize, Vec<u32>)> = OnceLock::new();
    IMG.get_or_init(|| {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(SPLASH_PNG_BYTES));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let Ok(mut reader) = decoder.read_info() else {
            return (0, 0, Vec::new());
        };
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let Ok(info) = reader.next_frame(&mut buf) else {
            return (0, 0, Vec::new());
        };
        let w = info.width as usize;
        let h = info.height as usize;
        let raw = &buf[..info.buffer_size()];
        let mut pixels = Vec::with_capacity(w * h);
        match info.color_type {
            png::ColorType::Rgba => {
                for chunk in raw.chunks_exact(4) {
                    pixels.push(rgb(chunk[0], chunk[1], chunk[2]));
                }
            }
            png::ColorType::Rgb => {
                for chunk in raw.chunks_exact(3) {
                    pixels.push(rgb(chunk[0], chunk[1], chunk[2]));
                }
            }
            png::ColorType::GrayscaleAlpha => {
                for chunk in raw.chunks_exact(2) {
                    pixels.push(rgb(chunk[0], chunk[0], chunk[0]));
                }
            }
            png::ColorType::Grayscale => {
                for &g in raw {
                    pixels.push(rgb(g, g, g));
                }
            }
            _ => {}
        }
        (w, h, pixels)
    })
}

fn draw_text_screen(
    screen: &mut [u32],
    x: i32,
    y: i32,
    text: &str,
    scale: i32,
    color: u32,
) {
    let step = 6 * scale;
    for (i, ch) in text.chars().enumerate() {
        let glyph = glyph_5x7(ch);
        let gx = x + i as i32 * step;
        for (row, &bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits & (1 << (4 - col))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = gx + col * scale + sx;
                            let py = y + row as i32 * scale + sy;
                            if px >= 0 && px < SCREEN_W as i32 && py >= 0 && py < SCREEN_H as i32 {
                                screen[py as usize * SCREEN_W + px as usize] = color;
                            }
                        }
                    }
                }
            }
        }
    }
}

fn draw_text_screen_centered(screen: &mut [u32], y: i32, text: &str, scale: i32, color: u32) {
    let w = (text.chars().count() as i32 * 6 - 1).max(0) * scale;
    let x = (SCREEN_W as i32 - w) / 2;
    draw_text_screen(screen, x, y, text, scale, color);
}

/// Renders the standby screen (240x160) when ChiquitoBoy is opened without a cartridge.
pub fn render_standby_screen(screen_argb: &mut [u32], frame: u32, status_msg: Option<&str>) {
    if screen_argb.len() < SCREEN_W * SCREEN_H {
        return;
    }

    // Deep gothic purple-black background with subtle retro scanlines
    for y in 0..SCREEN_H {
        let base = if y % 2 == 0 {
            rgb(17, 12, 24)
        } else {
            rgb(21, 15, 30)
        };
        let row = &mut screen_argb[y * SCREEN_W..(y + 1) * SCREEN_W];
        row.fill(base);
    }

    // Subtle decorative frame
    let border = rgb(95, 70, 140);
    for x in 10..(SCREEN_W - 10) {
        screen_argb[10 * SCREEN_W + x] = border;
        screen_argb[(SCREEN_H - 11) * SCREEN_W + x] = border;
    }
    for y in 10..(SCREEN_H - 10) {
        screen_argb[y * SCREEN_W + 10] = border;
        screen_argb[y * SCREEN_W + (SCREEN_W - 11)] = border;
    }

    // Centered ChiquitoBoy title with shadow
    draw_text_screen_centered(screen_argb, 35, "ChiquitoBoy", 2, rgb(12, 8, 18));
    draw_text_screen_centered(screen_argb, 34, "ChiquitoBoy", 2, rgb(250, 214, 92));
    draw_text_screen_centered(screen_argb, 56, "CHPU 32-BIT HANDHELD", 1, rgb(156, 138, 196));

    // Cartridge prompt
    draw_text_screen_centered(screen_argb, 86, "SIN CARTUCHO", 1, rgb(225, 220, 238));
    if (frame / 28) % 2 == 0 {
        draw_text_screen_centered(
            screen_argb,
            104,
            "JUEGO -> CARGAR... (CTRL+O)",
            1,
            rgb(110, 235, 255),
        );
    }

    if let Some(msg) = status_msg {
        let short: String = msg.chars().take(34).collect();
        draw_text_screen_centered(screen_argb, 130, &short, 1, rgb(255, 110, 120));
    } else {
        draw_text_screen_centered(screen_argb, 132, "FORMATO .CHB", 1, rgb(120, 108, 148));
    }
}

/// Renders the Game Boy-style boot splash screen (240x160):
/// Chiquito portrait above + gleaming "ChiquitoBoy" logo below.
pub fn render_boot_splash(screen_argb: &mut [u32], frame: u32) {
    if screen_argb.len() < SCREEN_W * SCREEN_H {
        return;
    }

    let bg = rgb(17, 12, 20);
    screen_argb[..SCREEN_W * SCREEN_H].fill(bg);

    // Smooth fade-in (frames 0..24) and gentle fade-out (last 12 frames)
    let fade_in = (frame as f32 / 24.0).clamp(0.0, 1.0);
    let fade_out = if frame + 12 >= BOOT_SPLASH_FRAMES {
        ((BOOT_SPLASH_FRAMES.saturating_sub(frame)) as f32 / 12.0).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let alpha = fade_in * fade_out;

    // 1. Portrait of Chiquito centered in upper area
    let (img_w, img_h, pixels) = decoded_splash_image();
    if *img_w > 0 && *img_h > 0 {
        let ox = (SCREEN_W as i32 - *img_w as i32) / 2;
        let oy = 4i32;
        for y in 0..*img_h {
            let dy = oy + y as i32;
            if dy < 0 || dy >= SCREEN_H as i32 {
                continue;
            }
            for x in 0..*img_w {
                let dx = ox + x as i32;
                if dx < 0 || dx >= SCREEN_W as i32 {
                    continue;
                }
                let src = pixels[y * *img_w + x];
                screen_argb[dy as usize * SCREEN_W + dx as usize] = lerp_color(bg, src, alpha);
            }
        }
    }

    // 2. "ChiquitoBoy" logo below the portrait with retro drop-in & golden shine
    let drop_progress = ((frame as f32 - 8.0) / 22.0).clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - drop_progress) * (1.0 - drop_progress);
    let logo_y = (138.0 - 20.0 * eased).round() as i32; // settles at y = 118

    let logo = "ChiquitoBoy";
    let scale = 2i32;
    let total_w = (logo.chars().count() as i32 * 6 - 1) * scale;
    let start_x = (SCREEN_W as i32 - total_w) / 2;

    // Shadow
    draw_text_screen(
        screen_argb,
        start_x + 1,
        logo_y + 2,
        logo,
        scale,
        lerp_color(bg, rgb(8, 5, 14), alpha),
    );

    // Shine sweep across letters between frames 38..78
    let shine_x = start_x - 24 + ((frame as i32 - 36).max(0) * 5);
    for (i, ch) in logo.chars().enumerate() {
        let glyph = glyph_5x7(ch);
        let gx = start_x + i as i32 * 6 * scale;
        let base_col = lerp_color(
            rgb(255, 224, 96),
            rgb(212, 134, 255),
            i as f32 / (logo.len().saturating_sub(1).max(1)) as f32,
        );
        for (row, &bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits & (1 << (4 - col))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = gx + col * scale + sx;
                            let py = logo_y + row as i32 * scale + sy;
                            if px >= 0 && px < SCREEN_W as i32 && py >= 0 && py < SCREEN_H as i32 {
                                let dist = (px - shine_x).abs();
                                let col_lit = if frame >= 36 && frame <= 84 && dist < 10 {
                                    lerp_color(base_col, rgb(255, 255, 255), 1.0 - dist as f32 / 10.0)
                                } else {
                                    base_col
                                };
                                screen_argb[py as usize * SCREEN_W + px as usize] =
                                    lerp_color(bg, col_lit, alpha);
                            }
                        }
                    }
                }
            }
        }
    }

    if frame >= 24 {
        let sub_col = lerp_color(bg, rgb(170, 155, 210), alpha);
        draw_text_screen_centered(screen_argb, 140, "32-BIT CHPU SYSTEM", 1, sub_col);
    }
}
