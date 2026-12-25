//! Bevel: every sharp edge becomes a strip and every corner it ends in a
//! small face. Faces only slide along themselves, so nothing opens up.

use std::collections::{HashMap, HashSet};

use glam::DVec3;

use super::{drop_faces, Note};
use crate::mesh::{sides, Face, Mesh};
use crate::shapes::append;

const MAX_ROUNDS: u32 = 3;
/// Edges of a strip bent less than this are round enough already.
const FLAT: f64 = 4.0;

type Edge = (u32, u32);

pub(super) fn bevel(
    mesh: &mut Mesh,
    faces: &[usize],
    width: f64,
    rounds: u32,
    sharper_than: f64,
) -> Result<Note, String> {
    if width.is_nan() || width <= 0.0 {
        return Err("`width` has to be above 0".into());
    }
    if !(1..=MAX_ROUNDS).contains(&rounds) {
        return Err(format!("`rounds` goes from 1 to {MAX_ROUNDS}"));
    }
    // Only the shapes the faces belong to: every corner there is rebuilt,
    // and the others have no reason to change.
    let all: Vec<usize> = (0..mesh.faces.len()).collect();
    let wanted: HashSet<usize> = faces.iter().copied().collect();
    let mut shells = mesh.regions(&all);
    shells.retain(|shell| shell.iter().any(|f| wanted.contains(f)));
    let mut taken = shells.concat();
    taken.sort_unstable();
    let mut whole = std::mem::take(mesh);
    *mesh = Mesh {
        points: whole.points.clone(),
        faces: taken.iter().map(|&f| whole.faces[f].clone()).collect(),
        parts: whole.parts.clone(),
        bones: whole.bones.clone(),
    };
    let picked: HashSet<usize> = (0..taken.len())
        .filter(|&at| wanted.contains(&taken[at]))
        .collect();
    drop_faces(&mut whole, &taken);
    whole.faces.iter_mut().for_each(|f| f.last = false);

    let mut sharp = sharp_edges(mesh, &picked, sharper_than);
    if sharp.is_empty() {
        return Err(format!(
            "no edge there is bent more than {sharper_than} degrees"
        ));
    }
    mesh.faces.iter_mut().for_each(|f| f.last = false);
    let mut note = None;
    let mut width = width;
    for round in 1..=rounds {
        // Cutting corners off what the last round left: these widths keep
        // every new strip touching the same circle.
        let tangent = |k: u32| (45.0 / f64::from(1 << k)).to_radians().tan();
        let share = match rounds {
            1 => 1.0,
            _ => tangent(round - 1) - tangent(round),
        };
        let done = chamfer(mesh, &sharp, width * share);
        if done < width * share * 0.999 {
            width = done / share;
            // A later round cuts what the first one made, and how much fits
            // there goes with the width asked for: no other would do better.
            if round == 1 {
                note = Some(format!("the bevel only had room for {width:.3}"));
            }
        }
        if round < rounds {
            let made = (0..mesh.faces.len())
                .filter(|&f| mesh.faces[f].last)
                .collect();
            sharp = sharp_edges(mesh, &made, FLAT);
        }
    }
    mesh.weld();
    compact(&mut whole);
    append(&mut whole, std::mem::take(mesh), None);
    *mesh = whole;
    Ok(note)
}

fn key(a: u32, b: u32) -> Edge {
    (a.min(b), a.max(b))
}

fn sharp_edges(mesh: &Mesh, near: &HashSet<usize>, degrees: f64) -> HashSet<Edge> {
    let limit = degrees.to_radians().cos();
    let normals: Vec<DVec3> = (0..mesh.faces.len()).map(|f| mesh.normal(f)).collect();
    let edges = mesh.edges();
    edges
        .iter()
        .filter_map(|(&(a, b), &f)| {
            let other = *edges.get(&(b, a))?;
            let bent = normals[f].dot(normals[other]) < limit;
            (bent && (near.contains(&f) || near.contains(&other))).then(|| key(a, b))
        })
        .collect()
}

/// Where a face's corner goes, per stud of width.
struct Moves {
    /// New points and how far each moves for a width of 1.
    points: Vec<(u32, DVec3)>,
    /// The one point a smooth edge's end becomes, for both its faces.
    ends: HashMap<Edge, usize>,
}

/// One round. Answers the width there was room for.
fn chamfer(mesh: &mut Mesh, sharp: &HashSet<Edge>, width: f64) -> f64 {
    let normals: Vec<DVec3> = (0..mesh.faces.len()).map(|f| mesh.normal(f)).collect();
    let touched: HashSet<u32> = sharp.iter().flat_map(|&(a, b)| [a, b]).collect();
    let mut moves = smooth_ends(mesh, sharp, &touched, &normals);
    // Each face's corners: the new points its own point turns into, first
    // the one on the edge coming in.
    let mut corners: Vec<Vec<[usize; 2]>> = Vec::with_capacity(mesh.faces.len());
    for (f, face) in mesh.faces.iter().enumerate() {
        let n = face.ring.len();
        let mut mine = Vec::with_capacity(n);
        for i in 0..n {
            let (u, v, w) = (
                face.ring[(i + n - 1) % n],
                face.ring[i],
                face.ring[(i + 1) % n],
            );
            let (into, out) = (sharp.contains(&key(u, v)), sharp.contains(&key(v, w)));
            mine.push(match (into, out) {
                (true, true) => {
                    let at = |p: u32| mesh.points[p as usize];
                    let one = normals[f].cross(at(v) - at(u)).normalize_or_zero();
                    let two = normals[f].cross(at(w) - at(v)).normalize_or_zero();
                    let lean = (one + two) / (1.0 + one.dot(two)).max(0.05);
                    moves.points.push((v, lean));
                    [moves.points.len() - 1; 2]
                }
                (true, false) => [moves.ends[&(v, w)]; 2],
                (false, true) => [moves.ends[&(v, u)]; 2],
                (false, false) => [moves.ends[&(v, u)], moves.ends[&(v, w)]],
            });
        }
        corners.push(mine);
    }

    let mut room = f64::MAX;
    for (face, corners) in mesh.faces.iter().zip(&corners) {
        for (i, (a, b)) in sides(&face.ring).enumerate() {
            let line = mesh.points[b as usize] - mesh.points[a as usize];
            let along = line.normalize_or_zero();
            let next = &corners[(i + 1) % corners.len()];
            let shrink = (moves.points[corners[i][1]].1 - moves.points[next[0]].1).dot(along);
            if shrink > 1e-6 {
                room = room.min(line.length() / shrink * 0.98);
            }
        }
    }
    let width = width.min(room);

    let base = mesh.points.len() as u32;
    let placed: Vec<DVec3> = moves
        .points
        .iter()
        .map(|(v, by)| mesh.points[*v as usize] + *by * width)
        .collect();
    let edges = mesh.edges();
    let mut made: Vec<Face> = Vec::new();
    // What is still open round each old point, to be filled last.
    let mut open: HashMap<u32, Vec<(usize, usize)>> = HashMap::new();
    let corner = |f: usize, p: u32| {
        let i = mesh.faces[f].ring.iter().position(|&q| q == p);
        corners[f][i.unwrap_or(0)]
    };
    for (&(a, b), &f) in &edges {
        if a > b || !sharp.contains(&(a, b)) {
            continue;
        }
        let g = edges[&(b, a)];
        let (fa, fb) = (corner(f, a)[1], corner(f, b)[0]);
        let (gb, ga) = (corner(g, b)[1], corner(g, a)[0]);
        made.push(Face {
            ring: [fb, fa, ga, gb].map(|p| base + p as u32).to_vec(),
            last: true,
            ..mesh.faces[f].clone()
        });
        open.entry(a).or_default().push((ga, fa));
        open.entry(b).or_default().push((fb, gb));
    }
    let mut owner: HashMap<u32, usize> = HashMap::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        for (&p, [into, out]) in face.ring.iter().zip(&corners[f]) {
            owner.entry(p).or_insert(f);
            if into != out {
                open.entry(p).or_default().push((*out, *into));
            }
        }
    }
    // By point, not in the map's order: the same recipe has to number its
    // faces the same way every time.
    let mut open: Vec<_> = open.into_iter().collect();
    open.sort_unstable_by_key(|(p, _)| *p);
    made.sort_unstable_by(|a, b| a.ring.cmp(&b.ring));
    for (p, open) in open {
        for ring in loops(open) {
            made.push(Face {
                ring: ring.into_iter().map(|q| base + q as u32).collect(),
                last: true,
                ..mesh.faces[owner[&p]].clone()
            });
        }
    }
    for (face, corners) in mesh.faces.iter_mut().zip(corners) {
        let mut ring: Vec<u32> = corners
            .into_iter()
            .flatten()
            .map(|p| base + p as u32)
            .collect();
        ring.dedup();
        if ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
        face.ring = ring;
    }
    mesh.points.extend(placed);
    mesh.faces.extend(made);
    compact(mesh);
    width
}

/// A point per end of each edge that stays: where the strips on either side
/// of it, if any, cross it. The two faces rarely agree to the last digit,
/// so they meet in the middle.
fn smooth_ends(
    mesh: &Mesh,
    sharp: &HashSet<Edge>,
    touched: &HashSet<u32>,
    normals: &[DVec3],
) -> Moves {
    let mut slides: HashMap<Edge, Vec<f64>> = HashMap::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        let n = face.ring.len();
        for i in 0..n {
            let (u, v, w) = (
                face.ring[(i + n - 1) % n],
                face.ring[i],
                face.ring[(i + 1) % n],
            );
            let (into, out) = (sharp.contains(&key(u, v)), sharp.contains(&key(v, w)));
            let at = |p: u32| mesh.points[p as usize];
            let (back, on) = (
                (at(u) - at(v)).normalize_or_zero(),
                (at(w) - at(v)).normalize_or_zero(),
            );
            let slide = 1.0 / on.cross(back).dot(normals[f]).max(0.1);
            for (edge, crossed) in [((v, w), into), ((v, u), out)] {
                if !sharp.contains(&key(edge.0, edge.1)) {
                    let all = slides.entry(edge).or_default();
                    if crossed {
                        all.push(slide);
                    }
                }
            }
        }
    }
    let mut moves = Moves {
        points: Vec::new(),
        ends: HashMap::new(),
    };
    let mut slides: Vec<_> = slides.into_iter().collect();
    slides.sort_unstable_by_key(|(edge, _)| *edge);
    let mut still: HashMap<u32, usize> = HashMap::new();
    for ((v, w), all) in slides {
        let id = if all.is_empty() || !touched.contains(&v) {
            *still.entry(v).or_insert_with(|| {
                moves.points.push((v, DVec3::ZERO));
                moves.points.len() - 1
            })
        } else {
            let slide = all.iter().sum::<f64>() / all.len() as f64;
            let on = (mesh.points[w as usize] - mesh.points[v as usize]).normalize_or_zero();
            moves.points.push((v, on * slide));
            moves.points.len() - 1
        };
        moves.ends.insert((v, w), id);
    }
    moves
}

/// Chains directed edges into closed rings, leaving out those that only go
/// there and back.
fn loops(mut edges: Vec<(usize, usize)>) -> Vec<Vec<usize>> {
    edges.sort_unstable();
    edges.retain(|(a, b)| a != b);
    let mut rings = Vec::new();
    while let Some((start, mut at)) = edges.pop() {
        let mut ring = vec![start];
        while at != start {
            ring.push(at);
            match edges.iter().position(|(a, _)| *a == at) {
                Some(next) => at = edges.swap_remove(next).1,
                None => break,
            }
        }
        if ring.len() > 2 {
            rings.push(ring);
        }
    }
    rings
}

/// Drops the points nothing uses.
pub(super) fn compact(mesh: &mut Mesh) {
    let mut to = vec![u32::MAX; mesh.points.len()];
    let mut kept = Vec::new();
    for face in &mut mesh.faces {
        for p in &mut face.ring {
            let slot = &mut to[*p as usize];
            if *slot == u32::MAX {
                *slot = kept.len() as u32;
                kept.push(mesh.points[*p as usize]);
            }
            *p = *slot;
        }
    }
    mesh.points = kept;
}
