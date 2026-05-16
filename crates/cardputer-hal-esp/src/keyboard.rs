//! 4×14 Cardputer keyboard matrix scan.
//!
//! Hardware shape: a 74HC138 3-to-8 decoder drives 8 physical rows one-at-a-
//! time (the selected output goes LOW, the others HIGH), and 7 column GPIOs
//! read the matrix with internal pull-ups. A pressed key in the active row
//! pulls its column LOW.
//!
//! The cardputer-hal `KEY_MATRIX` is shaped 4 logical rows × 14 logical cols.
//! Mapping to the 8 phys rows × 7 phys cols: each logical row spans **two**
//! phys rows — the first holds cols 0..7, the second holds cols 7..14. I.e.
//! logical (r, c) → phys (2*r + c/7, c % 7).
//!
//! **TBD against the upstream M5Cardputer source:** this mapping is the
//! natural guess given the geometry, but the actual phys-row ordering used
//! by M5's library may interleave differently. If the keys come out shifted
//! or transposed on real hardware, adjust `phys_to_logical` below.

use core::cell::RefCell;

use cardputer_hal::{
    matrix::{self, phys_to_logical, Cell, MATRIX_COLS, MATRIX_ROWS, PHYS_COLS, PHYS_ROWS},
    KeyEvent, KeyEvents, Keyboard,
};
use critical_section::Mutex;
use esp_hal::gpio::{GpioPin, Input, Level, Output, Pull};

use crate::pin_map;

const NUM_KEYS: usize = PHYS_ROWS * PHYS_COLS; // 56

struct KbState {
    a0: Output<'static>,
    a1: Output<'static>,
    a2: Output<'static>,
    cols: [Input<'static>; PHYS_COLS],
    current: [bool; NUM_KEYS],
    previous: [bool; NUM_KEYS],
}

static KB: Mutex<RefCell<Option<KbState>>> = Mutex::new(RefCell::new(None));

pub fn init(
    a0: GpioPin<{ pin_map::KB_ROW_A0 }>,
    a1: GpioPin<{ pin_map::KB_ROW_A1 }>,
    a2: GpioPin<{ pin_map::KB_ROW_A2 }>,
    c0: GpioPin<{ pin_map::KB_COL_PINS[0] }>,
    c1: GpioPin<{ pin_map::KB_COL_PINS[1] }>,
    c2: GpioPin<{ pin_map::KB_COL_PINS[2] }>,
    c3: GpioPin<{ pin_map::KB_COL_PINS[3] }>,
    c4: GpioPin<{ pin_map::KB_COL_PINS[4] }>,
    c5: GpioPin<{ pin_map::KB_COL_PINS[5] }>,
    c6: GpioPin<{ pin_map::KB_COL_PINS[6] }>,
) {
    let state = KbState {
        a0: Output::new(a0, Level::Low),
        a1: Output::new(a1, Level::Low),
        a2: Output::new(a2, Level::Low),
        cols: [
            Input::new(c0, Pull::Up),
            Input::new(c1, Pull::Up),
            Input::new(c2, Pull::Up),
            Input::new(c3, Pull::Up),
            Input::new(c4, Pull::Up),
            Input::new(c5, Pull::Up),
            Input::new(c6, Pull::Up),
        ],
        current: [false; NUM_KEYS],
        previous: [false; NUM_KEYS],
    };
    critical_section::with(|cs| KB.borrow(cs).replace(Some(state)));
}

pub struct EspKeyboard;

impl Keyboard for EspKeyboard {
    fn poll(&self) -> KeyEvents {
        let mut events = KeyEvents::default();

        critical_section::with(|cs| {
            let Some(kb) = KB
                .borrow(cs)
                .borrow_mut()
                .as_mut()
                .map(|s| s as *mut KbState)
            else {
                return;
            };
            // SAFETY: we hold the RefMut for the duration of this block; the
            // raw pointer is just to dodge re-borrowing of `kb` across the
            // delay() call below (which doesn't actually need the borrow).
            let kb = unsafe { &mut *kb };

            kb.previous = kb.current;

            for phys_row in 0..PHYS_ROWS {
                kb.a0.set_level(if phys_row & 1 != 0 {
                    Level::High
                } else {
                    Level::Low
                });
                kb.a1.set_level(if phys_row & 2 != 0 {
                    Level::High
                } else {
                    Level::Low
                });
                kb.a2.set_level(if phys_row & 4 != 0 {
                    Level::High
                } else {
                    Level::Low
                });
                // M5's reference impl uses Arduino digitalRead with no
                // explicit settle delay; in practice the function-call
                // overhead is the delay. Our esp-hal direct GPIO read is
                // faster, so we add a small settle pulse here.
                esp_hal::delay::Delay::new().delay_micros(10);
                for phys_col in 0..PHYS_COLS {
                    kb.current[phys_row * PHYS_COLS + phys_col] = kb.cols[phys_col].is_low();
                }
            }

            // Optional diagnostic — prints over esp-println whenever ANY
            // physical key transitions. Compile with `--features kb-debug`
            // to enable. Shape:
            //   [kb] phys=(r,c) -> logical=(R,C) cell=Char { lower: 'q', upper: 'Q' }
            #[cfg(feature = "kb-debug")]
            for phys_row in 0..PHYS_ROWS {
                for phys_col in 0..PHYS_COLS {
                    let idx = phys_row * PHYS_COLS + phys_col;
                    if kb.current[idx] != kb.previous[idx] {
                        let pos = phys_to_logical(phys_row, phys_col);
                        let edge = if kb.current[idx] { "DOWN" } else { "UP  " };
                        let cell = if (pos.row as usize) < MATRIX_ROWS
                            && (pos.col as usize) < MATRIX_COLS
                        {
                            Some(matrix::cell_at(pos))
                        } else {
                            None
                        };
                        esp_println::println!(
                            "[kb] {edge} phys=({phys_row},{phys_col}) -> logical=({},{}) cell={:?}",
                            pos.row,
                            pos.col,
                            cell
                        );
                    }
                }
            }

            // First pass: gather modifier state from currently-held keys.
            let mut shift = false;
            let mut fn_ = false;
            let mut ctrl = false;
            let mut opt = false;
            let mut alt = false;
            for phys_row in 0..PHYS_ROWS {
                for phys_col in 0..PHYS_COLS {
                    if !kb.current[phys_row * PHYS_COLS + phys_col] {
                        continue;
                    }
                    let pos = phys_to_logical(phys_row, phys_col);
                    if (pos.row as usize) >= MATRIX_ROWS || (pos.col as usize) >= MATRIX_COLS {
                        continue;
                    }
                    match matrix::cell_at(pos) {
                        Cell::Shift => shift = true,
                        Cell::Fn => fn_ = true,
                        Cell::Ctrl => ctrl = true,
                        Cell::Opt => opt = true,
                        Cell::Alt => alt = true,
                        _ => {}
                    }
                }
            }
            events.shift = shift;
            events.fn_ = fn_;
            events.ctrl = ctrl;
            events.opt = opt;
            events.alt = alt;

            // Second pass: emit edge events for newly-pressed non-modifier keys.
            for phys_row in 0..PHYS_ROWS {
                for phys_col in 0..PHYS_COLS {
                    let idx = phys_row * PHYS_COLS + phys_col;
                    if !(kb.current[idx] && !kb.previous[idx]) {
                        continue;
                    }
                    let pos = phys_to_logical(phys_row, phys_col);
                    if (pos.row as usize) >= MATRIX_ROWS || (pos.col as usize) >= MATRIX_COLS {
                        continue;
                    }
                    let cell = matrix::cell_at(pos);
                    let ev = match cell {
                        Cell::Char { lower, upper } => {
                            KeyEvent::Char(if shift { upper } else { lower })
                        }
                        Cell::Tab => KeyEvent::Tab,
                        Cell::Enter => KeyEvent::Enter,
                        Cell::Backspace => KeyEvent::Backspace,
                        Cell::Space => KeyEvent::Space,
                        Cell::Fn | Cell::Shift | Cell::Ctrl | Cell::Opt | Cell::Alt => continue,
                    };
                    events.absorb(ev);
                }
            }
        });

        events
    }
}
