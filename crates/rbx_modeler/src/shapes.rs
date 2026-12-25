//! What a shape step starts from. Each one is closed and wound outwards.

use std::f64::consts::TAU;

use glam::{DMat3, DQuat, DVec3, EulerRot};

use crate::mesh::{newell, Face, Mesh};
use crate::step::{Axis, Look, Radius};

/// Most sides or subdivisions a shape takes: a typo of 1000 is a frozen
/// editor otherwise.
const MAX_SIDES: u32 = 128;

/// Roblox's `CFrame.fromOrientation` order, what a part's `Orientation` is.
pub fn turned(degrees: [f64; 3]) -> DMat3 {
    let [x, y, z] = degrees.map(f64::to_radians);
    DMat3::from_quat(DQuat::from_euler(EulerRot::YXZ, y, x, z))
}

pub(crate) fn positive(what: &str, values: &[f64]) -> Result<(), String> {
    match values.iter().find(|v| !(**v > 0.0 && v.is_finite())) {
        Some(v) => Err(format!("{what} has to be above 0, not {v}")),
        None => Ok(()),
    }
}

pub(crate) fn sided(sides: u32) -> Result<u32, String> {
    if (3..=MAX_SIDES).contains(&sides) {
        Ok(sides)
    } else {
        Err(format!("`sides` goes from 3 to {MAX_SIDES}, not {sides}"))
    }
}

pub(crate) type Shell = (Vec<DVec3>, Vec<Vec<u32>>);

pub(crate) fn block(size: [f64; 3]) -> Result<Shell, String> {
    positive("`size`", &size)?;
    ball_of(size, 1, false)
}

pub(crate) fn ball(size: [f64; 3], detail: u32) -> Result<Shell, String> {
    positive("`size`", &size)?;
    if !(1..=32).contains(&detail) {
        return Err(format!("`detail` goes from 1 to 32, not {detail}"));
    }
    ball_of(size, detail, true)
}

/// A box of `n` by `n` faces a side, blown up into a ball if `round`.
/// Its points double along the box's edges; the weld after joins them.
fn ball_of(size: [f64; 3], n: u32, round: bool) -> Result<Shell, String> {
    let (mut points, mut rings) = (Vec::new(), Vec::new());
    for axis in 0..3 {
        for way in [-1.0, 1.0] {
            let out = DVec3::from_array(std::array::from_fn(|i| if i == axis { way } else { 0.0 }));
            let right = DVec3::from_array(std::array::from_fn(|i| {
                if i == (axis + 1) % 3 {
                    1.0
                } else {
                    0.0
                }
            }));
            let up = out.cross(right);
            let base = points.len() as u32;
            for row in 0..=n {
                for column in 0..=n {
                    let [u, v] = [column, row].map(|c| f64::from(c) / f64::from(n) * 2.0 - 1.0);
                    let p = if round {
                        // Even steps of angle, not of width: the faces come
                        // out nearly the same size all over.
                        let q = std::f64::consts::FRAC_PI_4;
                        (out + right * (u * q).tan() + up * (v * q).tan()).normalize()
                    } else {
                        out + right * u + up * v
                    };
                    points.push(p * DVec3::from(size) / 2.0);
                }
            }
            for row in 0..n {
                for column in 0..n {
                    let at = base + row * (n + 1) + column;
                    rings.push(vec![at, at + 1, at + n + 2, at + n + 1]);
                }
            }
        }
    }
    Ok((points, rings))
}

pub(crate) fn cylinder(radius: f64, top: f64, height: f64, sides: u32) -> Result<Shell, String> {
    positive("`radius` and `height`", &[radius, height])?;
    if top.is_nan() || top < 0.0 {
        return Err("`top` can't be below 0".into());
    }
    let half = height / 2.0;
    lathe(&[[radius, -half], [top, half]], sides)
}

pub(crate) fn lathe(profile: &[[f64; 2]], sides: u32) -> Result<Shell, String> {
    let sides = sided(sides)?;
    if profile.len() < 2 {
        return Err("`profile` needs at least two [radius, height] points".into());
    }
    if profile.iter().any(|p| p[0].is_nan() || p[0] < 0.0) {
        return Err("a radius in `profile` can't be below 0".into());
    }
    if profile.iter().all(|p| p[0] == 0.0) {
        return Err("`profile` needs a radius above 0 somewhere".into());
    }
    let last = profile.len() - 1;
    if let Some(at) = (1..last).find(|&i| profile[i][0] == 0.0) {
        return Err(format!(
            "only the first and last radius can be 0, not point {}",
            at + 1
        ));
    }
    let mut points = Vec::new();
    for [r, y] in profile {
        for side in 0..sides {
            let a = f64::from(side) / f64::from(sides) * TAU;
            points.push(DVec3::new(a.cos() * r, *y, a.sin() * r));
        }
    }
    let mut rings = Vec::new();
    for row in 0..last as u32 {
        for side in 0..sides {
            let next = (side + 1) % sides;
            let (a, b) = (row * sides + side, row * sides + next);
            rings.push(vec![a, a + sides, b + sides, b]);
        }
    }
    if profile[0][0] > 0.0 {
        rings.push((0..sides).collect());
    }
    if profile[last][0] > 0.0 {
        let base = last as u32 * sides;
        rings.push((0..sides).rev().map(|s| base + s).collect());
    }
    Ok((points, rings))
}

pub(crate) fn outline(outline: &[[f64; 2]], depth: f64) -> Result<Shell, String> {
    positive("`depth`", &[depth])?;
    if outline.len() < 3 {
        return Err("`points` needs at least three [x, y] points".into());
    }
    let mut flat: Vec<DVec3> = outline
        .iter()
        .map(|p| DVec3::new(p[0], p[1], 0.0))
        .collect();
    let area = newell(&flat).z;
    if area.abs() < 1e-9 {
        return Err("`points` encloses nothing".into());
    }
    if area < 0.0 {
        flat.reverse();
    }
    if crosses(&flat) {
        return Err("`points` crosses itself".into());
    }
    let n = flat.len() as u32;
    let back = DVec3::Z * (depth / 2.0);
    let points = flat
        .iter()
        .map(|p| *p + back)
        .chain(flat.iter().map(|p| *p - back))
        .collect();
    let mut rings: Vec<Vec<u32>> = vec![(0..n).collect(), (0..n).rev().map(|i| i + n).collect()];
    rings.extend((0..n).map(|i| {
        let next = (i + 1) % n;
        vec![i, i + n, next + n, next]
    }));
    Ok((points, rings))
}

fn crosses(flat: &[DVec3]) -> bool {
    let side = |a: DVec3, b: DVec3, p: DVec3| (b - a).cross(p - a).z;
    let n = flat.len();
    (0..n).any(|i| {
        (i + 2..n).any(|j| {
            if i == 0 && j == n - 1 {
                return false;
            }
            let (a, b, c, d) = (flat[i], flat[(i + 1) % n], flat[j], flat[(j + 1) % n]);
            side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
        })
    })
}

pub(crate) fn tube(path: &[[f64; 3]], radius: &Radius, sides: u32) -> Result<Shell, String> {
    let sides = sided(sides)?;
    let path: Vec<DVec3> = path.iter().map(|p| DVec3::from(*p)).collect();
    if path.len() < 2 {
        return Err("`path` needs at least two points".into());
    }
    if path.windows(2).any(|w| w[0].distance(w[1]) < 1e-4) {
        return Err("two points of `path` in a row are the same".into());
    }
    let radii = match radius {
        Radius::One(r) => vec![*r; path.len()],
        Radius::Each(all) if all.len() == path.len() => all.clone(),
        Radius::Each(all) => {
            return Err(format!(
                "`radius` has {} numbers for {} path points",
                all.len(),
                path.len()
            ))
        }
    };
    positive("`radius`", &radii)?;
    let way = |i: usize| (path[i + 1] - path[i]).normalize();
    // One side direction carried along the path and only bent with it, so
    // the tube doesn't wring itself at each corner.
    let mut right = way(0).any_orthonormal_vector();
    let last = path.len() - 1;
    let mut points = Vec::new();
    for (i, (&at, &r)) in path.iter().zip(&radii).enumerate() {
        let (before, after) = (way(i.saturating_sub(1)), way(i.min(last - 1)));
        if before.dot(after) < -0.99 {
            return Err(format!("`path` turns straight back at point {}", i + 1));
        }
        right = DQuat::from_rotation_arc(before, after) * right;
        let half = DQuat::from_rotation_arc(after, (before + after).normalize());
        let (across, up) = (half * right, half * after.cross(right));
        // A corner's ring is an ellipse: as wide as the pipes it joins.
        let bend = (before + after).normalize();
        let hinge = before.cross(after).normalize_or_zero();
        let stretch = 1.0 / bend.dot(after).max(0.35);
        for side in 0..sides {
            let a = f64::from(side) / f64::from(sides) * TAU;
            let mut off = (across * a.cos() + up * a.sin()) * r;
            if hinge != DVec3::ZERO {
                let out = hinge.cross(bend).normalize();
                off += out * off.dot(out) * (stretch - 1.0);
            }
            points.push(at + off);
        }
    }
    let mut rings = Vec::new();
    for row in 0..last as u32 {
        for side in 0..sides {
            let next = (side + 1) % sides;
            let (a, b) = (row * sides + side, row * sides + next);
            rings.push(vec![a, b, b + sides, a + sides]);
        }
    }
    rings.push((0..sides).rev().collect());
    let base = last as u32 * sides;
    rings.push((0..sides).map(|s| base + s).collect());
    Ok((points, rings))
}

/// A shape with nothing said about its faces yet.
pub(crate) fn bare(points: Vec<DVec3>, rings: Vec<Vec<u32>>) -> Mesh {
    let faces = rings.into_iter().map(|ring| Face {
        ring,
        color: rbx_csg::DEFAULT_COLOR,
        part: 0,
        step: 0,
        bone: 0,
        last: true,
    });
    Mesh {
        points,
        faces: faces.collect(),
        ..Mesh::default()
    }
}

/// Adds a shape to the mesh where its `look` puts it, as the step's result.
pub(crate) fn place(mesh: &mut Mesh, shell: Shell, look: &Look, word: &str) {
    let (points, rings) = shell;
    let turn = turned(look.turn);
    let at = DVec3::from(look.at);
    let mut made = bare(points.into_iter().map(|p| turn * p + at).collect(), rings);
    let color = look.color.unwrap_or(rbx_csg::DEFAULT_COLOR);
    made.faces.iter_mut().for_each(|f| f.color = color);
    // Welded on its own: two boxes side by side stay two shapes.
    made.weld();
    let part = mesh.part_id(if look.name.is_empty() {
        word
    } else {
        &look.name
    });
    append(mesh, made, Some(part));
    if let Some(axis) = look.mirror {
        twin(mesh, axis);
    }
}

/// The shape just placed once more, flipped over the middle of the model.
fn twin(mesh: &mut Mesh, axis: Axis) {
    let axis = axis.index();
    let made: Vec<Face> = mesh.faces.iter().filter(|f| f.last).cloned().collect();
    let mut other = std::collections::HashMap::new();
    for mut face in made {
        for p in &mut face.ring {
            *p = *other.entry(*p).or_insert_with(|| {
                let mut q = mesh.points[*p as usize];
                q[axis] = -q[axis];
                mesh.push_point(q)
            });
        }
        face.ring.reverse();
        mesh.faces.push(face);
    }
}

/// Adds `other`'s faces with their own points, in `part` if given.
pub(crate) fn append(mesh: &mut Mesh, other: Mesh, part: Option<u32>) {
    let base = mesh.points.len() as u32;
    mesh.points.extend(other.points);
    mesh.faces.extend(other.faces.into_iter().map(|mut face| {
        for p in &mut face.ring {
            *p += base;
        }
        face.part = part.unwrap_or(face.part);
        face
    }));
}
