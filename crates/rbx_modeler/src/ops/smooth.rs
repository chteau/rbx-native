//! Smooth: Catmull-Clark, the usual way to round a rough shape into a
//! soft one. Every face becomes four-sided.

use std::collections::HashMap;

use glam::DVec3;

use super::{drop_faces, of_part, Note};
use crate::mesh::{sides, Face, Mesh};

pub(super) fn smooth(mesh: &mut Mesh, part: Option<&str>, times: u32) -> Result<Note, String> {
    if !(1..=4).contains(&times) {
        return Err("`times` goes from 1 to 4, each one is four times the faces".into());
    }
    for _ in 0..times {
        let faces = of_part(mesh, part)?;
        let corners: usize = faces.iter().map(|&f| mesh.faces[f].ring.len()).sum();
        if corners > crate::MAX_FACES {
            return Err("that's too many faces to smooth again".into());
        }
        once(mesh, &faces)?;
    }
    super::bevel::compact(mesh);
    Ok(None)
}

fn once(mesh: &mut Mesh, faces: &[usize]) -> Result<(), String> {
    let mut edge_faces: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    let mut around: HashMap<u32, (DVec3, u32)> = HashMap::new();
    let centers: HashMap<usize, DVec3> = faces.iter().map(|&f| (f, mesh.center(f))).collect();
    for &f in faces {
        for (a, b) in sides(&mesh.faces[f].ring) {
            edge_faces.entry((a.min(b), a.max(b))).or_default().push(f);
            let slot = around.entry(a).or_default();
            slot.0 += centers[&f];
            slot.1 += 1;
        }
    }
    if edge_faces.values().any(|f| f.len() != 2) {
        return Err("only a closed shape can be smoothed".into());
    }
    let mut keys: Vec<(u32, u32)> = edge_faces.keys().copied().collect();
    keys.sort_unstable();
    let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
    let mut edge_sum: HashMap<u32, DVec3> = HashMap::new();
    let old = mesh.points.clone();
    for (a, b) in keys {
        let (pa, pb) = (old[a as usize], old[b as usize]);
        let two = &edge_faces[&(a, b)];
        let p = (pa + pb + centers[&two[0]] + centers[&two[1]]) / 4.0;
        middles.insert((a, b), mesh.push_point(p));
        for p in [a, b] {
            *edge_sum.entry(p).or_default() += (pa + pb) / 2.0;
        }
    }
    for (&p, &(sum, count)) in &around {
        let n = f64::from(count);
        let at = old[p as usize];
        mesh.points[p as usize] = (sum / n + 2.0 * edge_sum[&p] / n + at * (n - 3.0)) / n;
    }
    for &f in faces {
        let face = mesh.faces[f].clone();
        let middle = mesh.push_point(centers[&f]);
        let n = face.ring.len();
        for i in 0..n {
            let (u, v, w) = (
                face.ring[(i + n - 1) % n],
                face.ring[i],
                face.ring[(i + 1) % n],
            );
            let between = |a: u32, b: u32| middles[&(a.min(b), a.max(b))];
            mesh.faces.push(Face {
                ring: vec![v, between(v, w), middle, between(u, v)],
                last: true,
                ..face
            });
        }
    }
    drop_faces(mesh, faces);
    Ok(())
}
