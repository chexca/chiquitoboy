use crate::cartridge::Sprite;

pub const SCREEN_W: usize = 240;
pub const SCREEN_H: usize = 160;
pub const HIRES_W: usize = 480;
pub const HIRES_H: usize = 270;
pub const OAM_COUNT: usize = 64;
pub const TILEMAP_W: usize = 32;
pub const TILEMAP_H: usize = 16;

const FLAG_VISIBLE: u32 = 1 << 0;
const FLAG_FLIP_X: u32 = 1 << 1;
const FLAG_FLIP_Y: u32 = 1 << 2;
const FLAG_FLASH_WHITE: u32 = 1 << 3;
const FLAG_PRIORITY_BACK: u32 = 1 << 4;

const CTRL_TILEMAP: u32 = 1 << 0;
const CTRL_OAM: u32 = 1 << 1;
const CTRL_FB: u32 = 1 << 2;

#[derive(Debug, Clone, Copy, Default)]
pub struct OamEntry {
    pub sprite_id: u32,
    pub x: i32,
    pub y: i32,
    pub flags: u32,
}

pub struct Ppu {
    pub ctrl: u32,
    pub bg_color: u8,
    pub scroll_x: i32,
    pub scroll_y: i32,
    pub rect_x: i32,
    pub rect_y: i32,
    pub rect_w: i32,
    pub rect_h: i32,
    pub oam: [OamEntry; OAM_COUNT],
    pub tilemap: [u32; TILEMAP_W * TILEMAP_H],
    pub fb: Vec<u8>,
    pub palette: [[u8; 4]; 256],
    pub sprites: Vec<Sprite>,
    pub gfx_mode: u32,
    pub gfx_args: [i32; 9],
    pub canvas_480: Vec<u32>,
    pub text_capture: bool,
    pub text_buf: Vec<u8>,
    pub text_x: i32,
    pub text_y: i32,
    pub text_scale: i32,
    pub text_rgb: u32,
}

impl Ppu {
    /// Creates a new PPU with all three layers enabled (`ctrl = 0x7`) and a blank framebuffer.
    pub fn new(palette: [[u8; 4]; 256], sprites: Vec<Sprite>) -> Self {
        Self {
            ctrl: 0x7,
            bg_color: 0,
            scroll_x: 0,
            scroll_y: 0,
            rect_x: 0,
            rect_y: 0,
            rect_w: 0,
            rect_h: 0,
            oam: [OamEntry::default(); OAM_COUNT],
            tilemap: [0; TILEMAP_W * TILEMAP_H],
            fb: vec![0; SCREEN_W * SCREEN_H],
            palette,
            sprites,
            gfx_mode: 0,
            gfx_args: [0; 9],
            canvas_480: vec![0; HIRES_W * HIRES_H],
            text_capture: false,
            text_buf: Vec::new(),
            text_x: 0,
            text_y: 0,
            text_scale: 1,
            text_rgb: 0,
        }
    }

    #[inline]
    pub fn is_hires(&self) -> bool {
        self.gfx_mode == 1
    }

    pub fn active_frame<'a>(&'a self, classic_buf: &'a [u32]) -> (&'a [u32], usize, usize) {
        if self.is_hires() {
            (&self.canvas_480, HIRES_W, HIRES_H)
        } else {
            (classic_buf, SCREEN_W, SCREEN_H)
        }
    }

    /// Executes a Direct 2D 480x270 graphics command using `gfx_args`.
    pub fn exec_gfx_cmd(&mut self, cmd: u32) {
        match cmd {
            // CLEAR_RGB(r, g, b)
            1 => {
                let r = self.gfx_args[0].clamp(0, 255) as u32;
                let g = self.gfx_args[1].clamp(0, 255) as u32;
                let b = self.gfx_args[2].clamp(0, 255) as u32;
                self.canvas_480.fill((r << 16) | (g << 8) | b);
            }
            // FILL_RECT_RGBA(x, y, w, h, r, g, b, a)
            2 => {
                let x = self.gfx_args[0];
                let y = self.gfx_args[1];
                let w = self.gfx_args[2];
                let h = self.gfx_args[3];
                if w <= 0 || h <= 0 {
                    return;
                }
                let a = self.gfx_args[7].clamp(0, 255) as u32;
                if a == 0 {
                    return;
                }
                let x0 = x.max(0);
                let y0 = y.max(0);
                let x1 = x.saturating_add(w).min(HIRES_W as i32);
                let y1 = y.saturating_add(h).min(HIRES_H as i32);
                if x0 >= x1 || y0 >= y1 {
                    return;
                }
                let sr = self.gfx_args[4].clamp(0, 255) as u32;
                let sg = self.gfx_args[5].clamp(0, 255) as u32;
                let sb = self.gfx_args[6].clamp(0, 255) as u32;
                let ux0 = x0 as usize;
                let ux1 = x1 as usize;
                if a == 255 {
                    let color = (sr << 16) | (sg << 8) | sb;
                    for py in y0..y1 {
                        let row = (py as usize) * HIRES_W;
                        self.canvas_480[row + ux0..row + ux1].fill(color);
                    }
                } else {
                    let inv_a = 255 - a;
                    for py in y0..y1 {
                        let row = (py as usize) * HIRES_W;
                        for px in ux0..ux1 {
                            let dst = self.canvas_480[row + px];
                            let dr = (dst >> 16) & 0xFF;
                            let dg = (dst >> 8) & 0xFF;
                            let db = dst & 0xFF;
                            let r = (dr * inv_a + sr * a + 127) / 255;
                            let g = (dg * inv_a + sg * a + 127) / 255;
                            let b = (db * inv_a + sb * a + 127) / 255;
                            self.canvas_480[row + px] = (r << 16) | (g << 8) | b;
                        }
                    }
                }
            }
            // DRAW_SPRITE_SUBRECT(id, sx, sy, sw, sh, dx, dy, flip_x, flash)
            3 => {
                let id = self.gfx_args[0];
                if id < 0 {
                    return;
                }
                let Some(sprite) = self.sprites.get(id as usize) else {
                    return;
                };
                let sx = self.gfx_args[1];
                let sy = self.gfx_args[2];
                let sw = self.gfx_args[3];
                let sh = self.gfx_args[4];
                let dx = self.gfx_args[5];
                let dy = self.gfx_args[6];
                let flip_x = self.gfx_args[7] != 0;
                let flash = self.gfx_args[8] != 0;

                let spr_w = sprite.width as i32;
                let spr_h = sprite.height as i32;
                if sw <= 0 || sh <= 0 || spr_w <= 0 || spr_h <= 0 {
                    return;
                }
                if sprite.pixels.len() < (spr_w as usize) * (spr_h as usize) {
                    return;
                }

                let x0 = dx.max(0);
                let y0 = dy.max(0);
                let x1 = dx.saturating_add(sw).min(HIRES_W as i32);
                let y1 = dy.saturating_add(sh).min(HIRES_H as i32);
                if x0 >= x1 || y0 >= y1 {
                    return;
                }

                let stride = spr_w as usize;
                for py in y0..y1 {
                    let src_y = sy + (py - dy);
                    if src_y < 0 || src_y >= spr_h {
                        continue;
                    }
                    let src_row = (src_y as usize) * stride;
                    let dst_row = (py as usize) * HIRES_W;
                    for px in x0..x1 {
                        let lx = px - dx;
                        let src_x = if flip_x { sx + (sw - 1 - lx) } else { sx + lx };
                        if src_x < 0 || src_x >= spr_w {
                            continue;
                        }
                        let px_idx = sprite.pixels[src_row + (src_x as usize)];
                        if px_idx == 0 {
                            continue;
                        }
                        let [r, g, b, a] = self.palette[px_idx as usize];
                        if a < 128 {
                            continue;
                        }
                        self.canvas_480[dst_row + (px as usize)] = if flash {
                            0x00FF_FFFF
                        } else {
                            ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
                        };
                    }
                }
            }
            // TEXT_BEGIN(x, y, scale, r, g, b)
            4 => {
                self.text_capture = true;
                self.text_buf.clear();
                self.text_x = self.gfx_args[0];
                self.text_y = self.gfx_args[1];
                self.text_scale = self.gfx_args[2].max(1);
                let r = self.gfx_args[3].clamp(0, 255) as u32;
                let g = self.gfx_args[4].clamp(0, 255) as u32;
                let b = self.gfx_args[5].clamp(0, 255) as u32;
                self.text_rgb = (r << 16) | (g << 8) | b;
            }
            _ => {}
        }
    }

    /// Captures UART bytes when `TEXT_BEGIN` is active and renders on `'\n'`.
    pub fn push_text_byte(&mut self, byte: u8) -> bool {
        if !self.text_capture {
            return false;
        }
        if byte == b'\n' {
            let decoded = String::from_utf8_lossy(&self.text_buf);
            let step = 6 * self.text_scale;
            let mut col_idx = 0i32;
            for ch in decoded.chars() {
                if ch == '\r' {
                    continue;
                }
                let glyph = glyph_5x7(ch);
                let gx = self.text_x + col_idx * step;
                for (row, &bits) in glyph.iter().enumerate() {
                    for col in 0..5 {
                        if (bits & (1 << (4 - col))) != 0 {
                            for sy in 0..self.text_scale {
                                let py = self.text_y + (row as i32) * self.text_scale + sy;
                                if py < 0 || py >= HIRES_H as i32 {
                                    continue;
                                }
                                let dst_row = (py as usize) * HIRES_W;
                                for sx in 0..self.text_scale {
                                    let px = gx + col * self.text_scale + sx;
                                    if px >= 0 && px < HIRES_W as i32 {
                                        self.canvas_480[dst_row + (px as usize)] = self.text_rgb;
                                    }
                                }
                            }
                        }
                    }
                }
                col_idx += 1;
            }
            self.text_buf.clear();
            self.text_capture = false;
            return true;
        }
        self.text_buf.push(byte);
        true
    }

    /// Fills the entire 240x160 framebuffer overlay with the given palette index.
    pub fn clear_fb(&mut self, color: u8) {
        self.fb.fill(color);
    }

    /// Fills the hardware rectangle `(rect_x, rect_y, rect_w, rect_h)` in the framebuffer,
    /// clamping safely to screen bounds `[0..240, 0..160]`.
    pub fn fill_rect(&mut self, color: u8) {
        if self.rect_w <= 0 || self.rect_h <= 0 {
            return;
        }
        let x0 = self.rect_x.max(0);
        let y0 = self.rect_y.max(0);
        let x1 = self.rect_x.saturating_add(self.rect_w).min(SCREEN_W as i32);
        let y1 = self.rect_y.saturating_add(self.rect_h).min(SCREEN_H as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let ux0 = x0 as usize;
        let ux1 = x1 as usize;
        for y in y0..y1 {
            let row = (y as usize) * SCREEN_W;
            self.fb[row + ux0..row + ux1].fill(color);
        }
    }

    #[inline]
    fn palette_argb(&self, idx: u8) -> u32 {
        let [r, g, b, _] = self.palette[idx as usize];
        ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
    }

    fn draw_sprite(
        &self,
        out: &mut [u32],
        sprite_idx: usize,
        dst_x: i32,
        dst_y: i32,
        flip_x: bool,
        flip_y: bool,
        flash_white: bool,
    ) {
        let Some(sprite) = self.sprites.get(sprite_idx) else {
            return;
        };
        let sw = sprite.width as i32;
        let sh = sprite.height as i32;
        if sw <= 0 || sh <= 0 {
            return;
        }
        if sprite.pixels.len() < (sw as usize) * (sh as usize) {
            return;
        }

        let x0 = dst_x.max(0);
        let y0 = dst_y.max(0);
        let x1 = dst_x.saturating_add(sw).min(SCREEN_W as i32);
        let y1 = dst_y.saturating_add(sh).min(SCREEN_H as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        let stride = sprite.width as usize;
        for sy in y0..y1 {
            let ly = sy - dst_y;
            let src_y = if flip_y { sh - 1 - ly } else { ly } as usize;
            let src_row = src_y * stride;
            let dst_row = (sy as usize) * SCREEN_W;

            for sx in x0..x1 {
                let lx = sx - dst_x;
                let src_x = if flip_x { sw - 1 - lx } else { lx } as usize;
                let idx = sprite.pixels[src_row + src_x];
                if idx == 0 {
                    continue;
                }
                let [r, g, b, a] = self.palette[idx as usize];
                if a == 0 {
                    continue;
                }
                out[dst_row + (sx as usize)] = if flash_white {
                    0x00FF_FFFF
                } else {
                    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
                };
            }
        }
    }

    fn draw_oam_pass(&self, out: &mut [u32], back_priority: bool) {
        for entry in &self.oam {
            if entry.flags & FLAG_VISIBLE == 0 {
                continue;
            }
            let is_back = entry.flags & FLAG_PRIORITY_BACK != 0;
            if is_back != back_priority {
                continue;
            }
            self.draw_sprite(
                out,
                entry.sprite_id as usize,
                entry.x,
                entry.y,
                entry.flags & FLAG_FLIP_X != 0,
                entry.flags & FLAG_FLIP_Y != 0,
                entry.flags & FLAG_FLASH_WHITE != 0,
            );
        }
    }

    /// Composes all active PPU layers into `out_argb` in `0x00RR_GGBB` format for `minifb`.
    pub fn render(&self, out_argb: &mut [u32]) {
        let out = &mut out_argb[..SCREEN_W * SCREEN_H];

        // 1. Background fill
        out.fill(self.palette_argb(self.bg_color));

        // 2. OAM back-priority sprites
        if self.ctrl & CTRL_OAM != 0 {
            self.draw_oam_pass(out, true);
        }

        // 3. Tilemap (32x16 tiles of 16x16 px)
        if self.ctrl & CTRL_TILEMAP != 0 {
            for ty in 0..TILEMAP_H {
                let py = (ty as i32) * 16 - self.scroll_y;
                let row_offset = ty * TILEMAP_W;
                for tx in 0..TILEMAP_W {
                    let val = self.tilemap[row_offset + tx];
                    if val > 0 {
                        let px = (tx as i32) * 16 - self.scroll_x;
                        self.draw_sprite(out, (val - 1) as usize, px, py, false, false, false);
                    }
                }
            }
        }

        // 4. OAM normal-priority sprites
        if self.ctrl & CTRL_OAM != 0 {
            self.draw_oam_pass(out, false);
        }

        // 5. Framebuffer overlay
        if self.ctrl & CTRL_FB != 0 {
            for (dst, &idx) in out.iter_mut().zip(self.fb.iter()) {
                if idx != 0 {
                    *dst = self.palette_argb(idx);
                }
            }
        }
    }
}

/// Built-in 5x7 bitmap font (5 columns MSB-first, 7 rows), including full ASCII punctuation
/// and Spanish characters (`áéíóúÁÉÍÓÚüÜñÑ¡¿`).
pub fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' | 'Á' | 'À' | 'Â' | 'Ä' => {
            [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001]
        }
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' | 'É' | 'È' | 'Ê' | 'Ë' => {
            [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111]
        }
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' | 'Í' | 'Ì' | 'Î' | 'Ï' => {
            [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110]
        }
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'Ñ' => [0b01110, 0b00000, 0b10001, 0b11001, 0b10101, 0b10011, 0b10001],
        'O' | 'Ó' | 'Ò' | 'Ô' | 'Ö' => {
            [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]
        }
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' | 'Ú' | 'Ù' | 'Û' | 'Ü' => {
            [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]
        }
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],

        'a' => [0b00000, 0b00000, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111],
        'á' | 'à' | 'â' | 'ä' => {
            [0b00010, 0b00100, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111]
        }
        'b' => [0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b11110],
        'c' => [0b00000, 0b00000, 0b01110, 0b10000, 0b10000, 0b10001, 0b01110],
        'd' => [0b00001, 0b00001, 0b01111, 0b10001, 0b10001, 0b10001, 0b01111],
        'e' => [0b00000, 0b00000, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110],
        'é' | 'è' | 'ê' | 'ë' => {
            [0b00010, 0b00100, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110]
        }
        'f' => [0b00110, 0b01001, 0b01000, 0b11100, 0b01000, 0b01000, 0b01000],
        'g' => [0b00000, 0b01111, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110],
        'h' => [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001],
        'i' => [0b00100, 0b00000, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110],
        'í' | 'ì' | 'î' | 'ï' => {
            [0b00010, 0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110]
        }
        'j' => [0b00010, 0b00000, 0b00110, 0b00010, 0b00010, 0b10010, 0b01100],
        'k' => [0b10000, 0b10000, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010],
        'l' => [0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'm' => [0b00000, 0b00000, 0b11010, 0b10101, 0b10101, 0b10001, 0b10001],
        'n' => [0b00000, 0b00000, 0b11110, 0b10001, 0b10001, 0b10001, 0b10001],
        'ñ' => [0b01110, 0b00000, 0b11110, 0b10001, 0b10001, 0b10001, 0b10001],
        'o' => [0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110],
        'ó' | 'ò' | 'ô' | 'ö' => {
            [0b00010, 0b00100, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110]
        }
        'p' => [0b00000, 0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000],
        'q' => [0b00000, 0b01111, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001],
        'r' => [0b00000, 0b00000, 0b10110, 0b11001, 0b10000, 0b10000, 0b10000],
        's' => [0b00000, 0b00000, 0b01111, 0b10000, 0b01110, 0b00001, 0b11110],
        't' => [0b01000, 0b01000, 0b11100, 0b01000, 0b01000, 0b01001, 0b00110],
        'u' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101],
        'ú' | 'ù' | 'û' => [0b00010, 0b00100, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101],
        'ü' => [0b01010, 0b00000, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101],
        'v' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'w' => [0b00000, 0b00000, 0b10001, 0b10001, 0b10101, 0b11011, 0b10001],
        'x' => [0b00000, 0b00000, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001],
        'y' => [0b00000, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        'z' => [0b00000, 0b00000, 0b11111, 0b00010, 0b00100, 0b01000, 0b11111],

        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b10000, 0b11110, 0b00001, 0b00001, 0b11110],
        '6' => [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],

        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        ';' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b01000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b01000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '*' => [0b00000, 0b10101, 0b01110, 0b11111, 0b01110, 0b10101, 0b00000],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '\\' => [0b10000, 0b01000, 0b01000, 0b00100, 0b00010, 0b00010, 0b00001],
        '=' => [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000],
        '$' => [0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100],
        '#' => [0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000],
        '&' => [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101],
        '@' => [0b01110, 0b10001, 0b10111, 0b10101, 0b10111, 0b10000, 0b01110],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        '{' => [0b00110, 0b00100, 0b00100, 0b01000, 0b00100, 0b00100, 0b00110],
        '}' => [0b01100, 0b00100, 0b00100, 0b00010, 0b00100, 0b00100, 0b01100],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '¡' => [0b00100, 0b00000, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        '?' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b00000, 0b00100],
        '¿' => [0b00100, 0b00000, 0b00100, 0b01000, 0b10000, 0b10001, 0b01110],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        '>' => [0b10000, 0b01000, 0b00100, 0b00010, 0b00100, 0b01000, 0b10000],
        '\'' => [0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000],
        '"' => [0b01010, 0b01010, 0b01010, 0b00000, 0b00000, 0b00000, 0b00000],
        '`' => [0b01000, 0b00100, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000],
        '~' => [0b00000, 0b01000, 0b10101, 0b00010, 0b00000, 0b00000, 0b00000],
        '^' => [0b00100, 0b01010, 0b10001, 0b00000, 0b00000, 0b00000, 0b00000],
        '|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        ' ' => [0b00000; 7],
        _ => [0b00000; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hires_gfx_commands_and_text_capture() {
        let mut palette = [[0u8; 4]; 256];
        palette[1] = [0x11, 0x22, 0x33, 255];
        palette[2] = [0xAA, 0xBB, 0xCC, 100]; // alpha < 128 -> skipped
        let sprite = Sprite {
            width: 3,
            height: 2,
            pixels: vec![
                1, 2, 0,
                0, 1, 1,
            ],
        };
        let mut ppu = Ppu::new(palette, vec![sprite]);
        assert!(!ppu.is_hires());

        ppu.gfx_mode = 1;
        assert!(ppu.is_hires());
        assert_eq!(ppu.canvas_480.len(), HIRES_W * HIRES_H);

        // CLEAR_RGB(10, 20, 30)
        ppu.gfx_args[0..3].copy_from_slice(&[10, 20, 30]);
        ppu.exec_gfx_cmd(1);
        assert_eq!(ppu.canvas_480[0], 0x000A_141E);

        // FILL_RECT_RGBA(0, 0, 2, 2, 200, 100, 50, 255)
        ppu.gfx_args[0..8].copy_from_slice(&[0, 0, 2, 2, 200, 100, 50, 255]);
        ppu.exec_gfx_cmd(2);
        assert_eq!(ppu.canvas_480[0], (200 << 16) | (100 << 8) | 50);
        assert_eq!(ppu.canvas_480[2], 0x000A_141E);

        // DRAW_SPRITE_SUBRECT with flip_x=1, flash=0
        ppu.gfx_args = [0, 0, 0, 3, 2, 10, 10, 1, 0];
        ppu.exec_gfx_cmd(3);
        // Row 0 flipped: (0, 2, 1) -> dx=10 transparent, dx=11 alpha<128 skipped, dx=12 idx 1 drawn
        assert_eq!(ppu.canvas_480[10 * HIRES_W + 10], 0x000A_141E);
        assert_eq!(ppu.canvas_480[10 * HIRES_W + 11], 0x000A_141E);
        assert_eq!(ppu.canvas_480[10 * HIRES_W + 12], 0x0011_2233);
        // Row 1 flipped: (1, 1, 0) -> dx=10 idx 1, dx=11 idx 1, dx=12 skipped
        assert_eq!(ppu.canvas_480[11 * HIRES_W + 10], 0x0011_2233);
        assert_eq!(ppu.canvas_480[11 * HIRES_W + 11], 0x0011_2233);
        assert_eq!(ppu.canvas_480[11 * HIRES_W + 12], 0x000A_141E);

        // DRAW_SPRITE_SUBRECT with flash=1
        ppu.gfx_args = [0, 0, 0, 3, 2, 20, 10, 0, 1];
        ppu.exec_gfx_cmd(3);
        assert_eq!(ppu.canvas_480[10 * HIRES_W + 20], 0x00FF_FFFF);

        // TEXT_BEGIN + UTF-8 Spanish text
        assert!(!ppu.push_text_byte(b'X'));
        ppu.gfx_args[0..6].copy_from_slice(&[30, 30, 1, 255, 255, 0]);
        ppu.exec_gfx_cmd(4);
        assert!(ppu.text_capture);
        for &b in "¡Ño!\n".as_bytes() {
            assert!(ppu.push_text_byte(b));
        }
        assert!(!ppu.text_capture);
        let text_pixels: usize = (30..37)
            .flat_map(|y| (30..54).map(move |x| (x, y)))
            .filter(|&(x, y)| ppu.canvas_480[y * HIRES_W + x] == 0x00FF_FF00)
            .count();
        assert!(text_pixels > 10);
    }
}
