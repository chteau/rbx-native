//! The sounds a character makes, worked out from noise and sine waves: steps,
//! a jump, a landing, wind, water. None is modelled on a recording.

use std::f32::consts::TAU;

const RATE: u32 = 32_000;

/// The sound that goes by `name` in our own folder, as a WAV file.
pub(super) fn file(name: &str) -> Option<Vec<u8>> {
    let samples = match name {
        "steps.wav" => steps(),
        "jump.wav" => jump(),
        "land.wav" => land(),
        "get_up.wav" => get_up(),
        "fall.wav" => fall(),
        "swim.wav" => swim(),
        "splash.wav" => splash(),
        "out.wav" => out(),
        _ => return None,
    };
    Some(wav(&samples))
}

/// Which of ours stands in for the file at `path` (lower case).
pub(super) fn instead_of(path: &str) -> Option<&'static str> {
    Some(match path.strip_prefix("sounds/")? {
        "action_footsteps_plastic.mp3" => "steps.wav",
        "action_jump.mp3" => "jump.wav",
        "action_jump_land.mp3" => "land.wav",
        "action_get_up.mp3" => "get_up.wav",
        "action_falling.ogg" | "action_falling.mp3" => "fall.wav",
        "action_swim.mp3" => "swim.wav",
        "impact_water.mp3" => "splash.wav",
        "uuhhh.mp3" => "out.wav",
        _ => return None,
    })
}

/// Noise that is the same every time.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2. - 1.
    }
}

/// Lets through what is below `hz`, gently.
#[derive(Default)]
struct Low(f32);

impl Low {
    fn pass(&mut self, sample: f32, hz: f32) -> f32 {
        let share = 1. - (-TAU * hz / RATE as f32).exp();
        self.0 += (sample - self.0) * share;
        self.0
    }
}

/// Lets through what is between two pitches.
#[derive(Default)]
struct Band {
    top: [Low; 2],
    bottom: Low,
}

impl Band {
    fn pass(&mut self, sample: f32, from: f32, to: f32) -> f32 {
        let once = self.top[0].pass(sample, to);
        let twice = self.top[1].pass(once, to);
        twice - self.bottom.pass(twice, from)
    }
}

fn count(seconds: f32) -> usize {
    (seconds * RATE as f32) as usize
}

/// `seconds` of what `at` says, given the time.
fn make(seconds: f32, mut at: impl FnMut(f32) -> f32) -> Vec<f32> {
    (0..count(seconds))
        .map(|i| at(i as f32 / RATE as f32))
        .collect()
}

/// Up in `rise` seconds, then down by two thirds every `fall`.
fn hit(t: f32, rise: f32, fall: f32) -> f32 {
    match t < rise {
        true => t / rise,
        false => (-(t - rise) / fall).exp(),
    }
}

/// A tone sliding from one pitch to another, dying out on the way.
fn slide(seconds: f32, from: f32, to: f32, fall: f32) -> Vec<f32> {
    let mut phase = 0.;
    make(seconds, |t| {
        let hz = from * (to / from).powf(t / seconds);
        phase += TAU * hz / RATE as f32;
        phase.sin() * hit(t, 0.004, fall)
    })
}

fn add(into: &mut Vec<f32>, from: f32, sound: &[f32], volume: f32) {
    let from = count(from);
    if into.len() < from + sound.len() {
        into.resize(from + sound.len(), 0.);
    }
    for (sum, sample) in into[from..].iter_mut().zip(sound) {
        *sum += sample * volume;
    }
}

/// A shoe on a floor: a dull knock, and the sole's short scrape.
fn step(seed: u32, pitch: f32) -> Vec<f32> {
    let mut sound = slide(0.12, 150. * pitch, 70. * pitch, 0.028);
    let (mut noise, mut band) = (Noise(seed), Band::default());
    let scrape = make(0.09, |t| {
        band.pass(noise.next(), 500., 2600. * pitch) * hit(t, 0.002, 0.014)
    });
    add(&mut sound, 0., &scrape, 1.5);
    sound
}

/// Four steps, none like the last, to be repeated. It is played almost
/// twice as fast as it is written.
fn steps() -> Vec<f32> {
    const APART: f32 = 0.58;
    let mut all = vec![0.; count(APART * 4.)];
    let four = [
        (11, 1., 1.),
        (29, 0.93, 0.86),
        (47, 1.05, 0.95),
        (83, 0.97, 0.88),
    ];
    for (n, (seed, pitch, volume)) in four.into_iter().enumerate() {
        add(
            &mut all,
            n as f32 * APART + 0.02,
            &step(seed, pitch),
            volume,
        );
    }
    loud(all, 0.5)
}

fn jump() -> Vec<f32> {
    let mut sound = slide(0.2, 170., 420., 0.07);
    let (mut noise, mut band) = (Noise(5), Band::default());
    let air = make(0.2, |t| {
        band.pass(noise.next(), 700., 3200.) * hit(t, 0.03, 0.05)
    });
    add(&mut sound, 0., &air, 1.1);
    once(sound, 0.4)
}

fn land() -> Vec<f32> {
    let mut sound = slide(0.24, 120., 48., 0.055);
    add(&mut sound, 0., &step(17, 0.8), 0.7);
    add(&mut sound, 0.035, &step(71, 0.9), 0.35);
    once(sound, 0.6)
}

/// Clothes brushing: two soft swells.
fn get_up() -> Vec<f32> {
    let (mut noise, mut band) = (Noise(23), Band::default());
    let sound = make(0.42, |t| {
        let swell = |at: f32| (-((t - at) / 0.06).powi(2)).exp();
        band.pass(noise.next(), 900., 3600.) * (swell(0.12) + 0.7 * swell(0.28))
    });
    once(sound, 0.3)
}

/// Wind, rising and sinking, to be repeated.
fn fall() -> Vec<f32> {
    const LONG: f32 = 3.;
    let (mut noise, mut band) = (Noise(37), Band::default());
    let wind = make(LONG + JOIN, |t| {
        let gust = 0.5 + 0.5 * (TAU * t / LONG * 2.).sin();
        band.pass(noise.next(), 180., 500. + 700. * gust) * (0.6 + 0.4 * gust)
    });
    loud(round(wind), 0.4)
}

/// Two arm strokes through water, to be repeated.
fn swim() -> Vec<f32> {
    const LONG: f32 = 2.4;
    let (mut noise, mut band) = (Noise(41), Band::default());
    let mut water = make(LONG + JOIN, |t| {
        let stroke = (0.5 - 0.5 * (TAU * t / LONG * 2.).cos()).powi(3);
        band.pass(noise.next(), 250., 500. + 1500. * stroke) * (0.12 + stroke)
    });
    for (at, hz) in [(0.72, 420.), (0.83, 560.), (1.9, 380.), (2.02, 610.)] {
        add(&mut water, at, &bubble(hz), 0.12);
    }
    loud(round(water), 0.4)
}

fn bubble(hz: f32) -> Vec<f32> {
    slide(0.07, hz, hz * 1.9, 0.02)
}

fn splash() -> Vec<f32> {
    let (mut noise, mut band) = (Noise(53), Band::default());
    let mut sound = make(0.9, |t| {
        let top = 900. + 4500. * hit(t, 0.01, 0.16);
        band.pass(noise.next(), 220., top) * hit(t, 0.008, 0.2)
    });
    add(&mut sound, 0., &slide(0.2, 140., 55., 0.05), 0.5);
    for (at, hz) in [(0.16, 380.), (0.27, 520.), (0.36, 450.), (0.5, 640.)] {
        add(&mut sound, at, &bubble(hz), 0.14);
    }
    once(sound, 0.6)
}

/// Out of the game: three soft notes going down.
fn out() -> Vec<f32> {
    let mut sound = Vec::new();
    for (n, hz) in [392., 311.1, 196.].into_iter().enumerate() {
        let mut phase = 0.;
        let long = if n == 2 { 0.34 } else { 0.14 };
        let note = make(long, |t| {
            phase += TAU * hz / RATE as f32;
            let tone = phase.sin() + 0.35 * (phase * 2.).sin() + 0.12 * (phase * 3.).sin();
            tone * hit(t, 0.006, long / 3.)
        });
        add(&mut sound, n as f32 * 0.09, &note, 1.);
    }
    once(sound, 0.45)
}

/// How long the end of a sound that repeats runs over into its start.
const JOIN: f32 = 0.25;

/// Lays the last [`JOIN`] over the start, so the end runs into it unheard.
fn round(mut sound: Vec<f32>) -> Vec<f32> {
    let join = count(JOIN);
    let tail = sound.split_off(sound.len() - join);
    for (i, (start, end)) in sound.iter_mut().zip(tail).enumerate() {
        // Two different stretches of noise: their loudness adds up by
        // squares.
        let at = i as f32 / join as f32;
        *start = *start * at.sqrt() + end * (1. - at).sqrt();
    }
    sound
}

/// A sound that plays once: [`loud`], and faded out at the end so that it
/// doesn't click.
fn once(mut sound: Vec<f32>, peak: f32) -> Vec<f32> {
    let fade = count(0.02);
    for (i, sample) in sound.iter_mut().rev().take(fade).enumerate() {
        *sample *= i as f32 / fade as f32;
    }
    loud(sound, peak)
}

/// The loudest sample at `peak`.
fn loud(mut sound: Vec<f32>, peak: f32) -> Vec<f32> {
    let most = sound.iter().fold(1e-6f32, |most, s| most.max(s.abs()));
    sound.iter_mut().for_each(|s| *s *= peak / most);
    sound
}

fn wav(samples: &[f32]) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    // PCM, one channel.
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    for sample in samples {
        out.extend(((sample.clamp(-1., 1.) * 32767.) as i16).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [&str; 8] = [
        "steps.wav",
        "jump.wav",
        "land.wav",
        "get_up.wav",
        "fall.wav",
        "swim.wav",
        "splash.wav",
        "out.wav",
    ];

    #[test]
    fn every_sound_plays() {
        for name in ALL {
            let clip = rbx_sim::audio::decode(file(name).unwrap());
            assert!(clip.is_ok(), "{name}: {:?}", clip.err());
        }
        assert!(file("oof.wav").is_none());
    }

    #[test]
    fn a_character_makes_only_our_sounds() {
        for path in rbx_sim::character::CHARACTER_SOUND_FILES {
            let ours = instead_of(path).unwrap_or_else(|| panic!("{path} is silent"));
            assert!(file(ours).is_some());
        }
    }

    #[test]
    fn what_repeats_has_no_click_where_it_starts_over() {
        for sound in [steps(), fall(), swim()] {
            let largest = |sound: &[f32]| {
                let pairs = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
                pairs.fold(0f32, f32::max)
            };
            let seam = (sound[0] - sound[sound.len() - 1]).abs();
            assert!(seam <= largest(&sound) + 1e-3);
        }
    }

    #[test]
    fn none_is_louder_than_asked_or_ends_in_a_click() {
        for sound in [jump(), land(), get_up(), splash(), out()] {
            assert!(sound.iter().all(|s| s.abs() <= 0.61));
            assert!(sound[sound.len() - 1].abs() < 0.03);
        }
    }
}
