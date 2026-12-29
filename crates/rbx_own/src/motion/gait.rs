//! Walking and running. The feet lead: each one is on the ground for part of
//! the lap, going back exactly as fast as the character goes forward, rolls
//! from heel to toe, and flies ahead again. The rest of the body answers.

use glam::Vec3;

use super::curve::{cubic, mix, step, through, wave};
use super::pose::{on, Leg, Pose, LEFT, RIGHT};
use crate::character::rig;

pub struct Gait {
    /// Seconds for both steps.
    pub lap: f32,
    /// Studs a second it is made for.
    pub speed: f32,
    /// The part of a lap a foot spends on the ground.
    planted: f32,
    /// How far behind the hips the middle of a step is.
    behind: f32,
    /// Toes up on landing, and heel up on leaving.
    land: f32,
    leave: f32,
    /// How high the ankle goes on its way ahead.
    lift: f32,
    /// How low the hips are carried, and how much they bounce.
    drop: f32,
    bounce: f32,
    lean: f32,
    twist: f32,
    /// Arms: middle, reach either way, bend.
    carry: f32,
    reach: f32,
    elbow: f32,
}

/// Made for the speeds the `Animate` script plays them at.
pub const WALK: Gait = Gait {
    lap: 0.56,
    speed: 12.,
    planted: 0.31,
    behind: 0.17,
    land: 0.3,
    leave: 0.75,
    lift: 0.42,
    drop: 0.13,
    bounce: 0.06,
    lean: 0.1,
    twist: 0.13,
    carry: 0.05,
    reach: 0.52,
    elbow: 0.62,
};
pub const RUN: Gait = Gait {
    lap: 0.56,
    speed: 18.,
    planted: 0.205,
    behind: 0.22,
    land: 0.12,
    leave: 0.95,
    lift: 0.75,
    drop: 0.17,
    bounce: 0.13,
    lean: 0.24,
    twist: 0.2,
    carry: 0.1,
    reach: 0.95,
    elbow: 1.45,
};

/// Heel and ball of the foot, from the ankle, as (height, depth).
const HEEL: (f32, f32) = (-rig::ANKLE[1], 0.24);
const BALL: (f32, f32) = (-rig::ANKLE[1], -0.42);

impl Gait {
    /// How long a foot rests on the ground, in seconds.
    #[cfg(test)]
    pub fn contact(&self) -> f32 {
        self.planted * self.lap
    }

    /// The pitch of a foot `s` of the way through its time on the ground.
    fn roll(&self, s: f32) -> f32 {
        self.land * (1. - step(0., 0.28, s)) - self.leave * step(0.5, 1.12, s)
    }

    /// Ankle height and depth, and pitch, of a foot on the ground.
    fn stance(&self, s: f32) -> (f32, f32, f32) {
        let ground = self.speed * self.lap * self.planted * (s - 0.5) + self.behind;
        let pitch = self.roll(s);
        // The foot turns on whichever end of it touches.
        let (h, d) = if pitch > 0. { HEEL } else { BALL };
        let (sin, cos) = pitch.sin_cos();
        // Where the ankle is, from that end, once turned.
        let up = -h * cos + d * sin;
        let back = -h * sin - d * cos;
        (up, ground + d + back, pitch)
    }

    /// Ankle height and depth, and pitch, `lap` of the way since landing.
    pub fn foot(&self, lap: f32) -> (f32, f32, f32) {
        let lap = lap.rem_euclid(1.);
        let down = self.planted;
        if lap < down {
            return self.stance(lap / down);
        }
        let u = (lap - down) / (1. - down);
        let (off, land) = (self.stance(1.), self.stance(0.));
        // Speeds at the ends, per whole flight.
        const E: f32 = 0.02;
        let stretch = (1. - down) / down / E;
        let (near, soon) = (self.stance(1. - E), self.stance(E));
        let z = cubic(
            (0., off.1),
            (off.1 - near.1) * stretch,
            (1., land.1),
            (soon.1 - land.1) * stretch * 0.8,
            u,
        );
        let top = rig::ANKLE[1] + self.lift;
        let y = through(
            &[
                (0., off.0),
                (0.32, top),
                (0.72, mix(top, land.0, 0.62)),
                (1., land.0),
            ],
            u,
        );
        let pitch = through(
            &[
                (0., off.2),
                (0.2, off.2 - 0.35),
                (0.72, self.land * 0.8),
                (1., land.2),
            ],
            u,
        );
        (y, z, pitch)
    }

    /// The whole body `lap` of the way since the right foot landed.
    pub fn pose(&self, lap: f32) -> Pose {
        // Lowest in the middle of each step, highest between them.
        let low = self.planted * 0.5;
        let up = -(2. * std::f32::consts::TAU * (lap - low - 0.015)).cos();
        // +1 with the right leg ahead; and with the weight on it.
        let ahead = wave(lap, 0.);
        let over = wave(lap, low);
        let mut pose = Pose {
            hips: Vec3::new(0.045 * over, -self.drop + self.bounce * up, 0.02 * up),
            pelvis: Vec3::new(-self.lean * 0.45, self.twist * ahead, 0.05 * over),
            chest: Vec3::new(
                -self.lean * 0.55 - 0.03 * up,
                -self.twist * 2.3 * wave(lap, 0.02),
                -0.075 * over,
            ),
            // Eyes stay on the way ahead.
            head: Vec3::new(
                self.lean * 0.85 + 0.05 * wave(2. * lap, 2. * low + 0.15),
                self.twist * 1.3 * wave(lap, 0.02),
                0.02 * over,
            ),
            ..Pose::default()
        };
        for i in [RIGHT, LEFT] {
            let own = if i == RIGHT { lap } else { lap + 0.5 };
            let (y, z, pitch) = self.foot(own);
            let ankle = on(i, [rig::ANKLE[0] * 0.8, y, z + rig::ANKLE[2]]);
            pose.legs[i] = Leg::Planted {
                ankle,
                pitch,
                out: 0.06,
            };
            // The arm goes against its leg; each joint a little after the
            // one it hangs from.
            let arm = &mut pose.arms[i];
            let ahead = |late: f32| wave(own, 0.5 + late);
            arm.swing = self.carry + self.reach * ahead(0.03);
            arm.out = -0.12 + 0.05 * ahead(0.03);
            arm.twist = 0.25 + 0.3 * ahead(0.05).max(0.);
            arm.elbow = self.elbow * (1. + 0.38 * ahead(0.11));
            arm.wrist = 0.12 - 0.12 * ahead(0.2);
            arm.wave = 0.1 - 0.2 * ahead(0.2);
        }
        pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lowest point of a foot on the ground goes back as fast as the
    /// character goes forward, and touches the ground all along.
    #[test]
    fn a_planted_foot_does_not_slide() {
        for gait in [&WALK, &RUN] {
            let part = |s: f32| {
                let (up, back, pitch) = gait.stance(s);
                let end = |(h, d): (f32, f32)| {
                    let (sin, cos) = pitch.sin_cos();
                    (up + h * cos - d * sin, back + h * sin + d * cos)
                };
                (end(HEEL), end(BALL), pitch)
            };
            for k in 0..100 {
                let (s, next) = (k as f32 / 100., (k + 1) as f32 / 100.);
                let (heel, ball, pitch) = part(s);
                assert!(heel.0.min(ball.0).abs() < 1e-3);
                let (heel2, ball2, _) = part(next);
                let moved = if pitch > 0. {
                    heel2.1 - heel.1
                } else {
                    ball2.1 - ball.1
                };
                let should = gait.speed * gait.contact() * 0.01;
                assert!(
                    (moved - should).abs() < 0.02 * should,
                    "{moved} for {should}"
                );
            }
        }
    }
}
