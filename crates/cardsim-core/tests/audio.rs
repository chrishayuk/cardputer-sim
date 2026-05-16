//! Ring-buffer behavior for AudioOut (speaker queue, drop-oldest on overflow)
//! and AudioIn (mic queue, count overruns).

use cardsim_core::{AudioIn, AudioOut};

// ─── AudioOut ────────────────────────────────────────────────────────────────

#[test]
fn audio_out_keeps_all_samples_under_capacity() {
    let mut out = AudioOut::new(48_000, 8);
    out.push(&[1, 2, 3, 4]);
    assert_eq!(
        out.samples.iter().copied().collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
}

#[test]
fn audio_out_drops_oldest_when_full() {
    let mut out = AudioOut::new(48_000, 4);
    out.push(&[1, 2, 3, 4, 5, 6]);
    // Capacity 4; first two samples got popped to make room.
    assert_eq!(
        out.samples.iter().copied().collect::<Vec<_>>(),
        vec![3, 4, 5, 6]
    );
}

#[test]
fn audio_out_pop_n_returns_in_fifo_order() {
    let mut out = AudioOut::new(48_000, 8);
    out.push(&[10, 20, 30, 40, 50]);
    let popped = out.pop_n(3);
    assert_eq!(popped, vec![10, 20, 30]);
    // Remaining buffer holds the rest.
    assert_eq!(
        out.samples.iter().copied().collect::<Vec<_>>(),
        vec![40, 50]
    );
}

#[test]
fn audio_out_pop_n_underflows_with_zero_padding_and_increments_count() {
    let mut out = AudioOut::new(48_000, 8);
    out.push(&[7, 8]);
    let popped = out.pop_n(5);
    // Two real samples, then three zeros for the underrun.
    assert_eq!(popped, vec![7, 8, 0, 0, 0]);
    assert_eq!(out.underrun_count, 3);
}

#[test]
fn audio_out_preserves_sample_rate_field() {
    let out = AudioOut::new(44_100, 16);
    assert_eq!(out.sample_rate, 44_100);
    assert_eq!(out.capacity, 16);
}

// ─── AudioIn ─────────────────────────────────────────────────────────────────

#[test]
fn audio_in_available_reflects_buffered_count() {
    let mut input = AudioIn::new(16_000, 32);
    assert_eq!(input.available(), 0);
    input.push(&[1, 2, 3]);
    assert_eq!(input.available(), 3);
}

#[test]
fn audio_in_pop_into_fills_buf_and_returns_count() {
    let mut input = AudioIn::new(16_000, 32);
    input.push(&[100, 200, 300, 400]);
    let mut buf = [0i16; 3];
    let got = input.pop_into(&mut buf);
    assert_eq!(got, 3);
    assert_eq!(buf, [100, 200, 300]);
    // One sample remaining.
    assert_eq!(input.available(), 1);
}

#[test]
fn audio_in_pop_into_returns_partial_when_buffer_short() {
    let mut input = AudioIn::new(16_000, 32);
    input.push(&[5, 6]);
    let mut buf = [0i16; 10];
    let got = input.pop_into(&mut buf);
    assert_eq!(got, 2);
    assert_eq!(&buf[..2], &[5, 6]);
    // Remaining slots in `buf` aren't touched.
    assert_eq!(&buf[2..], &[0; 8]);
}

#[test]
fn audio_in_overrun_count_increments_when_full() {
    let mut input = AudioIn::new(16_000, 4);
    input.push(&[1, 2, 3, 4]);
    assert_eq!(input.overrun_count, 0);
    input.push(&[5, 6, 7]);
    // Capacity 4, pushed 7 total → 3 oldest dropped → overrun_count == 3.
    assert_eq!(input.overrun_count, 3);
    assert_eq!(input.available(), 4);
}

#[test]
fn audio_in_active_flag_starts_false() {
    let input = AudioIn::new(16_000, 32);
    assert!(!input.active);
    assert_eq!(input.sample_rate, 16_000);
}
