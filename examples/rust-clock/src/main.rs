//! Cardputer demo: H:M:S stopwatch since boot, with a centisecond ticker.

#![cfg_attr(feature = "device", no_std)]
#![cfg_attr(feature = "device", no_main)]

extern crate alloc;

use alloc::format;

use cardputer::prelude::*;
use cardputer::ui::{self, Size, Variant};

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
    let content = ui::layout(&p, "stopwatch", Some("esc=quit"));

    const HMS_Y: i32 = 50;
    const CS_Y: i32 = 84;

    let mut last_render = 0u64;
    loop {
        let ev = p.keyboard.poll();
        if ev.escape {
            return;
        }

        let now = p.time.millis();
        if now.saturating_sub(last_render) >= 50 {
            last_render = now;

            let total_centis = now / 10;
            let centis = total_centis % 100;
            let total_secs = total_centis / 100;
            let secs = total_secs % 60;
            let mins = (total_secs / 60) % 60;
            let hours = total_secs / 3600;

            p.display
                .fill_rect(0, HMS_Y - 2, 240, 50, ui::tokens::color::BG);

            let hms = format!("{hours:02}:{mins:02}:{secs:02}");
            ui::text_centered(&p, HMS_Y, &hms, Size::Lg, Variant::Default);

            let cs = format!(".{centis:02}");
            ui::text_centered(&p, CS_Y, &cs, Size::Sm, Variant::Success);
        }

        let _ = content; // suppress unused warning; would be used for layout-driven coords
        p.time.delay_ms(16);
    }
}
