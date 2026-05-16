//! Cardputer demo: 24-style stopwatch.
//!
//! HH:MM:SS in big hand-drawn 7-segment digits, red on black, with colons
//! that blink each second. Optional "DAY 1" label up top. Press Esc to
//! quit, Enter to reset to zero.
//!
//! Demonstrates rolling your own bigger-than-FONT_10X20 rendering by
//! composing `fill_rect` calls — no extra font crate needed.

#![cfg_attr(feature = "device", no_std)]
#![cfg_attr(feature = "device", no_main)]

extern crate alloc;

use alloc::format;

use cardputer::prelude::*;
use cardputer::ui::{self, tokens, Size, Variant};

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

// ─── 7-segment digit ─────────────────────────────────────────────────────────
//
// Each digit is 24 wide × 44 tall, with 4-px-thick segments laid out:
//
//     ┌─── top ──┐
//     │          │
//    TL          TR
//     │          │
//     ├── mid ───┤
//     │          │
//    BL          BR
//     │          │
//     └─ bottom ─┘
//
// `SEG_*` constants are bit positions in the 7-bit digit pattern.

const SEG_T: u8 = 1 << 0;
const SEG_TL: u8 = 1 << 1;
const SEG_TR: u8 = 1 << 2;
const SEG_M: u8 = 1 << 3;
const SEG_BL: u8 = 1 << 4;
const SEG_BR: u8 = 1 << 5;
const SEG_B: u8 = 1 << 6;

/// Bitmask of segments lit for each digit 0..9.
const DIGITS: [u8; 10] = [
    SEG_T | SEG_TL | SEG_TR | SEG_BL | SEG_BR | SEG_B,         // 0
    SEG_TR | SEG_BR,                                            // 1
    SEG_T | SEG_TR | SEG_M | SEG_BL | SEG_B,                    // 2
    SEG_T | SEG_TR | SEG_M | SEG_BR | SEG_B,                    // 3
    SEG_TL | SEG_TR | SEG_M | SEG_BR,                           // 4
    SEG_T | SEG_TL | SEG_M | SEG_BR | SEG_B,                    // 5
    SEG_T | SEG_TL | SEG_M | SEG_BL | SEG_BR | SEG_B,           // 6
    SEG_T | SEG_TR | SEG_BR,                                    // 7
    SEG_T | SEG_TL | SEG_TR | SEG_M | SEG_BL | SEG_BR | SEG_B,  // 8
    SEG_T | SEG_TL | SEG_TR | SEG_M | SEG_BR | SEG_B,           // 9
];

const DIGIT_W: u32 = 24;
const DIGIT_H: u32 = 44;
const SEG_T_PX: u32 = 4; // segment thickness in pixels
// Half of (DIGIT_H - SEG_T_PX) split between TL+BL or TR+BR.
const HALF_H: u32 = (DIGIT_H - SEG_T_PX) / 2;
// Length of horizontal segments (full width minus the side stubs).
const H_LEN: u32 = DIGIT_W - 2 * SEG_T_PX;
// Length of vertical segments.
const V_LEN: u32 = HALF_H - SEG_T_PX / 2;

fn draw_digit(p: &Platform, x: i32, y: i32, mask: u8, on: Color, off: Color) {
    // Top horizontal.
    let c = if mask & SEG_T != 0 { on } else { off };
    p.display.fill_rect(x + SEG_T_PX as i32, y, H_LEN, SEG_T_PX, c);
    // Middle horizontal.
    let c = if mask & SEG_M != 0 { on } else { off };
    p.display.fill_rect(
        x + SEG_T_PX as i32,
        y + (HALF_H) as i32,
        H_LEN,
        SEG_T_PX,
        c,
    );
    // Bottom horizontal.
    let c = if mask & SEG_B != 0 { on } else { off };
    p.display.fill_rect(
        x + SEG_T_PX as i32,
        y + (DIGIT_H - SEG_T_PX) as i32,
        H_LEN,
        SEG_T_PX,
        c,
    );
    // Top-left vertical.
    let c = if mask & SEG_TL != 0 { on } else { off };
    p.display.fill_rect(x, y + SEG_T_PX as i32, SEG_T_PX, V_LEN, c);
    // Bottom-left vertical.
    let c = if mask & SEG_BL != 0 { on } else { off };
    p.display.fill_rect(
        x,
        y + (HALF_H + SEG_T_PX) as i32,
        SEG_T_PX,
        V_LEN,
        c,
    );
    // Top-right vertical.
    let c = if mask & SEG_TR != 0 { on } else { off };
    p.display.fill_rect(
        x + (DIGIT_W - SEG_T_PX) as i32,
        y + SEG_T_PX as i32,
        SEG_T_PX,
        V_LEN,
        c,
    );
    // Bottom-right vertical.
    let c = if mask & SEG_BR != 0 { on } else { off };
    p.display.fill_rect(
        x + (DIGIT_W - SEG_T_PX) as i32,
        y + (HALF_H + SEG_T_PX) as i32,
        SEG_T_PX,
        V_LEN,
        c,
    );
}

fn draw_colon(p: &Platform, x: i32, y: i32, on: bool, color: Color) {
    let c = if on { color } else { tokens::color::BG };
    // Two dots stacked.
    p.display.fill_rect(x, y + 12, 4, 4, c);
    p.display.fill_rect(x, y + 28, 4, 4, c);
}

// ─── Layout ──────────────────────────────────────────────────────────────────

// 6 digits @ 24px = 144px, plus 2 colons @ 8px = 16px, plus 4× 4px gaps
// between digit-pairs = 16px → 176px total. Centered on 240 leaves 32px
// margin on each side.
const CLOCK_Y: i32 = 42;
const CLOCK_X: i32 = (240 - 176) / 2;

// Pre-computed x positions for the 6 digit slots + 2 colons.
const X_HH1: i32 = CLOCK_X;
const X_HH2: i32 = CLOCK_X + 24 + 4;
const X_COL1: i32 = CLOCK_X + 2 * 28;
const X_MM1: i32 = X_COL1 + 8;
const X_MM2: i32 = X_MM1 + 24 + 4;
const X_COL2: i32 = X_MM2 + 24 + 4;
const X_SS1: i32 = X_COL2 + 8;
const X_SS2: i32 = X_SS1 + 24 + 4;

// Off-color "ghost" segments — the classic dim glow of unlit segments on a
// real 7-segment display. Very dim red.
const ON_COLOR: Color = Color::rgb(0xFF, 0x30, 0x10);
const OFF_COLOR: Color = Color::rgb(0x20, 0x06, 0x02);

fn draw_clock(p: &Platform, hh: u32, mm: u32, ss: u32, colons: bool) {
    draw_digit(p, X_HH1, CLOCK_Y, DIGITS[(hh / 10) as usize], ON_COLOR, OFF_COLOR);
    draw_digit(p, X_HH2, CLOCK_Y, DIGITS[(hh % 10) as usize], ON_COLOR, OFF_COLOR);
    draw_colon(p, X_COL1, CLOCK_Y, colons, ON_COLOR);
    draw_digit(p, X_MM1, CLOCK_Y, DIGITS[(mm / 10) as usize], ON_COLOR, OFF_COLOR);
    draw_digit(p, X_MM2, CLOCK_Y, DIGITS[(mm % 10) as usize], ON_COLOR, OFF_COLOR);
    draw_colon(p, X_COL2, CLOCK_Y, colons, ON_COLOR);
    draw_digit(p, X_SS1, CLOCK_Y, DIGITS[(ss / 10) as usize], ON_COLOR, OFF_COLOR);
    draw_digit(p, X_SS2, CLOCK_Y, DIGITS[(ss % 10) as usize], ON_COLOR, OFF_COLOR);
}

// ─── Firmware ────────────────────────────────────────────────────────────────

fn firmware(p: Platform) {
    ui::layout(&p, "the following takes place", Some("enter=reset  esc=quit"));

    // "DAY 1" label between header and clock, like the show.
    ui::text_centered(&p, 22, "DAY 1", Size::Sm, Variant::Destructive);

    let mut origin = p.time.millis();
    let mut last_sec_drawn = u64::MAX;
    let mut last_colon_state = false;

    loop {
        let ev = p.keyboard.poll();
        if ev.escape {
            return;
        }
        if ev.enter {
            origin = p.time.millis();
            // Force redraw on next tick.
            last_sec_drawn = u64::MAX;
        }

        let elapsed_ms = p.time.millis().saturating_sub(origin);
        let total_sec = elapsed_ms / 1000;
        let hh = (total_sec / 3600) as u32 % 100;
        let mm = ((total_sec / 60) % 60) as u32;
        let ss = (total_sec % 60) as u32;
        // Colons on for the first 500 ms of each second.
        let colons = (elapsed_ms % 1000) < 500;

        // Full redraw when the second changes.
        if total_sec != last_sec_drawn {
            draw_clock(&p, hh, mm, ss, colons);
            last_sec_drawn = total_sec;
            last_colon_state = colons;
        } else if colons != last_colon_state {
            // Cheap update — just the colons.
            draw_colon(&p, X_COL1, CLOCK_Y, colons, ON_COLOR);
            draw_colon(&p, X_COL2, CLOCK_Y, colons, ON_COLOR);
            last_colon_state = colons;
        }

        // Tiny status line below the clock — elapsed centiseconds, dim.
        let centi = (elapsed_ms / 10) % 100;
        let cs = format!("+{centi:02}", );
        p.display.fill_rect(110, 100, 30, 10, tokens::color::BG);
        ui::text_centered(&p, 100, &cs, Size::Sm, Variant::Muted);

        p.time.delay_ms(33);
    }
}
