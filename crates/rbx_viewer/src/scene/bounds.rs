//! The axis-aligned extent of a scene, which is all the camera framing needs.

use glam::{Mat4, Vec3};

use super::Part;

/// Axis-aligned extent of every box in a scene.
///
/// Computed from the corners of rotated boxes, not from their centers, to ensure
/// tight framing of the entire scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bounds {
    // Readable throughout `scene`, which is where the extent is asserted on.
    pub(super) min: Vec3,
    pub(super) max: Vec3,
}

impl Bounds {
    pub(crate) fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// The eight corners, which is what a shadow map's light-space fit needs:
    /// the box is axis-aligned in world space and stops being so as soon as it
    /// is looked at from the sun.
    pub(crate) fn corners(&self) -> [Vec3; 8] {
        std::array::from_fn(|index| {
            let pick = |axis: usize, low: f32, high: f32| {
                if index & (1 << axis) == 0 {
                    low
                } else {
                    high
                }
            };
            Vec3::new(
                pick(0, self.min.x, self.max.x),
                pick(1, self.min.y, self.max.y),
                pick(2, self.min.z, self.max.z),
            )
        })
    }

    pub(crate) fn union(self, other: Bounds) -> Bounds {
        Bounds {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// Radius of the sphere enclosing the box, i.e. half its diagonal.
    pub(crate) fn radius(&self) -> f32 {
        (self.max - self.min).length() * 0.5
    }
}

/// Grows an axis-aligned box around the eight corners of every part.
///
/// Corners rather than centers: a rotated part sticks out of its own position, and the
/// camera framing is only as good as this box.
pub(crate) fn of<'a>(parts: impl IntoIterator<Item = &'a Part>) -> Option<Bounds> {
    parts
        .into_iter()
        .flat_map(|part| unit_cube_corners(part.transform))
        .filter(|corner| corner.is_finite())
        .fold(None, grow)
}

/// One part's own axis-aligned extent, the same corner construction as
/// [`of`], stopped at a single part instead of folded across a whole scene.
/// This is what a cull test checks a drawable against: cheaper than
/// intersecting the part's actual (possibly rotated) shape, and still tight
/// enough to only ever be conservative in the cull's favor, never in it.
pub(crate) fn of_part(part: &Part) -> Bounds {
    of_transform(part.transform)
}

/// [`of_part`] without needing a whole [`Part`], what a caller holding only a
/// model matrix (a shadow caster's patched transform, say) can still use.
pub(crate) fn of_transform(transform: Mat4) -> Bounds {
    let half = [transform.x_axis, transform.y_axis, transform.z_axis]
        .map(|axis| (axis.truncate() * 0.5).abs());
    let centre = transform.w_axis.truncate();
    // The corner furthest along each axis takes every term with the same
    // sign, and rounding keeps the order of what it rounds: summed in the
    // order a corner is, this is the corners' own answer to the last bit.
    let bounds = Bounds {
        min: -half[0] - half[1] - half[2] + centre,
        max: half[0] + half[1] + half[2] + centre,
    };
    if bounds.min.is_finite() && bounds.max.is_finite() {
        return bounds;
    }
    unit_cube_corners(transform)
        .fold(None, grow)
        .expect("a unit cube always has eight corners")
}

/// The axis-aligned extent of the box `min..max`, in a mesh's own units,
/// carried through `model`: a file mesh instance's own extent, what a cull
/// test checks it against.
pub(crate) fn of_box(model: Mat4, min: Vec3, max: Vec3) -> Bounds {
    of_transform(
        model
            * Mat4::from_scale_rotation_translation(
                max - min,
                glam::Quat::IDENTITY,
                (min + max) * 0.5,
            ),
    )
}

/// The eight corners of the unit cube `[-0.5, 0.5]^3`, transformed into world
/// space, every part's unit mesh fits inside this cube regardless of
/// `ShapeKind`, so it bounds any of them conservatively.
fn unit_cube_corners(transform: Mat4) -> impl Iterator<Item = Vec3> {
    [-0.5f32, 0.5].into_iter().flat_map(move |x| {
        [-0.5f32, 0.5].into_iter().flat_map(move |y| {
            [-0.5f32, 0.5]
                .into_iter()
                .map(move |z| transform.transform_point3(Vec3::new(x, y, z)))
        })
    })
}

fn grow(acc: Option<Bounds>, corner: Vec3) -> Option<Bounds> {
    Some(match acc {
        None => Bounds {
            min: corner,
            max: corner,
        },
        Some(bounds) => Bounds {
            min: bounds.min.min(corner),
            max: bounds.max.max(corner),
        },
    })
}

#[cfg(test)]
pub(crate) mod tests_support {
    use super::{Bounds, Vec3};

    pub(crate) fn bounds_from(min: Vec3, max: Vec3) -> Bounds {
        Bounds { min, max }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The short sum has to be the corners' own extent to the last bit: a
    // cull test or a shadow fit off by one of them is another picture.
    #[test]
    fn a_boxs_extent_is_exactly_that_of_its_corners() {
        for step in 0..500 {
            let t = step as f32;
            let transform = Mat4::from_scale_rotation_translation(
                Vec3::new(0.3 + t * 0.07, 11.0 / (t + 1.0), 4.1),
                glam::Quat::from_euler(glam::EulerRot::XYZ, t * 0.37, t * 1.3, t * 0.11),
                Vec3::new(t * 91.7, -t * 0.013, 1e4 / (t + 3.0)),
            );
            let corners = unit_cube_corners(transform).fold(None, grow).unwrap();
            assert_eq!(of_transform(transform), corners, "{transform}");
        }
    }
}
