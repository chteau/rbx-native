//! Play (local)'s sound: one stereo stream on the default output, mixing
//! the voices the viewed peer's sim hears (`Simulation::voices`). The sim
//! keeps each sound's clock; the mix follows it, resampling by
//! `PlaybackSpeed`, and jumps only when the two drift apart (a seek, a
//! restart). The Audio API's graph arrives already rendered
//! (`Simulation::take_audio`) and plays as it comes. Silent, and never
//! playing ahead, while the run is paused or the editor isn't playing. No
//! output device: nothing is heard and nothing fails.

use std::sync::{Arc, Mutex};

use rbx_sim::audio::Voice;
use rbx_sim::mix::{Mix, RATE};

use crate::audio::{self, Source};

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
                mix.queue(graph);
            } else {
                mix.clear_queue();
            }
        }
    }

    pub(crate) fn set_volume(&self, volume: f32) {
        if let Ok(mut mix) = self.mix.lock() {
            mix.volume = volume.clamp(0., 1.);
        }
    }
}
