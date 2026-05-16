//! Default `cardsim` runner. Boots a small demo firmware showing the splash,
//! a typing test with blinking cursor, modifier indicators, the WS2812 LED,
//! the G0 side button, a beep on enter, and (on Adv) the IMU / codec / jack.

use std::path::PathBuf;
use std::process::ExitCode;

use cardputer_hal::{Board, Color, OverflowPolicy};
use cardputer_hal_sim::{SimDisplay, SimPlatform};
use frontend_native::RunConfig;

const CARDPUTER_ORANGE: Color = Color::rgb(0xFF, 0x80, 0x10);
const PROMPT_GREEN: Color = Color::rgb(0x40, 0xC0, 0x80);
const DIM: Color = Color::rgb(0x80, 0x80, 0x80);
const MODIFIER_ON: Color = Color::rgb(0xFF, 0xC0, 0x40);
const MODIFIER_OFF: Color = Color::rgb(0x30, 0x30, 0x30);

const LED_PALETTE: &[(u8, u8, u8)] = &[
    (0x40, 0x10, 0x10),
    (0x80, 0x20, 0x00),
    (0x60, 0x80, 0x00),
    (0x00, 0x80, 0x40),
    (0x00, 0x40, 0x80),
    (0x30, 0x10, 0x80),
];

fn main() -> ExitCode {
    let cfg = match parse_args() {
        Ok(cfg) => cfg,
        Err(Exit::Help) => return ExitCode::SUCCESS,
        Err(Exit::Usage(msg)) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };

    if let Err(e) = frontend_native::run(cfg, demo) {
        eprintln!("cardsim: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

enum Exit {
    Help,
    Usage(String),
}

fn parse_args() -> Result<RunConfig, Exit> {
    let mut cfg = RunConfig::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let (flag, value) = if let Some(eq) = arg.find('=') {
            let (k, v) = arg.split_at(eq);
            (k.to_string(), Some(v[1..].to_string()))
        } else {
            (arg, None)
        };
        fn take<I: Iterator<Item = String>>(label: &str, it: &mut I) -> Result<String, Exit> {
            it.next()
                .ok_or_else(|| Exit::Usage(format!("{label} requires a value")))
        }
        match flag.as_str() {
            "-h" | "--help" => {
                print_help();
                return Err(Exit::Help);
            }
            "--board" => {
                let v = match value {
                    Some(v) => v,
                    None => take("--board", &mut args)?,
                };
                cfg.board = parse_board(&v)?;
            }
            "--fifo-overflow" => {
                let v = match value {
                    Some(v) => v,
                    None => take("--fifo-overflow", &mut args)?,
                };
                cfg.overflow_policy = parse_policy(&v)?;
            }
            "--sd-mount" => {
                let v = match value {
                    Some(v) => v,
                    None => take("--sd-mount", &mut args)?,
                };
                cfg.sd_mount = Some(PathBuf::from(v));
            }
            "--script-port" => {
                let v = match value {
                    Some(v) => v,
                    None => take("--script-port", &mut args)?,
                };
                let port: u16 = v
                    .parse()
                    .map_err(|_| Exit::Usage(format!("invalid port: {v}")))?;
                cfg.script_addr = Some(format!("127.0.0.1:{port}"));
            }
            "--mic" => {
                cfg.mic_enabled = true;
            }
            other => return Err(Exit::Usage(format!("unknown argument: {other}"))),
        }
    }
    cfg.title = Some(format!("Cardputer Sim — demo [{}]", cfg.board.short_name()));
    Ok(cfg)
}

fn print_help() {
    println!("cardsim — Cardputer Simulator\n");
    println!("USAGE:");
    println!("    cardsim [OPTIONS]\n");
    println!("OPTIONS:");
    println!("    --board <cardputer|cardputer-adv>   Board profile (default: cardputer)");
    println!("    --fifo-overflow <drop-oldest|drop-newest>");
    println!("                                        Adv FIFO policy (default: drop-newest)");
    println!("    --sd-mount <dir>                    Host dir backing the virtual SD card");
    println!("    --script-port <port>                Bind scripting socket on 127.0.0.1:<port>");
    println!("    --mic                               Open host microphone for SimMic input");
    println!("    -h, --help                          Print this help");
    println!("\nHOTKEYS:");
    println!("    F1            Cardputer Fn modifier");
    println!("    F2            Toggle headphone-jack insertion (Adv only)");
    println!("    F3            Hold = G0 side-button pressed");
    println!("    Esc           Quit");
}

fn parse_board(v: &str) -> Result<Board, Exit> {
    match v {
        "cardputer" | "original" => Ok(Board::Original),
        "cardputer-adv" | "adv" => Ok(Board::Adv),
        other => Err(Exit::Usage(format!("unknown board: {other}"))),
    }
}

fn parse_policy(v: &str) -> Result<OverflowPolicy, Exit> {
    match v {
        "drop-oldest" | "drop_oldest" => Ok(OverflowPolicy::DropOldest),
        "drop-newest" | "drop_newest" => Ok(OverflowPolicy::DropNewest),
        other => Err(Exit::Usage(format!("unknown fifo policy: {other}"))),
    }
}

fn demo(sim: SimPlatform) {
    let d = &sim.display;
    let kb = &sim.keyboard;
    let t = &sim.time;

    d.fill(Color::BLACK);
    d.fill_rect(0, 0, 240, 14, CARDPUTER_ORANGE);
    d.draw_text(4, 3, "M5 Cardputer Sim  v0.1", Color::BLACK);
    d.draw_text(
        4,
        18,
        &format!("board: {}", sim.board.short_name()),
        Color::WHITE,
    );
    d.draw_text(4, 30, "type, enter=clear, F3=G0, esc=quit", DIM);

    let mut text = String::new();
    let mut cursor_visible = true;
    let mut last_blink = t.millis();
    let mut led_idx: usize = 0;
    let mut g0_was_pressed = 0u32;

    loop {
        let ev = kb.poll();
        let mut dirty = ev.any_event();

        for c in &ev.chars {
            if text.chars().count() < 36 {
                text.push(*c);
            }
            led_idx = (led_idx + 1) % LED_PALETTE.len();
            let (r, g, b) = LED_PALETTE[led_idx];
            sim.led.set_rgb(r, g, b);
        }
        if ev.backspace {
            text.pop();
        }
        if ev.enter {
            text.clear();
            sim.speaker.tone(880, 60, 12_000);
        }

        if sim.btn_a.was_pressed() {
            g0_was_pressed = g0_was_pressed.saturating_add(1);
            dirty = true;
        }

        let now = t.millis();
        if now.saturating_sub(last_blink) >= 500 {
            cursor_visible = !cursor_visible;
            last_blink = now;
            dirty = true;
        }

        if dirty {
            d.fill_rect(0, 44, 240, 14, Color::BLACK);
            d.draw_text(4, 46, ">", PROMPT_GREEN);
            d.draw_text(14, 46, &text, Color::WHITE);
            if cursor_visible {
                let cursor_x = 14 + text.chars().count() as i32 * 6;
                d.fill_rect(cursor_x, 46, 6, 10, Color::WHITE);
            }

            draw_mod(d, 4, 62, "FN", ev.fn_);
            draw_mod(d, 28, 62, "SHIFT", ev.shift);
            draw_mod(d, 64, 62, "CTRL", ev.ctrl);
            draw_mod(d, 94, 62, "OPT", ev.opt);
            draw_mod(d, 120, 62, "ALT", ev.alt);

            let g0 = if sim.btn_a.is_pressed() { "DOWN" } else { "up" };
            d.fill_rect(0, 78, 240, 10, Color::BLACK);
            d.draw_text(4, 78, &format!("G0:{g0:<4}  taps:{g0_was_pressed}"), DIM);

            if let Some(imu) = &sim.imu {
                let (ax, ay, az) = imu.accel();
                d.fill_rect(0, 92, 240, 10, Color::BLACK);
                d.draw_text(4, 92, &format!("imu  a:{ax:+.2} {ay:+.2} {az:+.2}g"), DIM);
            }
            if let (Some(codec), Some(jack)) = (&sim.audio_codec, &sim.jack) {
                let mute = if codec.muted() { "M" } else { " " };
                let inserted = if jack.is_inserted() { "in " } else { "out" };
                d.fill_rect(0, 104, 240, 10, Color::BLACK);
                d.draw_text(
                    4,
                    104,
                    &format!(
                        "codec vol:{:3}{}  jack:{}  (F2)",
                        codec.volume(),
                        mute,
                        inserted
                    ),
                    DIM,
                );
            }
        }

        t.delay_ms(16);
    }
}

fn draw_mod(d: &SimDisplay, x: i32, y: i32, label: &str, on: bool) {
    let color = if on { MODIFIER_ON } else { MODIFIER_OFF };
    let w = (label.len() as u32) * 6 + 2;
    d.fill_rect(x, y, w, 12, Color::BLACK);
    d.draw_text(x + 1, y + 1, label, color);
}
