//! Play (local)'s sound: one stereo stream on the default output, mixing
//! the voices the viewed peer's sim hears (`Simulation::voices`). The sim
//! keeps each sound's clock; the mix follows it, resampling by
//! `PlaybackSpeed`, and jumps only when the two drift apart (a seek, a
//! restart). The Audio API's graph arrives already rendered
//! (`Simulation::take_audio`) and plays as it comes. Silent, and never
//! playing ahead, while the run is paused or the editor isn't playing. No
//! output device: nothing is heard and nothing fails.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use rbx_dom::Ref;
use rbx_sim::audio::{Clip, Voice};

use crate::audio::{self, Source};

const RATE: u32 = 48_000;
/// How far the mix may wander from the sim's clock before it jumps back.
const DRIFT: f64 = 0.12;
/// The most rendered graph audio kept waiting, in frames.
const BACKLOG: usize = RATE as usize / 4;

struct Track {
    clip: Arc<Clip>,
    /// Where in the clip, in seconds.
    position: f64,
    speed: f64,
    gain: f32,
    pan: f32,
    spatial: bool,
    looped: bool,
}

#[derive(Default)]
struct Mix {
    tracks: HashMap<Ref, Track>,
    /// The graph's frames still to play.
    graph: VecDeque<[f32; 2]>,
    /// The play bar's volume, 0 to 1.
    volume: f32,
    muted: bool,
}

impl Mix {
    /// Adds the next `out.len() / 2` stereo frames of every track into
    /// `out` (which it clears first), moving each track along.
    fn render(&mut self, out: &mut [f32]) {
        out.fill(0.);
        if self.muted || self.volume <= 0. {
            return;
        }
        let master = self.volume;
        self.tracks.retain(|_, track| {
            let clip = &track.clip;
            if clip.frames() == 0 {
                return false;
            }
            let length = clip.seconds();
            let step = track.speed / f64::from(RATE);
            let gain = track.gain * master;
            // As the real client mixes (measured on it): a sound in the
            // world is one point, a stereo file's sides added, panned at
            // equal power; any other plays as it is, a mono file at 1/√2 a
            // side.
            let stereo = clip.channels > 1;
            let half = std::f32::consts::FRAC_1_SQRT_2;
            let [left, right] = match (track.spatial, stereo) {
                (true, _) => rbx_sim::audio::pan_gains(track.pan),
                (false, true) => [1., 1.],
                (false, false) => [half, half],
            };
            for frame in out.as_chunks_mut::<2>().0 {
                if track.position >= length {
                    if !track.looped || length <= 0. {
                        return false;
                    }
                    track.position %= length;
                }
                let [l, r] = clip.frame_at(track.position);
                let [l, r] = match (track.spatial, stereo) {
                    (true, true) => [l + r; 2],
                    (true, false) => [l; 2],
                    (false, _) => [l, r],
                };
                frame[0] += l * left * gain;
                frame[1] += r * right * gain;
                track.position += step;
            }
            true
        });
        let ready = self.graph.len().min(out.len() / 2);
        for (frame, [l, r]) in out
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(self.graph.drain(..ready))
        {
            frame[0] += l * master;
            frame[1] += r * master;
        }
        for s in out.iter_mut() {
            *s = s.clamp(-1., 1.);
        }
    }

    /// The sim's voices now: new ones join, gone ones stop, and a track
    /// whose clock wandered from the sim's jumps to it.
    fn update(&mut self, voices: Vec<Voice>) {
        let live: std::collections::HashSet<Ref> = voices.iter().map(|v| v.sound).collect();
        self.tracks.retain(|sound, _| live.contains(sound));
        for voice in voices {
            match self.tracks.get_mut(&voice.sound) {
                Some(track) if Arc::ptr_eq(&track.clip, &voice.clip) => {
                    if (track.position - voice.position).abs() > DRIFT {
                        track.position = voice.position;
                    }
                    track.speed = voice.speed;
                    track.gain = voice.gain;
                    track.pan = voice.pan;
                    track.spatial = voice.spatial;
                    track.looped = voice.looped;
                }
                _ => {
                    // One that just started plays from its start, as a
                    // client's does, even when the sim got a few frames
                    // ahead of the mix (a hitch as a character dies): the
                    // drift that leaves stays inside DRIFT.
                    let position = if voice.position < DRIFT {
                        0.
                    } else {
                        voice.position
                    };
                    self.tracks.insert(
                        voice.sound,
                        Track {
                            clip: voice.clip,
                            position,
                            speed: voice.speed,
                            gain: voice.gain,
                            pan: voice.pan,
                            spatial: voice.spatial,
                            looped: voice.looped,
                        },
                    );
                }
            }
        }
    }
}

struct Output(Arc<Mutex<Mix>>);

impl Source for Output {
    fn channels(&self) -> u16 {
        2
    }
    fn rate(&self) -> u32 {
        RATE
    }
    fn fill(&mut self, out: &mut [f32]) -> usize {
        match self.0.lock() {
            Ok(mut mix) => mix.render(out),
            Err(_) => out.fill(0.),
        }
        out.len() / 2
    }
}

/// The run's sound, alive as long as the run.
pub(crate) struct Mixer {
    mix: Arc<Mutex<Mix>>,
    _stop: futures::channel::oneshot::Sender<()>,
    /// The output it plays through (the Escape menu's Output Device).
    device: Option<String>,
}

impl Mixer {
    /// At the player's Volume, on their Output Device.
    pub(crate) fn new() -> Mixer {
        let settings = crate::game_settings::get();
        let mix = Arc::new(Mutex::new(Mix {
            volume: settings.master_volume,
            muted: true,
            ..Default::default()
        }));
        audio::set_output_device(settings.output_device.clone());
        Mixer {
            _stop: Self::output(&mix),
            mix,
            device: settings.output_device,
        }
    }

    fn output(mix: &Arc<Mutex<Mix>>) -> futures::channel::oneshot::Sender<()> {
        let (stop, stopped) = futures::channel::oneshot::channel();
        let output = Output(mix.clone());
        let _ = std::thread::Builder::new()
            .name("local-run-sound".into())
            .spawn(move || {
                // No sound server or device: the run stays silent.
                let _ = audio::output_run(output, stopped, "local run sound");
            });
        stop
    }

    /// The Settings tab's Volume and Output Device: another device starts
    /// a new output there (dropping the old one's stop ends it).
    pub(crate) fn apply(&mut self, settings: &crate::game_settings::GameSettings) {
        self.set_volume(settings.master_volume);
        if settings.output_device != self.device {
            self.device.clone_from(&settings.output_device);
            audio::set_output_device(self.device.clone());
            self._stop = Self::output(&self.mix);
        }
    }

    /// What the viewed peer hears this frame (its sounds, and what its
    /// audio graph rendered); `playing` false mutes the mix (paused, or
    /// the editor isn't the focus of a run).
    pub(crate) fn update(&self, voices: Vec<Voice>, graph: Vec<[f32; 2]>, playing: bool) {
        if let Ok(mut mix) = self.mix.lock() {
            mix.muted = !playing;
            if playing {
                mix.update(voices);
                mix.graph.extend(graph);
                let excess = mix.graph.len().saturating_sub(BACKLOG);
                mix.graph.drain(..excess);
            } else {
                mix.graph.clear();
            }
        }
    }

    pub(crate) fn set_volume(&self, volume: f32) {
        if let Ok(mut mix) = self.mix.lock() {
            mix.volume = volume.clamp(0., 1.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(sound: Ref, clip: &Arc<Clip>, position: f64, pan: f32) -> Voice {
        Voice {
            sound,
            clip: clip.clone(),
            position,
            speed: 1.,
            gain: 1.,
            pan,
            spatial: true,
            looped: false,
        }
    }

    fn ones(seconds: f64) -> Arc<Clip> {
        Arc::new(Clip {
            samples: vec![0.5; (seconds * f64::from(RATE)) as usize],
            channels: 1,
            rate: RATE,
        })
    }

    #[test]
    fn a_centred_voice_plays_at_its_level_and_ends() {
        let clip = ones(0.01);
        let mut mix = Mix {
            volume: 1.,
            ..Default::default()
        };
        mix.update(vec![voice(Ref::new(1), &clip, 0., 0.)]);
        let mut out = vec![0.; 2 * 1000];
        mix.render(&mut out);
        // Equal power in the middle: 1/√2 a side, as the real client.
        let half = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
        assert!((out[0] - half).abs() < 1e-3 && (out[1] - half).abs() < 1e-3);
        assert_eq!(mix.tracks.len(), 0, "past its end it's gone");
        assert_eq!(out[2 * 999], 0.);
    }

    /// Measured on the real client: a sound with no place in the world
    /// plays a stereo file as it is and a mono one at 1/√2 a side; in the
    /// world a stereo file's sides add up before the pan.
    #[test]
    fn mono_and_stereo_files_mix_like_the_real_client() {
        let stereo = Arc::new(Clip {
            samples: [0.25, 0.25].repeat(100),
            channels: 2,
            rate: RATE,
        });
        let mono = ones(0.01);
        let heard = |clip: &Arc<Clip>, spatial: bool, pan: f32| {
            let mut mix = Mix {
                volume: 1.,
                ..Default::default()
            };
            let mut v = voice(Ref::new(9), clip, 0., pan);
            v.spatial = spatial;
            mix.update(vec![v]);
            let mut out = vec![0.; 2 * 10];
            mix.render(&mut out);
            [out[0], out[1]]
        };
        let near =
            |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
        let half = std::f32::consts::FRAC_1_SQRT_2;
        assert!(near(heard(&stereo, false, 0.), [0.25, 0.25]));
        assert!(near(heard(&mono, false, 0.), [0.5 * half, 0.5 * half]));
        assert!(near(heard(&stereo, true, 1.), [0., 0.5]));
        assert!(near(heard(&mono, true, 1.), [0., 0.5]));
    }

    #[test]
    fn pan_and_mute_and_drift() {
        let clip = ones(1.);
        let sound = Ref::new(2);
        let mut mix = Mix {
            volume: 1.,
            ..Default::default()
        };
        mix.update(vec![voice(sound, &clip, 0., 1.)]);
        let mut out = vec![0.; 2 * 4];
        mix.render(&mut out);
        assert!(
            out[0].abs() < 1e-3 && (out[1] - 0.5).abs() < 1e-3,
            "hard right, all of it on the right: {out:?}"
        );
        mix.update(vec![voice(sound, &clip, 0.05, 1.)]);
        assert!(mix.tracks[&sound].position < 0.01, "small drift kept");
        mix.update(vec![voice(sound, &clip, 0.5, 1.)]);
        assert!(
            (mix.tracks[&sound].position - 0.5).abs() < 1e-9,
            "a seek jumps"
        );
        mix.muted = true;
        mix.render(&mut out);
        assert!(out.iter().all(|s| *s == 0.));
    }

    #[test]
    fn a_sound_first_seen_just_after_it_started_plays_from_its_start() {
        let clip = ones(1.);
        let (fresh, joined) = (Ref::new(3), Ref::new(4));
        let mut mix = Mix {
            volume: 1.,
            ..Default::default()
        };
        mix.update(vec![
            voice(fresh, &clip, 0.1, 0.),
            voice(joined, &clip, 0.4, 0.),
        ]);
        assert_eq!(mix.tracks[&fresh].position, 0.);
        assert_eq!(mix.tracks[&joined].position, 0.4);
    }
}
