//! One-off gestures: what an arm does with a tool, and the emotes.

use glam::Vec3;

use super::curve::{during, through, wave};
use super::face;
use super::pose::{side, Arm, Leg, Pose, LEFT, RIGHT};

pub const HOLD: f32 = 2.;

/// The hand level and forward, as tools' grips are made for, the elbow
/// easy. `t` only breathes.
pub fn hold(t: f32) -> Pose {
    let breath = wave(t / HOLD, 0.3);
    let mut pose = Pose::default();
    pose.arms[RIGHT] = held(0.62 + 0.012 * breath);
    pose
}

fn held(elbow: f32) -> Arm {
    Arm {
        swing: std::f32::consts::FRAC_PI_2 - elbow,
        out: -0.06,
        twist: 0.,
        elbow,
        wrist: 0.,
        wave: 0.,
    }
}

pub const SLASH: f32 = 0.44;

/// Up and back, then down across.
pub fn slash(t: f32) -> Pose {
    let mut pose = hold(0.);
    let key = |a: [f32; 5]| {
        let times = [0., 0.12, 0.2, 0.27, SLASH];
        through(&std::array::from_fn::<_, 5, _>(|i| (times[i], a[i])), t)
    };
    let rest = pose.arms[RIGHT];
    pose.arms[RIGHT] = Arm {
        swing: key([rest.swing, 2.35, 1.2, 0.35, rest.swing]),
        out: key([rest.out, 0.35, -0.1, -0.35, rest.out]),
        twist: key([0., -0.35, 0.2, 0.5, 0.]),
        elbow: key([rest.elbow, 1.15, 0.3, 0.25, rest.elbow]),
        wrist: 0.,
        // The hand lags behind on the way down.
        wave: key([0., 0.5, 0.35, -0.55, 0.]),
    };
    pose.chest = Vec3::new(
        key([0., 0.1, -0.08, -0.14, 0.]),
        key([0., -0.3, 0.12, 0.3, 0.]),
        0.,
    );
    pose
}

pub const LUNGE: f32 = 0.6;

/// Drawn back, then thrust out and held a moment.
pub fn lunge(t: f32) -> Pose {
    let mut pose = hold(0.);
    let key = |a: [f32; 5]| {
        let times = [0., 0.12, 0.22, 0.42, LUNGE];
        through(&std::array::from_fn::<_, 5, _>(|i| (times[i], a[i])), t)
    };
    let rest = pose.arms[RIGHT];
    pose.arms[RIGHT] = Arm {
        swing: key([rest.swing, -0.35, 1.5, 1.48, rest.swing]),
        elbow: key([rest.elbow, 1.9, 0.08, 0.1, rest.elbow]),
        out: key([rest.out, 0.05, -0.14, -0.14, rest.out]),
        ..rest
    };
    pose.chest = Vec3::new(
        key([0., 0.03, -0.16, -0.15, 0.]),
        key([0., -0.25, 0.42, 0.4, 0.]),
        0.,
    );
    pose
}

/// The easy stance every emote leaves from and comes back to.
fn stance() -> Pose {
    super::stand::idle(0.)
}

fn arm(pose: &mut Pose, i: usize, to: Arm, by: f32) {
    let from = pose.arms[i];
    let mix = |a: f32, b: f32| super::curve::mix(a, b, by);
    pose.arms[i] = Arm {
        swing: mix(from.swing, to.swing),
        out: mix(from.out, to.out),
        twist: mix(from.twist, to.twist),
        elbow: mix(from.elbow, to.elbow),
        wrist: mix(from.wrist, to.wrist),
        wave: mix(from.wave, to.wave),
    };
}

pub const WAVE: f32 = 2.5;

/// A big hello, the whole body leaning into it.
pub fn hello(t: f32) -> Pose {
    let mut pose = stance();
    let up = through(
        &[
            (0., 0.),
            (0.12, -0.08),
            (0.45, 1.06),
            (0.6, 1.),
            (1.95, 1.),
            (2.4, 0.),
        ],
        t,
    );
    let late = during(0.12, 2.35, 0.4, t);
    let shake = during(0.4, 2.05, 0.25, t) * ((t - 0.45) * 13.5).sin();
    let shaken = during(0.4, 2.05, 0.25, t) * ((t - 0.52) * 13.5).sin();
    let waving = Arm {
        swing: 0.12,
        out: 1.62 + 0.07 * shake,
        twist: -1.45,
        elbow: 1.32 + 0.34 * shake,
        wrist: 0.22 * shaken,
        wave: 0.,
    };
    arm(&mut pose, RIGHT, waving, up);
    pose.arms[LEFT].out += 0.1 * late;
    pose.arms[LEFT].elbow += 0.12 * late;
    pose.hips.x -= 0.09 * late;
    pose.pelvis.z -= 0.05 * late;
    pose.chest.z += 0.13 * late + 0.015 * shaken;
    pose.chest.y += 0.08 * late;
    pose.head.z -= 0.15 * late;
    pose.head.x += 0.05 * late;
    face::smile(&mut pose, late, 0.45 * late);
    pose
}

pub const POINT: f32 = 1.9;

/// Winds up, throws the arm out and leans after it.
pub fn point(t: f32) -> Pose {
    let mut pose = stance();
    let wind = during(0., 0.42, 0.2, t);
    let out = through(
        &[(0.2, 0.), (0.4, 1.05), (0.52, 1.), (1.4, 1.), (1.82, 0.)],
        t,
    );
    let drawn = Arm {
        swing: -0.45,
        out: 0.1,
        twist: 0.2,
        elbow: 1.7,
        wrist: 0.,
        wave: 0.,
    };
    arm(&mut pose, RIGHT, drawn, wind * (1. - out).max(0.));
    let thrown = Arm {
        swing: 1.6,
        out: -0.1,
        twist: 0.1,
        elbow: 0.03,
        wrist: 0.,
        wave: 0.05,
    };
    arm(&mut pose, RIGHT, thrown, out);
    // The other hand on the hip.
    let hip = Arm {
        swing: -0.35,
        out: 0.72,
        twist: 0.95,
        elbow: 1.75,
        wrist: 0.2,
        wave: 0.,
    };
    arm(&mut pose, LEFT, hip, during(0.15, 1.75, 0.35, t));
    pose.pelvis.y += -0.08 * wind + 0.12 * out;
    pose.chest.y += -0.28 * wind + 0.3 * out;
    pose.head.y -= -0.3 * wind + 0.4 * out;
    pose.chest.x -= 0.1 * out;
    pose.head.x += 0.08 * out;
    pose.hips.z -= 0.1 * out - 0.05 * wind;
    pose.hips.y -= 0.05 * out;
    let look = during(0.25, 1.7, 0.2, t);
    pose.face.extend([
        ("LeftBrowLowerer", 0.55 * look),
        ("RightOuterBrowRaiser", 0.7 * look),
        ("RightInnerBrowRaiser", 0.4 * look),
        ("RightLipCornerPuller", 0.7 * look),
    ]);
    pose
}

pub const CHEER: f32 = 2.6;

/// Two jumps, the first the bigger one, fists in the air.
pub fn cheer(t: f32) -> Pose {
    let mut pose = stance();
    // Crouch, leave the ground, land softly, again.
    let hop = |from: f32, long: f32, high: f32| {
        let u = ((t - from) / long).clamp(0., 1.);
        4. * high * u * (1. - u)
    };
    let high = hop(0.34, 0.56, 0.95) + hop(1.18, 0.44, 0.6);
    let crouch = through(
        &[
            (0., 0.),
            (0.24, 1.),
            (0.35, -0.1),
            (0.9, -0.1),
            (1.02, 0.9),
            (1.19, -0.1),
            (1.62, -0.1),
            (1.76, 0.8),
            (2.1, 0.),
        ],
        t,
    );
    let up = through(
        &[
            (0.1, 0.),
            (0.24, -0.25),
            (0.42, 1.08),
            (0.6, 1.),
            (1.95, 1.),
            (2.5, 0.),
        ],
        t,
    );
    let pump = during(0.5, 2.05, 0.2, t) * ((t - 0.62) * 15.).sin();
    pose.hips.y += high - 0.3 * crouch;
    pose.hips.z += 0.1 * crouch.max(0.);
    pose.chest.x += 0.14 * up.max(0.) - 0.32 * crouch;
    pose.pelvis.x -= 0.12 * crouch;
    pose.head.x += 0.16 * up.max(0.) + 0.2 * crouch;
    for i in [RIGHT, LEFT] {
        let s = side(i);
        let raised = Arm {
            swing: 2.6 + 0.12 * pump * s,
            out: 0.32,
            twist: -0.3,
            elbow: 0.45 - 0.3 * pump * s,
            wrist: 0.,
            wave: 0.2 * pump * s,
        };
        arm(&mut pose, i, raised, up);
        if let Leg::Planted { ankle, pitch, .. } = &mut pose.legs[i] {
            // Heels come up behind in the air, toes last off the ground.
            let air = (high / 0.5).clamp(0., 1.);
            let kick = if i == LEFT { 0.34 } else { 0.2 };
            ankle.y += high + kick * air * 0.8;
            ankle.z += kick * air;
            *pitch = -0.7 * air;
        }
    }
    let joy = during(0.2, 2.5, 0.25, t);
    face::smile(&mut pose, joy, joy);
    pose.face.push(("JawDrop", 0.85 * during(0.3, 2.3, 0.2, t)));
    pose
}

pub const LAUGH: f32 = 2.9;

/// Bent over holding the belly, then back up for more.
pub fn laugh(t: f32) -> Pose {
    let mut pose = stance();
    let on_it = during(0., 2.85, 0.4, t);
    let bent = through(
        &[
            (0., 0.),
            (0.18, -0.35),
            (0.65, 1.),
            (1.4, 0.75),
            (1.95, -0.45),
            (2.3, -0.35),
            (2.9, 0.),
        ],
        t,
    );
    let ha = during(0.25, 2.6, 0.3, t) * (t * std::f32::consts::TAU * 4.6).sin();
    pose.chest.x += -0.42 * bent + 0.045 * ha;
    pose.pelvis.x += -0.16 * bent;
    pose.hips.z += 0.12 * bent;
    pose.hips.y += -0.09 * bent.max(0.) + 0.012 * ha;
    pose.head.x += 0.2 * bent - 0.05 * ha + 0.16 * (-bent).max(0.);
    pose.head.z += 0.08 * (t * 3.1).sin() * on_it;
    for i in [RIGHT, LEFT] {
        let hug = Arm {
            swing: 0.4 + 0.03 * ha,
            out: 0.02 + 0.03 * ha,
            twist: 1.15,
            elbow: 1.3 - if i == LEFT { 0.14 } else { 0. },
            wrist: 0.1,
            wave: 0.,
        };
        arm(&mut pose, i, hug, on_it);
    }
    face::smile(&mut pose, on_it, on_it);
    pose.face.push(("JawDrop", on_it * (0.72 + 0.2 * ha)));
    pose.face.push(("LeftInnerBrowRaiser", 0.5 * on_it));
    pose.face.push(("RightInnerBrowRaiser", 0.5 * on_it));
    pose
}
