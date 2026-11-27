use crate::apu::Apu;
use crate::bus::ChiquitoBus;
use crate::cartridge::Cartridge;
use crate::cpu::{ChpuCpu, MemoryBus};
use crate::ppu::Ppu;

pub const CYCLES_PER_FRAME: u32 = 2_000_000;

#[derive(Debug, Clone, Copy, Default)]
pub struct FrameStats {
    pub cycles_executed: u32,
    pub vsync_hit: bool,
    pub halted: bool,
}

pub struct ChiquitoBoy {
    pub cpu: ChpuCpu,
    pub bus: ChiquitoBus,
    pub title: String,
}

impl ChiquitoBoy {
    pub fn from_cartridge(cart: Cartridge, enable_audio: bool) -> Self {
        let title = cart.title;
        let cpu = ChpuCpu::new(cart.code, cart.entry_pc);
        let ppu = Ppu::new(cart.palette, cart.sprites);
        let apu = Apu::new(enable_audio);
        let bus = ChiquitoBus::new(ppu, apu);
        Self { cpu, bus, title }
    }

    /// Creates a minimal headless console instance with empty palette/sprites and audio disabled.
    pub fn new_headless(code: Vec<u32>) -> Self {
        let cart = Cartridge {
            title: String::from("headless"),
            entry_pc: 0,
            code,
            palette: [[0, 0, 0, 0]; 256],
            sprites: Vec::new(),
        };
        Self::from_cartridge(cart, false)
    }

    /// Runs up to `CYCLES_PER_FRAME` CPU cycles, advances frame counters & APU, and renders the PPU output.
    pub fn step_frame(&mut self, pad_mask: u32, screen_argb: &mut [u32]) -> FrameStats {
        self.bus.pad_edge = pad_mask & !self.bus.prev_pad_state;
        self.bus.prev_pad_state = pad_mask;
        self.bus.pad_state = pad_mask;
        self.bus.vsync_requested = false;

        let mut cycles_executed = 0u32;
        let mut vsync_hit = false;

        for _ in 0..CYCLES_PER_FRAME {
            if self.cpu.halted {
                break;
            }
            let running = self.cpu.step(&mut self.bus);
            cycles_executed += 1;
            if !running {
                break;
            }
            if self.bus.take_vsync_request() {
                vsync_hit = true;
                break;
            }
        }

        self.bus.frame_count = self.bus.frame_count.wrapping_add(1);
        self.bus.apu.tick_frame();
        if !self.bus.ppu.is_hires() {
            self.bus.ppu.render(screen_argb);
        }

        FrameStats {
            cycles_executed,
            vsync_hit,
            halted: self.cpu.halted,
        }
    }

    /// Executes the CPU up to `max_cycles`, returning `true` if it halted within the budget.
    pub fn run_until_halt(&mut self, max_cycles: u64) -> bool {
        for _ in 0..max_cycles {
            if self.cpu.halted {
                return true;
            }
            if !self.cpu.step(&mut self.bus) {
                return true;
            }
        }
        self.cpu.halted
    }
}
