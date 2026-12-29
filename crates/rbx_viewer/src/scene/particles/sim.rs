//! Advances one emitter's particles by a time step, and prepares them for
//! rendering. Pure CPU state, no GPU handle anywhere in this file, so the
//! renderer only ever reads [`Simulation::particles`] once a frame.

use glam::{Mat4, Quat, Vec2, Vec3};

use super::emitter::Emitter;
use super::flipbook::Reel;
use super::layers::{Clocks, LayerState};
use super::rng::Rng;
use super::sequence::{eval_number_spread, written_color};
use super::shape::side_of;

/// A fixed step used only to pre-warm an emitter to its steady state before the
/// first real frame (see [`Simulation::prewarm`]). Small enough that spawning
/// and drag both stay stable, and a clean 1/60 s keeps it exactly `dt`-sized
/// for a 60 Hz window.
const PREWARM_STEP: f32 = 1.0 / 60.0;

/// The most steps an emitter coming back into view is caught up in: four
/// seconds of them as fine as any frame's, longer ones a little coarser.
const MOST_CAUGHT_UP: f32 = 240.0;

struct Particle {
    position: Vec3,
    velocity: Vec3,
    age: f32,
    lifetime: f32,
    rotation: f32,
    rot_speed: f32,
    /// Where in its keypoints' envelopes this particle sits, in `[-1, 1]`.
    spread: f32,
    clocks: Clocks,
    reel: Reel,
}

/// One alive particle, resolved to whatever the renderer needs to draw it,
/// everything except the emitter-wide constants (texture, light emission,
/// z-offset), which the renderer already has one copy of per emitter.
pub(crate) struct RenderParticle {
    pub(crate) position: Vec3,
    /// Full width and height, in studs.
    pub(crate) extent: Vec2,
    pub(crate) velocity: Vec3,
    pub(crate) rotation: f32,
    pub(crate) color: [f32; 3],
    pub(crate) alpha: f32,
    /// The flipbook frame shown, the next one, and how far towards it.
    pub(crate) frames: (u32, u32, f32),
    /// All zero when the emitter has no layers.
    pub(crate) layers: LayerState,
}

/// One emitter's live particles and its own spawn clock.
pub(crate) struct Simulation {
    particles: Vec<Particle>,
    rng: Rng,
    /// Fractional particles owed since the last spawn: `Rate` is continuous but
    /// particles are not, so the remainder carries over instead of rounding it
    /// away every step (which would silently slow down a low-rate emitter).
    owed: f32,
    parent: Following,
    /// The time that went by unseen since the last step.
    missed: f32,
    /// For how long the emitter has been where and what it is. Once that is
    /// a particle's life, none is left from before.
    settled: f32,
}

/// Longest a parent is taken to keep moving after it was last seen to: past
/// it, it has stopped rather than waited for the game's next step.
const STILL_AFTER: f32 = 0.1;

/// The parent as the last step saw it: what a `LockedToPart` particle rides
/// on, and how fast the parent goes for `VelocityInheritance`. Worked out
/// from where it is drawn, as a tween or a script moves an anchored part
/// that has no velocity of its own.
#[derive(Default)]
struct Following {
    pose: Option<Mat4>,
    since: f32,
    velocity: Vec3,
}

impl Following {
    /// The parent is at `pose` now, `dt` later. The move it made since, if
    /// it made one.
    fn step(&mut self, pose: Mat4, dt: f32) -> Option<Mat4> {
        self.since += dt;
        let was = self.pose.replace(pose)?;
        if was == pose {
            if self.since > STILL_AFTER {
                self.velocity = Vec3::ZERO;
            }
            return None;
        }
        self.velocity = (pose.w_axis - was.w_axis).truncate() / self.since;
        self.since = 0.0;
        Some(pose * was.inverse())
    }
}

impl Simulation {
    pub(crate) fn new(seed: u64) -> Self {
        Simulation {
            particles: Vec::new(),
            rng: Rng::new(seed),
            owed: 0.0,
            parent: Following::default(),
            missed: 0.0,
            settled: 0.0,
        }
    }

    /// `dt` goes by. An emitter out of view (`seen` says whether its
    /// [`Emitter::reach`] is in it) only takes note of it, and is caught up
    /// once it is looked at: a map is full of torches nobody sees. One that
    /// moves goes on, its particles are left all along its way.
    pub(crate) fn pass(&mut self, emitter: &Emitter, dt: f32, seen: bool) {
        let rests = self.parent.pose == Some(emitter.pose) && self.settled >= emitter.lifetime.1;
        if !seen && rests {
            self.missed += dt.max(0.0);
            return;
        }
        self.catch_up(emitter);
        self.step(emitter, dt);
    }

    /// Whether it is out of view and not up to date.
    pub(crate) fn is_behind(&self) -> bool {
        self.missed > 0.0
    }

    /// Makes good the time that went by unseen. Nothing older than a
    /// particle's life is still in the air, so no more than that is run.
    pub(crate) fn catch_up(&mut self, emitter: &Emitter) {
        let missed = std::mem::take(&mut self.missed);
        if missed <= 0.0 {
            return;
        }
        let life = emitter.lifetime.1.max(0.0);
        if missed >= life {
            self.particles.clear();
            // What a full emitter had put off would all come out at once.
            self.owed = self.owed.fract();
        }
        let span = missed.min(life);
        let steps = (span / PREWARM_STEP).ceil().clamp(1.0, MOST_CAUGHT_UP);
        for _ in 0..steps as u32 {
            self.step(emitter, span / steps);
        }
    }

    /// The emitter was `before` until now, and is something else from here
    /// on: the time it missed was spent as it was.
    pub(crate) fn changed(&mut self, before: &Emitter) {
        self.catch_up(before);
        self.settled = 0.0;
    }

    /// Runs enough fixed `dt` steps to reach the steady state a continuously
    /// running emitter settles into, every particle a spawn could have
    /// produced since t=0 that has not yet expired. `Lifetime.1` (the longest a
    /// particle can live) is exactly that long: anything spawned before now
    /// minus that has already expired, whatever spawned after is already
    /// covered by a shorter run.
    pub(crate) fn prewarm(&mut self, emitter: &Emitter) {
        let seconds = emitter.lifetime.1.max(0.0);
        let steps = (seconds / PREWARM_STEP).ceil().max(0.0) as u32;
        for _ in 0..steps {
            self.step(emitter, PREWARM_STEP);
        }
    }

    /// Advances every alive particle by `dt`, drops the ones that expired, then
    /// spawns whatever the emitter owes for this step.
    pub(crate) fn step(&mut self, emitter: &Emitter, dt: f32) {
        if dt <= 0.0 {
            return;
        }

        self.settled = match self.parent.pose {
            Some(was) if was != emitter.pose => 0.0,
            _ => self.settled + dt,
        };
        let moved = self
            .parent
            .step(emitter.pose, dt)
            .filter(|_| emitter.manner.locked);
        // Measured in Studio: speed halves `Drag` times a second, so Drag 5
        // stops a particle five times sooner than Drag 1.
        let kept = 0.5f32.powf(dt * emitter.drag);
        let wind = emitter.manner.wind;
        for particle in &mut self.particles {
            if let Some(moved) = moved {
                particle.position = moved.transform_point3(particle.position);
                particle.velocity = moved.transform_vector3(particle.velocity);
            }
            particle.velocity =
                (particle.velocity - wind) * kept + wind + emitter.acceleration * dt;
            particle.position += particle.velocity * dt;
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

        if emitter.rate <= 0.0 || emitter.cap == 0 {
            return;
        }
        self.owed += emitter.rate * dt;
        while self.owed >= 1.0 && (self.particles.len() as u32) < emitter.cap {
            self.owed -= 1.0;
            let count = self.particles.len();
            self.spawn(emitter);
            // Born along the step, not all at its end: a slow frame would
            // send them out in waves otherwise.
            if let Some(particle) = self.particles.get_mut(count) {
                let since = (self.owed / emitter.rate).min(dt);
                particle.position += particle.velocity * since;
                particle.rotation += particle.rot_speed * since;
                particle.age = since.min(particle.lifetime * 0.99);
            }
        }
    }

    /// `ParticleEmitter:Emit(count)`: that many at once, up to the
    /// per-emitter ceiling.
    pub(crate) fn burst(&mut self, emitter: &Emitter, count: u32) {
        let room = super::emitter::PER_EMITTER_CAP.saturating_sub(self.particles.len() as u32);
        for _ in 0..count.min(room) {
            self.spawn(emitter);
        }
    }

    /// `ParticleEmitter:Clear()`.
    pub(crate) fn clear(&mut self) {
        self.particles.clear();
    }

    fn spawn(&mut self, emitter: &Emitter) {
        let (local, way) = emitter.manner.shape.sample(&mut self.rng);
        let position = emitter.volume.transform_point3(local);

        let direction = spread_direction(
            emitter.pose.transform_vector3(way),
            emitter
                .pose
                .transform_vector3(side_of(emitter.manner.shape.axis)),
            self.rng
                .range(-emitter.spread_degrees.0, emitter.spread_degrees.0),
            self.rng
                .range(-emitter.spread_degrees.1, emitter.spread_degrees.1),
        );
        let speed = self.rng.range(emitter.speed.0, emitter.speed.1);
        let lifetime = self
            .rng
            .range(emitter.lifetime.0, emitter.lifetime.1)
            .max(0.0);
        if lifetime <= 0.0 {
            return;
        }

        self.particles.push(Particle {
            position,
            velocity: direction * speed + self.parent.velocity * emitter.manner.inheritance,
            age: 0.0,
            lifetime,
            rotation: self
                .rng
                .range(emitter.rotation_degrees.0, emitter.rotation_degrees.1)
                .to_radians(),
            rot_speed: self
                .rng
                .range(emitter.rot_speed_degrees.0, emitter.rot_speed_degrees.1)
                .to_radians(),
            spread: self.rng.range(-1.0, 1.0),
            clocks: emitter
                .layers
                .as_deref()
                .map_or_else(Clocks::default, |layers| {
                    Clocks::spawn(layers, &mut self.rng)
                }),
            reel: match emitter.manner.flipbook.frames() > 1 {
                true => emitter.manner.flipbook.reel(&mut self.rng),
                false => Reel::default(),
            },
        });
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.particles.len()
    }

    /// Snapshots every alive particle's current appearance, reading `Size`,
    /// `Transparency` and `Color` at its own age-over-lifetime fraction.
    ///
    /// One spread serves both envelopes, in opposite directions: measured in
    /// Studio, a particle that comes out larger also comes out more opaque,
    /// every time, so the engine draws one number per particle and applies it
    /// to opacity rather than to `Transparency` itself.
    pub(crate) fn particles<'a>(
        &'a self,
        emitter: &'a Emitter,
    ) -> impl Iterator<Item = RenderParticle> + 'a {
        self.particles.iter().map(move |particle| {
            let t = particle.age / particle.lifetime;
            let size = eval_number_spread(&emitter.size, t, particle.spread).max(0.0);
            let squash = eval_number_spread(&emitter.manner.squash, t, particle.spread);
            RenderParticle {
                position: particle.position,
                extent: Vec2::new(size * 2f32.powf(-squash), size * 2f32.powf(squash)),
                velocity: particle.velocity,
                rotation: particle.rotation,
                color: written_color(&emitter.color, t),
                alpha: 1.0
                    - eval_number_spread(&emitter.transparency, t, -particle.spread)
                        .clamp(0.0, 1.0),
                frames: emitter
                    .manner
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

/// `way` turned by `SpreadAngle`: X degrees about `side`, Y about the axis
/// square to both, as measured in Studio on emitters facing up, sideways and
/// forward.
fn spread_direction(way: Vec3, side: Vec3, about_side: f32, about_other: f32) -> Vec3 {
    if about_side == 0.0 && about_other == 0.0 {
        return way;
    }
    // A shape can send a particle along `side` itself.
    let other = side.cross(way).try_normalize();
    let tilt = Quat::from_axis_angle(side, about_side.to_radians())
        * other.map_or(Quat::IDENTITY, |other| {
            Quat::from_axis_angle(other, about_other.to_radians())
        });
    tilt * way
}

#[cfg(test)]
#[path = "sim/tests.rs"]
mod tests;
