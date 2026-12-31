//! A union's pieces as a shape that is only made once something is near
//! enough to ask what it looks like. A map stretches a few unions into
//! thousands of others, each of them a shape of its own with hundreds of
//! corners and edges worked out, and nearly all stand where nothing ever
//! goes. Until then the union is a box and how thin it is, all the engine
//! asks of one that is far away.

use std::cell::Cell;
use std::sync::{Arc, OnceLock};

use rapier3d::parry::bounding_volume::{Aabb, BoundingSphere};
use rapier3d::parry::mass_properties::MassProperties;
use rapier3d::parry::query::{PointProjection, PointQuery, Ray, RayCast, RayIntersection};
use rapier3d::parry::shape::{
    CompositeShape, Compound, ConvexPolyhedron, FeatureId, Shape, ShapeType, TypedShape,
};
use rapier3d::prelude::{Pose, Real, SharedShape, Vector};

use super::union::{Hull, Hulls};

thread_local! {
    static STANDING: Cell<bool> = const { Cell::new(false) };
}

/// Runs `place`, which only puts colliders in the world. The engine asks
/// each then whether it is a mesh, and that alone makes no union.
pub(super) fn standing<T>(place: impl FnOnce() -> T) -> T {
    let before = STANDING.replace(true);
    let placed = place();
    STANDING.set(before);
    placed
}

#[derive(Clone)]
pub(super) struct Pieces {
    of: Arc<Hulls>,
    scale: [Real; 3],
    aabb: Aabb,
    thickness: Real,
    made: OnceLock<Compound>,
}

fn stretched(hull: &Hull, scale: [Real; 3]) -> impl Iterator<Item = Vector> + '_ {
    hull.iter().map(move |p| {
        Vector::new(
            Real::from(p[0]) * scale[0],
            Real::from(p[1]) * scale[1],
            Real::from(p[2]) * scale[2],
        )
    })
}

fn bounds(hull: &Hull, scale: [Real; 3]) -> Aabb {
    let mut aabb = Aabb::new_invalid();
    stretched(hull, scale).for_each(|p| aabb.take_point(p));
    aabb
}

/// The hull around `hull`, `None` when it is flat.
pub(super) fn fitted(hull: &Hull, scale: [Real; 3]) -> Option<ConvexPolyhedron> {
    let points: Vec<Vector> = stretched(hull, scale).collect();
    // The copy is as large as it needs to be: what comes back was grown a
    // corner at a time.
    ConvexPolyhedron::from_convex_hull(&points)
        .as_ref()
        .cloned()
}

impl Pieces {
    /// `None` when `of` has none.
    pub(super) fn new(of: Arc<Hulls>, scale: [Real; 3]) -> Option<Pieces> {
        let mut aabb = Aabb::new_invalid();
        let mut thickness = Real::MAX;
        for hull in of.solid() {
            let piece = bounds(hull, scale);
            thickness = thickness.min(piece.half_extents().min_element());
            aabb.mins = aabb.mins.min(piece.mins);
            aabb.maxs = aabb.maxs.max(piece.maxs);
        }
        (thickness < Real::MAX).then(|| Pieces {
            of,
            scale,
            aabb,
            thickness,
            made: OnceLock::new(),
        })
    }

    pub(super) fn made(&self) -> &Compound {
        self.made.get_or_init(|| {
            let shape = |hull: &Hull| match fitted(hull, self.scale) {
                Some(shape) => (Pose::IDENTITY, SharedShape::new(shape)),
                // Pressed flat by its size.
                None => {
                    let bounds = bounds(hull, self.scale);
                    let half = bounds.half_extents();
                    (
                        Pose::from_translation(bounds.center()),
                        SharedShape::cuboid(half.x, half.y, half.z),
                    )
                }
            };
            Compound::new(self.of.solid().map(shape).collect())
        })
    }

    #[cfg(test)]
    pub(super) fn is_made(&self) -> bool {
        self.made.get().is_some()
    }
}

impl RayCast for Pieces {
    fn cast_local_ray(&self, ray: &Ray, max: Real, solid: bool) -> Option<Real> {
        self.made().cast_local_ray(ray, max, solid)
    }

    fn cast_local_ray_and_get_normal(
        &self,
        ray: &Ray,
        max: Real,
        solid: bool,
    ) -> Option<RayIntersection> {
        self.made().cast_local_ray_and_get_normal(ray, max, solid)
    }
}

impl PointQuery for Pieces {
    fn project_local_point(&self, point: Vector, solid: bool) -> PointProjection {
        self.made().project_local_point(point, solid)
    }

    fn project_local_point_and_get_feature(&self, point: Vector) -> (PointProjection, FeatureId) {
        self.made().project_local_point_and_get_feature(point)
    }

    fn contains_local_point(&self, point: Vector) -> bool {
        self.made().contains_local_point(point)
    }
}

impl Shape for Pieces {
    fn compute_local_aabb(&self) -> Aabb {
        self.aabb
    }

    fn compute_local_bounding_sphere(&self) -> BoundingSphere {
        self.aabb.bounding_sphere()
    }

    fn clone_dyn(&self) -> Box<dyn Shape> {
        Box::new(self.clone())
    }

    fn scale_dyn(&self, scale: Vector, subdivisions: u32) -> Option<Box<dyn Shape>> {
        self.made().scale_dyn(scale, subdivisions)
    }

    fn mass_properties(&self, density: Real) -> MassProperties {
        self.made().mass_properties(density)
    }

    fn shape_type(&self) -> ShapeType {
        ShapeType::Compound
    }

    fn as_typed_shape(&self) -> TypedShape<'_> {
        match self.made.get() {
            None if STANDING.get() => TypedShape::Custom(self),
            _ => TypedShape::Compound(self.made()),
        }
    }

    fn ccd_thickness(&self) -> Real {
        self.thickness
    }

    fn ccd_angular_thickness(&self) -> Real {
        self.made().ccd_angular_thickness()
    }

    fn as_composite_shape(&self) -> Option<&(dyn CompositeShape + Sync)> {
        self.made().as_composite_shape()
    }
}
