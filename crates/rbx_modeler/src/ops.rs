//! One step done to the mesh.

mod bevel;
mod bone;
mod copy;
mod cover;
mod deform;
mod heal;
mod paint;
mod region;
mod slice;
mod smooth;
mod solid;

use glam::{DMat3, DVec3};

use crate::forms;
use crate::mesh::Mesh;
use crate::select::Select;
use crate::shapes;
use crate::step::Step;

type Note = Option<String>;

/// Does `step`. The answer is something worth telling when it went another
/// way than asked.
pub(crate) fn apply(mesh: &mut Mesh, step: &Step) -> Result<Note, String> {
    let shell = match step {
        Step::Box { size, look } => Some((shapes::block(*size)?, look)),
        Step::Cylinder {
            radius,
            height,
            top,
            sides,
            look,
        } => {
            let top = top.unwrap_or(*radius);
            Some((shapes::cylinder(*radius, top, *height, *sides)?, look))
        }
        Step::Ball { size, detail, look } => Some((shapes::ball(*size, *detail)?, look)),
        Step::Lathe {
            profile,
            sides,
            look,
        } => Some((shapes::lathe(profile, *sides)?, look)),
        Step::Outline {
            points,
            depth,
            look,
        } => Some((shapes::outline(points, *depth)?, look)),
        Step::Tube {
            path,
            radius,
            sides,
            look,
        } => Some((shapes::tube(path, radius, *sides)?, look)),
        Step::Hull { points, look } => Some((forms::hull(points)?, look)),
        Step::Loft {
            sections,
            sides,
            look,
        } => Some((forms::loft(sections, *sides)?, look)),
        Step::Spike {
            length,
            width,
            thick,
            base,
            belly,
            bend,
            cuts,
            look,
            ..
        } => {
            let shell = forms::spike(*length, *width, *thick, *base, *belly, *bend, *cuts)?;
            Some((shell, look))
        }
        Step::Sheet {
            points,
            thick,
            look,
        } => Some((forms::sheet(points, *thick)?, look)),
        _ => None,
    };
    if let Some((shell, look)) = shell {
        mesh.faces.iter_mut().for_each(|f| f.last = false);
        shapes::place(mesh, shell, look, step.word());
        if let Step::Spike { tip: Some(tip), .. } = step {
            forms::fade(mesh, *tip);
        }
        return Ok(None);
    }
    if mesh.faces.is_empty() {
        return Err(format!(
            "nothing to {} yet, start with a shape",
            step.word()
        ));
    }
    match step {
        Step::Push { faces, by, scale } => {
            region::push(mesh, &faces.pick(mesh)?, *by, *scale)?;
            Ok(None)
        }
        Step::Inset { faces, by, each } => region::inset(mesh, &faces.pick(mesh)?, *by, *each),
        Step::Move { faces, by } => {
            let by = DVec3::from(*by);
            shift(mesh, faces, |p, _| p + by, None)
        }
        Step::Turn { faces, by, about } => {
            let turn = shapes::turned(*by);
            shift(mesh, faces, |p, c| c + turn * (p - c), *about)
        }
        Step::Scale { faces, by, about } => {
            if by.contains(&0.0) {
                return Err("scaling by 0 leaves nothing".into());
            }
            let by = DMat3::from_diagonal(DVec3::from(*by));
            let flips = by.determinant() < 0.0;
            if flips && !faces.is_all() {
                return Err("a negative scale only works on the whole model".into());
            }
            let note = shift(mesh, faces, |p, c| c + by * (p - c), *about)?;
            if flips {
                mesh.faces.iter_mut().for_each(|f| f.ring.reverse());
            }
            Ok(note)
        }
        Step::Bevel {
            faces,
            width,
            rounds,
            sharper_than,
        } => bevel::bevel(mesh, &faces.pick(mesh)?, *width, *rounds, *sharper_than),
        Step::Slice { faces, axis, at } => slice::slice(mesh, &faces.pick(mesh)?, *axis, at),
        Step::Smooth { part, times } => smooth::smooth(mesh, part.as_deref(), *times),
        Step::Mirror { axis, at, part } => copy::mirror(mesh, *axis, *at, part.as_deref()),
        Step::Repeat {
            count,
            by,
            turn,
            about,
            part,
        } => copy::repeat(mesh, *count, *by, *turn, *about, part.as_deref()),
        Step::Carve { tool, from } => solid::carve(mesh, tool, from.as_deref()),
        Step::Join {} => solid::join(mesh),
        Step::Bend {
            degrees,
            axis,
            part,
        } => deform::bend(mesh, *degrees, *axis, part.as_deref()),
        Step::Twist { degrees, part } => deform::twist(mesh, *degrees, part.as_deref()),
        Step::Taper { top, part } => deform::taper(mesh, *top, part.as_deref()),
        Step::Rough {
            by,
            size,
            seed,
            part,
        } => deform::rough(mesh, *by, *size, *seed, part.as_deref()),
        Step::Paint {
            faces,
            color,
            to,
            along,
            vary,
            seed,
        } => {
            let picked = faces.pick(mesh)?;
            paint::paint(mesh, &picked, *color, *to, *along, *vary, *seed)
        }
        Step::Cover {
            with,
            faces,
            spacing,
            rows,
            along,
            lift,
            vary,
            seed,
        } => {
            let picked = faces.pick(mesh)?;
            let lay = cover::Lay {
                spacing: *spacing,
                rows: rows.unwrap_or(*spacing),
                along: DVec3::from(*along),
                lift: *lift,
                vary: *vary,
                seed: *seed,
            };
            cover::cover(mesh, with, &picked, &lay)
        }
        Step::Bone {
            name,
            at,
            parent,
            faces,
            cut,
            mirror,
        } => {
            let ask = bone::Ask {
                name,
                at: at.map(DVec3::from),
                parent: parent.as_deref(),
                cut: *cut,
            };
            bone::bone(mesh, faces, &ask, *mirror)
        }
        Step::Remove { part } => {
            let gone = of_part(mesh, Some(part))?;
            drop_faces(mesh, &gone);
            Ok(None)
        }
        // The shapes, done above.
        _ => Ok(None),
    }
}

/// Moves the points of the faces picked; `to` gets each point and the
/// middle it turns or scales about.
fn shift(
    mesh: &mut Mesh,
    faces: &Select,
    to: impl Fn(DVec3, DVec3) -> DVec3,
    about: Option<[f64; 3]>,
) -> Result<Note, String> {
    let picked = faces.pick(mesh)?;
    let points = points_of(mesh, &picked);
    let middle = about.map_or_else(|| middle(mesh, &points), DVec3::from);
    for p in points {
        let p = &mut mesh.points[p as usize];
        *p = to(*p, middle);
    }
    mark(mesh, &picked);
    Ok(None)
}

fn points_of(mesh: &Mesh, faces: &[usize]) -> Vec<u32> {
    let mut points: Vec<u32> = faces
        .iter()
        .flat_map(|&f| mesh.faces[f].ring.iter().copied())
        .collect();
    points.sort_unstable();
    points.dedup();
    points
}

/// The middle of the box round `points`.
fn middle(mesh: &Mesh, points: &[u32]) -> DVec3 {
    let all = points.iter().map(|&p| mesh.points[p as usize]);
    let (lo, hi) = all.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
        (lo.min(p), hi.max(p))
    });
    (lo + hi) / 2.0
}

fn mark(mesh: &mut Mesh, faces: &[usize]) {
    mesh.faces.iter_mut().for_each(|f| f.last = false);
    for &f in faces {
        mesh.faces[f].last = true;
    }
}

/// The faces of the shape called `part`, or all of them.
fn of_part(mesh: &Mesh, part: Option<&str>) -> Result<Vec<usize>, String> {
    Select {
        part: part.map(str::to_owned),
        ..Select::default()
    }
    .pick(mesh)
}

fn drop_faces(mesh: &mut Mesh, gone: &[usize]) {
    let gone: std::collections::HashSet<usize> = gone.iter().copied().collect();
    let mut at = 0;
    mesh.faces.retain(|_| {
        at += 1;
        !gone.contains(&(at - 1))
    });
}
