//! The sculpture: each piece of the character as one closed shape, in the
//! rest pose of [`crate::rig`]. Right-hand limbs only; the left ones are
//! mirrored.

use glam::{Vec2, Vec3};

use crate::rig;
use crate::sdf::*;

pub fn at(p: rig::V3) -> Vec3 {
    Vec3::from(p)
}

/// Where the ribbed band at the vest's bottom ends.
pub const HEM: f32 = 2.17;

/// A sleeveless hooded vest, over the whole torso.
pub fn vest(p: Vec3) -> f32 {
    let q = Vec3::new(p.x.abs(), p.y, p.z);
    let wide = curve(
        &[
            (1.94, 0.75),
            (2.02, 0.79),
            (2.13, 0.79),
            (2.25, 0.85),
            (2.5, 0.84),
            (2.9, 0.815),
            (3.3, 0.83),
            (3.6, 0.83),
            (3.8, 0.72),
            (3.95, 0.5),
            (4.06, 0.3),
        ],
        p.y,
    );
    let deep = curve(
        &[
            (1.94, 0.40),
            (2.02, 0.445),
            (2.13, 0.45),
            (2.25, 0.51),
            (2.6, 0.515),
            (3.2, 0.5),
            (3.6, 0.47),
            (3.8, 0.4),
            (3.95, 0.33),
            (4.06, 0.26),
        ],
        p.y,
    );
    let lean = curve(&[(2., 0.), (2.7, -0.015), (3.3, -0.01), (3.9, 0.03)], p.y);
    let mut d = oval(Vec2::new(p.x, p.z - lean), Vec2::new(wide, deep), 2.7);
    d = meet(d, (p.y - 3.0).abs() - 1.04, 0.07);
    let yoke = limb(
        q,
        Vec3::new(0.25, 3.72, 0.02),
        at(rig::SHOULDER) + Vec3::new(-0.16, 0., 0.),
        0.29,
        0.315,
    );
    let yoke = meet(yoke, q.x - rig::SHOULDER[0] + 0.1, 0.05);
    d = blend(d, yoke, 0.12);
    // The rolled edge of the armhole.
    let shoulder = at(rig::SHOULDER) + Vec3::new(-0.09, -0.02, 0.);
    let tilt = Vec3::new(1., -0.12, 0.).normalize();
    let r = q - shoulder;
    let off = r.dot(tilt);
    let around = Vec2::new((r - tilt * off).length() - 0.32, off).length() - 0.05;
    d = blend(d, around, 0.05);
    // The hood: a soft roll around the neck, open at the front, and the bag
    // that hangs behind, its opening a fold under the roll.
    let back = smooth(-0.45, 0.45, p.z);
    let bag = egg(p, Vec3::new(0., 3.66, 0.42), Vec3::new(0.5, 0.42, 0.19));
    let point = egg(p, Vec3::new(0., 3.42, 0.45), Vec3::new(0.24, 0.24, 0.15));
    d = blend(d, blend(bag, point, 0.14), 0.05);
    let roll_at = Vec3::new(0., 3.94 + 0.15 * back, 0.07);
    let roll = ring(q, roll_at, Vec2::new(0.43, 0.4), 0.105 + 0.06 * back);
    let gap = limb(
        q,
        Vec3::new(0., 3.6, -0.5),
        Vec3::new(0., 4.2, -0.36),
        0.02,
        0.13,
    );
    d = blend(d, cut(roll, gap, 0.08), 0.045);
    // The zip's groove.
    let groove = Vec2::new(q.x, p.z + deep - lean).length() - 0.022;
    match p.y > 1.9 && p.y < 3.9 && p.z < 0. {
        true => cut(d, groove, 0.03),
        false => d,
    }
}

/// Everything below the vest: trousers down to the ankles, both legs.
pub fn trousers(p: Vec3) -> f32 {
    let q = Vec3::new(p.x.abs(), p.y, p.z);
    let leg = trouser_leg(q);
    let hips = egg(p, Vec3::new(0., 2.0, 0.), Vec3::new(0.68, 0.3, 0.4));
    blend(leg, hips, 0.12)
}

fn trouser_leg(q: Vec3) -> f32 {
    let (hip, knee, ankle) = (at(rig::HIP), at(rig::KNEE), at(rig::ANKLE));
    let thigh = limb(q, hip + Vec3::Y * 0.02, knee, 0.35, 0.295);
    let hem = Vec3::new(ankle.x, 0.56, 0.035);
    let shin = limb(q, knee, hem, 0.3, 0.262);
    let mut d = blend(thigh, shin, 0.12);
    // The cloth gathers over the ribbed cuff.
    d = blend(d, ring(q, hem, Vec2::splat(0.2), 0.075), 0.12);
    let cuff = pebble(
        q,
        Vec3::new(ankle.x, 0.43, 0.05),
        Vec3::new(0.225, 0.12, 0.225),
        2.6,
    );
    blend(d, cuff, 0.03)
}

/// A chunky trainer with its sock.
pub fn shoe(p: Vec3) -> f32 {
    let ankle = at(rig::ANKLE);
    let x = p.x - ankle.x;
    // Narrow at the heel, wide at the toes, turned out a little.
    let z = p.z + 0.12;
    let bend = 0.035 * smooth(0.2, -0.55, z);
    let wide = curve(
        &[(-0.6, 0.235), (-0.3, 0.27), (0.05, 0.235), (0.45, 0.215)],
        z,
    );
    let flat = |grow: f32| {
        let long = 0.545 + grow;
        oval(Vec2::new(x - bend, z), Vec2::new(wide + grow, long), 2.9)
    };
    // The toe of the sole curls up.
    let lift = 0.05 * smooth(-0.3, -0.7, z) + 0.02 * smooth(0.25, 0.5, z);
    let sole = meet(flat(0.012), (p.y - 0.075 - lift * 0.5).abs() - 0.075, 0.05);
    let sole = meet(sole, lift - p.y, 0.04);
    let toe = egg(
        p,
        Vec3::new(ankle.x + bend, 0.15, -0.38),
        Vec3::new(0.255, 0.19, 0.285),
    );
    let heel = egg(
        p,
        Vec3::new(ankle.x, 0.21, 0.13),
        Vec3::new(0.225, 0.235, 0.26),
    );
    let tongue = limb(
        p,
        Vec3::new(ankle.x + 0.02, 0.2, -0.3),
        Vec3::new(ankle.x, 0.4, -0.02),
        0.16,
        0.17,
    );
    let upper = blend(blend(toe, heel, 0.16), tongue, 0.14);
    let upper = meet(upper, flat(-0.008), 0.05);
    let upper = meet(upper, p.y - 0.415 + 0.12 * (p.z - 0.05), 0.05);
    // The step where the upper meets the sole, and the toe cap's edge.
    let mut d = blend(upper, sole, 0.02);
    let mouth = ring(
        p,
        Vec3::new(ankle.x, 0.4, 0.07),
        Vec2::new(0.185, 0.2),
        0.045,
    );
    d = blend(d, mouth, 0.04);
    let sock = limb(
        p,
        Vec3::new(ankle.x, 0.3, 0.06),
        Vec3::new(ankle.x, 0.55, 0.055),
        0.17,
        0.165,
    );
    blend(d, sock, 0.015)
}

/// Where the T-shirt's sleeve ends on the way down the arm.
pub const SLEEVE: f32 = 0.47;

/// Along the upper arm from the shoulder, in studs.
pub fn down_the_arm(p: Vec3) -> f32 {
    let along = (at(rig::ELBOW) - at(rig::SHOULDER)).normalize();
    (p - at(rig::SHOULDER)).dot(along)
}

pub fn arm(p: Vec3) -> f32 {
    let (shoulder, elbow, wrist) = (at(rig::SHOULDER), at(rig::ELBOW), at(rig::WRIST));
    let upper = limb(p, shoulder, elbow, 0.21, 0.175);
    let belly = elbow.lerp(wrist, 0.3) + Vec3::new(0.012, 0., 0.01);
    let fore = blend(
        limb(p, elbow, belly, 0.172, 0.182),
        limb(p, belly, wrist, 0.182, 0.128),
        0.08,
    );
    let mut d = blend(upper, fore, 0.06);
    let along = (elbow - shoulder).normalize();
    let t = down_the_arm(p);
    // The sleeve hangs away from the arm at its end.
    let sleeve = limb(p, shoulder, shoulder + along * 0.62, 0.285, 0.272);
    let sleeve = meet(sleeve, t - SLEEVE, 0.035);
    let hollow = limb(
        p,
        shoulder + along * (SLEEVE - 0.03),
        shoulder + along * 0.8,
        0.228,
        0.228,
    );
    let sleeve = cut(sleeve, hollow, 0.03);
    d = blend(d, sleeve, 0.012);
    blend(d, hand(p), 0.07)
}

/// A mitten-sized hand: a palm, a thumb forward and three round fingers,
/// loosely curled in.
fn hand(p: Vec3) -> f32 {
    const BIG: f32 = 1.12;
    palm_and_fingers((p - at(rig::WRIST)) / BIG) * BIG
}

fn palm_and_fingers(q: Vec3) -> f32 {
    // Down the hand, and across it from the front.
    let mut d = pebble(
        q,
        Vec3::new(0.022, -0.185, -0.012),
        Vec3::new(0.098, 0.165, 0.158),
        2.6,
    );
    for (i, z) in [-0.108f32, 0., 0.104].into_iter().enumerate() {
        let long = [0.0, -0.022, 0.012][i];
        let root = Vec3::new(0.026, -0.29, z * 0.98);
        let knuckle = root + Vec3::new(0.012, -0.095, z * 0.06);
        let tip = knuckle + Vec3::new(-0.05, -0.085 + long, -z * 0.05);
        let finger = blend(
            limb(q, root, knuckle, 0.064, 0.062),
            limb(q, knuckle, tip, 0.062, 0.055),
            0.02,
        );
        d = blend(d, finger, 0.028);
    }
    let base = Vec3::new(-0.005, -0.13, -0.12);
    let joint = Vec3::new(-0.03, -0.225, -0.205);
    let thumb = blend(
        limb(q, base, joint, 0.068, 0.06),
        limb(
            q,
            joint,
            joint + Vec3::new(-0.012, -0.085, -0.004),
            0.06,
            0.052,
        ),
        0.03,
    );
    blend(d, thumb, 0.045)
}

pub const HEAD: Vec3 = Vec3::new(0., 4.63, 0.);

/// The skull alone, what hair and face lie on.
pub fn skull(p: Vec3) -> f32 {
    let q = p - HEAD;
    // Cheeks low and full, a narrower crown and chin.
    let narrow = curve(
        &[
            (-0.56, 0.72),
            (-0.4, 0.9),
            (-0.2, 1.),
            (0.1, 0.99),
            (0.35, 0.95),
            (0.56, 0.9),
        ],
        q.y,
    );
    let chin = 0.05 * smooth(-0.15, -0.5, q.y);
    let s = Vec3::new(
        q.x / narrow,
        q.y,
        (q.z + chin * smooth(0.2, -0.4, q.z)) / narrow.max(0.88),
    );
    let power = 2.45;
    let half = Vec3::new(0.572, 0.565, 0.53);
    pebble(s, Vec3::ZERO, half, power) * 0.95
}

pub fn head(p: Vec3) -> f32 {
    let q = Vec3::new(p.x.abs(), p.y, p.z);
    let mut d = skull(p);
    let ear = egg(
        q,
        HEAD + Vec3::new(0.575, -0.06, 0.05),
        Vec3::new(0.055, 0.125, 0.095),
    );
    let bowl = egg(
        q,
        HEAD + Vec3::new(0.638, -0.045, 0.028),
        Vec3::new(0.035, 0.075, 0.05),
    );
    d = blend(d, cut(ear, bowl, 0.03), 0.045);
    let nose = egg(
        p,
        HEAD + Vec3::new(0., -0.115, -0.525),
        Vec3::new(0.058, 0.05, 0.06),
    );
    d = blend(d, nose, 0.05);
    let neck = limb(
        p,
        Vec3::new(0., 3.72, 0.05),
        Vec3::new(0., 4.25, 0.05),
        0.215,
        0.2,
    );
    blend(d, neck, 0.09)
}

/// Short thick hair swept to one side, in locks that end in points.
pub fn hair(p: Vec3) -> f32 {
    let q = p - HEAD;
    let over = skull(p) - 0.055;
    // The hairline: high over the brow, down before the ears, low behind.
    let line = curve(
        &[
            (-0.6, 0.36),
            (-0.36, 0.31),
            (-0.16, 0.04),
            (0.0, 0.06),
            (0.16, 0.05),
            (0.3, -0.2),
            (0.6, -0.27),
        ],
        q.z,
    );
    let mut d = meet(over, line - q.y, 0.06);
    for &(a, b, c, thick, soft) in LOCKS {
        let [a, b, c] = [a, b, c].map(Vec3::from);
        // Thick at the root, a point at the tip.
        let lock = blend(
            limb(q, a, b, thick, thick * 0.82),
            limb(q, b, c, thick * 0.82, 0.024),
            0.04,
        );
        d = blend(d, lock, soft);
    }
    d
}

/// Root, middle, tip, thickness and how much a lock melts into the rest.
type Lock = ([f32; 3], [f32; 3], [f32; 3], f32, f32);
const LOCKS: &[Lock] = &[
    // The crown, combed over from a parting on the left.
    (
        [-0.2, 0.5, 0.1],
        [0.08, 0.6, 0.02],
        [0.44, 0.5, -0.06],
        0.16,
        0.05,
    ),
    (
        [-0.22, 0.46, 0.3],
        [0.05, 0.56, 0.26],
        [0.42, 0.42, 0.24],
        0.15,
        0.04,
    ),
    // The fringe.
    (
        [-0.2, 0.54, -0.22],
        [0.0, 0.52, -0.47],
        [0.2, 0.33, -0.6],
        0.145,
        0.022,
    ),
    (
        [-0.02, 0.56, -0.2],
        [0.22, 0.5, -0.42],
        [0.42, 0.29, -0.52],
        0.145,
        0.022,
    ),
    (
        [0.16, 0.54, -0.12],
        [0.4, 0.42, -0.28],
        [0.56, 0.16, -0.36],
        0.135,
        0.022,
    ),
    (
        [-0.22, 0.52, -0.24],
        [-0.17, 0.47, -0.49],
        [-0.03, 0.33, -0.6],
        0.11,
        0.02,
    ),
    (
        [-0.24, 0.5, -0.2],
        [-0.4, 0.4, -0.38],
        [-0.5, 0.19, -0.42],
        0.12,
        0.022,
    ),
    // Over the ears.
    (
        [0.32, 0.4, 0.],
        [0.53, 0.22, -0.08],
        [0.6, -0.05, -0.14],
        0.12,
        0.025,
    ),
    (
        [-0.34, 0.4, 0.],
        [-0.52, 0.22, -0.06],
        [-0.59, -0.05, -0.14],
        0.12,
        0.025,
    ),
    (
        [0.36, 0.34, 0.2],
        [0.53, 0.1, 0.2],
        [0.53, -0.16, 0.26],
        0.12,
        0.025,
    ),
    (
        [-0.36, 0.34, 0.2],
        [-0.53, 0.1, 0.2],
        [-0.53, -0.16, 0.26],
        0.12,
        0.025,
    ),
    // Down the back.
    (
        [0.1, 0.42, 0.34],
        [0.3, 0.14, 0.48],
        [0.3, -0.3, 0.46],
        0.14,
        0.025,
    ),
    (
        [-0.14, 0.42, 0.34],
        [-0.3, 0.14, 0.48],
        [-0.24, -0.32, 0.48],
        0.14,
        0.025,
    ),
    (
        [0., 0.4, 0.4],
        [0.02, 0.1, 0.55],
        [0.06, -0.36, 0.5],
        0.13,
        0.025,
    ),
    // One that never lies down.
    (
        [-0.08, 0.52, 0.2],
        [-0.14, 0.62, 0.3],
        [-0.1, 0.7, 0.44],
        0.09,
        0.03,
    ),
];
