//! Writes Roblox's mesh format, so our character loads like any mesh:
//! version 4 with bones, version 5 where a face comes with them, version 2
//! without either.

use glam::{Vec2, Vec3};

use crate::face::Pull;

#[derive(Clone)]
pub struct Vertex {
    pub at: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    /// Bone names and weights, the heaviest four counting.
    pub bones: Vec<(String, f32)>,
}

#[derive(Default, Clone)]
pub struct Model {
    pub vertices: Vec<Vertex>,
    pub faces: Vec<[u32; 3]>,
    /// Name, parent's name and place of every bone, parents first.
    pub bones: Vec<(String, Option<String>, Vec3)>,
}

const SLOTS: usize = 26;

fn words(out: &mut Vec<u8>, values: impl IntoIterator<Item = f32>) {
    out.extend(values.into_iter().flat_map(f32::to_le_bytes));
}

fn vertices(out: &mut Vec<u8>, model: &Model, from: Vec3) {
    for v in &model.vertices {
        let p = v.at - from;
        words(out, p.to_array());
        words(out, v.normal.to_array());
        words(out, v.uv.to_array());
        out.extend([0, 0, 0, 127, 255, 255, 255, 255]);
    }
}

fn faces(out: &mut Vec<u8>, model: &Model) {
    out.extend(model.faces.iter().flatten().flat_map(|i| i.to_le_bytes()));
}

/// Four slots and weights that add up to 255.
fn envelope(model: &Model, bones: &[(String, f32)]) -> [u8; 8] {
    let slot = |name: &str| model.bones.iter().position(|b| b.0 == name).unwrap() as u8;
    let mut all: Vec<(u8, f32)> = (bones.iter())
        .filter(|b| b.1 > 1e-3)
        .map(|(name, w)| (slot(name), *w))
        .collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.truncate(4);
    let sum: f32 = all.iter().map(|b| b.1).sum();
    let mut out = [0u8; 8];
    let mut left = 255u8;
    for (i, (slot, w)) in all.iter().enumerate().rev() {
        let w = match i {
            0 => left,
            _ => ((w / sum * 255.).round() as u8).min(left),
        };
        left -= w;
        out[i] = *slot;
        out[i + 4] = w;
    }
    out
}

/// `model` as a file, its points measured from `from`.
pub fn write(model: &Model, from: Vec3, pulls: &[Pull]) -> Vec<u8> {
    let (points, triangles) = (model.vertices.len() as u32, model.faces.len() as u32);
    if model.bones.is_empty() {
        let mut out = b"version 2.00\n".to_vec();
        out.extend([12, 0, 40, 12]);
        out.extend(points.to_le_bytes());
        out.extend(triangles.to_le_bytes());
        vertices(&mut out, model, from);
        faces(&mut out, model);
        return out;
    }
    let mut names = Vec::new();
    let mut starts = Vec::new();
    for (name, ..) in &model.bones {
        starts.push(names.len() as u32);
        names.extend(name.bytes().chain([0]));
    }
    let count = model.bones.len();
    assert!(count <= SLOTS);
    let facs = match pulls.is_empty() {
        true => Vec::new(),
        false => facs(pulls),
    };
    let mut out = match facs.is_empty() {
        true => b"version 4.00\n\x18\0".to_vec(),
        false => b"version 5.00\n\x20\0".to_vec(),
    };
    out.extend(0u16.to_le_bytes());
    out.extend(points.to_le_bytes());
    out.extend(triangles.to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend((count as u16).to_le_bytes());
    out.extend((names.len() as u32).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend([1, 0]);
    if !facs.is_empty() {
        out.extend(1u32.to_le_bytes());
        out.extend((facs.len() as u32).to_le_bytes());
    }
    vertices(&mut out, model, from);
    for v in &model.vertices {
        out.extend(envelope(model, &v.bones));
    }
    faces(&mut out, model);
    out.extend(0u32.to_le_bytes());
    out.extend(triangles.to_le_bytes());
    for (i, (_, parent, at)) in model.bones.iter().enumerate() {
        let parent = (parent.as_ref())
            .and_then(|name| model.bones.iter().position(|b| b.0 == *name))
            .map_or(u16::MAX, |i| i as u16);
        out.extend(starts[i].to_le_bytes());
        out.extend(parent.to_le_bytes());
        out.extend(parent.to_le_bytes());
        words(&mut out, [0.]);
        words(&mut out, [1., 0., 0., 0., 1., 0., 0., 0., 1.]);
        words(&mut out, (*at - from).to_array());
    }
    out.extend(&names);
    for word in [0, triangles, 0, points, count as u32] {
        out.extend(word.to_le_bytes());
    }
    for slot in 0..SLOTS {
        let bone = if slot < count { slot as u16 } else { u16::MAX };
        out.extend(bone.to_le_bytes());
    }
    out.extend(facs);
    out
}

/// `names`, each once, in the order they first come.
fn once<'a>(names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut unique = Vec::new();
    for name in names {
        if !unique.contains(&name) {
            unique.push(name);
        }
    }
    unique
}

/// The block that says what each face control does to each bone.
fn facs(pulls: &[Pull]) -> Vec<u8> {
    let bones = once(pulls.iter().map(|p| p.bone.as_str()));
    let controls = once(pulls.iter().map(|p| p.control));
    let mut moves = Vec::new();
    for axis in 0..6 {
        moves.extend(1u16.to_le_bytes());
        moves.extend((bones.len() as u32).to_le_bytes());
        moves.extend((controls.len() as u32).to_le_bytes());
        for bone in &bones {
            for control in &controls {
                let sum: f32 = (pulls.iter())
                    .filter(|p| p.bone == *bone && p.control == *control)
                    .map(|p| match axis {
                        0..3 => p.by[axis],
                        _ => p.turn[axis - 3],
                    })
                    .sum();
                words(&mut moves, [sum]);
            }
        }
    }
    let stored = |name: &&str| {
        let found = rbx_mesh::CONTROL_NAMES.iter().find(|c| c.0 == *name);
        found.expect("a FaceControls property").1
    };
    let text = |names: Vec<&str>| -> Vec<u8> {
        (names.iter()).flat_map(|n| n.bytes().chain([0])).collect()
    };
    let controls = text(controls.iter().map(stored).collect());
    let bones = text(bones);
    let mut out = Vec::new();
    out.extend((bones.len() as u32).to_le_bytes());
    out.extend((controls.len() as u32).to_le_bytes());
    out.extend((moves.len() as u64).to_le_bytes());
    out.extend([0; 8]);
    out.extend(bones);
    out.extend(controls);
    out.extend(moves);
    out
}
