//! Changing a shape step the way a hand does: move it, turn it, stretch it,
//! drag one of its points. What comes out is the same kind of step with
//! other numbers, so the recipe stays as short as it was.

use glam::{DMat3, DQuat, DVec3, EulerRot};

use crate::recipe::Recipe;
use crate::shapes::turned;
use crate::step::{Axis, Look, Radius, Step};

/// To a thousandth of a stud: what a drag writes has to be readable.
fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0 + 0.0
}

fn rounded(v: DVec3) -> [f64; 3] {
    v.to_array().map(round)
}

impl Step {
    /// Name, place, turn and colour, for a step that makes a shape.
    pub fn look(&self) -> Option<&Look> {
        match self {
            Step::Box { look, .. }
            | Step::Cylinder { look, .. }
            | Step::Ball { look, .. }
            | Step::Lathe { look, .. }
            | Step::Outline { look, .. }
            | Step::Tube { look, .. }
            | Step::Hull { look, .. }
            | Step::Loft { look, .. }
            | Step::Spike { look, .. }
            | Step::Sheet { look, .. } => Some(look),
            _ => None,
        }
    }

    pub fn look_mut(&mut self) -> Option<&mut Look> {
        match self {
            Step::Box { look, .. }
            | Step::Cylinder { look, .. }
            | Step::Ball { look, .. }
            | Step::Lathe { look, .. }
            | Step::Outline { look, .. }
            | Step::Tube { look, .. }
            | Step::Hull { look, .. }
            | Step::Loft { look, .. }
            | Step::Spike { look, .. }
            | Step::Sheet { look, .. } => Some(look),
            _ => None,
        }
    }

    /// The middle of the shape this step makes, its twin left out, where
    /// handles for it belong.
    pub fn middle(&self) -> Option<[f64; 3]> {
        let mut alone = self.clone();
        alone.look_mut()?.mirror = None;
        let built = crate::build(&Recipe::new(vec![alone])).ok()?;
        let (low, high) = built.mesh.bounds()?;
        Some(((low + high) / 2.0).to_array())
    }

    /// The shape `by` further.
    pub fn moved(&self, by: [f64; 3]) -> Option<Step> {
        let mut step = self.clone();
        let look = step.look_mut()?;
        look.at = rounded(DVec3::from(look.at) + DVec3::from(by));
        Some(step)
    }

    /// The shape turned `degrees` about a line along `axis` through
    /// `about`.
    pub fn spun(&self, axis: Axis, degrees: f64, about: [f64; 3]) -> Option<Step> {
        let mut step = self.clone();
        let look = step.look_mut()?;
        let turn = DMat3::from_axis_angle(axis.unit(), degrees.to_radians());
        let about = DVec3::from(about);
        look.at = rounded(about + turn * (DVec3::from(look.at) - about));
        let all = DQuat::from_mat3(&(turn * turned(look.turn)));
        let (y, x, z) = all.to_euler(EulerRot::YXZ);
        look.turn = rounded(DVec3::new(x, y, z).map(f64::to_degrees));
        Some(step)
    }

    /// The shape stretched along its own three axes, `about` staying put.
    pub fn stretched(&self, by: [f64; 3], about: [f64; 3]) -> Option<Step> {
        if by.iter().any(|v| !(*v > 0.0 && v.is_finite())) {
            return None;
        }
        let mut step = self.clone();
        let [x, y, z] = by;
        // Round things have one radius: it follows the side that moved most.
        let across = if (x - 1.0).abs() > (z - 1.0).abs() {
            x
        } else {
            z
        };
        let grow = |p: &mut [f64; 3]| *p = std::array::from_fn(|i| round(p[i] * by[i]));
        match &mut step {
            Step::Box { size, .. } | Step::Ball { size, .. } => grow(size),
            Step::Cylinder {
                radius,
                height,
                top,
                ..
            } => {
                *radius = round(*radius * across);
                *height = round(*height * y);
                *top = top.map(|top| round(top * across));
            }
            Step::Lathe { profile, .. } => {
                for [radius, height] in profile {
                    *radius = round(*radius * across);
                    *height = round(*height * y);
                }
            }
            Step::Outline { points, depth, .. } => {
                for p in points {
                    *p = [round(p[0] * x), round(p[1] * y)];
                }
                *depth = round(*depth * z);
            }
            Step::Tube { path, radius, .. } => {
                path.iter_mut().for_each(grow);
                // Only a tube grown as a whole gets thicker.
                if x == y && y == z {
                    match radius {
                        Radius::One(r) => *r = round(*r * x),
                        Radius::Each(each) => each.iter_mut().for_each(|r| *r = round(*r * x)),
                    }
                }
            }
            Step::Hull { points, .. } => points.iter_mut().for_each(grow),
            Step::Sheet { points, thick, .. } => {
                points.iter_mut().for_each(grow);
                if x == y && y == z {
                    *thick = round(*thick * x);
                }
            }
            Step::Loft { sections, .. } => {
                for s in sections.iter_mut().filter(|s| s.len() >= 5) {
                    for i in 0..3 {
                        s[i] = round(s[i] * by[i]);
                    }
                    s[3] = round(s[3] * x);
                    s[4] = round(s[4] * if x == z { y } else { y.max(z) });
                }
            }
            Step::Spike {
                length,
                width,
                thick,
                ..
            } => {
                *width = round(*width * x);
                *length = round(*length * y);
                *thick = round(*thick * z);
            }
            _ => return None,
        }
        let look = step.look_mut()?;
        let turn = turned(look.turn);
        let about = DVec3::from(about);
        let off = turn.transpose() * (DVec3::from(look.at) - about);
        look.at = rounded(about + turn * (off * DVec3::from(by)));
        Some(step)
    }

    /// The points this step is drawn from, where they stand in the model:
    /// an outline's corners, a tube's path, a body's sections.
    pub fn points(&self) -> Vec<[f64; 3]> {
        if let Step::Bone { at, .. } = self {
            return at.iter().copied().collect();
        }
        let own: Vec<DVec3> = match self {
            Step::Outline { points, .. }
            | Step::Lathe {
                profile: points, ..
            } => points.iter().map(|p| DVec3::new(p[0], p[1], 0.0)).collect(),
            Step::Tube { path: points, .. }
            | Step::Hull { points, .. }
            | Step::Sheet { points, .. } => points.iter().map(|p| DVec3::from(*p)).collect(),
            Step::Loft { sections, .. } => sections
                .iter()
                .map(|s| DVec3::from_slice(&s[..3]))
                .collect(),
            _ => return Vec::new(),
        };
        let Some(look) = self.look() else {
            return Vec::new();
        };
        let (turn, at) = (turned(look.turn), DVec3::from(look.at));
        own.into_iter()
            .map(|p| (turn * p + at).to_array())
            .collect()
    }

    /// The step with one of its [`points`](Step::points) at `to`.
    pub fn with_point(&self, index: usize, to: [f64; 3]) -> Option<Step> {
        let mut step = self.clone();
        if let Step::Bone { at, .. } = &mut step {
            *at = Some(rounded(DVec3::from(to)));
            return Some(step);
        }
        let look = step.look()?;
        let own = turned(look.turn).transpose() * (DVec3::from(to) - DVec3::from(look.at));
        let [x, y, z] = rounded(own);
        match &mut step {
            Step::Outline { points, .. } => *points.get_mut(index)? = [x, y],
            Step::Lathe { profile, .. } => *profile.get_mut(index)? = [x.max(0.0), y],
            Step::Tube { path: points, .. }
            | Step::Hull { points, .. }
            | Step::Sheet { points, .. } => *points.get_mut(index)? = [x, y, z],
            Step::Loft { sections, .. } => sections
                .get_mut(index)?
                .get_mut(..3)?
                .copy_from_slice(&[x, y, z]),
            _ => return None,
        }
        Some(step)
    }

    /// The step with one more point halfway to the one after `index`.
    pub fn with_more(&self, index: usize) -> Option<Step> {
        fn half<const N: usize>(
            points: &mut Vec<[f64; N]>,
            at: usize,
            round_it: bool,
        ) -> Option<()> {
            let a = *points.get(at)?;
            let next = if round_it {
                (at + 1) % points.len()
            } else {
                at + 1
            };
            let b = *points.get(next)?;
            points.insert(at + 1, std::array::from_fn(|i| round((a[i] + b[i]) / 2.0)));
            Some(())
        }
        let mut step = self.clone();
        match &mut step {
            Step::Outline { points, .. } => half(points, index, true)?,
            Step::Lathe { profile, .. } => half(profile, index, false)?,
            Step::Sheet { points, .. } => half(points, index, true)?,
            Step::Tube { path, radius, .. } => {
                half(path, index, false)?;
                if let Radius::Each(each) = radius {
                    let mid = (each.get(index)? + each.get(index + 1)?) / 2.0;
                    each.insert(index + 1, round(mid));
                }
            }
            Step::Loft { sections, .. } => {
                let (a, b) = (sections.get(index)?, sections.get(index + 1)?);
                let mid = a.iter().zip(b).map(|(a, b)| round((a + b) / 2.0)).collect();
                sections.insert(index + 1, mid);
            }
            _ => return None,
        }
        Some(step)
    }

    /// The step without that point.
    pub fn without_point(&self, index: usize) -> Option<Step> {
        let mut step = self.clone();
        let count = self.points().len();
        if index >= count {
            return None;
        }
        match &mut step {
            Step::Outline { points, .. } if count > 3 => drop(points.remove(index)),
            Step::Lathe { profile, .. } if count > 2 => drop(profile.remove(index)),
            Step::Sheet { points, .. } if count > 3 => drop(points.remove(index)),
            Step::Hull { points, .. } if count > 4 => drop(points.remove(index)),
            Step::Loft { sections, .. } if count > 2 => drop(sections.remove(index)),
            Step::Tube { path, radius, .. } if count > 2 => {
                path.remove(index);
                if let Radius::Each(each) = radius {
                    if index < each.len() {
                        each.remove(index);
                    }
                }
            }
            _ => return None,
        }
        Some(step)
    }
}

impl crate::mesh::Mesh {
    /// The faces on the other side of the model's middle from `faces`, for
    /// edits done to both halves at once.
    pub fn twins(&self, faces: &[usize], axis: Axis) -> Vec<usize> {
        let axis = axis.index();
        let near = self
            .bounds()
            .map_or(0.0, |(low, high)| (high - low).length() * 1e-3);
        let centers: Vec<DVec3> = (0..self.faces.len()).map(|f| self.center(f)).collect();
        faces
            .iter()
            .filter_map(|&f| {
                let mut c = *centers.get(f)?;
                let mut n = self.normal(f);
                c[axis] = -c[axis];
                n[axis] = -n[axis];
                (0..centers.len())
                    .find(|&g| centers[g].distance(c) < near && self.normal(g).dot(n) > 0.99)
            })
            .filter(|g| !faces.contains(g))
            .collect()
    }
}
