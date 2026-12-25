//! A model with bones, taken apart: one closed piece for each bone, that
//! together look exactly like the whole.

use std::collections::HashMap;

use glam::DVec3;

use crate::corners::Corners;
use crate::mesh::{sides, Mesh};
use crate::shapes;

/// The part every rig hangs off, which the editor makes itself.
pub const ROOT: &str = "HumanoidRootPart";
/// How much of a cut's narrowest radius the ball in it takes up, so it stays
/// out of sight until the joint bends.
const BALL: f64 = 0.97;

#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    pub name: String,
    /// Into [`Mesh::bones`].
    pub parent: Option<usize>,
    /// The joint it turns about.
    pub at: DVec3,
}

/// What one bone moves.
#[derive(Debug, Clone)]
pub struct Piece {
    pub name: String,
    /// Into the list of pieces. None hangs off the root.
    pub parent: Option<usize>,
    pub at: [f64; 3],
    pub corners: Corners,
}

/// What a rig is likely to get wrong without a word.
pub(crate) fn loose(mesh: &Mesh) -> Vec<String> {
    let Some(first) = mesh.bones.first() else {
        return Vec::new();
    };
    let mut notes = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    for face in mesh.faces.iter().filter(|f| f.bone == 0) {
        let name = mesh.parts.get(face.part as usize).map_or("", |n| n);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if !names.is_empty() {
        notes.push(format!(
            "on no bone, so they move with {}: {}",
            first.name,
            names.join(", ")
        ));
    }
    for (at, bone) in mesh.bones.iter().enumerate() {
        if !mesh.faces.iter().any(|f| f.bone as usize == at + 1) {
            notes.push(format!("the bone {} moves nothing", bone.name));
        }
    }
    notes
}

/// `LeftPaw` for `RightPaw` and back.
pub(crate) fn swapped(name: &str) -> Option<String> {
    for (a, b) in [("Left", "Right"), ("left", "right")] {
        if name.contains(a) {
            return Some(name.replace(a, b));
        }
        if name.contains(b) {
            return Some(name.replace(b, a));
        }
    }
    None
}

/// The bone (from 1) a flipped copy of what moves with `bone` moves with:
/// the other side's, made if it isn't there, or `bone` itself when it has
/// no side.
pub(crate) fn across(mesh: &mut Mesh, bone: u32, axis: usize, at: f64) -> u32 {
    let Some(held) = (bone as usize).checked_sub(1) else {
        return 0;
    };
    let Some(name) = swapped(&mesh.bones[held].name) else {
        return bone;
    };
    if let Some(found) = mesh.bone(&name) {
        return found as u32 + 1;
    }
    let mut twin = mesh.bones[held].clone();
    twin.name = name;
    twin.at[axis] = 2.0 * at - twin.at[axis];
    twin.parent = twin
        .parent
        .map(|p| across(mesh, p as u32 + 1, axis, at) as usize - 1);
    mesh.bones.push(twin);
    mesh.bones.len() as u32
}

impl Mesh {
    pub fn bone(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }

    /// The bone a face ends up on: what no bone picked goes with the first.
    pub fn bone_of(&self, face: usize) -> Option<usize> {
        let bone = self.faces[face].bone as usize;
        (!self.bones.is_empty()).then(|| bone.saturating_sub(1))
    }

    /// The model bone by bone, from the triangles of the whole, so nothing
    /// shows where one piece ends and the next begins. Empty with no bones.
    pub fn pieces(&self, whole: &Corners) -> Vec<Piece> {
        let mut made: Vec<Making> = self.bones.iter().map(|_| Making::default()).collect();
        if made.is_empty() {
            return Vec::new();
        }
        for (t, &face) in whole.faces.iter().enumerate() {
            if let Some(bone) = self.bone_of(face as usize) {
                made[bone].take(self, whole, t);
            }
        }
        let edges = self.edges();
        let bones = self.bones.iter().zip(made).enumerate();
        bones
            .map(|(at, (bone, mut making))| {
                making.close(self, &edges, at, !whole.shades.is_empty());
                Piece {
                    name: bone.name.clone(),
                    parent: bone.parent,
                    at: bone.at.to_array(),
                    corners: making.finish(),
                }
            })
            .collect()
    }
}

type Edges = HashMap<(u32, u32), usize>;

#[derive(Default)]
struct Making {
    points: Vec<DVec3>,
    of: HashMap<u32, u32>,
    /// The point of the whole model each one was.
    from: Vec<u32>,
    out: Corners,
}

impl Making {
    fn point(&mut self, mesh: &Mesh, p: u32) -> u32 {
        *self.of.entry(p).or_insert_with(|| {
            self.points.push(mesh.points[p as usize]);
            self.from.push(p);
            self.points.len() as u32 - 1
        })
    }

    fn take(&mut self, mesh: &Mesh, whole: &Corners, t: usize) {
        let triangle = whole.triangles[t].map(|p| self.point(mesh, p));
        self.out.triangles.push(triangle);
        self.out
            .normals
            .extend_from_slice(&whole.normals[t * 3..t * 3 + 3]);
        self.out.colors.push(whole.colors[t]);
        self.out.faces.push(whole.faces[t]);
        if let Some(shades) = whole.shades.get(t * 3..t * 3 + 3) {
            self.out.shades.extend_from_slice(shades);
        }
    }

    fn add(&mut self, triangle: [u32; 3], normals: [DVec3; 3], like: usize, shade: Option<u8>) {
        self.out.triangles.push(triangle);
        let normals = normals.map(|n| n.as_vec3().to_array());
        self.out.normals.extend(normals);
        self.out.colors.push(self.out.colors[like]);
        self.out.faces.push(self.out.faces[like]);
        self.out.shades.extend(shade.into_iter().cycle().take(3));
    }

    /// Covers the holes where a shape was cut through, with a ball in each
    /// one that a bone below was cut from: a bent joint shows the ball
    /// instead of a gap.
    fn close(&mut self, mesh: &Mesh, edges: &Edges, bone: usize, shaded: bool) {
        let mut open: HashMap<(u32, u32), (i32, usize)> = HashMap::new();
        for (t, triangle) in self.out.triangles.iter().enumerate() {
            for (a, b) in sides(triangle) {
                let (key, way) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                let held = open.entry(key).or_insert((0, t));
                held.0 += way;
                held.1 = t;
            }
        }
        let mut open: Vec<((u32, u32), usize)> = open
            .into_iter()
            .filter(|(_, (way, _))| *way != 0)
            .map(|((a, b), (way, t))| (if way > 0 { (b, a) } else { (a, b) }, t))
            .collect();
        // Not in the map's order: the same recipe makes the same bytes.
        open.sort_unstable();
        while let Some(((start, mut at), like)) = open.pop() {
            let mut ring = vec![start];
            while at != start {
                ring.push(at);
                match open.iter().position(|((a, _), _)| *a == at) {
                    Some(next) => at = open.remove(next).0 .1,
                    None => break,
                }
            }
            if ring.len() < 3 {
                continue;
            }
            let (a, b) = (self.from[ring[0] as usize], self.from[ring[1] as usize]);
            // The hole runs against its own faces, so along the next piece's.
            let next = edges.get(&(a, b)).and_then(|&f| mesh.bone_of(f));
            let hangs = next.is_some() && next == mesh.bones[bone].parent;
            self.cap(&ring, like, shaded, hangs);
        }
    }

    fn cap(&mut self, ring: &[u32], like: usize, shaded: bool, ball: bool) {
        let around: Vec<DVec3> = ring.iter().map(|&p| self.points[p as usize]).collect();
        let middle = around.iter().sum::<DVec3>() / around.len() as f64;
        let out = crate::mesh::newell(&around).normalize_or(DVec3::Y);
        // As lit as the skin it is cut from.
        let shade = shaded.then(|| self.out.shades.get(like * 3).copied().unwrap_or(255));
        self.points.push(middle);
        let hub = self.points.len() as u32 - 1;
        for (a, b) in sides(ring) {
            self.add([a, b, hub], [out; 3], like, shade);
        }
        let radius = around.iter().map(|p| p.distance(middle));
        let radius = radius.fold(f64::MAX, f64::min) * BALL;
        if !ball || radius < 1e-3 {
            return;
        }
        let Ok((points, faces)) = shapes::ball([radius * 2.0; 3], 2) else {
            return;
        };
        let mut round = shapes::bare(points, faces);
        // Its six sides come with their own points.
        round.weld_within(radius * 1e-3);
        let base = self.points.len() as u32;
        self.points.extend(round.points.iter().map(|p| *p + middle));
        for face in &round.faces {
            let ring = &face.ring;
            for i in 1..ring.len() - 1 {
                let corner = [ring[0], ring[i], ring[i + 1]];
                let normals = corner.map(|p| round.points[p as usize].normalize_or_zero());
                self.add(corner.map(|p| p + base), normals, like, shade);
            }
        }
    }

    fn finish(mut self) -> Corners {
        let ends = self.points.iter();
        let (low, high) = ends.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), &p| {
            (lo.min(p), hi.max(p))
        });
        if self.points.is_empty() {
            return self.out;
        }
        let middle = (low + high) / 2.0;
        let points = self.points.iter();
        self.out.points = points.map(|p| (*p - middle).as_vec3().to_array()).collect();
        self.out.middle = middle.to_array();
        self.out.size = (high - low).to_array();
        self.out
    }
}

#[cfg(test)]
mod tests;
