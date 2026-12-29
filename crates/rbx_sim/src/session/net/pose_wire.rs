//! A part's pose in about thirty bytes: the turn as a quaternion, the
//! speeds in steps, and nothing for what is zero.

use rbx_dom::rotation::IDENTITY;
use rbx_dom::{CFrameData, Vector3Data};

use super::wire::{read_ref, write_ref};
use crate::replay::format::{In, Out, R};
use crate::sim::Placed;

/// A pose at rest, turned nowhere, takes a byte for each it leaves out.
const TURNED: u8 = 1;
const MOVING: u8 = 2;
const SPINNING: u8 = 4;
/// The rotation is nine numbers: not one a quaternion says.
const SKEWED: u8 = 8;
/// Everything at full precision.
const EXACT: u8 = 16;

/// Velocities go in steps this small, or in full when they don't fit.
const LINEAR_STEP: f32 = 1.0 / 32.0;
const ANGULAR_STEP: f32 = 1.0 / 256.0;

/// Whether the other end would take `placed`: a pose physics blew up stays
/// home.
pub(super) fn sound(placed: &Placed) -> bool {
    let (p, l, a) = (placed.cframe.position, placed.linear, placed.angular);
    (placed.cframe.rotation.iter())
        .chain(&[p.x, p.y, p.z, l.x, l.y, l.z, a.x, a.y, a.z])
        .all(|v| v.is_finite())
}

/// `exact`: as the peer had it, for what Server Authority compares.
pub(super) fn write_placed(w: &mut Out, placed: &Placed, exact: bool) {
    let v3 = |w: &mut Out, v: Vector3Data| [v.x, v.y, v.z].iter().for_each(|v| w.f32(*v));
    let still = |v: Vector3Data| v.x == 0.0 && v.y == 0.0 && v.z == 0.0;
    let rotation = placed.cframe.rotation;
    let turn = (!exact).then(|| quaternion(&rotation)).flatten();
    let mut flags = 0;
    for (flag, on) in [
        (TURNED, rotation != IDENTITY),
        (MOVING, !still(placed.linear)),
        (SPINNING, !still(placed.angular)),
        (SKEWED, turn.is_none()),
        (EXACT, exact),
    ] {
        flags |= if on { flag } else { 0 };
    }
    write_ref(w, placed.part);
    w.0.push(flags);
    v3(w, placed.cframe.position);
    if flags & TURNED != 0 {
        match turn {
            Some(turn) => turn.iter().for_each(|v| w.0.extend(v.to_le_bytes())),
            None => rotation.iter().for_each(|v| w.f32(*v)),
        }
    }
    for (flag, v, step) in [
        (MOVING, placed.linear, LINEAR_STEP),
        (SPINNING, placed.angular, ANGULAR_STEP),
    ] {
        if flags & flag == 0 {
            continue;
        }
        if exact {
            v3(w, v);
            continue;
        }
        let steps = [v.x, v.y, v.z].map(|v| (v / step).round());
        let fits = steps.iter().all(|s| s.abs() < f32::from(i16::MAX));
        w.b(fits);
        if fits {
            (steps.iter()).for_each(|s| w.0.extend((*s as i16).to_le_bytes()));
        } else {
            v3(w, v);
        }
    }
}

pub(super) fn read_placed(r: &mut In) -> R<Placed> {
    let zero = Vector3Data {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let part = read_ref(r)?;
    let flags = r.take(1)?[0];
    let position = v3(r)?;
    let rotation = if flags & TURNED == 0 {
        IDENTITY
    } else if flags & (SKEWED | EXACT) != 0 {
        floats(r)?
    } else {
        let mut turn = [0i16; 4];
        for v in &mut turn {
            *v = short(r)?;
        }
        matrix(turn)
    };
    let mut speeds = [zero; 2];
    for (speed, (flag, step)) in
        (speeds.iter_mut()).zip([(MOVING, LINEAR_STEP), (SPINNING, ANGULAR_STEP)])
    {
        if flags & flag == 0 {
            continue;
        }
        *speed = if flags & EXACT == 0 && r.b()? {
            let [x, y, z] = [short(r)?, short(r)?, short(r)?];
            Vector3Data {
                x: f32::from(x) * step,
                y: f32::from(y) * step,
                z: f32::from(z) * step,
            }
        } else {
            v3(r)?
        };
    }
    let [linear, angular] = speeds;
    Ok(Placed {
        part,
        cframe: CFrameData { position, rotation },
        linear,
        angular,
    })
}

fn v3(r: &mut In) -> R<Vector3Data> {
    let [x, y, z] = floats(r)?;
    Ok(Vector3Data { x, y, z })
}

fn short(r: &mut In) -> R<i16> {
    let bytes = r.take(2)?;
    Ok(i16::from_le_bytes([bytes[0], bytes[1]]))
}

/// `m` (rows) as a quaternion `[w, x, y, z]` in shorts; `None` for one that
/// isn't a plain turn.
fn quaternion(m: &[f32; 9]) -> Option<[i16; 4]> {
    let [a, b, c, d, e, f, g, h, i] = m.map(f64::from);
    // The largest part comes from the diagonal, the rest from it: dividing
    // by a small one would lose the turn.
    let squares = [
        1.0 + a + e + i,
        1.0 + a - e - i,
        1.0 - a + e - i,
        1.0 - a - e + i,
    ];
    let most = (0..4).max_by(|x, y| squares[*x].total_cmp(&squares[*y]))?;
    let s = squares[most].max(0.0).sqrt() * 2.0;
    if !(s.is_finite() && s > 0.0) {
        return None;
    }
    let q = match most {
        0 => [s / 4.0, (h - f) / s, (c - g) / s, (d - b) / s],
        1 => [(h - f) / s, s / 4.0, (b + d) / s, (c + g) / s],
        2 => [(c - g) / s, (b + d) / s, s / 4.0, (f + h) / s],
        _ => [(d - b) / s, (c + g) / s, (f + h) / s, s / 4.0],
    };
    let packed = q.map(|v| (v * f64::from(i16::MAX)).round() as i16);
    let back = matrix(packed);
    (back.iter().zip(m).all(|(x, y)| (x - y).abs() < 1e-3)).then_some(packed)
}

/// The turn `q` says, whatever its length: a stranger's zeros are no turn.
fn matrix(q: [i16; 4]) -> [f32; 9] {
    let [w, x, y, z] = q.map(f64::from);
    let length = w * w + x * x + y * y + z * z;
    if length == 0.0 {
        return IDENTITY;
    }
    let s = 2.0 / length;
    [
        1.0 - s * (y * y + z * z),
        s * (x * y - z * w),
        s * (x * z + y * w),
        s * (x * y + z * w),
        1.0 - s * (x * x + z * z),
        s * (y * z - x * w),
        s * (x * z - y * w),
        s * (y * z + x * w),
        1.0 - s * (x * x + y * y),
    ]
    .map(|v| v as f32)
}

fn floats<const N: usize>(r: &mut In) -> R<[f32; N]> {
    let mut out = [0.0; N];
    for v in &mut out {
        *v = r.f32()?;
        if !v.is_finite() {
            return Err("a number that isn't one".into());
        }
    }
    Ok(out)
}
