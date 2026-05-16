//! Direct tests for BoardState. The cardputer-hal-sim integration suite
//! exercises this indirectly via the Sim* handles; these tests pin the
//! BoardState contract on its own so regressions surface here first.

use cardputer_hal::{Board, KeyEvent, OverflowPolicy};
use cardsim_core::BoardState;

#[test]
fn original_board_queue_is_unbounded_no_overflow_tracking() {
    let mut b = BoardState::new(Board::Original);
    // 100 events is well past the Adv FIFO cap of 10.
    let evs: Vec<KeyEvent> = (0..100)
        .map(|i| KeyEvent::Char((b'a' + (i % 26)) as char))
        .collect();
    b.push_key_events(evs);
    assert_eq!(b.overflow_count, 0);

    let drained = b.drain_key_events();
    assert_eq!(drained.chars.len(), 100);
}

#[test]
fn adv_board_drop_newest_keeps_first_events() {
    let mut b = BoardState::new(Board::Adv).with_overflow_policy(OverflowPolicy::DropNewest);
    let cap = Board::Adv.fifo_capacity().unwrap();
    // Push cap + 5 — the last 5 should be dropped.
    let evs: Vec<KeyEvent> = (0..cap as u32 + 5)
        .map(|i| KeyEvent::Char(char::from_u32(b'a' as u32 + i).unwrap()))
        .collect();
    b.push_key_events(evs);
    assert_eq!(b.overflow_count, 5);

    let drained = b.drain_key_events();
    assert_eq!(drained.chars.len(), cap);
    // First chars survived: a, b, c, …
    assert_eq!(drained.chars[0], 'a');
    assert_eq!(
        drained.chars[cap - 1],
        char::from_u32(b'a' as u32 + cap as u32 - 1).unwrap()
    );
}

#[test]
fn adv_board_drop_oldest_keeps_last_events() {
    let mut b = BoardState::new(Board::Adv).with_overflow_policy(OverflowPolicy::DropOldest);
    let cap = Board::Adv.fifo_capacity().unwrap();
    let evs: Vec<KeyEvent> = (0..cap as u32 + 5)
        .map(|i| KeyEvent::Char(char::from_u32(b'a' as u32 + i).unwrap()))
        .collect();
    b.push_key_events(evs);
    assert_eq!(b.overflow_count, 5);

    let drained = b.drain_key_events();
    assert_eq!(drained.chars.len(), cap);
    // Last `cap` chars survived: f, g, h, ... (since we overflowed by 5)
    assert_eq!(drained.chars[0], 'f');
}

#[test]
fn drain_key_events_clears_the_queue() {
    let mut b = BoardState::new(Board::Original);
    b.push_key_events([KeyEvent::Char('x'), KeyEvent::Enter]);
    let drained = b.drain_key_events();
    assert!(drained.any_event());

    let again = b.drain_key_events();
    assert!(!again.any_event());
}

#[test]
fn drain_key_events_passes_through_modifier_state() {
    let mut b = BoardState::new(Board::Original);
    b.modifiers.shift = true;
    b.modifiers.ctrl = true;
    b.modifiers.alt = true;

    let drained = b.drain_key_events();
    assert!(drained.shift);
    assert!(drained.ctrl);
    assert!(drained.alt);
    assert!(!drained.fn_);
    assert!(!drained.opt);
}

#[test]
fn set_g0_records_press_and_release_edges() {
    let mut b = BoardState::new(Board::Original);
    assert!(!b.g0_button.down);
    assert!(!b.g0_button.edge_pressed);

    b.set_g0(true);
    assert!(b.g0_button.down);
    assert!(b.g0_button.edge_pressed);
    assert!(!b.g0_button.edge_released);

    // Setting the same level again is a no-op for edge state.
    b.g0_button.edge_pressed = false; // simulate a was_pressed() consumer
    b.set_g0(true);
    assert!(!b.g0_button.edge_pressed);

    b.set_g0(false);
    assert!(!b.g0_button.down);
    assert!(b.g0_button.edge_released);
}

#[test]
fn millis_is_monotonic_nondecreasing() {
    let b = BoardState::new(Board::Original);
    let m1 = b.millis();
    // Re-read immediately; should never go backwards.
    let m2 = b.millis();
    assert!(m2 >= m1);

    std::thread::sleep(std::time::Duration::from_millis(5));
    let m3 = b.millis();
    assert!(m3 >= m1 + 4, "expected ~5ms to have passed");
}

#[test]
fn drop_oldest_does_not_underflow_overflow_count() {
    // Edge case: pushing exactly `cap` items into a fresh Adv board must
    // produce zero overflow regardless of policy.
    let cap = Board::Adv.fifo_capacity().unwrap();
    for policy in [OverflowPolicy::DropNewest, OverflowPolicy::DropOldest] {
        let mut b = BoardState::new(Board::Adv).with_overflow_policy(policy);
        b.push_key_events((0..cap).map(|_| KeyEvent::Char('q')));
        assert_eq!(b.overflow_count, 0, "policy={:?}", policy);
    }
}
