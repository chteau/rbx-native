//! Lays copies of a small shape over faces in rows, like shingles on a
//! roof: scales, feathers, leaves, tiles, studs.

use std::collections::HashMap;

use glam::{DMat3, DVec3};

use super::{drop_faces, of_part, Note};
use crate::mesh::{newell, Face, Mesh};

/// Copies one step can lay.
const MOST: usize = 4000;

pub(super) struct Lay {
    pub spacing: f64,
    pub rows: f64,
    pub along: DVec3,
    /// Degrees the free end stands off the surface.
    pub lift: f64,
    /// How much copies differ in size and turn, 0 to 1.
    pub vary: f64,
    pub seed: u32,
}

/// Where a copy goes: the point, the way out of the surface there, and the
/// bone the surface moves with.
type Spot = (DVec3, DVec3, u32);

/// The same numbers every time, from 0 to 1.
pub(super) fn chance(seed: &mut u64) -> f64 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*seed >> 33) as f64) / f64::from(1u32 << 31)
}

pub(super) fn cover(mesh: &mut Mesh, with: &str, on: &[usize], lay: &Lay) -> Result<Note, String> {
    let copied = of_part(mesh, Some(with))?;
    let on: Vec<usize> = on.iter().copied().filter(|f| !copied.contains(f)).collect();
    if on.is_empty() {
        return Err(format!("there's nothing besides \"{with}\" to cover"));
    }
    if !(lay.spacing > 0.0 && lay.rows > 0.0) {
        return Err("`spacing` and `rows` have to be above 0".into());
    }
    let along = lay.along.normalize_or_zero();
    if along == DVec3::ZERO {
        return Err("`along` is a way to go, like [0, -1, 0] for down".into());
    }
    let spots = rows(mesh, &on, along, lay)?;
    let copies = Vec::from_iter(copied.iter().map(|&f| mesh.faces[f].clone()));
    let mut seed = u64::from(lay.seed).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    mesh.faces.iter_mut().for_each(|f| f.last = false);
    for &(at, out, bone) in &spots {
        let up = (along - out * along.dot(out)).normalize_or(out.any_orthonormal_vector());
        let size = 1.0 + (chance(&mut seed) - 0.5) * lay.vary;
        let turn = DMat3::from_axis_angle(out, (chance(&mut seed) - 0.5) * lay.vary * 0.8);
        // A copy's own up goes along the surface and its front looks out.
        let stand = DMat3::from_cols(up.cross(-out), up, -out);
        let tip = DMat3::from_rotation_x(-lay.lift.to_radians());
        let place = turn * stand * tip * size;
        let mut new: HashMap<u32, u32> = HashMap::new();
        for face in &copies {
            let ring = face.ring.iter().map(|&p| {
                *new.entry(p).or_insert_with(|| {
                    let p = at + place * mesh.points[p as usize];
                    mesh.push_point(p)
                })
            });
            let ring = ring.collect();
            mesh.faces.push(Face {
                ring,
                // Fur goes where the skin under it does.
                bone: if bone == 0 { face.bone } else { bone },
                last: true,
                ..face.clone()
            });
        }
    }
    drop_faces(mesh, &copied);
    Ok(spots
        .is_empty()
        .then(|| "nothing fitted: make `spacing` or `rows` smaller".to_owned()))
}

/// Points along lines cut across the faces, `lay.rows` apart, every other
/// line half a step over.
fn rows(mesh: &Mesh, on: &[usize], along: DVec3, lay: &Lay) -> Result<Vec<Spot>, String> {
    // Each corner looks out the way its faces do between them.
    let mut looks: HashMap<u32, DVec3> = HashMap::new();
    let mut triangles = Vec::new();
    let (mut low, mut high) = (f64::MAX, f64::MIN);
    for &f in on {
        let ring = &mesh.faces[f].ring;
        let area = newell(&mesh.ring_points(ring));
        for &p in ring {
            *looks.entry(p).or_default() += area;
            let far = mesh.points[p as usize].dot(along);
            (low, high) = (low.min(far), high.max(far));
        }
        let bone = mesh.faces[f].bone;
        triangles.extend((1..ring.len() - 1).map(|i| ([ring[0], ring[i], ring[i + 1]], bone)));
    }
    if (high - low) / lay.rows * (triangles.len() as f64).sqrt() / lay.spacing > 1e6 {
        return Err(format!(
            "this lays more than {MOST} copies; use a larger `spacing`"
        ));
    }
    let mut spots = Vec::new();
    let mut odd = false;
    let mut far = low + lay.rows * 0.5;
    while far < high {
        let mut lines: Vec<[Spot; 2]> = Vec::new();
        for (t, bone) in &triangles {
            let mut ends = Vec::new();
            for i in 0..3 {
                let (p, q) = (t[i], t[(i + 1) % 3]);
                let (a, b) = (mesh.points[p as usize], mesh.points[q as usize]);
                let (da, db) = (a.dot(along) - far, b.dot(along) - far);
                if (da < 0.0) != (db < 0.0) {
                    let part = da / (da - db);
                    let out = looks[&p].lerp(looks[&q], part).normalize_or_zero();
                    ends.push((a.lerp(b, part), out, *bone));
                }
            }
            if let [a, b] = ends[..] {
                if a.0.distance(b.0) > 1e-7 {
                    lines.push([a, b]);
                }
            }
        }
        for line in chained(lines) {
            walk(&line, lay.spacing, odd, &mut spots);
        }
        if spots.len() > MOST {
            return Err(format!(
                "this lays more than {MOST} copies; use a larger `spacing`"
            ));
        }
        odd = !odd;
        far += lay.rows;
    }
    Ok(spots)
}

/// Loose pieces of line put end to end.
fn chained(mut lines: Vec<[Spot; 2]>) -> Vec<Vec<Spot>> {
    let touch = |a: Spot, b: Spot| a.0.distance_squared(b.0) < 1e-10;
    let mut whole = Vec::new();
    while let Some([a, b]) = lines.pop() {
        let mut line = vec![a, b];
        loop {
            let (first, last) = (line[0], line[line.len() - 1]);
            let found = lines
                .iter()
                .position(|l| l.iter().any(|&e| touch(e, last) || touch(e, first)));
            let Some(at) = found else { break };
            let [p, q] = lines.swap_remove(at);
            if touch(p, last) {
                line.push(q);
            } else if touch(q, last) {
                line.push(p);
            } else if touch(p, first) {
                line.insert(0, q);
            } else {
                line.insert(0, p);
            }
        }
        whole.push(line);
    }
    whole
}

fn walk(line: &[Spot], spacing: f64, odd: bool, spots: &mut Vec<Spot>) {
    let long: f64 = line.windows(2).map(|w| w[0].0.distance(w[1].0)).sum();
    let count = (long / spacing).round();
    if count < 1.0 {
        return;
    }
    let round = line[0].0.distance(line[line.len() - 1].0) < 1e-5;
    let step = long / count;
    // A line with ends keeps clear of them; a loop has none.
    let (mut next, count) = match (round, odd) {
        (_, false) => (step / 2.0, count),
        (true, true) => (0.0, count),
        (false, true) => (step, count - 1.0),
    };
    let end = next + step * (count - 0.5);
    let mut gone = 0.0;
    for w in line.windows(2) {
        let part = w[0].0.distance(w[1].0);
        while next <= gone + part && next < end {
            let t = (next - gone) / part.max(1e-12);
            let out = w[0].1.lerp(w[1].1, t).normalize_or_zero();
            spots.push((w[0].0.lerp(w[1].0, t), out, w[0].2));
            next += step;
        }
        gone += part;
    }
}
