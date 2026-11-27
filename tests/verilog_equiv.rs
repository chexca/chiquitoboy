//! Test de equivalencia hardware: ejecuta un programa ChPU completo tanto en
//! el simulador Verilog (`iverilog` + `vvp` sobre `hardware/chpu/rtl/*.v`)
//! como en el emulador ChiquitoBoy y verifica que los 32 registros, PC, salida UART
//! y toda la memoria DMEM (65536 palabras) terminan 100% idénticos bit a bit.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use chiquitoboy::bus::DMEM_WORDS;
use chiquitoboy::console::ChiquitoBoy;

fn encode_r(rs: u32, rt: u32, rd: u32, shamt: u32, funct: u32) -> u32 {
    ((rs & 0x1F) << 21)
        | ((rt & 0x1F) << 16)
        | ((rd & 0x1F) << 11)
        | ((shamt & 0x1F) << 6)
        | (funct & 0x3F)
}

fn encode_i(opcode: u32, rs: u32, rt: u32, imm: i16) -> u32 {
    ((opcode & 0x3F) << 26)
        | ((rs & 0x1F) << 21)
        | ((rt & 0x1F) << 16)
        | ((imm as u16) as u32)
}

fn encode_iu(opcode: u32, rs: u32, rt: u32, imm: u16) -> u32 {
    ((opcode & 0x3F) << 26) | ((rs & 0x1F) << 21) | ((rt & 0x1F) << 16) | (imm as u32)
}

fn encode_j(opcode: u32, target_word: u32) -> u32 {
    ((opcode & 0x3F) << 26) | (target_word & 0x03FF_FFFF)
}

/// Construye un programa ChPU exhaustivo que ejercita:
/// - SUMARLI, CARGAALTA, ORLI, YRLI, MENORLI
/// - SUMARL, RESTARL, MULTIRL, DIVIRL (positivos, negativos y div/0), MODURL (negativos y mod/0)
/// - YRL, ORL, XORL, MENORL, DESPLIZQ, DESPLDER
/// - GUARDARL y CARGARL en DMEM y en la pila ($sp)
/// - TEDACUEN, SINORL, SALTARL, ALATAQUERL, TALUEGOLUCAS (subrutina recursiva factorial(6))
/// - JARL, JARLC y MMIO UART_CHAR/UART_INT
/// - Escritura ignorada sobre $r0
/// - QUIETORL
fn build_equivalence_program() -> Vec<u32> {
    let mut p: Vec<u32> = Vec::new();

    // 0: Intentar escribir en $r0 (debe seguir siendo 0)
    p.push(encode_i(0x08, 0, 0, 123)); // SUMARLI $r0, $r0, 123

    // 1..5: Valores base en $t0..$t4 ($r8..$r12)
    p.push(encode_i(0x08, 0, 8, -42)); // $t0 = -42
    p.push(encode_i(0x08, 0, 9, 13)); // $t1 = 13
    p.push(encode_iu(0x0F, 0, 10, 0x1234)); // CARGAALTA $t2, 0x1234
    p.push(encode_iu(0x0D, 10, 10, 0x5678)); // ORLI $t2, $t2, 0x5678 -> 0x12345678
    p.push(encode_iu(0x0C, 10, 11, 0x0FF0)); // YRLI $t3, $t2, 0x0FF0 -> 0x00000670

    // 6..15: ALU R-type completa
    p.push(encode_r(8, 9, 12, 0, 0x20)); // $t4 = -42 + 13 = -29
    p.push(encode_r(8, 9, 13, 0, 0x22)); // $t5 = -42 - 13 = -55
    p.push(encode_r(8, 9, 14, 0, 0x18)); // $t6 = -42 * 13 = -546
    p.push(encode_r(8, 9, 15, 0, 0x1A)); // $t7 = -42 / 13 = -3
    p.push(encode_r(8, 9, 16, 0, 0x1B)); // $s0 = -42 % 13 = -3
    p.push(encode_r(8, 0, 17, 0, 0x1A)); // $s1 = -42 / 0 = 0
    p.push(encode_r(8, 0, 18, 0, 0x1B)); // $s2 = -42 % 0 = 0
    p.push(encode_r(10, 11, 19, 0, 0x24)); // $s3 = $t2 & $t3
    p.push(encode_r(10, 11, 20, 0, 0x25)); // $s4 = $t2 | $t3
    p.push(encode_r(10, 11, 21, 0, 0x26)); // $s5 = $t2 ^ $t3

    // 16..20: Comparaciones con signo y shifts
    p.push(encode_r(8, 9, 22, 0, 0x2A)); // $s6 = (-42 < 13) = 1
    p.push(encode_i(0x0A, 9, 23, -1)); // $s7 = (13 < -1) = 0
    p.push(encode_r(0, 10, 24, 4, 0x00)); // $t8 = $t2 << 4
    p.push(encode_r(0, 10, 25, 8, 0x02)); // $t9 = $t2 >> 8 (lógico)

    // 20..24: Escrituras y lecturas en DMEM (direcciones bajas)
    p.push(encode_i(0x2B, 0, 10, 0x0010)); // SW $t2, 0x10($r0)
    p.push(encode_i(0x2B, 0, 14, 0x0014)); // SW $t6, 0x14($r0)
    p.push(encode_i(0x2B, 0, 15, 0x0018)); // SW $t7, 0x18($r0)
    p.push(encode_i(0x23, 0, 3, 0x0010)); // LW $v1, 0x10($r0) -> 0x12345678

    // 24..29: Bucle con branch (suma 1..10 en $a1 = 55)
    p.push(encode_i(0x08, 0, 5, 0)); // $a1 = 0 (acc)
    p.push(encode_i(0x08, 0, 6, 10)); // $a2 = 10 (counter)
    let loop_idx = p.len();
    p.push(encode_r(5, 6, 5, 0, 0x20)); // $a1 += $a2
    p.push(encode_i(0x08, 6, 6, -1)); // $a2 -= 1
    let back_off = (loop_idx as i32 - (p.len() as i32 + 1)) as i16;
    p.push(encode_i(0x05, 6, 0, back_off)); // BNE $a2, $r0, loop
    p.push(encode_i(0x2B, 0, 5, 0x0020)); // SW $a1, 0x20($r0) -> 55

    // Llamada recursiva: fact(6) = 720
    p.push(encode_i(0x08, 0, 4, 6)); // $a0 = 6
    let jal_pos = p.len();
    p.push(0); // placeholder para ALATAQUERL fact
    p.push(encode_i(0x2B, 0, 2, 0x0024)); // SW $v0, 0x24($r0) -> 720

    // UART: emitir 'O', 'K', '\n', 720 vía JARLC/JARL y '*' vía MMIO
    p.push(encode_i(0x08, 0, 7, b'O' as i16));
    p.push(encode_iu(0x3E, 7, 0, 1)); // JARLC 'O'
    p.push(encode_i(0x08, 0, 7, b'K' as i16));
    p.push(encode_iu(0x3E, 7, 0, 1)); // JARLC 'K'
    p.push(encode_i(0x08, 0, 7, b'\n' as i16));
    p.push(encode_iu(0x3E, 7, 0, 1)); // JARLC '\n'
    p.push(encode_iu(0x3E, 2, 0, 0)); // JARL $v0 (720)
    p.push(encode_iu(0x0F, 0, 1, 0xFFFF)); // $at = 0xFFFF_0000
    p.push(encode_i(0x08, 0, 7, b'*' as i16));
    p.push(encode_i(0x2B, 1, 7, 0)); // SW $a3, 0($at) -> UART_CHAR '*'
    p.push(encode_iu(0x3F, 0, 0, 0)); // QUIETORL

    // Subrutina recursiva fact($a0) -> $v0
    let fact_idx = p.len() as u32;
    p[jal_pos] = encode_j(0x03, fact_idx);

    p.push(encode_i(0x08, 29, 29, -8)); // $sp -= 8
    p.push(encode_i(0x2B, 29, 31, 4)); // SW $ra, 4($sp)
    p.push(encode_i(0x2B, 29, 4, 0)); // SW $a0, 0($sp)
    p.push(encode_i(0x0A, 4, 1, 2)); // $at = ($a0 < 2)
    let bne_base_pos = p.len();
    p.push(0); // placeholder BNE $at, $r0, fact_base
    p.push(encode_i(0x08, 4, 4, -1)); // $a0 -= 1
    p.push(encode_j(0x03, fact_idx)); // ALATAQUERL fact
    p.push(encode_i(0x23, 29, 1, 0)); // LW $at, 0($sp) (n)
    p.push(encode_r(1, 2, 2, 0, 0x18)); // $v0 = n * fact(n-1)
    let j_epi_pos = p.len();
    p.push(0); // placeholder SALTARL fact_epilogo

    let base_idx = p.len();
    let base_off = (base_idx as i32 - (bne_base_pos as i32 + 1)) as i16;
    p[bne_base_pos] = encode_i(0x05, 1, 0, base_off);
    p.push(encode_i(0x08, 0, 2, 1)); // $v0 = 1

    let epi_idx = p.len() as u32;
    p[j_epi_pos] = encode_j(0x02, epi_idx);
    p.push(encode_i(0x23, 29, 31, 4)); // LW $ra, 4($sp)
    p.push(encode_i(0x08, 29, 29, 8)); // $sp += 8
    p.push(encode_r(31, 0, 0, 0, 0x08)); // TALUEGOLUCAS $ra

    p
}

fn find_chpu_rtl_dir() -> Option<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest_dir.join("hardware").join("chpu").join("rtl"),
        PathBuf::from("hardware/chpu/rtl"),
        PathBuf::from("../chpu/rtl"),
    ];
    candidates.into_iter().find(|p| p.join("chpu_top.v").exists())
}

#[test]
fn hardware_equivalence_chpu_verilog_vs_emulator() {
    let Some(rtl_dir) = find_chpu_rtl_dir() else {
        panic!("No se encontró el directorio RTL de ChPU (chpu/rtl/chpu_top.v)");
    };

    let program = build_equivalence_program();

    // 1. Ejecutar en el emulador ChiquitoBoy
    let mut emu = ChiquitoBoy::new_headless(program.clone());
    assert!(
        emu.run_until_halt(200_000),
        "El emulador ChiquitoBoy no alcanzó QUIETORL"
    );

    // 2. Generar archivo HEX y testbench Verilog temporal que vuelca registros + DMEM + PC + UART
    let tmp_dir = std::env::temp_dir().join("chiquitoboy_verilog_equiv");
    let _ = fs::create_dir_all(&tmp_dir);
    let hex_path = tmp_dir.join("equiv_prog.hex");
    let tb_path = tmp_dir.join("equiv_tb.v");
    let vvp_path = tmp_dir.join("equiv_sim.vvp");

    let hex_content: String = program.iter().map(|w| format!("{w:08x}\n")).collect();
    fs::write(&hex_path, hex_content).expect("escribir equiv_prog.hex");

    let tb_verilog = r#"`timescale 1ns/1ps
module equiv_tb;
    reg clk;
    reg rst;
    wire halted;
    wire uart_valid;
    wire uart_mode;
    wire [31:0] uart_data;
    wire [31:0] dbg_pc;
    reg [4095:0] hex_file;
    integer cycles;
    integer i;

    chpu_top dut (
        .clk(clk),
        .rst(rst),
        .halted(halted),
        .uart_valid(uart_valid),
        .uart_mode(uart_mode),
        .uart_data(uart_data),
        .dbg_pc(dbg_pc)
    );

    always #5 clk = ~clk;

    initial begin
        clk = 1'b0;
        rst = 1'b1;
        cycles = 0;
        if (!$value$plusargs("HEX=%s", hex_file)) begin
            hex_file = "equiv_prog.hex";
        end
        #1;
        $readmemh(hex_file, dut.u_imem.mem);
        repeat (2) @(posedge clk);
        @(negedge clk);
        rst = 1'b0;
    end

    always @(posedge clk) begin
        if (!rst) begin
            if (uart_valid) begin
                if (uart_mode == 1'b0) begin
                    $display("UART_INT %0d", $signed(uart_data));
                end else begin
                    $display("UART_CHR %0d", uart_data[7:0]);
                end
            end
            if (halted) begin
                $display("PC %08x", dbg_pc);
                for (i = 0; i < 32; i = i + 1) begin
                    if (i == 0)
                        $display("REG %0d 00000000", i);
                    else
                        $display("REG %0d %08x", i, dut.u_regfile.regs[i]);
                end
                for (i = 0; i < 65536; i = i + 1) begin
                    if (dut.u_dmem.mem[i] !== 32'd0) begin
                        $display("DMEM %0d %08x", i, dut.u_dmem.mem[i]);
                    end
                end
                $finish;
            end else begin
                cycles = cycles + 1;
                if (cycles >= 200000) begin
                    $fatal(1, "Timeout en simulación Verilog");
                end
            end
        end
    end
endmodule
"#;
    fs::write(&tb_path, tb_verilog).expect("escribir equiv_tb.v");

    // Compilar con iverilog
    let rtl_files = [
        "alu.v",
        "control.v",
        "regfile.v",
        "imem.v",
        "dmem.v",
        "chpu_top.v",
    ];
    let mut iverilog_cmd = Command::new("iverilog");
    iverilog_cmd.arg("-o").arg(&vvp_path);
    for f in &rtl_files {
        iverilog_cmd.arg(rtl_dir.join(f));
    }
    iverilog_cmd.arg(&tb_path);

    let compile_out = iverilog_cmd
        .output()
        .expect("fallo al ejecutar iverilog (¿está instalado en PATH?)");
    assert!(
        compile_out.status.success(),
        "iverilog falló:\n{}",
        String::from_utf8_lossy(&compile_out.stderr)
    );

    // Ejecutar con vvp
    let hex_arg = format!("+HEX={}", Path::new(&hex_path).display());
    let vvp_out = Command::new("vvp")
        .arg(&vvp_path)
        .arg(&hex_arg)
        .output()
        .expect("fallo al ejecutar vvp");
    assert!(
        vvp_out.status.success(),
        "vvp falló:\n{}",
        String::from_utf8_lossy(&vvp_out.stderr)
    );

    let stdout = String::from_utf8_lossy(&vvp_out.stdout);
    let mut rtl_pc: Option<u32> = None;
    let mut rtl_regs = [0u32; 32];
    let mut rtl_dmem = vec![0u32; DMEM_WORDS];
    let mut rtl_uart = String::new();

    for line in stdout.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["PC", hex] => {
                rtl_pc = Some(u32::from_str_radix(hex, 16).expect("PC hex"));
            }
            ["REG", idx, hex] => {
                let i: usize = idx.parse().expect("reg idx");
                rtl_regs[i] = u32::from_str_radix(hex, 16).expect("reg hex");
            }
            ["DMEM", idx, hex] => {
                let i: usize = idx.parse().expect("dmem idx");
                rtl_dmem[i] = u32::from_str_radix(hex, 16).expect("dmem hex");
            }
            ["UART_CHR", code] => {
                let b: u8 = code.parse().expect("uart char");
                rtl_uart.push(b as char);
            }
            ["UART_INT", val] => {
                rtl_uart.push_str(val);
                rtl_uart.push('\n');
            }
            _ => {}
        }
    }

    // 3. Verificación bit a bit: PC, 32 registros, 4096 palabras de DMEM y UART
    assert_eq!(
        Some(emu.cpu.pc),
        rtl_pc,
        "PC distinto entre emulador y Verilog RTL"
    );

    for i in 0..32 {
        assert_eq!(
            emu.cpu.regs[i], rtl_regs[i],
            "Registro $r{i} distinto: emulador=0x{:08x}, verilog=0x{:08x}",
            emu.cpu.regs[i], rtl_regs[i]
        );
    }

    for i in 0..DMEM_WORDS {
        assert_eq!(
            emu.bus.dmem[i], rtl_dmem[i],
            "DMEM[0x{:04x}] distinto: emulador=0x{:08x}, verilog=0x{:08x}",
            i * 4,
            emu.bus.dmem[i],
            rtl_dmem[i]
        );
    }

    assert_eq!(emu.bus.uart_text, rtl_uart, "Salida UART distinta");
    assert_eq!(emu.bus.uart_text, "OK\n720\n*");
    assert_eq!(emu.cpu.regs[2], 720); // $v0 = fact(6)
    assert_eq!(emu.cpu.regs[5], 55); // $a1 = sum(1..10)
}
