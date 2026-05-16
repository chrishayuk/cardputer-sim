//! `IrLog::record_tx` history behavior. Each transmission is stored verbatim
//! (vector of pulse microseconds); when `max_history` is exceeded the oldest
//! entry is dropped.

use cardsim_core::IrLog;

#[test]
fn record_tx_stores_a_single_transmission() {
    let mut log = IrLog::new(4);
    log.record_tx(vec![900, 450, 900, 450]);
    assert_eq!(log.tx.len(), 1);
    assert_eq!(log.tx[0], vec![900, 450, 900, 450]);
}

#[test]
fn record_tx_preserves_distinct_transmissions_in_order() {
    let mut log = IrLog::new(4);
    log.record_tx(vec![1]);
    log.record_tx(vec![2, 2]);
    log.record_tx(vec![3, 3, 3]);
    assert_eq!(log.tx[0], vec![1]);
    assert_eq!(log.tx[1], vec![2, 2]);
    assert_eq!(log.tx[2], vec![3, 3, 3]);
}

#[test]
fn record_tx_drops_oldest_when_full() {
    let mut log = IrLog::new(2);
    log.record_tx(vec![1]);
    log.record_tx(vec![2]);
    log.record_tx(vec![3]);
    // Capacity 2 → [1] got popped, leaving [2], [3].
    assert_eq!(log.tx.len(), 2);
    assert_eq!(log.tx[0], vec![2]);
    assert_eq!(log.tx[1], vec![3]);
}

#[test]
fn record_tx_unbounded_when_max_history_is_zero() {
    let mut log = IrLog::new(0);
    for i in 0..100u32 {
        log.record_tx(vec![i]);
    }
    // max_history == 0 disables the drop-oldest check; history grows.
    assert_eq!(log.tx.len(), 100);
    assert_eq!(log.tx[0], vec![0]);
    assert_eq!(log.tx[99], vec![99]);
}
