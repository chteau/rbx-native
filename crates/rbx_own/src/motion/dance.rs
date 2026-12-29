//! Three dances of two bars each at 120 beats a minute. Their variants keep
//! the same steps and change the arms, so one runs into another without a
//! break in the feet.

use std::f32::consts::TAU;

use glam::Vec3;

use super::curve::{round, wave};
use super::face;
use super::pose::{on, side, Arm, Leg, Pose, LEFT, RIGHT};
use crate::character::rig;

pub const DANCE: f32 = 4.;
const BEATS: f32 = 8.;

/// Down on every beat, quick to drop and slower to rise.
fn bounce(beat: f32) -> f32 {
    let u = beat.rem_euclid(1.);
    round(&[(0.02, 1.), (0.5, 0.)], 1., u)
}

fn foot(i: usize, x: f32, z: f32, up: f32) -> Leg {
    Leg::Planted {
        ankle: on(i, [rig::ANKLE[0], rig::ANKLE[1], rig::ANKLE[2]]) + Vec3::new(x, up, z),
        pitch: -1.6 * up,
        out: 0.16,
    }
}

fn joy(pose: &mut Pose, beat: f32) {
    let bar = wave(beat / 8., 0.3);
    face::smile(pose, 0.7 + 0.2 * bar, 0.45 + 0.45 * bar.max(0.));
    pose.face.push(("JawDrop", 0.25 + 0.2 * bar));
}

/// Side to side: step out, close with a tap, the shoulders answering.
pub fn two_step(variant: usize) -> impl Fn(f32) -> Pose {
    move |t| {
        let beat = t / DANCE * BEATS;
        let long = 4.;
        let track = |keys: &[(f32, f32)]| round(keys, long, beat);
        let drop = bounce(beat);
        const FAR: f32 = 0.42;
        // Right on one, close on two, left on three, close on four.
        let right = track(&[(0., FAR), (2.1, FAR), (3., 0.), (3.4, 0.)]) - 0.5 * FAR;
        let left = track(&[(0.1, 0.), (1., FAR), (1.4, FAR), (2., 0.)]) - 0.5 * FAR;
        let hop = |at: f32| {
            let u = (beat - at).rem_euclid(long);
            if u < 0.7 {
                (u / 0.7 * TAU / 2.).sin()
            } else {
                0.
            }
        };
        let sway = track(&[(0.15, 0.75), (1., 1.), (2.15, -0.75), (3., -1.)]);
        let late = round(
            &[(0.15, 0.75), (1., 1.), (2.15, -0.75), (3., -1.)],
            long,
            beat - 0.3,
        );
        let mut pose = Pose {
            hips: Vec3::new(0.24 * sway, -0.1 - 0.09 * drop, 0.03 * drop),
            pelvis: Vec3::new(-0.05, 0.12 * sway, 0.09 * sway),
            chest: Vec3::new(-0.05 - 0.06 * drop, -0.22 * late, -0.17 * late),
            head: Vec3::new(0.04 + 0.1 * bounce(beat - 0.12), 0.12 * late, 0.12 * late),
            ..Pose::default()
        };
        pose.legs[RIGHT] = foot(RIGHT, right, 0., 0.13 * (hop(2.3).max(hop(3.35))));
        pose.legs[LEFT] = foot(LEFT, left, 0., 0.13 * (hop(0.3).max(hop(1.35))));
        for i in [RIGHT, LEFT] {
            let s = side(i);
            pose.arms[i] = match variant {
                0 => Arm {
                    swing: 0.35 + 0.45 * late * s,
                    out: 0.12 + 0.1 * drop,
                    twist: 0.55,
                    elbow: 1.35 + 0.3 * late * s - 0.15 * drop,
                    wrist: 0.,
                    wave: 0.25 * drop,
                },
                1 => Arm {
                    // Hands up, swaying together.
                    swing: 0.35,
                    out: 2.05 + 0.32 * late * s,
                    twist: -1.3,
                    elbow: 0.75 - 0.3 * late * s + 0.12 * drop,
                    wrist: 0.25 * sway * s,
                    wave: 0.,
                },
                _ => {
                    // A clap on every other beat.
                    let clap = round(&[(0., 0.), (1., 1.)], 2., beat);
                    Arm {
                        swing: 0.62 + 0.1 * drop,
                        out: 0.5 - 0.52 * clap,
                        twist: 0.62 + 0.18 * clap,
                        elbow: 1.35 + 0.06 * clap,
                        wrist: -0.25 * clap,
                        wave: 0.,
                    }
                }
            };
        }
        joy(&mut pose, beat);
        pose
    }
}

/// Bouncing in place, a knee up on every beat and the arms pumping.
pub fn knees_up(variant: usize) -> impl Fn(f32) -> Pose {
    move |t| {
        let beat = t / DANCE * BEATS;
        let hop = 1. - bounce(beat + 0.08);
        // +1 when the right knee is up.
        let turn = round(&[(0.3, 1.), (0.7, 1.), (1.3, -1.), (1.7, -1.)], 2., beat);
        let late = round(
            &[(0.3, 1.), (0.7, 1.), (1.3, -1.), (1.7, -1.)],
            2.,
            beat - 0.18,
        );
        let bar = wave(beat / 8., 0.);
        let mut pose = Pose {
            hips: Vec3::new(-0.13 * turn, -0.15 + 0.13 * hop, 0.05),
            pelvis: Vec3::new(-0.1, 0.16 * turn, 0.07 * turn),
            chest: Vec3::new(-0.12 + 0.12 * hop, -0.34 * late, -0.07 * late),
            head: Vec3::new(0.14 - 0.1 * hop, 0.2 * late + 0.12 * bar, 0.05 * late),
            ..Pose::default()
        };
        for i in [RIGHT, LEFT] {
            let s = side(i);
            let knee = (turn * s).max(0.);
            pose.legs[i] = foot(i, -0.03 * s, -0.1 - 0.28 * knee, 0.62 * knee);
            if let Leg::Planted { pitch, .. } = &mut pose.legs[i] {
                *pitch = -0.45 * knee;
            }
            let own = late * s;
            pose.arms[i] = match variant {
                0 => Arm {
                    swing: 0.55 - 0.75 * own,
                    out: 0.02,
                    twist: 0.35,
                    elbow: 1.55 - 0.25 * own,
                    wrist: 0.,
                    wave: 0.2 * own,
                },
                1 => Arm {
                    // Fists punch the sky in turn.
                    swing: 2.15 - 0.55 * own,
                    out: 0.15,
                    twist: -0.2,
                    elbow: 1.05 + 0.85 * own,
                    wrist: 0.,
                    wave: 0.,
                },
                _ => Arm {
                    // Rolling one forearm over the other.
                    swing: 0.72 + 0.22 * (beat * TAU + s).sin(),
                    out: 0.12,
                    twist: 0.95,
                    elbow: 1.5 + 0.28 * (beat * TAU + s * 1.57).cos(),
                    wrist: 0.1,
                    wave: 0.,
                },
            };
        }
        joy(&mut pose, beat);
        pose
    }
}

/// Hips in a circle while a wave goes through the arms.
pub fn body_wave(variant: usize) -> impl Fn(f32) -> Pose {
    move |t| {
        let beat = t / DANCE * BEATS;
        let lap = beat / 4.;
        let around = |late: f32| wave(lap, late);
        let drop = bounce(beat);
        let mut pose = Pose {
            hips: Vec3::new(0.2 * around(0.), -0.13 - 0.05 * drop, 0.13 * around(0.25)),
            pelvis: Vec3::new(
                -0.05 - 0.13 * around(0.25),
                0.1 * around(0.1),
                0.1 * around(0.),
            ),
            chest: Vec3::new(
                0.17 * around(0.32),
                -0.12 * around(0.12),
                -0.18 * around(0.07),
            ),
            head: Vec3::new(-0.09 * around(0.4), 0.1 * around(0.2), 0.12 * around(0.15)),
            ..Pose::default()
        };
        let heel = |i: usize| (around(0.05) * -side(i)).max(0.);
        for i in [RIGHT, LEFT] {
            let s = side(i);
            pose.legs[i] = foot(i, 0.1 * s, 0., 0.11 * heel(i));
            if let Leg::Planted { pitch, ankle, .. } = &mut pose.legs[i] {
                // The heel leaves the floor, the ball of the foot stays.
                *pitch = -0.3 * heel(i);
                ankle.z -= 0.1 * heel(i);
            }
            // The wave comes in at the left hand and leaves by the right.
            let from = |joint: f32| {
                let along = if i == LEFT { 3. - joint } else { 3. + joint };
                wave(beat / 2., 0.1 * along)
            };
            pose.arms[i] = match variant {
                0 => Arm {
                    swing: 0.2,
                    out: 1.42 + 0.3 * from(0.),
                    twist: -1.5,
                    elbow: 0.32 - 0.5 * from(1.),
                    wrist: 0.,
                    wave: 0.45 * from(2.),
                },
                1 => Arm {
                    // Swimming on dry land.
                    swing: 1.35 + 0.35 * around(0.25 * s),
                    out: 0.35 + 0.35 * around(0.2),
                    twist: 0.2,
                    elbow: 0.7 + 0.4 * around(0.4 + 0.25 * s),
                    wrist: 0.,
                    wave: 0.35 * around(0.6),
                },
                _ => Arm {
                    // One hand behind the head, the other out.
                    swing: if i == RIGHT { 0.5 } else { 0.1 },
                    out: if i == RIGHT {
                        2.2
                    } else {
                        1.0 + 0.25 * from(0.)
                    },
                    twist: if i == RIGHT { -1.1 } else { -1.2 },
                    elbow: if i == RIGHT {
                        2.1
                    } else {
                        0.45 + 0.3 * from(1.)
                    },
                    wrist: 0.,
                    wave: 0.2 * from(2.),
                },
            };
        }
        joy(&mut pose, beat);
        pose
    }
}
