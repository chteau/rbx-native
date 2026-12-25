//! Carve and join, through the same booleans unions use.

use glam::DVec3;
use rbx_csg::bsp::{Plane, Polygon};
use rbx_csg::{Failure, Solid};

use super::heal::heal;
use super::{drop_faces, of_part, Note};
use crate::corners::triangulate;
use crate::mesh::{Face, Mesh};
use crate::shapes::append;

/// Colour, part, step and bone.
type Origin = ([u8; 3], u32, u32, u32);

/// What a face was before it went through the boolean, whose polygons only
/// carry three bytes of colour along.
#[derive(Default)]
struct Origins {
    seen: Vec<Origin>,
}

impl Origins {
    fn put(&mut self, origin: Origin) -> [u8; 3] {
        let at = self.seen.iter().position(|s| *s == origin);
        let at = at.unwrap_or_else(|| {
            self.seen.push(origin);
            self.seen.len() - 1
        });
        [at as u8, (at >> 8) as u8, (at >> 16) as u8]
    }

    fn get(&self, [a, b, c]: [u8; 3]) -> Origin {
        self.seen[usize::from(a) | usize::from(b) << 8 | usize::from(c) << 16]
    }
}

fn solid(mesh: &Mesh, faces: &[usize], origins: &mut Origins) -> Solid {
    let mut polygons = Vec::new();
    for &f in faces {
        let face = &mesh.faces[f];
        let color = origins.put((face.color, face.part, face.step, face.bone));
        for triangle in triangulate(mesh, f) {
            let [a, b, c] = triangle.map(|p| mesh.points[p as usize]);
            if let Some(plane) = Plane::from_points(a, b, c) {
                polygons.push(Polygon {
                    vertices: vec![a, b, c],
                    plane,
                    color,
                });
            }
        }
    }
    Solid { polygons }
}

fn back(solid: &Solid, origins: &Origins, of: &Mesh) -> Result<Mesh, String> {
    let mut mesh = Mesh {
        parts: of.parts.clone(),
        bones: of.bones.clone(),
        ..Mesh::default()
    };
    for polygon in &solid.polygons {
        let (color, part, step, bone) = origins.get(polygon.color);
        let ring = polygon
            .vertices
            .iter()
            .map(|p| mesh.push_point(*p))
            .collect();
        mesh.faces.push(Face {
            ring,
            color,
            part,
            step,
            bone,
            last: true,
        });
    }
    if heal(&mut mesh) {
        Ok(mesh)
    } else {
        Err(why(Failure::Leaky))
    }
}

fn why(failure: Failure) -> String {
    match failure {
        Failure::Empty => "nothing is left after that".into(),
        Failure::TooComplex => "these shapes have too many faces for this".into(),
        Failure::Leaky | Failure::Inverted => {
            "these shapes don't cut cleanly; move one a little so their faces don't lie in each other"
                .into()
        }
    }
}

fn bounds(mesh: &Mesh, faces: &[usize]) -> (DVec3, DVec3) {
    let points = faces.iter().flat_map(|&f| &mesh.faces[f].ring);
    points.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), &p| {
        let p = mesh.points[p as usize];
        (lo.min(p), hi.max(p))
    })
}

fn meet(a: (DVec3, DVec3), b: (DVec3, DVec3)) -> bool {
    a.0.cmplt(b.1).all() && b.0.cmplt(a.1).all()
}

pub(super) fn carve(mesh: &mut Mesh, tool: &str, from: Option<&str>) -> Result<Note, String> {
    if from == Some(tool) {
        return Err("a shape can't be carved out of itself".into());
    }
    let tools = of_part(mesh, Some(tool))?;
    let rest: Vec<usize> = match from {
        Some(_) => of_part(mesh, from)?,
        None => (0..mesh.faces.len())
            .filter(|f| !tools.contains(f))
            .collect(),
    };
    if rest.is_empty() {
        return Err("there's nothing but the tool here".into());
    }
    let mut origins = Origins::default();
    let shells: Vec<_> = mesh
        .regions(&tools)
        .into_iter()
        .map(|shell| (bounds(mesh, &shell), solid(mesh, &shell, &mut origins)))
        .collect();
    let mut gone = tools;
    let mut made = Vec::new();
    // One shape at a time, and only those the tool reaches: the others keep
    // their faces as they were.
    for shell in mesh.regions(&rest) {
        let mut size = bounds(mesh, &shell);
        size.0 -= 1e-6;
        size.1 += 1e-6;
        let cutters: Vec<_> = shells.iter().filter(|(b, _)| meet(*b, size)).collect();
        if cutters.is_empty() {
            continue;
        }
        let mut left = solid(mesh, &shell, &mut origins);
        for (_, cutter) in cutters {
            left = left.subtract(cutter.clone()).map_err(why)?;
        }
        gone.extend(&shell);
        match left.finish(None) {
            Ok(solid) => {
                let mut cut = back(&solid, &origins, mesh)?;
                // The hole's walls are part of what it was cut from, in the
                // tool's colour: picking the shape has to pick all of it.
                let own = mesh.faces[shell[0]].part;
                let tool = mesh.part_id(tool);
                for face in cut.faces.iter_mut().filter(|f| f.part == tool) {
                    face.part = own;
                }
                made.push(cut);
            }
            Err(Failure::Empty) => {}
            Err(failure) => return Err(why(failure)),
        }
    }
    let missed = made.is_empty() && gone.len() == mesh.faces.len();
    if missed {
        return Err(why(Failure::Empty));
    }
    let note = made
        .is_empty()
        .then(|| format!("\"{tool}\" doesn't reach anything, so nothing was carved"));
    mesh.faces.iter_mut().for_each(|f| f.last = false);
    drop_faces(mesh, &gone);
    for part in made {
        append(mesh, part, None);
    }
    super::bevel::compact(mesh);
    Ok(note)
}

pub(super) fn join(mesh: &mut Mesh) -> Result<Note, String> {
    let all: Vec<usize> = (0..mesh.faces.len()).collect();
    let mut origins = Origins::default();
    let mut shells = mesh.regions(&all).into_iter();
    let first = shells.next().unwrap_or_default();
    let mut whole = solid(mesh, &first, &mut origins);
    for shell in shells {
        let next = solid(mesh, &shell, &mut origins);
        whole = whole.union(next).map_err(why)?;
    }
    let joined = whole.finish(None).map_err(why)?;
    *mesh = back(&joined, &origins, mesh)?;
    Ok(None)
}
