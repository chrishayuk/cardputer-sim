//! Browser frontend.
//!
//! No Rust threads in the browser — the firmware is implemented as a `tick`
//! function that JS calls once per `requestAnimationFrame`. The wasm module
//! holds [`BoardState`] in a thread-local, exposes setters for keyboard +
//! peripheral input, and lets JS copy the framebuffer as RGBA for
//! `ImageData` blits and pull i16 audio samples as f32 for WebAudio.
//!
//! Build:
//! ```text
//! wasm-pack build crates/frontend-wasm --target web --out-dir ../../web/pkg
//! ```

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use cardputer_hal::{Board, Color};
#[cfg(target_arch = "wasm32")]
use cardsim_core::FB_PIXELS;
use cardsim_core::{AudioOut, BoardState};
use std::cell::RefCell;
use std::f32::consts::TAU;

const HEADER: Color = Color::rgb(0xFF, 0x80, 0x10);
const PROMPT: Color = Color::rgb(0x40, 0xC0, 0x80);
const DIM: Color = Color::rgb(0x80, 0x80, 0x80);
const MODIFIER_ON: Color = Color::rgb(0xFF, 0xC0, 0x40);
const MODIFIER_OFF: Color = Color::rgb(0x30, 0x30, 0x30);

const DEFAULT_SAMPLE_RATE: u32 = 44_100;
const AUDIO_CAPACITY: usize = 1 << 16;

struct Demo {
    board: BoardState,
    audio_out: AudioOut,
    text: String,
    cursor_visible: bool,
    last_blink_ms: u64,
    vtime_ms: u64,
    last_g0_tap_count: u32,
    g0_tap_count: u32,
}

impl Demo {
    fn new() -> Self {
        let mut board = BoardState::new(Board::Adv);
        board.framebuffer.fill(Color::BLACK);
        board.framebuffer.fill_rect(0, 0, 240, 14, HEADER);
        Self {
            board,
            audio_out: AudioOut::new(DEFAULT_SAMPLE_RATE, AUDIO_CAPACITY),
            text: String::new(),
            cursor_visible: true,
            last_blink_ms: 0,
            vtime_ms: 0,
            last_g0_tap_count: 0,
            g0_tap_count: 0,
        }
    }

    fn draw_text(&mut self, x: i32, y: i32, text: &str, color: Color) {
        use embedded_graphics::{
            mono_font::{ascii::FONT_6X10, MonoTextStyle},
            pixelcolor::Rgb565,
            prelude::*,
            text::{Baseline, Text},
        };
        let rgb = Rgb565::new(color.r >> 3, color.g >> 2, color.b >> 3);
        let style = MonoTextStyle::new(&FONT_6X10, rgb);
        let _ = Text::with_baseline(text, Point::new(x, y), style, Baseline::Top)
            .draw(&mut self.board.framebuffer);
    }

    fn render_splash(&mut self) {
        self.draw_text(4, 3, "Cardputer Sim — wasm", Color::BLACK);
        self.draw_text(4, 22, "board: cardputer-adv (web)", Color::WHITE);
        self.draw_text(4, 34, "type — enter beeps + clears", DIM);
    }

    fn push_tone(&mut self, freq_hz: u32, ms: u32, amplitude: i16) {
        let rate = self.audio_out.sample_rate;
        let n = (rate as u64 * ms as u64 / 1000) as usize;
        let mut samples = Vec::with_capacity(n);
        let omega = TAU * freq_hz as f32 / rate as f32;
        let (volume, muted) = (self.board.audio_codec.volume, self.board.audio_codec.muted);
        let gain = if muted { 0.0 } else { volume as f32 / 100.0 };
        for i in 0..n {
            let s = (omega * i as f32).sin();
            samples.push(((s * amplitude as f32) * gain) as i16);
        }
        self.audio_out.push(&samples);
    }

    fn tick(&mut self, dt_ms: u32) {
        self.vtime_ms = self.vtime_ms.saturating_add(dt_ms as u64);

        let ev = self.board.drain_key_events();
        let mut dirty = ev.any_event();

        for c in &ev.chars {
            if self.text.chars().count() < 36 {
                self.text.push(*c);
            }
        }
        if ev.backspace {
            self.text.pop();
        }
        if ev.enter {
            self.text.clear();
            self.push_tone(880, 60, 12_000);
        }

        // G0 edge detection (mirrors SimBtnA.was_pressed semantics)
        if self.board.g0_button.edge_pressed {
            self.board.g0_button.edge_pressed = false;
            self.g0_tap_count = self.g0_tap_count.saturating_add(1);
            self.push_tone(440, 40, 10_000);
            dirty = true;
        }

        if self.vtime_ms.saturating_sub(self.last_blink_ms) >= 500 {
            self.cursor_visible = !self.cursor_visible;
            self.last_blink_ms = self.vtime_ms;
            dirty = true;
        }

        if dirty {
            self.board
                .framebuffer
                .fill_rect(0, 56, 240, 16, Color::BLACK);
            self.draw_text(4, 58, ">", PROMPT);
            self.draw_text(14, 58, &self.text.clone(), Color::WHITE);
            if self.cursor_visible {
                let cursor_x = 14 + self.text.chars().count() as i32 * 6;
                self.board
                    .framebuffer
                    .fill_rect(cursor_x, 58, 6, 10, Color::WHITE);
            }

            self.draw_mod(4, 76, "FN", ev.fn_);
            self.draw_mod(28, 76, "SHIFT", ev.shift);
            self.draw_mod(64, 76, "CTRL", ev.ctrl);
            self.draw_mod(94, 76, "OPT", ev.opt);
            self.draw_mod(120, 76, "ALT", ev.alt);

            self.board
                .framebuffer
                .fill_rect(0, 92, 240, 10, Color::BLACK);
            let (ax, ay, az) = self.board.imu.accel;
            let imu_line = format!("imu  a:{ax:+.2} {ay:+.2} {az:+.2}g");
            self.draw_text(4, 92, &imu_line, DIM);

            self.board
                .framebuffer
                .fill_rect(0, 104, 240, 10, Color::BLACK);
            let inserted = if self.board.headphone_jack.inserted {
                "in "
            } else {
                "out"
            };
            let line = format!("jack:{} g0 taps:{}", inserted, self.g0_tap_count);
            self.draw_text(4, 104, &line, DIM);

            // Update the simulated WS2812 colour each time the user types.
            if !ev.chars.is_empty() {
                let palette: [(u8, u8, u8); 6] = [
                    (0x40, 0x10, 0x10),
                    (0x80, 0x20, 0x00),
                    (0x60, 0x80, 0x00),
                    (0x00, 0x80, 0x40),
                    (0x00, 0x40, 0x80),
                    (0x30, 0x10, 0x80),
                ];
                let idx = (self.text.chars().count()) % palette.len();
                let (r, g, b) = palette[idx];
                self.board.led.r = r;
                self.board.led.g = g;
                self.board.led.b = b;
            }
        }

        let _ = self.last_g0_tap_count;
    }

    fn draw_mod(&mut self, x: i32, y: i32, label: &str, on: bool) {
        let color = if on { MODIFIER_ON } else { MODIFIER_OFF };
        let w = (label.len() as u32) * 6 + 2;
        self.board.framebuffer.fill_rect(x, y, w, 12, Color::BLACK);
        self.draw_text(x + 1, y + 1, label, color);
    }
}

thread_local! {
    static DEMO: RefCell<Option<Demo>> = const { RefCell::new(None) };
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    use cardputer_hal::KeyEvent;
    use wasm_bindgen::prelude::*;

    fn with_demo<F, R>(default: R, f: F) -> R
    where
        F: FnOnce(&mut Demo) -> R,
    {
        DEMO.with(|d| {
            if let Some(demo) = d.borrow_mut().as_mut() {
                f(demo)
            } else {
                default
            }
        })
    }

    #[wasm_bindgen]
    pub fn cardsim_init() {
        console_error_panic_hook::set_once();
        DEMO.with(|d| {
            let mut demo = Demo::new();
            demo.render_splash();
            *d.borrow_mut() = Some(demo);
        });
    }

    #[wasm_bindgen]
    pub fn cardsim_tick(dt_ms: u32) {
        with_demo((), |demo| demo.tick(dt_ms));
    }

    #[wasm_bindgen]
    pub fn cardsim_char(c: char) {
        with_demo((), |demo| {
            demo.board.push_key_events([KeyEvent::Char(c)]);
        });
    }

    #[wasm_bindgen]
    pub fn cardsim_special(name: &str) {
        let ev = match name {
            "Enter" => KeyEvent::Enter,
            "Backspace" => KeyEvent::Backspace,
            "Tab" => KeyEvent::Tab,
            "Escape" => KeyEvent::Escape,
            "ArrowUp" => KeyEvent::Up,
            "ArrowDown" => KeyEvent::Down,
            "ArrowLeft" => KeyEvent::Left,
            "ArrowRight" => KeyEvent::Right,
            _ => return,
        };
        with_demo((), |demo| {
            demo.board.push_key_events([ev]);
        });
    }

    /// Configure the sample rate WebAudio is running at so synthesized tones
    /// (e.g. `tone()`) land at the right pitch.
    #[wasm_bindgen]
    pub fn cardsim_audio_set_sample_rate(rate: u32) {
        with_demo((), |demo| {
            demo.audio_out.sample_rate = rate.max(8_000);
        });
    }

    /// Fill `out` with f32 mono samples (range −1..=1) and return how many
    /// were copied. Missing samples are zero-padded — JS can safely pass a
    /// fixed-size buffer matching the audio-worklet quantum.
    #[wasm_bindgen]
    pub fn cardsim_audio_pop_f32(out: &mut [f32]) -> u32 {
        with_demo(0u32, |demo| {
            let popped = demo.audio_out.pop_n(out.len());
            let mut n = 0u32;
            for (i, s) in popped.iter().enumerate() {
                out[i] = (*s as f32) / 32768.0;
                if *s != 0 {
                    n = n.saturating_add(1);
                }
            }
            // pop_n already zero-pads on underrun
            let _ = n;
            popped.len() as u32
        })
    }

    #[wasm_bindgen]
    pub fn cardsim_framebuffer(out: &mut [u8]) {
        with_demo((), |demo| {
            demo.board.framebuffer.copy_to_rgba8(out);
        });
    }

    #[wasm_bindgen]
    pub fn cardsim_framebuffer_bytes() -> usize {
        FB_PIXELS * 4
    }

    #[wasm_bindgen]
    pub fn cardsim_width() -> u32 {
        cardputer_hal::DISPLAY_WIDTH
    }

    #[wasm_bindgen]
    pub fn cardsim_height() -> u32 {
        cardputer_hal::DISPLAY_HEIGHT
    }

    /// Packed LED colour as 0x00RRGGBB.
    #[wasm_bindgen]
    pub fn cardsim_get_led() -> u32 {
        with_demo(0u32, |demo| {
            let l = demo.board.led;
            ((l.r as u32) << 16) | ((l.g as u32) << 8) | l.b as u32
        })
    }

    #[wasm_bindgen]
    pub fn cardsim_set_imu(ax: f32, ay: f32, az: f32, gx: f32, gy: f32, gz: f32, temperature: f32) {
        with_demo((), |demo| {
            demo.board.imu.accel = (ax, ay, az);
            demo.board.imu.gyro = (gx, gy, gz);
            demo.board.imu.temperature = temperature;
        });
    }

    #[wasm_bindgen]
    pub fn cardsim_set_jack(inserted: bool) {
        with_demo((), |demo| {
            demo.board.headphone_jack.inserted = inserted;
        });
    }

    #[wasm_bindgen]
    pub fn cardsim_btn_tap() {
        with_demo((), |demo| {
            demo.board.set_g0(true);
            demo.board.set_g0(false);
        });
    }
}
