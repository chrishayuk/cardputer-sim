//! Cardputer speaker: I2S0 to a MAX98357-class Class-D amp.
//!
//! Pins: BCLK=GPIO41, LRCK=GPIO43, DOUT=GPIO42. 44.1 kHz mono i16, Philips
//! standard. We use a DMA-backed blocking write — the i2s_tx.write() call
//! sets up a one-shot transfer and waits until the chip drains the buffer.
//!
//! Buffer sizing: ~8 KiB TX descriptors → up to ~4096 i16 samples per call
//! (~93 ms at 44.1 kHz). `play_pcm` callers passing larger slices will need
//! to chunk; `tone()` is bounded by `duration_ms` so it stays inside.

use core::cell::RefCell;

use cardputer_hal::Speaker;
use critical_section::Mutex;
use esp_hal::{
    dma::DmaChannel0,
    dma_buffers,
    gpio::GpioPin,
    i2s::master::{DataFormat, I2s, I2sTx, Standard},
    peripherals::I2S0,
    time::RateExtU32,
    Blocking,
};

use crate::pin_map;

const SAMPLE_RATE: u32 = 44_100;

static SPEAKER: Mutex<RefCell<Option<I2sTx<'static, Blocking>>>> = Mutex::new(RefCell::new(None));

pub fn init(
    i2s: I2S0,
    dma: DmaChannel0,
    bclk: GpioPin<{ pin_map::SPK_BCK }>,
    ws: GpioPin<{ pin_map::SPK_LRCK }>,
    dout: GpioPin<{ pin_map::SPK_DOUT }>,
) {
    // 0 byte RX (unused), 8 KiB TX. The macro defines static arrays in place.
    let (_rx_buf, rx_descriptors, _tx_buf, tx_descriptors) = dma_buffers!(0, 8192);

    let i2s = I2s::new(
        i2s,
        Standard::Philips,
        DataFormat::Data16Channel16,
        SAMPLE_RATE.Hz(),
        dma,
        rx_descriptors,
        tx_descriptors,
    );

    let i2s_tx = i2s
        .i2s_tx
        .with_bclk(bclk)
        .with_ws(ws)
        .with_dout(dout)
        .build();

    critical_section::with(|cs| {
        SPEAKER.borrow(cs).replace(Some(i2s_tx));
    });
}

pub struct EspSpeaker;

impl Speaker for EspSpeaker {
    fn play_pcm(&self, samples: &[i16], _sample_rate: u32) {
        // We're locked at 44.1 kHz for v1; `_sample_rate` is recorded for
        // documentation but resampling isn't wired up yet. Caller-supplied
        // rates outside 44.1 kHz will play back at the wrong pitch.
        critical_section::with(|cs| {
            if let Some(tx) = SPEAKER.borrow(cs).borrow_mut().as_mut() {
                let _ = tx.write(samples);
            }
        });
    }

    fn tone(&self, freq_hz: u32, duration_ms: u32, amplitude: i16) {
        if freq_hz == 0 || duration_ms == 0 {
            return;
        }
        let n = ((SAMPLE_RATE as u64 * duration_ms as u64) / 1000) as usize;
        // Cap at 4096 samples to stay within our DMA buffer; longer tones
        // would need to be chunked.
        let n = n.min(4096);

        // Phase increment in 16-bit fixed-point: omega = 2π * f / fs.
        // We use a tiny sine LUT-free approximation via the Taylor-series
        // tracking oscillator pattern, but for simplicity here we just
        // compute a triangle wave at the requested frequency (the Class-D
        // amp + speaker bandwidth will round the harmonics anyway). If
        // tone quality matters, swap to a proper sine LUT later.
        let mut samples = [0i16; 4096];
        let period_samples = (SAMPLE_RATE as i64) / (freq_hz as i64).max(1);
        for i in 0..n {
            let phase = (i as i64) % period_samples;
            let half = period_samples / 2;
            // Triangle: rises 0 → amp, falls amp → -amp, rises -amp → 0.
            let normalized = if phase < half {
                (phase * (amplitude as i64) * 2 / half) - (amplitude as i64)
            } else {
                ((amplitude as i64) * 3) - (phase * (amplitude as i64) * 2 / half)
            };
            samples[i] = normalized.clamp(i16::MIN as i64, i16::MAX as i64) as i16;
        }
        self.play_pcm(&samples[..n], SAMPLE_RATE);
    }
}
