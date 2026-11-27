# ChPU — Chiquito Processing Unit

Procesador RISC de 32 bits inspirado en MIPS/MARS, implementado en **Verilog-2005 sintetizable** (listo para simulación en Icarus Verilog y síntesis en FPGA), acompañado de su propio ensamblador en Rust (**`chasm`**) y conectado como backend del compilador **ChiquitoRL** (`--target chpu`).

> *«¡Fistro pecador de la pradera, a 32 bits por ciclo!»*

## Estructura del proyecto

- [`docs/ISA.md`](docs/ISA.md) — Especificación completa de la ISA ChPU v1.0 (formatos R/I/J de 32 bits, 32 registros, opcodes/functs, mapa de memoria, MMIO UART, pseudo-instrucciones y convención ABI).
- `rtl/` — Hardware en Verilog sintetizable:
  - `alu.v` (`chpu_alu`) — ALU de 32 bits (`SUMARL`, `RESTARL`, `MULTIRL`, `DIVIRL`, `MODURL`, `YRL`, `ORL`, `XORL`, `MENORL`, `DESPLIZQ`, `DESPLDER`, `CARGAALTA`).
  - `regfile.v` (`chpu_regfile`) — Banco de 32 registros de 32 bits (`$r0` cableado a `0`, `$sp` inicializado a `0x0000_3FFC` en reset).
  - `control.v` (`chpu_control`) — Unidad de control / decodificador completo de opcodes y functs.
  - `imem.v` (`chpu_imem`) — Memoria de instrucciones (16 KB / 4096 palabras de 32 bits).
  - `dmem.v` (`chpu_dmem`) — Memoria de datos (16 KB / 4096 palabras de 32 bits).
  - `chpu_top.v` (`chpu_top`) — Integración uniciclo completa con bus MMIO UART (`0xFFFF_0000` char, `0xFFFF_0004` int32) y control de `JARL`/`JARLC`/`QUIETORL`.
- `tb/chpu_tb.v` — Testbench parametrizable (`+HEX=`, `+VCD=`, `+MAX_CYCLES=`, `+QUIET`).
- `chasm/` — Ensamblador en Rust puro (`std`, cero dependencias externas) que convierte `.chasm` → `.hex` para `$readmemh`.
- `programs/` — Programas de ejemplo (`smoke_test.chasm`, `fibonacci.cqt`, `fizzbuzz.cqt`).

## Uso rápido

### 1. Compilar desde ChiquitoRL (`.cqt` → `.chasm`)
```powershell
chiquito build --target chpu programs/fibonacci.cqt -o sim/out/fibonacci.chasm
```

### 2. Ensamblar con `chasm` (`.chasm` → `.hex`)
```powershell
cargo run --manifest-path chasm/Cargo.toml -- sim/out/fibonacci.chasm -o sim/out/fibonacci.hex
```

### 3. Simular en la ChPU con Icarus Verilog (`iverilog` / `vvp`)
```powershell
iverilog -g2005 -Wall -o sim/out/chpu_sim.vvp rtl/alu.v rtl/regfile.v rtl/control.v rtl/imem.v rtl/dmem.v rtl/chpu_top.v tb/chpu_tb.v
vvp sim/out/chpu_sim.vvp +HEX=sim/out/fibonacci.hex +VCD=sim/out/fibonacci.vcd
```

## Tests

```powershell
# Tests unitarios del ensamblador chasm
cargo test --manifest-path chasm/Cargo.toml
```
