//! Canonical Cardputer app — the entire template for a new project.

#![cfg_attr(feature = "device", no_std)]
#![cfg_attr(feature = "device", no_main)]

extern crate alloc;

use alloc::string::String;

use cardputer::prelude::*;
use cardputer::ui::{self, tokens};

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

const PROMPT_Y: i32 = 50;
const CURSOR_W: u32 = 10;
const CURSOR_H: u32 = 20;

fn firmware(p: Platform) {
    ui::layout(&p, "quickstart", Some("type, enter=clear, esc=quit"));

    let mut text = String::new();
    let mut cursor_on = true;
    let mut last_blink = p.time.millis();

    redraw(&p, &text, cursor_on);

    loop {
        let ev = p.keyboard.poll();
        if ev.escape {
            return;
        }
        for &c in &ev.chars {
            if text.chars().count() < 18 {
                text.push(c);
            }
        }
        if ev.backspace {
            text.pop();
        }
        if ev.enter {
            text.clear();
            p.speaker.tone(880, 60, 12_000);
        }

        let now = p.time.millis();
        if now.saturating_sub(last_blink) >= 500 {
            cursor_on = !cursor_on;
            last_blink = now;
        }

        if ev.any_event() || now.saturating_sub(last_blink) < 16 {
            redraw(&p, &text, cursor_on);
        }

        p.time.delay_ms(16);
    }
}

fn redraw(p: &Platform, text: &str, cursor_on: bool) {
    p.display
        .fill_rect(0, PROMPT_Y - 2, 240, CURSOR_H + 4, tokens::color::BG);
    p.display
        .draw_text_big(8, PROMPT_Y, ">", tokens::color::PRIMARY);
    p.display
        .draw_text_big(28, PROMPT_Y, text, tokens::color::FG);
    if cursor_on {
        let x = 28 + (text.chars().count() as i32) * 10;
        p.display
            .fill_rect(x, PROMPT_Y, CURSOR_W, CURSOR_H, tokens::color::FG);
    }
}
