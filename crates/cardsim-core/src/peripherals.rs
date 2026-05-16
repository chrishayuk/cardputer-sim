//! Peripheral state for the virtual board.

use std::collections::VecDeque;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct ImuState {
    /// Acceleration in g for each axis (BMI270 convention: +z out of screen).
    pub accel: (f32, f32, f32),
    /// Angular velocity in deg/s.
    pub gyro: (f32, f32, f32),
    /// Die temperature in °C.
    pub temperature: f32,
}

impl Default for ImuState {
    fn default() -> Self {
        Self {
            accel: (0.0, 0.0, 1.0),
            gyro: (0.0, 0.0, 0.0),
            temperature: 25.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AudioCodecState {
    /// ES8311 output volume, 0–100.
    pub volume: u8,
    pub muted: bool,
}

impl Default for AudioCodecState {
    fn default() -> Self {
        Self {
            volume: 80,
            muted: false,
        }
    }
}

#[derive(Copy, Clone, Debug, Default)]
pub struct HeadphoneJackState {
    pub inserted: bool,
}

#[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
pub struct ModifierState {
    pub shift: bool,
    pub fn_: bool,
    pub ctrl: bool,
    pub opt: bool,
    pub alt: bool,
}

/// WS2812 RGB indicator on the side of the Cardputer.
#[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
pub struct LedState {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl LedState {
    pub fn is_off(&self) -> bool {
        self.r == 0 && self.g == 0 && self.b == 0
    }
}

/// G0 button on the side of the Cardputer (exposed by M5Cardputer.BtnA).
#[derive(Copy, Clone, Default, Debug)]
pub struct ButtonState {
    /// Currently held.
    pub down: bool,
    /// Set on press edge; firmware's `was_pressed()` clears it.
    pub edge_pressed: bool,
    /// Set on release edge; firmware's `was_released()` clears it.
    pub edge_released: bool,
}

/// Host-directory-backed SD card mount.
#[derive(Clone, Debug)]
pub struct SdMount {
    pub root: PathBuf,
}

impl SdMount {
    pub fn new(root: PathBuf) -> std::io::Result<Self> {
        std::fs::create_dir_all(&root)?;
        let canonical = std::fs::canonicalize(&root)?;
        Ok(Self { root: canonical })
    }

    /// Resolve a firmware-side path (`/sd/foo.txt` or `foo.txt`) to a host
    /// path inside the mount, refusing escape via `..`.
    pub fn resolve(&self, path: &str) -> Option<PathBuf> {
        let trimmed = path
            .trim_start_matches('/')
            .strip_prefix("sd/")
            .unwrap_or_else(|| path.trim_start_matches('/'));
        let joined = self.root.join(trimmed);
        let parent = joined.parent().unwrap_or(&self.root);
        let parent_canon = std::fs::canonicalize(parent).ok()?;
        if !parent_canon.starts_with(&self.root) {
            return None;
        }
        Some(joined)
    }
}

#[derive(Clone, Debug, Default)]
pub struct IrLog {
    /// Each entry is a single transmission's pulse durations in microseconds.
    pub tx: VecDeque<Vec<u32>>,
    pub max_history: usize,
}

impl IrLog {
    pub fn new(max_history: usize) -> Self {
        Self {
            tx: VecDeque::new(),
            max_history,
        }
    }

    pub fn record_tx(&mut self, pulses: Vec<u32>) {
        if self.max_history > 0 && self.tx.len() >= self.max_history {
            self.tx.pop_front();
        }
        self.tx.push_back(pulses);
    }
}

/// Pretend WiFi state. The simulator never operates a real radio — firmware
/// that wants to make HTTP/TCP requests just uses `std::net` directly on the
/// host. These fields exist so firmware can read the same status that the
/// `esp-idf-svc::wifi` API would expose on the real device.
#[derive(Clone, Debug)]
pub struct WifiState {
    pub connected: bool,
    pub ssid: String,
    pub ip: String,
    /// Reported signal strength in dBm (more negative is weaker).
    pub signal_dbm: i16,
}

impl Default for WifiState {
    fn default() -> Self {
        Self {
            connected: true,
            ssid: "host-passthrough".into(),
            ip: "127.0.0.1".into(),
            signal_dbm: -45,
        }
    }
}

/// Speaker output sample buffer. Single producer (firmware via SimSpeaker),
/// single consumer (cpal output thread). i16 mono at `sample_rate`.
#[derive(Debug)]
pub struct AudioOut {
    pub samples: VecDeque<i16>,
    pub sample_rate: u32,
    pub capacity: usize,
    pub underrun_count: u64,
}

impl AudioOut {
    pub fn new(sample_rate: u32, capacity: usize) -> Self {
        Self {
            samples: VecDeque::with_capacity(capacity),
            sample_rate,
            capacity,
            underrun_count: 0,
        }
    }

    /// Push samples, dropping the oldest when the buffer is full.
    pub fn push(&mut self, src: &[i16]) {
        for &s in src {
            if self.samples.len() >= self.capacity {
                self.samples.pop_front();
            }
            self.samples.push_back(s);
        }
    }

    pub fn pop_n(&mut self, n: usize) -> Vec<i16> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            match self.samples.pop_front() {
                Some(s) => out.push(s),
                None => {
                    out.push(0);
                    self.underrun_count = self.underrun_count.saturating_add(1);
                }
            }
        }
        out
    }
}

/// Mic input sample buffer. Single producer (cpal input thread), single
/// consumer (firmware via SimMic). i16 mono at `sample_rate`.
#[derive(Debug)]
pub struct AudioIn {
    pub samples: VecDeque<i16>,
    pub sample_rate: u32,
    pub capacity: usize,
    pub overrun_count: u64,
    /// `true` once an input stream has actually been opened by the frontend.
    pub active: bool,
}

impl AudioIn {
    pub fn new(sample_rate: u32, capacity: usize) -> Self {
        Self {
            samples: VecDeque::with_capacity(capacity),
            sample_rate,
            capacity,
            overrun_count: 0,
            active: false,
        }
    }

    pub fn push(&mut self, src: &[i16]) {
        for &s in src {
            if self.samples.len() >= self.capacity {
                self.samples.pop_front();
                self.overrun_count = self.overrun_count.saturating_add(1);
            }
            self.samples.push_back(s);
        }
    }

    pub fn available(&self) -> usize {
        self.samples.len()
    }

    pub fn pop_into(&mut self, dst: &mut [i16]) -> usize {
        let mut n = 0;
        for slot in dst.iter_mut() {
            match self.samples.pop_front() {
                Some(s) => {
                    *slot = s;
                    n += 1;
                }
                None => break,
            }
        }
        n
    }
}
