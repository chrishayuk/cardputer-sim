//! HAL implementation backed by the simulator's shared board state.

use std::f32::consts::TAU;
use std::time::Duration;

pub use cardputer_hal::SdError;
use cardputer_hal::{Board, Color, KeyEvents, DISPLAY_HEIGHT, DISPLAY_WIDTH};
use cardsim_core::{LedState, SharedAudioIn, SharedAudioOut, SharedBoard as CoreSharedBoard};
use embedded_graphics::{
    mono_font::{
        ascii::{FONT_10X20, FONT_6X10},
        MonoTextStyle,
    },
    pixelcolor::Rgb565,
    prelude::*,
    text::{Baseline, Text},
};

pub type SharedBoard = CoreSharedBoard;

#[derive(Clone)]
pub struct SimPlatform {
    pub board: Board,
    pub display: SimDisplay,
    pub keyboard: SimKeyboard,
    pub time: SimTime,
    pub led: SimLed,
    pub btn_a: SimBtnA,
    pub sd: SimSd,
    pub ir: SimIr,
    pub speaker: SimSpeaker,
    pub mic: SimMic,
    pub wifi: SimWifi,
    pub imu: Option<SimImu>,
    pub audio_codec: Option<SimAudioCodec>,
    pub jack: Option<SimJack>,
}

impl SimPlatform {
    pub fn new(board: SharedBoard, audio_out: SharedAudioOut, audio_in: SharedAudioIn) -> Self {
        let board_kind = board.lock().unwrap().board;
        let h = |b: &SharedBoard| b.clone();
        Self {
            board: board_kind,
            display: SimDisplay { board: h(&board) },
            keyboard: SimKeyboard { board: h(&board) },
            time: SimTime { board: h(&board) },
            led: SimLed { board: h(&board) },
            btn_a: SimBtnA { board: h(&board) },
            sd: SimSd { board: h(&board) },
            ir: SimIr { board: h(&board) },
            speaker: SimSpeaker {
                board: h(&board),
                audio_out,
            },
            mic: SimMic {
                board: h(&board),
                audio_in,
            },
            wifi: SimWifi { board: h(&board) },
            imu: board_kind.has_imu().then(|| SimImu { board: h(&board) }),
            audio_codec: board_kind
                .has_audio_codec()
                .then(|| SimAudioCodec { board: h(&board) }),
            jack: board_kind
                .has_headphone_jack()
                .then(|| SimJack { board: h(&board) }),
        }
    }
}

#[derive(Clone)]
pub struct SimDisplay {
    board: SharedBoard,
}

impl SimDisplay {
    pub fn width(&self) -> u32 {
        DISPLAY_WIDTH
    }
    pub fn height(&self) -> u32 {
        DISPLAY_HEIGHT
    }

    pub fn fill(&self, color: Color) {
        self.board.lock().unwrap().framebuffer.fill(color);
    }

    pub fn fill_rect(&self, x: i32, y: i32, w: u32, h: u32, color: Color) {
        self.board
            .lock()
            .unwrap()
            .framebuffer
            .fill_rect(x, y, w, h, color);
    }

    pub fn draw_text(&self, x: i32, y: i32, text: &str, color: Color) {
        let rgb = Rgb565::new(color.r >> 3, color.g >> 2, color.b >> 3);
        let style = MonoTextStyle::new(&FONT_6X10, rgb);
        let mut board = self.board.lock().unwrap();
        let _ = Text::with_baseline(text, Point::new(x, y), style, Baseline::Top)
            .draw(&mut board.framebuffer);
    }

    pub fn draw_text_big(&self, x: i32, y: i32, text: &str, color: Color) {
        let rgb = Rgb565::new(color.r >> 3, color.g >> 2, color.b >> 3);
        let style = MonoTextStyle::new(&FONT_10X20, rgb);
        let mut board = self.board.lock().unwrap();
        let _ = Text::with_baseline(text, Point::new(x, y), style, Baseline::Top)
            .draw(&mut board.framebuffer);
    }

    pub fn flush(&self) {}
}

#[derive(Clone)]
pub struct SimKeyboard {
    board: SharedBoard,
}

impl SimKeyboard {
    pub fn poll(&self) -> KeyEvents {
        self.board.lock().unwrap().drain_key_events()
    }
}

#[derive(Clone)]
pub struct SimTime {
    board: SharedBoard,
}

impl SimTime {
    pub fn millis(&self) -> u64 {
        self.board.lock().unwrap().millis()
    }

    pub fn delay_ms(&self, ms: u32) {
        std::thread::sleep(Duration::from_millis(ms as u64));
    }
}

#[derive(Clone)]
pub struct SimLed {
    board: SharedBoard,
}

impl SimLed {
    pub fn set_rgb(&self, r: u8, g: u8, b: u8) {
        self.board.lock().unwrap().led = LedState { r, g, b };
    }
    pub fn off(&self) {
        self.board.lock().unwrap().led = LedState::default();
    }
    pub fn get(&self) -> (u8, u8, u8) {
        let l = self.board.lock().unwrap().led;
        (l.r, l.g, l.b)
    }
}

#[derive(Clone)]
pub struct SimBtnA {
    board: SharedBoard,
}

impl SimBtnA {
    pub fn is_pressed(&self) -> bool {
        self.board.lock().unwrap().g0_button.down
    }
    pub fn was_pressed(&self) -> bool {
        let mut b = self.board.lock().unwrap();
        let v = b.g0_button.edge_pressed;
        b.g0_button.edge_pressed = false;
        v
    }
    pub fn was_released(&self) -> bool {
        let mut b = self.board.lock().unwrap();
        let v = b.g0_button.edge_released;
        b.g0_button.edge_released = false;
        v
    }
}

#[derive(Clone)]
pub struct SimSd {
    board: SharedBoard,
}

impl SimSd {
    fn resolve(&self, path: &str) -> Result<std::path::PathBuf, SdError> {
        let b = self.board.lock().unwrap();
        let mount = b.sd_mount.as_ref().ok_or(SdError::Unmounted)?;
        mount.resolve(path).ok_or(SdError::InvalidPath)
    }

    pub fn read(&self, path: &str) -> Result<Vec<u8>, SdError> {
        let p = self.resolve(path)?;
        Ok(std::fs::read(p)?)
    }

    pub fn write(&self, path: &str, data: &[u8]) -> Result<(), SdError> {
        let p = self.resolve(path)?;
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(p, data)?;
        Ok(())
    }

    pub fn exists(&self, path: &str) -> bool {
        self.resolve(path).map(|p| p.exists()).unwrap_or(false)
    }

    pub fn remove(&self, path: &str) -> Result<(), SdError> {
        let p = self.resolve(path)?;
        std::fs::remove_file(p)?;
        Ok(())
    }

    pub fn list_dir(&self, path: &str) -> Result<Vec<String>, SdError> {
        let p = self.resolve(path)?;
        let mut out = Vec::new();
        for entry in std::fs::read_dir(p)? {
            let entry = entry?;
            if let Some(name) = entry.file_name().to_str() {
                out.push(name.to_string());
            }
        }
        Ok(out)
    }
}

#[derive(Clone)]
pub struct SimIr {
    board: SharedBoard,
}

impl SimIr {
    pub fn tx_pulses(&self, pulses: &[u32]) {
        let preview = pulses
            .iter()
            .take(10)
            .map(|p| format!("{p}us"))
            .collect::<Vec<_>>()
            .join(" ");
        let more = if pulses.len() > 10 {
            format!(" …(+{} more)", pulses.len() - 10)
        } else {
            String::new()
        };
        eprintln!(
            "[cardsim] IR TX ({} pulses): {}{}",
            pulses.len(),
            preview,
            more
        );
        self.board.lock().unwrap().ir_log.record_tx(pulses.to_vec());
    }

    pub fn last_tx(&self) -> Option<Vec<u32>> {
        self.board.lock().unwrap().ir_log.tx.back().cloned()
    }
}

#[derive(Clone)]
pub struct SimSpeaker {
    board: SharedBoard,
    audio_out: SharedAudioOut,
}

impl SimSpeaker {
    /// Push raw PCM samples (mono i16). Codec volume and mute are applied
    /// here so the host audio device sees post-gain levels.
    pub fn play_pcm(&self, samples: &[i16], sample_rate: u32) {
        let (volume, muted) = {
            let b = self.board.lock().unwrap();
            (b.audio_codec.volume, b.audio_codec.muted)
        };
        let gain = if muted { 0.0 } else { volume as f32 / 100.0 };
        let mut out = self.audio_out.lock().unwrap();
        if sample_rate != out.sample_rate {
            // No resampler in v1 — overwrite the rate so the host
            // plays whatever was last pushed. Easy to bite later; flagged.
            out.sample_rate = sample_rate;
        }
        if gain >= 0.999 {
            out.push(samples);
        } else {
            let scaled: Vec<i16> = samples
                .iter()
                .map(|&s| ((s as f32) * gain) as i16)
                .collect();
            out.push(&scaled);
        }
    }

    /// Play a sine wave of `freq_hz` for `duration_ms`.
    pub fn tone(&self, freq_hz: u32, duration_ms: u32, amplitude: i16) {
        let rate = self.audio_out.lock().unwrap().sample_rate;
        let n = (rate as u64 * duration_ms as u64 / 1000) as usize;
        let mut samples = Vec::with_capacity(n);
        let omega = TAU * (freq_hz as f32) / (rate as f32);
        for i in 0..n {
            let s = (omega * i as f32).sin();
            samples.push((s * amplitude as f32) as i16);
        }
        self.play_pcm(&samples, rate);
    }
}

#[derive(Clone)]
pub struct SimMic {
    #[allow(dead_code)]
    board: SharedBoard,
    audio_in: SharedAudioIn,
}

impl SimMic {
    pub fn sample_rate(&self) -> u32 {
        self.audio_in.lock().unwrap().sample_rate
    }

    pub fn is_active(&self) -> bool {
        self.audio_in.lock().unwrap().active
    }

    /// Up to `n` available samples. Returns fewer if the buffer is short.
    pub fn read(&self, n: usize) -> Vec<i16> {
        let mut buf = vec![0i16; n];
        let got = self.audio_in.lock().unwrap().pop_into(&mut buf);
        buf.truncate(got);
        buf
    }

    pub fn read_into(&self, buf: &mut [i16]) -> usize {
        self.audio_in.lock().unwrap().pop_into(buf)
    }

    pub fn available(&self) -> usize {
        self.audio_in.lock().unwrap().available()
    }
}

#[derive(Clone)]
pub struct SimWifi {
    board: SharedBoard,
}

impl SimWifi {
    pub fn is_connected(&self) -> bool {
        self.board.lock().unwrap().wifi.connected
    }
    pub fn connect(&self, ssid: &str) {
        let mut b = self.board.lock().unwrap();
        b.wifi.connected = true;
        b.wifi.ssid = ssid.to_string();
    }
    pub fn disconnect(&self) {
        self.board.lock().unwrap().wifi.connected = false;
    }
    pub fn ssid(&self) -> String {
        self.board.lock().unwrap().wifi.ssid.clone()
    }
    pub fn local_ip(&self) -> String {
        self.board.lock().unwrap().wifi.ip.clone()
    }
    pub fn signal_dbm(&self) -> i16 {
        self.board.lock().unwrap().wifi.signal_dbm
    }
}

#[derive(Clone)]
pub struct SimImu {
    board: SharedBoard,
}

impl SimImu {
    pub fn accel(&self) -> (f32, f32, f32) {
        self.board.lock().unwrap().imu.accel
    }
    pub fn gyro(&self) -> (f32, f32, f32) {
        self.board.lock().unwrap().imu.gyro
    }
    pub fn temperature(&self) -> f32 {
        self.board.lock().unwrap().imu.temperature
    }
}

#[derive(Clone)]
pub struct SimAudioCodec {
    board: SharedBoard,
}

impl SimAudioCodec {
    pub fn volume(&self) -> u8 {
        self.board.lock().unwrap().audio_codec.volume
    }
    pub fn set_volume(&self, v: u8) {
        self.board.lock().unwrap().audio_codec.volume = v.min(100);
    }
    pub fn muted(&self) -> bool {
        self.board.lock().unwrap().audio_codec.muted
    }
    pub fn set_muted(&self, m: bool) {
        self.board.lock().unwrap().audio_codec.muted = m;
    }
}

#[derive(Clone)]
pub struct SimJack {
    board: SharedBoard,
}

impl SimJack {
    pub fn is_inserted(&self) -> bool {
        self.board.lock().unwrap().headphone_jack.inserted
    }
}

// ─── HAL trait impls ─────────────────────────────────────────────────────────
// Each block delegates to the inherent method on the Sim* type above, so the
// same simulator handles satisfy `cardputer-hal`'s portable trait surface.

impl cardputer_hal::Display for SimDisplay {
    fn width(&self) -> u32 {
        SimDisplay::width(self)
    }
    fn height(&self) -> u32 {
        SimDisplay::height(self)
    }
    fn fill(&self, color: Color) {
        SimDisplay::fill(self, color)
    }
    fn fill_rect(&self, x: i32, y: i32, w: u32, h: u32, color: Color) {
        SimDisplay::fill_rect(self, x, y, w, h, color)
    }
    fn draw_text(&self, x: i32, y: i32, text: &str, color: Color) {
        SimDisplay::draw_text(self, x, y, text, color)
    }
    fn draw_text_big(&self, x: i32, y: i32, text: &str, color: Color) {
        SimDisplay::draw_text_big(self, x, y, text, color)
    }
    fn flush(&self) {
        SimDisplay::flush(self)
    }
}

impl cardputer_hal::Keyboard for SimKeyboard {
    fn poll(&self) -> KeyEvents {
        SimKeyboard::poll(self)
    }
}

impl cardputer_hal::Time for SimTime {
    fn millis(&self) -> u64 {
        SimTime::millis(self)
    }
    fn delay_ms(&self, ms: u32) {
        SimTime::delay_ms(self, ms)
    }
}

impl cardputer_hal::Led for SimLed {
    fn set_rgb(&self, r: u8, g: u8, b: u8) {
        SimLed::set_rgb(self, r, g, b)
    }
    fn off(&self) {
        SimLed::off(self)
    }
    fn get(&self) -> (u8, u8, u8) {
        SimLed::get(self)
    }
}

impl cardputer_hal::BtnA for SimBtnA {
    fn is_pressed(&self) -> bool {
        SimBtnA::is_pressed(self)
    }
    fn was_pressed(&self) -> bool {
        SimBtnA::was_pressed(self)
    }
    fn was_released(&self) -> bool {
        SimBtnA::was_released(self)
    }
}

impl cardputer_hal::Sd for SimSd {
    fn read(&self, path: &str) -> Result<Vec<u8>, SdError> {
        SimSd::read(self, path)
    }
    fn write(&self, path: &str, data: &[u8]) -> Result<(), SdError> {
        SimSd::write(self, path, data)
    }
    fn exists(&self, path: &str) -> bool {
        SimSd::exists(self, path)
    }
    fn remove(&self, path: &str) -> Result<(), SdError> {
        SimSd::remove(self, path)
    }
    fn list_dir(&self, path: &str) -> Result<Vec<String>, SdError> {
        SimSd::list_dir(self, path)
    }
}

impl cardputer_hal::Ir for SimIr {
    fn tx_pulses(&self, pulses: &[u32]) {
        SimIr::tx_pulses(self, pulses)
    }
    fn last_tx(&self) -> Option<Vec<u32>> {
        SimIr::last_tx(self)
    }
}

impl cardputer_hal::Speaker for SimSpeaker {
    fn play_pcm(&self, samples: &[i16], sample_rate: u32) {
        SimSpeaker::play_pcm(self, samples, sample_rate)
    }
    fn tone(&self, freq_hz: u32, duration_ms: u32, amplitude: i16) {
        SimSpeaker::tone(self, freq_hz, duration_ms, amplitude)
    }
}

impl cardputer_hal::Mic for SimMic {
    fn sample_rate(&self) -> u32 {
        SimMic::sample_rate(self)
    }
    fn is_active(&self) -> bool {
        SimMic::is_active(self)
    }
    fn read(&self, n: usize) -> Vec<i16> {
        SimMic::read(self, n)
    }
    fn read_into(&self, buf: &mut [i16]) -> usize {
        SimMic::read_into(self, buf)
    }
    fn available(&self) -> usize {
        SimMic::available(self)
    }
}

impl cardputer_hal::Wifi for SimWifi {
    fn is_connected(&self) -> bool {
        SimWifi::is_connected(self)
    }
    fn connect(&self, ssid: &str) {
        SimWifi::connect(self, ssid)
    }
    fn disconnect(&self) {
        SimWifi::disconnect(self)
    }
    fn ssid(&self) -> String {
        SimWifi::ssid(self)
    }
    fn local_ip(&self) -> String {
        SimWifi::local_ip(self)
    }
    fn signal_dbm(&self) -> i16 {
        SimWifi::signal_dbm(self)
    }
}

impl cardputer_hal::Imu for SimImu {
    fn accel(&self) -> (f32, f32, f32) {
        SimImu::accel(self)
    }
    fn gyro(&self) -> (f32, f32, f32) {
        SimImu::gyro(self)
    }
    fn temperature(&self) -> f32 {
        SimImu::temperature(self)
    }
}

impl cardputer_hal::AudioCodec for SimAudioCodec {
    fn volume(&self) -> u8 {
        SimAudioCodec::volume(self)
    }
    fn set_volume(&self, v: u8) {
        SimAudioCodec::set_volume(self, v)
    }
    fn muted(&self) -> bool {
        SimAudioCodec::muted(self)
    }
    fn set_muted(&self, m: bool) {
        SimAudioCodec::set_muted(self, m)
    }
}

impl cardputer_hal::Jack for SimJack {
    fn is_inserted(&self) -> bool {
        SimJack::is_inserted(self)
    }
}

// ─── SimPlatform → Platform bridge ───────────────────────────────────────────

impl From<SimPlatform> for cardputer_hal::Platform {
    fn from(s: SimPlatform) -> Self {
        cardputer_hal::Platform {
            board: s.board,
            display: Box::new(s.display),
            keyboard: Box::new(s.keyboard),
            time: Box::new(s.time),
            led: Box::new(s.led),
            btn_a: Box::new(s.btn_a),
            sd: Box::new(s.sd),
            ir: Box::new(s.ir),
            speaker: Box::new(s.speaker),
            mic: Box::new(s.mic),
            wifi: Box::new(s.wifi),
            imu: s.imu.map(|h| Box::new(h) as Box<dyn cardputer_hal::Imu>),
            audio_codec: s
                .audio_codec
                .map(|h| Box::new(h) as Box<dyn cardputer_hal::AudioCodec>),
            jack: s.jack.map(|h| Box::new(h) as Box<dyn cardputer_hal::Jack>),
        }
    }
}
