//! The shapes creatures and plants are made of: a chunk from corners, a
//! body through cross-sections, a spike and a thin sheet.

use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

use glam::{DQuat, DVec3};

use crate::mesh::{newell, Face, Mesh};
use crate::shapes::{positive, sided, Shell};

/// The smallest solid with every point in or on it, its flat sides whole.
pub(crate) fn hull(points: &[[f64; 3]]) -> Result<Shell, String> {
    let points: Vec<DVec3> = points.iter().map(|p| DVec3::from(*p)).collect();
    let hull = rbx_csg::hull::Hull::new(&points)
        .ok_or("`points` needs at least four points that aren't all on one plane")?;
    let normal = |t: [u32; 3]| {
        let [a, b, c] = t.map(|p| hull.points[p as usize]);
        (b - a).cross(c - a).normalize_or_zero()
    };
    // Triangles of one flat side go together: its inner edges are the ones
    // walked both ways.
    let mut groups: Vec<(DVec3, Vec<[u32; 3]>)> = Vec::new();
    for &t in &hull.triangles {
        let (n, d) = (normal(t), hull.points[t[0] as usize]);
        let same = groups.iter_mut().find(|(m, of)| {
            m.dot(n) > 1.0 - 1e-9 && m.dot(d - hull.points[of[0][0] as usize]).abs() < 1e-7
        });
        match same {
            Some((_, of)) => of.push(t),
            None => groups.push((n, vec![t])),
        }
    }
    let mut rings = Vec::new();
    for of in groups.into_iter().flat_map(|(_, of)| side_by_side(of)) {
        // Every edge first: round a corner of three triangles or more, two
        // leave it at once until their other ways are known.
        let edges = |[a, b, c]: [u32; 3]| [(a, b), (b, c), (c, a)];
        let all: HashSet<(u32, u32)> = of.iter().copied().flat_map(edges).collect();
        let outer = all.iter().filter(|(p, q)| !all.contains(&(*q, *p)));
        let next: HashMap<u32, u32> = outer.copied().collect();
        let Some(start) = next.keys().min().copied() else {
            continue;
        };
        let mut ring = vec![start];
        while let Some(&p) = next.get(ring.last().unwrap_or(&start)) {
            if p == start || ring.len() > next.len() {
                break;
            }
            ring.push(p);
        }
        rings.push(ring);
    }
    Ok((hull.points, rings))
}

/// The triangles of one plane, those that share an edge together. Two that
/// only meet at a corner are two sides: a corner has one way out of it, so
/// one outline round both could lose a triangle and leave the solid open.
fn side_by_side(mut left: Vec<[u32; 3]>) -> Vec<Vec<[u32; 3]>> {
    let mut sides = Vec::new();
    while let Some(first) = left.pop() {
        let mut side = vec![first];
        let mut at = 0;
        while let Some(&of) = side.get(at) {
            let (next, rest) = left
                .into_iter()
                .partition(|t| t.iter().filter(|p| of.contains(p)).count() == 2);
            side.extend::<Vec<_>>(next);
            left = rest;
            at += 1;
        }
        sides.push(side);
    }
    sides
}

/// A skin through cross-sections, each `[x, y, z, wide, tall]` and maybe a
/// roll in degrees. Wide is along X and tall square to it and to the way
/// the body goes; where it runs along X, wide is along Z.
pub(crate) fn loft(sections: &[Vec<f64>], sides: u32) -> Result<Shell, String> {
    let sides = sided(sides)?;
    let last = sections.len().max(1) - 1;
    if last == 0 {
        return Err("`sections` needs at least two".into());
    }
    if let Some(at) = sections.iter().position(|s| !matches!(s.len(), 5 | 6)) {
        return Err(format!(
            "section {} is [x, y, z, wide, tall], and a roll in degrees if wanted",
            at + 1
        ));
    }
    for (at, s) in sections.iter().enumerate() {
        let end = at == 0 || at == last;
        if s[3].min(s[4]) < 0.0 || !end && s[3].min(s[4]) == 0.0 {
            return Err(format!(
                "section {} needs a width and height above 0; only an end can come to a point",
                at + 1
            ));
        }
    }
    let at = |i: usize| DVec3::new(sections[i][0], sections[i][1], sections[i][2]);
    if (0..last).any(|i| at(i).distance(at(i + 1)) < 1e-4) {
        return Err("two `sections` in a row are at the same place".into());
    }
    let mut points = Vec::new();
    let mut wide = DVec3::ZERO;
    for (i, s) in sections.iter().enumerate() {
        let before = at(i) - at(i.max(1) - 1);
        let after = at((i + 1).min(last)) - at(i);
        let way = (before.normalize_or_zero() + after.normalize_or_zero()).normalize_or(DVec3::Y);
        if i == 0 {
            wide = if way.x.abs() > 0.85 {
                DVec3::NEG_Z
            } else {
                DVec3::X
            };
        }
        wide = (wide - way * wide.dot(way)).normalize_or(way.any_orthonormal_vector());
        let tall = way.cross(wide);
        let roll = DQuat::from_axis_angle(way, s.get(5).copied().unwrap_or(0.0).to_radians());
        for side in 0..sides {
            let a = f64::from(side) / f64::from(sides) * TAU;
            let off = wide * a.cos() * s[3] / 2.0 + tall * a.sin() * s[4] / 2.0;
            points.push(at(i) + roll * off);
        }
    }
    let mut rings = Vec::new();
    for row in 0..last as u32 {
        for side in 0..sides {
            let next = (side + 1) % sides;
            let (a, b) = (row * sides + side, row * sides + next);
            rings.push(vec![a, b, b + sides, a + sides]);
        }
    }
    let base = last as u32 * sides;
    if sections[0][3] > 0.0 && sections[0][4] > 0.0 {
        rings.push((0..sides).rev().collect());
    }
    if sections[last][3] > 0.0 && sections[last][4] > 0.0 {
        rings.push((0..sides).map(|s| base + s).collect());
    }
    Ok((points, rings))
}

/// A blade standing on 0, 0, 0 and pointing up, its ridge to the front
/// (-Z): a claw, a horn, a feather, a leaf, a scale.
pub(crate) fn spike(
    length: f64,
    width: f64,
    thick: f64,
    base: f64,
    belly: f64,
    bend: f64,
    cuts: u32,
) -> Result<Shell, String> {
    positive("`length`, `width` and `thick`", &[length, width, thick])?;
    if !(0.0..=1.0).contains(&base) || !(0.0..1.0).contains(&belly) {
        return Err("`base` goes from 0 to 1, and `belly` from 0 to under 1".into());
    }
    if !(1..=24).contains(&cuts) {
        return Err(format!("`cuts` goes from 1 to 24, not {cuts}"));
    }
    // How wide it is on the way up: opening to its belly, then in to the
    // tip. Straight lines when it is cut once, rounder with more.
    let across = |t: f64| {
        if t < belly {
            base + (1.0 - base) * (t / belly)
        } else {
            let left = (1.0 - t) / (1.0 - belly);
            if cuts > 1 {
                left.powf(0.6)
            } else {
                left
            }
        }
    };
    let mut rows = vec![0.0];
    if belly > 0.0 && base < 1.0 {
        rows.push(belly);
    }
    let from = rows[rows.len() - 1];
    rows.extend((1..cuts).map(|c| from + (1.0 - from) * f64::from(c) / f64::from(cuts)));
    let bend = bend.to_radians();
    // Its middle line runs up and round towards the back, the ridge on the
    // outside of the curl.
    let line = |t: f64| {
        let a = t * bend;
        let front = DVec3::new(0.0, a.sin(), -a.cos());
        let at = if bend.abs() < 1e-6 {
            DVec3::Y * t * length
        } else {
            DVec3::new(0.0, a.sin(), 1.0 - a.cos()) * length / bend
        };
        (at, front)
    };
    let mut points = Vec::new();
    for &t in &rows {
        let w = across(t).max(1e-3);
        let (at, front) = line(t);
        let side = DVec3::X * width * w / 2.0;
        let (ridge, back) = (front * thick * w * 0.65, front * thick * w * -0.35);
        points.extend([at + side, at + ridge, at - side, at + back]);
    }
    let tip = points.len() as u32;
    points.push(line(1.0).0);
    let mut rings = vec![vec![3, 2, 1, 0]];
    let rows = rows.len() as u32;
    for row in 0..rows {
        for side in 0..4 {
            let (a, b) = (row * 4 + side, row * 4 + (side + 1) % 4);
            rings.push(if row + 1 < rows {
                vec![a, b, b + 4, a + 4]
            } else {
                vec![a, b, tip]
            });
        }
    }
    Ok((points, rings))
}

/// Fades the spike just placed, and its twin, to `tip`: its faces come row
/// by row from the foot, four to a row.
pub(crate) fn fade(mesh: &mut Mesh, tip: [u8; 3]) {
    let made: Vec<&mut Face> = mesh.faces.iter_mut().filter(|f| f.last).collect();
    // One foot and rows of four is an odd number, so an even one is two.
    let count = made.len();
    let each = if count.is_multiple_of(2) {
        count / 2
    } else {
        count
    };
    let rows = (each.saturating_sub(1) / 4).max(1) as f64;
    for (at, face) in made.into_iter().enumerate() {
        let row = (at % each).saturating_sub(1) / 4;
        let part = (row as f64 + 0.5) / rows;
        let from = face.color;
        face.color = std::array::from_fn(|i| {
            let (a, b) = (f64::from(from[i]), f64::from(tip[i]));
            (a + (b - a) * part).round() as u8
        });
    }
}

/// A thin sheet through corners anywhere in space: a wing's skin, a sail,
/// a banner.
pub(crate) fn sheet(corners: &[[f64; 3]], thick: f64) -> Result<Shell, String> {
    positive("`thick`", &[thick])?;
    if corners.len() < 3 {
        return Err("`points` needs at least three [x, y, z] corners, in order".into());
    }
    let flat: Vec<DVec3> = corners.iter().map(|p| DVec3::from(*p)).collect();
    let out = newell(&flat).normalize_or_zero();
    if out == DVec3::ZERO {
        return Err("`points` encloses nothing".into());
    }
    let n = flat.len() as u32;
    let half = out * thick / 2.0;
    let points = flat
        .iter()
        .map(|p| *p + half)
        .chain(flat.iter().map(|p| *p - half))
        .collect();
    let mut rings: Vec<Vec<u32>> = vec![(0..n).collect(), (0..n).rev().map(|i| i + n).collect()];
    rings.extend((0..n).map(|i| {
        let next = (i + 1) % n;
        vec![i, i + n, next + n, next]
    }));
    Ok((points, rings))
}
