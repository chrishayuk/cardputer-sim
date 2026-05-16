//! Cardputer demo: VU meter visualizing tones via cardputer-ui.

#![cfg_attr(feature = "device", no_std)]
#![cfg_attr(feature = "device", no_main)]

extern crate alloc;

use alloc::format;
use alloc::vec::Vec;

use cardputer::prelude::*;
use cardputer::ui::{self, tokens, Rect, Size, Variant};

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

const SAMPLE_RATE: u32 = 44_100;
const NOTES: &[(u32, &str)] = &[
    (262, "C4"),
    (330, "E4"),
    (392, "G4"),
    (523, "C5"),
    (659, "E5"),
    (784, "G5"),
];
const BAR: Rect = Rect::new(20, 78, 200, 20);

fn firmware(p: Platform) {
    ui::layout(&p, "vu meter", Some("any key=next   esc=quit"));

    let mut idx = 0usize;
    loop {
        let (freq, label) = NOTES[idx];

        p.display.fill_rect(0, 36, 240, 30, tokens::color::BG);
        ui::text_centered(&p, 38, label, Size::Lg, Variant::Primary);
        let freq_line = format!("{freq} Hz");
        ui::text_centered(&p, 62, &freq_line, Size::Sm, Variant::Muted);

        let n = (SAMPLE_RATE as usize * 500) / 1000;
        let mut samples: Vec<i16> = Vec::with_capacity(n);
        let period = (SAMPLE_RATE / freq.max(1)) as i64;
        let amplitude: i16 = 14_000;
        for i in 0..n {
            let phase = (i as i64) % period;
            let half = period / 2;
            let v = if phase < half {
                (phase * (amplitude as i64) * 2 / half) - (amplitude as i64)
            } else {
                (amplitude as i64 * 3) - (phase * (amplitude as i64) * 2 / half)
            };
            samples.push(v.clamp(i16::MIN as i64, i16::MAX as i64) as i16);
        }

        let peak = samples[..1024]
            .iter()
            .map(|s| s.unsigned_abs() as u32)
            .max()
            .unwrap_or(0);
        ui::progress(&p, BAR, (peak as f32) / (i16::MAX as f32), Variant::Success);

        p.speaker.play_pcm(&samples, SAMPLE_RATE);

        for decay in (0..8).rev() {
            ui::progress(&p, BAR, decay as f32 / 8.0, Variant::Success);
            p.time.delay_ms(40);
        }
        ui::progress(&p, BAR, 0.0, Variant::Success);

        let mut idle_ms = 0u64;
        loop {
            let ev = p.keyboard.poll();
            if ev.escape {
                return;
            }
            if ev.any_event() {
                break;
            }
            p.time.delay_ms(50);
            idle_ms += 50;
            if idle_ms >= 1000 {
                break;
            }
        }

        idx = (idx + 1) % NOTES.len();
    }
}
