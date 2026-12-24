//! One `ParticleEmitter2D`'s live particles, kept in the parent's own turned
//! axes so a locked particle follows its parent for free.

use super::super::emitter::{seed_of, PER_EMITTER_CAP};
use super::super::layers::{Clocks, LayerState};
use super::super::rng::Rng;
use super::super::sequence::{eval_color, eval_number_spread};
use super::{FlatFrame, GuiEmitter, Reel};

struct Particle {
    /// Pixels from the parent's centre, along its turned axes.
    position: [f32; 2],
    velocity: [f32; 2],
    age: f32,
    lifetime: f32,
    /// Degrees, before the parent's own turn.
    rotation: f32,
    rot_speed: f32,
    /// Where in its keypoints' envelopes this particle sits, in `[-1, 1]`.
    spread: f32,
    /// The parent as it was at birth, which an unlocked particle keeps.
    born: FlatFrame,
    reel: Reel,
    clocks: Clocks,
}

/// One particle as drawn: its centre on screen, its full width and height,
/// its turn, colour (linear) and opacity, and the flipbook frames it shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FlatParticle {
    pub(crate) center: [f32; 2],
    pub(crate) extent: [f32; 2],
    /// Degrees clockwise.
    pub(crate) rotation: f32,
    pub(crate) color: [f32; 3],
    pub(crate) alpha: f32,
    /// The frame shown, the next one, and how far towards it.
    pub(crate) frames: (u32, u32, f32),
    /// All zero when the emitter has no layers.
    pub(crate) layers: LayerState,
}

/// A particle system's state between frames.
pub(crate) struct FlatSim {
    particles: Vec<Particle>,
    rng: Rng,
    /// Rate-driven particles owed since the last spawn, see the 3D sim's.
    owed: f32,
    /// `Emit` calls not spawned yet: they need the parent's frame.
    pending: u32,
}

impl FlatSim {
    pub(crate) fn new(seed: u64) -> Self {
        FlatSim {
            particles: Vec::new(),
            rng: Rng::new(seed),
            owed: 0.0,
            pending: 0,
        }
    }

    /// Seeded from the emitter's referent, so the same place draws the same
    /// particles run after run.
    pub(crate) fn seeded(referent: rbx_dom::Ref) -> Self {
        Self::new(seed_of(referent.value(), 0))
    }

    /// `Emit(count)`: spawned at the next [`FlatSim::step`].
    pub(crate) fn emit(&mut self, count: u32) {
        self.pending = self.pending.saturating_add(count);
    }

    /// `Clear()`.
    pub(crate) fn clear(&mut self) {
        self.particles.clear();
        self.pending = 0;
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }

    /// Advances by `dt` seconds of wall clock (`TimeScale` is applied here),
    /// then spawns what `Rate` and any `Emit` owe, against `frame`.
    pub(crate) fn step(&mut self, emitter: &GuiEmitter, frame: FlatFrame, dt: f32) {
        let dt = dt.max(0.0) * emitter.time_scale;
        // Measured in Studio: speed halves `Drag` times a second (Drag 2
        // travels half as far as Drag 1, Drag 0.5 twice as far).
        let damping = 0.5f32.powf(dt * emitter.drag);
        for particle in &mut self.particles {
            let scale = particle.born.scale;
            for axis in 0..2 {
                particle.velocity[axis] =
                    particle.velocity[axis] * damping + emitter.acceleration[axis] * scale * dt;
                particle.position[axis] += particle.velocity[axis] * dt;
            }
            particle.rotation += particle.rot_speed * dt;
            if let Some(layers) = &emitter.layers {
                particle
                    .clocks
                    .step(layers, particle.age / particle.lifetime, dt);
            }
            particle.age += dt;
        }
        self.particles
            .retain(|particle| particle.age < particle.lifetime);

        let mut due = std::mem::take(&mut self.pending);
        if emitter.enabled && emitter.rate > 0.0 {
            self.owed += emitter.rate * dt;
            let whole = self.owed.floor();
            self.owed -= whole;
            due = due.saturating_add(whole as u32);
        }
        for _ in 0..due {
            if self.particles.len() >= PER_EMITTER_CAP as usize {
                break;
            }
            self.spawn(emitter, frame);
        }
    }

    fn spawn(&mut self, emitter: &GuiEmitter, frame: FlatFrame) {
        let lifetime = self
            .rng
            .range(emitter.lifetime.0, emitter.lifetime.1)
            .max(0.0);
        let rng = &mut self.rng;
        let fill = match emitter.bounding_box {
            true => 1.0,
            false => 0.0,
        };
        let position = [0, 1].map(|axis| {
            let extent = frame.size[axis];
            let area = extent * (emitter.spread[axis] + fill);
            emitter.offset[axis] * extent + rng.range(-0.5, 0.5) * area
        });
        let angle =
            (emitter.angle + rng.range(-emitter.spread_angle, emitter.spread_angle)).to_radians();
        let speed = rng.range(emitter.speed.0, emitter.speed.1) * frame.scale;
        let particle = Particle {
            position,
            velocity: [angle.sin() * speed, -angle.cos() * speed],
            age: 0.0,
            lifetime,
            rotation: rng.range(emitter.rotation.0, emitter.rotation.1),
            rot_speed: rng.range(emitter.rot_speed.0, emitter.rot_speed.1),
            spread: rng.range(-1.0, 1.0),
            born: frame,
            reel: emitter.flipbook.reel(rng),
            clocks: emitter
                .layers
                .as_deref()
                .map_or_else(Clocks::default, |layers| Clocks::spawn(layers, rng)),
        };
        if lifetime > 0.0 {
            self.particles.push(particle);
        }
    }

    /// Every live particle as drawn, oldest first, against `frame`, the
    /// parent where it is now.
    pub(crate) fn particles<'a>(
        &'a self,
        emitter: &'a GuiEmitter,
        frame: FlatFrame,
    ) -> impl Iterator<Item = FlatParticle> + 'a {
        self.particles.iter().map(move |particle| {
            let t = particle.age / particle.lifetime;
            let parent = match emitter.locked {
                true => frame,
                false => particle.born,
            };
            let size = eval_number_spread(&emitter.size, t, particle.spread).max(0.0)
                * 2.0
                * particle.born.scale;
            let squash = eval_number_spread(&emitter.squash, t, particle.spread);
            FlatParticle {
                center: parent.to_screen(particle.position),
                extent: [size * 2f32.powf(-squash), size * 2f32.powf(squash)],
                rotation: particle.rotation + parent.rotation,
                color: eval_color(&emitter.color, t),
                alpha: 1.0
                    - eval_number_spread(&emitter.transparency, t, -particle.spread)
                        .clamp(0.0, 1.0),
                frames: emitter
                    .flipbook
                    .at(&particle.reel, particle.age, particle.lifetime),
                layers: emitter
                    .layers
                    .as_deref()
                    .map_or_else(LayerState::default, |layers| {
                        LayerState::at(layers, &particle.clocks, t, particle.spread)
                    }),
            }
        })
    }
}
