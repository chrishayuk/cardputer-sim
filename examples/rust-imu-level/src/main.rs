//! Cardputer demo: bubble level using the BMI270 IMU (Adv board only).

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

const CENTER_X: i32 = 120;
const CENTER_Y: i32 = 78;
const BUBBLE_RADIUS: u32 = 6;
const LEVEL_TOLERANCE: f32 = 0.05;

fn firmware(p: Platform) {
    ui::layout(&p, "bubble level", Some("esc=quit"));

    let Some(imu) = &p.imu else {
        ui::text_centered(&p, 50, "no IMU", Size::Lg, Variant::Destructive);
        ui::text_centered(
            &p,
            75,
            "needs --board=cardputer-adv",
            Size::Sm,
            Variant::Muted,
        );
        loop {
            let ev = p.keyboard.poll();
            if ev.escape {
                return;
            }
            p.time.delay_ms(100);
        }
    };

    let mut last_bubble = (CENTER_X, CENTER_Y);
    loop {
        let ev = p.keyboard.poll();
        if ev.escape {
            return;
        }

        let (ax, ay, _) = imu.accel();
        let scale = 60.0;
        let bx = (CENTER_X as f32 - ax * scale).clamp(20.0, 220.0) as i32;
        let by = (CENTER_Y as f32 + ay * scale).clamp(30.0, 125.0) as i32;

        if last_bubble != (bx, by) {
            p.display.fill_rect(
                last_bubble.0 - BUBBLE_RADIUS as i32,
                last_bubble.1 - BUBBLE_RADIUS as i32,
                BUBBLE_RADIUS * 2,
                BUBBLE_RADIUS * 2,
                tokens::color::BG,
            );
        }

        p.display
            .fill_rect(CENTER_X - 30, CENTER_Y, 60, 1, tokens::color::BORDER);
        p.display
            .fill_rect(CENTER_X, CENTER_Y - 20, 1, 40, tokens::color::BORDER);

        p.display.fill_rect(
            bx - BUBBLE_RADIUS as i32,
            by - BUBBLE_RADIUS as i32,
            BUBBLE_RADIUS * 2,
            BUBBLE_RADIUS * 2,
            tokens::color::PRIMARY,
        );

        let level = ax.abs() + ay.abs() < LEVEL_TOLERANCE;
        if level {
            ui::header_pill(&p, "LEVEL", Variant::Success);
        } else {
            let pct = ((ax.abs() + ay.abs()) * 100.0) as i32;
            let tilt = format!("{pct:3}%");
            ui::header_pill(&p, &tilt, Variant::Muted);
        }

        let axes = format!("ax={ax:+.2}  ay={ay:+.2}");
        ui::key_value(&p, 20, " ", &axes);

        last_bubble = (bx, by);
        p.time.delay_ms(33);
    }
}
