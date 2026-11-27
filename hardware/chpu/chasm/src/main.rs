use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use chasm::{assemble, format_hex};

struct CliArgs {
    input: PathBuf,
    output: Option<PathBuf>,
    dump: bool,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = env::args().skip(1);
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut dump = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_usage();
                process::exit(0);
            }
            "--dump" => {
                dump = true;
            }
            "-o" | "--output" => {
                let Some(path) = args.next() else {
                    return Err(
                        "¡Fistro pecador! Pusiste '-o' pero no me diste el fichero de salida."
                            .to_string(),
                    );
                };
                output = Some(PathBuf::from(path));
            }
            other if other.starts_with('-') => {
                return Err(format!(
                    "¡Cobarderl! Opción desconocida '{other}'. Usa '--help' si te da cuen."
                ));
            }
            path => {
                if input.is_some() {
                    return Err(format!(
                        "¡No puedor! Sobran ficheros de entrada ('{path}'). Solo uno, ¡torpedo!"
                    ));
                }
                input = Some(PathBuf::from(path));
            }
        }
    }

    let Some(input) = input else {
        return Err(
            "¡Fistro pecador! Falta el fichero de entrada. Uso: chasm <entrada.chasm> [-o <salida.hex>] [--dump]"
                .to_string(),
        );
    };

    Ok(CliArgs {
        input,
        output,
        dump,
    })
}

fn print_usage() {
    println!("chasm - Ensamblador de la arquitectura ChPU");
    println!("Uso: chasm <entrada.chasm> [-o <salida.hex>] [--dump]");
    println!("  -o, --output <fichero>   Fichero .hex de salida (por defecto: <entrada>.hex)");
    println!("  --dump                   Muestra por pantalla 0x0000: 0xXXXXXXXX");
    println!("  -h, --help               Muestra esta ayuda, ¡pecador!");
}

fn default_output_path(input: &Path) -> PathBuf {
    input.with_extension("hex")
}

fn run() -> Result<(), String> {
    let cli = parse_args()?;
    let source = fs::read_to_string(&cli.input).map_err(|e| {
        format!(
            "¡No puedor! No pude leer '{}': {e}",
            cli.input.display()
        )
    })?;

    let words = assemble(&source).map_err(|e| e.to_string())?;
    let hex_text = format_hex(&words);

    let out_path = cli
        .output
        .unwrap_or_else(|| default_output_path(&cli.input));

    fs::write(&out_path, hex_text).map_err(|e| {
        format!(
            "¡Fistro pecador! No pude escribir '{}': {e}",
            out_path.display()
        )
    })?;

    if cli.dump {
        for (idx, word) in words.iter().enumerate() {
            println!("0x{idx:04X}: 0x{word:08X}");
        }
    }

    println!(
        "¡Por la gloria de mi madre! Ensamblado con éxito: {} palabra(s) escritas en '{}'. ¡Hasta luego Lucas!",
        words.len(),
        out_path.display()
    );
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        process::exit(1);
    }
}
