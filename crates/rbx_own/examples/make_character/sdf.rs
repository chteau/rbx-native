//! Shapes as functions: how far a point is from the surface, negative
//! inside. Blending them gives the soft joins a modeller would sculpt.

use glam::{Vec2, Vec3};

/// Union with a rounded join `k` studs wide.
pub fn blend(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.) / k;
    a.min(b) - h * h * h * k / 6.
}

/// Intersection with a rounded edge.
pub fn meet(a: f32, b: f32, k: f32) -> f32 {
    -blend(-a, -b, k)
}

/// `a` with `b` taken out, the cut's edge rounded.
pub fn cut(a: f32, b: f32, k: f32) -> f32 {
    meet(a, -b, k)
}

pub fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Close to the true distance, exact on the surface.
pub fn egg(p: Vec3, at: Vec3, r: Vec3) -> f32 {
    let q = p - at;
    let k0 = (q / r).length();
    let k1 = (q / (r * r)).length();
    match k1 > 1e-6 {
        true => k0 * (k0 - 1.) / k1,
        false => -r.min_element(),
    }
}

/// A capsule whose ends differ in size.
pub fn limb(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let ba = b - a;
    let l2 = ba.length_squared();
    let rr = ra - rb;
    let a2 = l2 - rr * rr;
    let il2 = 1. / l2;
    let pa = p - a;
    let y = pa.dot(ba);
    let z = y - l2;
    let x2 = (pa * l2 - ba * y).length_squared();
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = rr.signum() * rr * rr * x2;
    if z.signum() * a2 * z2 > k {
        return (x2 + z2).sqrt() * il2 - rb;
    }
    if y.signum() * a2 * y2 < k {
        return (x2 + y2).sqrt() * il2 - ra;
    }
    ((x2 * a2 * il2).sqrt() + y * rr) * il2 - ra
}

/// A box with ever rounder sides as `power` goes down to 2, an ellipsoid.
pub fn pebble(p: Vec3, at: Vec3, half: Vec3, power: f32) -> f32 {
    let q = ((p - at) / half).abs();
    let sum = q.x.powf(power) + q.y.powf(power) + q.z.powf(power);
    (sum.powf(1. / power) - 1.) * half.min_element()
}

/// The same in two dimensions, for the cross section of a body.
pub fn oval(p: Vec2, half: Vec2, power: f32) -> f32 {
    let q = (p / half).abs();
    ((q.x.powf(power) + q.y.powf(power)).powf(1. / power) - 1.) * half.min_element()
}

/// A ring lying flat, `half` its radii and `r` its thickness.
pub fn ring(p: Vec3, at: Vec3, half: Vec2, r: f32) -> f32 {
    let q = p - at;
    let flat = Vec2::new(q.x, q.z);
    let along = (flat / half).length();
    let out = (along - 1.) * half.min_element();
    Vec2::new(out, q.y).length() - r
}

/// The value at `x` of a curve through `keys` (x going up), smooth in
/// between: monotone cubic, so it never swells past its keys.
pub fn curve(keys: &[(f32, f32)], x: f32) -> f32 {
    let last = keys.len() - 1;
    if x <= keys[0].0 {
        return keys[0].1;
    }
    if x >= keys[last].0 {
        return keys[last].1;
    }
    let i = keys.iter().rposition(|k| k.0 <= x).unwrap().min(last - 1);
    let slope = |i: usize| (keys[i + 1].1 - keys[i].1) / (keys[i + 1].0 - keys[i].0);
    let tangent = |i: usize| match i {
        0 => slope(0),
        i if i == last => slope(last - 1),
        i => {
            let (a, b) = (slope(i - 1), slope(i));
            match a * b > 0. {
                true => 2. * a * b / (a + b),
                false => 0.,
            }
        }
    };
    let h = keys[i + 1].0 - keys[i].0;
    let t = (x - keys[i].0) / h;
    let (t2, t3) = (t * t, t * t * t);
    keys[i].1 * (2. * t3 - 3. * t2 + 1.)
        + tangent(i) * h * (t3 - 2. * t2 + t)
        + keys[i + 1].1 * (3. * t2 - 2. * t3)
        + tangent(i + 1) * h * (t3 - t2)
}

pub fn normal(f: &dyn Fn(Vec3) -> f32, p: Vec3) -> Vec3 {
    const E: f32 = 2e-3;
    let d = |axis: Vec3| f(p + axis * E) - f(p - axis * E);
    Vec3::new(d(Vec3::X), d(Vec3::Y), d(Vec3::Z)).normalize_or(Vec3::Y)
}

/// How open the surface at `p` is, 0 to 1: what of the space a little way
/// off along its normal nothing fills.
pub fn openness(f: &dyn Fn(Vec3) -> f32, p: Vec3, n: Vec3) -> f32 {
    let side = n.any_orthonormal_vector();
    let other = n.cross(side);
    let mut seen = 0.;
    let mut all = 0.;
    for ring in 0..3 {
        let up = [1f32, 0.75, 0.4][ring];
        let around = [1, 6, 8][ring];
        for i in 0..around {
            let turn = (i as f32 + 0.5 * ring as f32) / around as f32 * std::f32::consts::TAU;
            let flat = (1. - up * up).sqrt();
            let dir = n * up + (side * turn.cos() + other * turn.sin()) * flat;
            let mut open = 1f32;
            for step in [0.04, 0.09, 0.17, 0.3] {
                open = open.min((f(p + n * 0.01 + dir * step) / (step * 0.8)).clamp(0., 1.));
            }
            seen += open * up;
            all += up;
        }
    }
    seen / all
}
