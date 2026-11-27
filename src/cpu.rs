#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UartEvent {
    Char(u8),
    Int(i32),
}

pub trait MemoryBus {
    fn read_word(&mut self, addr: u32) -> u32;
    fn write_word(&mut self, addr: u32, val: u32);
    fn on_uart(&mut self, event: UartEvent);
    fn take_vsync_request(&mut self) -> bool {
        false
    }
}

pub struct ChpuCpu {
    pub regs: [u32; 32],
    pub pc: u32,
    pub halted: bool,
    pub cycles: u64,
    pub imem: Vec<u32>,
}

impl ChpuCpu {
    pub fn new(imem: Vec<u32>, entry_pc: u32) -> Self {
        let mut cpu = Self {
            regs: [0; 32],
            pc: entry_pc,
            halted: false,
            cycles: 0,
            imem,
        };
        cpu.reset(entry_pc);
        cpu
    }

    pub fn reset(&mut self, entry_pc: u32) {
        self.regs = [0; 32];
        self.regs[29] = 0x0003_FFFC;
        self.pc = entry_pc;
        self.halted = false;
        self.cycles = 0;
    }

    #[inline]
    fn read_reg(&self, idx: usize) -> u32 {
        if idx == 0 {
            0
        } else {
            self.regs[idx]
        }
    }

    #[inline]
    fn write_reg(&mut self, idx: usize, val: u32) {
        if idx != 0 {
            self.regs[idx] = val;
        }
    }

    /// Executes exactly 1 clock cycle (1 instruction). Returns true if still running, false if halted.
    pub fn step<B: MemoryBus>(&mut self, bus: &mut B) -> bool {
        if self.halted {
            return false;
        }

        // Fetch
        let idx = (self.pc >> 2) as usize;
        let instr = if idx < self.imem.len() {
            self.imem[idx]
        } else {
            0
        };

        // Decode
        let opcode = (instr >> 26) & 0x3F;
        let rs = ((instr >> 21) & 0x1F) as usize;
        let rt = ((instr >> 16) & 0x1F) as usize;
        let rd = ((instr >> 11) & 0x1F) as usize;
        let shamt = (instr >> 6) & 0x1F;
        let funct = instr & 0x3F;
        let imm16 = (instr & 0xFFFF) as u16;
        let imm_sext = (imm16 as i16) as i32 as u32;
        let imm_zext = imm16 as u32;
        let target = instr & 0x03FF_FFFF;

        let rs_val = self.read_reg(rs);
        let rt_val = self.read_reg(rt);

        let pc_plus4 = self.pc.wrapping_add(4);
        let mut pc_next = pc_plus4;

        self.cycles = self.cycles.wrapping_add(1);

        match opcode {
            // R-type
            0x00 => match funct {
                // SUMARL
                0x20 => self.write_reg(rd, rs_val.wrapping_add(rt_val)),
                // RESTARL
                0x22 => self.write_reg(rd, rs_val.wrapping_sub(rt_val)),
                // MULTIRL
                0x18 => self.write_reg(rd, rs_val.wrapping_mul(rt_val)),
                // DIVIRL
                0x1A => {
                    let res = if rt_val != 0 {
                        (rs_val as i32).wrapping_div(rt_val as i32) as u32
                    } else {
                        0
                    };
                    self.write_reg(rd, res);
                }
                // MODURL
                0x1B => {
                    let res = if rt_val != 0 {
                        (rs_val as i32).wrapping_rem(rt_val as i32) as u32
                    } else {
                        0
                    };
                    self.write_reg(rd, res);
                }
                // YRL
                0x24 => self.write_reg(rd, rs_val & rt_val),
                // ORL
                0x25 => self.write_reg(rd, rs_val | rt_val),
                // XORL
                0x26 => self.write_reg(rd, rs_val ^ rt_val),
                // MENORL
                0x2A => {
                    let res = if (rs_val as i32) < (rt_val as i32) {
                        1
                    } else {
                        0
                    };
                    self.write_reg(rd, res);
                }
                // DESPLIZQ / NOP
                0x00 => self.write_reg(rd, rt_val.wrapping_shl(shamt)),
                // DESPLDER
                0x02 => self.write_reg(rd, rt_val.wrapping_shr(shamt)),
                // TALUEGOLUCAS (JR)
                0x08 => pc_next = rs_val,
                _ => {}
            },
            // SUMARLI
            0x08 => self.write_reg(rt, rs_val.wrapping_add(imm_sext)),
            // MENORLI
            0x0A => {
                let res = if (rs_val as i32) < (imm_sext as i32) {
                    1
                } else {
                    0
                };
                self.write_reg(rt, res);
            }
            // YRLI
            0x0C => self.write_reg(rt, rs_val & imm_zext),
            // ORLI
            0x0D => self.write_reg(rt, rs_val | imm_zext),
            // CARGAALTA
            0x0F => self.write_reg(rt, (imm16 as u32) << 16),
            // CARGARL (LW)
            0x23 => {
                let addr = rs_val.wrapping_add(imm_sext);
                let val = bus.read_word(addr);
                self.write_reg(rt, val);
            }
            // GUARDARL (SW)
            0x2B => {
                let addr = rs_val.wrapping_add(imm_sext);
                bus.write_word(addr, rt_val);
            }
            // TEDACUEN (BEQ)
            0x04 => {
                if rs_val == rt_val {
                    pc_next = pc_plus4.wrapping_add(imm_sext.wrapping_shl(2));
                }
            }
            // SINORL (BNE)
            0x05 => {
                if rs_val != rt_val {
                    pc_next = pc_plus4.wrapping_add(imm_sext.wrapping_shl(2));
                }
            }
            // SALTARL (J)
            0x02 => {
                pc_next = (pc_plus4 & 0xF000_0000) | (target << 2);
            }
            // ALATAQUERL (JAL)
            0x03 => {
                self.write_reg(31, pc_plus4);
                pc_next = (pc_plus4 & 0xF000_0000) | (target << 2);
            }
            // JARL / JARLC (UART)
            0x3E => {
                if (imm16 & 1) == 1 {
                    bus.on_uart(UartEvent::Char((rs_val & 0xFF) as u8));
                } else {
                    bus.on_uart(UartEvent::Int(rs_val as i32));
                }
            }
            // QUIETORL (HALT) — do not advance pc
            0x3F => {
                self.halted = true;
                return false;
            }
            _ => {}
        }

        self.pc = pc_next;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct MockBus {
        mem: HashMap<u32, u32>,
        uart: Vec<UartEvent>,
    }

    impl MockBus {
        fn new() -> Self {
            Self {
                mem: HashMap::new(),
                uart: Vec::new(),
            }
        }
    }

    impl MemoryBus for MockBus {
        fn read_word(&mut self, addr: u32) -> u32 {
            *self.mem.get(&addr).unwrap_or(&0)
        }

        fn write_word(&mut self, addr: u32, val: u32) {
            if addr == 0xFFFF_0000 {
                self.on_uart(UartEvent::Char((val & 0xFF) as u8));
            } else if addr == 0xFFFF_0004 {
                self.on_uart(UartEvent::Int(val as i32));
            } else {
                self.mem.insert(addr, val);
            }
        }

        fn on_uart(&mut self, event: UartEvent) {
            self.uart.push(event);
        }
    }

    fn enc_r(rs: u32, rt: u32, rd: u32, shamt: u32, funct: u32) -> u32 {
        ((rs & 0x1F) << 21)
            | ((rt & 0x1F) << 16)
            | ((rd & 0x1F) << 11)
            | ((shamt & 0x1F) << 6)
            | (funct & 0x3F)
    }

    fn enc_i(op: u32, rs: u32, rt: u32, imm: u16) -> u32 {
        ((op & 0x3F) << 26) | ((rs & 0x1F) << 21) | ((rt & 0x1F) << 16) | (imm as u32)
    }

    fn enc_j(op: u32, target: u32) -> u32 {
        ((op & 0x3F) << 26) | (target & 0x03FF_FFFF)
    }

    #[test]
    fn reset_and_r0_immutability() {
        let imem = vec![
            enc_i(0x08, 0, 0, 123), // SUMARLI $r0, $r0, 123 (ignored)
            enc_i(0x08, 0, 1, 42),  // SUMARLI $r1, $r0, 42
            enc_i(0x3F, 0, 0, 0),   // QUIETORL
        ];
        let mut cpu = ChpuCpu::new(imem, 0);
        assert_eq!(cpu.regs[29], 0x0003_FFFC);
        assert_eq!(cpu.pc, 0);
        assert!(!cpu.halted);

        let mut bus = MockBus::new();
        assert!(cpu.step(&mut bus));
        assert_eq!(cpu.regs[0], 0);
        assert_eq!(cpu.pc, 4);

        assert!(cpu.step(&mut bus));
        assert_eq!(cpu.regs[1], 42);
        assert_eq!(cpu.pc, 8);

        assert!(!cpu.step(&mut bus));
        assert!(cpu.halted);
        assert_eq!(cpu.pc, 8); // pc does not advance on QUIETORL
        assert_eq!(cpu.cycles, 3);

        // Subsequent steps stay halted without advancing pc or cycles
        assert!(!cpu.step(&mut bus));
        assert_eq!(cpu.pc, 8);
        assert_eq!(cpu.cycles, 3);
    }

    #[test]
    fn r_type_alu_and_edge_cases() {
        let imem = vec![
            enc_r(1, 2, 3, 0, 0x20),   // SUMARL $r3 = $r1 + $r2
            enc_r(1, 2, 4, 0, 0x22),   // RESTARL $r4 = $r1 - $r2
            enc_r(1, 2, 5, 0, 0x18),   // MULTIRL $r5 = $r1 * $r2
            enc_r(6, 7, 8, 0, 0x1A),   // DIVIRL $r8 = $r6 / $r7
            enc_r(6, 7, 9, 0, 0x1B),   // MODURL $r9 = $r6 % $r7
            enc_r(6, 0, 10, 0, 0x1A),  // DIVIRL by 0 -> 0
            enc_r(6, 0, 11, 0, 0x1B),  // MODURL by 0 -> 0
            enc_r(1, 2, 12, 0, 0x24),  // YRL
            enc_r(1, 2, 13, 0, 0x25),  // ORL
            enc_r(1, 2, 14, 0, 0x26),  // XORL
            enc_r(6, 1, 15, 0, 0x2A),  // MENORL: -7 < 10 -> 1
            enc_r(1, 6, 16, 0, 0x2A),  // MENORL: 10 < -7 -> 0
            enc_r(0, 1, 17, 4, 0x00),  // DESPLIZQ $r17 = $r1 << 4
            enc_r(0, 6, 18, 4, 0x02),  // DESPLDER $r18 = ($r6 as u32) >> 4
            enc_r(19, 20, 21, 0, 0x1A), // DIVIRL i32::MIN / -1 -> i32::MIN
            enc_r(19, 20, 22, 0, 0x1B), // MODURL i32::MIN % -1 -> 0
        ];
        let mut cpu = ChpuCpu::new(imem, 0);
        cpu.regs[1] = 10;
        cpu.regs[2] = 3;
        cpu.regs[6] = (-7i32) as u32;
        cpu.regs[7] = 2;
        cpu.regs[19] = i32::MIN as u32;
        cpu.regs[20] = (-1i32) as u32;

        let mut bus = MockBus::new();
        for _ in 0..16 {
            assert!(cpu.step(&mut bus));
        }

        assert_eq!(cpu.regs[3], 13);
        assert_eq!(cpu.regs[4], 7);
        assert_eq!(cpu.regs[5], 30);
        assert_eq!(cpu.regs[8], (-3i32) as u32);
        assert_eq!(cpu.regs[9], (-1i32) as u32);
        assert_eq!(cpu.regs[10], 0);
        assert_eq!(cpu.regs[11], 0);
        assert_eq!(cpu.regs[12], 10 & 3);
        assert_eq!(cpu.regs[13], 10 | 3);
        assert_eq!(cpu.regs[14], 10 ^ 3);
        assert_eq!(cpu.regs[15], 1);
        assert_eq!(cpu.regs[16], 0);
        assert_eq!(cpu.regs[17], 160);
        assert_eq!(cpu.regs[18], ((-7i32) as u32) >> 4);
        assert_eq!(cpu.regs[21], i32::MIN as u32);
        assert_eq!(cpu.regs[22], 0);
    }

    #[test]
    fn i_type_and_memory_and_uart() {
        let imem = vec![
            enc_i(0x0F, 0, 1, 0x1234),          // CARGAALTA $r1, 0x1234
            enc_i(0x0D, 1, 1, 0x5678),          // ORLI $r1, $r1, 0x5678
            enc_i(0x0C, 1, 2, 0x00FF),          // YRLI $r2, $r1, 0x00FF
            enc_i(0x08, 0, 3, (-5i16) as u16),  // SUMARLI $r3, $r0, -5
            enc_i(0x0A, 3, 4, (-1i16) as u16),  // MENORLI $r4, $r3, -1 -> 1
            enc_i(0x2B, 29, 1, 0),              // GUARDARL $r1, 0($sp)
            enc_i(0x23, 29, 5, 0),              // CARGARL $r5, 0($sp)
            enc_i(0x3E, 3, 0, 0),               // JARL $r3 (int -5)
            enc_i(0x3E, 2, 0, 1),               // JARLC $r2 (char 0x78)
            enc_i(0x3F, 0, 0, 0),               // QUIETORL
        ];
        let mut cpu = ChpuCpu::new(imem, 0);
        let mut bus = MockBus::new();

        while cpu.step(&mut bus) {}

        assert_eq!(cpu.regs[1], 0x1234_5678);
        assert_eq!(cpu.regs[2], 0x0000_0078);
        assert_eq!(cpu.regs[3], (-5i32) as u32);
        assert_eq!(cpu.regs[4], 1);
        assert_eq!(cpu.regs[5], 0x1234_5678);
        assert_eq!(
            bus.uart,
            vec![UartEvent::Int(-5), UartEvent::Char(0x78)]
        );
    }

    #[test]
    fn branches_and_jumps() {
        let imem = vec![
            // 0x00: SUMARLI $r1, $r0, 1
            enc_i(0x08, 0, 1, 1),
            // 0x04: TEDACUEN $r1, $r0, +2 (not taken)
            enc_i(0x04, 1, 0, 2),
            // 0x08: SINORL $r1, $r0, +1 (taken -> skips 0x0C, lands at 0x10)
            enc_i(0x05, 1, 0, 1),
            // 0x0C: SUMARLI $r2, $r0, 99 (skipped)
            enc_i(0x08, 0, 2, 99),
            // 0x10: ALATAQUERL 0x06 (word 6 => 0x18), sets $r31 = 0x14
            enc_j(0x03, 6),
            // 0x14: QUIETORL
            enc_i(0x3F, 0, 0, 0),
            // 0x18: SUMARLI $r2, $r0, 77
            enc_i(0x08, 0, 2, 77),
            // 0x1C: TALUEGOLUCAS $r31
            enc_r(31, 0, 0, 0, 0x08),
        ];
        let mut cpu = ChpuCpu::new(imem, 0);
        let mut bus = MockBus::new();

        while cpu.step(&mut bus) {}

        assert_eq!(cpu.regs[2], 77);
        assert_eq!(cpu.regs[31], 0x14);
        assert_eq!(cpu.pc, 0x14);
        assert!(cpu.halted);
    }
}
