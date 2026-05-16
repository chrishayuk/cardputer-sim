//! Headless capture demo. Runs a tiny firmware in the windowless frontend,
//! scripts some typing, snapshots three frames to ./snapshots/, and prints
//! the captured paths.
//!
//! Run: `cargo run -p headless-snapshot`

use std::path::PathBuf;

use cardputer_hal::{Board, Color};
use cardputer_hal_sim::SimPlatform;
use frontend_headless::{HeadlessAction, HeadlessConfig};

fn main() -> std::io::Result<()> {
    let out = PathBuf::from("snapshots");
    let cfg = HeadlessConfig {
        board: Board::Adv,
        frames: 200,
        ms_per_frame: 10,
        capture_dir: Some(out.clone()),
        capture_every: 0,
        script: vec![
            (5, HeadlessAction::Snapshot("01-splash.png".into())),
            (30, HeadlessAction::Type("hi cardputer".into())),
            (
                60,
                HeadlessAction::SetImu {
                    accel: Some([0.7, 0.0, 0.7]),
                    gyro: None,
                    temperature: Some(32.5),
                },
            ),
            (70, HeadlessAction::Snapshot("02-typed.png".into())),
            (90, HeadlessAction::Type("\n".into())),
            (120, HeadlessAction::Snapshot("03-cleared.png".into())),
        ],
        ..Default::default()
    };

    let report = frontend_headless::run(cfg, firmware)?;
    println!("frames ran: {}", report.frames_ran);
    println!("captures:");
    for p in &report.captures {
        println!("  {}", p.display());
    }
    Ok(())
}

fn firmware(sim: SimPlatform) {
    let d = &sim.display;
    let kb = &sim.keyboard;
    let t = &sim.time;

    d.fill(Color::rgb(0x08, 0x0A, 0x18));
    d.fill_rect(0, 0, 240, 14, Color::rgb(0xFF, 0x80, 0x10));
    d.draw_text(4, 3, "Headless Snapshot Demo", Color::BLACK);
    d.draw_text(
        4,
        22,
        "type via scripted input.",
        Color::rgb(0x80, 0x80, 0x80),
    );

    let mut text = String::new();
    let mut blink = true;
    let mut last = t.millis();

    loop {
        let ev = kb.poll();
        for c in &ev.chars {
            text.push(*c);
        }
        if ev.backspace {
            text.pop();
        }
        if ev.enter {
            text.clear();
        }

        if t.millis().saturating_sub(last) > 250 {
            blink = !blink;
            last = t.millis();
        }

        d.fill_rect(0, 56, 240, 16, Color::rgb(0x08, 0x0A, 0x18));
        d.draw_text(4, 58, ">", Color::rgb(0x40, 0xC0, 0x80));
        d.draw_text(14, 58, &text, Color::WHITE);
        if blink {
            let cx = 14 + text.chars().count() as i32 * 6;
            d.fill_rect(cx, 58, 6, 10, Color::WHITE);
        }

        if let Some(imu) = &sim.imu {
            let (ax, ay, az) = imu.accel();
            d.fill_rect(0, 92, 240, 10, Color::rgb(0x08, 0x0A, 0x18));
            d.draw_text(
                4,
                92,
                &format!("imu  a:{ax:+.2} {ay:+.2} {az:+.2}g"),
                Color::rgb(0x80, 0x80, 0x80),
            );
        }

        t.delay_ms(8);
    }
}
