//! Push and inset: a patch of faces lifted off or shrunk, with walls
//! between it and what it left.

use std::collections::HashMap;

use glam::DVec3;

use super::{mark, middle, points_of, Note};
use crate::mesh::{sides, Face, Mesh};

/// Gives the patch its own points along its border, walls it in, and
/// answers the border's edges with their new points.
fn detach(mesh: &mut Mesh, region: &[usize]) -> Vec<[u32; 2]> {
    let inside: HashMap<(u32, u32), usize> = region
        .iter()
        .flat_map(|&f| sides(&mesh.faces[f].ring).map(move |e| (e, f)))
        .collect();
    let border: Vec<((u32, u32), usize)> = region
        .iter()
        .flat_map(|&f| sides(&mesh.faces[f].ring).map(move |e| (e, f)))
        .filter(|((a, b), _)| !inside.contains_key(&(*b, *a)))
        .collect();
    let mut new: HashMap<u32, u32> = HashMap::new();
    for ((a, _), _) in &border {
        if !new.contains_key(a) {
            let copy = mesh.push_point(mesh.points[*a as usize]);
            new.insert(*a, copy);
        }
    }
    for &f in region {
        for p in &mut mesh.faces[f].ring {
            *p = new.get(p).copied().unwrap_or(*p);
        }
    }
    border
        .into_iter()
        .map(|((a, b), f)| {
            let (na, nb) = (new[&a], new[&b]);
            mesh.faces.push(Face {
                ring: vec![a, b, nb, na],
                ..mesh.faces[f].clone()
            });
            [na, nb]
        })
        .collect()
}

fn facing(mesh: &Mesh, region: &[usize]) -> DVec3 {
    region
        .iter()
        .map(|&f| mesh.area_vector(f))
        .sum::<DVec3>()
        .normalize_or_zero()
}

pub(super) fn push(mesh: &mut Mesh, faces: &[usize], by: f64, scale: f64) -> Result<(), String> {
    if scale < 0.0 {
        return Err("`scale` can't be below 0".into());
    }
    for region in mesh.regions(faces) {
        let way = facing(mesh, &region);
        if way == DVec3::ZERO {
            return Err("these faces look every way at once, pick one side of the shape".into());
        }
        detach(mesh, &region);
        let points = points_of(mesh, &region);
        let middle = middle(mesh, &points);
        for p in points {
            let p = &mut mesh.points[p as usize];
            *p = middle + (*p - middle) * scale + way * by;
        }
    }
    mark(mesh, faces);
    if scale == 0.0 {
        mesh.weld();
    }
    Ok(())
}

pub(super) fn inset(mesh: &mut Mesh, faces: &[usize], by: f64, each: bool) -> Result<Note, String> {
    if by.is_nan() || by <= 0.0 {
        return Err("`by` has to be above 0".into());
    }
    let regions = if each {
        faces.iter().map(|&f| vec![f]).collect()
    } else {
        mesh.regions(faces)
    };
    let mut narrowed = None;
    for region in regions {
        let border = detach(mesh, &region);
        if border.is_empty() {
            return Err("these faces are a whole shape, there's no edge to come in from".into());
        }
        let way = facing(mesh, &region);
        let at = |p: u32| mesh.points[p as usize];
        // Each border point moves in along both edges it joins, so every
        // edge ends up exactly `by` from where it was.
        let mut inward: HashMap<u32, (DVec3, DVec3)> = HashMap::new();
        for [a, b] in &border {
            let side = way.cross(at(*b) - at(*a)).normalize_or_zero();
            inward.entry(*b).or_default().0 = side;
            inward.entry(*a).or_default().1 = side;
        }
        let mut most = f64::MAX;
        for [a, b] in &border {
            let length = at(*b).distance(at(*a));
            let lean = |p: u32| {
                let (one, two) = inward[&p];
                (one + two) / (1.0 + one.dot(two)).max(0.2)
            };
            let along = (at(*b) - at(*a)).normalize_or_zero();
            let shrink = lean(*a).dot(along) - lean(*b).dot(along);
            if shrink > 1e-6 {
                most = most.min(length / shrink * 0.95);
            }
        }
        let width = by.min(most);
        if width < by {
            narrowed = Some(format!("the inset only had room for {width:.3}"));
        }
        for (p, (one, two)) in inward {
            let lean = (one + two) / (1.0 + one.dot(two)).max(0.2);
            mesh.points[p as usize] += lean * width;
        }
    }
    mark(mesh, faces);
    Ok(narrowed)
}
