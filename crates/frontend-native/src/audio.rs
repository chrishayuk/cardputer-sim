//! cpal input/output streams that drive the simulator's mic and speaker
//! ring buffers.
//!
//! The returned `Stream`s must be kept alive for the duration of the run —
//! dropping them stops audio. Audio failure is non-fatal: if no device is
//! available, the frontend continues with that side silent.

use cardsim_core::{SharedAudioIn, SharedAudioOut};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Sample, SampleFormat, Stream, StreamConfig};

pub fn start_output(audio_out: SharedAudioOut) -> Result<Stream, Box<dyn std::error::Error>> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or("no default output device")?;
    let config = device.default_output_config()?;

    let device_rate = config.sample_rate().0;
    audio_out.lock().unwrap().sample_rate = device_rate;

    let channels = config.channels() as usize;
    let format = config.sample_format();
    let stream_config: StreamConfig = config.into();

    let err_fn = |e| eprintln!("[cardsim] audio output stream error: {e}");

    let stream = match format {
        SampleFormat::F32 => {
            let buf = audio_out.clone();
            device.build_output_stream(
                &stream_config,
                move |data: &mut [f32], _| fill_out::<f32>(data, channels, &buf),
                err_fn,
                None,
            )?
        }
        SampleFormat::I16 => {
            let buf = audio_out.clone();
            device.build_output_stream(
                &stream_config,
                move |data: &mut [i16], _| fill_out::<i16>(data, channels, &buf),
                err_fn,
                None,
            )?
        }
        SampleFormat::U16 => {
            let buf = audio_out.clone();
            device.build_output_stream(
                &stream_config,
                move |data: &mut [u16], _| fill_out::<u16>(data, channels, &buf),
                err_fn,
                None,
            )?
        }
        other => return Err(format!("unsupported sample format {other:?}").into()),
    };
    stream.play()?;
    Ok(stream)
}

pub fn start_input(audio_in: SharedAudioIn) -> Result<Stream, Box<dyn std::error::Error>> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or("no default input device")?;
    let config = device.default_input_config()?;

    let device_rate = config.sample_rate().0;
    {
        let mut a = audio_in.lock().unwrap();
        a.sample_rate = device_rate;
        a.active = true;
    }

    let channels = config.channels() as usize;
    let format = config.sample_format();
    let stream_config: StreamConfig = config.into();

    let err_fn = |e| eprintln!("[cardsim] audio input stream error: {e}");

    let stream = match format {
        SampleFormat::F32 => {
            let buf = audio_in.clone();
            device.build_input_stream(
                &stream_config,
                move |data: &[f32], _| consume_in::<f32>(data, channels, &buf),
                err_fn,
                None,
            )?
        }
        SampleFormat::I16 => {
            let buf = audio_in.clone();
            device.build_input_stream(
                &stream_config,
                move |data: &[i16], _| consume_in::<i16>(data, channels, &buf),
                err_fn,
                None,
            )?
        }
        SampleFormat::U16 => {
            let buf = audio_in.clone();
            device.build_input_stream(
                &stream_config,
                move |data: &[u16], _| consume_in::<u16>(data, channels, &buf),
                err_fn,
                None,
            )?
        }
        other => return Err(format!("unsupported sample format {other:?}").into()),
    };
    stream.play()?;
    Ok(stream)
}

fn fill_out<S: Sample + cpal::FromSample<i16>>(
    data: &mut [S],
    channels: usize,
    buf: &SharedAudioOut,
) {
    let frames = data.len() / channels.max(1);
    let samples = buf.lock().unwrap().pop_n(frames);
    for (i, &mono) in samples.iter().enumerate() {
        let converted: S = S::from_sample(mono);
        for ch in 0..channels {
            data[i * channels + ch] = converted;
        }
    }
}

fn consume_in<S: Sample + cpal::Sample>(data: &[S], channels: usize, buf: &SharedAudioIn)
where
    i16: cpal::FromSample<S>,
{
    let frames = data.len() / channels.max(1);
    let mut mono: Vec<i16> = Vec::with_capacity(frames);
    for f in 0..frames {
        // Average host channels down to mono.
        let mut acc: i32 = 0;
        for ch in 0..channels {
            let s: i16 = i16::from_sample(data[f * channels + ch]);
            acc += s as i32;
        }
        mono.push((acc / channels.max(1) as i32) as i16);
    }
    buf.lock().unwrap().push(&mono);
}
