//! WS2812 RGB LED on GPIO21, driven by the ESP32-S3 RMT peripheral.
//!
//! WS2812 is a single-wire 800 kHz protocol — 24 bits per pixel (GRB, MSB
//! first), each bit a precisely-timed HIGH/LOW pair. RMT generates these in
//! hardware so we don't need cycle-accurate CPU code.
//!
//! At the 80 MHz default RMT clock (1 tick = 12.5 ns):
//! - `0` bit: ~0.40 µs HIGH (32 ticks) + ~0.85 µs LOW (68 ticks)
//! - `1` bit: ~0.80 µs HIGH (64 ticks) + ~0.45 µs LOW (36 ticks)
//! - Frame reset: the trailing zero-length pulse + idle-low pin handles
//!   the >50 µs reset the chip needs before the next frame.

use core::cell::RefCell;

use cardputer_hal::Led;
use critical_section::Mutex;
use esp_hal::{
    gpio::GpioPin,
    peripherals::RMT,
    rmt::{Channel, PulseCode, Rmt, TxChannel, TxChannelConfig, TxChannelCreator},
    time::RateExtU32,
    Blocking,
};

// WS2812 bit timings in RMT ticks @ 80 MHz.
const T0_HIGH: u16 = 32;
const T0_LOW: u16 = 68;
const T1_HIGH: u16 = 64;
const T1_LOW: u16 = 36;
// 24 data bits + 1 zero-length terminator (signals end of frame to RMT).
const FRAME_LEN: usize = 25;

type LedChannel = Channel<Blocking, 0>;

struct LedState {
    /// `Option` because `Channel::transmit` consumes the channel; the
    /// transaction's `wait()` returns it. We `take()` for transmit and
    /// put it back after.
    channel: Option<LedChannel>,
    last: (u8, u8, u8),
}

static LED: Mutex<RefCell<Option<LedState>>> = Mutex::new(RefCell::new(None));

/// Initialize the RMT channel + GPIO for the onboard WS2812.
pub fn init(rmt: RMT, pin: GpioPin<{ crate::pin_map::LED }>) {
    let rmt = Rmt::new(rmt, 80u32.MHz()).expect("rmt clk");
    let config = TxChannelConfig {
        clk_divider: 1,
        idle_output: true,
        idle_output_level: false, // false = LOW, what WS2812 wants at idle
        carrier_modulation: false,
        ..TxChannelConfig::default()
    };
    let channel = rmt
        .channel0
        .configure(pin, config)
        .expect("rmt channel0 configure");

    critical_section::with(|cs| {
        LED.borrow(cs).replace(Some(LedState {
            channel: Some(channel),
            last: (0, 0, 0),
        }));
    });
}

/// Build a single pulse code (one bit's HIGH + LOW segment).
fn bit_pulse(bit: bool) -> u32 {
    if bit {
        <u32 as PulseCode>::new(true, T1_HIGH, false, T1_LOW)
    } else {
        <u32 as PulseCode>::new(true, T0_HIGH, false, T0_LOW)
    }
}

/// Pack `(r, g, b)` into the 24-bit GRB stream WS2812 wants, MSB first,
/// followed by a zero-length terminator.
fn encode(r: u8, g: u8, b: u8) -> [u32; FRAME_LEN] {
    let mut frame = [<u32 as PulseCode>::empty(); FRAME_LEN];
    let stream = ((g as u32) << 16) | ((r as u32) << 8) | (b as u32);
    for i in 0..24 {
        frame[i] = bit_pulse((stream >> (23 - i)) & 1 != 0);
    }
    // frame[24] is left as the empty/zero terminator.
    frame
}

pub struct EspLed;

impl Led for EspLed {
    fn set_rgb(&self, r: u8, g: u8, b: u8) {
        let frame = encode(r, g, b);
        critical_section::with(|cs| {
            let mut slot = LED.borrow(cs).borrow_mut();
            let Some(state) = slot.as_mut() else { return };
            state.last = (r, g, b);
            // Take the channel out, transmit (consumes), wait (returns it),
            // put it back. ~31 µs blocking total for 25 pulses.
            if let Some(channel) = state.channel.take() {
                match channel.transmit(&frame) {
                    Ok(txn) => match txn.wait() {
                        Ok(ch) => state.channel = Some(ch),
                        Err((_, ch)) => state.channel = Some(ch),
                    },
                    Err(_) => {
                        // Channel was lost on error; LED stays dark until reboot.
                        // This shouldn't happen in normal operation.
                    }
                }
            }
        });
    }

    fn off(&self) {
        self.set_rgb(0, 0, 0);
    }

    fn get(&self) -> (u8, u8, u8) {
        critical_section::with(|cs| {
            LED.borrow(cs)
                .borrow()
                .as_ref()
                .map(|s| s.last)
                .unwrap_or((0, 0, 0))
        })
    }
}
