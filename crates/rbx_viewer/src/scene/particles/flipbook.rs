//! A particle's texture as a grid of frames: `FlipbookLayout` and the rest
//! of the `Flipbook` properties, the same on a `ParticleEmitter` and a
//! `ParticleEmitter2D`.

use rbx_dom::Variant;

use super::rng::Rng;
use crate::scene::props::{bool_or, int_or, number_range_or, Properties};

/// `ParticleFlipbookMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlipbookMode {
    Loop,
    OneShot,
    PingPong,
    Random,
}

/// How a particle's texture is cut into frames and played.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Flipbook {
    pub(crate) columns: u32,
    pub(crate) rows: u32,
    pub(crate) mode: FlipbookMode,
    /// Frames per second, drawn per particle from the range.
    pub(crate) framerate: (f32, f32),
    pub(crate) start_random: bool,
    pub(crate) blend_frames: bool,
}

/// What one particle drew at birth to play its [`Flipbook`] by.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Reel {
    pub(crate) framerate: f32,
    pub(crate) first_frame: f32,
    pub(crate) seed: u64,
}

impl Flipbook {
    /// The whole texture as one frame.
    pub(crate) const STILL: Flipbook = Flipbook {
        columns: 1,
        rows: 1,
        mode: FlipbookMode::Loop,
        framerate: (1.0, 1.0),
        start_random: false,
        blend_frames: true,
    };

    pub(super) fn read(properties: &Properties) -> Self {
        let ordinal = |key| match properties.get(key) {
            Some(&Variant::Enum(value)) => value,
            _ => 0,
        };
        let (columns, rows) = match ordinal("FlipbookLayout") {
            1 => (2, 2),
            2 => (4, 4),
            3 => (8, 8),
            4 => (
                int_or(properties, "FlipbookSizeX", 1).max(1) as u32,
                int_or(properties, "FlipbookSizeY", 1).max(1) as u32,
            ),
            _ => (1, 1),
        };
        Flipbook {
            columns,
            rows,
            mode: match ordinal("FlipbookMode") {
                1 => FlipbookMode::OneShot,
                2 => FlipbookMode::PingPong,
                3 => FlipbookMode::Random,
                _ => FlipbookMode::Loop,
            },
            framerate: number_range_or(properties, "FlipbookFramerate", (1.0, 1.0)),
            start_random: bool_or(properties, "FlipbookStartRandom", false),
            blend_frames: bool_or(properties, "FlipbookBlendFrames", true),
        }
    }

    pub(crate) fn frames(&self) -> u32 {
        self.columns * self.rows
    }

    pub(super) fn reel(&self, rng: &mut Rng) -> Reel {
        Reel {
            framerate: rng.range(self.framerate.0, self.framerate.1).max(0.0),
            first_frame: match self.start_random {
                true => rng.range(0.0, self.frames() as f32).floor(),
                false => 0.0,
            },
            seed: (rng.range(0.0, 1.0) * u32::MAX as f32) as u64,
        }
    }

    /// Which frame a particle shows, the one after it, and how far between
    /// the two it is. Measured in Studio: `Loop` and `PingPong` play at the
    /// particle's own framerate from its first frame, `OneShot` spreads
    /// every frame over the particle's life whatever the framerate, and
    /// `Random` jumps to a random frame at each tick.
    pub(super) fn at(&self, reel: &Reel, age: f32, lifetime: f32) -> (u32, u32, f32) {
        let count = self.frames();
        if count <= 1 {
            return (0, 0, 0.0);
        }
        let played = reel.first_frame + age * reel.framerate;
        let (current, next, between) = match self.mode {
            FlipbookMode::Loop => {
                let at = played.floor() as u64;
                (at % count as u64, (at + 1) % count as u64, played.fract())
            }
            FlipbookMode::OneShot => {
                let last = (count - 1) as f32;
                let at = (reel.first_frame + age / lifetime * count as f32).clamp(0.0, last);
                let current = at.floor();
                (
                    current as u64,
                    (current + 1.0).min(last) as u64,
                    at - current,
                )
            }
            FlipbookMode::PingPong => {
                let period = 2 * (count as u64 - 1);
                let bounce = |step: u64| {
                    let step = step % period;
                    match step < count as u64 {
                        true => step,
                        false => period - step,
                    }
                };
                let at = played.floor() as u64;
                (bounce(at), bounce(at + 1), played.fract())
            }
            FlipbookMode::Random => {
                let at = played.floor() as u64;
                let pick = |step: u64| {
                    Rng::new(reel.seed ^ step.wrapping_mul(0x9E37_79B9_7F4A_7C15))
                        .range(0.0, count as f32)
                        .min(count as f32 - 1.0) as u64
                };
                (pick(at), pick(at + 1), played.fract())
            }
        };
        let between = match self.blend_frames {
            true => between,
            false => 0.0,
        };
        (current as u32, next as u32, between)
    }

    /// Where `frame` starts in the texture and how much of it a frame is.
    pub(crate) fn cell(&self, frame: u32) -> ([f32; 2], [f32; 2]) {
        let size = [1.0 / self.columns as f32, 1.0 / self.rows as f32];
        let (column, row) = (frame % self.columns, frame / self.columns);
        ([column as f32 * size[0], row as f32 * size[1]], size)
    }
}
