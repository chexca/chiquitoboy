use std::env;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process;

use chiquitoboy::cartridge::{Cartridge, Sprite};
use png::{ColorType, Decoder, Transformations};
use serde_json::Value;

struct SheetSpec {
    path: PathBuf,
    frame_w: usize,
    frame_h: usize,
}

struct PackArgs {
    code_path: PathBuf,
    out_path: PathBuf,
    title: String,
    palette_path: Option<PathBuf>,
    sheets: Vec<SheetSpec>,
}

fn print_help() {
    println!(
        "chb-pack — Empaquetador de cartuchos .chb para ChiquitoBoy\n\
         \n\
         USO:\n\
         \tchb-pack --code <archivo.hex> --out <salida.chb> [OPCIONES]\n\
         \n\
         OPCIONES:\n\
         \t--code <archivo.hex>               Código máquina ChPU (1 palabra hex de 32 bits por línea) [obligatorio]\n\
         \t--out <salida.chb>                 Ruta del cartucho .chb de salida [obligatorio]\n\
         \t--title <texto>                    Título del cartucho (por defecto: \"ChiquitoBoy ROM\")\n\
         \t--palette <palette.json>           Paleta JSON (clave -> \"#RRGGBB\" o \"#RRGGBBAA\")\n\
         \t--sheet <ruta.png:ancho:alto>      Hoja de sprites PNG a trocear (repetible)\n\
         \t-h, --help                         Muestra esta ayuda"
    );
}

fn parse_sheet_spec(raw: &str) -> Result<SheetSpec, String> {
    // Parse from the right so Windows drive letters (e.g. C:\dir\sheet.png:16:16) work safely.
    let mut parts = raw.rsplitn(3, ':');
    let h_str = parts
        .next()
        .ok_or_else(|| format!("Especificación --sheet inválida '{raw}': falta frame_h"))?;
    let w_str = parts
        .next()
        .ok_or_else(|| format!("Especificación --sheet inválida '{raw}': falta frame_w"))?;
    let path_str = parts
        .next()
        .ok_or_else(|| format!("Especificación --sheet inválida '{raw}': falta ruta PNG"))?;

    if path_str.is_empty() {
        return Err(format!("Ruta PNG vacía en --sheet '{raw}'"));
    }

    let frame_w: usize = w_str
        .parse()
        .map_err(|_| format!("Ancho inválido '{w_str}' en --sheet '{raw}'"))?;
    let frame_h: usize = h_str
        .parse()
        .map_err(|_| format!("Alto inválido '{h_str}' en --sheet '{raw}'"))?;

    if frame_w == 0 || frame_h == 0 || frame_w > u16::MAX as usize || frame_h > u16::MAX as usize {
        return Err(format!(
            "Dimensiones de sprite fuera de rango ({frame_w}x{frame_h}) en --sheet '{raw}'"
        ));
    }

    Ok(SheetSpec {
        path: PathBuf::from(path_str),
        frame_w,
        frame_h,
    })
}

fn parse_args() -> Result<Option<PackArgs>, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        if args.is_empty() {
            return Err("Faltan argumentos obligatorios (--code y --out).".to_string());
        }
        return Ok(None);
    }

    let mut code_path: Option<PathBuf> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut title = String::from("ChiquitoBoy ROM");
    let mut palette_path: Option<PathBuf> = None;
    let mut sheets = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--code" => {
                i += 1;
                let val = args.get(i).ok_or("--code requiere un argumento")?;
                code_path = Some(PathBuf::from(val));
            }
            "--out" => {
                i += 1;
                let val = args.get(i).ok_or("--out requiere un argumento")?;
                out_path = Some(PathBuf::from(val));
            }
            "--title" => {
                i += 1;
                let val = args.get(i).ok_or("--title requiere un argumento")?;
                title = val.clone();
            }
            "--palette" => {
                i += 1;
                let val = args.get(i).ok_or("--palette requiere un argumento")?;
                palette_path = Some(PathBuf::from(val));
            }
            "--sheet" => {
                i += 1;
                let val = args.get(i).ok_or("--sheet requiere un argumento")?;
                sheets.push(parse_sheet_spec(val)?);
            }
            other => {
                return Err(format!("Argumento desconocido '{other}'."));
            }
        }
        i += 1;
    }

    let code_path = code_path.ok_or("Falta el argumento obligatorio --code <archivo.hex>.")?;
    let out_path = out_path.ok_or("Falta el argumento obligatorio --out <salida.chb>.")?;

    Ok(Some(PackArgs {
        code_path,
        out_path,
        title,
        palette_path,
        sheets,
    }))
}

fn load_hex_code(path: &Path) -> Result<Vec<u32>, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("No se pudo leer '{}': {e}", path.display()))?;
    let mut code = Vec::new();

    for (line_idx, raw_line) in content.lines().enumerate() {
        let without_slash = raw_line.split("//").next().unwrap_or("");
        let without_hash = without_slash.split('#').next().unwrap_or("");
        let trimmed = without_hash.trim();
        if trimmed.is_empty() {
            continue;
        }
        let hex_str = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
            .unwrap_or(trimmed);
        let word = u32::from_str_radix(hex_str, 16).map_err(|e| {
            format!(
                "Error en '{}' línea {} ('{}'): {e}",
                path.display(),
                line_idx + 1,
                trimmed
            )
        })?;
        code.push(word);
    }

    Ok(code)
}

fn parse_hex_color(s: &str) -> Result<Option<[u8; 4]>, String> {
    let trimmed = s.trim();
    if trimmed.eq_ignore_ascii_case("transparent") || trimmed.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let hex = trimmed
        .strip_prefix('#')
        .ok_or_else(|| format!("Color hexadecimal debe empezar por '#': '{s}'"))?;

    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16)
                .map_err(|_| format!("Color inválido '{s}'"))?;
            let g = u8::from_str_radix(&hex[2..4], 16)
                .map_err(|_| format!("Color inválido '{s}'"))?;
            let b = u8::from_str_radix(&hex[4..6], 16)
                .map_err(|_| format!("Color inválido '{s}'"))?;
            Ok(Some([r, g, b, 255]))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16)
                .map_err(|_| format!("Color inválido '{s}'"))?;
            let g = u8::from_str_radix(&hex[2..4], 16)
                .map_err(|_| format!("Color inválido '{s}'"))?;
            let b = u8::from_str_radix(&hex[4..6], 16)
                .map_err(|_| format!("Color inválido '{s}'"))?;
            let a = u8::from_str_radix(&hex[6..8], 16)
                .map_err(|_| format!("Color inválido '{s}'"))?;
            if a < 128 {
                Ok(None)
            } else {
                Ok(Some([r, g, b, a]))
            }
        }
        _ => Err(format!(
            "Formato de color no soportado '{s}' (esperado #RRGGBB o #RRGGBBAA)"
        )),
    }
}

fn load_palette(path: &Path, palette: &mut [[u8; 4]; 256], next_idx: &mut usize) -> Result<(), String> {
    let json_text = fs::read_to_string(path)
        .map_err(|e| format!("No se pudo leer paleta '{}': {e}", path.display()))?;
    let val: Value = serde_json::from_str(&json_text)
        .map_err(|e| format!("JSON inválido en '{}': {e}", path.display()))?;

    let map = val
        .as_object()
        .ok_or_else(|| format!("'{}' debe ser un objeto JSON", path.display()))?;

    for (key, entry) in map {
        if entry.is_null() {
            continue;
        }
        let hex_str = entry.as_str().ok_or_else(|| {
            format!("Valor no textual para clave '{key}' en '{}'", path.display())
        })?;
        if let Some(rgba) = parse_hex_color(hex_str)? {
            if !palette[1..*next_idx]
                .iter()
                .any(|p| p[0] == rgba[0] && p[1] == rgba[1] && p[2] == rgba[2])
            {
                if *next_idx >= 256 {
                    eprintln!(
                        "Aviso: la paleta superó 255 colores opacos al leer '{}'; omitiendo entradas sobrantes.",
                        path.display()
                    );
                    break;
                }
                palette[*next_idx] = rgba;
                *next_idx += 1;
            }
        }
    }

    Ok(())
}

fn decode_png_rgba8(path: &Path) -> Result<(usize, usize, Vec<[u8; 4]>), String> {
    let file = File::open(path)
        .map_err(|e| format!("No se pudo abrir PNG '{}': {e}", path.display()))?;
    let mut decoder = Decoder::new(BufReader::new(file));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);

    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("Error leyendo cabecera PNG '{}': {e}", path.display()))?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("Error decodificando PNG '{}': {e}", path.display()))?;

    let raw = &buf[..info.buffer_size()];
    let w = info.width as usize;
    let h = info.height as usize;
    let pixel_count = w * h;
    let mut out = Vec::with_capacity(pixel_count);

    match info.color_type {
        ColorType::Rgba => {
            for chunk in raw.chunks_exact(4).take(pixel_count) {
                out.push([chunk[0], chunk[1], chunk[2], chunk[3]]);
            }
        }
        ColorType::Rgb => {
            for chunk in raw.chunks_exact(3).take(pixel_count) {
                out.push([chunk[0], chunk[1], chunk[2], 255]);
            }
        }
        ColorType::GrayscaleAlpha => {
            for chunk in raw.chunks_exact(2).take(pixel_count) {
                out.push([chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
        }
        ColorType::Grayscale => {
            for &g in raw.iter().take(pixel_count) {
                out.push([g, g, g, 255]);
            }
        }
        other => {
            return Err(format!(
                "Tipo de color PNG no soportado ({other:?}) en '{}'",
                path.display()
            ));
        }
    }

    if out.len() != pixel_count {
        return Err(format!(
            "Tamaño de búfer PNG inesperado en '{}' (esperado {pixel_count} px, obtenido {})",
            path.display(),
            out.len()
        ));
    }

    Ok((w, h, out))
}

fn map_or_add_color(palette: &mut [[u8; 4]; 256], next_idx: &mut usize, rgba: [u8; 4]) -> u8 {
    let [r, g, b, _] = rgba;

    // 1. Exact RGB match in active palette slots 1..next_idx
    for (idx, p) in palette[1..*next_idx].iter().enumerate() {
        if p[0] == r && p[1] == g && p[2] == b {
            return (idx + 1) as u8;
        }
    }

    // 2. Auto-add new color if palette still has room (< 256)
    if *next_idx < 256 {
        let idx = *next_idx;
        palette[idx] = [r, g, b, 255];
        *next_idx += 1;
        return idx as u8;
    }

    // 3. Palette full: pick nearest color in RGB space
    let mut best_idx = 1usize;
    let mut best_dist = i64::MAX;
    for (idx, p) in palette[1..256].iter().enumerate() {
        let dr = r as i64 - p[0] as i64;
        let dg = g as i64 - p[1] as i64;
        let db = b as i64 - p[2] as i64;
        let dist = dr * dr + dg * dg + db * db;
        if dist < best_dist {
            best_dist = dist;
            best_idx = idx + 1;
        }
    }
    best_idx as u8
}

fn slice_sheet(
    spec: &SheetSpec,
    palette: &mut [[u8; 4]; 256],
    next_idx: &mut usize,
    sprites: &mut Vec<Sprite>,
) -> Result<(usize, usize), String> {
    let (img_w, img_h, rgba_pixels) = decode_png_rgba8(&spec.path)?;
    if img_w < spec.frame_w || img_h < spec.frame_h {
        return Err(format!(
            "El PNG '{}' ({img_w}x{img_h}) es más pequeño que el tamaño de sprite {}x{}",
            spec.path.display(),
            spec.frame_w,
            spec.frame_h
        ));
    }

    if img_w % spec.frame_w != 0 || img_h % spec.frame_h != 0 {
        eprintln!(
            "Aviso: '{}' ({img_w}x{img_h}) no es múltiplo exacto de {}x{}; se ignorarán los bordes sobrantes.",
            spec.path.display(),
            spec.frame_w,
            spec.frame_h
        );
    }

    let cols = img_w / spec.frame_w;
    let rows = img_h / spec.frame_h;
    let start_idx = sprites.len();

    for row in 0..rows {
        for col in 0..cols {
            let mut pixels = Vec::with_capacity(spec.frame_w * spec.frame_h);
            for fy in 0..spec.frame_h {
                for fx in 0..spec.frame_w {
                    let px = col * spec.frame_w + fx;
                    let py = row * spec.frame_h + fy;
                    let rgba = rgba_pixels[py * img_w + px];
                    if rgba[3] < 128 {
                        pixels.push(0u8);
                    } else {
                        pixels.push(map_or_add_color(palette, next_idx, rgba));
                    }
                }
            }
            sprites.push(Sprite {
                width: spec.frame_w as u16,
                height: spec.frame_h as u16,
                pixels,
            });
        }
    }

    Ok((start_idx, sprites.len()))
}

fn run() -> Result<(), String> {
    let args = match parse_args()? {
        Some(a) => a,
        None => {
            print_help();
            return Ok(());
        }
    };

    let code = load_hex_code(&args.code_path)?;
    let mut palette: [[u8; 4]; 256] = [[0, 0, 0, 0]; 256];
    let mut next_pal_idx: usize = 1; // index 0 is reserved for transparent [0,0,0,0]

    if let Some(ref pal_path) = args.palette_path {
        load_palette(pal_path, &mut palette, &mut next_pal_idx)?;
    }

    let mut sprites = Vec::new();
    let mut sheet_ranges = Vec::new();

    for spec in &args.sheets {
        let (start, end) = slice_sheet(spec, &mut palette, &mut next_pal_idx, &mut sprites)?;
        sheet_ranges.push((spec, start, end));
    }

    if let Some(parent) = args.out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "No se pudo crear el directorio '{}': {e}",
                    parent.display()
                )
            })?;
        }
    }

    let cart = Cartridge {
        title: args.title.clone(),
        entry_pc: 0,
        code,
        palette,
        sprites,
    };

    let code_words = cart.code.len();
    let sprite_count = cart.sprites.len();

    cart.save_to_file(&args.out_path).map_err(|e| {
        format!(
            "No se pudo escribir el cartucho '{}': {e}",
            args.out_path.display()
        )
    })?;

    let out_bytes = fs::metadata(&args.out_path).map(|m| m.len()).unwrap_or(0);

    println!("Cartucho generado: {}", args.out_path.display());
    println!("  Título:         {}", cart.title);
    println!("  Palabras código: {code_words} ({} bytes)", code_words * 4);
    println!(
        "  Paleta usada:   {} colores opacos + índice 0 transparente ({} / 256)",
        next_pal_idx - 1,
        next_pal_idx
    );
    println!("  Sprites totales: {sprite_count}");
    for (spec, start, end) in sheet_ranges {
        let count = end - start;
        if count > 0 {
            println!(
                "    - {} ({}x{}): índices {}..{} ({count} sprites)",
                spec.path.display(),
                spec.frame_w,
                spec.frame_h,
                start,
                end - 1
            );
        }
    }
    println!("  Tamaño archivo: {out_bytes} bytes");

    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("Error: {err}");
        process::exit(1);
    }
}
