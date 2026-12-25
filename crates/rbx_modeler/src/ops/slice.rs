//! Slice: new edges where a plane crosses the faces picked.

use std::collections::{HashMap, HashSet};

use super::{mark, Note};
use crate::mesh::Mesh;
use crate::step::Axis;

const ON_PLANE: f64 = 1e-6;

pub(super) fn slice(
    mesh: &mut Mesh,
    faces: &[usize],
    axis: Axis,
    at: &[f64],
) -> Result<Note, String> {
    if at.is_empty() || at.len() > 64 {
        return Err("`at` takes 1 to 64 places to cut".into());
    }
    let mut picked: HashSet<usize> = faces.iter().copied().collect();
    let before = mesh.faces.len();
    for &at in at {
        cut(mesh, &mut picked, axis.index(), at);
    }
    if mesh.faces.len() == before {
        return Err("no face there crosses those cuts".into());
    }
    let mut picked: Vec<usize> = picked.into_iter().collect();
    picked.sort_unstable();
    mark(mesh, &picked);
    Ok(None)
}

fn cut(mesh: &mut Mesh, picked: &mut HashSet<usize>, axis: usize, at: f64) {
    let off = |mesh: &Mesh, p: u32| mesh.points[p as usize][axis] - at;
    // Points go into the edges of the picked faces and of whatever shares
    // them, or a neighbour left whole would leave a hairline gap.
    let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
    let mut order: Vec<usize> = picked.iter().copied().collect();
    order.sort_unstable();
    for &f in &order {
        let ring = mesh.faces[f].ring.clone();
        for (i, &a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            let (da, db) = (off(mesh, a), off(mesh, b));
            let key = (a.min(b), a.max(b));
            if da * db < 0.0
                && da.abs() > ON_PLANE
                && db.abs() > ON_PLANE
                && !middles.contains_key(&key)
            {
                let (pa, pb) = (mesh.points[a as usize], mesh.points[b as usize]);
                let mut p = pa + (pb - pa) * (da / (da - db));
                p[axis] = at;
                let new = mesh.push_point(p);
                middles.insert(key, new);
            }
        }
    }
    for face in &mut mesh.faces {
        let n = face.ring.len();
        let mut ring = Vec::with_capacity(n + 2);
        for i in 0..n {
            let (a, b) = (face.ring[i], face.ring[(i + 1) % n]);
            ring.push(a);
            ring.extend(middles.get(&(a.min(b), a.max(b))));
        }
        face.ring = ring;
    }
    for f in order {
        split(mesh, picked, f, axis, at);
    }
}

fn split(mesh: &mut Mesh, picked: &mut HashSet<usize>, f: usize, axis: usize, at: f64) {
    let ring = mesh.faces[f].ring.clone();
    let off = |p: u32| mesh.points[p as usize][axis] - at;
    let (mut above, mut below) = (false, false);
    for &p in &ring {
        above |= off(p) > ON_PLANE;
        below |= off(p) < -ON_PLANE;
    }
    if !(above && below) {
        return;
    }
    let mut on: Vec<usize> = (0..ring.len())
        .filter(|&i| off(ring[i]).abs() <= ON_PLANE)
        .collect();
    // Along the cut, a face that's not convex goes in and out in turn.
    let normal = mesh.normal(f);
    let mut across = glam::DVec3::ZERO;
    across[axis] = 1.0;
    let line = normal.cross(across);
    on.sort_by(|&a, &b| {
        let far = |i: usize| mesh.points[ring[i] as usize].dot(line);
        far(a).total_cmp(&far(b))
    });
    let mut pieces = vec![f];
    for pair in on.as_chunks::<2>().0 {
        let (a, b) = (ring[pair[0]], ring[pair[1]]);
        let found = pieces.iter().copied().find(|&piece| {
            let ring = &mesh.faces[piece].ring;
            ring.contains(&a) && ring.contains(&b)
        });
        let Some(piece) = found else { continue };
        let ring = &mesh.faces[piece].ring;
        let place = |p: u32| ring.iter().position(|&q| q == p).unwrap_or(0);
        let (i, j) = (place(a).min(place(b)), place(a).max(place(b)));
        if j - i < 2 || ring.len() - (j - i) < 2 {
            continue;
        }
        let one: Vec<u32> = ring[i..=j].to_vec();
        let two: Vec<u32> = ring[j..].iter().chain(&ring[..=i]).copied().collect();
        let mut other = mesh.faces[piece].clone();
        other.ring = two;
        mesh.faces[piece].ring = one;
        mesh.faces.push(other);
        pieces.push(mesh.faces.len() - 1);
        picked.insert(mesh.faces.len() - 1);
    }
}
