//! Canonical Cardputer app — this is the entire template for a new project.
//!
//!     cargo run                       # sim (default feature)
//!     cargo +esp flash -p rust-app-quickstart   # device, via workspace `flash` alias
//!
//! Same `firmware` body for both targets. The two cfg-gated mains differ
//! only because esp-hal's `#[main]` macro insists on absolute paths to
//! `esp_hal` and `esp_backtrace`, so those crates have to be direct deps
//! of the user's app under the `device` feature.

#![cfg_attr(feature = "device", no_std)]
#![cfg_attr(feature = "device", no_main)]

use cardputer::prelude::*;

#[cfg(feature = "device")]
use esp_backtrace as _;

#[cfg(feature = "device")]
#[esp_hal::main]
fn main() -> ! {
    cardputer::run_device(firmware)
}

#[cfg(not(feature = "device"))]
fn main() -> std::process::ExitCode {
    cardputer::run(firmware)
}

fn firmware(p: Platform) {
    p.display.fill(Color::BLACK);
    p.display
        .fill_rect(0, 0, 240, 14, Color::rgb(0xFF, 0x80, 0x10));
    p.display
        .draw_text(4, 3, "rust-app-quickstart", Color::BLACK);
    p.display.draw_text(
        4,
        30,
        "type, enter=clear, esc=quit",
        Color::rgb(0x80, 0x80, 0x80),
    );

    let mut cursor_on = true;
    let mut last_blink = p.time.millis();

    loop {
        let ev = p.keyboard.poll();
        if ev.escape {
            return;
        }
        if ev.enter {
            p.speaker.tone(880, 60, 12_000);
        }

        let now = p.time.millis();
        if now.saturating_sub(last_blink) >= 500 {
            cursor_on = !cursor_on;
            last_blink = now;
            let color = if cursor_on {
                Color::WHITE
            } else {
                Color::BLACK
            };
            p.display.fill_rect(14, 50, 6, 10, color);
        }

        p.time.delay_ms(16);
    }
}
