//! Integration tests for every Sim* peripheral via the cardputer-hal trait
//! surface. Each test builds a SimPlatform against a fresh BoardState, drives
//! the handle, and asserts state on the shared board.

use std::sync::{Arc, Mutex};

use cardputer_hal::{Board, Color, KeyEvent};
use cardputer_hal_sim::SimPlatform;
use cardsim_core::{
    AudioIn, AudioOut, BoardState, SdMount, SharedAudioIn, SharedAudioOut, SharedBoard, FB_PIXELS,
};

const RATE: u32 = 44_100;
const BUF: usize = 4096;

fn make(board: Board) -> (SimPlatform, SharedBoard, SharedAudioOut, SharedAudioIn) {
    let shared: SharedBoard = Arc::new(Mutex::new(BoardState::new(board)));
    let audio_out: SharedAudioOut = Arc::new(Mutex::new(AudioOut::new(RATE, BUF)));
    let audio_in: SharedAudioIn = Arc::new(Mutex::new(AudioIn::new(RATE, BUF)));
    let sim = SimPlatform::new(shared.clone(), audio_out.clone(), audio_in.clone());
    (sim, shared, audio_out, audio_in)
}

// ─── Display ─────────────────────────────────────────────────────────────────

#[test]
fn display_fill_writes_every_pixel() {
    let (sim, board, _, _) = make(Board::Original);
    let color = Color::rgb(0xFF, 0x80, 0x10);
    sim.display.fill(color);

    let mut rgb8 = vec![0u8; FB_PIXELS * 3];
    board.lock().unwrap().framebuffer.copy_to_rgb8(&mut rgb8);
    // 5/6/5 truncation round-trip: input bits get rounded, so expected RGB
    // back from a 565 fill matches `to_rgb565` followed by the same expansion.
    let exp565 = color.to_rgb565();
    let r5 = (exp565 >> 11) & 0x1F;
    let g6 = (exp565 >> 5) & 0x3F;
    let b5 = exp565 & 0x1F;
    let er = ((r5 << 3) | (r5 >> 2)) as u8;
    let eg = ((g6 << 2) | (g6 >> 4)) as u8;
    let eb = ((b5 << 3) | (b5 >> 2)) as u8;
    for chunk in rgb8.chunks_exact(3) {
        assert_eq!(chunk, &[er, eg, eb], "pixel mismatch after fill");
    }
}

#[test]
fn display_dimensions_match_constants() {
    let (sim, _, _, _) = make(Board::Original);
    assert_eq!(sim.display.width(), cardputer_hal::DISPLAY_WIDTH);
    assert_eq!(sim.display.height(), cardputer_hal::DISPLAY_HEIGHT);
}

// ─── Keyboard ────────────────────────────────────────────────────────────────

#[test]
fn keyboard_poll_drains_queued_events() {
    let (sim, board, _, _) = make(Board::Original);
    board.lock().unwrap().push_key_events([
        KeyEvent::Char('h'),
        KeyEvent::Char('i'),
        KeyEvent::Enter,
    ]);

    let ev = sim.keyboard.poll();
    assert_eq!(ev.chars, vec!['h', 'i']);
    assert!(ev.enter);
    assert!(ev.any_event());

    // Second poll should be empty.
    let ev2 = sim.keyboard.poll();
    assert!(!ev2.any_event());
}

#[test]
fn keyboard_poll_reports_held_modifiers() {
    let (sim, board, _, _) = make(Board::Original);
    {
        let mut b = board.lock().unwrap();
        b.modifiers.shift = true;
        b.modifiers.fn_ = true;
    }
    let ev = sim.keyboard.poll();
    assert!(ev.shift);
    assert!(ev.fn_);
    assert!(!ev.ctrl);
}

// ─── Time ────────────────────────────────────────────────────────────────────

#[test]
fn time_millis_monotonic_and_delay_advances_it() {
    let (sim, _, _, _) = make(Board::Original);
    let t0 = sim.time.millis();
    sim.time.delay_ms(20);
    let t1 = sim.time.millis();
    assert!(t1 >= t0 + 18, "expected ~20ms delay, got {}ms", t1 - t0);
    // generous lower bound; OS scheduling slop can shave a few ms
}

// ─── LED ─────────────────────────────────────────────────────────────────────

#[test]
fn led_set_rgb_round_trips_via_get() {
    let (sim, _, _, _) = make(Board::Original);
    sim.led.set_rgb(11, 22, 33);
    assert_eq!(sim.led.get(), (11, 22, 33));
    sim.led.off();
    assert_eq!(sim.led.get(), (0, 0, 0));
}

// ─── G0 button ───────────────────────────────────────────────────────────────

#[test]
fn btn_a_tracks_press_and_release_edges() {
    let (sim, board, _, _) = make(Board::Original);

    assert!(!sim.btn_a.is_pressed());
    assert!(!sim.btn_a.was_pressed());
    assert!(!sim.btn_a.was_released());

    board.lock().unwrap().set_g0(true);
    assert!(sim.btn_a.is_pressed());
    assert!(sim.btn_a.was_pressed());
    // Edge clears after first read.
    assert!(!sim.btn_a.was_pressed());

    board.lock().unwrap().set_g0(false);
    assert!(!sim.btn_a.is_pressed());
    assert!(sim.btn_a.was_released());
    assert!(!sim.btn_a.was_released());
}

// ─── SD card ─────────────────────────────────────────────────────────────────

#[test]
fn sd_read_write_round_trip_via_tmp_mount() {
    let tmp = std::env::temp_dir().join(format!("cardsim-sd-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let board: SharedBoard = Arc::new(Mutex::new(
        BoardState::new(Board::Original).with_sd_mount(Some(SdMount::new(tmp.clone()).unwrap())),
    ));
    let audio_out: SharedAudioOut = Arc::new(Mutex::new(AudioOut::new(RATE, BUF)));
    let audio_in: SharedAudioIn = Arc::new(Mutex::new(AudioIn::new(RATE, BUF)));
    let sim = SimPlatform::new(board, audio_out, audio_in);

    assert!(!sim.sd.exists("hello.txt"));

    sim.sd.write("hello.txt", b"world").unwrap();
    assert!(sim.sd.exists("hello.txt"));
    assert_eq!(sim.sd.read("hello.txt").unwrap(), b"world");

    // list_dir requires an existing subdir (resolve canonicalizes the
    // parent), so create one via std::fs first.
    std::fs::create_dir_all(tmp.join("sub")).unwrap();
    sim.sd.write("sub/inner.txt", b"!").unwrap();
    let entries = sim.sd.list_dir("sub").unwrap();
    assert!(entries.iter().any(|n| n == "inner.txt"));

    sim.sd.remove("hello.txt").unwrap();
    assert!(!sim.sd.exists("hello.txt"));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn sd_returns_unmounted_when_no_mount() {
    let (sim, _, _, _) = make(Board::Original);
    assert!(matches!(
        sim.sd.read("anything.txt"),
        Err(cardputer_hal::SdError::Unmounted)
    ));
}

// ─── Speaker / Mic ───────────────────────────────────────────────────────────

#[test]
fn speaker_play_pcm_pushes_to_audio_out() {
    let (sim, _, audio_out, _) = make(Board::Original);
    let samples = vec![100i16, 200, 300, -400];
    sim.speaker.play_pcm(&samples, RATE);

    let buf = audio_out.lock().unwrap();
    assert_eq!(buf.samples.len(), samples.len());
}

#[test]
fn speaker_tone_generates_samples() {
    let (sim, _, audio_out, _) = make(Board::Original);
    sim.speaker.tone(880, 10, 12_000);
    let buf = audio_out.lock().unwrap();
    assert!(!buf.samples.is_empty(), "tone should have produced samples");
}

#[test]
fn mic_reports_sample_rate_and_initially_empty() {
    let (sim, _, _, _) = make(Board::Original);
    assert_eq!(sim.mic.sample_rate(), RATE);
    assert_eq!(sim.mic.available(), 0);
    assert!(sim.mic.read(16).is_empty());
}

// ─── WiFi ────────────────────────────────────────────────────────────────────

#[test]
fn wifi_connect_disconnect_changes_state() {
    let (sim, _, _, _) = make(Board::Original);
    sim.wifi.connect("home");
    assert!(sim.wifi.is_connected());
    assert_eq!(sim.wifi.ssid(), "home");
    sim.wifi.disconnect();
    assert!(!sim.wifi.is_connected());
}

// ─── Adv-only peripherals: present on Adv, absent on Original ─────────────────

#[test]
fn original_board_has_no_adv_peripherals() {
    let (sim, _, _, _) = make(Board::Original);
    assert!(sim.imu.is_none());
    assert!(sim.audio_codec.is_none());
    assert!(sim.jack.is_none());
}

#[test]
fn adv_board_has_adv_peripherals() {
    let (sim, _, _, _) = make(Board::Adv);
    assert!(sim.imu.is_some());
    assert!(sim.audio_codec.is_some());
    assert!(sim.jack.is_some());
}

#[test]
fn imu_default_reads_resting_gravity() {
    let (sim, _, _, _) = make(Board::Adv);
    let imu = sim.imu.as_ref().unwrap();
    let (_, _, az) = imu.accel();
    // Default ImuState reports 1g on Z (in g-units, not m/s²).
    assert!((az - 1.0).abs() < 0.1, "expected ~1g on Z, got {az}");
}

#[test]
fn audio_codec_volume_and_mute_round_trip() {
    let (sim, _, _, _) = make(Board::Adv);
    let codec = sim.audio_codec.as_ref().unwrap();
    codec.set_volume(42);
    assert_eq!(codec.volume(), 42);
    codec.set_volume(200); // clamped
    assert!(codec.volume() <= 100);
    codec.set_muted(true);
    assert!(codec.muted());
    codec.set_muted(false);
    assert!(!codec.muted());
}

#[test]
fn jack_default_not_inserted_then_settable_via_board() {
    let (sim, board, _, _) = make(Board::Adv);
    let jack = sim.jack.as_ref().unwrap();
    assert!(!jack.is_inserted());
    board.lock().unwrap().headphone_jack.inserted = true;
    assert!(jack.is_inserted());
}

// ─── SimPlatform → Platform bridge ───────────────────────────────────────────

#[test]
fn platform_bridge_preserves_peripherals() {
    let (sim, board, _, _) = make(Board::Original);
    let platform: cardputer_hal::Platform = sim.into();

    // Display works (verify a few pixels via the public copy_to_rgb8).
    platform.display.fill(Color::RED);
    let mut rgb8 = vec![0u8; FB_PIXELS * 3];
    board.lock().unwrap().framebuffer.copy_to_rgb8(&mut rgb8);
    // 565 round-trip of pure RED is lossless on the R channel: 255→r5=31→255.
    assert_eq!(&rgb8[..3], &[255, 0, 0]);

    // LED works.
    platform.led.set_rgb(7, 8, 9);
    assert_eq!(platform.led.get(), (7, 8, 9));

    // Time works (monotonic, returns u64).
    let _ = platform.time.millis();

    // Optional peripherals are None on Original.
    assert!(platform.imu.is_none());
    assert!(platform.audio_codec.is_none());
    assert!(platform.jack.is_none());
}

#[test]
fn platform_bridge_carries_adv_options() {
    let (sim, _, _, _) = make(Board::Adv);
    let platform: cardputer_hal::Platform = sim.into();
    assert!(platform.imu.is_some());
    assert!(platform.audio_codec.is_some());
    assert!(platform.jack.is_some());
}
