//! Cardputer demo: a single-row chromatic-ish piano. Home-row keys (a..l)
//! play the C major octave; the row above (q..p) plays the next octave up.
//!
//! Demonstrates: `p.keyboard`, `p.speaker.tone`, `p.led.set_rgb`,
//! per-key event dispatch.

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

/// `(key, frequency_hz, label)` table. Frequencies are equal-temperament.
const NOTES: &[(char, u32, &str)] = &[
    // C4 major scale on the home row
    ('a', 262, "C4"),
    ('s', 294, "D4"),
    ('d', 330, "E4"),
    ('f', 349, "F4"),
    ('g', 392, "G4"),
    ('h', 440, "A4"),
    ('j', 494, "B4"),
    ('k', 523, "C5"),
    ('l', 587, "D5"),
    // C5 major octave continued on QWERTY row
    ('q', 523, "C5"),
    ('w', 587, "D5"),
    ('e', 659, "E5"),
    ('r', 698, "F5"),
    ('t', 784, "G5"),
    ('y', 880, "A5"),
    ('u', 988, "B5"),
    ('i', 1047, "C6"),
];

fn note_for(c: char) -> Option<(u32, &'static str)> {
    NOTES
        .iter()
        .find(|(k, _, _)| *k == c)
        .map(|(_, f, l)| (*f, *l))
}

fn firmware(p: Platform) {
    p.display.fill(Color::BLACK);
    p.display.fill_rect(0, 0, 240, 14, ORANGE);
    p.display.draw_text(4, 3, "piano", Color::BLACK);
    p.display
        .draw_text(4, 28, "a..l = C major, q..i = octave up", DIM);
    p.display.draw_text(4, 120, "esc=quit", DIM);

    let mut frame = 0u32;
    loop {
        let ev = p.keyboard.poll();
        if ev.escape {
            return;
        }

        for &c in &ev.chars {
            if let Some((freq, label)) = note_for(c) {
                p.speaker.tone(freq, 200, 16_000);
                // Visual feedback: LED color drifts through the rainbow with
                // each press, big label updates.
                let hue = (frame * 30) % 360;
                let (r, g, b) = hsv(hue, 255, 200);
                p.led.set_rgb(r, g, b);
                frame = frame.wrapping_add(1);

                let line = format!("{}  {}Hz", label, freq);
                p.display.fill_rect(0, 60, 240, 14, Color::BLACK);
                p.display.draw_text(60, 62, &line, Color::WHITE);
            }
        }

        p.time.delay_ms(8);
    }
}

/// Tiny HSV → RGB for visual LED feedback. h in 0..360, s/v in 0..255.
fn hsv(h: u32, s: u8, v: u8) -> (u8, u8, u8) {
    let h = (h % 360) as i32;
    let s = s as i32;
    let v = v as i32;
    let c = (v * s) / 255;
    let x = c * (60 - (h % 120 - 60).abs()) / 60;
    let (r, g, b) = match h / 60 {
        0 => (c, x, 0),
        1 => (x, c, 0),
        2 => (0, c, x),
        3 => (0, x, c),
        4 => (x, 0, c),
        _ => (c, 0, x),
    };
    let m = v - c;
    ((r + m) as u8, (g + m) as u8, (b + m) as u8)
}
