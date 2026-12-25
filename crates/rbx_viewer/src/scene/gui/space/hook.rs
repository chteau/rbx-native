//! What a canvas hangs by: everything its own properties say about where it
//! goes, read once so it can follow what it hangs off without being read
//! from the DOM again every frame.

use glam::Vec3;
use rbx_dom::{Properties, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::super::plan::{float, span, vector2, Span};
use super::geometry::Pixels;
use super::{
    billboard_canvas, face, face_corners, face_studs, pixels, studs, Anchor, ATTACHMENT_CLASS,
};
use crate::scene::beam::{world_cframe, ParentMap};
use crate::scene::Placements;
use crate::textures::NormalId;

/// See the module docs. Good for as long as the canvas itself is not written
/// to, moved or restyled, all of which plan it again.
#[derive(Debug, Clone, Copy)]
pub(super) struct Hook {
    /// `Adornee`, alive or not.
    named: Option<Ref>,
    by: By,
}

#[derive(Debug, Clone, Copy)]
enum By {
    Billboard {
        size: Span,
        /// `StudsOffset`, and `ExtentsOffset` in half the adornee's size.
        view: [Vec3; 2],
        /// The same pair along the world's axes.
        world: [Vec3; 2],
        size_offset: [f32; 2],
    },
    Surface {
        face: NormalId,
        z_offset: f32,
        pixels: Pixels,
    },
}

/// The scene a canvas is hung in.
#[derive(Clone, Copy)]
pub(super) struct Hanging<'a> {
    pub(super) dom: &'a WeakDom,
    pub(super) database: &'a ReflectionDatabase,
    pub(super) placements: &'a dyn Placements,
}

impl Hook {
    pub(super) fn read(properties: &Properties, billboard: bool) -> Self {
        let named = match properties.get("Adornee") {
            Some(&Variant::Ref(referent)) => Some(referent),
            _ => None,
        };
        let by = match billboard {
            true => By::Billboard {
                size: span(properties, "Size"),
                view: ["StudsOffset", "ExtentsOffset"].map(|name| vector3(properties, name)),
                world: ["StudsOffsetWorldSpace", "ExtentsOffsetWorldSpace"]
                    .map(|name| vector3(properties, name)),
                size_offset: vector2(properties, "SizeOffset"),
            },
            false => By::Surface {
                face: face(properties),
                z_offset: float(properties, "ZOffset", 0.0),
                pixels: Pixels::of(properties),
            },
        };
        Hook { named, by }
    }

    /// What the canvas hangs off: `Adornee` where it points at a live instance,
    /// the parent otherwise, Roblox's own rule is that the property *overrides*
    /// the parent rather than complementing it.
    pub(super) fn adornee(&self, dom: &WeakDom, parent: Option<Ref>) -> Option<Ref> {
        (self.named)
            .filter(|&named| dom.get(named).is_some())
            .or(parent)
    }

    /// The canvas' size and where it hangs off `adornee`.
    pub(super) fn hang(&self, scene: Hanging<'_>, adornee: Ref) -> Option<([f32; 2], Anchor)> {
        Some(match self.by {
            By::Billboard {
                size,
                view: [view, view_extents],
                world: [world, world_extents],
                size_offset,
            } => {
                let origin = origin(scene, adornee)?;
                // Next to no canvas counts in its adornee's size, which for
                // a model is a walk of the model.
                let half = match view_extents == Vec3::ZERO && world_extents == Vec3::ZERO {
                    true => Vec3::ZERO,
                    false => half_extents(scene, adornee),
                };
                (
                    billboard_canvas(size),
                    Anchor::Billboard {
                        origin,
                        size: studs(size),
                        pixels: pixels(size),
                        view_offset: view + view_extents * half,
                        world_offset: world + world_extents * half,
                        size_offset,
                    },
                )
            }
            By::Surface {
                face,
                z_offset,
                pixels,
            } => {
                let placement = scene.placements.placement(adornee)?;
                let corners = face_corners(face, &placement, z_offset);
                (
                    pixels.canvas(face_studs(&corners)),
                    Anchor::Surface { corners },
                )
            }
        })
    }
}

/// The world position a billboard hangs off: an `Attachment`'s resolved CFrame
/// or a part's own centre.
fn origin(scene: Hanging<'_>, adornee: Ref) -> Option<Vec3> {
    let instance = scene.dom.get(adornee)?;
    if scene
        .database
        .is_subclass_of(instance.class(), ATTACHMENT_CLASS)
    {
        return world_cframe(scene.dom, &ParentMap::build(scene.dom), adornee)
            .map(|frame| frame.w_axis.truncate());
    }
    if let Some(placement) = scene.placements.placement(adornee) {
        return Some(placement.model.w_axis.truncate());
    }
    // A model (a nameplate hung straight off a character): the middle of
    // its parts.
    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for part in crate::scene::descendants_of(scene.dom, adornee) {
        if let Some(placement) = scene.placements.placement(part) {
            let at = placement.model.w_axis.truncate();
            low = low.min(at);
            high = high.max(at);
        }
    }
    (low.x <= high.x).then(|| (low + high) / 2.0)
}

/// Half the adornee's world bounding box, what `ExtentsOffset` and
/// `ExtentsOffsetWorldSpace` count in: (0, 1, 0) is the adornee's top.
/// Nothing for an attachment.
fn half_extents(scene: Hanging<'_>, adornee: Ref) -> Vec3 {
    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for part in crate::scene::descendants_of(scene.dom, adornee) {
        if let Some(placement) = scene.placements.placement(part) {
            // The matrix scales a unit cube to the part.
            let m = placement.model;
            let centre = m.w_axis.truncate();
            let reach =
                (m.x_axis.truncate().abs() + m.y_axis.truncate().abs() + m.z_axis.truncate().abs())
                    / 2.0;
            low = low.min(centre - reach);
            high = high.max(centre + reach);
            if part == adornee {
                break;
            }
        }
    }
    if low.x <= high.x {
        (high - low) / 2.0
    } else {
        Vec3::ZERO
    }
}

fn vector3(properties: &Properties, name: &str) -> Vec3 {
    match properties.get(name) {
        Some(Variant::Vector3(value)) => Vec3::new(value.x, value.y, value.z),
        _ => Vec3::ZERO,
    }
}
