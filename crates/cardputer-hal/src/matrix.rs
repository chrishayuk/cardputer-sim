//! 4×14 Cardputer key matrix.
//!
//! Mirrored from the upstream M5Cardputer Arduino library's
//! `_key_value_map[4][14]` table (MIT-licensed, © 2025 M5Stack Technology).
//! Each cell is either a printable character (with shift variant) or a
//! special function (modifier, tab, enter, etc).

pub const MATRIX_ROWS: usize = 4;
pub const MATRIX_COLS: usize = 14;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MatrixPos {
    pub row: u8,
    pub col: u8,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    Char { lower: char, upper: char },
    Tab,
    Enter,
    Backspace,
    Space,
    Fn,
    Shift,
    Ctrl,
    Opt,
    Alt,
}

impl Cell {
    pub const fn ch(lower: char, upper: char) -> Self {
        Cell::Char { lower, upper }
    }

    pub const fn is_modifier(self) -> bool {
        matches!(
            self,
            Cell::Fn | Cell::Shift | Cell::Ctrl | Cell::Opt | Cell::Alt
        )
    }

    pub const fn char_for(self, shift: bool) -> Option<char> {
        match self {
            Cell::Char { lower, upper } => Some(if shift { upper } else { lower }),
            Cell::Space => Some(' '),
            _ => None,
        }
    }
}

pub const KEY_MATRIX: [[Cell; MATRIX_COLS]; MATRIX_ROWS] = [
    // Row 0 — top number row: ` 1 2 3 4 5 6 7 8 9 0 - = BKSP
    [
        Cell::ch('`', '~'),
        Cell::ch('1', '!'),
        Cell::ch('2', '@'),
        Cell::ch('3', '#'),
        Cell::ch('4', '$'),
        Cell::ch('5', '%'),
        Cell::ch('6', '^'),
        Cell::ch('7', '&'),
        Cell::ch('8', '*'),
        Cell::ch('9', '('),
        Cell::ch('0', ')'),
        Cell::ch('-', '_'),
        Cell::ch('=', '+'),
        Cell::Backspace,
    ],
    // Row 1 — QWERTY: TAB q w e r t y u i o p [ ] \
    [
        Cell::Tab,
        Cell::ch('q', 'Q'),
        Cell::ch('w', 'W'),
        Cell::ch('e', 'E'),
        Cell::ch('r', 'R'),
        Cell::ch('t', 'T'),
        Cell::ch('y', 'Y'),
        Cell::ch('u', 'U'),
        Cell::ch('i', 'I'),
        Cell::ch('o', 'O'),
        Cell::ch('p', 'P'),
        Cell::ch('[', '{'),
        Cell::ch(']', '}'),
        Cell::ch('\\', '|'),
    ],
    // Row 2 — home row: FN SHIFT a s d f g h j k l ; ' ENTER
    [
        Cell::Fn,
        Cell::Shift,
        Cell::ch('a', 'A'),
        Cell::ch('s', 'S'),
        Cell::ch('d', 'D'),
        Cell::ch('f', 'F'),
        Cell::ch('g', 'G'),
        Cell::ch('h', 'H'),
        Cell::ch('j', 'J'),
        Cell::ch('k', 'K'),
        Cell::ch('l', 'L'),
        Cell::ch(';', ':'),
        Cell::ch('\'', '"'),
        Cell::Enter,
    ],
    // Row 3 — bottom: CTRL OPT ALT z x c v b n m , . / SPACE
    [
        Cell::Ctrl,
        Cell::Opt,
        Cell::Alt,
        Cell::ch('z', 'Z'),
        Cell::ch('x', 'X'),
        Cell::ch('c', 'C'),
        Cell::ch('v', 'V'),
        Cell::ch('b', 'B'),
        Cell::ch('n', 'N'),
        Cell::ch('m', 'M'),
        Cell::ch(',', '<'),
        Cell::ch('.', '>'),
        Cell::ch('/', '?'),
        Cell::Space,
    ],
];

pub fn cell_at(pos: MatrixPos) -> Cell {
    KEY_MATRIX[pos.row as usize][pos.col as usize]
}

/// Number of physical rows on the original Cardputer's 74HC138-decoded scan.
pub const PHYS_ROWS: usize = 8;

/// Number of physical column GPIOs the original Cardputer reads.
pub const PHYS_COLS: usize = 7;

/// Map a `(phys_row, phys_col)` scan position to the logical
/// [`KEY_MATRIX`] coordinate.
///
/// Transcribed from the upstream M5Cardputer Arduino library
/// (`IOMatrixKeyboardReader::update` in `IOMatrix.cpp`). The original
/// Cardputer wires 8 physical rows (selected via 3 GPIOs feeding a 74HC138
/// decoder) × 7 physical column inputs, 56 keys total. Each phys column
/// covers two logical columns; whether it's the "x_1" (even logical col)
/// or "x_2" (odd logical col) depends on which half of phys rows is active:
/// - phys rows 0..3 cover odd logical cols, with logical row = 3 − phys_row
/// - phys rows 4..7 cover even logical cols, with logical row = 7 − phys_row
///
/// Out-of-range inputs are returned as-is and may produce out-of-range
/// logical coordinates; callers should bounds-check against
/// [`MATRIX_ROWS`] / [`MATRIX_COLS`].
pub const fn phys_to_logical(phys_row: usize, phys_col: usize) -> MatrixPos {
    let (log_row, log_col) = if phys_row > 3 {
        // x_1 half: even logical cols, row counts down from 3.
        (7usize.saturating_sub(phys_row), phys_col * 2)
    } else {
        // x_2 half: odd logical cols, row counts down from 3.
        (3usize.saturating_sub(phys_row), phys_col * 2 + 1)
    };
    MatrixPos {
        row: log_row as u8,
        col: log_col as u8,
    }
}

/// Inverse of [`phys_to_logical`]. Maps a logical `[KEY_MATRIX]` position back
/// to the `(phys_row, phys_col)` it would be scanned at. Useful for snapshot
/// tests + tooling that wants to drive a single matrix cell from the device
/// side.
pub const fn logical_to_phys(pos: MatrixPos) -> (usize, usize) {
    let log_row = pos.row as usize;
    let log_col = pos.col as usize;
    let phys_col = log_col / 2;
    #[allow(clippy::manual_is_multiple_of)] // const fn can't call is_multiple_of yet
    let phys_row = if log_col % 2 == 0 {
        // Even logical col → x_1 half (phys rows 4..7), log_row = 7 - phys_row.
        7 - log_row
    } else {
        // Odd logical col → x_2 half (phys rows 0..3), log_row = 3 - phys_row.
        3 - log_row
    };
    (phys_row, phys_col)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_shape_matches_constants() {
        assert_eq!(KEY_MATRIX.len(), MATRIX_ROWS);
        for row in &KEY_MATRIX {
            assert_eq!(row.len(), MATRIX_COLS);
        }
    }

    #[test]
    fn cell_at_indexes_matrix() {
        assert_eq!(cell_at(MatrixPos { row: 0, col: 0 }), Cell::ch('`', '~'));
        assert_eq!(cell_at(MatrixPos { row: 0, col: 13 }), Cell::Backspace);
        assert_eq!(cell_at(MatrixPos { row: 1, col: 0 }), Cell::Tab);
        assert_eq!(cell_at(MatrixPos { row: 2, col: 0 }), Cell::Fn);
        assert_eq!(cell_at(MatrixPos { row: 2, col: 1 }), Cell::Shift);
        assert_eq!(cell_at(MatrixPos { row: 2, col: 13 }), Cell::Enter);
        assert_eq!(cell_at(MatrixPos { row: 3, col: 0 }), Cell::Ctrl);
        assert_eq!(cell_at(MatrixPos { row: 3, col: 13 }), Cell::Space);
    }

    #[test]
    fn cell_char_for_respects_shift() {
        let q = Cell::ch('q', 'Q');
        assert_eq!(q.char_for(false), Some('q'));
        assert_eq!(q.char_for(true), Some('Q'));

        // Space always yields ' ' regardless of shift.
        assert_eq!(Cell::Space.char_for(false), Some(' '));
        assert_eq!(Cell::Space.char_for(true), Some(' '));

        // Non-printable cells have no char.
        assert_eq!(Cell::Tab.char_for(false), None);
        assert_eq!(Cell::Enter.char_for(true), None);
        assert_eq!(Cell::Backspace.char_for(false), None);
        assert_eq!(Cell::Fn.char_for(false), None);
    }

    #[test]
    fn cell_is_modifier_only_for_modifier_cells() {
        for cell in [Cell::Fn, Cell::Shift, Cell::Ctrl, Cell::Opt, Cell::Alt] {
            assert!(cell.is_modifier(), "{cell:?} should be a modifier");
        }
        for cell in [
            Cell::Tab,
            Cell::Enter,
            Cell::Backspace,
            Cell::Space,
            Cell::ch('a', 'A'),
        ] {
            assert!(!cell.is_modifier(), "{cell:?} should not be a modifier");
        }
    }

    #[test]
    fn phys_to_logical_round_trips_for_all_56_keys() {
        // Every (phys_row, phys_col) in the valid range must map to a
        // unique in-range logical position.
        let mut seen = [[false; MATRIX_COLS]; MATRIX_ROWS];
        for phys_row in 0..PHYS_ROWS {
            for phys_col in 0..PHYS_COLS {
                let pos = phys_to_logical(phys_row, phys_col);
                assert!(
                    (pos.row as usize) < MATRIX_ROWS,
                    "phys ({phys_row},{phys_col}) → logical row {} out of range",
                    pos.row
                );
                assert!(
                    (pos.col as usize) < MATRIX_COLS,
                    "phys ({phys_row},{phys_col}) → logical col {} out of range",
                    pos.col
                );
                let cell = &mut seen[pos.row as usize][pos.col as usize];
                assert!(
                    !*cell,
                    "phys ({phys_row},{phys_col}) collides at logical ({},{})",
                    pos.row, pos.col
                );
                *cell = true;
            }
        }
        for (row, cols) in seen.iter().enumerate() {
            for (col, hit) in cols.iter().enumerate() {
                assert!(*hit, "logical ({row},{col}) never reached");
            }
        }
    }

    #[test]
    fn phys_to_logical_matches_m5_iomatrix_anchors() {
        // Anchors derived from `IOMatrixKeyboardReader::update` in the M5
        // M5Cardputer library:
        //   phys row 0..3 → logical row = 3 − phys_row, x_2 (odd cols)
        //   phys row 4..7 → logical row = 7 − phys_row, x_1 (even cols)
        //   phys col j    → logical col = 2j (x_1) or 2j+1 (x_2)

        // Phys (0, 0) — bottom-most row in the "x_2" half, col j=0 → log_col 1.
        assert_eq!(phys_to_logical(0, 0), MatrixPos { row: 3, col: 1 });
        // Phys (3, 0) — top of the x_2 half, log_row 0, log_col 1.
        assert_eq!(phys_to_logical(3, 0), MatrixPos { row: 0, col: 1 });
        // Phys (0, 6) — last col of x_2 half → log_col 13 (BACKSPACE on row 0,
        // but we're at log_row 3 so this is SPACE).
        assert_eq!(phys_to_logical(0, 6), MatrixPos { row: 3, col: 13 });
        // Phys (4, 0) — bottom of x_1 half, log_row 3, log_col 0 → CTRL.
        assert_eq!(phys_to_logical(4, 0), MatrixPos { row: 3, col: 0 });
        // Phys (7, 0) — top of x_1 half, log_row 0, log_col 0 → '`'/'~'.
        assert_eq!(phys_to_logical(7, 0), MatrixPos { row: 0, col: 0 });
        // Phys (7, 6) — top of x_1 half, last col → log (0, 12) → '='/'+'.
        assert_eq!(phys_to_logical(7, 6), MatrixPos { row: 0, col: 12 });
    }

    #[test]
    fn phys_logical_round_trip_is_an_inverse_for_every_logical_position() {
        // logical_to_phys ∘ phys_to_logical = identity on the valid phys range,
        // and phys_to_logical ∘ logical_to_phys = identity on the valid logical
        // range. Either direction's drift would break keyboard scanning.
        for phys_row in 0..PHYS_ROWS {
            for phys_col in 0..PHYS_COLS {
                let pos = phys_to_logical(phys_row, phys_col);
                let (r, c) = logical_to_phys(pos);
                assert_eq!((r, c), (phys_row, phys_col), "phys → logical → phys drift");
            }
        }
        for log_row in 0..MATRIX_ROWS {
            for log_col in 0..MATRIX_COLS {
                let pos = MatrixPos {
                    row: log_row as u8,
                    col: log_col as u8,
                };
                let (r, c) = logical_to_phys(pos);
                assert_eq!(phys_to_logical(r, c), pos, "logical → phys → logical drift");
            }
        }
    }

    #[test]
    fn modifier_cells_appear_in_expected_positions() {
        // Per the spec, modifiers are at fixed slots in rows 2 and 3.
        assert_eq!(KEY_MATRIX[2][0], Cell::Fn);
        assert_eq!(KEY_MATRIX[2][1], Cell::Shift);
        assert_eq!(KEY_MATRIX[3][0], Cell::Ctrl);
        assert_eq!(KEY_MATRIX[3][1], Cell::Opt);
        assert_eq!(KEY_MATRIX[3][2], Cell::Alt);
    }

    #[test]
    fn each_modifier_appears_at_most_once_in_the_matrix() {
        // Catches accidental duplication of a modifier into another cell.
        let mut counts = [0usize; 5]; // Fn, Shift, Ctrl, Opt, Alt
        for row in KEY_MATRIX.iter() {
            for cell in row {
                match cell {
                    Cell::Fn => counts[0] += 1,
                    Cell::Shift => counts[1] += 1,
                    Cell::Ctrl => counts[2] += 1,
                    Cell::Opt => counts[3] += 1,
                    Cell::Alt => counts[4] += 1,
                    _ => {}
                }
            }
        }
        for (i, &n) in counts.iter().enumerate() {
            assert_eq!(
                n, 1,
                "modifier idx {i} appeared {n} times — expected exactly 1"
            );
        }
    }

    #[test]
    fn matrix_contains_every_unshifted_qwerty_letter() {
        let mut letters_found = [false; 26];
        for row in KEY_MATRIX.iter() {
            for cell in row {
                if let Cell::Char { lower, .. } = cell {
                    if lower.is_ascii_lowercase() {
                        letters_found[(*lower as u8 - b'a') as usize] = true;
                    }
                }
            }
        }
        for (i, &found) in letters_found.iter().enumerate() {
            assert!(
                found,
                "letter '{}' missing from matrix",
                (b'a' + i as u8) as char
            );
        }
    }

    #[test]
    fn special_typing_cells_appear_exactly_once() {
        let mut tabs = 0;
        let mut enters = 0;
        let mut backspaces = 0;
        let mut spaces = 0;
        for row in KEY_MATRIX.iter() {
            for cell in row {
                match cell {
                    Cell::Tab => tabs += 1,
                    Cell::Enter => enters += 1,
                    Cell::Backspace => backspaces += 1,
                    Cell::Space => spaces += 1,
                    _ => {}
                }
            }
        }
        assert_eq!((tabs, enters, backspaces, spaces), (1, 1, 1, 1));
    }
}
