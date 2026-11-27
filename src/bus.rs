use std::fmt::Write;

use crate::apu::Apu;
use crate::cpu::{MemoryBus, UartEvent};
use crate::ppu::{Ppu, OAM_COUNT, SCREEN_H, SCREEN_W, TILEMAP_H, TILEMAP_W};

pub const DMEM_WORDS: usize = 65536;

const DMEM_END: u32 = 0x0003_FFFF;
const OAM_BASE: u32 = 0x1000_1000;
const OAM_END: u32 = 0x1000_13FF;
const TILEMAP_BASE: u32 = 0x1000_2000;
const TILEMAP_END: u32 = 0x1000_27FF;
const FB_BASE: u32 = 0x1001_0000;
const FB_END: u32 = 0x1003_57FF;

pub struct ChiquitoBus {
    pub dmem: Vec<u32>,
    pub ppu: Ppu,
    pub apu: Apu,
    pub pad_state: u32,
    pub prev_pad_state: u32,
    pub pad_edge: u32,
    pub frame_count: u32,
    pub vsync_requested: bool,
    pub rng_state: u32,
    pub uart_log: Vec<UartEvent>,
    pub uart_text: String,
}

impl ChiquitoBus {
    pub fn new(ppu: Ppu, apu: Apu) -> Self {
        Self {
            dmem: vec![0u32; DMEM_WORDS],
            ppu,
            apu,
            pad_state: 0,
            prev_pad_state: 0,
            pad_edge: 0,
            frame_count: 0,
            vsync_requested: false,
            rng_state: 0xC107_B071,
            uart_log: Vec::new(),
            uart_text: String::new(),
        }
    }

    fn next_rng(&mut self) -> u32 {
        let mut x = self.rng_state;
        if x == 0 {
            x = 0xC107_B071;
        }
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        x
    }
}

impl MemoryBus for ChiquitoBus {
    fn read_word(&mut self, addr: u32) -> u32 {
        if addr <= DMEM_END {
            return self.dmem[(addr >> 2) as usize];
        }

        match addr {
            0x1000_0000 => self.frame_count,
            0x1000_0008 => self.pad_state,
            0x1000_0010 => self.ppu.ctrl,
            0x1000_0014 => self.ppu.bg_color as u32,
            0x1000_0018 => self.ppu.scroll_x as u32,
            0x1000_001C => self.ppu.scroll_y as u32,
            0x1000_0024 => self.ppu.rect_x as u32,
            0x1000_0028 => self.ppu.rect_y as u32,
            0x1000_002C => self.ppu.rect_w as u32,
            0x1000_0030 => self.ppu.rect_h as u32,
            0x1000_0040 => self.apu.freq(0),
            0x1000_0048 => self.apu.freq(1),
            0x1000_0050 => self.next_rng(),
            0x1000_0100 => self.ppu.gfx_mode,
            0x1000_0104..=0x1000_0124 => {
                let idx = ((addr - 0x1000_0104) >> 2) as usize;
                self.ppu.gfx_args.get(idx).map(|&v| v as u32).unwrap_or(0)
            }
            0x1000_0148 => self.pad_edge,
            OAM_BASE..=OAM_END => {
                let offset = addr - OAM_BASE;
                let idx = (offset >> 4) as usize;
                if idx < OAM_COUNT {
                    let entry = self.ppu.oam[idx];
                    match (offset >> 2) & 0x3 {
                        0 => entry.sprite_id,
                        1 => entry.x as u32,
                        2 => entry.y as u32,
                        3 => entry.flags,
                        _ => 0,
                    }
                } else {
                    0
                }
            }
            TILEMAP_BASE..=TILEMAP_END => {
                let idx = ((addr - TILEMAP_BASE) >> 2) as usize;
                if idx < TILEMAP_W * TILEMAP_H {
                    self.ppu.tilemap[idx]
                } else {
                    0
                }
            }
            FB_BASE..=FB_END => {
                let idx = ((addr - FB_BASE) >> 2) as usize;
                if idx < SCREEN_W * SCREEN_H {
                    self.ppu.fb[idx] as u32
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    fn write_word(&mut self, addr: u32, val: u32) {
        if addr <= DMEM_END {
            self.dmem[(addr >> 2) as usize] = val;
            return;
        }

        match addr {
            0x1000_0004 => self.vsync_requested = true,
            0x1000_0010 => self.ppu.ctrl = val,
            0x1000_0014 => self.ppu.bg_color = (val & 0xFF) as u8,
            0x1000_0018 => self.ppu.scroll_x = val as i32,
            0x1000_001C => self.ppu.scroll_y = val as i32,
            0x1000_0020 => self.ppu.clear_fb((val & 0xFF) as u8),
            0x1000_0024 => self.ppu.rect_x = val as i32,
            0x1000_0028 => self.ppu.rect_y = val as i32,
            0x1000_002C => self.ppu.rect_w = val as i32,
            0x1000_0030 => self.ppu.rect_h = val as i32,
            0x1000_0034 => self.ppu.fill_rect((val & 0xFF) as u8),
            0x1000_0040 => self.apu.set_freq(0, val),
            0x1000_0044 => self.apu.trigger(0, val),
            0x1000_0048 => self.apu.set_freq(1, val),
            0x1000_004C => self.apu.trigger(1, val),
            0x1000_0100 => self.ppu.gfx_mode = val,
            0x1000_0104..=0x1000_0124 => {
                let idx = ((addr - 0x1000_0104) >> 2) as usize;
                if let Some(slot) = self.ppu.gfx_args.get_mut(idx) {
                    *slot = val as i32;
                }
            }
            0x1000_0130 => self.ppu.exec_gfx_cmd(val),
            0x1000_0140 => self.apu.play_sfx_preset(val),
            0x1000_0144 => self.apu.set_bgm_mode(val),
            OAM_BASE..=OAM_END => {
                let offset = addr - OAM_BASE;
                let idx = (offset >> 4) as usize;
                if idx < OAM_COUNT {
                    let entry = &mut self.ppu.oam[idx];
                    match (offset >> 2) & 0x3 {
                        0 => entry.sprite_id = val,
                        1 => entry.x = val as i32,
                        2 => entry.y = val as i32,
                        3 => entry.flags = val,
                        _ => {}
                    }
                }
            }
            TILEMAP_BASE..=TILEMAP_END => {
                let idx = ((addr - TILEMAP_BASE) >> 2) as usize;
                if idx < TILEMAP_W * TILEMAP_H {
                    self.ppu.tilemap[idx] = val;
                }
            }
            FB_BASE..=FB_END => {
                let idx = ((addr - FB_BASE) >> 2) as usize;
                if idx < SCREEN_W * SCREEN_H {
                    self.ppu.fb[idx] = (val & 0xFF) as u8;
                }
            }
            0xFFFF_0000 => self.on_uart(UartEvent::Char((val & 0xFF) as u8)),
            0xFFFF_0004 => self.on_uart(UartEvent::Int(val as i32)),
            _ => {}
        }
    }

    fn on_uart(&mut self, event: UartEvent) {
        if let UartEvent::Char(b) = event {
            if self.ppu.push_text_byte(b) {
                return;
            }
        }
        self.uart_log.push(event);
        match event {
            UartEvent::Char(b) => self.uart_text.push(b as char),
            UartEvent::Int(v) => {
                let _ = writeln!(self.uart_text, "{}", v);
            }
        }
    }

    fn take_vsync_request(&mut self) -> bool {
        let requested = self.vsync_requested;
        self.vsync_requested = false;
        requested
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dmem_256kb_and_new_mmio_registers() {
        let mut bus = ChiquitoBus::new(Ppu::new([[0; 4]; 256], Vec::new()), Apu::new(false));
        assert_eq!(bus.dmem.len(), 65536);

        // Highest word in 256 KB DMEM (0x0003_FFFC)
        bus.write_word(0x0003_FFFC, 0xCAFE_BABE);
        assert_eq!(bus.read_word(0x0003_FFFC), 0xCAFE_BABE);
        assert_eq!(bus.read_word(0x0000_3FFC), 0);

        // GFX_MODE + GFX_ARG0..8 + GFX_CMD
        bus.write_word(0x1000_0100, 1);
        assert_eq!(bus.read_word(0x1000_0100), 1);
        bus.write_word(0x1000_0104, 12);
        bus.write_word(0x1000_0108, 34);
        bus.write_word(0x1000_010C, 56);
        assert_eq!(bus.read_word(0x1000_0104), 12);
        bus.write_word(0x1000_0130, 1);
        assert_eq!(bus.ppu.canvas_480[0], (12 << 16) | (34 << 8) | 56);

        // APU_SFX_PRESET + APU_BGM_MODE
        bus.write_word(0x1000_0140, 1);
        assert!(bus.apu.frames_left(0) > 0);
        bus.write_word(0x1000_0144, 1);
        bus.apu.tick_frame();
        assert!(bus.apu.frames_left(1) > 0);

        // PAD_EDGE
        bus.pad_edge = 0x55;
        assert_eq!(bus.read_word(0x1000_0148), 0x55);
    }
}
