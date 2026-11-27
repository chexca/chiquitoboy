use std::env;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::time::Instant;

use chiquitoboy::cartridge::Cartridge;
use chiquitoboy::console::ChiquitoBoy;
use chiquitoboy::ppu::{HIRES_H, HIRES_W, SCREEN_H, SCREEN_W};
use chiquitoboy::shell::{
    render_boot_splash, render_shell, render_shell_sized, render_standby_screen, DebugInfo,
    BOOT_SPLASH_FRAMES, PAD_A, PAD_B, PAD_DOWN, PAD_LEFT, PAD_RIGHT, PAD_SELECT, PAD_START, PAD_UP,
    WIN_H, WIN_W,
};
use minifb::{Key, KeyRepeat, Menu, Window, WindowOptions, MENU_KEY_CTRL};

const MENU_LOAD: usize = 1;
const MENU_RESET: usize = 2;
const MENU_EJECT: usize = 3;
const MENU_EXIT: usize = 4;
const MENU_DEBUG: usize = 5;

fn print_help() {
    println!(
        "ChiquitoBoy — Consola portátil retro de 32 bits (ChPU v1.0)\n\
         \n\
         USO:\n\
         \tchiquitoboy                          Abre la consola en espera (usa Juego -> Cargar...)\n\
         \tchiquitoboy run <juego.chb> [--debug]\n\
         \tchiquitoboy <juego.chb> [--debug]\n\
         \tchiquitoboy --help | -h\n\
         \n\
         OPCIONES:\n\
         \t--debug    Muestra la barra de telemetría (FPS, PC, ciclos, registros, PAD) y UART en stdout\n\
         \t-h, --help Muestra esta ayuda\n\
         \n\
         CONTROLES:\n\
         \tFlechas / WASD   Cruceta (ARRIBA, ABAJO, IZQ, DER)\n\
         \tZ / J / Espacio  Botón A\n\
         \tX / K            Botón B\n\
         \tEnter            START\n\
         \tShift / Tab      SELECT\n\
         \tCtrl+O           Cargar cartucho (.chb)\n\
         \tCtrl+R           Reiniciar cartucho\n\
         \tF3               Alternar modo Debug\n\
         \tEscape           Salir"
    );
}

struct CliArgs {
    rom_path: Option<PathBuf>,
    debug: bool,
}

fn parse_args() -> Result<Option<CliArgs>, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        return Ok(Some(CliArgs {
            rom_path: None,
            debug: false,
        }));
    }

    if args.iter().any(|a| a == "-h" || a == "--help") {
        return Ok(None);
    }

    let slice = if args[0] == "run" {
        &args[1..]
    } else {
        &args[..]
    };

    let mut rom_path: Option<PathBuf> = None;
    let mut debug = false;

    for arg in slice {
        match arg.as_str() {
            "--debug" => debug = true,
            flag if flag.starts_with('-') => {
                return Err(format!("Opción desconocida '{flag}'."));
            }
            path => {
                if rom_path.is_some() {
                    return Err(format!("Argumento posicional inesperado '{path}'."));
                }
                rom_path = Some(PathBuf::from(path));
            }
        }
    }

    if args[0] == "run" && rom_path.is_none() {
        return Err("Falta la ruta del cartucho <juego.chb>.".to_string());
    }

    Ok(Some(CliArgs { rom_path, debug }))
}

fn read_pad_mask(window: &Window) -> u32 {
    let mut mask = 0u32;
    if window.is_key_down(Key::Up) || window.is_key_down(Key::W) {
        mask |= PAD_UP;
    }
    if window.is_key_down(Key::Down) || window.is_key_down(Key::S) {
        mask |= PAD_DOWN;
    }
    if window.is_key_down(Key::Left) || window.is_key_down(Key::A) {
        mask |= PAD_LEFT;
    }
    if window.is_key_down(Key::Right) || window.is_key_down(Key::D) {
        mask |= PAD_RIGHT;
    }
    if window.is_key_down(Key::Z) || window.is_key_down(Key::J) || window.is_key_down(Key::Space) {
        mask |= PAD_A;
    }
    if window.is_key_down(Key::X) || window.is_key_down(Key::K) {
        mask |= PAD_B;
    }
    if window.is_key_down(Key::Enter) {
        mask |= PAD_START;
    }
    if window.is_key_down(Key::LeftShift)
        || window.is_key_down(Key::RightShift)
        || window.is_key_down(Key::Tab)
    {
        mask |= PAD_SELECT;
    }
    mask
}

fn attach_menus(window: &mut Window) {
    if let Ok(mut game_menu) = Menu::new("Juego") {
        game_menu
            .add_item("Cargar...", MENU_LOAD)
            .shortcut(Key::O, MENU_KEY_CTRL)
            .build();
        game_menu
            .add_item("Reiniciar", MENU_RESET)
            .shortcut(Key::R, MENU_KEY_CTRL)
            .build();
        game_menu.add_item("Expulsar cartucho", MENU_EJECT).build();
        game_menu.add_separator();
        game_menu.add_item("Salir", MENU_EXIT).build();
        window.add_menu(&game_menu);
    }

    if let Ok(mut view_menu) = Menu::new("Ver") {
        view_menu
            .add_item("Modo Debug", MENU_DEBUG)
            .shortcut(Key::F3, 0)
            .build();
        window.add_menu(&view_menu);
    }
}

fn pick_cartridge_dialog() -> Option<PathBuf> {
    let mut dlg = rfd::FileDialog::new()
        .set_title("Cargar cartucho ChiquitoBoy (.chb)")
        .add_filter("Cartucho ChiquitoBoy", &["chb"]);

    // Start in cartridges/ next to cwd or next to executable if it exists
    let cwd_cart = PathBuf::from("cartridges");
    if cwd_cart.is_dir() {
        dlg = dlg.set_directory(&cwd_cart);
    } else if let Ok(exe) = env::current_exe() {
        if let Some(parent) = exe.parent() {
            for candidate in [
                parent.join("cartridges"),
                parent.join("..").join("..").join("cartridges"),
            ] {
                if candidate.is_dir() {
                    dlg = dlg.set_directory(&candidate);
                    break;
                }
            }
        }
    }

    dlg.pick_file()
}

enum AppState {
    Standby {
        frame: u32,
        status_msg: Option<String>,
    },
    BootSplash {
        frame: u32,
        console: Box<ChiquitoBoy>,
        rom_path: PathBuf,
    },
    Running {
        console: Box<ChiquitoBoy>,
        rom_path: PathBuf,
        uart_printed_len: usize,
    },
}

fn load_cartridge_into_splash(path: &Path, window: &mut Window) -> AppState {
    match Cartridge::load_from_file(path) {
        Ok(cart) => {
            let title = format!("ChiquitoBoy — {}", cart.title);
            window.set_title(&title);
            let console = Box::new(ChiquitoBoy::from_cartridge(cart, true));
            AppState::BootSplash {
                frame: 0,
                console,
                rom_path: path.to_path_buf(),
            }
        }
        Err(err) => {
            eprintln!("Error al cargar '{}': {err}", path.display());
            window.set_title("ChiquitoBoy — Sin cartucho");
            AppState::Standby {
                frame: 0,
                status_msg: Some("ERROR AL CARGAR .CHB".to_string()),
            }
        }
    }
}

fn main() {
    let cli = match parse_args() {
        Ok(Some(cli)) => cli,
        Ok(None) => {
            print_help();
            return;
        }
        Err(err) => {
            eprintln!("Error: {err}");
            eprintln!("Usa 'chiquitoboy --help' para más información.");
            process::exit(1);
        }
    };

    let mut debug_enabled = cli.debug;

    let mut window = match Window::new(
        "ChiquitoBoy — Sin cartucho",
        WIN_W,
        WIN_H,
        WindowOptions::default(),
    ) {
        Ok(w) => w,
        Err(err) => {
            eprintln!("Error al crear la ventana: {err}");
            process::exit(1);
        }
    };
    window.set_target_fps(60);
    attach_menus(&mut window);

    let mut state = match cli.rom_path {
        Some(ref path) => load_cartridge_into_splash(path, &mut window),
        None => AppState::Standby {
            frame: 0,
            status_msg: None,
        },
    };

    let mut screen_argb = vec![0u32; SCREEN_W * SCREEN_H];
    let mut win_buf = vec![0u32; WIN_W * WIN_H];

    let mut fps_timer = Instant::now();
    let mut fps_frames: u32 = 0;
    let mut current_fps: f32 = 60.0;

    while window.is_open() && !window.is_key_down(Key::Escape) {
        // Handle menu bar events (plus F3 fallback for debug toggle)
        let menu_event = window.is_menu_pressed();
        if window.is_key_pressed(Key::F3, KeyRepeat::No) {
            debug_enabled = !debug_enabled;
        }

        if let Some(menu_id) = menu_event {
            match menu_id {
                MENU_LOAD => {
                    if let Some(path) = pick_cartridge_dialog() {
                        state = load_cartridge_into_splash(&path, &mut window);
                    }
                }
                MENU_RESET => {
                    let current_path = match &state {
                        AppState::BootSplash { rom_path, .. }
                        | AppState::Running { rom_path, .. } => Some(rom_path.clone()),
                        AppState::Standby { .. } => None,
                    };
                    if let Some(path) = current_path {
                        state = load_cartridge_into_splash(&path, &mut window);
                    }
                }
                MENU_EJECT => {
                    window.set_title("ChiquitoBoy — Sin cartucho");
                    state = AppState::Standby {
                        frame: 0,
                        status_msg: None,
                    };
                }
                MENU_DEBUG => {
                    debug_enabled = !debug_enabled;
                }
                MENU_EXIT => break,
                _ => {}
            }
        }

        let pad_mask = read_pad_mask(&window);
        let mut debug_info: Option<DebugInfo> = None;

        // Step current state
        let mut next_state: Option<AppState> = None;
        match &mut state {
            AppState::Standby { frame, status_msg } => {
                render_standby_screen(&mut screen_argb, *frame, status_msg.as_deref());
                *frame = frame.wrapping_add(1);
                if debug_enabled {
                    debug_info = Some(DebugInfo {
                        fps: current_fps,
                        pc: 0,
                        cycles_frame: 0,
                        frame_count: *frame,
                        regs: [0; 32],
                        pad_mask,
                    });
                }
            }
            AppState::BootSplash { frame, .. } => {
                render_boot_splash(&mut screen_argb, *frame);
                *frame += 1;
                let skip = *frame > 18 && ((pad_mask & (PAD_START | PAD_A)) != 0);
                if *frame >= BOOT_SPLASH_FRAMES || skip {
                    // Transition cleanly to Running
                    if let AppState::BootSplash {
                        console, rom_path, ..
                    } = std::mem::replace(
                        &mut state,
                        AppState::Standby {
                            frame: 0,
                            status_msg: None,
                        },
                    ) {
                        next_state = Some(AppState::Running {
                            console,
                            rom_path,
                            uart_printed_len: 0,
                        });
                    }
                }
            }
            AppState::Running {
                console,
                uart_printed_len,
                ..
            } => {
                let prev_cycles = console.cpu.cycles;
                let _stats = console.step_frame(pad_mask, &mut screen_argb);
                let cycles_frame = console.cpu.cycles.wrapping_sub(prev_cycles) as u32;

                if debug_enabled {
                    if console.bus.uart_text.len() > *uart_printed_len {
                        if let Some(new_uart) = console.bus.uart_text.get(*uart_printed_len..) {
                            print!("{new_uart}");
                            let _ = io::stdout().flush();
                        }
                        *uart_printed_len = console.bus.uart_text.len();
                    } else if console.bus.uart_text.len() < *uart_printed_len {
                        *uart_printed_len = console.bus.uart_text.len();
                    }

                    debug_info = Some(DebugInfo {
                        fps: current_fps,
                        pc: console.cpu.pc,
                        cycles_frame,
                        frame_count: console.bus.frame_count,
                        regs: console.cpu.regs,
                        pad_mask,
                    });
                }
            }
        }
        if let Some(ns) = next_state {
            state = ns;
        }

        fps_frames += 1;
        let elapsed = fps_timer.elapsed();
        if elapsed.as_secs_f32() >= 0.5 {
            current_fps = fps_frames as f32 / elapsed.as_secs_f32();
            fps_frames = 0;
            fps_timer = Instant::now();
        }

        if let AppState::Running { console, .. } = &state {
            if console.bus.ppu.is_hires() {
                render_shell_sized(
                    &mut win_buf,
                    &console.bus.ppu.canvas_480,
                    HIRES_W,
                    HIRES_H,
                    pad_mask,
                    debug_info.as_ref(),
                );
            } else {
                render_shell(&mut win_buf, &screen_argb, pad_mask, debug_info.as_ref());
            }
        } else {
            render_shell(&mut win_buf, &screen_argb, pad_mask, debug_info.as_ref());
        }

        if let Err(err) = window.update_with_buffer(&win_buf, WIN_W, WIN_H) {
            eprintln!("Error al actualizar la ventana: {err}");
            break;
        }
    }
}
