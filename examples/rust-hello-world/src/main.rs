//! Minimal Cardputer firmware. The shape of this file is what user firmware
//! crates will look like once we add a device-target backend: same `firmware`
//! fn, different `run` entry point.

use cardputer_hal::{Board, Color};
use cardputer_hal_sim::SimPlatform;
use frontend_native::RunConfig;

fn main() {
    let cfg = RunConfig {
        board: Board::Original,
        title: Some("rust-hello-world".into()),
        ..Default::default()
    };
    frontend_native::run(cfg, firmware).expect("frontend failed to start");
}

fn firmware(sim: SimPlatform) {
    sim.display.fill(Color::rgb(0x10, 0x10, 0x18));
    sim.display
        .draw_text(40, 50, "Hello, Cardputer!", Color::WHITE);
    sim.display
        .draw_text(40, 70, "press esc to quit", Color::rgb(0x80, 0x80, 0x80));

    loop {
        sim.time.delay_ms(100);
    }
}
