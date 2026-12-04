//! What [`super::parts_along`] keeps between two rays against the same DOM:
//! every part a ray can reach, already resolved to the surface it is drawn
//! with and to a world-space box round it. A hover then reads nothing from
//! the DOM and allocates nothing for a part whose box the ray passes beside,
//! which on a big map is nearly all of them.

use std::sync::{Arc, Mutex};

use glam::{Mat4, Vec3};
use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::mesh::{self, Meshes, Pickable};
use super::{drawable_parts, shape, solid_of, Ray};
use crate::scene::{file_mesh_fit, ShapeKind};

/// The cache a [`Meshes`] (and every clone of it) carries: the targets for
/// one DOM as it stood at one [`WeakDom::version`].
pub(super) type Slot = Arc<Mutex<Option<Arc<Index>>>>;

pub(super) struct Index {
    version: u64,
    targets: Vec<Target>,
}

struct Target {
    referent: Ref,
    min: Vec3,
    max: Vec3,
    surface: Surface,
}

enum Surface {
    Mesh {
        mesh: Arc<rbx_mesh::SkinnedMesh>,
        pickable: Arc<Pickable>,
        model: Mat4,
    },
    Solid(ShapeKind, Mat4),
}

impl Index {
    /// The targets for `dom` as it stands, built again only when it has
    /// changed since the last ray (see [`WeakDom::version`]).
    pub(super) fn of(dom: &WeakDom, database: &ReflectionDatabase, meshes: &Meshes) -> Arc<Index> {
        let mut slot = meshes.index().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = slot.as_ref().filter(|i| i.version == dom.version()) {
            return Arc::clone(index);
        }
        let index = Arc::new(Index::build(dom, database, meshes));
        *slot = Some(Arc::clone(&index));
        index
    }

    fn build(dom: &WeakDom, database: &ReflectionDatabase, meshes: &Meshes) -> Index {
        let targets = drawable_parts(dom, database)
            // A part an isolated view hides is empty space to the cursor: a
            // click beside the rig must select nothing, not the wall behind.
            .filter(|&referent| meshes.shows(dom, referent))
            .filter_map(|referent| Target::of(dom, database, meshes, referent))
            .collect();
        Index {
            version: dom.version(),
            targets,
        }
    }

    /// Every target `ray` reaches, in the order the DOM lists them, with
    /// how far along it its drawn surface lies, except that a *box* the ray
    /// starts inside is ordered by where the ray leaves it rather than by 0
    /// (see `shape::hit_key`), so a part the camera sits inside sorts behind
    /// whatever it encloses. Only ever used to sort, never as a hit point.
    pub(super) fn along(&self, ray: Ray) -> impl Iterator<Item = (f32, Ref)> + '_ {
        self.targets
            .iter()
            .filter(move |target| crosses(target.min, target.max, ray))
            .filter_map(move |target| Some((target.surface.distance(ray)?, target.referent)))
    }
}

impl Target {
    fn of(
        dom: &WeakDom,
        database: &ReflectionDatabase,
        meshes: &Meshes,
        referent: Ref,
    ) -> Option<Target> {
        let drawn = file_mesh_fit(dom, database, referent).and_then(|(asset, fit)| {
            let (mesh, pickable) = meshes.drawn_pickable(referent, &asset)?;
            Some((mesh.clone(), pickable.clone(), fit.transform(mesh)))
        });
        // A mesh that never downloaded is drawn as its fallback box, which is
        // exactly what the shape resolution answers for it.
        let (surface, corners) = match drawn {
            Some((mesh, pickable, model)) => {
                let (min, max) = pickable.extent();
                (
                    Surface::Mesh {
                        mesh,
                        pickable,
                        model,
                    },
                    box_corners(model, min, max),
                )
            }
            None => {
                let (kind, model) = solid_of(dom, database, referent)?;
                let half = Vec3::splat(0.5);
                (Surface::Solid(kind, model), box_corners(model, -half, half))
            }
        };
        let (min, max) = world_box(corners);
        Some(Target {
            referent,
            min,
            max,
            surface,
        })
    }
}

impl Surface {
    fn distance(&self, ray: Ray) -> Option<f32> {
        match self {
            Surface::Mesh {
                mesh,
                pickable,
                model,
            } => mesh::hit(mesh, pickable, *model, ray),
            Surface::Solid(kind, model) => shape::hit_key(*kind, *model, ray),
        }
    }
}

fn box_corners(model: Mat4, min: Vec3, max: Vec3) -> [Vec3; 8] {
    std::array::from_fn(|corner| {
        let pick = |axis: usize| {
            if corner & (1 << axis) == 0 {
                min[axis]
            } else {
                max[axis]
            }
        };
        model.transform_point3(Vec3::new(pick(0), pick(1), pick(2)))
    })
}

/// The world-space box round `corners`, padded so rounding can never turn
/// away a ray the exact test would have let through. Anything not finite (a
/// degenerate matrix) becomes the whole of space: the exact test decides.
fn world_box(corners: [Vec3; 8]) -> (Vec3, Vec3) {
    let (min, max) = corners
        .iter()
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(min, max), &c| {
            (min.min(c), max.max(c))
        });
    if !(min.is_finite() && max.is_finite()) {
        return (Vec3::NEG_INFINITY, Vec3::INFINITY);
    }
    let pad = Vec3::splat(1e-3 + (max - min).max_element() * 1e-4);
    (min - pad, max + pad)
}

/// Whether `ray` meets the box anywhere ahead of its origin (or starts in
/// it): the slab test.
fn crosses(min: Vec3, max: Vec3, ray: Ray) -> bool {
    let (mut entry, mut exit) = (0.0f32, f32::INFINITY);
    for axis in 0..3 {
        let (origin, direction) = (ray.origin[axis], ray.direction[axis]);
        if direction == 0.0 {
            if origin < min[axis] || origin > max[axis] {
                return false;
            }
            continue;
        }
        let near = (min[axis] - origin) / direction;
        let far = (max[axis] - origin) / direction;
        entry = entry.max(near.min(far));
        exit = exit.min(near.max(far));
    }
    entry <= exit
}

#[cfg(test)]
#[path = "index/tests.rs"]
mod tests;
