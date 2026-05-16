//! WS2812 RGB LED on GPIO21.
//!
//! **State-tracking only for v1.** `set_rgb` stores the value (so `get` round-
//! trips) and logs over `esp-println`; it does NOT yet drive the LED.
//!
//! The natural driver path is `esp-hal-smartled` over RMT, but that crate's
//! 0.15 release expects esp-hal 1.x APIs and we're pinned to esp-hal 0.23 for
//! the rest of the backend. Two ways forward when this becomes a priority:
//! - Wait for `esp-hal-smartled` to ship a 0.23-compatible release, OR
//! - Bit-bang the WS2812 timing protocol over the RMT peripheral directly
//!   (~50 lines, no external crate). The pin is already wired up to RMT.

use core::cell::RefCell;

use cardputer_hal::Led;
use critical_section::Mutex;
use esp_hal::{gpio::GpioPin, peripherals::RMT};

static LAST: Mutex<RefCell<(u8, u8, u8)>> = Mutex::new(RefCell::new((0, 0, 0)));

#[allow(unused_variables)]
pub fn init(rmt: RMT, pin: GpioPin<{ crate::pin_map::LED }>) {
    // RMT + GPIO are consumed here so they can't be repurposed; the real
    // driver wiring goes in this function when esp-hal-smartled catches up.
    let _ = (rmt, pin);
}

pub struct EspLed;

impl Led for EspLed {
    fn set_rgb(&self, r: u8, g: u8, b: u8) {
        critical_section::with(|cs| {
            *LAST.borrow(cs).borrow_mut() = (r, g, b);
        });
        esp_println::println!("[led] rgb({},{},{})", r, g, b);
    }

    fn off(&self) {
        self.set_rgb(0, 0, 0);
    }

    fn get(&self) -> (u8, u8, u8) {
        critical_section::with(|cs| *LAST.borrow(cs).borrow())
    }
}
