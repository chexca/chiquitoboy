# Especificación de Hardware — ChiquitoBoy v1.0

**ChiquitoBoy** es una videoconsola portátil retro de 32 bits construida alrededor de la CPU **ChPU v1.0** (RISC monociclo Harvard de 32 bits), con PPU de 240×160 y paleta de 256 colores, tabla OAM de sprites por hardware, tilemap scrollable, framebuffer superpuesto, gamepad de 8 botones, sincronización VSync a 60 FPS y APU chiptune de 2 canales de onda cuadrada.

---

## 1. Arquitectura General y Temporización

| Subsistema | Especificación |
|---|---|
| **CPU** | ChPU v1.0 — 32 bits, RISC monociclo (CPI = 1), arquitectura Harvard |
| **Banco de registros** | 32 × 32 bits (`$r0` cableado a `0`, `$sp`/`$r29` reset a `0x0000_3FFC`) |
| **Frecuencia de reloj** | 6,0 MHz nominales (**100 000 ciclos/frame** a 60 FPS) |
| **IMEM (ROM cartucho)** | Hasta 256 KB (65 536 instrucciones de 32 bits). Compatible 1:1 con los primeros 16 KB (4096 palabras) del RTL Verilog de ChPU |
| **DMEM (RAM de trabajo)** | 16 KB (4096 palabras de 32 bits, `0x0000_0000`–`0x0000_3FFF`), idéntica al RTL Verilog |
| **Resolución de pantalla** | **240 × 160** píxeles (relación 3:2, escalada 3× a 720×480 dentro de la carcasa) |
| **Paleta de colores** | 256 colores RGBA de 32 bits (índice `0` = transparente en sprites, tilemap y overlay FB) |
| **Capas de vídeo (PPU)** | 1. Color de fondo → 2. OAM baja prioridad → 3. Tilemap 32×16 (tiles 16×16) → 4. OAM alta prioridad → 5. Framebuffer overlay |
| **Sprites (OAM)** | 64 entradas simultáneas con `sprite_id`, `x`, `y`, `flags` (tamaño libre por sprite en el banco del cartucho) |
| **Mando (Gamepad)** | 8 botones (`ARRIBA`, `ABAJO`, `IZQ`, `DER`, `A`, `B`, `START`, `SELECT`) en registro MMIO |
| **Audio (APU)** | 2 canales de onda cuadrada (50 % duty cycle) controlados por frecuencia (Hz) y duración (frames a 60 Hz) |
| **VSync** | 60 Hz reales con contador de frames y registro de espera `SYS_VSYNC` |

---

## 2. Mapa de Memoria de Datos y MMIO

Todas las direcciones de registros son **palabras de 32 bits alineadas a 4 bytes** y accesibles mediante `CARGARL` (`LW`) / `GUARDARL` (`SW`), o desde ChiquitoRL con `leer_mmio(dir)` / `escribir_mmio(dir, val)`.

| Rango de direcciones | Acceso | Subsistema / Registro |
|---|---|---|
| `0x0000_0000` – `0x0000_3FFF` | R/W | **DMEM** (16 KB, 4096 palabras). Pila crece hacia abajo desde `0x0000_3FFC`. |
| `0x1000_0000` (`268435456`) | R | `SYS_FRAME_COUNT` — Contador monotónico de frames (incrementa cada VSync a 60 Hz). |
| `0x1000_0004` (`268435460`) | W | `SYS_VSYNC` — Escribir cualquier valor completa el frame actual y espera al siguiente VSync a 60 FPS. |
| `0x1000_0008` (`268435464`) | R | `PAD_STATE` — Máscara de bits del mando (ver §3). |
| `0x1000_0010` (`268435472`) | R/W | `PPU_CTRL` — Control de capas: bit 0 = Tilemap, bit 1 = OAM, bit 2 = Framebuffer overlay. Por defecto `0x7` (todas activas). |
| `0x1000_0014` (`268435476`) | R/W | `PPU_BG_COLOR` — Índice de paleta (0..255) del color de fondo. |
| `0x1000_0018` (`268435480`) | R/W | `PPU_SCROLL_X` — Desplazamiento horizontal del tilemap en píxeles (entero con signo). |
| `0x1000_001C` (`268435484`) | R/W | `PPU_SCROLL_Y` — Desplazamiento vertical del tilemap en píxeles (entero con signo). |
| `0x1000_0020` (`268435488`) | W | `PPU_FB_CLEAR` — Rellena el framebuffer de 240×160 con el índice de color escrito (`0` = limpiar overlay). |
| `0x1000_0024` (`268435492`) | R/W | `PPU_RECT_X` — Coordenada X del rectángulo hardware en el framebuffer. |
| `0x1000_0028` (`268435496`) | R/W | `PPU_RECT_Y` — Coordenada Y del rectángulo hardware en el framebuffer. |
| `0x1000_002C` (`268435500`) | R/W | `PPU_RECT_W` — Ancho en píxeles del rectángulo hardware. |
| `0x1000_0030` (`268435504`) | R/W | `PPU_RECT_H` — Alto en píxeles del rectángulo hardware. |
| `0x1000_0034` (`268435508`) | W | `PPU_RECT_COLOR` — Al escribir un índice de paleta (0..255), rellena el rectángulo `(X, Y, W, H)` en el framebuffer. |
| `0x1000_0040` (`268435520`) | R/W | `APU_CH0_FREQ` — Frecuencia en Hz del canal 0 de onda cuadrada (`0` = silencio). |
| `0x1000_0044` (`268435524`) | W | `APU_CH0_DUR` — Duración en frames (60 Hz) del canal 0 (dispara el sonido). |
| `0x1000_0048` (`268435528`) | R/W | `APU_CH1_FREQ` — Frecuencia en Hz del canal 1 de onda cuadrada (`0` = silencio). |
| `0x1000_004C` (`268435532`) | W | `APU_CH1_DUR` — Duración en frames (60 Hz) del canal 1 (dispara el sonido). |
| `0x1000_0050` (`268435536`) | R | `SYS_RNG` — Generador pseudoaleatorio hardware LFSR de 32 bits (avanza en cada lectura). |
| `0x1000_1000` – `0x1000_13FF` | R/W | **Tabla OAM** — 64 sprites × 16 bytes (ver §4). |
| `0x1000_2000` – `0x1000_27FF` | R/W | **Tilemap** — 32 columnas × 16 filas = 512 palabras de 32 bits (ver §5). |
| `0x1001_0000` – `0x1003_57FF` | R/W | **Framebuffer directo** — 240 × 160 = 38 400 palabras de 32 bits (`0x1001_0000 + (y*240 + x)*4`). |
| `0xFFFF_0000` | W | `UART_CHAR` — Salida de carácter ASCII (compatible 1:1 con ChPU v1.0 RTL). |
| `0xFFFF_0004` | W | `UART_INT` — Salida de entero con signo + `\n` (compatible 1:1 con ChPU v1.0 RTL). |

---

## 3. Mando / Gamepad (`PAD_STATE` @ `0x1000_0008`)

Cada bit a `1` indica que el botón está pulsado en el frame actual:

| Bit | Máscara | Botón | Teclas de PC mapeadas |
|---|---|---|---|
| 0 | `1` (`0x01`) | `ARRIBA` | `↑` / `W` |
| 1 | `2` (`0x02`) | `ABAJO` | `↓` / `S` |
| 2 | `4` (`0x04`) | `IZQ` | `←` / `A` |
| 3 | `8` (`0x08`) | `DER` | `→` / `D` |
| 4 | `16` (`0x10`) | `A` | `Z` / `J` / `Espacio` |
| 5 | `32` (`0x20`) | `B` | `X` / `K` |
| 6 | `64` (`0x40`) | `START` | `Enter` |
| 7 | `128` (`0x80`) | `SELECT` | `Shift` / `Tab` |

---

## 4. Tabla OAM de Sprites (`0x1000_1000` – `0x1000_13FF`)

Contiene **64 ranuras** (`i = 0..63`), cada una de 4 palabras (16 bytes) en `base = 0x1000_1000 + i * 16`:

| Offset | Campo | Tipo | Descripción |
|---|---|---|---|
| `+0` | `sprite_id` | `u32` | Índice del sprite dentro del banco de sprites del cartucho `.chb`. |
| `+4` | `x` | `i32` | Coordenada X en pantalla (con recorte automático fuera de `0..240`). |
| `+8` | `y` | `i32` | Coordenada Y en pantalla (con recorte automático fuera de `0..160`). |
| `+12` | `flags` | `u32` | Banderas de renderizado: |

**Bits de `flags`:**
- Bit 0 (`1`): `VISIBLE` — Si es `0`, el sprite no se dibuja.
- Bit 1 (`2`): `FLIP_X` — Volteo horizontal.
- Bit 2 (`4`): `FLIP_Y` — Volteo vertical.
- Bit 3 (`8`): `FLASH_WHITE` — Pinta todos los píxeles no transparentes en blanco puro (`#FFFFFF`), ideal para feedback de daño.
- Bit 4 (`16`): `PRIORITY_BACK` — Dibuja el sprite detrás del tilemap (p. ej. luna o elementos de fondo).

---

## 5. Tilemap (`0x1000_2000` – `0x1000_27FF`)

Matriz de **32 × 16 tiles** (cada tile mide 16×16 píxeles → plano de 512×256 píxeles con scroll por `PPU_SCROLL_X` / `PPU_SCROLL_Y`):
- Dirección del tile `(tx, ty)`: `0x1000_2000 + (ty * 32 + tx) * 4`.
- Valor `0`: celda vacía (transparente).
- Valor `N > 0`: dibuja el sprite con índice `N - 1` del banco de sprites del cartucho.

---

## 6. Formato de Cartucho `.chb`

Formato binario Little-Endian con cabecera mágica `"CHQB"`:

| Offset | Tamaño | Campo | Descripción |
|---|---|---|---|
| `0x00` | 4 bytes | `magic` | `"CHQB"` (`0x43 0x48 0x51 0x42`) |
| `0x04` | 2 bytes | `version` | Versión del formato (`1`) |
| `0x06` | 2 bytes | `flags` | Reservado (`0`) |
| `0x08` | 4 bytes | `entry_pc` | Dirección inicial de `PC` (normalmente `0x0000_0000`) |
| `0x0C` | 4 bytes | `code_words` | Número de palabras de 32 bits de código máquina ChPU |
| `0x10` | 4 bytes | `sprite_count` | Número de sprites en el banco de sprites |
| `0x14` | 32 bytes | `title` | Título UTF-8 del cartucho (relleno con ceros) |
| `0x34` | `code_words * 4` | `code` | Instrucciones ChPU de 32 bits (Little-Endian) |
| sig. | `256 * 4` (1024 B) | `palette` | Paleta de 256 entradas RGBA (`[R, G, B, A]` por color; índice `0` = transparente) |
| sig. | variable | `sprites` | `sprite_count` entradas secuenciales: `width: u16`, `height: u16`, `pixels: [u8; width * height]` |
