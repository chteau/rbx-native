//! Closing the hairlines a boolean leaves. It calls a gap nobody could see
//! good enough; Studio doesn't, and draws a stand-in box for the whole model.

use std::collections::HashMap;

use glam::DVec3;

use crate::mesh::{sides, Face, Mesh};

/// How far off an edge a point may lie and still belong on it.
const GAP: f64 = 2e-3;

type Edge = (u32, u32);

/// Every edge with nothing on its other side, and a face it belongs to.
fn open_edges(mesh: &Mesh) -> Vec<(Edge, usize)> {
    let mut count: HashMap<Edge, i32> = HashMap::new();
    for face in &mesh.faces {
        for edge in sides(&face.ring) {
            *count.entry(edge).or_default() += 1;
        }
    }
    let mut open = Vec::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        for (a, b) in sides(&face.ring) {
            let twins = count.get(&(b, a)).copied().unwrap_or(0);
            let own = count.get_mut(&(a, b));
            if let Some(own) = own.filter(|own| **own > twins) {
                *own -= 1;
                open.push(((a, b), f));
            }
        }
    }
    open
}

/// Seals `mesh`. `false` when something larger than a hairline is missing.
pub(super) fn heal(mesh: &mut Mesh) -> bool {
    for near in [2e-4, 1e-3] {
        mesh.weld_within(near);
        split_at_points(mesh);
        if mesh.closed() {
            return true;
        }
    }
    fill(mesh);
    mesh.closed()
}

/// Puts the open points that lie along an open edge into it.
fn split_at_points(mesh: &mut Mesh) {
    let open = open_edges(mesh);
    let mut points: Vec<u32> = open.iter().flat_map(|((a, b), _)| [*a, *b]).collect();
    points.sort_unstable();
    points.dedup();
    let at = |p: u32| mesh.points[p as usize];
    let mut add: HashMap<(usize, Edge), Vec<(f64, u32)>> = HashMap::new();
    for &((a, b), f) in &open {
        let line = at(b) - at(a);
        let length = line.length();
        for &p in points.iter().filter(|&&p| p != a && p != b) {
            let along = (at(p) - at(a)).dot(line) / length;
            let foot = at(a) + line * (along / length);
            if along > 0.0
                && along < length
                && foot.distance(at(p)) < GAP
                && !mesh.faces[f].ring.contains(&p)
            {
                add.entry((f, (a, b))).or_default().push((along, p));
            }
        }
    }
    for ((f, (a, _)), mut points) in add {
        points.sort_by(|x, y| x.0.total_cmp(&y.0));
        let ring = &mut mesh.faces[f].ring;
        if let Some(i) = ring.iter().position(|&p| p == a) {
            ring.splice(i + 1..i + 1, points.into_iter().map(|(_, p)| p));
        }
    }
}

/// Covers what's still open, if it's only a sliver.
fn fill(mesh: &mut Mesh) {
    let mut open: Vec<(Edge, usize)> = open_edges(mesh)
        .into_iter()
        .map(|((a, b), f)| ((b, a), f))
        .collect();
    while let Some(((start, mut at), f)) = open.pop() {
        let mut ring = vec![start];
        while at != start {
            ring.push(at);
            match open.iter().position(|((a, _), _)| *a == at) {
                Some(next) => at = open.swap_remove(next).0 .1,
                None => break,
            }
        }
        if at == start && ring.len() > 2 && thin(mesh, &ring) {
            mesh.faces.push(Face {
                ring,
                ..mesh.faces[f].clone()
            });
        }
    }
}

fn thin(mesh: &Mesh, ring: &[u32]) -> bool {
    let points: Vec<DVec3> = mesh.ring_points(ring);
    let round: f64 = (0..points.len())
        .map(|i| points[i].distance(points[(i + 1) % points.len()]))
        .sum();
    crate::mesh::newell(&points).length() < round * GAP * 2.0
}
