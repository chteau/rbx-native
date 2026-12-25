//! The scene's shadow casters, as the buffers the depth pass instances.
//!
//! Split out from [`super::Shadows`] because they are the one part of the map that
//! a quality level never touches: the map's size changes with the level, the
//! casters in it do not.

use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use rbx_assets::AssetRef;

use super::super::cull::Extents;
pub(super) use super::super::cull::Sphere;
use super::super::rebuild::take_spare;
use super::super::slots::keyed::Keyed;
use super::super::slots::{Roster, Side};
use crate::gpu::BufferInit;
use crate::scene::{of_part, Part, PartId, Resolved, ResolvedInstance, Scene, ShapeKind};

pub(super) const POSITION_ATTRIBUTE: [wgpu::VertexAttribute; 1] =
    wgpu::vertex_attr_array![0 => Float32x3];
pub(super) const CASTER_ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
    1 => Float32x4,
    2 => Float32x4,
    3 => Float32x4,
    4 => Float32x4,
];

/// One caster: where it stands, and nothing else.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(super) struct CasterRaw {
    model: [[f32; 4]; 4],
}

/// The casters of every unit shape, drawn against [`super::Meshes`]' own
/// buffers. Indexed separately from `Shaped`'s own batches: a caster batch
/// is filtered by `casts_shadow()` alone, not by drawn/translucent too, so
/// the same part lands at a different slot in each.
pub(super) type ShapeBatches = Keyed<ShapeKind, (), CasterRaw, Sphere, PartId>;

/// A file mesh's positions and indices, the payload of one [`MeshBatches`]
/// group. A mesh's skin is irrelevant to a depth pass, so the (mesh, skin)
/// split the colour pass batches by collapses back to one batch per mesh.
pub(in crate::renderer) struct MeshGeometry {
    pub(in crate::renderer) vertices: wgpu::Buffer,
    pub(in crate::renderer) indices: wgpu::Buffer,
    pub(in crate::renderer) index_count: u32,
}

/// Each caster's sphere rides beside it, as a shape caster's does.
pub(super) type MeshBatches = Keyed<AssetRef, MeshGeometry, CasterRaw, Sphere>;

/// The casters among the scene's parts, grouped by unit shape. Translucent
/// parts are in: Roblox casts a full shadow from anything below `Transparency`
/// 1, which is why the reference capture's 0.7-transparent slab still has one.
pub(super) fn shape_batches(device: &wgpu::Device, scene: &Scene) -> ShapeBatches {
    let mut batches = Keyed::new("rbxview shadow casters");
    for kind in super::super::shaped::kinds(scene.parts()) {
        let roster = Roster::from_iter(
            scene
                .parts()
                .iter()
                .filter(|part| part.kind == kind && part.casts_shadow())
                .map(|part| (part.id, raw(part.transform), sphere(part))),
        );
        if roster.len() > 0 {
            batches.add_group(device, kind, (), roster);
        }
    }
    batches
}

/// Brings the shape casters in line with one edited part, see
/// `renderer::shaped::Shaped::sync` for the same four outcomes.
pub(super) fn sync_shape(device: &wgpu::Device, batches: &mut ShapeBatches, part: &Part) {
    let wanted = part
        .casts_shadow()
        .then(|| (part.kind, raw(part.transform), sphere(part)));
    batches.sync(device, part.id, wanted, |_| Some(()));
}

/// The casters among the resolved file meshes, one batch per mesh asset.
///
/// `spare` is the previous scene's geometry by mesh asset (see
/// `Shadows::rebuild`), taken over wherever the same mesh casts again rather
/// than copied out of the mesh and uploaded a second time; empty for a first
/// build.
pub(super) fn mesh_batches(
    device: &wgpu::Device,
    resolved: &Resolved,
    spare: &mut Vec<(AssetRef, MeshGeometry)>,
    extents: &mut Extents,
) -> MeshBatches {
    let mut batches = Keyed::new("rbxview shadow casters");
    let mut order: Vec<AssetRef> = Vec::new();
    for instance in resolved.instances.iter().filter(|i| casts(i)) {
        if !order.contains(&instance.mesh) {
            order.push(instance.mesh.clone());
        }
    }
    for reference in order {
        let Some(geometry) = take_spare(spare, &reference, |_| true)
            .or_else(|| geometry(device, resolved, &reference))
        else {
            continue;
        };
        let roster = Roster::from_iter(
            resolved
                .instances
                .iter()
                .filter(|i| casts(i) && i.mesh == reference)
                .map(|i| (i.referent, raw(i.model), extents.sphere(resolved, i))),
        );
        batches.add_group(device, reference, geometry, roster);
    }
    batches
}

/// Whether a resolved instance reaches the depth pass: the part's own
/// `CastShadow`, and only while an isolation does not hide it, the same
/// two questions [`Part::casts_shadow`] answers for a box.
fn casts(instance: &ResolvedInstance) -> bool {
    instance.casts_shadow && instance.is_drawn()
}

/// [`sync_shape`] for a resolved file mesh. `false` when the instance now
/// casts through a mesh `resolved` never downloaded, which
/// `Scene::resync_part` already refuses, so this is a defensive
/// answer rather than a documented case.
pub(super) fn sync_mesh(
    device: &wgpu::Device,
    batches: &mut MeshBatches,
    resolved: &Resolved,
    instance: &ResolvedInstance,
    extents: &mut Extents,
) -> bool {
    let wanted = casts(instance).then(|| {
        (
            instance.mesh.clone(),
            raw(instance.model),
            extents.sphere(resolved, instance),
        )
    });
    batches.sync(device, instance.referent, wanted, |mesh| {
        geometry(device, resolved, mesh)
    })
}

/// [`sync_mesh`] for an instance that only moved, to the sphere given.
/// `false` when no batch holds one that casts.
pub(super) fn move_mesh(
    batches: &mut MeshBatches,
    instance: &ResolvedInstance,
    sphere: Sphere,
) -> bool {
    !casts(instance) || batches.rewrite(instance.referent, raw(instance.model), sphere)
}

/// A mesh asset's positions and indices, uploaded on their own: the only
/// thing a pass that draws silhouettes rather than surfaces needs of it.
/// Shared with `renderer::highlight`, which re-draws geometry into a mask for
/// the same reason this one re-draws it into a depth map.
pub(in crate::renderer) fn geometry(
    device: &wgpu::Device,
    resolved: &Resolved,
    mesh: &AssetRef,
) -> Option<MeshGeometry> {
    let mesh = resolved.meshes.get(mesh)?;
    let positions: Vec<[f32; 3]> = mesh.vertices.iter().map(|vertex| vertex.position).collect();
    let indices = mesh.lod0();
    Some(MeshGeometry {
        vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rbxview shadow vertices"),
            contents: bytemuck::cast_slice(&positions),
            // Writable so a skinned mesh's pose can be re-uploaded in place
            // (see [`refresh`]) or written by the skinning pass (see
            // `renderer::skinning`).
            usage: wgpu::BufferUsages::VERTEX
                | wgpu::BufferUsages::COPY_DST
                | crate::renderer::skinning::vertex_usage(device),
        }),
        indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rbxview shadow indices"),
            contents: bytemuck::cast_slice(indices),
            usage: wgpu::BufferUsages::INDEX,
        }),
        index_count: indices.len() as u32,
    })
}

/// Re-uploads the positions of every caster batch drawing one of `meshes`
/// from what `resolved` now holds for it, a skinned mesh's new pose. The
/// highlight and selection masks hold the same batches and go through here
/// too.
pub(in crate::renderer) fn refresh<T: Pod, S: Side>(
    queue: &wgpu::Queue,
    batches: &Keyed<AssetRef, MeshGeometry, T, S>,
    resolved: &Resolved,
    meshes: &[AssetRef],
) {
    for group in batches.groups() {
        if !meshes.contains(&group.key) {
            continue;
        }
        let Some(mesh) = resolved.meshes.get(&group.key) else {
            continue;
        };
        let positions: Vec<[f32; 3]> = mesh.vertices.iter().map(|vertex| vertex.position).collect();
        let bytes: &[u8] = bytemuck::cast_slice(&positions);
        if bytes.len() as u64 == group.extra.vertices.size() {
            queue.write_buffer(&group.extra.vertices, 0, bytes);
        }
    }
}

/// Uploads `meshes` again for the batches already drawing them, whose keys
/// stand for another shape now.
pub(in crate::renderer) fn reshape<T: Pod, S: Side>(
    device: &wgpu::Device,
    batches: &mut Keyed<AssetRef, MeshGeometry, T, S>,
    resolved: &Resolved,
    meshes: &[AssetRef],
) {
    batches.refit(|key, _| {
        meshes
            .contains(key)
            .then(|| geometry(device, resolved, key))
            .flatten()
    });
}

/// Every caster batch's positions buffer, for `renderer::skinning`. The
/// masks' batches go through here too.
pub(in crate::renderer) fn skinning_targets<T: Pod, S: Side>(
    batches: &Keyed<AssetRef, MeshGeometry, T, S>,
) -> impl Iterator<Item = (&AssetRef, &wgpu::Buffer, crate::renderer::skinning::Layout)> {
    batches.groups().iter().map(|group| {
        (
            &group.key,
            &group.extra.vertices,
            crate::renderer::skinning::Layout::POSITIONS,
        )
    })
}

fn raw(model: Mat4) -> CasterRaw {
    CasterRaw {
        model: model.to_cols_array_2d(),
    }
}

fn sphere(part: &Part) -> Sphere {
    let extent = of_part(part);
    (extent.center(), extent.radius())
}
