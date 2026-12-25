//! Mirror and repeat.

use std::collections::HashMap;

use glam::{DAffine3, DVec3};

use super::{drop_faces, of_part, Note};
use crate::mesh::{Face, Mesh};
use crate::shapes::turned;
use crate::step::Axis;

/// Points this close to the mirror are on it.
const ON_MIRROR: f64 = 1e-4;

pub(super) fn mirror(
    mesh: &mut Mesh,
    axis: Axis,
    at: f64,
    part: Option<&str>,
) -> Result<Note, String> {
    let faces = of_part(mesh, part)?;
    let axis = axis.index();
    let on = |p: DVec3| (p[axis] - at).abs() < ON_MIRROR;
    mesh.faces.iter_mut().for_each(|f| f.last = false);
    // A face lying in the mirror is where the halves meet: with it gone and
    // its points shared, they're one shape.
    let seam: Vec<usize> = faces
        .iter()
        .copied()
        .filter(|&f| mesh.ring_points(&mesh.faces[f].ring).into_iter().all(on))
        .collect();
    let mut other: HashMap<u32, u32> = HashMap::new();
    for &f in faces.iter().filter(|f| !seam.contains(f)) {
        let mut ring = mesh.faces[f].ring.clone();
        for p in &mut ring {
            *p = *other.entry(*p).or_insert_with(|| {
                let mut q = mesh.points[*p as usize];
                if on(q) {
                    return *p;
                }
                q[axis] = 2.0 * at - q[axis];
                mesh.points.push(q);
                (mesh.points.len() - 1) as u32
            });
        }
        ring.reverse();
        let bone = crate::rig::across(mesh, mesh.faces[f].bone, axis, at);
        let face = Face {
            ring,
            bone,
            last: true,
            ..mesh.faces[f].clone()
        };
        mesh.faces.push(face);
    }
    drop_faces(mesh, &seam);
    Ok(None)
}

pub(super) fn repeat(
    mesh: &mut Mesh,
    count: u32,
    by: [f64; 3],
    turn: [f64; 3],
    about: [f64; 3],
    part: Option<&str>,
) -> Result<Note, String> {
    if !(2..=500).contains(&count) {
        return Err("`count` is how many there are in the end, from 2 to 500".into());
    }
    if by == [0.0; 3] && turn == [0.0; 3] {
        return Err("give `by` or `turn`, or every copy is in the same place".into());
    }
    let faces = of_part(mesh, part)?;
    if faces.len() * count as usize > crate::MAX_FACES {
        return Err(format!("{count} copies is too many of this shape"));
    }
    let about = DVec3::from(about);
    let step = DAffine3::from_translation(DVec3::from(by) + about)
        * DAffine3::from_mat3(turned(turn))
        * DAffine3::from_translation(-about);
    mesh.faces.iter_mut().for_each(|f| f.last = false);
    let mut whole = DAffine3::IDENTITY;
    for _ in 1..count {
        whole = step * whole;
        let mut new: HashMap<u32, u32> = HashMap::new();
        for &f in &faces {
            let mut face = mesh.faces[f].clone();
            face.last = true;
            for p in &mut face.ring {
                *p = *new.entry(*p).or_insert_with(|| {
                    mesh.points
                        .push(whole.transform_point3(mesh.points[*p as usize]));
                    (mesh.points.len() - 1) as u32
                });
            }
            mesh.faces.push(face);
        }
    }
    Ok(None)
}
