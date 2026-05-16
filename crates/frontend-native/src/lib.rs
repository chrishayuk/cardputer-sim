//! Native frontend: opens a minifb window, runs the firmware in a background
//! thread, and pumps keyboard events + framebuffer blits at ~60 Hz.
//!
//! macOS requires the window event loop to run on the main thread; firmware
//! therefore runs on a spawned worker thread.

mod audio;
mod host_keymap;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use cardputer_hal::{Board, KeyEvent, OverflowPolicy, DISPLAY_HEIGHT, DISPLAY_WIDTH};
use cardputer_hal_sim::SimPlatform;
use cardsim_core::{AudioIn, AudioOut, BoardState, ModifierState, SdMount, SharedBoard, FB_PIXELS};
use minifb::{Key, KeyRepeat, Scale, ScaleMode, Window, WindowOptions};

use host_keymap::translate_key;

const DEFAULT_AUDIO_RATE: u32 = 44_100;
const AUDIO_BUFFER_CAPACITY: usize = 1 << 16;
const LED_OVERLAY_SIZE: u32 = 10;

#[derive(Clone, Debug)]
pub struct RunConfig {
    pub board: Board,
    pub title: Option<String>,
    pub overflow_policy: OverflowPolicy,
    /// Host directory backing the virtual SD card. `None` leaves SD unmounted.
    pub sd_mount: Option<PathBuf>,
    /// Bind address for the JSON scripting socket, e.g. `127.0.0.1:9123`.
    pub script_addr: Option<String>,
    /// Open the host microphone. Off by default — opting in causes a
    /// permission prompt on macOS the first time.
    pub mic_enabled: bool,
}

impl Default for RunConfig {
    fn default() -> Self {
        Self {
            board: Board::Original,
            title: None,
            overflow_policy: OverflowPolicy::DropNewest,
            sd_mount: None,
            script_addr: None,
            mic_enabled: false,
        }
    }
}

pub fn run<F>(cfg: RunConfig, firmware: F) -> Result<(), Box<dyn std::error::Error>>
where
    F: FnOnce(SimPlatform) + Send + 'static,
{
    let title = cfg
        .title
        .clone()
        .unwrap_or_else(|| format!("Cardputer Sim [{}]", cfg.board.short_name()));

    let sd_mount = match cfg.sd_mount {
        Some(path) => match SdMount::new(path.clone()) {
            Ok(m) => Some(m),
            Err(e) => {
                eprintln!("[cardsim] SD mount {} unavailable: {}", path.display(), e);
                None
            }
        },
        None => None,
    };

    let board: SharedBoard = Arc::new(Mutex::new(
        BoardState::new(cfg.board)
            .with_overflow_policy(cfg.overflow_policy)
            .with_sd_mount(sd_mount),
    ));

    let audio_out = Arc::new(Mutex::new(AudioOut::new(
        DEFAULT_AUDIO_RATE,
        AUDIO_BUFFER_CAPACITY,
    )));
    let audio_in = Arc::new(Mutex::new(AudioIn::new(
        DEFAULT_AUDIO_RATE,
        AUDIO_BUFFER_CAPACITY,
    )));

    let _audio_out_stream = match audio::start_output(audio_out.clone()) {
        Ok(s) => Some(s),
        Err(e) => {
            eprintln!("[cardsim] audio output unavailable: {e}");
            None
        }
    };
    let _audio_in_stream = if cfg.mic_enabled {
        match audio::start_input(audio_in.clone()) {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("[cardsim] audio input unavailable: {e}");
                None
            }
        }
    } else {
        None
    };

    if let Some(addr) = cfg.script_addr.as_deref() {
        if let Err(e) = cardsim_script::start(addr, board.clone()) {
            eprintln!("[cardsim] scripting socket failed on {addr}: {e}");
        }
    }

    let board_for_firmware = board.clone();
    let audio_out_for_firmware = audio_out.clone();
    let audio_in_for_firmware = audio_in.clone();
    std::thread::Builder::new()
        .name("cardsim-firmware".into())
        .spawn(move || {
            let platform = SimPlatform::new(
                board_for_firmware,
                audio_out_for_firmware,
                audio_in_for_firmware,
            );
            firmware(platform);
        })?;

    let mut window = Window::new(
        &title,
        DISPLAY_WIDTH as usize,
        DISPLAY_HEIGHT as usize,
        WindowOptions {
            resize: true,
            scale: Scale::X4,
            scale_mode: ScaleMode::AspectRatioStretch,
            ..WindowOptions::default()
        },
    )?;
    window.set_target_fps(60);

    let mut frame: Vec<u32> = vec![0; FB_PIXELS];
    let mut prev_f2 = false;
    let mut prev_f3 = false;

    while window.is_open() && !window.is_key_down(Key::Escape) {
        let modifiers = sample_modifiers(&window);

        let f2_down = window.is_key_down(Key::F2);
        if f2_down && !prev_f2 && cfg.board.has_headphone_jack() {
            let mut b = board.lock().unwrap();
            b.headphone_jack.inserted = !b.headphone_jack.inserted;
        }
        prev_f2 = f2_down;

        let f3_down = window.is_key_down(Key::F3);
        if f3_down != prev_f3 {
            board.lock().unwrap().set_g0(f3_down);
        }
        prev_f3 = f3_down;

        let pressed = window.get_keys_pressed(KeyRepeat::Yes);
        let mut events: Vec<KeyEvent> = Vec::new();
        for k in pressed {
            if let Some(ev) = translate_key(k, modifiers.shift) {
                events.push(ev);
            }
        }

        let led;
        {
            let mut b = board.lock().unwrap();
            b.modifiers = modifiers;
            if !events.is_empty() {
                b.push_key_events(events);
            }
            b.framebuffer.copy_to_argb(&mut frame);
            led = b.led;
        }
        if !led.is_off() {
            draw_led_overlay(&mut frame, led.r, led.g, led.b);
        }
        window.update_with_buffer(&frame, DISPLAY_WIDTH as usize, DISPLAY_HEIGHT as usize)?;
    }

    board.lock().unwrap().exit_requested = true;
    Ok(())
}

fn sample_modifiers(w: &Window) -> ModifierState {
    ModifierState {
        shift: w.is_key_down(Key::LeftShift) || w.is_key_down(Key::RightShift),
        fn_: w.is_key_down(Key::F1),
        ctrl: w.is_key_down(Key::LeftCtrl) || w.is_key_down(Key::RightCtrl),
        opt: w.is_key_down(Key::LeftAlt),
        alt: w.is_key_down(Key::RightAlt),
    }
}

/// Composite the WS2812 indicator into the rendered frame buffer. Drawn into
/// the minifb buffer copy only, so the firmware-facing framebuffer is
/// untouched.
fn draw_led_overlay(frame: &mut [u32], r: u8, g: u8, b: u8) {
    let color = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
    let border = 0x222222u32;
    let w = DISPLAY_WIDTH;
    let x0 = w - LED_OVERLAY_SIZE - 2;
    let y0 = 2u32;
    for dy in 0..LED_OVERLAY_SIZE {
        for dx in 0..LED_OVERLAY_SIZE {
            let on_border =
                dx == 0 || dy == 0 || dx == LED_OVERLAY_SIZE - 1 || dy == LED_OVERLAY_SIZE - 1;
            let px = ((y0 + dy) * w + (x0 + dx)) as usize;
            frame[px] = if on_border { border } else { color };
        }
    }
}
