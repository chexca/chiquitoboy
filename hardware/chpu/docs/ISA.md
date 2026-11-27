# Especificación de la Arquitectura ISA — ChPU v1.0

**ChPU** (*Chiquito Processing Unit*) es un procesador RISC monociclo de 32 bits basado en arquitectura Harvard e inspirado en MIPS/MARS, diseñado para su implementación en Verilog sintetizable, simulación con `iverilog`/`vvp` y síntesis en FPGA, junto con su ensamblador nativo `chasm` (archivos `.chasm`).

---

## 1. Visión general de la arquitectura

| Característica | Especificación ChPU v1.0 |
|---|---|
| **Tipo de arquitectura** | RISC monociclo (CPI = 1), load-store, 32 bits |
| **Modelo de memoria** | Arquitectura Harvard (memorias de instrucciones y datos separadas) |
| **Capacidad de `IMEM`** | 256 KB (65 536 palabras de 32 bits) |
| **Capacidad de `DMEM`** | 256 KB (65 536 palabras de 32 bits) |
| **Longitud de instrucción** | Fija, 32 bits (4 bytes) |
| **Direccionamiento** | Por byte, alineado a palabra de 4 bytes (`addr[1:0] == 2'b00`) |
| **Contador de programa (`PC`)** | 32 bits, inicializado a `0x0000_0000`, incremento normal `PC + 4` |
| **Banco de registros** | 32 registros de propósito general de 32 bits (`$r0`–`$r31`) |
| **Orden de bytes (Endianness)** | Little-Endian a nivel de palabra/byte en memoria |
| **Periféricos integrados** | Salida UART mapeada en memoria (MMIO) y por instrucción dedicada (`JARL`/`JARLC`) |
| **Objetivo de implementación** | Verilog sintetizable compatible con `iverilog`/`vvp` y FPGA |

---

## 2. Banco de 32 Registros (32 bits)

La ChPU dispone de 32 registros de 32 bits (`$r0` a `$r31`). El registro `$r0` está cableado permanentemente a `0x0000_0000`; cualquier escritura sobre él es ignorada por hardware. En reset, `$sp` (`$r29`) se inicializa a `0x0003_FFFC` (última palabra alineada de `DMEM`) y el resto de registros de trabajo a `0x0000_0000`.

| Número | Nombre numérico | Alias simbólico(s) | Uso en la ABI | Preservado entre llamadas |
|---|---|---|---|---|
| `0` | `$r0` | `$cero`, `$zero` | Constante `0` cableada por hardware (escrituras ignoradas) | N/A (inmutable) |
| `1` | `$r1` | `$at` | Reservado para el ensamblador `chasm` (expansión de pseudo-instrucciones) | No (scratch del ensamblador) |
| `2`–`3` | `$r2`–`$r3` | `$v0`–`$v1` | Valores de retorno de funciones | No (*caller-saved*) |
| `4`–`7` | `$r4`–`$r7` | `$a0`–`$a3` | Argumentos de función (`0..3`) | No (*caller-saved*) |
| `8`–`15` | `$r8`–`$r15` | `$t0`–`$t7` | Registros temporales | No (*caller-saved*) |
| `16`–`23` | `$r16`–`$r23` | `$s0`–`$s7` | Registros guardados entre llamadas | **Sí (*callee-saved*)** |
| `24`–`25` | `$r24`–`$r25` | `$t8`–`$t9` | Registros temporales adicionales | No (*caller-saved*) |
| `26`–`27` | `$r26`–`$r27` | `$k0`–`$k1` | Reservados para rutinas de kernel / traps | N/A |
| `28` | `$r28` | `$gp` | *Global Pointer* (puntero a zona de datos globales) | **Sí (*callee-saved*)** |
| `29` | `$r29` | `$sp` | *Stack Pointer* (reset a `0x0003_FFFC`, crece hacia abajo) | **Sí (*callee-saved*)** |
| `30` | `$r30` | `$fp` | *Frame Pointer* (puntero al marco de pila actual) | **Sí (*callee-saved*)** |
| `31` | `$r31` | `$ra` | *Return Address* (escrito automáticamente por `ALATAQUERL` / `JAL`) | **Sí (*callee-saved* si la función realiza llamadas)** |

---

## 3. Formatos de Instrucción (32 bits)

Todas las instrucciones tienen un ancho fijo de 32 bits y siguen exactamente uno de tres formatos: **R** (Registro), **I** (Inmediato) o **J** (Salto incondicional).

### 3.1 Formato R (Registro)

Utilizado para operaciones aritmético-lógicas entre registros, desplazamientos y saltos indirectos por registro (`TALUEGOLUCAS`). El campo `opcode` es siempre `6'h00` (`000000`), y la operación concreta se determina mediante el campo `funct`.

```text
 31      26 25    21 20    16 15    11 10     6 5       0
+----------+--------+--------+--------+--------+---------+
|  opcode  |   rs   |   rt   |   rd   | shamt  |  funct  |
+----------+--------+--------+--------+--------+---------+
   6 bits    5 bits   5 bits   5 bits   5 bits   6 bits
   (6'h00)
```

- `opcode` `[31:26]`: siempre `6'h00`.
- `rs` `[25:21]`: registro fuente 1 (5 bits).
- `rt` `[20:16]`: registro fuente 2 (5 bits).
- `rd` `[15:11]`: registro destino (5 bits).
- `shamt` `[10:6]`: cantidad de desplazamiento (*shift amount*, 0–31), usado en `DESPLIZQ` y `DESPLDER`.
- `funct` `[5:0]`: código de función ALU o de control (6 bits).

### 3.2 Formato I (Inmediato)

Utilizado para operaciones con inmediato, accesos a memoria (`CARGARL`, `GUARDARL`), saltos condicionales relativos al `PC` (`TEDACUEN`, `SINORL`) e instrucciones de control/UART (`JARL`, `QUIETORL`).

```text
 31      26 25    21 20    16 15                        0
+----------+--------+--------+---------------------------+
|  opcode  |   rs   |   rt   |            imm            |
+----------+--------+--------+---------------------------+
   6 bits    5 bits   5 bits            16 bits
```

- `opcode` `[31:26]`: código de operación (6 bits).
- `rs` `[25:21]`: registro fuente / dirección base (5 bits).
- `rt` `[20:16]`: registro destino o dato a almacenar en `GUARDARL` (5 bits).
- `imm` `[15:0]`: valor inmediato de 16 bits.
  - Extensión de signo (`sign_ext(imm)`): `{{16{imm[15]}}, imm}`.
  - Extensión con ceros (`zero_ext(imm)`): `{16'h0000, imm}`.

### 3.3 Formato J (Salto incondicional)

Utilizado para saltos directos e invocación de subrutinas (`SALTARL`, `ALATAQUERL`).

```text
 31      26 25                                          0
+----------+---------------------------------------------+
|  opcode  |                   target                    |
+----------+---------------------------------------------+
   6 bits                      26 bits
```

- `opcode` `[31:26]`: código de operación (`6'h02` o `6'h03`).
- `target` `[25:0]`: dirección de palabra de 26 bits. El cálculo de la dirección destino efectiva es:

```text
PC_plus4 = PC + 4
PC_next  = {PC_plus4[31:28], target, 2'b00}
```

---

## 4. Repertorio completo de Instrucciones

En toda esta sección se utiliza la notación:
- `PC_plus4 = PC + 4`
- `sign_ext(imm) = {{16{imm[15]}}, imm}`
- `zero_ext(imm) = {16'h0000, imm}`
- `MEM[addr]`: palabra de 32 bits en la dirección de byte `addr` (alineada a 4 bytes).

### 4.1 Instrucciones de Formato R (`opcode = 6'h00`)

| Mnemónico `chasm` | Alias MIPS | `opcode` | `funct` | Sintaxis `.chasm` | Semántica RTL |
|---|---|---|---|---|---|
| `SUMARL` | `ADD` | `6'h00` | `6'h20` | `SUMARL rd, rs, rt` | `rd = rs + rt` |
| `RESTARL` | `SUB` | `6'h00` | `6'h22` | `RESTARL rd, rs, rt` | `rd = rs - rt` |
| `MULTIRL` | `MUL` | `6'h00` | `6'h18` | `MULTIRL rd, rs, rt` | `rd = (rs * rt)[31:0]` |
| `DIVIRL` | `DIV` | `6'h00` | `6'h1A` | `DIVIRL rd, rs, rt` | `rd = (rt != 0) ? ($signed(rs) / $signed(rt)) : 0` |
| `MODURL` | `REM` | `6'h00` | `6'h1B` | `MODURL rd, rs, rt` | `rd = (rt != 0) ? ($signed(rs) % $signed(rt)) : 0` |
| `YRL` | `AND` | `6'h00` | `6'h24` | `YRL rd, rs, rt` | `rd = rs & rt` |
| `ORL` | `OR` | `6'h00` | `6'h25` | `ORL rd, rs, rt` | `rd = rs | rt` |
| `XORL` | `XOR` | `6'h00` | `6'h26` | `XORL rd, rs, rt` | `rd = rs ^ rt` |
| `MENORL` | `SLT` | `6'h00` | `6'h2A` | `MENORL rd, rs, rt` | `rd = ($signed(rs) < $signed(rt)) ? 1 : 0` |
| `DESPLIZQ` | `SLL` | `6'h00` | `6'h00` | `DESPLIZQ rd, rt, shamt` | `rd = rt << shamt` (`0x0000_0000` equivale a `NOP`) |
| `DESPLDER` | `SRL` | `6'h00` | `6'h02` | `DESPLDER rd, rt, shamt` | `rd = rt >> shamt` (desplazamiento lógico sin signo) |
| `TALUEGOLUCAS` | `JR` | `6'h00` | `6'h08` | `TALUEGOLUCAS [rs]` | `PC = rs` (si se omite `rs` en `.chasm`, `chasm` usa `$ra` / `$r31`) |

> **Notas sobre Formato R:**
> - En `DIVIRL` y `MODURL`, la división por cero no genera excepción hardware: devuelve `0` de forma determinista.
> - En `DESPLIZQ` y `DESPLDER`, el operando fuente es `rt` y el campo `rs` se codifica como `5'd0`.
> - La palabra nula `0x0000_0000` decodifica como `DESPLIZQ $r0, $r0, 0`, que actúa como `NOP` sin efecto observable.
> - En `TALUEGOLUCAS`, los campos `rt`, `rd` y `shamt` se codifican como `0`.

### 4.2 Instrucciones de Formato I

| Mnemónico `chasm` | Alias MIPS | `opcode` | Sintaxis `.chasm` | Semántica RTL |
|---|---|---|---|---|
| `SUMARLI` | `ADDI` | `6'h08` | `SUMARLI rt, rs, imm` | `rt = rs + sign_ext(imm)` |
| `MENORLI` | `SLTI` | `6'h0A` | `MENORLI rt, rs, imm` | `rt = ($signed(rs) < sign_ext(imm)) ? 1 : 0` |
| `YRLI` | `ANDI` | `6'h0C` | `YRLI rt, rs, imm` | `rt = rs & zero_ext(imm)` |
| `ORLI` | `ORI` | `6'h0D` | `ORLI rt, rs, imm` | `rt = rs | zero_ext(imm)` |
| `CARGAALTA` | `LUI` | `6'h0F` | `CARGAALTA rt, imm` | `rt = {imm, 16'h0000}` (`rs = 5'd0`) |
| `CARGARL` | `LW` | `6'h23` | `CARGARL rt, imm(rs)` | `rt = MEM[rs + sign_ext(imm)]` |
| `GUARDARL` | `SW` | `6'h2B` | `GUARDARL rt, imm(rs)` | `MEM[rs + sign_ext(imm)] = rt` |
| `TEDACUEN` | `BEQ` | `6'h04` | `TEDACUEN rs, rt, etiq` | `if (rs == rt) PC = PC + 4 + (sign_ext(imm) << 2)` |
| `SINORL` | `BNE` | `6'h05` | `SINORL rs, rt, etiq` | `if (rs != rt) PC = PC + 4 + (sign_ext(imm) << 2)` |

> **Notas sobre Formato I:**
> - En `TEDACUEN` y `SINORL`, el campo `imm` almacena el desplazamiento relativo en palabras respecto a `PC + 4`. El rango de salto condicional es $[-32768, +32767]$ palabras ($\pm 128\text{ KB}$ respecto a `PC + 4`).
> - En `CARGAALTA`, el campo `rs` se codifica como `5'd0`.

### 4.3 Instrucciones de Formato J

| Mnemónico `chasm` | Alias MIPS | `opcode` | Sintaxis `.chasm` | Semántica RTL |
|---|---|---|---|---|
| `SALTARL` | `J` | `6'h02` | `SALTARL etiq` | `PC = {PC_plus4[31:28], target, 2'b00}` |
| `ALATAQUERL` | `JAL` | `6'h03` | `ALATAQUERL etiq` | `$ra = PC + 4; PC = {PC_plus4[31:28], target, 2'b00}` |

### 4.4 Instrucciones de Control y MMIO UART

Las instrucciones de control y salida directa usan el **Formato I** con opcodes reservados en la parte alta del espacio de codificación (`6'h3E` y `6'h3F`):

| Mnemónico `chasm` | Alias | `opcode` | Codificación de campos | Sintaxis `.chasm` | Semántica RTL |
|---|---|---|---|---|---|
| `JARL` | `OUT` | `6'h3E` | `rs` = registro a emitir, `rt = 5'd0`, `imm = 16'h0000` | `JARL rs` | Emite `rs` por UART en **modo entero con signo + `\n`** (`uart_valid = 1, uart_mode = 0`) |
| `JARLC` *(variante)* | `OUTC` | `6'h3E` | `rs` = registro a emitir, `rt = 5'd0`, `imm = 16'h0001` | `JARLC rs` | Emite `rs[7:0]` por UART en **modo carácter ASCII** (`uart_valid = 1, uart_mode = 1`) |
| `QUIETORL` | `HALT` | `6'h3F` | `rs = 5'd0`, `rt = 5'd0`, `imm = 16'h0000` | `QUIETORL` | Detiene el procesador (`halted = 1`, congela `PC`) |

```text
JARL / JARLC (opcode = 6'h3E):
 31      26 25    21 20    16 15                        0
+----------+--------+--------+---------------------------+
|  6'h3E   |   rs   |  5'd0  |  16'h0000 (int) / 1 (chr) |
+----------+--------+--------+---------------------------+

QUIETORL (opcode = 6'h3F):
 31      26 25    21 20    16 15                        0
+----------+--------+--------+---------------------------+
|  6'h3F   |  5'd0  |  5'd0  |         16'h0000          |
+----------+--------+--------+---------------------------+
```

> **Comportamiento de `QUIETORL`:** Una vez ejecutada, el bit interno `halted` pasa a `1`, impidiendo cualquier escritura posterior en el banco de registros, en `DMEM` o en UART, y congelando `PC` hasta el siguiente reset.

---

## 5. Mapa de Memoria y MMIO UART

La ChPU implementa **espacios separados** para instrucciones (`IMEM`) y datos (`DMEM`) bajo arquitectura Harvard. El espacio de direcciones de datos incluye además registros mapeados en memoria (MMIO) para la interfaz de salida UART.

### 5.1 Espacio de Instrucciones (`IMEM`)

| Rango de direcciones | Tamaño | Descripción |
|---|---|---|
| `0x0000_0000` – `0x0003_FFFF` | 256 KB (65 536 × 32 bits) | Memoria de programa (solo lectura en ejecución). Vector de reset en `0x0000_0000`. |

La indexación física en Verilog utiliza los bits `PC[17:2]` (16 bits de índice de palabra).

### 5.2 Espacio de Datos (`DMEM`) y Periféricos MMIO

| Rango de direcciones | Nombre | Acceso | Tamaño / Función |
|---|---|---|---|
| `0x0000_0000` – `0x0003_FFFF` | `DMEM` | Lectura / Escritura (`CARGARL` / `GUARDARL`) | 256 KB (65 536 palabras de 32 bits). La pila crece desde `0x0003_FFFC` hacia `0x0000_0000`. |
| `0x0004_0000` – `0x0FFF_FFFF` | *Sin asignar* | — | Espacio reservado (lecturas devuelven `0x0000_0000`; escrituras en `DMEM` bloqueadas por decodificación). |
| `0x1000_0000` – `0xFFFE_FFFF` | *Zona MMIO libre (ChiquitoBoy)* | Según periférico | Espacio MMIO libre reservado para periféricos externos compatibles con ChiquitoBoy (el núcleo base impide aliasing/escrituras en `DMEM`). |
| `0xFFFF_0000` | `UART_CHAR` | Solo escritura (`GUARDARL`) | Emite `data[7:0]` como carácter ASCII con `uart_valid = 1`, `uart_mode = 1`. |
| `0xFFFF_0004` | `UART_INT` | Solo escritura (`GUARDARL`) | Emite `data[31:0]` como entero de 32 bits con signo seguido de `\n` con `uart_valid = 1`, `uart_mode = 0`. |

```text
Espacio de Instrucciones (Harvard IMEM)     Espacio de Datos (Harvard DMEM + MMIO)
+-----------------------------------+       +-----------------------------------+ 0x0000_0000
| 0x0000_0000: Vector de Reset      |       | 0x0000_0000: Datos estáticos      |
| ...                               |       | ...                               |
| 65536 palabras de 32 bits (256 KB)|       | 65536 palabras de 32 bits (256 KB)|
| ...                               |       |               ^ Pila crece arriba |
| 0x0003_FFFC: Última instrucción   |       | 0x0003_FFFC: Tope inicial de $sp  |
+-----------------------------------+       +-----------------------------------+ 0x0003_FFFF
                                            | 0x0004_0000 - 0x0FFF_FFFF         |
                                            | (Sin asignar / Sin aliasing)      |
                                            +-----------------------------------+ 0x1000_0000
                                            | 0x1000_0000 - 0xFFFE_FFFF         |
                                            | Zona MMIO libre (ChiquitoBoy)     |
                                            +-----------------------------------+ 0xFFFF_0000
                                            | 0xFFFF_0000: UART_CHAR (mode = 1) |
                                            | 0xFFFF_0004: UART_INT  (mode = 0) |
                                            +-----------------------------------+ 0xFFFF_0007
```

> **Equivalencia entre MMIO y `JARL`/`JARLC`:**
> Escribir en `0xFFFF_0004` con `GUARDARL` genera las mismas señales de salida UART (`uart_valid = 1`, `uart_mode = 0`, `uart_data = rs`) que ejecutar `JARL rs`. De forma análoga, escribir en `0xFFFF_0000` equivale a ejecutar `JARLC rs` (`uart_valid = 1`, `uart_mode = 1`, `uart_data = rs`). El uso de MMIO permite abstraer la E/S como punteros de memoria estándar en código de alto nivel o código estilo MIPS, mientras que `JARL`/`JARLC` ofrecen una forma compacta de una sola instrucción.

---

## 6. Pseudo-instrucciones de `chasm`

El ensamblador `chasm` traduce automáticamente las siguientes pseudo-instrucciones a una o más instrucciones reales de la ISA, utilizando `$r1` (`$at`) como registro auxiliar cuando es necesario (y `$r0`/`$cero` como fuente nula):

| Pseudo-instrucción | Alias | Expansión en instrucciones reales | Descripción |
|---|---|---|---|
| `NOP` | — | `DESPLIZQ $r0, $r0, 0` | No operación (`0x0000_0000`) |
| `MOV rd, rs` | `COPIARL rd, rs` | `SUMARL rd, rs, $cero` | Copia el contenido de `rs` en `rd` |
| `LI rt, imm` | `CARGAIMM rt, imm` | Si `-32768 <= imm <= 32767`: `SUMARLI rt, $cero, imm`<br>Si `0 <= imm <= 65535`: `ORLI rt, $cero, imm`<br>En 32 bits: `CARGAALTA rt, (imm >> 16)` + `ORLI rt, rt, (imm & 0xFFFF)` | Carga un inmediato de 16 o 32 bits en `rt` |
| `LA rt, etiq` | — | `CARGAALTA rt, hi(addr)` + `ORLI rt, rt, lo(addr)` *(o `SUMARLI rt, $cero, addr` si `addr < 0x8000`)* | Carga la dirección de una etiqueta en `rt` |
| `NEG rd, rs` | — | `RESTARL rd, $cero, rs` | Complemento a dos (`rd = -rs`) |
| `NOT rd, rs` | — | `SUMARLI $at, $cero, -1` + `XORL rd, rs, $at` | Negación bit a bit (`rd = ~rs`) |
| `B etiq` | — | `TEDACUEN $cero, $cero, etiq` | Salto incondicional relativo al `PC` |
| `BEQZ rs, etiq` | — | `TEDACUEN rs, $cero, etiq` | Salta si `rs == 0` |
| `BNEZ rs, etiq` | — | `SINORL rs, $cero, etiq` | Salta si `rs != 0` |
| `BLT rs, rt, etiq` | — | `MENORL $at, rs, rt` + `SINORL $at, $cero, etiq` | Salta si `$signed(rs) < $signed(rt)` |
| `BGT rs, rt, etiq` | — | `MENORL $at, rt, rs` + `SINORL $at, $cero, etiq` | Salta si `$signed(rs) > $signed(rt)` |
| `BLE rs, rt, etiq` | — | `MENORL $at, rt, rs` + `TEDACUEN $at, $cero, etiq` | Salta si `$signed(rs) <= $signed(rt)` |
| `BGE rs, rt, etiq` | — | `MENORL $at, rs, rt` + `TEDACUEN $at, $cero, etiq` | Salta si `$signed(rs) >= $signed(rt)` |
| `RET` | `TALUEGOLUCAS` | `TALUEGOLUCAS $ra` | Retorno de subrutina usando `$ra` |
| `JARLC rs` | `OUTC rs` | `JARL` (`opcode = 6'h3E`, `imm = 16'h0001`) | Emite `rs[7:0]` como carácter ASCII |

---

## 7. Convención de llamada (ABI) para funciones y recursión

Para garantizar la interoperabilidad entre funciones anidadas y recursivas en `.chasm`, se adopta la siguiente ABI estándar estilo MIPS:

### 7.1 Paso de parámetros y valores de retorno
- Los primeros 4 argumentos se pasan en `$a0`–`$a3` (`$r4`–`$r7`). Si una función recibe más de 4 argumentos, los adicionales se colocan en la pila por encima de `$sp` antes de `ALATAQUERL`.
- Los valores de retorno se devuelven en `$v0`–`$v1` (`$r2`–`$r3`).

### 7.2 Responsabilidades Caller vs. Callee
- **Registros *caller-saved*** (`$t0`–`$t9`, `$a0`–`$a3`, `$v0`–`$v1`): la función invocada puede sobrescribirlos libremente. Si el invocador (*caller*) necesita preservar alguno tras un `ALATAQUERL`, debe guardarlo en su propio marco de pila antes de llamar.
- **Registros *callee-saved*** (`$s0`–`$s7`, `$gp`, `$sp`, `$fp`, `$ra`): deben tener el mismo valor al salir de la función que al entrar. Cualquier función no-hoja (o recursiva) que invoque a otras funciones mediante `ALATAQUERL` **debe** guardar `$ra` en la pila en su prólogo y restaurarlo en su epílogo.

### 7.3 Estructura del marco de pila (*Stack Frame*)

La pila comienza en `0x0003_FFFC` y crece hacia direcciones menores (`$sp` decrece en múltiplos de 4 bytes para mantener alineación a palabra):

```text
Direcciones altas
+-------------------------------+  <- $sp anterior (antes de la llamada)
| Argumentos adicionales (>4)   |  (si existen)
+-------------------------------+
| $ra guardado                  |  [ $sp + (N - 4) ]  <- $fp apunta aquí
+-------------------------------+
| $fp anterior guardado         |  [ $sp + (N - 8) ]
+-------------------------------+
| $s0..$s7 guardados            |  [ $sp + ...     ]
+-------------------------------+
| Variables locales / temporales|  [ $sp + 0       ]  <- $sp actual
+-------------------------------+
Direcciones bajas (crecimiento de la pila)
```

### 7.4 Plantilla de prólogo y epílogo recursivo

Para una función recursiva que utiliza `$s0` y realiza llamadas anidadas (`N = 12` bytes):

```asm
; Prólogo: reservar 12 bytes y guardar $ra, $fp y $s0
SUMARLI  $sp, $sp, -12
GUARDARL $ra, 8($sp)
GUARDARL $fp, 4($sp)
GUARDARL $s0, 0($sp)
SUMARLI  $fp, $sp, 8

; ... cuerpo de la función ...

; Epílogo: restaurar $s0, $fp, $ra y liberar marco de pila
CARGARL  $s0, 0($sp)
CARGARL  $fp, 4($sp)
CARGARL  $ra, 8($sp)
SUMARLI  $sp, $sp, 12
TALUEGOLUCAS                ; retorna a $ra
```

---

## 8. Ejemplo completo en `.chasm`

El siguiente programa completo calcula de forma recursiva el factorial de `5` (`5! = 120`), imprime el texto `"5! = "` carácter a carácter usando `JARLC`, imprime el resultado entero `120` seguido de salto de línea usando `JARL`, demuestra opcionalmente una escritura MMIO en `UART_CHAR` (`0xFFFF_0000`) y finaliza ordenadamente con `QUIETORL`.

```asm
; ============================================================================
; Programa de ejemplo ChPU v1.0 (.chasm)
; Calcula fact(5) de forma recursiva y muestra "5! = 120\n" por UART
; ============================================================================

main:
    ; Calcular fact(5)
    SUMARLI    $a0, $cero, 5       ; $a0 = 5 (argumento n)
    ALATAQUERL fact                ; $v0 = fact(5) = 120
    SUMARL     $s0, $v0, $cero     ; Guardar resultado en $s0 (callee-saved)

    ; Imprimir prefijo "5! = " usando JARLC (modo carácter ASCII)
    SUMARLI    $t0, $cero, 53      ; '5' (0x35)
    JARLC      $t0
    SUMARLI    $t0, $cero, 33      ; '!' (0x21)
    JARLC      $t0
    SUMARLI    $t0, $cero, 32      ; ' ' (0x20)
    JARLC      $t0
    SUMARLI    $t0, $cero, 61      ; '=' (0x3D)
    JARLC      $t0
    SUMARLI    $t0, $cero, 32      ; ' ' (0x20)
    JARLC      $t0

    ; Imprimir resultado entero (120 + '\n') con JARL
    JARL       $s0                 ; Emite "120\n"

    ; Ejemplo equivalente usando MMIO UART_CHAR (0xFFFF_0000): emite '*'
    CARGAALTA  $t1, 0xFFFF         ; $t1 = 0xFFFF_0000 (base MMIO)
    SUMARLI    $t0, $cero, 42      ; '*' (0x2A)
    GUARDARL   $t0, 0($t1)         ; Escritura en 0xFFFF_0000 -> UART_CHAR

    QUIETORL                       ; Detiene la CPU (halted = 1)

; ----------------------------------------------------------------------------
; Función recursiva: int fact(int n)
; Entrada:  $a0 = n
; Salida:   $v0 = n!
; Clobbers: $t0, $a0
; Preserva: $ra, $fp, $s0
; ----------------------------------------------------------------------------
fact:
    ; Prólogo (marco de 12 bytes)
    SUMARLI    $sp, $sp, -12
    GUARDARL   $ra, 8($sp)
    GUARDARL   $fp, 4($sp)
    GUARDARL   $s0, 0($sp)
    SUMARLI    $fp, $sp, 8

    ; Caso base: si n < 2, devolver 1
    MENORLI    $t0, $a0, 2         ; $t0 = (n < 2) ? 1 : 0
    SINORL     $t0, $cero, fact_base

    ; Caso recursivo: n * fact(n - 1)
    SUMARL     $s0, $a0, $cero     ; $s0 = n
    SUMARLI    $a0, $a0, -1        ; $a0 = n - 1
    ALATAQUERL fact                ; $v0 = fact(n - 1)
    MULTIRL    $v0, $s0, $v0       ; $v0 = n * fact(n - 1)
    SALTARL    fact_epilogo

fact_base:
    SUMARLI    $v0, $cero, 1       ; Retornar 1

fact_epilogo:
    ; Epílogo: restaurar registros y liberar pila
    CARGARL    $s0, 0($sp)
    CARGARL    $fp, 4($sp)
    CARGARL    $ra, 8($sp)
    SUMARLI    $sp, $sp, 12
    TALUEGOLUCAS                   ; Equivale a TALUEGOLUCAS $ra
```

> **Salida esperada en UART:**
> ```text
> 5! = 120
> *
> ```
