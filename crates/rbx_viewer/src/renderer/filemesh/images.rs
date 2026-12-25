//! The `TextureID` images file meshes are skinned with, deduplicated as batches
//! ask for them.
//!
//! Kept apart from the batches so the images outlive any one quality level: a cap
//! change re-views them (see [`Images::rebind`]) rather than downloading or
//! uploading anything again. A scene rebuild keeps only the images the new
//! scene still names (see [`Images::recycle`]): a script's `EditableImage`
//! is keyed by its version, so one painted every frame of a playtest names
//! a new image every rebuild, and keeping them all held on to every
//! version's texture for the rest of the session.

use crate::hash::FastSet;
use rbx_assets::AssetRef;
use std::collections::HashMap;

use super::super::texture::Uploaded;
use super::pipelines::Skin;
use super::GroupKey;
use crate::assets::Image;
use crate::scene::Resolved;

/// Everything binding one image needs besides the image: they never vary within a
/// scene, only with the quality level.
#[derive(Clone, Copy)]
pub(super) struct Binding<'a> {
    pub(super) layout: &'a wgpu::BindGroupLayout,
    pub(super) sampler: &'a wgpu::Sampler,
    pub(super) max_size: u32,
}

#[derive(Default)]
pub(super) struct Images {
    slots: HashMap<AssetRef, usize>,
    uploads: Vec<Uploaded>,
    pub(super) bind_groups: Vec<wgpu::BindGroup>,
    /// Slots [`Images::sweep`] emptied, for the next images to take.
    free: Vec<usize>,
}

impl Images {
    /// Empties the cache for a scene rebuild, handing back every upload by
    /// the image it holds, for [`Images::slot`] to take back the ones the
    /// new scene still names. Whatever is left in it once the rebuild is
    /// done is dropped with it.
    pub(super) fn recycle(&mut self) -> HashMap<AssetRef, Uploaded> {
        self.bind_groups.clear();
        self.free.clear();
        let mut uploads: Vec<Option<Uploaded>> = std::mem::take(&mut self.uploads)
            .into_iter()
            .map(Some)
            .collect();
        std::mem::take(&mut self.slots)
            .into_iter()
            .filter_map(|(reference, index)| Some((reference, uploads[index].take()?)))
            .collect()
    }

    /// The skin one group key resolves to, or `None` when its texture never
    /// downloaded and the batch has to be dropped. An image in `spare` (see
    /// [`Images::recycle`]) is taken back rather than uploaded again.
    pub(super) fn slot(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        binding: Binding<'_>,
        resolved: &Resolved,
        key: &GroupKey,
        spare: &mut HashMap<AssetRef, Uploaded>,
    ) -> Option<Skin> {
        if let Some(index) = key.appearance {
            return Some(Skin::Appearance(index));
        }
        let Some(reference) = &key.texture else {
            return Some(Skin::Plain);
        };

        let image = resolved.images.get(reference)?;
        let slot = *self.slots.entry(reference.clone()).or_insert_with(|| {
            let upload = spare
                .remove(reference)
                .unwrap_or_else(|| Uploaded::color(device, queue, image));
            let bound = upload.bind(device, binding.layout, binding.sampler, binding.max_size);
            match self.free.pop() {
                Some(slot) => {
                    self.bind_groups[slot] = bound;
                    self.uploads[slot] = upload;
                    slot
                }
                None => {
                    self.bind_groups.push(bound);
                    self.uploads.push(upload);
                    self.bind_groups.len() - 1
                }
            }
        });
        Some(Skin::Image(slot))
    }

    /// Lets go of the images in no slot of `used`: a blank texel stands in
    /// for each until another image takes its slot.
    pub(super) fn sweep(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        binding: Binding<'_>,
        used: &FastSet<usize>,
    ) {
        let gone: Vec<usize> = self
            .slots
            .values()
            .copied()
            .filter(|slot| !used.contains(slot))
            .collect();
        self.slots.retain(|_, slot| used.contains(slot));
        for slot in gone {
            let blank = Uploaded::color(
                device,
                queue,
                &Image {
                    width: 1,
                    height: 1,
                    pixels: vec![255; 4],
                },
            );
            self.bind_groups[slot] =
                blank.bind(device, binding.layout, binding.sampler, binding.max_size);
            self.uploads[slot] = blank;
            self.free.push(slot);
        }
    }

    /// Re-views every image at the new cap, behind a sampler rebuilt at the new
    /// anisotropy.
    pub(super) fn rebind(&mut self, device: &wgpu::Device, binding: Binding<'_>) {
        self.bind_groups = self
            .uploads
            .iter()
            .map(|upload| upload.bind(device, binding.layout, binding.sampler, binding.max_size))
            .collect();
    }
}
