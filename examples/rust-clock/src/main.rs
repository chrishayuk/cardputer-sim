//! Cardputer demo: H:M:S stopwatch since boot, with a centisecond ticker.
//!
//! Demonstrates: `p.time.millis()`, `p.display.draw_text`/`fill_rect`,
//! the standard sim/device cfg pattern.

#![cfg_attr(feature = "device", no_std)]
#![cfg_attr(feature = "device", no_main)]

extern crate alloc;

use alloc::format;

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

const ORANGE: Color = Color::rgb(0xFF, 0x80, 0x10);
const DIM: Color = Color::rgb(0x80, 0x80, 0x80);
const ACCENT: Color = Color::rgb(0x40, 0xC0, 0x80);

fn firmware(p: Platform) {
    p.display.fill(Color::BLACK);
    p.display.fill_rect(0, 0, 240, 14, ORANGE);
    p.display.draw_text(4, 3, "stopwatch", Color::BLACK);
    p.display.draw_text(4, 120, "esc=quit", DIM);

    let mut last_render = 0u64;
    loop {
        let ev = p.keyboard.poll();
        if ev.escape {
            return;
        }

        let now = p.time.millis();
        // Render at ~10 fps — the centi-second field updates twice as fast
        // as the eye can track anyway.
        if now.saturating_sub(last_render) >= 100 {
            last_render = now;

            let total_centis = now / 10;
            let centis = total_centis % 100;
            let total_secs = total_centis / 100;
            let secs = total_secs % 60;
            let mins = (total_secs / 60) % 60;
            let hours = total_secs / 3600;

            // Big H:M:S
            let hms = format!("{hours:02}:{mins:02}:{secs:02}");
            p.display.fill_rect(0, 40, 240, 36, Color::BLACK);
            // 8x wide rendering is too much work for the 6x10 font; use 3
            // copies stacked-character style — embedded-graphics doesn't
            // scale by itself in our SimDisplay, so a single line is fine.
            p.display.draw_text(60, 50, &hms, Color::WHITE);

            // Centisecond field (smaller, dimmer).
            let cs = format!(".{centis:02}");
            p.display.draw_text(60 + (8 * 6), 50, &cs, ACCENT);
        }

        p.time.delay_ms(16);
    }
}
