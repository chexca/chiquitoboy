# ChiquitoBoy

Videoconsola portátil retro de 32 bits basada en la CPU [**ChPU v1.0**](hardware/chpu/README.md) (Verilog sintetizable), junto con su **emulador nativo en Rust**, el **ensamblador `chasm`** y el cartucho jugable **ChiquitoVania** (con el Conde Brácula) compilado desde **[ChiquitoRL](https://github.com/chexca/chiquitorl)** a **60 FPS reales**.

## Estructura del repositorio

```text
chiquitoboy/
├── hardware/chpu/         # CPU ChPU de 32 bits en Verilog sintetizable (rtl/, tb/, docs/ISA.md, chasm/)
├── src/                   # Emulador ChiquitoBoy en Rust (CPU, PPU, APU, Bus MMIO, carcasa y chb-pack)
├── games/chiquitovania/   # Código fuente .cqt + sprites pixel art + puente MMIO de ChiquitoVania
├── cartridges/            # Cartucho ROM listo para jugar (chiquitovania.chb)
├── scripts/               # Pipeline para recompilar el cartucho .cqt -> .chasm -> .hex -> .chb
├── docs/HARDWARE.md       # Especificación completa de hardware y mapa MMIO
└── tests/                 # Smoke tests + equivalencia bit a bit Verilog (iverilog) vs emulador
```

## Compilación y pruebas

```powershell
cargo build --release
cargo test --release
```

Incluye el test automatizado de equivalencia hardware (`tests/verilog_equiv.rs`) que ejecuta un programa ChPU tanto en `iverilog`/`vvp` sobre `hardware/chpu/rtl/*.v` como en el emulador ChiquitoBoy, verificando igualdad bit a bit de PC, los 32 registros, las palabras de DMEM y la salida UART.

## Jugar a ChiquitoVania

```powershell
.\target\release\chiquitoboy.exe run .\cartridges\chiquitovania.chb
```

Con telemetría de depuración (FPS, PC, ciclos/frame, registros y estado del mando):

```powershell
.\target\release\chiquitoboy.exe run .\cartridges\chiquitovania.chb --debug
```

### Controles
- **Cruceta**: `Flechas` o `W A S D`
- **Botón A (Saltar / Confirmar)**: `Z`, `J` o `Espacio`
- **Botón B (Guantazo melee)**: `X` o `K`
- **SELECT (Onda ¡Jarl! a distancia)**: `Shift` o `Tab` (también `↑ + B`)
- **START**: `Enter`
- **Salir**: `Esc`

## Recompilar el cartucho `chiquitovania.chb`

Requiere tener compilado el compilador **[ChiquitoRL](https://github.com/chexca/chiquitorl)** (`chiquito` en `PATH`, variable `$env:CHIQUITO_BIN` o repo hermano `../chiquitorl`):

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build_chiquitovania.ps1
```
