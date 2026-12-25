//! Where a `ParticleEmitter`'s particles start and which way they leave:
//! `Shape`, `ShapeStyle`, `ShapeInOut` and `ShapePartial`.
//!
//! Measured in Studio 0.750, emitter by emitter:
//!
//! - `Box` and `Disc` send particles along `EmissionDirection`; `Surface`
//!   starts them on that face, `Volume` anywhere inside. A disc is the
//!   part's own depth thick, round about the emission direction, and
//!   `ShapePartial` 1 fills it where 0 leaves the rim (Roblox's reference
//!   page has the two the other way round, its pictures don't).
//! - `Sphere` sends them away from the centre. `ShapePartial` is how much of
//!   the way from the emission direction to its opposite they cover.
//! - `Cylinder` sends them away from an axis square to the emission
//!   direction (the part's X for `Top`), and `ShapePartial` is the radius at
//!   its far end.
//! - `Inward` starts them in the same places, going the other way.

use glam::Vec3;
use rbx_dom::Variant;

use super::rng::Rng;
use crate::scene::props::{float_or, Properties};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Box,
    Sphere,
    Cylinder,
    Disc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InOut {
    Outward,
    Inward,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Shape {
    pub(crate) kind: Kind,
    pub(crate) surface: bool,
    pub(crate) in_out: InOut,
    pub(crate) partial: f32,
    /// `EmissionDirection`, in the parent's own axes.
    pub(crate) axis: Vec3,
}

/// The axis square to `axis` that `SpreadAngle.X` turns about and a
/// cylinder runs along, in the parent's own axes.
pub(crate) fn side_of(axis: Vec3) -> Vec3 {
    axis.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X)
}

impl Shape {
    /// Anywhere in the parent, along `axis`: a fresh emitter's.
    pub(crate) fn filled(axis: Vec3) -> Self {
        Shape {
            kind: Kind::Box,
            surface: false,
            in_out: InOut::Outward,
            partial: 1.0,
            axis,
        }
    }

    pub(super) fn read(properties: &Properties, axis: Vec3) -> Self {
        let ordinal = |key| match properties.get(key) {
            Some(&Variant::Enum(value)) => value,
            _ => 0,
        };
        Shape {
            kind: match ordinal("Shape") {
                1 => Kind::Sphere,
                2 => Kind::Cylinder,
                3 => Kind::Disc,
                _ => Kind::Box,
            },
            surface: ordinal("ShapeStyle") == 1,
            in_out: match ordinal("ShapeInOut") {
                1 => InOut::Inward,
                2 => InOut::Both,
                _ => InOut::Outward,
            },
            partial: float_or(properties, "ShapePartial", 1.0).clamp(0.0, 1.0),
            axis,
        }
    }

    /// A start in the parent's `[-0.5, 0.5]^3` cube and the way it leaves,
    /// unit length, both in the parent's own axes.
    pub(super) fn sample(&self, rng: &mut Rng) -> (Vec3, Vec3) {
        let (start, way) = match self.kind {
            Kind::Box => {
                let mut start = Vec3::new(
                    rng.range(-0.5, 0.5),
                    rng.range(-0.5, 0.5),
                    rng.range(-0.5, 0.5),
                );
                if self.surface {
                    start += self.axis * (0.5 - start.dot(self.axis));
                }
                (start, self.axis)
            }
            Kind::Disc => {
                let inner = 1.0 - self.partial;
                // The square root spreads them evenly over the area.
                let radius = rng.range(inner * inner, 1.0).sqrt() * 0.5;
                let (a, b) = self.around(rng);
                let depth = match self.surface {
                    true => 0.5,
                    false => rng.range(-0.5, 0.5),
                };
                let side = side_of(self.axis);
                let round = side * a + side.cross(self.axis) * b;
                (round * radius + self.axis * depth, self.axis)
            }
            Kind::Sphere => {
                let height = rng.range((self.partial * std::f32::consts::PI).cos(), 1.0);
                let (a, b) = self.around(rng);
                let side = side_of(self.axis);
                let round = side * a + side.cross(self.axis) * b;
                let way = round * (1.0 - height * height).max(0.0).sqrt() + self.axis * height;
                let radius = match self.surface {
                    true => 0.5,
                    false => rng.range(0.0, 1.0).cbrt() * 0.5,
                };
                (way * radius, way)
            }
            Kind::Cylinder => {
                let along = rng.range(-0.5, 0.5);
                let widest = 1.0 + (self.partial - 1.0) * (along + 0.5);
                let (a, b) = self.around(rng);
                let side = side_of(self.axis);
                let way = self.axis * a + side.cross(self.axis) * b;
                let radius = match self.surface {
                    true => 0.5,
                    false => rng.range(0.0, 1.0).sqrt() * 0.5,
                };
                (way * radius * widest + side * along, way)
            }
        };
        let inward = match self.in_out {
            InOut::Outward => false,
            InOut::Inward => true,
            InOut::Both => rng.range(0.0, 1.0) < 0.5,
        };
        (start, if inward { -way } else { way })
    }

    /// The cosine and sine of a random turn.
    fn around(&self, rng: &mut Rng) -> (f32, f32) {
        let (sin, cos) = rng.range(0.0, std::f32::consts::TAU).sin_cos();
        (cos, sin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn many(shape: Shape) -> Vec<(Vec3, Vec3)> {
        let mut rng = Rng::new(7);
        (0..500).map(|_| shape.sample(&mut rng)).collect()
    }

    fn shape(kind: Kind, surface: bool, partial: f32) -> Shape {
        Shape {
            kind,
            surface,
            partial,
            ..Shape::filled(Vec3::Y)
        }
    }

    #[test]
    fn a_box_surface_is_the_face_it_emits_from() {
        for (start, way) in many(shape(Kind::Box, true, 1.0)) {
            assert!((start.y - 0.5).abs() < 1e-5 && start.x.abs() <= 0.5);
            assert_eq!(way, Vec3::Y);
        }
    }

    #[test]
    fn a_disc_closes_at_one_and_keeps_its_rim_at_zero() {
        let radii = |partial| {
            many(shape(Kind::Disc, true, partial))
                .into_iter()
                .map(|(start, _)| start.with_y(0.0).length())
                .fold((1.0f32, 0.0f32), |(low, high), r| (low.min(r), high.max(r)))
        };
        assert!(radii(1.0).0 < 0.1);
        assert!(radii(0.2).0 >= 0.4 - 1e-4);
        assert!(radii(0.0).0 >= 0.5 - 1e-4 && radii(0.0).1 <= 0.5 + 1e-4);
    }

    #[test]
    fn half_a_sphere_is_the_half_it_emits_towards() {
        for (start, way) in many(shape(Kind::Sphere, true, 0.5)) {
            assert!(start.y >= -1e-4 && (start.length() - 0.5).abs() < 1e-4);
            assert!(way.dot(start) > 0.0, "away from the centre");
        }
    }

    #[test]
    fn a_cylinder_runs_along_x_and_narrows_to_a_cone() {
        for (start, way) in many(shape(Kind::Cylinder, true, 0.0)) {
            let radius = start.with_x(0.0).length();
            assert!((radius - 0.5 * (0.5 - start.x)).abs() < 1e-4);
            assert!(way.x.abs() < 1e-5, "square to the axis");
        }
        assert_eq!(side_of(Vec3::X), Vec3::Z);
        assert_eq!(side_of(Vec3::NEG_X), Vec3::NEG_Z);
        assert_eq!(side_of(Vec3::NEG_Z), Vec3::X);
    }

    #[test]
    fn inward_turns_them_round_and_both_does_half() {
        let with = |in_out| Shape {
            in_out,
            ..shape(Kind::Sphere, true, 1.0)
        };
        assert!(many(with(InOut::Inward))
            .iter()
            .all(|(s, w)| s.dot(*w) < 0.0));
        let out = many(with(InOut::Both))
            .iter()
            .filter(|(s, w)| s.dot(*w) > 0.0)
            .count();
        assert!((150..350).contains(&out), "{out} of 500");
    }
}
