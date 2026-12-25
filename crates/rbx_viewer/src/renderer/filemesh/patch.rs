//! The Properties-panel fast path for one resolved mesh instance, the
//! file-mesh counterpart of `renderer::shaped::Shaped::sync` and
//! `renderer::translucent::Translucent::sync`.

use std::collections::HashMap;

use rbx_dom::Ref;

use super::super::cull::Sphere;
use super::super::skinning::Layout;
use super::pipelines::Skin;
use super::vertex::{AppearanceVertex, TexturedVertex};
use super::{blends, build, center, raw, vertex_bytes, Blended, FileMeshes, GroupKey};
use super::{Binding, Geometry};
use crate::scene::{Resolved, ResolvedInstance};

impl FileMeshes {
    /// Brings both passes in line with one edited instance: rewritten where
    /// it is if its (mesh, skin) batch and opaque/blended side are unchanged,
    /// otherwise taken out of whichever batch held it and put into the one
    /// it belongs in now, built on the spot if no instance drew through
    /// that batch before, against `resolved`'s already-downloaded assets.
    ///
    /// `false` when that new batch would need a mesh or texture `resolved`
    /// never downloaded, which `Scene::resync_part` already refuses;
    /// the caller falls back to a full reload.
    pub(in crate::renderer) fn sync(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        resolved: &Resolved,
        instance: &ResolvedInstance,
    ) -> bool {
        let key = GroupKey::of(instance);
        if blends(resolved, &key) || instance.alpha < 1.0 {
            self.opaque.remove(instance.referent);
            self.place_blended(device, queue, resolved, key, instance)
        } else {
            self.remove_blended(instance.referent);
            // Built ahead of `sync` rather than in its closure: the closure
            // would need `self.images` while `self.opaque` is borrowed.
            let sphere = self.extents.sphere(resolved, instance);
            let geometry = if self.opaque.groups().iter().any(|group| group.key == key) {
                None
            } else {
                match self.geometry_for(device, queue, resolved, &key) {
                    Some(geometry) => Some(geometry),
                    None => return false,
                }
            };
            self.opaque.sync(
                device,
                instance.referent,
                Some((key, raw(instance), sphere)),
                |_| geometry,
            )
        }
    }

    /// [`FileMeshes::sync`] for an instance that only moved since this pass
    /// last had it, which is then in the batch it belongs in already. `None`
    /// where neither pass holds it, otherwise its sphere where it is now.
    pub(in crate::renderer) fn moved(
        &mut self,
        resolved: &Resolved,
        instance: &ResolvedInstance,
    ) -> Option<Sphere> {
        let sphere = self.extents.sphere(resolved, instance);
        if (self.opaque).rewrite(instance.referent, raw(instance), sphere) {
            return Some(sphere);
        }
        let batch = *self.blended_index.get(&instance.referent)?;
        let held =
            (self.blended[batch].items.iter_mut()).find(|(held, ..)| *held == instance.referent)?;
        *held = (instance.referent, center(instance), raw(instance), sphere);
        Some(sphere)
    }

    /// Drops an instance the scene no longer draws at all (it turned fully
    /// transparent, or is gone); a no-op for one neither pass held.
    pub(in crate::renderer) fn remove(&mut self, referent: Ref) {
        self.opaque.remove(referent);
        self.remove_blended(referent);
    }

    /// Uploads what the edits since the last frame owe the opaque batches,
    /// see `slots::Slots::flush`. The blended batches re-upload every frame
    /// regardless (see `FileMeshes::prepare`).
    pub(in crate::renderer) fn flush(&mut self, owed: &mut crate::renderer::slots::Gather) {
        self.opaque.flush(owed);
    }

    /// Re-uploads the vertices of every batch drawing one of `meshes` from
    /// what `resolved` now holds for it, a skinned mesh's new pose. Only the
    /// vertex buffer is written: the same mesh with the same topology, in
    /// the same batch, under the same skin.
    pub(in crate::renderer) fn refresh(
        &mut self,
        queue: &wgpu::Queue,
        resolved: &Resolved,
        meshes: &[rbx_assets::AssetRef],
    ) {
        let opaque = self
            .opaque
            .groups()
            .iter()
            .map(|group| (&group.key, &group.extra));
        let blended = self
            .blended
            .iter()
            .map(|blended| (&blended.key, &blended.geometry));
        for (key, geometry) in opaque.chain(blended) {
            if !meshes.contains(&key.mesh) {
                continue;
            }
            let Some(mesh) = resolved.meshes.get(&key.mesh) else {
                continue;
            };
            let painted = crate::scene::is_painted_union(&key.mesh);
            let bytes = vertex_bytes(mesh, geometry.skin, painted);
            if bytes.len() as u64 == geometry.vertices.size() {
                queue.write_buffer(&geometry.vertices, 0, &bytes);
            }
        }
    }

    /// Takes on the appearances `resolved` has gained since the last build,
    /// which come after those already uploaded.
    pub(in crate::renderer) fn hold_appearances(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        resolved: &Resolved,
    ) {
        if self.appearances.len() == resolved.appearances.len() {
            return;
        }
        let binding = Binding {
            layout: &self.appearance_layout,
            sampler: &self.sampler,
            max_size: self.texture_max_size,
        };
        self.appearances.rebuild(device, queue, binding, resolved);
    }

    /// Uploads `meshes` again for the batches already drawing them: their
    /// keys stand for another shape now.
    pub(in crate::renderer) fn reshape(
        &mut self,
        device: &wgpu::Device,
        resolved: &Resolved,
        meshes: &[rbx_assets::AssetRef],
    ) {
        self.extents.forget(meshes);
        let fresh = |key: &GroupKey, geometry: &Geometry| {
            let changed = meshes.contains(&key.mesh);
            let mesh = changed.then(|| resolved.meshes.get(&key.mesh)).flatten()?;
            Some(build(device, &key.mesh, mesh, geometry.skin))
        };
        self.opaque.refit(fresh);
        for blended in &mut self.blended {
            if let Some(geometry) = fresh(&blended.key, &blended.geometry) {
                blended.geometry = geometry;
            }
        }
    }

    /// Drops the batches nothing is drawn with any more, and their images.
    pub(in crate::renderer) fn sweep(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.opaque.sweep();
        self.blended.retain(|blended| !blended.items.is_empty());
        self.blended_index.clear();
        for (batch, blended) in self.blended.iter().enumerate() {
            let referents = blended.items.iter().map(|(referent, ..)| *referent);
            self.blended_index
                .extend(referents.map(|referent| (referent, batch)));
        }
        self.order.clear();
        let opaque = self.opaque.groups().iter().map(|group| group.extra.skin);
        let blended = self.blended.iter().map(|blended| blended.geometry.skin);
        let used = opaque
            .chain(blended)
            .filter_map(|skin| match skin {
                Skin::Image(slot) => Some(slot),
                _ => None,
            })
            .collect();
        let binding = Binding {
            layout: &self.image_layout,
            sampler: &self.sampler,
            max_size: self.texture_max_size,
        };
        self.images.sweep((device, queue), binding, &used);
    }

    /// Every vertex buffer drawing one of the meshes, with where its
    /// position, normal and tangent sit, what `renderer::skinning` writes a
    /// pose into.
    pub(in crate::renderer) fn skinning_targets(
        &self,
    ) -> impl Iterator<Item = (&rbx_assets::AssetRef, &wgpu::Buffer, Layout)> {
        let opaque = self
            .opaque
            .groups()
            .iter()
            .map(|group| (&group.key.mesh, &group.extra));
        let blended = self
            .blended
            .iter()
            .map(|blended| (&blended.key.mesh, &blended.geometry));
        opaque
            .chain(blended)
            .map(|(key, geometry)| (key, &geometry.vertices, layout(geometry.skin)))
    }

    fn remove_blended(&mut self, referent: Ref) {
        let Some(batch) = self.blended_index.remove(&referent) else {
            return;
        };
        let items = &mut self.blended[batch].items;
        if let Some(position) = items.iter().position(|(held, ..)| *held == referent) {
            // Any order will do: `prepare` re-sorts before the next draw.
            items.swap_remove(position);
        }
    }

    fn place_blended(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        resolved: &Resolved,
        key: GroupKey,
        instance: &ResolvedInstance,
    ) -> bool {
        let item = (
            instance.referent,
            center(instance),
            raw(instance),
            self.extents.sphere(resolved, instance),
        );
        if let Some(&batch) = self.blended_index.get(&instance.referent) {
            let blended = &mut self.blended[batch];
            if blended.key == key {
                if let Some(held) = blended
                    .items
                    .iter_mut()
                    .find(|(held, ..)| *held == instance.referent)
                {
                    *held = item;
                    return true;
                }
            }
            self.remove_blended(instance.referent);
        }

        let batch = match self.blended.iter().position(|blended| blended.key == key) {
            Some(batch) => batch,
            None => {
                let Some(geometry) = self.geometry_for(device, queue, resolved, &key) else {
                    return false;
                };
                self.blended
                    .push(Blended::new(device, key, geometry, Vec::new()));
                self.blended.len() - 1
            }
        };
        let blended = &mut self.blended[batch];
        blended.items.push(item);
        if blended.items.len() > blended.capacity {
            blended.capacity = (blended.capacity * 2).max(blended.items.len());
            blended.instances = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rbxview filemesh instances"),
                size: (blended.capacity * std::mem::size_of::<super::InstanceRaw>())
                    as wgpu::BufferAddress,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        self.blended_index.insert(instance.referent, batch);
        true
    }

    /// A new batch's geometry for `key`, binding its texture if no batch has
    /// yet, `None` when the mesh or the image never downloaded.
    fn geometry_for(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        resolved: &Resolved,
        key: &GroupKey,
    ) -> Option<Geometry> {
        let mesh = resolved.meshes.get(&key.mesh)?;
        let binding = Binding {
            layout: &self.image_layout,
            sampler: &self.sampler,
            max_size: self.texture_max_size,
        };
        let skin =
            self.images
                .slot((device, queue), binding, resolved, key, &mut HashMap::new())?;
        Some(build(device, &key.mesh, mesh, skin))
    }
}

/// Where each skin's vertex format keeps what skinning writes.
fn layout(skin: Skin) -> Layout {
    const FLOAT: usize = std::mem::size_of::<f32>();
    let floats = |size: usize| (size / FLOAT) as u32;
    match skin {
        Skin::Plain => Layout {
            stride: floats(std::mem::size_of::<super::BoxVertex>()),
            normal: Some(3),
            tangent: None,
        },
        Skin::Image(_) => Layout {
            stride: floats(std::mem::size_of::<TexturedVertex>()),
            normal: Some(3),
            tangent: None,
        },
        Skin::Appearance(_) => Layout {
            stride: floats(std::mem::size_of::<AppearanceVertex>()),
            normal: Some(3),
            tangent: Some(8),
        },
    }
}
