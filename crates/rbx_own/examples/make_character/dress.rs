//! From bare triangles to what a file holds: normals, a place in the
//! picture, and the joints that carry each point.

use std::collections::HashMap;
use std::f32::consts::TAU;

use glam::Vec3;

use crate::face::{head_bones, Face};
use crate::file::{Model, Vertex};
use crate::mesh::Mesh;
use crate::skin::Piece;
use crate::{rig, sdf};

pub fn dress(piece: Piece, mesh: &Mesh) -> Model {
    let shape = piece.shape();
    let mut model = Model::default();
    let mut made = HashMap::new();
    let turns: Vec<(f32, f32)> = mesh.at.iter().map(|&p| piece.unwrap(p)).collect();
    for f in &mesh.faces {
        let middle = f.map(|v| mesh.at[v as usize]).iter().sum::<Vec3>() / 3.;
        let (about, _) = piece.unwrap(middle);
        let face = f.map(|v| {
            let (turn, down) = turns[v as usize];
            // A triangle over the back seam goes on past it, on points of
            // its own.
            let laps = ((about - turn) / TAU).round();
            *made.entry((v, laps as i32)).or_insert_with(|| {
                let at = mesh.at[v as usize];
                model.vertices.push(Vertex {
                    at,
                    normal: sdf::normal(shape, at),
                    uv: piece.uv(turn + laps * TAU, down),
                    bones: (piece.weights(at).into_iter())
                        .map(|(name, w)| (name.to_owned(), w))
                        .collect(),
                });
                model.vertices.len() as u32 - 1
            })
        });
        model.faces.push(face);
    }
    // The rig's order gives parents first.
    for joint in &rig::R15_JOINTS {
        let used = |v: &Vertex| v.bones.iter().any(|(n, w)| n == joint.part1 && *w > 1e-3);
        if model.vertices.iter().any(used) {
            let known = model.bones.iter().any(|b| b.0 == joint.part0);
            let parent = known.then(|| joint.part0.to_owned());
            let bone = (joint.part1.to_owned(), parent, Vec3::from(joint.at));
            model.bones.push(bone);
        }
    }
    model
}

/// Lays `face` on the head.
pub fn wear(head: &mut Model, face: &Face) {
    let two = head_bones().map(|(name, parent, at)| (name.into(), parent.map(Into::into), at));
    head.bones = two.to_vec();
    let bones = face.bones.iter();
    let bones = bones.map(|b| (b.name.clone(), Some(b.parent.clone()), b.at));
    head.bones.extend(bones);
    let from = head.vertices.len() as u32;
    head.vertices.extend(face.dots.iter().map(|dot| {
        // Each takes what the ones before it left, the head the rest.
        let mut left = 1f32;
        let mut bones: Vec<(String, f32)> = (dot.bones.iter())
            .map(|(name, w)| {
                let w = w.min(left);
                left -= w;
                (name.clone(), w)
            })
            .collect();
        bones.push(("Head".to_owned(), left));
        Vertex {
            at: dot.at,
            normal: dot.normal,
            uv: dot.uv,
            bones,
        }
    }));
    let faces = face.faces.iter().map(|f| f.map(|v| v + from));
    head.faces.extend(faces);
}

pub fn join(model: &mut Model, other: &Model) {
    let from = model.vertices.len() as u32;
    model.vertices.extend(other.vertices.iter().cloned());
    let faces = other.faces.iter().map(|f| f.map(|v| v + from));
    model.faces.extend(faces);
}

/// The left-hand twin of a right-hand limb.
pub fn mirrored(model: &Model) -> Model {
    let flip = |p: Vec3| Vec3::new(-p.x, p.y, p.z);
    let name = |n: &String| n.replace("Right", "Left");
    Model {
        vertices: (model.vertices.iter())
            .map(|v| Vertex {
                at: flip(v.at),
                normal: flip(v.normal),
                uv: v.uv,
                bones: v.bones.iter().map(|(n, w)| (name(n), *w)).collect(),
            })
            .collect(),
        faces: model.faces.iter().map(|f| [f[0], f[2], f[1]]).collect(),
        bones: (model.bones.iter())
            .map(|(n, parent, at)| (name(n), parent.as_ref().map(name), flip(*at)))
            .collect(),
    }
}
