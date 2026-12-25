//! Bones: which faces move together, and about where.

use glam::DVec3;

use super::Note;
use crate::mesh::Mesh;
use crate::rig::{across, swapped, Bone, ROOT};
use crate::select::Select;
use crate::step::Axis;

/// Points looked at on each side to find where two pieces meet.
const SAMPLE: usize = 1500;

/// How much further than the nearest still counts, of the piece's length.
const RIM: f64 = 0.05;

pub(super) struct Ask<'a> {
    pub name: &'a str,
    pub at: Option<DVec3>,
    pub parent: Option<&'a str>,
    pub cut: bool,
}

pub(super) fn bone(
    mesh: &mut Mesh,
    faces: &Select,
    ask: &Ask,
    mirror: Option<Axis>,
) -> Result<Note, String> {
    let mut picked = faces.pick(mesh)?;
    let Some(axis) = mirror else {
        return one(mesh, &picked, ask);
    };
    let other = swapped(ask.name).ok_or_else(|| {
        format!(
            "to mirror a bone its name says which side it's on, like Left{0} or Right{0}",
            ask.name
        )
    })?;
    // Naming a shape and its twin picks both, so the joint's own side says
    // which of the two this bone is about.
    let at = ask
        .at
        .or_else(|| mesh.bone(ask.name).map(|b| mesh.bones[b].at));
    let side = at.map_or_else(
        || picked.iter().map(|&f| mesh.center(f)[axis.index()]).sum(),
        |at| at[axis.index()],
    );
    if side.abs() < 1e-6 {
        return Err("a mirrored bone's `at` stands on its own side, not in the middle".into());
    }
    picked.retain(|&f| mesh.center(f)[axis.index()] * side > 0.0);
    let twins = mesh.twins(&picked, axis);
    if twins.len() < picked.len() / 2 {
        return Err(format!(
            "there's nothing on the other side that matches {}, so {other} needs a step of its own",
            ask.name
        ));
    }
    let note = one(mesh, &picked, ask)?;
    let flipped = |mut p: DVec3| {
        p[axis.index()] = -p[axis.index()];
        p
    };
    let made = mesh.bone(ask.name).map(|b| mesh.bones[b].at);
    let parent = ask.parent.map(|p| swapped(p).unwrap_or(p.to_owned()));
    let parent = parent.or_else(|| {
        let held = mesh.bones[mesh.bone(ask.name)?].parent?;
        let to = across(mesh, held as u32 + 1, axis.index(), 0.0);
        Some(mesh.bones[to as usize - 1].name.clone())
    });
    let ask = Ask {
        name: &other,
        at: made.map(flipped),
        parent: parent.as_deref(),
        cut: ask.cut,
    };
    let twin = one(mesh, &twins, &ask)?;
    Ok(note.or(twin))
}

fn one(mesh: &mut Mesh, picked: &[usize], ask: &Ask) -> Result<Note, String> {
    let name = ask.name.trim();
    if name.is_empty() {
        return Err("a bone needs a `name`".into());
    }
    if name == ROOT {
        return Err(format!(
            "{ROOT} is made for you, call the first bone Body or Torso"
        ));
    }
    let picked = match ask.cut {
        true => picked.to_vec(),
        false => whole(mesh, picked),
    };
    if picked.is_empty() {
        return Err(
            "this picks less than half of any shape: pick more, or set `cut` to cut through it"
                .into(),
        );
    }
    let held = mesh.bone(name);
    let parent = match ask.parent {
        Some(parent) => {
            let found = mesh.bone(parent).ok_or_else(|| {
                let known: Vec<_> = mesh.bones.iter().map(|b| b.name.as_str()).collect();
                format!(
                    "no bone is named \"{parent}\" yet (there is: {})",
                    known.join(", ")
                )
            })?;
            Some(found)
        }
        None => match held {
            Some(held) => mesh.bones[held].parent,
            None => most(mesh, &picked),
        },
    };
    if held.is_some() && below(mesh, parent, held) {
        return Err(format!("{name} can't hang off a bone that hangs off it"));
    }
    let known = ask.at.or(held.map(|b| mesh.bones[b].at));
    let at = known.unwrap_or_else(|| joint(mesh, &picked, parent));
    let bone = Bone {
        name: name.to_owned(),
        parent,
        at,
    };
    let id = match held {
        Some(held) => {
            mesh.bones[held] = bone;
            held
        }
        None => {
            mesh.bones.push(bone);
            mesh.bones.len() - 1
        }
    };
    super::mark(mesh, &picked);
    for f in picked {
        mesh.faces[f].bone = id as u32 + 1;
    }
    Ok(None)
}

/// Whether `parent` is `bone` or anywhere under it.
fn below(mesh: &Mesh, mut parent: Option<usize>, bone: Option<usize>) -> bool {
    while let Some(at) = parent {
        if Some(at) == bone {
            return true;
        }
        parent = mesh.bones[at].parent;
    }
    false
}

/// The shapes at least half picked, whole.
fn whole(mesh: &Mesh, picked: &[usize]) -> Vec<usize> {
    let mut is = vec![false; mesh.faces.len()];
    picked.iter().for_each(|&f| is[f] = true);
    let all: Vec<usize> = (0..mesh.faces.len()).collect();
    let area = |f: &usize| mesh.area_vector(*f).length();
    let mut out = Vec::new();
    for shell in mesh.regions(&all) {
        let on: f64 = shell.iter().filter(|&&f| is[f]).map(area).sum();
        if on > 0.0 && on * 2.0 >= shell.iter().map(area).sum::<f64>() - 1e-9 {
            out.extend(shell);
        }
    }
    out.sort_unstable();
    out
}

/// The bone most of `faces` moved with until now.
fn most(mesh: &Mesh, faces: &[usize]) -> Option<usize> {
    let mut areas = vec![0.0; mesh.bones.len() + 1];
    for &f in faces {
        areas[mesh.faces[f].bone as usize] += mesh.area_vector(f).length();
    }
    let best = (0..areas.len()).max_by(|&a, &b| areas[a].total_cmp(&areas[b]))?;
    match best {
        // Shapes no bone had yet go with the first one.
        0 => (!mesh.bones.is_empty()).then_some(0),
        best => Some(best - 1),
    }
}

/// Where `faces` meet what they hang off: the middle of their points
/// nearest to it. On their own, their middle.
fn joint(mesh: &Mesh, faces: &[usize], parent: Option<usize>) -> DVec3 {
    let mut own = vec![false; mesh.faces.len()];
    faces.iter().for_each(|&f| own[f] = true);
    let points = super::points_of(mesh, faces);
    let Some(parent) = parent else {
        return super::middle(mesh, &points);
    };
    let rest: Vec<usize> = (0..mesh.faces.len())
        .filter(|&f| !own[f] && [0, parent + 1].contains(&(mesh.faces[f].bone as usize)))
        .collect();
    let rest = super::points_of(mesh, &rest);
    if rest.is_empty() {
        return super::middle(mesh, &points);
    }
    let some = |points: &[u32]| -> Vec<DVec3> {
        let step = points.len().div_ceil(SAMPLE).max(1);
        let some = points.iter().step_by(step);
        some.map(|&p| mesh.points[p as usize]).collect()
    };
    let (own, rest) = (some(&points), some(&rest));
    let mut near: Vec<(f64, DVec3)> = own
        .iter()
        .map(|p| {
            let far = rest.iter().map(|q| p.distance_squared(*q));
            (far.fold(f64::MAX, f64::min), *p)
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Everything about as near as the nearest: the rim of a neck, not the
    // one point of it that happens to touch.
    let long = own.iter().map(|p| p.distance(own[0])).fold(0.0, f64::max);
    let limit = near[0].0.sqrt() + long * RIM;
    let count = near.partition_point(|(far, _)| far.sqrt() <= limit);
    near[..count].iter().map(|(_, p)| *p).sum::<DVec3>() / count as f64
}
