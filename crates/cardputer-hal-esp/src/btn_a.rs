//! G0 side button — single GPIO with internal pull-up. Pressed = pulls low.
//!
//! Edge detection is sampled lazily inside the trait methods: each call reads
//! the GPIO, compares to the previously-seen state, and updates `edge_pressed`
//! / `edge_released` flags. If you only call `was_pressed`/`was_released` and
//! never `is_pressed`, edges between calls can be missed — typical firmware
//! polls in a tight loop where this is fine.

use core::cell::RefCell;

use cardputer_hal::BtnA;
use critical_section::Mutex;
use esp_hal::gpio::{GpioPin, Input, Pull};

struct ButtonState {
    pin: Input<'static>,
    last_down: bool,
    edge_pressed: bool,
    edge_released: bool,
}

static BTN: Mutex<RefCell<Option<ButtonState>>> = Mutex::new(RefCell::new(None));

pub fn init(pin: GpioPin<{ crate::pin_map::BTN_A }>) {
    let pin = Input::new(pin, Pull::Up);
    critical_section::with(|cs| {
        BTN.borrow(cs).replace(Some(ButtonState {
            pin,
            last_down: false,
            edge_pressed: false,
            edge_released: false,
        }));
    });
}

/// Sample the GPIO, update last-down + edge flags. Returns current state.
fn sample() -> bool {
    let mut down = false;
    critical_section::with(|cs| {
        if let Some(s) = BTN.borrow(cs).borrow_mut().as_mut() {
            let cur = s.pin.is_low();
            if cur && !s.last_down {
                s.edge_pressed = true;
            }
            if !cur && s.last_down {
                s.edge_released = true;
            }
            s.last_down = cur;
            down = cur;
        }
    });
    down
}

pub struct EspBtnA;

impl BtnA for EspBtnA {
    fn is_pressed(&self) -> bool {
        sample()
    }
    fn was_pressed(&self) -> bool {
        sample();
        critical_section::with(|cs| {
            BTN.borrow(cs)
                .borrow_mut()
                .as_mut()
                .map(|s| {
                    let v = s.edge_pressed;
                    s.edge_pressed = false;
                    v
                })
                .unwrap_or(false)
        })
    }
    fn was_released(&self) -> bool {
        sample();
        critical_section::with(|cs| {
            BTN.borrow(cs)
                .borrow_mut()
                .as_mut()
                .map(|s| {
                    let v = s.edge_released;
                    s.edge_released = false;
                    v
                })
                .unwrap_or(false)
        })
    }
}
