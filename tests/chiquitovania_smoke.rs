//! Smoke test de integración del cartucho `cartridges/chiquitovania.chb`
//! compilado directamente desde el código fuente original de ChiquitoVania
//! (`chiquitovania/src/*.cqt`) en modo 480×270 Direct 2D sobre ChPU 32-bit.

use std::path::Path;

use chiquitoboy::cartridge::Cartridge;
use chiquitoboy::console::ChiquitoBoy;
use chiquitoboy::ppu::{SCREEN_H, SCREEN_W};
use chiquitoboy::shell::{PAD_A, PAD_B, PAD_RIGHT, PAD_START};

#[test]
fn chiquitovania_cartridge_boots_and_plays_at_60fps() {
    let path = Path::new("cartridges/chiquitovania.chb");
    assert!(
        path.exists(),
        "Falta cartridges/chiquitovania.chb (ejecuta scripts/build_chiquitovania.ps1)"
    );

    let cart = Cartridge::load_from_file(path).expect("cargar chiquitovania.chb");
    assert_eq!(cart.sprites.len(), 6, "6 hojas completas de sprites de ChiquitoVania");
    assert!(!cart.code.is_empty());

    let mut console = ChiquitoBoy::from_cartridge(cart, false);
    let mut classic = vec![0u32; SCREEN_W * SCREEN_H];

    // 1. Pantalla de título (10 frames)
    for f in 0..10 {
        let stats = console.step_frame(0, &mut classic);
        assert!(stats.vsync_hit, "Frame título {f} debe sincronizar VSync");
        assert!(!stats.halted, "El juego no debe hacer HALT");
    }
    assert!(
        console.bus.ppu.is_hires(),
        "ChiquitoVania original debe activar modo PPU 480x270"
    );
    let title_non_bg = console
        .bus
        .ppu
        .canvas_480
        .iter()
        .filter(|&&px| px != console.bus.ppu.canvas_480[0])
        .count();
    assert!(
        title_non_bg > 8000,
        "La pantalla de título 480x270 debe dibujar sprites y textos (actual: {title_non_bg})"
    );

    // 2. Pulsar START para iniciar partida (abre diálogo inicial) y START para entrar en Sala 1
    let _ = console.step_frame(PAD_START, &mut classic);
    let _ = console.step_frame(0, &mut classic);
    let _ = console.step_frame(PAD_START, &mut classic);
    let _ = console.step_frame(0, &mut classic);

    let heap_before = console.bus.dmem[0];

    // 3. Simular 120 frames de movimiento, salto y ataque en Sala 1
    for f in 0..120 {
        let mut pad = PAD_RIGHT;
        if f % 30 == 5 {
            pad |= PAD_A; // saltar
        }
        if f % 20 == 10 {
            pad |= PAD_B; // guantazo
        }
        let stats = console.step_frame(pad, &mut classic);
        assert!(
            stats.vsync_hit,
            "Frame {f} debe completar dentro del presupuesto de 60 FPS (ciclos={})",
            stats.cycles_executed
        );
        assert!(!stats.halted);
    }

    let heap_after = console.bus.dmem[0];
    let heap_growth = heap_after.saturating_sub(heap_before);
    assert!(
        heap_growth < 16384,
        "El heap en DMEM no debe crecer sin límite durante el HUD (before={heap_before}, after={heap_after})"
    );

    let play_non_bg = console
        .bus
        .ppu
        .canvas_480
        .iter()
        .filter(|&&px| px != console.bus.ppu.canvas_480[0])
        .count();
    assert!(
        play_non_bg > 15000,
        "La Sala 1 480x270 debe renderizar castillo, sprites y HUD (actual: {play_non_bg})"
    );
}
