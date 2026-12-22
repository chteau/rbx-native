//! Where a file mesh's native geometry goes: which asset a `MeshPart` or a
//! `SpecialMesh` FileMesh child draws, and the transform that fits it to the
//! part. Read off the DOM alone, before the mesh itself is known, so the same
//! answer serves both the scene builder and a hit test that has nothing but
//! the DOM in hand.

use glam::{Mat4, Vec3};
use rbx_assets::AssetRef;
use rbx_dom::{Instance, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::{parsed_asset_ref, vector3, FILE_MESH, HEAD_MESH, MESH_PART};
use crate::scene::{cframe_matrix, shape::head_extent};
use crate::textures::{content_property, editable_version_key};

/// What a `SpecialMesh` of `MeshType.Head` draws: the Studio content file the
/// engine itself names for it, fetched like any other `rbxasset://` file.
const HEAD_MESH_PATH: &str = "avatar/heads/head.mesh";
/// The extent Studio fits `head.mesh` by, though its vertices only span 1.2
/// studs a side: measured against Studio, every head draws at 0.96 of its
/// [`head_extent`], three sizes and Scales agreeing to within half a percent.
const HEAD_MESH_EXTENT: f32 = 1.25;

/// How to place a mesh asset's native geometry in the world, before the mesh
/// itself is known.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Fit {
    /// `MeshPart`, or a `SpecialMesh` Head: native geometry is scaled
    /// componentwise so its own extent matches `size`: `InitialSize` if the
    /// file carries it (undocumented but still round-tripped by Studio),
    /// otherwise the mesh's own bounds.
    Part {
        cframe: Mat4,
        size: Vec3,
        initial_size: Option<Vec3>,
    },
    /// `SpecialMesh`: native geometry (studs as authored) is scaled by `Scale`
    /// then translated by `Offset`, both in the parent part's own frame. The
    /// part's `size` plays no part in this: unlike `MeshPart`, nothing here
    /// asks the mesh to fit any particular extent.
    Special {
        cframe: Mat4,
        scale: Vec3,
        offset: Vec3,
    },
}

impl Fit {
    /// The `CFrame` of the part it is on.
    pub(super) fn frame(&self) -> Mat4 {
        match self {
            Fit::Part { cframe, .. } | Fit::Special { cframe, .. } => *cframe,
        }
    }

    /// The same fit on a part standing at `frame`.
    pub(super) fn at(mut self, frame: Mat4) -> Fit {
        match &mut self {
            Fit::Part { cframe, .. } | Fit::Special { cframe, .. } => *cframe = frame,
        }
        self
    }

    /// Everything but [`Fit::frame`], into a fingerprint.
    pub(super) fn hash_shape(&self, into: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        let (kind, a, b) = match self {
            Fit::Part {
                size, initial_size, ..
            } => (initial_size.is_some(), *size, initial_size.unwrap_or(*size)),
            Fit::Special { scale, offset, .. } => (false, *scale, *offset),
        };
        kind.hash(into);
        for value in a.to_array().into_iter().chain(b.to_array()) {
            value.to_bits().hash(into);
        }
    }

    /// The model matrix `mesh`'s native vertices are drawn through.
    pub(crate) fn transform(&self, mesh: &rbx_mesh::Mesh) -> Mat4 {
        match self {
            Fit::Part { cframe, .. } => *cframe * self.local(mesh),
            Fit::Special {
                cframe,
                scale,
                offset,
            } => *cframe * Mat4::from_translation(*offset) * Mat4::from_scale(*scale),
        }
    }

    /// `mesh`'s native vertices in the part's own frame: [`Fit::transform`]
    /// without the part's `CFrame`.
    pub(crate) fn local(&self, mesh: &rbx_mesh::Mesh) -> Mat4 {
        match self {
            Fit::Part {
                size, initial_size, ..
            } => {
                let native = initial_size
                    .filter(|v| v.min_element() > f32::EPSILON)
                    .unwrap_or_else(|| Vec3::from(mesh.bounds.size()))
                    .max(Vec3::splat(f32::EPSILON));
                Mat4::from_scale(*size / native)
            }
            Fit::Special { scale, offset, .. } => {
                Mat4::from_translation(*offset) * Mat4::from_scale(*scale)
            }
        }
    }
}

/// Which mesh asset `referent` draws and how it is fitted, or `None` for a
/// part that is not file-mesh-backed. Same precedence as [`super::plan`]: a
/// `MeshPart`'s own mesh first, then a plain part wearing a `SpecialMesh`
/// FileMesh child.
pub(crate) fn of(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    referent: Ref,
) -> Option<(AssetRef, Fit)> {
    let instance = dom.get(referent)?;
    mesh_part(database, instance)
        .or_else(|| special_mesh(dom, instance).map(|(_, asset, fit)| (asset, fit)))
}

/// A `MeshPart`'s own `MeshId`, fitted to its `size`.
pub(crate) fn mesh_part(
    database: &ReflectionDatabase,
    instance: &Instance,
) -> Option<(AssetRef, Fit)> {
    if !database.is_subclass_of(instance.class(), MESH_PART) {
        return None;
    }
    let properties = instance.properties();
    // A script's `EditableMesh` (`CreateMeshPartAsync`) is drawn from memory.
    let mesh = content_property(properties, "MeshId")
        .and_then(parsed_asset_ref)
        .or_else(|| properties.get("MeshContent").and_then(editable_version_key))?;
    let Some(&Variant::Vector3(size)) = properties.get("size") else {
        return None;
    };
    let Some(Variant::CFrame(cframe)) = properties.get("CFrame") else {
        return None;
    };
    let initial_size = match properties.get("InitialSize") {
        Some(&Variant::Vector3(v)) => Some(Vec3::new(v.x, v.y, v.z)),
        _ => None,
    };
    let fit = Fit::Part {
        cframe: cframe_matrix(cframe),
        size: Vec3::new(size.x, size.y, size.z),
        initial_size,
    };
    Some((mesh, fit))
}

/// The `SpecialMesh` child that replaces `part`'s own geometry with a mesh
/// asset, with the child itself so the scene builder can read the texture and
/// tint only it cares about: a FileMesh draws its own `MeshId` at its native
/// size, a Head draws Studio's `head.mesh` fitted to the part (see
/// [`head_extent`]). Every other `MeshType` is procedural, built in
/// `scene::shape::resolve`.
pub(crate) fn special_mesh<'a>(
    dom: &'a WeakDom,
    part: &Instance,
) -> Option<(&'a Instance, AssetRef, Fit)> {
    let Some(Variant::CFrame(cframe)) = part.properties().get("CFrame") else {
        return None;
    };
    let child = part.children().iter().find_map(|&child_ref| {
        let child = dom.get(child_ref)?;
        (child.class() == "SpecialMesh").then_some(child)
    })?;
    let properties = child.properties();
    let cframe = cframe_matrix(cframe);
    let scale = vector3(properties.get("Scale"), Vec3::ONE);
    let offset = vector3(properties.get("Offset"), Vec3::ZERO);
    match properties.get("MeshType") {
        Some(&Variant::Enum(FILE_MESH)) => {
            // A script's `EditableMesh` (`CreateMeshPartAsync`) is drawn from memory.
            let mesh = content_property(properties, "MeshId")
                .and_then(parsed_asset_ref)
                .or_else(|| properties.get("MeshContent").and_then(editable_version_key))?;
            let fit = Fit::Special {
                cframe,
                scale,
                offset,
            };
            Some((child, mesh, fit))
        }
        Some(&Variant::Enum(HEAD_MESH)) => {
            let Some(&Variant::Vector3(size)) = part.properties().get("size") else {
                return None;
            };
            let fit = Fit::Part {
                cframe: cframe * Mat4::from_translation(offset),
                size: head_extent(Vec3::new(size.x, size.y, size.z) * scale),
                initial_size: Some(Vec3::splat(HEAD_MESH_EXTENT)),
            };
            Some((child, AssetRef::Native(HEAD_MESH_PATH.to_string()), fit))
        }
        _ => None,
    }
}
