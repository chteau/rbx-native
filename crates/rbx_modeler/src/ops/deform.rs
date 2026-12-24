//! Bend, twist, taper and rough: the points move, the faces stay.

use glam::DVec3;

use super::{mark, of_part, points_of, Note};
use crate::mesh::Mesh;
use crate::step::Axis;

/// Moves every point of `part`; `to` gets the point and how far up it is,
/// 0 at the bottom and 1 at the top.
fn along(
    mesh: &mut Mesh,
    part: Option<&str>,
    needs_rows: bool,
    to: impl Fn(DVec3, f64, (DVec3, DVec3)) -> DVec3,
) -> Result<Note, String> {
    let faces = of_part(mesh, part)?;
    let points = points_of(mesh, &faces);
    let all = points.iter().map(|&p| mesh.points[p as usize]);
    let bounds = all.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
        (lo.min(p), hi.max(p))
    });
    let tall = bounds.1.y - bounds.0.y;
    if tall < 1e-6 {
        return Err("this shape has no height".into());
    }
    let mut between = false;
    for p in points {
        let p = &mut mesh.points[p as usize];
        let up = (p.y - bounds.0.y) / tall;
        between |= up > 0.01 && up < 0.99;
        *p = to(*p, up, bounds);
    }
    mark(mesh, &faces);
    Ok((needs_rows && !between).then(|| {
        "only the ends moved, as there's nothing between them: `slice` it along y first".to_owned()
    }))
}

pub(super) fn bend(
    mesh: &mut Mesh,
    degrees: f64,
    axis: Axis,
    part: Option<&str>,
) -> Result<Note, String> {
    // Bending about z leans it over along x, and the other way round.
    let lean = match axis {
        Axis::Z => 0,
        Axis::X => 2,
        Axis::Y => return Err("`axis` is x or z; `twist` turns about y".into()),
    };
    let whole = degrees.to_radians();
    if whole.abs() < 1e-6 {
        return Ok(None);
    }
    along(mesh, part, true, |p, up, (lo, hi)| {
        let middle = (lo[lean] + hi[lean]) / 2.0;
        let radius = (hi.y - lo.y) / whole;
        let from = radius - (p[lean] - middle);
        let angle = up * whole;
        let mut q = p;
        q[lean] = middle + radius - from * angle.cos();
        q.y = lo.y + from * angle.sin();
        q
    })
}

pub(super) fn twist(mesh: &mut Mesh, degrees: f64, part: Option<&str>) -> Result<Note, String> {
    along(mesh, part, true, |p, up, (lo, hi)| {
        let middle = (lo + hi) / 2.0 * DVec3::new(1.0, 0.0, 1.0);
        let turn = glam::DQuat::from_rotation_y((degrees * up).to_radians());
        middle + turn * (p - middle)
    })
}

pub(super) fn taper(mesh: &mut Mesh, top: f64, part: Option<&str>) -> Result<Note, String> {
    if top.is_nan() || top < 0.0 {
        return Err("`top` can't be below 0".into());
    }
    let note = along(mesh, part, false, |p, up, (lo, hi)| {
        let middle = (lo + hi) / 2.0;
        let size = 1.0 + (top - 1.0) * up;
        DVec3::new(
            middle.x + (p.x - middle.x) * size,
            p.y,
            middle.z + (p.z - middle.z) * size,
        )
    })?;
    if top == 0.0 {
        mesh.weld();
    }
    Ok(note)
}

pub(super) fn rough(
    mesh: &mut Mesh,
    by: f64,
    size: f64,
    seed: u32,
    part: Option<&str>,
) -> Result<Note, String> {
    if size.is_nan() || size <= 0.0 {
        return Err("`size` has to be above 0".into());
    }
    let faces = of_part(mesh, part)?;
    let mut out = vec![DVec3::ZERO; mesh.points.len()];
    for &f in &faces {
        let way = mesh.normal(f);
        for &p in &mesh.faces[f].ring {
            out[p as usize] += way;
        }
    }
    for p in points_of(mesh, &faces) {
        let at = mesh.points[p as usize];
        let bump = noise(at / size, seed) * 0.7 + noise(at / size * 2.1, seed ^ 77) * 0.3;
        mesh.points[p as usize] = at + out[p as usize].normalize_or_zero() * bump * by;
    }
    mark(mesh, &faces);
    Ok(None)
}

/// Smooth random numbers in space, -1 to 1.
fn noise(p: DVec3, seed: u32) -> f64 {
    let cell = p.floor();
    let part = p - cell;
    let ease = part * part * (DVec3::splat(3.0) - 2.0 * part);
    let corner = |x: i64, y: i64, z: i64| {
        let mut h = u64::from(seed).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for c in [cell.x as i64 + x, cell.y as i64 + y, cell.z as i64 + z] {
            h = (h ^ c as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            h ^= h >> 29;
        }
        (h >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    let mix = |a: f64, b: f64, k: f64| a + (b - a) * k;
    let row = |y, z| mix(corner(0, y, z), corner(1, y, z), ease.x);
    let sheet = |z| mix(row(0, z), row(1, z), ease.y);
    mix(sheet(0), sheet(1), ease.z)
}
