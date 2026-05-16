//! Virtual Cardputer board state.
//!
//! Holds the framebuffer, keyboard FIFO, peripheral state, and virtual clock
//! that the HAL implementation reads from and the frontend renders.

pub mod peripherals;

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Instant;

use cardputer_hal::{
    Board, Color, KeyEvent, KeyEvents, OverflowPolicy, DISPLAY_HEIGHT, DISPLAY_WIDTH,
};
use embedded_graphics::{
    pixelcolor::{raw::RawU16, Rgb565},
    prelude::*,
    Pixel,
};

pub use peripherals::{
    AudioCodecState, AudioIn, AudioOut, ButtonState, HeadphoneJackState, ImuState, IrLog, LedState,
    ModifierState, SdMount, WifiState,
};

pub const FB_PIXELS: usize = (DISPLAY_WIDTH * DISPLAY_HEIGHT) as usize;

pub struct Framebuffer {
    pixels: Vec<u16>,
}

impl Framebuffer {
    pub fn new() -> Self {
        Self {
            pixels: vec![0; FB_PIXELS],
        }
    }

    pub fn fill(&mut self, color: Color) {
        let rgb = color.to_rgb565();
        for p in self.pixels.iter_mut() {
            *p = rgb;
        }
    }

    pub fn set_pixel(&mut self, x: i32, y: i32, color: u16) {
        if x < 0 || y < 0 || x >= DISPLAY_WIDTH as i32 || y >= DISPLAY_HEIGHT as i32 {
            return;
        }
        let idx = (y as usize) * (DISPLAY_WIDTH as usize) + (x as usize);
        self.pixels[idx] = color;
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: u32, h: u32, color: Color) {
        let rgb = color.to_rgb565();
        let x0 = x.max(0) as u32;
        let y0 = y.max(0) as u32;
        let x1 = ((x + w as i32).max(0) as u32).min(DISPLAY_WIDTH);
        let y1 = ((y + h as i32).max(0) as u32).min(DISPLAY_HEIGHT);
        for py in y0..y1 {
            let row = (py * DISPLAY_WIDTH) as usize;
            for px in x0..x1 {
                self.pixels[row + px as usize] = rgb;
            }
        }
    }

    /// Convert the RGB565 framebuffer to packed RGBA8888 (4 bytes per pixel,
    /// alpha=0xFF), suitable for HTML5 Canvas `ImageData`.
    pub fn copy_to_rgba8(&self, dst: &mut [u8]) {
        debug_assert_eq!(dst.len(), FB_PIXELS * 4);
        for (i, &p) in self.pixels.iter().enumerate() {
            let r5 = (p >> 11) & 0x1F;
            let g6 = (p >> 5) & 0x3F;
            let b5 = p & 0x1F;
            dst[i * 4] = ((r5 << 3) | (r5 >> 2)) as u8;
            dst[i * 4 + 1] = ((g6 << 2) | (g6 >> 4)) as u8;
            dst[i * 4 + 2] = ((b5 << 3) | (b5 >> 2)) as u8;
            dst[i * 4 + 3] = 0xFF;
        }
    }

    /// Convert the RGB565 framebuffer to packed RGB888 (3 bytes per pixel),
    /// suitable for PNG encoding.
    pub fn copy_to_rgb8(&self, dst: &mut [u8]) {
        debug_assert_eq!(dst.len(), FB_PIXELS * 3);
        for (i, &p) in self.pixels.iter().enumerate() {
            let r5 = (p >> 11) & 0x1F;
            let g6 = (p >> 5) & 0x3F;
            let b5 = p & 0x1F;
            dst[i * 3] = ((r5 << 3) | (r5 >> 2)) as u8;
            dst[i * 3 + 1] = ((g6 << 2) | (g6 >> 4)) as u8;
            dst[i * 3 + 2] = ((b5 << 3) | (b5 >> 2)) as u8;
        }
    }

    /// Convert the RGB565 framebuffer into minifb's 0RGB u32 format.
    pub fn copy_to_argb(&self, dst: &mut [u32]) {
        debug_assert_eq!(dst.len(), FB_PIXELS);
        for (i, &p) in self.pixels.iter().enumerate() {
            let r5 = (p >> 11) & 0x1F;
            let g6 = (p >> 5) & 0x3F;
            let b5 = p & 0x1F;
            let r = ((r5 << 3) | (r5 >> 2)) as u32;
            let g = ((g6 << 2) | (g6 >> 4)) as u32;
            let b = ((b5 << 3) | (b5 >> 2)) as u32;
            dst[i] = (r << 16) | (g << 8) | b;
        }
    }
}

impl Default for Framebuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl OriginDimensions for Framebuffer {
    fn size(&self) -> Size {
        Size::new(DISPLAY_WIDTH, DISPLAY_HEIGHT)
    }
}

impl DrawTarget for Framebuffer {
    type Color = Rgb565;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, color) in pixels {
            let raw: RawU16 = color.into();
            self.set_pixel(point.x, point.y, raw.into_inner());
        }
        Ok(())
    }
}

pub struct BoardState {
    pub board: Board,
    pub framebuffer: Framebuffer,
    pub key_queue: VecDeque<KeyEvent>,
    pub overflow_policy: OverflowPolicy,
    pub overflow_count: u32,
    pub modifiers: ModifierState,
    pub imu: ImuState,
    pub audio_codec: AudioCodecState,
    pub headphone_jack: HeadphoneJackState,
    pub led: LedState,
    pub g0_button: ButtonState,
    pub ir_log: IrLog,
    pub sd_mount: Option<SdMount>,
    pub wifi: WifiState,
    pub start: Instant,
    pub exit_requested: bool,
}

impl BoardState {
    pub fn new(board: Board) -> Self {
        Self {
            board,
            framebuffer: Framebuffer::new(),
            key_queue: VecDeque::new(),
            overflow_policy: OverflowPolicy::DropNewest,
            overflow_count: 0,
            modifiers: ModifierState::default(),
            imu: ImuState::default(),
            audio_codec: AudioCodecState::default(),
            headphone_jack: HeadphoneJackState::default(),
            led: LedState::default(),
            g0_button: ButtonState::default(),
            ir_log: IrLog::new(64),
            sd_mount: None,
            wifi: WifiState::default(),
            start: Instant::now(),
            exit_requested: false,
        }
    }

    pub fn with_overflow_policy(mut self, policy: OverflowPolicy) -> Self {
        self.overflow_policy = policy;
        self
    }

    pub fn with_sd_mount(mut self, mount: Option<SdMount>) -> Self {
        self.sd_mount = mount;
        self
    }

    pub fn millis(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    pub fn push_key_events<I: IntoIterator<Item = KeyEvent>>(&mut self, events: I) {
        match self.board.fifo_capacity() {
            None => {
                self.key_queue.extend(events);
            }
            Some(cap) => {
                for ev in events {
                    if self.key_queue.len() >= cap {
                        match self.overflow_policy {
                            OverflowPolicy::DropOldest => {
                                self.key_queue.pop_front();
                                self.key_queue.push_back(ev);
                            }
                            OverflowPolicy::DropNewest => {
                                // event dropped on the floor
                            }
                        }
                        self.overflow_count = self.overflow_count.saturating_add(1);
                        eprintln!(
                            "[cardsim] TCA8418 FIFO overflow #{} ({:?})",
                            self.overflow_count, self.overflow_policy
                        );
                    } else {
                        self.key_queue.push_back(ev);
                    }
                }
            }
        }
    }

    pub fn drain_key_events(&mut self) -> KeyEvents {
        let mut out = KeyEvents::default();
        while let Some(ev) = self.key_queue.pop_front() {
            out.absorb(ev);
        }
        out.shift = self.modifiers.shift;
        out.fn_ = self.modifiers.fn_;
        out.ctrl = self.modifiers.ctrl;
        out.opt = self.modifiers.opt;
        out.alt = self.modifiers.alt;
        out
    }

    /// Set the G0 button's down state, recording the edge if it changed.
    pub fn set_g0(&mut self, down: bool) {
        let prev = self.g0_button.down;
        self.g0_button.down = down;
        if down && !prev {
            self.g0_button.edge_pressed = true;
        } else if !down && prev {
            self.g0_button.edge_released = true;
        }
    }
}

/// Wrapper around `AudioOut` for sharing the speaker buffer between the
/// firmware (producer via SimSpeaker) and the cpal output thread (consumer).
pub type SharedAudioOut = std::sync::Arc<Mutex<AudioOut>>;

/// Wrapper around `AudioIn` for sharing the mic buffer between the cpal input
/// thread (producer) and the firmware (consumer via SimMic).
pub type SharedAudioIn = std::sync::Arc<Mutex<AudioIn>>;

pub type SharedBoard = std::sync::Arc<Mutex<BoardState>>;
