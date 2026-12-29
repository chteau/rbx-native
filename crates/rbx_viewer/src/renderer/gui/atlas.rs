//! The images every GUI tree in a place samples, uploaded once and shared by
//! the screen overlay and every offscreen canvas.

use std::collections::HashMap;
use std::sync::Mutex;

use rbx_assets::AssetRef;
use rbx_dom::editable::{lock, Editable, Pixels};

use super::super::rebuild::untried;
use super::super::texture;
use super::text::GlyphAtlas;
use crate::assets::Image;
use crate::load::Answered;
use crate::quality::QualityProfile;

/// Where one image's bind groups live, and the pixel size `ScaleType.Fit`/
/// `Crop` need to letterbox or crop, the plan and layout stages never see an
/// actual texture, so this is the first point anything does.
#[derive(Debug, Clone, Copy)]
pub(super) struct Slot {
    /// Bilinear sampling, the default.
    pub(super) linear: usize,
    /// `ResampleMode.Pixelated`.
    pub(super) nearest: usize,
    pub(super) size: [f32; 2],
}

/// The slot text quads sample: the glyph atlas, uploaded from
/// [`Atlas::sync_glyphs`] rather than decoded from an asset.
/// `quads::WHITE`, the flat texel every untextured quad samples.
const WHITE_SLOT: usize = 0;
pub(super) const GLYPHS: usize = 1;

/// Coverage, not colour: a glyph's alpha must not be sRGB-decoded on the way
/// to the shader, and its white RGB is 1.0 in either encoding.
const GLYPH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub(super) struct Atlas {
    pub(super) image_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// A second sampler rather than a second `Atlas`: every image still needs
    /// only one upload, just two bind groups over the same texture view.
    nearest_sampler: wgpu::Sampler,
    groups: Vec<wgpu::BindGroup>,
    /// The glyph texture behind slot [`GLYPHS`] and its side, replaced when
    /// the CPU atlas grows past it.
    /// With the glyph atlas's side and generation it holds.
    glyphs: Option<((u32, u32), wgpu::Texture)>,
    /// Kept alive beside the bind groups that view them, identical role to
    /// `renderer::trail::Slot`.
    #[allow(dead_code)]
    uploads: Vec<texture::Uploaded>,
    /// Only holds the images that actually decoded: an `ImageLabel` whose
    /// asset is missing draws nothing, the way Roblox itself leaves it blank.
    slot_of: HashMap<AssetRef, Slot>,
    /// Every reference [`Atlas::extend`] ever tried, the failed ones
    /// included, `slot_of` cannot tell those from one never asked for, and
    /// a scene rebuild must not fetch a missing asset again on every edit.
    tried: HashMap<AssetRef, ()>,
    /// A script's `EditableImage`s: the pixel version each slot shows and
    /// the index of its upload in `uploads`.
    editables: HashMap<AssetRef, (u64, usize)>,
    /// Each decoded image's index in `uploads`, which a particle's detail
    /// and warp layers bind directly (see [`Atlas::layer_group`]).
    upload_of: HashMap<AssetRef, usize>,
    /// See [`Atlas::revision`].
    revision: u64,
}

impl Atlas {
    /// Uploads whichever of `references` the loader has already decoded, the
    /// flat-white fallback every background and border samples
    /// (`quads::WHITE`) first.
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        references: &[AssetRef],
        images: &Answered,
        quality: &QualityProfile,
    ) -> Self {
        let image_layout = texture::layout(device);
        // `ScaleType.Tile` is the whole reason for `Repeat`: a stretched image
        // never reaches a UV outside 0..1 anyway.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rbxview gui sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: quality.anisotropy.max(1),
            ..Default::default()
        });
        // `ResampleMode.Pixelated`: nearest sampling has no notion of "along
        // the surface" to anisotropically filter, so this is always clamped
        // to 1 regardless of the quality profile.
        let nearest_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rbxview gui sampler (pixelated)"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            anisotropy_clamp: 1,
            ..Default::default()
        });

        let white = Image {
            width: 1,
            height: 1,
            pixels: vec![255, 255, 255, 255],
        };
        let mut atlas = Atlas {
            image_layout,
            sampler,
            nearest_sampler,
            groups: Vec::new(),
            uploads: Vec::new(),
            revision: 0,
            glyphs: None,
            slot_of: HashMap::new(),
            tried: HashMap::new(),
            editables: HashMap::new(),
            upload_of: HashMap::new(),
        };
        // The white texel is only ever sampled by an untextured quad
        // (`quads::WHITE`), addressed by that fixed index directly rather
        // than through `slot_of`: one bind group is all it ever needs. Slot
        // `GLYPHS` is taken right after it so the image slots never move;
        // the first `sync_glyphs` replaces it with the real glyph atlas.
        let uploaded = texture::Uploaded::color(device, queue, &white);
        for _ in [WHITE_SLOT, GLYPHS] {
            atlas.groups.push(uploaded.bind(
                device,
                &atlas.image_layout,
                &atlas.sampler,
                quality.texture_max_size,
            ));
        }
        atlas.uploads.push(uploaded);
        atlas.extend(device, queue, references, images, quality);
        atlas
    }

    /// Uploads the glyph atlas into slot [`GLYPHS`] if it changed since the
    /// last call, after every quad build, before the draw that samples it.
    pub(super) fn sync_glyphs(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        glyphs: &mut GlyphAtlas,
    ) {
        let (side, generation) = (glyphs.side(), glyphs.generation());
        let Some(fresh) = glyphs.take_dirty() else {
            return;
        };
        if self.glyphs.as_ref().map(|(held, _)| *held) != Some((side, generation)) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("rbxview gui glyphs"),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: GLYPH_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            self.groups[GLYPHS] = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rbxview gui glyphs"),
                layout: &self.image_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.glyphs = Some(((side, generation), texture));
        }
        let Some((_, texture)) = &self.glyphs else {
            return;
        };
        for glyphs in fresh {
            let ((x, y), (width, height)) = (glyphs.origin, glyphs.size);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                glyphs.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(side * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Uploads whichever of `references` the loader has decoded and the atlas
    /// has not taken yet, keeping every slot already handed out: what a scene
    /// rebuild calls, so the same `ImageLabel` image is never uploaded twice.
    ///
    /// A reference `images` has no answer for is left untried, so the rebuild
    /// that follows its landing picks it up; one answered `None` is recorded
    /// as tried and never asked about again.
    pub(super) fn extend(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        references: &[AssetRef],
        images: &Answered,
        quality: &QualityProfile,
    ) {
        self.release_gone_editables(device, queue, quality);
        let mut downloads = Vec::with_capacity(references.len());
        for reference in references {
            match crate::textures::editable_of(reference) {
                Some(Editable::Image(pixels)) => {
                    self.sync_editable(device, queue, reference, &pixels, quality)
                }
                Some(Editable::Mesh(_)) => {}
                None => downloads.push(reference.clone()),
            }
        }
        for reference in untried(&self.tried, downloads) {
            let Some(answer) = images.get(&reference) else {
                continue;
            };
            self.tried.insert(reference.clone(), ());
            let Some(image) = answer else {
                continue;
            };
            let slot = self.push(device, queue, image, quality);
            self.upload_of
                .insert(reference.clone(), self.uploads.len() - 1);
            self.slot_of.insert(reference, slot);
        }
    }

    /// Uploads a script's `EditableImage` again whenever its pixels moved
    /// on, into the slot and upload it already holds, so a canvas painted
    /// every frame never grows the atlas.
    fn sync_editable(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        reference: &AssetRef,
        pixels: &Mutex<Pixels>,
        quality: &QualityProfile,
    ) {
        let held = self.editables.get(reference).copied();
        let (version, image) = {
            let pixels = lock(pixels);
            if held.map(|(version, _)| version) == Some(pixels.version) {
                return;
            }
            let image = Image {
                width: pixels.width,
                height: pixels.height,
                pixels: pixels.rgba.clone(),
            };
            (pixels.version, image)
        };
        let Some((_, upload)) = held else {
            let slot = self.push(device, queue, &image, quality);
            self.slot_of.insert(reference.clone(), slot);
            self.editables
                .insert(reference.clone(), (version, self.uploads.len() - 1));
            self.upload_of
                .insert(reference.clone(), self.uploads.len() - 1);
            return;
        };
        let uploaded = texture::Uploaded::color(device, queue, &image);
        let slot = self.slot_of[reference];
        let max = quality.texture_max_size;
        self.groups[slot.linear] = uploaded.bind(device, &self.image_layout, &self.sampler, max);
        self.groups[slot.nearest] =
            uploaded.bind(device, &self.image_layout, &self.nearest_sampler, max);
        self.uploads[upload] = uploaded;
        self.revision += 1;
        self.slot_of.insert(
            reference.clone(),
            Slot {
                size: [image.width as f32, image.height as f32],
                ..slot
            },
        );
        self.editables.insert(reference.clone(), (version, upload));
    }

    /// Lets go of the texture of every `EditableImage` whose object is gone,
    /// a stopped playtest's: each object is a slot of its own, so a session
    /// of playtests otherwise held one texture per image per run. The slot
    /// stays, on a blank texel, so no other image's slot moves.
    fn release_gone_editables(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        quality: &QualityProfile,
    ) {
        let gone: Vec<AssetRef> = (self.editables.keys())
            .filter(|reference| crate::textures::editable_of(reference).is_none())
            .cloned()
            .collect();
        let blank = Image {
            width: 1,
            height: 1,
            pixels: vec![0; 4],
        };
        let max = quality.texture_max_size;
        for reference in gone {
            let Some((_, upload)) = self.editables.remove(&reference) else {
                continue;
            };
            self.upload_of.remove(&reference);
            let uploaded = texture::Uploaded::color(device, queue, &blank);
            if let Some(slot) = self.slot_of.remove(&reference) {
                self.groups[slot.linear] =
                    uploaded.bind(device, &self.image_layout, &self.sampler, max);
                self.groups[slot.nearest] =
                    uploaded.bind(device, &self.image_layout, &self.nearest_sampler, max);
            }
            self.uploads[upload] = uploaded;
            self.revision += 1;
        }
    }

    /// Uploads `image` once and binds it twice, linear then nearest, the two
    /// bind groups end up at adjacent indices, but `Slot` is what every
    /// caller actually addresses them by, so that is not load-bearing.
    fn push(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        image: &Image,
        quality: &QualityProfile,
    ) -> Slot {
        let uploaded = texture::Uploaded::color(device, queue, image);
        let linear = self.groups.len();
        self.groups.push(uploaded.bind(
            device,
            &self.image_layout,
            &self.sampler,
            quality.texture_max_size,
        ));
        let nearest = self.groups.len();
        self.groups.push(uploaded.bind(
            device,
            &self.image_layout,
            &self.nearest_sampler,
            quality.texture_max_size,
        ));
        self.uploads.push(uploaded);
        self.revision += 1;
        Slot {
            linear,
            nearest,
            size: [image.width as f32, image.height as f32],
        }
    }

    /// Binds a texture the renderer produced rather than downloaded, a baked
    /// `ViewportFrame`: under `key`, replacing in place whatever the key
    /// held before so a re-bake never grows the group list. Both samplings
    /// share the one group: nothing produced here is ever `Pixelated`.
    pub(super) fn adopt(
        &mut self,
        device: &wgpu::Device,
        key: AssetRef,
        texture: &wgpu::Texture,
        sampler: &wgpu::Sampler,
    ) -> Slot {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rbxview gui adopted texture"),
            layout: &self.image_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        let size = [texture.width() as f32, texture.height() as f32];
        let slot = match self.slot_of.get(&key) {
            Some(held) => {
                self.groups[held.linear] = group;
                Slot { size, ..*held }
            }
            None => {
                let index = self.groups.len();
                self.groups.push(group);
                Slot {
                    linear: index,
                    nearest: index,
                    size,
                }
            }
        };
        self.slot_of.insert(key, slot);
        slot
    }

    /// Changes whenever an image comes or goes: every upload is a new
    /// one, and a released one leaves its slot.
    pub(super) fn generation(&self) -> (usize, usize) {
        (self.uploads.len(), self.slot_of.len())
    }

    /// Changes whenever any slot shows another picture: an image landing or
    /// released like [`Atlas::generation`], and an `EditableImage` painted
    /// over in the slot it already had.
    pub(super) fn revision(&self) -> u64 {
        self.revision
    }

    pub(super) fn groups(&self) -> &[wgpu::BindGroup] {
        &self.groups
    }

    pub(super) fn slot_of(&self) -> &HashMap<AssetRef, Slot> {
        &self.slot_of
    }

    pub(super) fn upload_of(&self) -> &HashMap<AssetRef, usize> {
        &self.upload_of
    }

    /// A particle's detail and warp images (`uploads` indices, the white
    /// texel where it has none) on the repeating sampler they scroll
    /// through, laid out as `layout`.
    pub(super) fn layer_group(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        (detail, warp): (Option<usize>, Option<usize>),
    ) -> wgpu::BindGroup {
        // Without anisotropy, like the 3D layers (`renderer::particles`).
        let layer_sampler = texture::sampler(device, wgpu::AddressMode::Repeat, 1);
        let view = |upload: Option<usize>| {
            // `uploads` starts with the white texel, see `Atlas::new`.
            self.uploads[upload.unwrap_or(0)].view(u32::MAX)
        };
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rbxview gui particle layers"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view(detail)),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view(warp)),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&layer_sampler),
                },
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::text::Typesetter;
    use super::*;
    use crate::quality::QualityLevel;
    use crate::scene::{GuiAlign, GuiText, GuiTextSpan};

    // The glyph slot has to be there before any image slot, and be replaced
    // in place, not appended, once real glyphs land, or every `ImageLabel`
    // would sample the wrong texture.
    #[test]
    fn the_glyph_slot_is_reserved_up_front_and_filled_in_place() {
        let Some((device, queue)) = crate::gpu::for_tests() else {
            return;
        };
        let quality = QualityLevel::Automatic.profile();
        let mut atlas = Atlas::new(&device, &queue, &[], &Answered::new(), &quality);
        assert_eq!(atlas.groups().len(), 2);
        assert!(atlas.glyphs.is_none());

        let mut fonts = Typesetter::new();
        atlas.sync_glyphs(&device, &queue, &mut fonts.atlas);
        assert!(
            atlas.glyphs.is_none(),
            "nothing rasterised, nothing uploaded"
        );

        let text = GuiText {
            spans: vec![GuiTextSpan::plain("Ag")],
            color: [1.0; 3],
            alpha: 1.0,
            size: 24.0,
            scaled: false,
            wrapped: false,
            x_align: GuiAlign::Start,
            y_align: GuiAlign::Start,
            face: crate::fonts::Face::default(),
            line_height: 1.0,
            stroke: None,
            truncate: false,
            max_graphemes: None,
            automatic: [false, false],
            size_bounds: None,
            clipped: false,
        };
        let buffer = fonts.shape(&text, 24.0, None, None);
        let keys: Vec<_> = buffer
            .layout_runs()
            .flat_map(|run| {
                run.glyphs
                    .iter()
                    .map(|glyph| glyph.physical((0.0, 0.0), 1.0).cache_key)
            })
            .collect();
        if keys.is_empty() {
            return;
        }
        for key in keys {
            fonts.glyph(key);
        }

        atlas.sync_glyphs(&device, &queue, &mut fonts.atlas);
        let side = fonts.atlas.side();
        assert_eq!(
            atlas.glyphs.as_ref().map(|((held, _), _)| *held),
            Some(side)
        );
        assert_eq!(atlas.groups().len(), 2, "replaced in place");
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .expect("the upload completes");
    }
}
