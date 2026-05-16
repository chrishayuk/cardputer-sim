//! User-facing types for Cardputer firmware.
//!
//! Firmware writes against the [`Platform`] struct and the per-peripheral
//! traits in [`traits`]. Concrete backends (the simulator in
//! `cardputer-hal-sim`, real hardware in `cardputer-hal-esp`) plug into
//! `Platform` by boxing handles that implement those traits — so the same
//! firmware function compiles for both targets unchanged.
//!
//! `no_std + alloc`. Sim and host tooling enable the `std` feature for the
//! `std::io::Error` ergonomics on `SdError`.

#![no_std]

extern crate alloc;

#[cfg(feature = "std")]
extern crate std;

pub mod matrix;
pub mod traits;

use alloc::boxed::Box;
use alloc::vec::Vec;

pub use matrix::{cell_at, Cell, MatrixPos, KEY_MATRIX, MATRIX_COLS, MATRIX_ROWS};
pub use traits::{
    AudioCodec, BtnA, Display, Imu, Ir, Jack, Keyboard, Led, Mic, Sd, SdError, Speaker, Time, Wifi,
};

pub const DISPLAY_WIDTH: u32 = 240;
pub const DISPLAY_HEIGHT: u32 = 135;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Board {
    /// Original M5Cardputer — direct GPIO matrix scan, no hardware FIFO.
    Original,
    /// Cardputer-Adv — TCA8418 keyboard controller over I²C, 10-event FIFO.
    Adv,
}

impl Board {
    /// Hardware FIFO depth. `None` means the device polls the matrix directly
    /// and has no event-loss model beyond polling rate.
    pub const fn fifo_capacity(self) -> Option<usize> {
        match self {
            Board::Original => None,
            Board::Adv => Some(10),
        }
    }

    pub const fn short_name(self) -> &'static str {
        match self {
            Board::Original => "cardputer",
            Board::Adv => "cardputer-adv",
        }
    }

    pub const fn has_imu(self) -> bool {
        matches!(self, Board::Adv)
    }

    pub const fn has_audio_codec(self) -> bool {
        matches!(self, Board::Adv)
    }

    pub const fn has_headphone_jack(self) -> bool {
        matches!(self, Board::Adv)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum OverflowPolicy {
    DropOldest,
    DropNewest,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const WHITE: Color = Color::rgb(255, 255, 255);
    pub const RED: Color = Color::rgb(255, 0, 0);
    pub const GREEN: Color = Color::rgb(0, 255, 0);
    pub const BLUE: Color = Color::rgb(0, 0, 255);
    pub const YELLOW: Color = Color::rgb(255, 255, 0);
    pub const CYAN: Color = Color::rgb(0, 255, 255);
    pub const MAGENTA: Color = Color::rgb(255, 0, 255);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn to_rgb565(self) -> u16 {
        let r = (self.r as u16 >> 3) & 0x1F;
        let g = (self.g as u16 >> 2) & 0x3F;
        let b = (self.b as u16 >> 3) & 0x1F;
        (r << 11) | (g << 5) | b
    }
}

/// One discrete key transition. Modifier keys (Shift/Ctrl/Opt/Alt/Fn) are
/// sampled by the runtime rather than queued — they appear on [`KeyEvents`]
/// as the modifier flags held at poll time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyEvent {
    Char(char),
    Tab,
    Enter,
    Backspace,
    Space,
    // Sim-only off-matrix host keys; the real Cardputer has no escape or arrow keys.
    Escape,
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Debug, Default)]
pub struct KeyEvents {
    pub chars: Vec<char>,
    pub enter: bool,
    pub backspace: bool,
    pub tab: bool,
    pub space: bool,
    pub escape: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub fn_: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub opt: bool,
    pub alt: bool,
}

impl KeyEvents {
    pub fn any_event(&self) -> bool {
        !self.chars.is_empty()
            || self.enter
            || self.backspace
            || self.tab
            || self.space
            || self.escape
            || self.up
            || self.down
            || self.left
            || self.right
    }

    pub fn absorb(&mut self, ev: KeyEvent) {
        match ev {
            KeyEvent::Char(c) => self.chars.push(c),
            KeyEvent::Enter => self.enter = true,
            KeyEvent::Backspace => self.backspace = true,
            KeyEvent::Tab => self.tab = true,
            KeyEvent::Space => {
                self.space = true;
                self.chars.push(' ');
            }
            KeyEvent::Escape => self.escape = true,
            KeyEvent::Up => self.up = true,
            KeyEvent::Down => self.down = true,
            KeyEvent::Left => self.left = true,
            KeyEvent::Right => self.right = true,
        }
    }
}

/// The handle bundle passed to firmware. Field access (`p.display.fill(...)`)
/// reads through `Box<dyn Trait>` via `Deref`, so user code never names the
/// concrete backend type.
pub struct Platform {
    pub board: Board,
    pub display: Box<dyn Display>,
    pub keyboard: Box<dyn Keyboard>,
    pub time: Box<dyn Time>,
    pub led: Box<dyn Led>,
    pub btn_a: Box<dyn BtnA>,
    pub sd: Box<dyn Sd>,
    pub ir: Box<dyn Ir>,
    pub speaker: Box<dyn Speaker>,
    pub mic: Box<dyn Mic>,
    pub wifi: Box<dyn Wifi>,
    pub imu: Option<Box<dyn Imu>>,
    pub audio_codec: Option<Box<dyn AudioCodec>>,
    pub jack: Option<Box<dyn Jack>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;

    #[test]
    fn color_rgb_constructor_stores_channels() {
        let c = Color::rgb(10, 20, 30);
        assert_eq!((c.r, c.g, c.b), (10, 20, 30));
    }

    #[test]
    fn color_to_rgb565_packs_correctly() {
        // RGB 8/8/8 → 5/6/5 truncation.
        assert_eq!(Color::BLACK.to_rgb565(), 0x0000);
        assert_eq!(Color::WHITE.to_rgb565(), 0xFFFF);
        // Pure red: top 5 bits = 31, rest zero → 0xF800
        assert_eq!(Color::RED.to_rgb565(), 0xF800);
        // Pure green: middle 6 bits = 63 → 0x07E0
        assert_eq!(Color::GREEN.to_rgb565(), 0x07E0);
        // Pure blue: bottom 5 bits = 31 → 0x001F
        assert_eq!(Color::BLUE.to_rgb565(), 0x001F);
    }

    #[test]
    fn board_capabilities_match_hardware() {
        assert_eq!(Board::Original.fifo_capacity(), None);
        assert_eq!(Board::Adv.fifo_capacity(), Some(10));
        assert_eq!(Board::Original.short_name(), "cardputer");
        assert_eq!(Board::Adv.short_name(), "cardputer-adv");

        assert!(!Board::Original.has_imu());
        assert!(Board::Adv.has_imu());
        assert!(!Board::Original.has_audio_codec());
        assert!(Board::Adv.has_audio_codec());
        assert!(!Board::Original.has_headphone_jack());
        assert!(Board::Adv.has_headphone_jack());
    }

    #[test]
    fn key_events_default_has_no_events() {
        let ev = KeyEvents::default();
        assert!(!ev.any_event());
        assert!(ev.chars.is_empty());
    }

    #[test]
    fn key_events_absorb_routes_each_variant() {
        let mut ev = KeyEvents::default();
        ev.absorb(KeyEvent::Char('a'));
        ev.absorb(KeyEvent::Enter);
        ev.absorb(KeyEvent::Backspace);
        ev.absorb(KeyEvent::Tab);
        ev.absorb(KeyEvent::Space);
        ev.absorb(KeyEvent::Escape);
        ev.absorb(KeyEvent::Up);
        ev.absorb(KeyEvent::Down);
        ev.absorb(KeyEvent::Left);
        ev.absorb(KeyEvent::Right);

        assert_eq!(ev.chars, alloc::vec!['a', ' ']); // Space pushes a char too
        assert!(ev.enter);
        assert!(ev.backspace);
        assert!(ev.tab);
        assert!(ev.space);
        assert!(ev.escape);
        assert!(ev.up && ev.down && ev.left && ev.right);
        assert!(ev.any_event());
    }

    #[test]
    fn key_events_any_event_ignores_modifier_state() {
        let ev = KeyEvents {
            shift: true,
            ctrl: true,
            fn_: true,
            ..Default::default()
        };
        // Modifier flags alone aren't "events" — only key transitions count.
        assert!(!ev.any_event());
    }

    #[test]
    fn sd_error_display_messages() {
        assert_eq!(SdError::Unmounted.to_string(), "SD card not mounted");
        assert_eq!(SdError::InvalidPath.to_string(), "invalid SD path");
        assert_eq!(SdError::Io("disk full".into()).to_string(), "disk full");
    }
}
