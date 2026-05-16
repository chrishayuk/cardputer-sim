//! Per-peripheral traits implemented by host (sim) and device backends.
//!
//! Firmware writes against these traits — concretely, against a [`Platform`]
//! struct that holds `Box<dyn Trait>` for each peripheral. The same firmware
//! function therefore runs unchanged on the simulator and on real hardware;
//! the backend is selected by Cargo feature at compile time.
//!
//! [`Platform`]: crate::Platform

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use crate::{Color, KeyEvents};

pub trait Display: Send + Sync {
    fn width(&self) -> u32;
    fn height(&self) -> u32;
    fn fill(&self, color: Color);
    fn fill_rect(&self, x: i32, y: i32, w: u32, h: u32, color: Color);
    /// Render text at the default 6×10 monospace font — fine for fine detail
    /// but small on the real 1.14" Cardputer screen.
    fn draw_text(&self, x: i32, y: i32, text: &str, color: Color);
    /// Render text at a larger font (10×20) suitable for headlines / values
    /// you want readable across the room. Default impl falls back to
    /// `draw_text` so backends that don't yet support multi-font rendering
    /// still produce something visible.
    fn draw_text_big(&self, x: i32, y: i32, text: &str, color: Color) {
        self.draw_text(x, y, text, color);
    }
    fn flush(&self);
}

pub trait Keyboard: Send + Sync {
    fn poll(&self) -> KeyEvents;
}

pub trait Time: Send + Sync {
    fn millis(&self) -> u64;
    fn delay_ms(&self, ms: u32);
}

pub trait Led: Send + Sync {
    fn set_rgb(&self, r: u8, g: u8, b: u8);
    fn off(&self);
    fn get(&self) -> (u8, u8, u8);
}

pub trait BtnA: Send + Sync {
    fn is_pressed(&self) -> bool;
    fn was_pressed(&self) -> bool;
    fn was_released(&self) -> bool;
}

#[derive(Debug)]
pub enum SdError {
    Unmounted,
    InvalidPath,
    /// Host I/O error, carried as a string so the type is portable to `no_std`
    /// backends. The host (`std`) crate fills this in via the
    /// `From<std::io::Error>` impl gated on the `std` feature.
    Io(String),
}

impl fmt::Display for SdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SdError::Unmounted => write!(f, "SD card not mounted"),
            SdError::InvalidPath => write!(f, "invalid SD path"),
            SdError::Io(msg) => write!(f, "{msg}"),
        }
    }
}

impl core::error::Error for SdError {}

#[cfg(feature = "std")]
impl From<std::io::Error> for SdError {
    fn from(e: std::io::Error) -> Self {
        use alloc::string::ToString;
        SdError::Io(e.to_string())
    }
}

pub trait Sd: Send + Sync {
    fn read(&self, path: &str) -> Result<Vec<u8>, SdError>;
    fn write(&self, path: &str, data: &[u8]) -> Result<(), SdError>;
    fn exists(&self, path: &str) -> bool;
    fn remove(&self, path: &str) -> Result<(), SdError>;
    fn list_dir(&self, path: &str) -> Result<Vec<String>, SdError>;
}

pub trait Ir: Send + Sync {
    fn tx_pulses(&self, pulses: &[u32]);
    fn last_tx(&self) -> Option<Vec<u32>>;
}

pub trait Speaker: Send + Sync {
    fn play_pcm(&self, samples: &[i16], sample_rate: u32);
    fn tone(&self, freq_hz: u32, duration_ms: u32, amplitude: i16);
}

pub trait Mic: Send + Sync {
    fn sample_rate(&self) -> u32;
    fn is_active(&self) -> bool;
    fn read(&self, n: usize) -> Vec<i16>;
    fn read_into(&self, buf: &mut [i16]) -> usize;
    fn available(&self) -> usize;
}

pub trait Wifi: Send + Sync {
    fn is_connected(&self) -> bool;
    fn connect(&self, ssid: &str);
    fn disconnect(&self);
    fn ssid(&self) -> String;
    fn local_ip(&self) -> String;
    fn signal_dbm(&self) -> i16;
}

pub trait Imu: Send + Sync {
    fn accel(&self) -> (f32, f32, f32);
    fn gyro(&self) -> (f32, f32, f32);
    fn temperature(&self) -> f32;
}

pub trait AudioCodec: Send + Sync {
    fn volume(&self) -> u8;
    fn set_volume(&self, v: u8);
    fn muted(&self) -> bool;
    fn set_muted(&self, m: bool);
}

pub trait Jack: Send + Sync {
    fn is_inserted(&self) -> bool;
}
