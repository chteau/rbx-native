//! Values over time, the way an animator's graph editor has them.

use std::f32::consts::TAU;

/// The value at `t` of a curve through `keys` (time going up), smooth in
/// between and never past a key: monotone cubic.
pub fn through(keys: &[(f32, f32)], t: f32) -> f32 {
    let last = keys.len() - 1;
    if t <= keys[0].0 {
        return keys[0].1;
    }
    if t >= keys[last].0 {
        return keys[last].1;
    }
    let i = keys.iter().rposition(|k| k.0 <= t).unwrap().min(last - 1);
    let slope = |i: usize| (keys[i + 1].1 - keys[i].1) / (keys[i + 1].0 - keys[i].0);
    let tangent = |i: usize| {
        if i == 0 || i == last {
            return 0.;
        }
        let (a, b) = (slope(i - 1), slope(i));
        match a * b > 0. {
            true => 2. * a * b / (a + b),
            false => 0.,
        }
    };
    cubic(keys[i], tangent(i), keys[i + 1], tangent(i + 1), t)
}

/// From `a` to `b` leaving and arriving at the given speeds.
pub fn cubic(a: (f32, f32), leaving: f32, b: (f32, f32), arriving: f32, t: f32) -> f32 {
    let long = b.0 - a.0;
    let s = ((t - a.0) / long).clamp(0., 1.);
    let (s2, s3) = (s * s, s * s * s);
    a.1 * (2. * s3 - 3. * s2 + 1.)
        + leaving * long * (s3 - 2. * s2 + s)
        + b.1 * (3. * s2 - 2. * s3)
        + arriving * long * (s3 - s2)
}

/// [`through`] for a loop `long` seconds round: the first key comes again
/// after the last.
pub fn round(keys: &[(f32, f32)], long: f32, t: f32) -> f32 {
    let t = t.rem_euclid(long);
    let n = keys.len();
    let mut all = Vec::with_capacity(n + 4);
    let lap = |k: &(f32, f32), by: f32| (k.0 + by, k.1);
    all.extend(keys[n.saturating_sub(2)..].iter().map(|k| lap(k, -long)));
    all.extend(keys.iter().copied());
    all.extend(keys[..n.min(2)].iter().map(|k| lap(k, long)));
    through(&all, t)
}

/// A wave of one lap per 1 of `lap`, highest at `top`.
pub fn wave(lap: f32, top: f32) -> f32 {
    ((lap - top) * TAU).cos()
}

/// 0 at or before `from`, 1 from `to` on.
pub fn step(from: f32, to: f32, t: f32) -> f32 {
    let s = ((t - from) / (to - from)).clamp(0., 1.);
    s * s * (3. - 2. * s)
}

/// Up to 1 over `fade` seconds from `from`, back down to 0 at `to`.
pub fn during(from: f32, to: f32, fade: f32, t: f32) -> f32 {
    step(from, from + fade, t) * step(to, to - fade, t)
}

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
