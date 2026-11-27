use std::collections::HashMap;
use std::fmt;

/// Error producido durante el ensamblado de código `.chasm`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChasmError {
    /// Número de línea (1-based) donde ocurrió el error (0 si es global).
    pub line: usize,
    /// Mensaje descriptivo con el estilo de Chiquito de la Calzada.
    pub message: String,
}

impl ChasmError {
    fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }

    fn fistro(line: usize, detail: impl fmt::Display) -> Self {
        Self::new(
            line,
            format!("¡Fistro pecador en la línea {line}! {detail}"),
        )
    }

    fn cobarderl_reg(line: usize, reg: &str) -> Self {
        Self::new(
            line,
            format!("¡Cobarderl! Registro inválido '{reg}' en la línea {line}, ¡pecador!"),
        )
    }

    fn no_puedor_label(line: usize, label: &str) -> Self {
        Self::new(
            line,
            format!("¡No puedor! Etiqueta desconocida '{label}' en la línea {line}, ¡te da cuen!"),
        )
    }
}

impl fmt::Display for ChasmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ChasmError {}

/// Representación intermedia de una línea de instrucción parseada en la pasada 1.
#[derive(Debug, Clone)]
struct ParsedLine {
    line_num: usize,
    word_idx: usize,
    mnemonic: String,
    operands: Vec<String>,
    word_count: usize,
}

/// Ensambla código fuente `.chasm` en una secuencia de palabras de 32 bits.
pub fn assemble(source: &str) -> Result<Vec<u32>, ChasmError> {
    let mut labels: HashMap<String, usize> = HashMap::new();
    let mut parsed_lines: Vec<ParsedLine> = Vec::new();
    let mut current_word_idx: usize = 0;

    // Pasada 1: extraer etiquetas, validar sintaxis básica y calcular tamaños exactos.
    for (idx, raw_line) in source.lines().enumerate() {
        let line_num = idx + 1;
        let stripped = strip_comments(raw_line);
        let mut rest = stripped.trim();

        // Consumir cero o más etiquetas al inicio de la línea (e.g. `etiq: NOP`).
        while let Some(colon_pos) = find_leading_label_colon(rest) {
            let label = &rest[..colon_pos];
            validate_label_name(line_num, label)?;
            if labels.insert(label.to_string(), current_word_idx).is_some() {
                return Err(ChasmError::fistro(
                    line_num,
                    format!("Etiqueta duplicada '{label}', ¡no puedor con dos iguales!"),
                ));
            }
            rest = rest[colon_pos + 1..].trim_start();
        }

        if rest.is_empty() {
            continue;
        }

        let (mnemonic, operands) = split_mnemonic_and_operands(line_num, rest)?;
        let word_count = instruction_word_count(line_num, &mnemonic, &operands)?;

        parsed_lines.push(ParsedLine {
            line_num,
            word_idx: current_word_idx,
            mnemonic,
            operands,
            word_count,
        });
        current_word_idx += word_count;
    }

    // Pasada 2: resolver etiquetas y emitir palabras de 32 bits.
    let mut words = Vec::with_capacity(current_word_idx);
    for item in &parsed_lines {
        emit_instruction(item, &labels, &mut words)?;
    }
    Ok(words)
}

/// Formatea las palabras de 32 bits en texto hexadecimal compatible con `$readmemh`.
pub fn format_hex(words: &[u32]) -> String {
    let mut out = String::with_capacity(words.len() * 9);
    for (i, w) in words.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&format!("{w:08x}"));
    }
    if !words.is_empty() {
        out.push('\n');
    }
    out
}

/// Elimina comentarios (`#`, `;`, `//`) respetando literales de carácter `'...'`.
fn strip_comments(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut in_char = false;
    let mut escaped = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_char {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'\'' {
                in_char = false;
            }
            i += 1;
            continue;
        }

        if b == b'\'' {
            in_char = true;
            i += 1;
            continue;
        }

        if b == b'#' || b == b';' {
            return &line[..i];
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

/// Busca `:` al inicio de `s` antes de cualquier espacio en blanco o comilla simple.
fn find_leading_label_colon(s: &str) -> Option<usize> {
    for (idx, ch) in s.char_indices() {
        if ch == ':' {
            return Some(idx);
        }
        if ch.is_whitespace() || ch == '\'' {
            return None;
        }
    }
    None
}

fn validate_label_name(line_num: usize, label: &str) -> Result<(), ChasmError> {
    let mut chars = label.chars();
    let Some(first) = chars.next() else {
        return Err(ChasmError::fistro(line_num, "Etiqueta vacía antes de ':'."));
    };
    if !(first.is_ascii_alphabetic() || first == '_')
        || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(ChasmError::fistro(
            line_num,
            format!("Nombre de etiqueta inválido '{label}'."),
        ));
    }
    Ok(())
}

/// Separa el mnemónico (en mayúsculas ASCII) y la lista de operandos separados por coma.
fn split_mnemonic_and_operands(
    line_num: usize,
    text: &str,
) -> Result<(String, Vec<String>), ChasmError> {
    let (mnem_raw, ops_raw) = match text.find(char::is_whitespace) {
        Some(pos) => (&text[..pos], text[pos..].trim()),
        None => (text, ""),
    };

    let mnemonic = mnem_raw.to_ascii_uppercase();
    if ops_raw.is_empty() {
        return Ok((mnemonic, Vec::new()));
    }

    // Dividir por comas fuera de literales de carácter `'...'`.
    let mut operands = Vec::new();
    let mut start = 0;
    let mut in_char = false;
    let mut escaped = false;

    for (idx, ch) in ops_raw.char_indices() {
        if in_char {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '\'' {
                in_char = false;
            }
            continue;
        }

        if ch == '\'' {
            in_char = true;
        } else if ch == ',' {
            let piece = ops_raw[start..idx].trim();
            if piece.is_empty() {
                return Err(ChasmError::fistro(
                    line_num,
                    "Operando vacío antes de la coma.",
                ));
            }
            operands.push(piece.to_string());
            start = idx + 1;
        }
    }

    if in_char {
        return Err(ChasmError::fistro(
            line_num,
            "Literal de carácter sin cerrar.",
        ));
    }

    let last = ops_raw[start..].trim();
    if last.is_empty() {
        return Err(ChasmError::fistro(
            line_num,
            "Coma sobrante al final de los operandos.",
        ));
    }
    operands.push(last.to_string());

    Ok((mnemonic, operands))
}

/// Valida el número de operandos y determina cuántas palabras ocupará la instrucción en la pasada 1.
fn instruction_word_count(
    line_num: usize,
    mnemonic: &str,
    operands: &[String],
) -> Result<usize, ChasmError> {
    match mnemonic {
        // R-format de 3 registros
        "SUMARL" | "ADD" | "RESTARL" | "SUB" | "MULTIRL" | "MUL" | "DIVIRL" | "DIV"
        | "MODURL" | "REM" | "YRL" | "AND" | "ORL" | "OR" | "XORL" | "XOR" | "MENORL" | "SLT" => {
            expect_argc(line_num, mnemonic, operands, 3)?;
            Ok(1)
        }
        // R-format de desplazamiento
        "DESPLIZQ" | "SLL" | "DESPLDER" | "SRL" => {
            expect_argc(line_num, mnemonic, operands, 3)?;
            Ok(1)
        }
        // JR (0 o 1 operando)
        "TALUEGOLUCAS" | "JR" => {
            if operands.len() > 1 {
                return Err(ChasmError::fistro(
                    line_num,
                    format!(
                        "'{mnemonic}' espera 0 o 1 operando, pero pusiste {}, ¡torpedo!",
                        operands.len()
                    ),
                ));
            }
            Ok(1)
        }
        // I-format ALU 3 operandos
        "SUMARLI" | "ADDI" | "MENORLI" | "SLTI" | "YRLI" | "ANDI" | "ORLI" | "ORI" => {
            expect_argc(line_num, mnemonic, operands, 3)?;
            Ok(1)
        }
        // LUI y memoria (2 operandos)
        "CARGAALTA" | "LUI" | "CARGARL" | "LW" | "GUARDARL" | "SW" => {
            expect_argc(line_num, mnemonic, operands, 2)?;
            Ok(1)
        }
        // Saltos condicionales (3 operandos)
        "TEDACUEN" | "BEQ" | "SINORL" | "BNE" => {
            expect_argc(line_num, mnemonic, operands, 3)?;
            Ok(1)
        }
        // Saltos incondicionales (1 operando)
        "SALTARL" | "J" | "ALATAQUERL" | "JAL" => {
            expect_argc(line_num, mnemonic, operands, 1)?;
            Ok(1)
        }
        // UART y HALT
        "JARL" | "OUT" | "JARLC" | "OUTC" => {
            expect_argc(line_num, mnemonic, operands, 1)?;
            Ok(1)
        }
        "QUIETORL" | "HALT" => {
            expect_argc(line_num, mnemonic, operands, 0)?;
            Ok(1)
        }
        // Pseudo-instrucciones de 1 palabra
        "NOP" => {
            expect_argc(line_num, mnemonic, operands, 0)?;
            Ok(1)
        }
        "MOVERL" | "MOVE" | "NEGARL" | "NEG" => {
            expect_argc(line_num, mnemonic, operands, 2)?;
            Ok(1)
        }
        // LI: 1 o 2 palabras según el rango de imm32
        "CARGARINM" | "LI" => {
            expect_argc(line_num, mnemonic, operands, 2)?;
            let val = parse_imm32(line_num, &operands[1])?;
            if (-32768..=32767).contains(&val) {
                Ok(1)
            } else {
                Ok(2)
            }
        }
        // Pseudo-saltos de 2 palabras
        "SALTARSI_MENOR"
        | "BLT"
        | "SALTARSI_MAYORIGUAL"
        | "BGE"
        | "SALTARSI_MAYOR"
        | "BGT"
        | "SALTARSI_MENORIGUAL"
        | "BLE" => {
            expect_argc(line_num, mnemonic, operands, 3)?;
            Ok(2)
        }
        // JARL_CHAR: 2 palabras
        "JARL_CHAR" => {
            expect_argc(line_num, mnemonic, operands, 1)?;
            Ok(2)
        }
        _ => Err(ChasmError::fistro(
            line_num,
            format!("Mnemónico desconocido '{mnemonic}', ¿qué me estás contando?"),
        )),
    }
}

fn expect_argc(
    line_num: usize,
    mnemonic: &str,
    operands: &[String],
    expected: usize,
) -> Result<(), ChasmError> {
    if operands.len() != expected {
        return Err(ChasmError::fistro(
            line_num,
            format!(
                "'{mnemonic}' necesita {expected} operando(s), pero me diste {}.",
                operands.len()
            ),
        ));
    }
    Ok(())
}

/// Emite las palabras máquina de una instrucción ya validada en la pasada 2.
fn emit_instruction(
    item: &ParsedLine,
    labels: &HashMap<String, usize>,
    out: &mut Vec<u32>,
) -> Result<(), ChasmError> {
    let line = item.line_num;
    let ops = &item.operands;
    let mnem = item.mnemonic.as_str();
    let start_len = out.len();

    match mnem {
        // Formato R: rd, rs, rt
        "SUMARL" | "ADD" => emit_r_alu(line, ops, 0x20, out)?,
        "RESTARL" | "SUB" => emit_r_alu(line, ops, 0x22, out)?,
        "MULTIRL" | "MUL" => emit_r_alu(line, ops, 0x18, out)?,
        "DIVIRL" | "DIV" => emit_r_alu(line, ops, 0x1A, out)?,
        "MODURL" | "REM" => emit_r_alu(line, ops, 0x1B, out)?,
        "YRL" | "AND" => emit_r_alu(line, ops, 0x24, out)?,
        "ORL" | "OR" => emit_r_alu(line, ops, 0x25, out)?,
        "XORL" | "XOR" => emit_r_alu(line, ops, 0x26, out)?,
        "MENORL" | "SLT" => emit_r_alu(line, ops, 0x2A, out)?,

        // Formato R desplazamientos: rd, rt, shamt
        "DESPLIZQ" | "SLL" => emit_r_shift(line, ops, 0x00, out)?,
        "DESPLDER" | "SRL" => emit_r_shift(line, ops, 0x02, out)?,

        // JR
        "TALUEGOLUCAS" | "JR" => {
            let rs = if ops.is_empty() {
                31
            } else {
                parse_register(line, &ops[0])?
            };
            out.push(encode_r(rs, 0, 0, 0, 0x08));
        }

        // Formato I con inmediato con signo
        "SUMARLI" | "ADDI" => emit_i_signed(line, ops, 0x08, out)?,
        "MENORLI" | "SLTI" => emit_i_signed(line, ops, 0x0A, out)?,

        // Formato I con inmediato sin signo
        "YRLI" | "ANDI" => emit_i_unsigned(line, ops, 0x0C, out)?,
        "ORLI" | "ORI" => emit_i_unsigned(line, ops, 0x0D, out)?,

        // LUI: rt, imm16
        "CARGAALTA" | "LUI" => {
            let rt = parse_register(line, &ops[0])?;
            let imm = parse_imm16_unsigned(line, &ops[1])?;
            out.push(encode_i(0x0F, 0, rt, imm));
        }

        // Memoria: rt, offset(rs)
        "CARGARL" | "LW" => emit_mem(line, ops, 0x23, out)?,
        "GUARDARL" | "SW" => emit_mem(line, ops, 0x2B, out)?,

        // Saltos condicionales: rs, rt, label_o_offset
        "TEDACUEN" | "BEQ" => {
            let rs = parse_register(line, &ops[0])?;
            let rt = parse_register(line, &ops[1])?;
            let off = resolve_branch_offset(line, item.word_idx, &ops[2], labels)?;
            out.push(encode_i(0x04, rs, rt, off));
        }
        "SINORL" | "BNE" => {
            let rs = parse_register(line, &ops[0])?;
            let rt = parse_register(line, &ops[1])?;
            let off = resolve_branch_offset(line, item.word_idx, &ops[2], labels)?;
            out.push(encode_i(0x05, rs, rt, off));
        }

        // Saltos incondicionales: label_o_addr
        "SALTARL" | "J" => {
            let target = resolve_jump_target(line, &ops[0], labels)?;
            out.push(encode_j(0x02, target));
        }
        "ALATAQUERL" | "JAL" => {
            let target = resolve_jump_target(line, &ops[0], labels)?;
            out.push(encode_j(0x03, target));
        }

        // Control y UART
        "JARL" | "OUT" => {
            let rs = parse_register(line, &ops[0])?;
            out.push(encode_i(0x3E, rs, 0, 0x0000));
        }
        "JARLC" | "OUTC" => {
            let rs = parse_register(line, &ops[0])?;
            out.push(encode_i(0x3E, rs, 0, 0x0001));
        }
        "QUIETORL" | "HALT" => {
            out.push(0x3F << 26);
        }

        // Pseudo-instrucciones
        "NOP" => {
            out.push(0x0000_0000);
        }
        "MOVERL" | "MOVE" => {
            let rd = parse_register(line, &ops[0])?;
            let rs = parse_register(line, &ops[1])?;
            out.push(encode_r(rs, 0, rd, 0, 0x20));
        }
        "NEGARL" | "NEG" => {
            let rd = parse_register(line, &ops[0])?;
            let rs = parse_register(line, &ops[1])?;
            out.push(encode_r(0, rs, rd, 0, 0x22));
        }
        "CARGARINM" | "LI" => {
            let rd = parse_register(line, &ops[0])?;
            let val = parse_imm32(line, &ops[1])?;
            if (-32768..=32767).contains(&val) {
                out.push(encode_i(0x08, 0, rd, (val as i16) as u16));
            } else {
                let raw = val as u32;
                let upper = ((raw >> 16) & 0xFFFF) as u16;
                let lower = (raw & 0xFFFF) as u16;
                out.push(encode_i(0x0F, 0, rd, upper));
                out.push(encode_i(0x0D, rd, rd, lower));
            }
        }
        "SALTARSI_MENOR" | "BLT" => {
            emit_pseudo_branch(line, item.word_idx, ops, false, 0x05, labels, out)?;
        }
        "SALTARSI_MAYORIGUAL" | "BGE" => {
            emit_pseudo_branch(line, item.word_idx, ops, false, 0x04, labels, out)?;
        }
        "SALTARSI_MAYOR" | "BGT" => {
            emit_pseudo_branch(line, item.word_idx, ops, true, 0x05, labels, out)?;
        }
        "SALTARSI_MENORIGUAL" | "BLE" => {
            emit_pseudo_branch(line, item.word_idx, ops, true, 0x04, labels, out)?;
        }
        "JARL_CHAR" => {
            let ch = parse_imm16_signed(line, &ops[0])?;
            out.push(encode_i(0x08, 0, 1, ch));
            out.push(encode_i(0x3E, 1, 0, 0x0001));
        }
        _ => {
            return Err(ChasmError::fistro(
                line,
                format!("Mnemónico desconocido '{mnem}'."),
            ));
        }
    }

    debug_assert_eq!(out.len() - start_len, item.word_count);
    Ok(())
}

fn emit_r_alu(
    line: usize,
    ops: &[String],
    funct: u8,
    out: &mut Vec<u32>,
) -> Result<(), ChasmError> {
    let rd = parse_register(line, &ops[0])?;
    let rs = parse_register(line, &ops[1])?;
    let rt = parse_register(line, &ops[2])?;
    out.push(encode_r(rs, rt, rd, 0, funct));
    Ok(())
}

fn emit_r_shift(
    line: usize,
    ops: &[String],
    funct: u8,
    out: &mut Vec<u32>,
) -> Result<(), ChasmError> {
    let rd = parse_register(line, &ops[0])?;
    let rt = parse_register(line, &ops[1])?;
    let shamt = parse_shamt(line, &ops[2])?;
    out.push(encode_r(0, rt, rd, shamt, funct));
    Ok(())
}

fn emit_i_signed(
    line: usize,
    ops: &[String],
    opcode: u8,
    out: &mut Vec<u32>,
) -> Result<(), ChasmError> {
    let rt = parse_register(line, &ops[0])?;
    let rs = parse_register(line, &ops[1])?;
    let imm = parse_imm16_signed(line, &ops[2])?;
    out.push(encode_i(opcode, rs, rt, imm));
    Ok(())
}

fn emit_i_unsigned(
    line: usize,
    ops: &[String],
    opcode: u8,
    out: &mut Vec<u32>,
) -> Result<(), ChasmError> {
    let rt = parse_register(line, &ops[0])?;
    let rs = parse_register(line, &ops[1])?;
    let imm = parse_imm16_unsigned(line, &ops[2])?;
    out.push(encode_i(opcode, rs, rt, imm));
    Ok(())
}

fn emit_mem(
    line: usize,
    ops: &[String],
    opcode: u8,
    out: &mut Vec<u32>,
) -> Result<(), ChasmError> {
    let rt = parse_register(line, &ops[0])?;
    let (offset, rs) = parse_mem_operand(line, &ops[1])?;
    out.push(encode_i(opcode, rs, rt, offset));
    Ok(())
}

fn emit_pseudo_branch(
    line: usize,
    word_idx: usize,
    ops: &[String],
    swap_operands: bool,
    branch_opcode: u8,
    labels: &HashMap<String, usize>,
    out: &mut Vec<u32>,
) -> Result<(), ChasmError> {
    let rs = parse_register(line, &ops[0])?;
    let rt = parse_register(line, &ops[1])?;
    let (left, right) = if swap_operands { (rt, rs) } else { (rs, rt) };
    // La segunda palabra de la pseudo-instrucción está en `word_idx + 1`.
    let off = resolve_branch_offset(line, word_idx + 1, &ops[2], labels)?;
    out.push(encode_r(left, right, 1, 0, 0x2A)); // MENORL $at, left, right
    out.push(encode_i(branch_opcode, 1, 0, off)); // BEQ/BNE $at, $r0, label
    Ok(())
}

#[inline]
fn encode_r(rs: u8, rt: u8, rd: u8, shamt: u8, funct: u8) -> u32 {
    ((rs as u32 & 0x1F) << 21)
        | ((rt as u32 & 0x1F) << 16)
        | ((rd as u32 & 0x1F) << 11)
        | ((shamt as u32 & 0x1F) << 6)
        | (funct as u32 & 0x3F)
}

#[inline]
fn encode_i(opcode: u8, rs: u8, rt: u8, imm: u16) -> u32 {
    ((opcode as u32 & 0x3F) << 26)
        | ((rs as u32 & 0x1F) << 21)
        | ((rt as u32 & 0x1F) << 16)
        | (imm as u32)
}

#[inline]
fn encode_j(opcode: u8, target: u32) -> u32 {
    ((opcode as u32 & 0x3F) << 26) | (target & 0x03FF_FFFF)
}

/// Parsea un nombre de registro case-insensitive (`$r0`..`$r31` y alias MIPS/ChPU).
fn parse_register(line: usize, raw: &str) -> Result<u8, ChasmError> {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();

    let named = match lower.as_str() {
        "$zero" | "$cero" => Some(0),
        "$at" => Some(1),
        "$v0" => Some(2),
        "$v1" => Some(3),
        "$a0" => Some(4),
        "$a1" => Some(5),
        "$a2" => Some(6),
        "$a3" => Some(7),
        "$t0" => Some(8),
        "$t1" => Some(9),
        "$t2" => Some(10),
        "$t3" => Some(11),
        "$t4" => Some(12),
        "$t5" => Some(13),
        "$t6" => Some(14),
        "$t7" => Some(15),
        "$s0" => Some(16),
        "$s1" => Some(17),
        "$s2" => Some(18),
        "$s3" => Some(19),
        "$s4" => Some(20),
        "$s5" => Some(21),
        "$s6" => Some(22),
        "$s7" => Some(23),
        "$t8" => Some(24),
        "$t9" => Some(25),
        "$k0" => Some(26),
        "$k1" => Some(27),
        "$gp" => Some(28),
        "$sp" => Some(29),
        "$fp" => Some(30),
        "$ra" => Some(31),
        _ => None,
    };
    if let Some(reg) = named {
        return Ok(reg);
    }

    if let Some(rest) = lower.strip_prefix("$r") {
        if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(num) = rest.parse::<u8>() {
                if num <= 31 {
                    return Ok(num);
                }
            }
        }
    }

    Err(ChasmError::cobarderl_reg(line, trimmed))
}

/// Parsea operando de memoria `offset(rs)` o `(rs)` (asumiendo offset 0).
fn parse_mem_operand(line: usize, raw: &str) -> Result<(u16, u8), ChasmError> {
    let s = raw.trim();
    let Some(open_idx) = s.find('(') else {
        return Err(ChasmError::fistro(
            line,
            format!("Operando de memoria inválido '{s}'; esperaba 'offset($reg)'."),
        ));
    };
    if !s.ends_with(')') {
        return Err(ChasmError::fistro(
            line,
            format!("Operando de memoria inválido '{s}'; falta ')' al final."),
        ));
    }

    let offset_part = s[..open_idx].trim();
    let reg_part = s[open_idx + 1..s.len() - 1].trim();
    let rs = parse_register(line, reg_part)?;
    let offset = if offset_part.is_empty() {
        0
    } else {
        parse_imm16_signed(line, offset_part)?
    };
    Ok((offset, rs))
}

fn parse_shamt(line: usize, raw: &str) -> Result<u8, ChasmError> {
    let val = parse_integer_or_char(line, raw)?;
    if !(0..=31).contains(&val) {
        return Err(ChasmError::fistro(
            line,
            format!("Desplazamiento shamt '{raw}' ({val}) fuera de rango [0..31]."),
        ));
    }
    Ok(val as u8)
}

fn parse_imm16_signed(line: usize, raw: &str) -> Result<u16, ChasmError> {
    let val = parse_integer_or_char(line, raw)?;
    if !(-32768..=32767).contains(&val) {
        return Err(ChasmError::fistro(
            line,
            format!("Inmediato con signo '{raw}' ({val}) fuera de rango [-32768..32767]."),
        ));
    }
    Ok((val as i16) as u16)
}

fn parse_imm16_unsigned(line: usize, raw: &str) -> Result<u16, ChasmError> {
    let val = parse_integer_or_char(line, raw)?;
    if !(0..=65535).contains(&val) {
        return Err(ChasmError::fistro(
            line,
            format!("Inmediato sin signo '{raw}' ({val}) fuera de rango [0..65535]."),
        ));
    }
    Ok(val as u16)
}

fn parse_imm32(line: usize, raw: &str) -> Result<i64, ChasmError> {
    let val = parse_integer_or_char(line, raw)?;
    if !(i32::MIN as i64..=u32::MAX as i64).contains(&val) {
        return Err(ChasmError::fistro(
            line,
            format!("Inmediato de 32 bits '{raw}' ({val}) fuera de rango."),
        ));
    }
    Ok(val)
}

fn resolve_branch_offset(
    line: usize,
    current_word_idx: usize,
    operand: &str,
    labels: &HashMap<String, usize>,
) -> Result<u16, ChasmError> {
    let s = operand.trim();
    if looks_like_numeric_or_char(s) {
        return parse_imm16_signed(line, s);
    }

    let Some(&target_idx) = labels.get(s) else {
        return Err(ChasmError::no_puedor_label(line, s));
    };

    let diff = target_idx as i64 - (current_word_idx as i64 + 1);
    if !(-32768..=32767).contains(&diff) {
        return Err(ChasmError::fistro(
            line,
            format!("Salto relativo a '{s}' ({diff}) fuera de rango de 16 bits."),
        ));
    }
    Ok((diff as i16) as u16)
}

fn resolve_jump_target(
    line: usize,
    operand: &str,
    labels: &HashMap<String, usize>,
) -> Result<u32, ChasmError> {
    let s = operand.trim();
    if looks_like_numeric_or_char(s) {
        let addr = parse_integer_or_char(line, s)?;
        if !(0..=0x03FF_FFFF).contains(&addr) {
            return Err(ChasmError::fistro(
                line,
                format!("Dirección de salto '{s}' fuera de rango de 26 bits."),
            ));
        }
        return Ok(addr as u32);
    }

    let Some(&target_idx) = labels.get(s) else {
        return Err(ChasmError::no_puedor_label(line, s));
    };
    Ok((target_idx as u32) & 0x03FF_FFFF)
}

fn looks_like_numeric_or_char(s: &str) -> bool {
    s.starts_with('\'')
        || s.starts_with('+')
        || s.starts_with('-')
        || s.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

/// Parsea enteros decimales, hexadecimales (`0x...`), binarios (`0b...`) o literales `'A'`, `'\n'`.
fn parse_integer_or_char(line: usize, raw: &str) -> Result<i64, ChasmError> {
    let s = raw.trim();
    if s.starts_with('\'') {
        return parse_char_literal(line, s);
    }

    let (neg, unsigned_part) = if let Some(rest) = s.strip_prefix('-') {
        (true, rest.trim())
    } else if let Some(rest) = s.strip_prefix('+') {
        (false, rest.trim())
    } else {
        (false, s)
    };

    let (radix, digits) = if let Some(hex) = unsigned_part
        .strip_prefix("0x")
        .or_else(|| unsigned_part.strip_prefix("0X"))
    {
        (16, hex)
    } else if let Some(bin) = unsigned_part
        .strip_prefix("0b")
        .or_else(|| unsigned_part.strip_prefix("0B"))
    {
        (2, bin)
    } else {
        (10, unsigned_part)
    };

    let cleaned: String = digits.chars().filter(|&c| c != '_').collect();
    if cleaned.is_empty() {
        return Err(ChasmError::fistro(
            line,
            format!("Literal numérico inválido '{s}'."),
        ));
    }

    let parsed = i64::from_str_radix(&cleaned, radix).map_err(|_| {
        ChasmError::fistro(line, format!("Literal numérico inválido '{s}'."))
    })?;

    Ok(if neg { -parsed } else { parsed })
}

fn parse_char_literal(line: usize, raw: &str) -> Result<i64, ChasmError> {
    if !raw.starts_with('\'') || !raw.ends_with('\'') || raw.len() < 3 {
        return Err(ChasmError::fistro(
            line,
            format!("Literal de carácter inválido '{raw}'."),
        ));
    }

    let inner = &raw[1..raw.len() - 1];
    let mut chars = inner.chars();
    let ch = match chars.next() {
        Some('\\') => match chars.next() {
            Some('n') => '\n',
            Some('r') => '\r',
            Some('t') => '\t',
            Some('0') => '\0',
            Some('\\') => '\\',
            Some('\'') => '\'',
            Some('"') => '"',
            _ => {
                return Err(ChasmError::fistro(
                    line,
                    format!("Secuencia de escape inválida en '{raw}'."),
                ));
            }
        },
        Some(c) => c,
        None => {
            return Err(ChasmError::fistro(
                line,
                format!("Literal de carácter vacío '{raw}'."),
            ));
        }
    };

    if chars.next().is_some() {
        return Err(ChasmError::fistro(
            line,
            format!("Literal de carácter demasiado largo '{raw}'."),
        ));
    }

    if !ch.is_ascii() {
        return Err(ChasmError::fistro(
            line,
            format!("Carácter no ASCII '{raw}'; ChPU solo habla ASCII, ¡pecador!"),
        ));
    }

    Ok(ch as u8 as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r_format_chpu_and_mips_aliases() {
        let src = r#"
            SUMARL $t0, $t1, $t2
            add    $r8, $r9, $r10
            RESTARL $s0, $s1, $s2
            sub    $s0, $s1, $s2
            MULTIRL $t3, $t4, $t5
            DIVIRL  $t3, $t4, $t5
            MODURL  $t3, $t4, $t5
            YRL     $a0, $a1, $a2
            ORL     $a0, $a1, $a2
            XORL    $a0, $a1, $a2
            MENORL  $v0, $a0, $a1
            DESPLIZQ $t0, $t1, 4
            DESPLDER $t0, $t1, 31
            TALUEGOLUCAS $t9
            TALUEGOLUCAS
            jr
        "#;
        let words = assemble(src).expect("ensamblado R válido");
        assert_eq!(words[0], 0x012A_4020);
        assert_eq!(words[1], words[0]);
        assert_eq!(words[2], 0x0232_8022);
        assert_eq!(words[3], words[2]);
        assert_eq!(words[4], encode_r(12, 13, 11, 0, 0x18));
        assert_eq!(words[5], encode_r(12, 13, 11, 0, 0x1A));
        assert_eq!(words[6], encode_r(12, 13, 11, 0, 0x1B));
        assert_eq!(words[7], encode_r(5, 6, 4, 0, 0x24));
        assert_eq!(words[8], encode_r(5, 6, 4, 0, 0x25));
        assert_eq!(words[9], encode_r(5, 6, 4, 0, 0x26));
        assert_eq!(words[10], encode_r(4, 5, 2, 0, 0x2A));
        assert_eq!(words[11], encode_r(0, 9, 8, 4, 0x00));
        assert_eq!(words[12], encode_r(0, 9, 8, 31, 0x02));
        assert_eq!(words[13], encode_r(25, 0, 0, 0, 0x08));
        assert_eq!(words[14], encode_r(31, 0, 0, 0, 0x08));
        assert_eq!(words[15], words[14]);
    }

    #[test]
    fn i_format_alu_and_memory() {
        let src = r#"
            SUMARLI   $t0, $zero, 5
            ADDI      $t0, $cero, -1
            MENORLI   $t1, $t0, -32768
            YRLI      $t2, $t0, 0xFFFF
            ORLI      $t3, $t0, 0x1234
            CARGAALTA $t4, 0xABCD
            CARGARL   $t5, 0($sp)
            LW        $t5, ($sp)
            GUARDARL  $t5, -4($fp)
        "#;
        let words = assemble(src).expect("ensamblado I válido");
        assert_eq!(words[0], 0x2008_0005);
        assert_eq!(words[1], 0x2008_FFFF);
        assert_eq!(words[2], 0x2909_8000);
        assert_eq!(words[3], 0x310A_FFFF);
        assert_eq!(words[4], 0x350B_1234);
        assert_eq!(words[5], 0x3C0C_ABCD);
        assert_eq!(words[6], 0x8FAD_0000);
        assert_eq!(words[7], words[6]);
        assert_eq!(words[8], 0xAFCD_FFFC);
    }

    #[test]
    fn uart_halt_and_char_literals() {
        let src = r#"
            SUMARLI $a0, $r0, 'A'
            JARLC   $a0
            JARL    $a0
            SUMARLI $a1, $r0, ',' # coma como carácter!
            SUMARLI $a2, $r0, '\n'
            JARL_CHAR '!'
            QUIETORL
            HALT
        "#;
        let words = assemble(src).expect("UART y literales válidos");
        assert_eq!(words[0], encode_i(0x08, 0, 4, 65));
        assert_eq!(words[1], (0x3E << 26) | (4 << 21) | 1);
        assert_eq!(words[2], (0x3E << 26) | (4 << 21) | 0);
        assert_eq!(words[3], encode_i(0x08, 0, 5, b',' as u16));
        assert_eq!(words[4], encode_i(0x08, 0, 6, b'\n' as u16));
        assert_eq!(words[5], encode_i(0x08, 0, 1, b'!' as u16));
        assert_eq!(words[6], (0x3E << 26) | (1 << 21) | 1);
        assert_eq!(words[7], 0xFC00_0000);
        assert_eq!(words[8], 0xFC00_0000);
    }

    #[test]
    fn labels_forward_and_backward_with_branches_and_jumps() {
        let src = r#"
        inicio:
            SUMARLI $t0, $zero, 3
            TEDACUEN $t0, $zero, fin   ; word 1 -> fin=5 -> offset = 5 - 2 = 3
        bucle:
            SUMARLI $t0, $t0, -1       ; word 2
            SINORL $t0, $zero, bucle   ; word 3 -> bucle=2 -> offset = 2 - 4 = -2
            SALTARL inicio             ; word 4 -> target=0
        fin: ALATAQUERL inicio         ; word 5 -> target=0
            QUIETORL                   ; word 6
        "#;
        let words = assemble(src).expect("etiquetas válidas");
        assert_eq!(words.len(), 7);
        assert_eq!(words[1], encode_i(0x04, 8, 0, 3));
        assert_eq!(words[3], encode_i(0x05, 8, 0, (-2i16) as u16));
        assert_eq!(words[4], encode_j(0x02, 0));
        assert_eq!(words[5], encode_j(0x03, 0));
    }

    #[test]
    fn pseudo_instructions_and_two_pass_addresses() {
        let src = r#"
            NOP
            MOVERL $t0, $t1
            NEGARL $t2, $t0
            LI $t3, -10
            CARGARINM $t4, 0x12345678
            BLT $t0, $t1, destino      // ocupa 2 palabras (indices 6 y 7)
            BGE $t0, $t1, destino      // ocupa 2 palabras (indices 8 y 9)
            BGT $t0, $t1, destino      // ocupa 2 palabras (indices 10 y 11)
            BLE $t0, $t1, destino      // ocupa 2 palabras (indices 12 y 13)
        destino:
            QUIETORL                   // indice 14
        "#;
        let words = assemble(src).expect("pseudoinstrucciones válidas");
        assert_eq!(words.len(), 15);
        assert_eq!(words[0], 0x0000_0000); // NOP
        assert_eq!(words[1], encode_r(9, 0, 8, 0, 0x20)); // MOVERL
        assert_eq!(words[2], encode_r(0, 8, 10, 0, 0x22)); // NEGARL
        assert_eq!(words[3], encode_i(0x08, 0, 11, (-10i16) as u16)); // LI 16-bit
        assert_eq!(words[4], encode_i(0x0F, 0, 12, 0x1234)); // LI 32-bit upper
        assert_eq!(words[5], encode_i(0x0D, 12, 12, 0x5678)); // LI 32-bit lower
        // BLT en [6,7] hacia destino=14: BNE en idx 7 => offset = 14 - 8 = 6
        assert_eq!(words[6], encode_r(8, 9, 1, 0, 0x2A));
        assert_eq!(words[7], encode_i(0x05, 1, 0, 6));
        // BGE en [8,9] hacia destino=14: BEQ en idx 9 => offset = 14 - 10 = 4
        assert_eq!(words[8], encode_r(8, 9, 1, 0, 0x2A));
        assert_eq!(words[9], encode_i(0x04, 1, 0, 4));
        // BGT en [10,11] hacia destino=14: SLT $at, rt, rs; BNE en idx 11 => offset = 14 - 12 = 2
        assert_eq!(words[10], encode_r(9, 8, 1, 0, 0x2A));
        assert_eq!(words[11], encode_i(0x05, 1, 0, 2));
        // BLE en [12,13] hacia destino=14: SLT $at, rt, rs; BEQ en idx 13 => offset = 14 - 14 = 0
        assert_eq!(words[12], encode_r(9, 8, 1, 0, 0x2A));
        assert_eq!(words[13], encode_i(0x04, 1, 0, 0));
        assert_eq!(words[14], 0xFC00_0000);
    }

    #[test]
    fn all_register_aliases_case_insensitive() {
        let src = r#"
            SUMARL $ZERO, $AT, $v0
            SUMARL $v1, $a0, $a3
            SUMARL $t7, $s0, $s7
            SUMARL $t8, $t9, $k0
            SUMARL $k1, $GP, $SP
            SUMARL $FP, $RA, $CERO
        "#;
        let words = assemble(src).expect("todos los registros válidos");
        assert_eq!(words[0], encode_r(1, 2, 0, 0, 0x20));
        assert_eq!(words[1], encode_r(4, 7, 3, 0, 0x20));
        assert_eq!(words[2], encode_r(16, 23, 15, 0, 0x20));
        assert_eq!(words[3], encode_r(25, 26, 24, 0, 0x20));
        assert_eq!(words[4], encode_r(28, 29, 27, 0, 0x20));
        assert_eq!(words[5], encode_r(31, 0, 30, 0, 0x20));
    }

    #[test]
    fn format_hex_matches_readmemh() {
        let hex = format_hex(&[0x2008_0005, 0xFC00_0000]);
        assert_eq!(hex, "20080005\nfc000000\n");
        assert_eq!(format_hex(&[]), "");
    }

    #[test]
    fn chiquito_errors_on_invalid_inputs() {
        let err_reg = assemble("SUMARL $r99, $r0, $r1").unwrap_err();
        assert!(err_reg.message.contains("Cobarderl"));
        assert!(err_reg.message.contains("$r99"));

        let err_lbl = assemble("SALTARL foo").unwrap_err();
        assert!(err_lbl.message.contains("No puedor"));
        assert!(err_lbl.message.contains("foo"));

        let err_imm = assemble("SUMARLI $t0, $r0, 40000").unwrap_err();
        assert!(err_imm.message.contains("Fistro pecador"));
        assert_eq!(err_imm.line, 1);

        let err_uimm = assemble("ORLI $t0, $r0, -1").unwrap_err();
        assert!(err_uimm.message.contains("Fistro pecador"));

        let err_shamt = assemble("DESPLIZQ $t0, $t1, 32").unwrap_err();
        assert!(err_shamt.message.contains("Fistro pecador"));

        let err_argc = assemble("SUMARL $t0, $t1").unwrap_err();
        assert!(err_argc.message.contains("Fistro pecador"));

        let err_dup = assemble("loop: NOP\nloop: HALT").unwrap_err();
        assert!(err_dup.message.contains("Fistro pecador"));
        assert_eq!(err_dup.line, 2);

        let err_mnem = assemble("CHIQUTOL $t0").unwrap_err();
        assert!(err_mnem.message.contains("Fistro pecador"));
    }
}
