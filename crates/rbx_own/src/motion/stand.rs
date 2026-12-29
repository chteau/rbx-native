//! Standing around, sitting, and what holds the character up besides its
//! feet: air, a ladder, water.

use std::f32::consts::{PI, TAU};

use glam::Vec3;

use super::curve::{during, round, step, through, wave};
use super::pose::{on, side, Arm, Leg, Pose, LEFT, RIGHT};
use crate::character::rig;

/// Breathing, the weight slowly going from one leg to the other.
fn at_ease(lap: f32, breaths: f32) -> Pose {
    let breath = wave(lap * breaths, 0.35);
    let late = wave(lap * breaths, 0.42);
    let sway = round(
        &[(0.05, -1.), (0.38, -0.8), (0.55, 1.), (0.88, 0.8)],
        1.,
        lap,
    );
    let mut pose = Pose {
        hips: Vec3::new(
            0.055 * sway,
            -0.012 + 0.006 * breath - 0.01 * sway.abs(),
            0.,
        ),
        pelvis: Vec3::new(0.015, 0.03 * sway, 0.035 * sway),
        chest: Vec3::new(0.02 + 0.022 * breath, -0.035 * sway, -0.055 * sway),
        head: Vec3::new(-0.03 - 0.018 * late, 0.03 * sway, 0.03 * sway),
        ..Pose::default()
    };
    for i in [RIGHT, LEFT] {
        let s = side(i);
        pose.arms[i] = Arm {
            swing: 0.03 - 0.02 * breath + 0.015 * sway * s,
            out: -0.1 + 0.022 * breath - 0.02 * sway * s,
            twist: 0.3,
            elbow: 0.27 + 0.03 * late,
            wrist: 0.1,
            wave: -0.05 + 0.03 * late,
        };
        let forward = if i == LEFT { -0.07 } else { 0.05 };
        pose.legs[i] = Leg::Planted {
            ankle: on(
                i,
                [rig::ANKLE[0] + 0.03, rig::ANKLE[1], rig::ANKLE[2] + forward],
            ),
            pitch: 0.,
            out: 0.13,
        };
    }
    pose
}

pub const IDLE: f32 = 6.;

pub fn idle(t: f32) -> Pose {
    at_ease(t / IDLE, 2.)
}

pub const LOOK_AROUND: f32 = 7.5;

/// Has a look left and right, then rocks up on the toes.
pub fn look_around(t: f32) -> Pose {
    let mut pose = at_ease(t / LOOK_AROUND, 3.);
    let look = |late: f32| {
        let keys = [
            (0.5, 0.),
            (0.95, 0.72),
            (1.9, 0.62),
            (2.5, -0.7),
            (3.7, -0.62),
            (4.25, 0.),
        ];
        through(&keys, t - late)
    };
    pose.head.y += look(0.) * 0.78;
    pose.head.x += 0.1 * during(0.6, 1.3, 0.3, t) + 0.1 * during(2., 2.9, 0.4, t);
    pose.head.z += -0.08 * look(0.05);
    pose.chest.y += look(0.12) * 0.3;
    pose.pelvis.y += look(0.2) * 0.1;
    let toes = during(5., 6.4, 0.45, t);
    let settle = during(4.75, 5.15, 0.2, t) + 0.7 * during(6.25, 6.75, 0.22, t);
    pose.hips.y += 0.16 * toes - 0.05 * settle;
    pose.hips.z -= 0.06 * toes;
    pose.chest.x += 0.07 * toes - 0.05 * settle;
    for i in [RIGHT, LEFT] {
        let arm = &mut pose.arms[i];
        arm.swing += -0.35 * toes + 0.12 * settle;
        arm.out += 0.12 * toes;
        arm.elbow += -0.12 * toes + 0.1 * settle;
        if let Leg::Planted { ankle, pitch, .. } = &mut pose.legs[i] {
            // Up on the ball of the foot, which stays where it is.
            let up = 0.42 * toes;
            let (sin, cos) = up.sin_cos();
            ankle.y += 0.42 * sin - rig::ANKLE[1] * (1. - cos);
            ankle.z -= 0.42 * (1. - cos) + rig::ANKLE[1] * sin;
            *pitch -= up;
        }
    }
    pose
}

pub const JUMP: f32 = 0.5;

/// Off the ground in one push, arms thrown up, a knee coming up after.
pub fn jump(t: f32) -> Pose {
    let up = step(0., 0.16, t);
    let tuck = step(0.12, 0.42, t);
    let mut pose = Pose {
        hips: Vec3::new(0., 0.05 * up - 0.02 * tuck, 0.),
        pelvis: Vec3::new(-0.16 + 0.12 * up, 0.1 * up, 0.),
        chest: Vec3::new(-0.16 + 0.3 * up - 0.12 * tuck, -0.12 * up, 0.),
        head: Vec3::new(0.12 + 0.12 * up - 0.12 * tuck, 0.04 * up, 0.),
        ..Pose::default()
    };
    let swing = through(&[(0., -0.5), (0.14, 2.35), (0.24, 2.6), (0.5, 2.25)], t);
    let elbow = through(&[(0., 0.7), (0.1, 1.2), (0.24, 0.3), (0.5, 0.55)], t);
    for i in [RIGHT, LEFT] {
        let less = if i == RIGHT { 0. } else { 0.25 };
        pose.arms[i] = Arm {
            swing: swing - less * up,
            out: -0.1 + 0.35 * up,
            twist: 0.2,
            elbow: elbow + less * 0.8,
            wrist: 0.1,
            wave: 0.3 * up - 0.5 * tuck,
        };
    }
    let leg = |swing, knee, ankle| Leg::Free {
        swing,
        out: 0.02,
        twist: 0.05,
        knee,
        ankle,
    };
    pose.legs = [
        leg(
            0.35 - 0.6 * up + 0.12 * tuck,
            0.8 - 0.72 * up + 0.5 * tuck,
            0.35 - 0.95 * up + 0.2 * tuck,
        ),
        leg(
            0.5 - 0.1 * up + 0.65 * tuck,
            0.95 - 0.35 * up + 0.7 * tuck,
            0.35 - 0.7 * up + 0.2 * tuck,
        ),
    ];
    pose
}

pub const FALL: f32 = 0.9;

/// Arms out for balance, legs feeling for the ground.
pub fn fall(t: f32) -> Pose {
    let lap = t / FALL;
    let mut pose = Pose {
        hips: Vec3::new(0., 0.02 * wave(lap, 0.), 0.),
        pelvis: Vec3::new(-0.06, 0.08, 0.02 * wave(lap, 0.25)),
        chest: Vec3::new(-0.08 + 0.02 * wave(lap, 0.1), -0.1, -0.03 * wave(lap, 0.25)),
        head: Vec3::new(-0.16, 0.02, 0.),
        ..Pose::default()
    };
    for i in [RIGHT, LEFT] {
        let own = if i == RIGHT { lap } else { lap + 0.42 };
        pose.arms[i] = Arm {
            swing: 0.35 + 0.2 * wave(own, 0.25),
            out: 1.5 + 0.2 * wave(own, 0.),
            twist: -0.7,
            elbow: 0.55 + 0.15 * wave(own, 0.12),
            wrist: -0.15,
            wave: 0.2 * wave(own, 0.2),
        };
    }
    let kick = 0.09 * wave(lap, 0.);
    pose.legs = [
        Leg::Free {
            swing: -0.12 - kick,
            out: 0.1,
            twist: 0.1,
            knee: 0.6 + kick,
            ankle: -0.35,
        },
        Leg::Free {
            swing: 0.62 + kick,
            out: 0.1,
            twist: 0.1,
            knee: 1.0 - kick,
            ankle: -0.15,
        },
    ];
    pose
}

pub const SIT: f32 = 4.;

pub fn sit(t: f32) -> Pose {
    let breath = wave(t / SIT, 0.3);
    let mut pose = Pose {
        pelvis: Vec3::new(0.05, 0., 0.),
        chest: Vec3::new(-0.04 + 0.02 * breath, 0., 0.),
        head: Vec3::new(-0.03 - 0.015 * breath, 0., 0.),
        ..Pose::default()
    };
    for i in [RIGHT, LEFT] {
        // Hands on the thighs.
        pose.arms[i] = Arm {
            swing: 0.12 - 0.015 * breath,
            out: 0.02 + 0.015 * breath,
            twist: 0.35,
            elbow: 1.12,
            wrist: 0.,
            wave: -0.25,
        };
        pose.legs[i] = Leg::Free {
            swing: 1.52,
            out: 0.08,
            twist: 0.,
            knee: 1.5,
            ankle: 0.03,
        };
    }
    pose
}

pub const CLIMB: f32 = 0.8;
/// Studs a second a climb is made for.
pub const CLIMB_SPEED: f32 = 5.;

/// Hand over hand, the opposite foot stepping up with each.
pub fn climb(t: f32) -> Pose {
    let lap = t / CLIMB;
    // A hold comes down past the body as fast as the body goes up.
    let hold = |lap: f32, low: f32, held: f32, off: f32| {
        let lap = lap.rem_euclid(1.);
        let travel = CLIMB_SPEED * CLIMB;
        if lap < held {
            return (low + travel * (held - lap), 0.);
        }
        let u = (lap - held) / (1. - held);
        let high = low + travel * held;
        let flight = travel * (1. - held);
        let y = super::curve::cubic((0., low), -flight, (1., high), -flight, u);
        (y, off * (u * PI).sin())
    };
    let pull = wave(lap, 0.2);
    let mut pose = Pose {
        hips: Vec3::new(0.05 * pull, 0.03 * wave(2. * lap, 0.6), 0.06),
        pelvis: Vec3::new(-0.05, 0.1 * pull, 0.07 * pull),
        chest: Vec3::new(-0.03, -0.12 * pull, -0.13 * pull),
        head: Vec3::new(0.32, 0.05 * pull, 0.05 * pull),
        ..Pose::default()
    };
    for i in [RIGHT, LEFT] {
        let own = if i == RIGHT { lap } else { lap + 0.5 };
        let (y, off) = hold(own, 3.4, 0.42, 0.16);
        pose.hands[i] = Some(on(i, [0.58, y, -0.78 + off]));
        pose.arms[i].wave = 0.3;
        let (y, off) = hold(own + 0.5, rig::ANKLE[1] - 0.02, 0.3, 0.2);
        pose.legs[i] = Leg::Planted {
            ankle: on(i, [0.42, y, -0.32 + off]),
            pitch: 0.12 - 0.5 * off,
            out: 0.12,
        };
    }
    pose
}

pub const SWIM: f32 = 1.1;

/// A front crawl.
pub fn swim(t: f32) -> Pose {
    let lap = t / SWIM;
    let roll = wave(lap, 0.02);
    let mut pose = Pose {
        hips: Vec3::new(0., 0.75 + 0.03 * wave(2. * lap, 0.3), 0.55),
        pelvis: Vec3::new(-1.36, 0., 0.),
        chest: Vec3::new(0.12, 0.38 * roll, 0.),
        head: Vec3::new(0.85, -0.3 * roll, 0.),
        ..Pose::default()
    };
    // Turning about the length of a body that lies down.
    pose.pelvis.z = 0.;
    for i in [RIGHT, LEFT] {
        let own = if i == RIGHT { lap } else { lap + 0.5 };
        let own = own.rem_euclid(1.);
        // Under the water slowly, over it quickly.
        let swing =
            PI * 0.98 - TAU * through(&[(0., 0.), (0.18, 0.05), (0.62, 0.56), (1., 1.)], own);
        let over = during(0.58, 1., 0.18, own);
        pose.arms[i] = Arm {
            swing,
            out: -0.05 + 0.4 * over,
            twist: 0.2,
            elbow: 0.12 + 0.75 * during(0.15, 0.6, 0.18, own) + 1.05 * over,
            wrist: 0.,
            wave: -0.1,
        };
        let kick = |late: f32| wave(3. * lap + if i == RIGHT { 0. } else { 0.5 }, late);
        pose.legs[i] = Leg::Free {
            swing: -0.02 + 0.24 * kick(0.),
            out: 0.02,
            twist: -0.1,
            knee: 0.24 + 0.2 * kick(0.2),
            ankle: -0.75 - 0.15 * kick(0.3),
        };
    }
    pose
}

pub const TREAD: f32 = 2.;

/// Treading water.
pub fn swim_idle(t: f32) -> Pose {
    let lap = t / TREAD;
    let mut pose = Pose {
        hips: Vec3::new(0.03 * wave(lap, 0.2), 0.06 * wave(2. * lap, 0.1), 0.05),
        pelvis: Vec3::new(-0.2, 0.05 * wave(lap, 0.), 0.),
        chest: Vec3::new(
            -0.05 + 0.03 * wave(2. * lap, 0.2),
            -0.07 * wave(lap, 0.),
            0.,
        ),
        head: Vec3::new(0.24, 0.02 * wave(lap, 0.), 0.),
        ..Pose::default()
    };
    for i in [RIGHT, LEFT] {
        let scull = |late: f32| wave(2. * lap, late);
        pose.arms[i] = Arm {
            swing: 0.75 + 0.18 * scull(0.25),
            out: 0.7 + 0.32 * scull(0.),
            twist: 0.35 * scull(0.2),
            elbow: 0.65 - 0.2 * scull(0.1),
            wrist: 0.2 * scull(0.25),
            wave: -0.3,
        };
        let own = if i == RIGHT { lap } else { lap + 0.5 };
        pose.legs[i] = Leg::Free {
            swing: 0.55 + 0.38 * wave(own, 0.),
            out: 0.2,
            twist: 0.15,
            knee: 0.95 + 0.5 * wave(own, 0.17),
            ankle: -0.3 - 0.25 * wave(own, 0.35),
        };
    }
    pose
}
