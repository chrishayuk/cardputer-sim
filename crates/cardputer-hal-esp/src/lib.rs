//! ESP32-S3 backend for `cardputer-hal` — the real Cardputer.
//!
//! Status: incremental build-out. Real drivers land peripheral-by-peripheral;
//! everything else logs over `esp-println` so a flashed firmware visibly
//! exercises the event loop without panicking.
//!
//! Currently real:
//! - [`display`] — ST7789 over SPI via `mipidsi` + `embedded-graphics`.
//! - [`keyboard`] — 4×14 matrix scan via 74HC138 row mux + GPIO column reads.
//! - [`led`] — WS2812 via the RMT peripheral (`esp-hal-smartled`).
//! - [`btn_a`] — G0 side button via GPIO with internal pull-up.
//! - [`EspTime`] — `esp_hal::time::now()` and `Delay`.
//!
//! Still stubbed (each will graduate to a real driver):
//! - Speaker / Mic (I2S)
//! - SD card (SPI over the shared bus)
//! - WiFi / IR / IMU / AudioCodec / Jack

#![no_std]

extern crate alloc;

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use cardputer_hal::{
    AudioCodec, Board, Imu, Ir, Jack, Mic, Platform, Sd, SdError, Speaker, Time, Wifi,
};

use esp_backtrace as _;

pub mod btn_a;
pub mod display;
pub mod keyboard;
pub mod led;
pub mod pin_map;

pub use btn_a::EspBtnA;
pub use display::EspDisplay;
pub use esp_hal::main;
pub use keyboard::EspKeyboard;
pub use led::EspLed;

/// Initialize the global heap. Called by [`run`] before any allocation.
fn init_heap() {
    esp_alloc::heap_allocator!(72 * 1024);
}

/// Device entry point. Sets up peripherals, hands a [`Platform`] to your
/// firmware, panics if firmware returns.
///
/// Use via `cardputer::run_device(firmware)` (the umbrella crate forwards
/// here).
pub fn run<F>(firmware: F) -> !
where
    F: FnOnce(Platform),
{
    init_heap();

    let peripherals = esp_hal::init(esp_hal::Config::default());

    display::init(
        peripherals.SPI2,
        peripherals.GPIO36,
        peripherals.GPIO35,
        peripherals.GPIO37,
        peripherals.GPIO34,
        peripherals.GPIO33,
        peripherals.GPIO38,
    );
    keyboard::init(
        peripherals.GPIO8,
        peripherals.GPIO9,
        peripherals.GPIO11,
        peripherals.GPIO13,
        peripherals.GPIO15,
        peripherals.GPIO3,
        peripherals.GPIO4,
        peripherals.GPIO5,
        peripherals.GPIO6,
        peripherals.GPIO7,
    );
    led::init(peripherals.RMT, peripherals.GPIO21);
    btn_a::init(peripherals.GPIO0);

    let platform = Platform {
        board: Board::Original,
        display: Box::new(EspDisplay),
        keyboard: Box::new(EspKeyboard),
        time: Box::new(EspTime),
        led: Box::new(EspLed),
        btn_a: Box::new(EspBtnA),
        sd: Box::new(EspSd),
        ir: Box::new(EspIr),
        speaker: Box::new(EspSpeaker),
        mic: Box::new(EspMic),
        wifi: Box::new(EspWifi),
        imu: None,
        audio_codec: None,
        jack: None,
    };

    firmware(platform);
    panic!("firmware returned — Cardputer apps must loop forever");
}

// ─── Time (real) ─────────────────────────────────────────────────────────────

pub struct EspTime;

impl Time for EspTime {
    fn millis(&self) -> u64 {
        esp_hal::time::now().duration_since_epoch().to_millis()
    }
    fn delay_ms(&self, ms: u32) {
        esp_hal::delay::Delay::new().delay_millis(ms);
    }
}

// ─── SD card (stub: unmounted) ───────────────────────────────────────────────

pub struct EspSd;

impl Sd for EspSd {
    fn read(&self, _path: &str) -> Result<Vec<u8>, SdError> {
        Err(SdError::Unmounted)
    }
    fn write(&self, _path: &str, _data: &[u8]) -> Result<(), SdError> {
        Err(SdError::Unmounted)
    }
    fn exists(&self, _path: &str) -> bool {
        false
    }
    fn remove(&self, _path: &str) -> Result<(), SdError> {
        Err(SdError::Unmounted)
    }
    fn list_dir(&self, _path: &str) -> Result<Vec<String>, SdError> {
        Err(SdError::Unmounted)
    }
}

// ─── IR (stub) ───────────────────────────────────────────────────────────────

pub struct EspIr;

impl Ir for EspIr {
    fn tx_pulses(&self, pulses: &[u32]) {
        esp_println::println!("[ir] tx {} pulses", pulses.len());
    }
    fn last_tx(&self) -> Option<Vec<u32>> {
        None
    }
}

// ─── Speaker (stub) ──────────────────────────────────────────────────────────

pub struct EspSpeaker;

impl Speaker for EspSpeaker {
    fn play_pcm(&self, samples: &[i16], sample_rate: u32) {
        esp_println::println!("[speaker] {} samples @ {} Hz", samples.len(), sample_rate);
    }
    fn tone(&self, freq_hz: u32, duration_ms: u32, _amplitude: i16) {
        esp_println::println!("[speaker] tone {} Hz / {} ms", freq_hz, duration_ms);
    }
}

// ─── Mic (stub: never produces samples) ──────────────────────────────────────

pub struct EspMic;

impl Mic for EspMic {
    fn sample_rate(&self) -> u32 {
        44_100
    }
    fn is_active(&self) -> bool {
        false
    }
    fn read(&self, _n: usize) -> Vec<i16> {
        Vec::new()
    }
    fn read_into(&self, _buf: &mut [i16]) -> usize {
        0
    }
    fn available(&self) -> usize {
        0
    }
}

// ─── WiFi (stub: always disconnected) ────────────────────────────────────────

pub struct EspWifi;

impl Wifi for EspWifi {
    fn is_connected(&self) -> bool {
        false
    }
    fn connect(&self, _ssid: &str) {}
    fn disconnect(&self) {}
    fn ssid(&self) -> String {
        String::new()
    }
    fn local_ip(&self) -> String {
        String::new()
    }
    fn signal_dbm(&self) -> i16 {
        0
    }
}

// ─── IMU (stub) ──────────────────────────────────────────────────────────────

pub struct EspImu;

impl Imu for EspImu {
    fn accel(&self) -> (f32, f32, f32) {
        (0.0, 0.0, 9.81)
    }
    fn gyro(&self) -> (f32, f32, f32) {
        (0.0, 0.0, 0.0)
    }
    fn temperature(&self) -> f32 {
        25.0
    }
}

// ─── Audio codec (stub) ──────────────────────────────────────────────────────

pub struct EspAudioCodec;

impl AudioCodec for EspAudioCodec {
    fn volume(&self) -> u8 {
        80
    }
    fn set_volume(&self, _v: u8) {}
    fn muted(&self) -> bool {
        false
    }
    fn set_muted(&self, _m: bool) {}
}

// ─── Jack (stub) ─────────────────────────────────────────────────────────────

pub struct EspJack;

impl Jack for EspJack {
    fn is_inserted(&self) -> bool {
        false
    }
}
