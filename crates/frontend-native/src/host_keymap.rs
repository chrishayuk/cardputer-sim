//! Translation from `minifb::Key` to the Cardputer 4×14 key matrix.
//!
//! Mapping is positional — host QWERTY layout maps to the equivalent
//! matrix cell. Modifier keys (Shift/Ctrl/Alt/Fn) are sampled separately
//! by the frontend's main loop and don't produce queued events.

use cardputer_hal::{Cell, KeyEvent, MatrixPos, KEY_MATRIX};
use minifb::Key;

pub fn host_to_matrix(k: Key) -> Option<MatrixPos> {
    let (row, col) = match k {
        // Row 0 — number row
        Key::Backquote => (0, 0),
        Key::Key1 => (0, 1),
        Key::Key2 => (0, 2),
        Key::Key3 => (0, 3),
        Key::Key4 => (0, 4),
        Key::Key5 => (0, 5),
        Key::Key6 => (0, 6),
        Key::Key7 => (0, 7),
        Key::Key8 => (0, 8),
        Key::Key9 => (0, 9),
        Key::Key0 => (0, 10),
        Key::Minus => (0, 11),
        Key::Equal => (0, 12),
        Key::Backspace => (0, 13),

        // Row 1 — QWERTY
        Key::Tab => (1, 0),
        Key::Q => (1, 1),
        Key::W => (1, 2),
        Key::E => (1, 3),
        Key::R => (1, 4),
        Key::T => (1, 5),
        Key::Y => (1, 6),
        Key::U => (1, 7),
        Key::I => (1, 8),
        Key::O => (1, 9),
        Key::P => (1, 10),
        Key::LeftBracket => (1, 11),
        Key::RightBracket => (1, 12),
        Key::Backslash => (1, 13),

        // Row 2 — home row (col 0 = Fn = host F1, col 1 = Shift = host LeftShift)
        Key::F1 => (2, 0),
        Key::LeftShift | Key::RightShift => (2, 1),
        Key::A => (2, 2),
        Key::S => (2, 3),
        Key::D => (2, 4),
        Key::F => (2, 5),
        Key::G => (2, 6),
        Key::H => (2, 7),
        Key::J => (2, 8),
        Key::K => (2, 9),
        Key::L => (2, 10),
        Key::Semicolon => (2, 11),
        Key::Apostrophe => (2, 12),
        Key::Enter => (2, 13),

        // Row 3 — bottom
        Key::LeftCtrl | Key::RightCtrl => (3, 0),
        Key::LeftAlt => (3, 1),  // Mac Option → Cardputer OPT
        Key::RightAlt => (3, 2), // → Cardputer ALT
        Key::Z => (3, 3),
        Key::X => (3, 4),
        Key::C => (3, 5),
        Key::V => (3, 6),
        Key::B => (3, 7),
        Key::N => (3, 8),
        Key::M => (3, 9),
        Key::Comma => (3, 10),
        Key::Period => (3, 11),
        Key::Slash => (3, 12),
        Key::Space => (3, 13),

        _ => return None,
    };
    Some(MatrixPos {
        row: row as u8,
        col: col as u8,
    })
}

/// Convert a host key press into a queued `KeyEvent`, or `None` if the key
/// is a modifier (sampled instead) or has no Cardputer mapping.
pub fn translate_key(k: Key, shift: bool) -> Option<KeyEvent> {
    if let Some(pos) = host_to_matrix(k) {
        let cell = KEY_MATRIX[pos.row as usize][pos.col as usize];
        return match cell {
            Cell::Char { lower, upper } => Some(KeyEvent::Char(if shift { upper } else { lower })),
            Cell::Tab => Some(KeyEvent::Tab),
            Cell::Enter => Some(KeyEvent::Enter),
            Cell::Backspace => Some(KeyEvent::Backspace),
            Cell::Space => Some(KeyEvent::Space),
            // modifiers don't generate queued events
            _ => None,
        };
    }
    // Off-matrix host keys — sim convenience, not present on real Cardputer.
    match k {
        Key::Escape => Some(KeyEvent::Escape),
        Key::Up => Some(KeyEvent::Up),
        Key::Down => Some(KeyEvent::Down),
        Key::Left => Some(KeyEvent::Left),
        Key::Right => Some(KeyEvent::Right),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alphabetic_keys_map_to_their_matrix_positions() {
        let a = host_to_matrix(Key::A).unwrap();
        assert_eq!((a.row, a.col), (2, 2));
        let q = host_to_matrix(Key::Q).unwrap();
        assert_eq!((q.row, q.col), (1, 1));
        let z = host_to_matrix(Key::Z).unwrap();
        assert_eq!((z.row, z.col), (3, 3));
    }

    #[test]
    fn shift_chooses_upper_variant() {
        assert_eq!(translate_key(Key::A, false), Some(KeyEvent::Char('a')));
        assert_eq!(translate_key(Key::A, true), Some(KeyEvent::Char('A')));
        assert_eq!(translate_key(Key::Key1, false), Some(KeyEvent::Char('1')));
        assert_eq!(translate_key(Key::Key1, true), Some(KeyEvent::Char('!')));
        // Symbols with distinct shifted forms.
        assert_eq!(translate_key(Key::Minus, true), Some(KeyEvent::Char('_')));
        assert_eq!(translate_key(Key::Slash, true), Some(KeyEvent::Char('?')));
    }

    #[test]
    fn special_typing_keys_produce_their_events() {
        assert_eq!(translate_key(Key::Enter, false), Some(KeyEvent::Enter));
        assert_eq!(
            translate_key(Key::Backspace, false),
            Some(KeyEvent::Backspace)
        );
        assert_eq!(translate_key(Key::Tab, false), Some(KeyEvent::Tab));
        assert_eq!(translate_key(Key::Space, false), Some(KeyEvent::Space));
    }

    #[test]
    fn modifier_keys_swallow_into_none() {
        // Modifier keys live in the matrix but don't queue events — the
        // frontend samples their held state separately.
        assert_eq!(translate_key(Key::F1, false), None); // Fn
        assert_eq!(translate_key(Key::LeftShift, false), None);
        assert_eq!(translate_key(Key::RightShift, false), None);
        assert_eq!(translate_key(Key::LeftCtrl, false), None);
        assert_eq!(translate_key(Key::LeftAlt, false), None); // OPT
        assert_eq!(translate_key(Key::RightAlt, false), None); // ALT
    }

    #[test]
    fn off_matrix_keys_yield_sim_only_events() {
        // Esc/arrows aren't on the real Cardputer matrix but the sim
        // surfaces them for convenience.
        assert_eq!(translate_key(Key::Escape, false), Some(KeyEvent::Escape));
        assert_eq!(translate_key(Key::Up, false), Some(KeyEvent::Up));
        assert_eq!(translate_key(Key::Down, false), Some(KeyEvent::Down));
        assert_eq!(translate_key(Key::Left, false), Some(KeyEvent::Left));
        assert_eq!(translate_key(Key::Right, false), Some(KeyEvent::Right));
    }

    #[test]
    fn unmapped_keys_are_none() {
        // Caps Lock and function keys beyond F1/F2/F3 don't have a mapping.
        assert!(translate_key(Key::CapsLock, false).is_none());
        assert!(translate_key(Key::F5, false).is_none());
        assert!(translate_key(Key::Home, false).is_none());
    }

    #[test]
    fn shift_keys_share_the_same_matrix_position() {
        // Left and right shift both point at row 2 col 1.
        assert_eq!(
            host_to_matrix(Key::LeftShift),
            host_to_matrix(Key::RightShift)
        );
        // Same for left/right Ctrl.
        assert_eq!(
            host_to_matrix(Key::LeftCtrl),
            host_to_matrix(Key::RightCtrl)
        );
        // But Mac LeftAlt (OPT) and RightAlt (ALT) are distinct in the matrix.
        assert_ne!(host_to_matrix(Key::LeftAlt), host_to_matrix(Key::RightAlt));
    }

    #[test]
    fn every_logical_matrix_row_is_reachable_from_some_host_key() {
        // Smoke test: each of the 4 logical rows must contain at least one
        // cell reachable from some host key. Catches future regressions where
        // a whole row of the matrix gets unmapped by accident.
        let known = [
            host_to_matrix(Key::Backquote).unwrap(), // row 0
            host_to_matrix(Key::Q).unwrap(),         // row 1
            host_to_matrix(Key::A).unwrap(),         // row 2
            host_to_matrix(Key::Z).unwrap(),         // row 3
        ];
        for (i, pos) in known.iter().enumerate() {
            assert_eq!(pos.row, i as u8);
        }
    }
}
