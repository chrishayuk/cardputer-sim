//! Window-less frontend for CI snapshot tests and offline rendering.
//!
//! Runs firmware in a background thread (same as `frontend-native`), drives
//! a fixed number of frames at a configurable real-time pace, applies
//! scripted input commands keyed to frame numbers, and writes framebuffer
//! captures to PNG.
//!
//! No audio I/O — speaker/mic buffers exist but neither cpal stream is
//! started, so headless runs are deterministic and don't require devices.

pub mod diff;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cardputer_hal::{Board, KeyEvent, OverflowPolicy};
use cardputer_hal_sim::SimPlatform;
use cardsim_core::{AudioIn, AudioOut, BoardState, SdMount, SharedBoard, FB_PIXELS};

const DEFAULT_AUDIO_RATE: u32 = 44_100;
const AUDIO_BUFFER_CAPACITY: usize = 1 << 14;

#[derive(Clone, Debug)]
pub struct HeadlessConfig {
    pub board: Board,
    /// How many frames to run before exiting.
    pub frames: usize,
    /// Real wall-clock ms between frames. Lower = faster; higher gives the
    /// firmware thread more time per frame.
    pub ms_per_frame: u64,
    /// Directory to write auto-captures + Snapshot action outputs into.
    pub capture_dir: Option<PathBuf>,
    /// Auto-capture every Nth frame (0 = never).
    pub capture_every: usize,
    /// Scripted actions to apply at specific frame indices.
    pub script: Vec<(usize, HeadlessAction)>,
    pub overflow_policy: OverflowPolicy,
    pub sd_mount: Option<PathBuf>,
}

impl Default for HeadlessConfig {
    fn default() -> Self {
        Self {
            board: Board::Original,
            frames: 60,
            ms_per_frame: 16,
            capture_dir: None,
            capture_every: 0,
            script: Vec::new(),
            overflow_policy: OverflowPolicy::DropNewest,
            sd_mount: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum HeadlessAction {
    /// Send a sequence of characters as keyboard input. `\n` → Enter,
    /// `\t` → Tab, `\x08` → Backspace.
    Type(String),
    /// Press G0 and immediately release it.
    BtnTap,
    /// Press G0 and hold.
    BtnDown,
    /// Release G0.
    BtnUp,
    /// Toggle headphone jack (Adv only).
    SetJack(bool),
    /// Scripted IMU input.
    SetImu {
        accel: Option<[f32; 3]>,
        gyro: Option<[f32; 3]>,
        temperature: Option<f32>,
    },
    /// Capture the current framebuffer to this PNG path.
    Snapshot(PathBuf),
    /// Sleep `n` real-time ms before the next action (rare; usually frame
    /// alignment is enough).
    Wait(u64),
}

#[derive(Clone, Debug, Default)]
pub struct HeadlessReport {
    pub frames_ran: usize,
    pub captures: Vec<PathBuf>,
    pub overflow_count: u32,
    /// Set if the firmware thread requested an exit before `frames` elapsed.
    pub firmware_exited: bool,
}

pub fn run<F>(cfg: HeadlessConfig, firmware: F) -> std::io::Result<HeadlessReport>
where
    F: FnOnce(SimPlatform) + Send + 'static,
{
    let sd_mount = match cfg.sd_mount {
        Some(path) => match SdMount::new(path.clone()) {
            Ok(m) => Some(m),
            Err(e) => {
                eprintln!("[cardsim] SD mount {} unavailable: {}", path.display(), e);
                None
            }
        },
        None => None,
    };

    let board: SharedBoard = Arc::new(Mutex::new(
        BoardState::new(cfg.board)
            .with_overflow_policy(cfg.overflow_policy)
            .with_sd_mount(sd_mount),
    ));
    let audio_out = Arc::new(Mutex::new(AudioOut::new(
        DEFAULT_AUDIO_RATE,
        AUDIO_BUFFER_CAPACITY,
    )));
    let audio_in = Arc::new(Mutex::new(AudioIn::new(
        DEFAULT_AUDIO_RATE,
        AUDIO_BUFFER_CAPACITY,
    )));

    if let Some(dir) = &cfg.capture_dir {
        std::fs::create_dir_all(dir)?;
    }

    let board_for_firmware = board.clone();
    let audio_out_for_firmware = audio_out.clone();
    let audio_in_for_firmware = audio_in.clone();
    std::thread::Builder::new()
        .name("cardsim-firmware-headless".into())
        .spawn(move || {
            let platform = SimPlatform::new(
                board_for_firmware,
                audio_out_for_firmware,
                audio_in_for_firmware,
            );
            firmware(platform);
        })?;

    // Index scripted actions by frame for quick lookup.
    let mut script: BTreeMap<usize, Vec<HeadlessAction>> = BTreeMap::new();
    for (frame, action) in cfg.script {
        script.entry(frame).or_default().push(action);
    }

    let mut report = HeadlessReport::default();
    let mut rgb8 = vec![0u8; FB_PIXELS * 3];

    for frame_idx in 0..cfg.frames {
        if let Some(actions) = script.get(&frame_idx) {
            for action in actions {
                apply_action(action, &board, &cfg.capture_dir, &mut report, &mut rgb8)?;
            }
        }

        if cfg.capture_every > 0 && frame_idx % cfg.capture_every == 0 {
            if let Some(dir) = &cfg.capture_dir {
                let path = dir.join(format!("frame_{:04}.png", frame_idx));
                capture_to(&path, &board, &mut rgb8)?;
                report.captures.push(path);
            }
        }

        if board.lock().unwrap().exit_requested {
            report.firmware_exited = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(cfg.ms_per_frame));
        report.frames_ran = frame_idx + 1;
    }

    let b = board.lock().unwrap();
    report.overflow_count = b.overflow_count;
    Ok(report)
}

fn apply_action(
    action: &HeadlessAction,
    board: &SharedBoard,
    capture_dir: &Option<PathBuf>,
    report: &mut HeadlessReport,
    rgb8: &mut [u8],
) -> std::io::Result<()> {
    match action {
        HeadlessAction::Type(text) => {
            let events: Vec<KeyEvent> = text
                .chars()
                .map(|c| match c {
                    '\n' => KeyEvent::Enter,
                    '\t' => KeyEvent::Tab,
                    '\x08' => KeyEvent::Backspace,
                    other => KeyEvent::Char(other),
                })
                .collect();
            board.lock().unwrap().push_key_events(events);
        }
        HeadlessAction::BtnTap => {
            let mut b = board.lock().unwrap();
            b.set_g0(true);
            b.set_g0(false);
        }
        HeadlessAction::BtnDown => board.lock().unwrap().set_g0(true),
        HeadlessAction::BtnUp => board.lock().unwrap().set_g0(false),
        HeadlessAction::SetJack(v) => {
            board.lock().unwrap().headphone_jack.inserted = *v;
        }
        HeadlessAction::SetImu {
            accel,
            gyro,
            temperature,
        } => {
            let mut b = board.lock().unwrap();
            if let Some([x, y, z]) = accel {
                b.imu.accel = (*x, *y, *z);
            }
            if let Some([x, y, z]) = gyro {
                b.imu.gyro = (*x, *y, *z);
            }
            if let Some(t) = temperature {
                b.imu.temperature = *t;
            }
        }
        HeadlessAction::Snapshot(path) => {
            let resolved = if path.is_absolute() {
                path.clone()
            } else if let Some(dir) = capture_dir {
                dir.join(path)
            } else {
                path.clone()
            };
            capture_to(&resolved, board, rgb8)?;
            report.captures.push(resolved);
        }
        HeadlessAction::Wait(ms) => {
            std::thread::sleep(Duration::from_millis(*ms));
        }
    }
    Ok(())
}

fn capture_to(path: &Path, board: &SharedBoard, rgb8: &mut [u8]) -> std::io::Result<()> {
    {
        let b = board.lock().unwrap();
        b.framebuffer.copy_to_rgb8(rgb8);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(file),
        cardputer_hal::DISPLAY_WIDTH,
        cardputer_hal::DISPLAY_HEIGHT,
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
    writer
        .write_image_data(rgb8)
        .map_err(std::io::Error::other)?;
    Ok(())
}
