//! The game's sound on the default output. A machine without one plays the
//! game silently.
//!
//! The streams are set up as the editor's own output does (its `audio`
//! module, which can't be shared as it is: it words its errors in the
//! editor's language).

use std::sync::{Arc, Mutex};

use futures::channel::oneshot;
use rbx_sim::mix::Mix;

/// A playing output; dropping it ends the sound.
pub(super) struct Output {
    _stop: oneshot::Sender<()>,
}

impl Output {
    pub(super) fn start(mix: Arc<Mutex<Mix>>) -> Output {
        let (stop, stopped) = oneshot::channel();
        let _ = std::thread::Builder::new()
            .name("sound".into())
            .spawn(move || {
                if let Err(why) = stream::run(mix, stopped) {
                    eprintln!("no sound: {why}");
                }
            });
        Output { _stop: stop }
    }
}

/// The next stereo samples of `mix`, as many as fit in `out`.
fn fill(mix: &Mutex<Mix>, out: &mut [f32]) {
    match mix.lock() {
        Ok(mut mix) => mix.render(out),
        Err(_) => out.fill(0.),
    }
}

#[cfg(target_os = "linux")]
mod stream {
    use std::sync::{Arc, Mutex};

    use futures::channel::oneshot::Receiver;
    use futures::future::{select, Either};
    use pulseaudio::{protocol, AsPlaybackSource, Client};
    use rbx_sim::mix::{Mix, RATE};

    const FRAME_BYTES: usize = 2 * 4;

    /// Through the PulseAudio protocol, which PipeWire speaks too.
    pub(super) fn run(mix: Arc<Mutex<Mix>>, stopped: Receiver<()>) -> Result<(), String> {
        let client = Client::from_env(c"rbxplayer").map_err(|err| err.to_string())?;
        let params = protocol::PlaybackStreamParams {
            sample_spec: protocol::SampleSpec {
                format: protocol::SampleFormat::Float32Le,
                channels: 2,
                sample_rate: RATE,
            },
            channel_map: protocol::ChannelMap::stereo(),
            cvolume: Some(protocol::ChannelVolume::norm(2)),
            sink_name: Some(protocol::DEFAULT_SINK.to_owned()),
            // A tenth of a second queued: a gunshot isn't heard late.
            buffer_attr: protocol::stream::BufferAttr {
                target_length: RATE * FRAME_BYTES as u32 / 10,
                ..Default::default()
            },
            flags: protocol::stream::StreamFlags {
                adjust_latency: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut samples = Vec::new();
        let source = move |bytes: &mut [u8]| {
            let frames = bytes.len() / FRAME_BYTES;
            samples.resize(frames * 2, 0f32);
            super::fill(&mix, &mut samples);
            for (slot, sample) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(&samples) {
                *slot = sample.to_le_bytes();
            }
            frames * FRAME_BYTES
        };
        futures::executor::block_on(async move {
            let stream = client
                .create_playback_stream(params, source.as_playback_source())
                .await
                .map_err(|err| err.to_string())?;
            match select(Box::pin(stream.play_all()), stopped).await {
                Either::Left((played, _)) => played.map_err(|err| err.to_string())?,
                // Stopped: what is still queued goes at once.
                Either::Right(_) => {
                    let _ = stream.flush().await;
                }
            }
            let _ = stream.delete().await;
            Ok(())
        })
    }
}

#[cfg(not(target_os = "linux"))]
mod stream {
    use std::sync::{Arc, Mutex};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SizedSample};
    use futures::channel::oneshot::Receiver;
    use rbx_sim::mix::{Mix, RATE};

    /// Through WASAPI on Windows and Core Audio on macOS.
    pub(super) fn run(mix: Arc<Mutex<Mix>>, stopped: Receiver<()>) -> Result<(), String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("this machine has no sound output")?;
        let config = device
            .default_output_config()
            .map_err(|err| err.to_string())?;
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config.into(), mix),
            cpal::SampleFormat::I16 => build::<i16>(&device, &config.into(), mix),
            cpal::SampleFormat::U16 => build::<u16>(&device, &config.into(), mix),
            other => return Err(format!("the output wants {other:?} samples")),
        }?;
        stream.play().map_err(|err| err.to_string())?;
        // Dropping the stream after this silences it.
        let _ = futures::executor::block_on(stopped);
        Ok(())
    }

    /// A stream at the device's own rate and channels: the mix rarely has
    /// the same ones, so it is read in between its samples.
    fn build<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        mix: Arc<Mutex<Mix>>,
    ) -> Result<cpal::Stream, String> {
        let channels = config.channels as usize;
        let step = f64::from(RATE) / f64::from(config.sample_rate.0);
        // Two stereo frames and how far between them the output is.
        let mut pair = [0f32; 4];
        let mut phase = 0f64;
        device
            .build_output_stream(
                config,
                move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
                    for frame in out.chunks_mut(channels) {
                        let t = phase as f32;
                        for (channel, slot) in frame.iter_mut().enumerate() {
                            // Speakers past the first two stay quiet.
                            let sample = match channel {
                                0 | 1 => pair[channel] + (pair[2 + channel] - pair[channel]) * t,
                                _ => 0.,
                            };
                            *slot = T::from_sample(sample);
                        }
                        phase += step;
                        while phase >= 1. {
                            phase -= 1.;
                            pair.copy_within(2.., 0);
                            super::fill(&mix, &mut pair[2..]);
                        }
                    }
                },
                |err| eprintln!("sound: {err}"),
                None,
            )
            .map_err(|err| err.to_string())
    }
}
