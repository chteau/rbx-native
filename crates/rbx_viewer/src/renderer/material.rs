//! The material texture packs on the GPU: one `texture_2d_array` per map kind,
//! one layer per material the scene uses.
//!
//! Bind group 1 of every surface pipeline (see `renderer::pipeline`), so a part
//! and a file mesh sample their material exactly the same way.

use std::borrow::Cow;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, Weak};

#[cfg(not(target_arch = "wasm32"))]
use crate::gpu::DeviceKey;

use rbx_materials::{MapKind, Set};

use super::texture::{self, Chain, Upload};
use crate::assets::Image;
use crate::quality::QualityProfile;
use crate::scene::{Catalog, Maps};

/// Every pack Roblox publishes is 1024²; anything else (a `MaterialVariant`'s
/// own maps) is resampled to it, since one array holds one size for all layers.
/// The arrays are always built at this size whatever the quality level asks for:
/// a level that lowers texture resolution only moves the *view* down the mip
/// chain (see [`Materials::set_quality`]), so switching level re-uploads nothing.
/// Full size of a layer; a GPU short on memory gets less, see
/// [`crate::gpu::material_resolution`].
const RESOLUTION: u32 = 1024;
const CHANNELS: usize = 4;

/// What a layer gets where its material has no such map: white leaves the
/// part's own colour alone, the flat normal points straight out, and a fully
/// rough dielectric is the least eventful surface there is.
fn neutral(kind: MapKind) -> [u8; CHANNELS] {
    match kind {
        MapKind::Color => [255, 255, 255, 255],
        MapKind::Normal => [128, 128, 255, 255],
        MapKind::Roughness => [230, 230, 230, 255],
        MapKind::Metalness => [0, 0, 0, 255],
    }
}

/// Only the colour map holds colour; the other three are data, and reading them
/// through an sRGB view would bend every value they carry.
fn format(kind: MapKind) -> wgpu::TextureFormat {
    match kind {
        MapKind::Color => wgpu::TextureFormat::Rgba8UnormSrgb,
        _ => wgpu::TextureFormat::Rgba8Unorm,
    }
}

pub(super) struct Materials {
    pub(super) bind_group: wgpu::BindGroup,
    /// One array per map kind, in [`MapKind::ALL`] order, kept alive so a change
    /// of quality level only has to re-view and re-bind them. Shared with
    /// every renderer on the same device built from the same maps, see
    /// [`SHARED`].
    arrays: Arc<[wgpu::Texture]>,
    /// What the arrays were uploaded from (see [`Catalog::resolved_maps`]), so
    /// a scene rebuild can tell whether the new scene's catalog would upload
    /// the very same texels, the common case for any edit that is not a new
    /// material, and keep them (see [`Materials::holds`]).
    maps: Vec<Maps>,
    /// Which set the place asks for: the same map is regraded by it.
    set: Set,
}

pub(super) fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let array = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    };

    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("rbxview materials"),
        entries: &[
            array(0),
            array(1),
            array(2),
            array(3),
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

impl Materials {
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        catalog: &Catalog,
        quality: &QualityProfile,
    ) -> Self {
        Materials::building(device, queue, layout, catalog, quality, None)
    }

    /// [`Materials::new`] for a catalog that differs from the one these
    /// arrays hold, the rebuild after a pack streams in. Every layer whose
    /// map the old arrays already hold is copied across on the GPU instead of
    /// resampled and mip-mapped again: the chain is a CPU box filter over a
    /// megapixel per map, which is most of a rebuild when only one pack of
    /// many is new, and all of one on a single-threaded browser.
    pub(super) fn rebuilt(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        catalog: &Catalog,
        quality: &QualityProfile,
    ) -> Self {
        Materials::building(device, queue, layout, catalog, quality, Some(self))
    }

    fn building(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        catalog: &Catalog,
        quality: &QualityProfile,
        old: Option<&Materials>,
    ) -> Self {
        let maps = catalog.resolved_maps();
        let set = catalog.set();
        let old = old.filter(|old| old.set == set);
        let side = crate::gpu::material_resolution();
        if old.is_none() {
            if let Some(arrays) = shared(device, &maps, set, side) {
                return Materials {
                    bind_group: bind(device, layout, &arrays, quality),
                    arrays,
                    maps,
                    set,
                };
            }
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("rbxview material array reuse"),
        });
        let arrays: Arc<[wgpu::Texture]> = MapKind::ALL
            .iter()
            .enumerate()
            .map(|(index, &kind)| {
                let old = old.map(|old| (&old.arrays[index], &old.maps[..]));
                array(device, queue, &mut encoder, catalog, &maps, kind, old)
            })
            .collect();
        queue.submit([encoder.finish()]);
        share(device, &maps, set, side, &arrays);

        Materials {
            bind_group: bind(device, layout, &arrays, quality),
            arrays,
            maps,
            set,
        }
    }

    /// Uploads the maps that landed into the arrays as they are, which is all
    /// there is to do when `catalog` has the layers they were built for.
    /// `false` where it hasn't, or where another renderer reads them too.
    pub(super) fn filled_in(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        catalog: &Catalog,
    ) -> bool {
        let maps = catalog.resolved_maps();
        let side = crate::gpu::material_resolution();
        let fits = self.set == catalog.set()
            && self.maps.len() == maps.len()
            && self.arrays.first().map(wgpu::Texture::width) == Some(side);
        if !fits {
            return false;
        }
        // Off the list first: nobody can start sharing them from here on.
        unshare(&self.arrays);
        let alone = Arc::strong_count(&self.arrays) == 1;
        if alone {
            for (&kind, texture) in MapKind::ALL.iter().zip(self.arrays.iter()) {
                let mut blank = None;
                for (layer, (now, was)) in maps.iter().zip(&self.maps).enumerate() {
                    if now[kind.index()] != was[kind.index()] {
                        upload(queue, texture, catalog, &maps, (layer, kind), &mut blank);
                    }
                }
            }
            self.maps = maps;
        }
        share(device, &self.maps, self.set, side, &self.arrays);
        alone
    }

    /// Whether the arrays already hold exactly what `catalog` would upload,
    /// every layer, every map, in the same order, so every instance buffer's
    /// layer index still points at the right texels. This is the whole of the
    /// arrays' identity, along with their size, which only changes when the
    /// GPU ran out of memory (see [`crate::gpu::material_resolution`]); the
    /// quality level only re-views them.
    pub(super) fn holds(&self, catalog: &Catalog) -> bool {
        self.maps == catalog.resolved_maps()
            && self.set == catalog.set()
            && self.arrays.first().map(wgpu::Texture::width)
                == Some(crate::gpu::material_resolution())
    }

    pub(super) fn layers(&self) -> usize {
        self.maps.len()
    }

    /// Re-views the packs at the new texture cap and rebuilds the sampler at the
    /// new anisotropy. No layer is resampled and nothing is uploaded: the cap is
    /// the mip level the array is read from.
    pub(super) fn set_quality(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        quality: &QualityProfile,
    ) {
        self.bind_group = bind(device, layout, &self.arrays, quality);
    }
}

/// The material arrays each device holds, by what they were built from: a
/// second renderer on the same device (Server & Clients' tabs share one,
/// `Headless::from_dom_shared`) binds the first one's textures instead of
/// uploading every pack again. Weak, so the arrays go with the last
/// renderer using them. Not in the browser, which has one renderer.
#[cfg(not(target_arch = "wasm32"))]
static SHARED: Mutex<Vec<Shared>> = Mutex::new(Vec::new());

#[cfg(not(target_arch = "wasm32"))]
struct Shared {
    device: DeviceKey,
    maps: Vec<Maps>,
    set: Set,
    side: u32,
    arrays: Weak<[wgpu::Texture]>,
}

#[cfg(not(target_arch = "wasm32"))]
fn shared(
    device: &wgpu::Device,
    maps: &[Maps],
    set: Set,
    side: u32,
) -> Option<Arc<[wgpu::Texture]>> {
    let device = DeviceKey::of(device)?;
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    shared.retain(|s| s.arrays.strong_count() > 0);
    shared
        .iter()
        .find(|s| s.device == device && s.side == side && s.set == set && s.maps == maps)?
        .arrays
        .upgrade()
}

#[cfg(not(target_arch = "wasm32"))]
fn share(device: &wgpu::Device, maps: &[Maps], set: Set, side: u32, arrays: &Arc<[wgpu::Texture]>) {
    let Some(device) = DeviceKey::of(device) else {
        return;
    };
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    shared.retain(|s| s.arrays.strong_count() > 0);
    shared.push(Shared {
        device,
        maps: maps.to_vec(),
        set,
        side,
        arrays: Arc::downgrade(arrays),
    });
}

/// Takes `arrays` off the list [`shared`] looks through.
#[cfg(not(target_arch = "wasm32"))]
fn unshare(arrays: &Arc<[wgpu::Texture]>) {
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    shared.retain(|s| !std::ptr::addr_eq(s.arrays.as_ptr(), Arc::as_ptr(arrays)));
}

#[cfg(target_arch = "wasm32")]
fn unshare(_: &Arc<[wgpu::Texture]>) {}

#[cfg(target_arch = "wasm32")]
fn shared(_: &wgpu::Device, _: &[Maps], _: Set, _: u32) -> Option<Arc<[wgpu::Texture]>> {
    None
}

#[cfg(target_arch = "wasm32")]
fn share(_: &wgpu::Device, _: &[Maps], _: Set, _: u32, _: &Arc<[wgpu::Texture]>) {}

/// Views every array from the level the cap allows and binds the lot behind one
/// sampler.
fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    arrays: &[wgpu::Texture],
    quality: &QualityProfile,
) -> wgpu::BindGroup {
    // Repeat, not clamp: a material is a tiling pattern, and the whole point
    // of studs-per-tile is that the UVs run well past 1.
    let sampler = texture::sampler(device, wgpu::AddressMode::Repeat, quality.anisotropy);
    let side = arrays.first().map_or(RESOLUTION, wgpu::Texture::width);
    let levels = mip_levels(side);
    let base = texture::skipped(side, levels, quality.texture_max_size);
    let views: Vec<wgpu::TextureView> = arrays
        .iter()
        .map(|array| {
            array.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_mip_level: base,
                mip_level_count: Some(levels - base),
                ..Default::default()
            })
        })
        .collect();

    let entries: Vec<wgpu::BindGroupEntry<'_>> = views
        .iter()
        .enumerate()
        .map(|(binding, view)| wgpu::BindGroupEntry {
            binding: binding as u32,
            resource: wgpu::BindingResource::TextureView(view),
        })
        .chain(std::iter::once(wgpu::BindGroupEntry {
            binding: MapKind::ALL.len() as u32,
            resource: wgpu::BindingResource::Sampler(&sampler),
        }))
        .collect();

    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rbxview materials"),
        layout,
        entries: &entries,
    })
}

/// Uploads one map kind for every layer, with its whole mip chain, or, for
/// a map `old` (an earlier array of the same kind, and the maps it was built
/// from) already holds, copies that layer's chain across in `encoder`.
fn array(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    catalog: &Catalog,
    maps: &[Maps],
    kind: MapKind,
    old: Option<(&wgpu::Texture, &[Maps])>,
) -> wgpu::Texture {
    let layers = u32::try_from(catalog.layers()).unwrap_or(1).max(1);
    let resolution = crate::gpu::material_resolution();
    let levels = mip_levels(resolution);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rbxview material array"),
        size: extent(crate::gpu::array_layers(device, layers), resolution),
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: format(kind),
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });

    // `None` matches `None`: a layer with no such map is the neutral chain
    // in either array.
    let held = |layer: usize| -> Option<(&wgpu::Texture, u32)> {
        let (texture, old_maps) = old.filter(|(old, _)| old.width() == resolution)?;
        let map = &maps.get(layer)?[kind.index()];
        let found = old_maps
            .iter()
            .position(|maps| maps[kind.index()] == *map)?;
        Some((texture, u32::try_from(found).ok()?))
    };

    // Built once and shared by every layer that lacks this map, which is most
    // of them for metalness.
    let mut blank: Option<(Image, Chain)> = None;
    for layer in 0..layers {
        if let Some((source, from)) = held(layer as usize) {
            for level in 0..levels {
                let side = resolution >> level;
                encoder.copy_texture_to_texture(
                    layer_copy(source, from, level),
                    layer_copy(&texture, layer, level),
                    extent(1, side),
                );
            }
            continue;
        }
        let at = (layer as usize, kind);
        upload(queue, &texture, catalog, maps, at, &mut blank);
    }

    texture
}

/// Uploads one layer's map of one kind with its whole mip chain, or the
/// neutral one where it has none, which is made in `blank` the first time.
fn upload(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    catalog: &Catalog,
    maps: &[Maps],
    (layer, kind): (usize, MapKind),
    blank: &mut Option<(Image, Chain)>,
) {
    let resolution = texture.width();
    let to = u32::try_from(layer).unwrap_or(0);
    let Some(image) = catalog.image(layer, kind) else {
        let (image, chain) = blank.get_or_insert_with(|| {
            let blank = solid(neutral(kind), resolution);
            let chain = Chain::of(None, &blank);
            (blank, chain)
        });
        write(queue, texture, to, &chain.levels(image));
        return;
    };
    let map = maps.get(layer).and_then(|maps| maps[kind.index()].as_ref());
    let image = &*match map {
        Some(reference) => crate::look::again(reference, image),
        None => Cow::Borrowed(image),
    };
    let grade = match (kind, map) {
        (MapKind::Color, Some(reference)) => crate::look::grade(reference, catalog.set()),
        _ => None,
    };
    let plan = Upload::Layer {
        side: resolution,
        grade,
    };
    let made = texture::take(image, plan).unwrap_or_else(|| chain(image, resolution, grade));
    write(queue, texture, to, &made.levels(image));
}

fn layer_copy(texture: &wgpu::Texture, layer: u32, level: u32) -> wgpu::TexelCopyTextureInfo<'_> {
    wgpu::TexelCopyTextureInfo {
        texture,
        mip_level: level,
        origin: wgpu::Origin3d {
            x: 0,
            y: 0,
            z: layer,
        },
        aspect: wgpu::TextureAspect::All,
    }
}

/// A map's levels as its layer holds them: `side` texels square, regraded.
pub(super) fn chain(image: &Image, side: u32, grade: Option<rbx_materials::Grade>) -> Chain {
    let mut base = fit(image, side);
    if let Some(grade) = grade {
        regrade(base.get_or_insert_with(|| image.clone()), grade);
    }
    Chain::of(base, image)
}

fn write(queue: &wgpu::Queue, texture: &wgpu::Texture, layer: u32, chain: &[&Image]) {
    for (level, mip) in chain.iter().enumerate() {
        queue.write_texture(
            layer_copy(texture, layer, u32::try_from(level).unwrap_or(0)),
            &mip.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(mip.width * CHANNELS as u32),
                rows_per_image: Some(mip.height),
            },
            wgpu::Extent3d {
                width: mip.width,
                height: mip.height,
                depth_or_array_layers: 1,
            },
        );
    }
}

fn extent(layers: u32, resolution: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: resolution,
        height: resolution,
        depth_or_array_layers: layers,
    }
}

fn mip_levels(resolution: u32) -> u32 {
    resolution.ilog2() + 1
}

fn solid(color: [u8; CHANNELS], resolution: u32) -> Image {
    Image {
        width: resolution,
        height: resolution,
        pixels: color
            .iter()
            .copied()
            .cycle()
            .take((resolution * resolution) as usize * CHANNELS)
            .collect(),
    }
}

/// Applies a pack's [`rbx_materials::Grade`] to its colour map, in linear
/// light, against the map's own mean colour.
fn regrade(image: &mut Image, grade: rbx_materials::Grade) {
    let decode: Vec<f32> = (0..=255u8)
        .map(|v| crate::scene::srgb_to_linear(f32::from(v) / 255.0))
        .collect();
    let texels = (image.pixels.len() / CHANNELS).max(1) as f32;
    let mut mean = [0.0f32; 3];
    for texel in image.pixels.as_chunks::<CHANNELS>().0 {
        for (channel, sum) in mean.iter_mut().enumerate() {
            *sum += decode[usize::from(texel[channel])];
        }
    }
    let mean = mean.map(|sum| sum / texels);
    for texel in image.pixels.as_chunks_mut::<CHANNELS>().0 {
        for (channel, &mean) in mean.iter().enumerate() {
            let linear = grade.apply(channel, decode[usize::from(texel[channel])], mean);
            texel[channel] = (linear_to_srgb(linear) * 255.0).round() as u8;
        }
    }
}

fn linear_to_srgb(linear: f32) -> f32 {
    if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// Nearest-neighbour resampling to the array's own size, `None` for an
/// image that has it.
///
/// Only a hand-authored `MaterialVariant` map, or a quality level that caps the
/// array below the packs' own 1024, ever needs it: a tiling pattern rescaled by
/// a factor near 1 loses nothing a box filter would have saved.
fn fit(image: &Image, resolution: u32) -> Option<Image> {
    if image.width == resolution && image.height == resolution {
        return None;
    }

    let mut pixels = Vec::with_capacity((resolution * resolution) as usize * CHANNELS);
    for y in 0..resolution {
        let source_y = (y * image.height / resolution).min(image.height.saturating_sub(1));
        for x in 0..resolution {
            let source_x = (x * image.width / resolution).min(image.width.saturating_sub(1));
            let start = (source_y as usize * image.width as usize + source_x as usize) * CHANNELS;
            match image.pixels.get(start..start + CHANNELS) {
                Some(texel) => pixels.extend_from_slice(texel),
                None => pixels.extend_from_slice(&[0; CHANNELS]),
            }
        }
    }

    Some(Image {
        width: resolution,
        height: resolution,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use rbx_assets::AssetRef;
    use rbx_dom::{Variant, WeakDom};
    use rbx_reflection::ReflectionDatabase;

    use super::*;

    use crate::quality::QualityLevel;

    /// A catalog holding `materials`, every map of which decoded to one
    /// four-by-four pattern per reference, distinct enough that a layer
    /// copied from the wrong place would not read the same.
    fn catalog(materials: &[&str]) -> Catalog {
        let database = ReflectionDatabase::embedded();
        let mut catalog = Catalog::new(&WeakDom::new(), &database);
        let items = database.enum_items("Material").unwrap();
        for name in materials {
            let value = items.iter().find(|(item, _)| item == name).unwrap().1;
            let properties: rbx_dom::Properties =
                [("Material".into(), Variant::Enum(value))].into();
            catalog.slot_for(&properties, &database);
        }
        let images: HashMap<_, _> = catalog
            .asset_refs()
            .into_iter()
            .map(|reference| {
                // Off the reference, not its position: the same asset has to
                // decode the same in both catalogs.
                let seed = match &reference {
                    AssetRef::Id(id) => (id % 251) as u8,
                    _ => 0,
                };
                let pixels = (0..16u8)
                    .flat_map(|texel| [texel * 16, seed, texel ^ seed, 255])
                    .collect();
                let image = Image {
                    width: 4,
                    height: 4,
                    pixels,
                };
                (reference, Arc::new(image))
            })
            .collect();
        catalog.resolve(images);
        catalog
    }

    /// Every texel of `level` of every layer of `texture`.
    fn read(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        level: u32,
    ) -> Vec<u8> {
        let side = texture.width() >> level;
        let row = side * CHANNELS as u32;
        let layers = texture.depth_or_array_layers();
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * side * layers),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            layer_copy(texture, 0, level),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(side),
                },
            },
            extent(layers, side),
        );
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .unwrap();
        let bytes = buffer.slice(..).get_mapped_range().unwrap().to_vec();
        bytes
    }

    // The swap-in after a pack streams in copies every layer the old arrays
    // already hold rather than filtering its chain again; what it ends up
    // holding has to be exactly what a build from scratch would upload,
    // layers moved to other indices included.
    #[test]
    fn a_rebuild_holds_what_a_fresh_build_would() {
        let Some((device, queue)) = crate::gpu::for_tests() else {
            return;
        };
        let layout = layout(&device);
        let quality = QualityLevel::default().profile();
        let before = catalog(&["Plastic", "Wood"]);
        let after = catalog(&["Brick", "Plastic", "Wood", "Grass"]);
        assert!(before.resolved_maps() != after.resolved_maps());

        let old = Materials::new(&device, &queue, &layout, &before, &quality);
        let rebuilt = old.rebuilt(&device, &queue, &layout, &after, &quality);
        let fresh = Materials::new(&device, &queue, &layout, &after, &quality);

        for (kind, (rebuilt, fresh)) in rebuilt.arrays.iter().zip(fresh.arrays.iter()).enumerate() {
            for level in [0, 2] {
                assert!(
                    read(&device, &queue, rebuilt, level) == read(&device, &queue, fresh, level),
                    "map kind {kind}, mip {level}"
                );
            }
        }
    }

    #[test]
    fn maps_that_land_are_filled_into_the_arrays_as_a_fresh_build_would() {
        let Some((device, queue)) = crate::gpu::for_tests() else {
            return;
        };
        let layout = layout(&device);
        let quality = QualityLevel::default().profile();
        let names = ["Plastic", "Pebble", "Granite"];
        let whole = catalog(&names);
        // Its layers are there, and only one map in three came.
        let mut half = catalog(&names);
        let kept: Vec<AssetRef> = half.asset_refs().into_iter().step_by(3).collect();
        let mut some = HashMap::new();
        for (layer, maps) in half.resolved_maps().into_iter().enumerate() {
            for kind in MapKind::ALL {
                let map = maps[kind.index()].clone();
                let Some(map) = map.filter(|map| kept.contains(map)) else {
                    continue;
                };
                let image = half.shared_image(layer, kind).expect("came");
                some.insert(map, image.clone());
            }
        }
        half.resolve(some);

        let fresh = Materials::new(&device, &queue, &layout, &whole, &quality);
        let mut filled = Materials::new(&device, &queue, &layout, &half, &quality);
        assert!(!Arc::ptr_eq(&fresh.arrays, &filled.arrays));
        let twin = Materials::new(&device, &queue, &layout, &half, &quality);
        assert!(
            !filled.filled_in(&device, &queue, &whole),
            "another renderer draws with them"
        );
        drop(twin);
        let arrays = filled.arrays.clone();
        assert!(!filled.filled_in(&device, &queue, &whole));
        drop(arrays);
        assert!(filled.filled_in(&device, &queue, &whole));
        assert!(filled.holds(&whole));
        assert!(!filled.filled_in(&device, &queue, &catalog(&["Plastic"])));
        for (kind, (filled, fresh)) in filled.arrays.iter().zip(fresh.arrays.iter()).enumerate() {
            for level in [0, 2] {
                assert!(
                    read(&device, &queue, filled, level) == read(&device, &queue, fresh, level),
                    "map kind {kind}, mip {level}"
                );
            }
        }
    }

    // Server & Clients' tabs share a device: a second renderer built from
    // the same maps binds the first one's arrays instead of its own copy.
    #[test]
    fn a_second_build_on_the_device_shares_the_arrays() {
        let Some((device, queue)) = crate::gpu::for_tests() else {
            return;
        };
        let layout = layout(&device);
        let quality = QualityLevel::default().profile();
        let maps = catalog(&["Slate", "Marble"]);
        let first = Materials::new(&device, &queue, &layout, &maps, &quality);
        let second = Materials::new(&device, &queue, &layout, &maps, &quality);
        assert!(Arc::ptr_eq(&first.arrays, &second.arrays));
        let other = Materials::new(&device, &queue, &layout, &catalog(&["Slate"]), &quality);
        assert!(!Arc::ptr_eq(&first.arrays, &other.arrays));
        let weak = Arc::downgrade(&first.arrays);
        drop((first, second));
        assert!(
            weak.upgrade().is_none(),
            "the last renderer takes them along"
        );
    }

    // Every noop device has its own instance and the first real device's id:
    // binding its arrays on another device failed ("non-existent
    // TextureViewId") whenever an undrawn test ran alongside.
    #[test]
    fn a_noop_device_shares_no_arrays() {
        let quality = QualityLevel::default().profile();
        let maps = catalog(&["Slate", "Marble"]);
        let build = |(device, queue): (wgpu::Device, wgpu::Queue)| {
            Materials::new(&device, &queue, &layout(&device), &maps, &quality)
        };
        let noop = || wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
        let undrawn = build(noop());
        assert!(!Arc::ptr_eq(&undrawn.arrays, &build(noop()).arrays));
        if let Some(device) = crate::gpu::for_tests() {
            assert!(!Arc::ptr_eq(&undrawn.arrays, &build(device).arrays));
        }
    }

    #[test]
    fn the_array_carries_a_full_mip_chain() {
        assert_eq!(mip_levels(RESOLUTION), 11);
        assert_eq!(texture::mip_chain(&solid([1; 4], RESOLUTION)).len(), 11);
    }

    // The arrays are always 1024²; a capped level reads them from a lower mip
    // instead, which is what makes changing level free of any upload.
    #[test]
    fn a_capped_level_only_moves_the_view_down_the_chain() {
        let base = |level: u8| {
            texture::skipped(
                RESOLUTION,
                mip_levels(RESOLUTION),
                QualityLevel::Level(level).profile().texture_max_size,
            )
        };

        assert_eq!(base(1), 2);
        assert_eq!(base(3), 1);
        assert_eq!(base(QualityLevel::MAX), 0);
    }

    #[test]
    fn an_image_of_another_size_is_resampled_to_the_array() {
        let small = Image {
            width: 2,
            height: 2,
            pixels: vec![
                1, 1, 1, 255, //
                2, 2, 2, 255, //
                3, 3, 3, 255, //
                4, 4, 4, 255,
            ],
        };
        let fitted = fit(&small, RESOLUTION).unwrap();

        assert_eq!(fitted.width, RESOLUTION);
        assert_eq!(fitted.height, RESOLUTION);
        // Each source texel covers a quarter of the result.
        assert_eq!(fitted.pixels[0], 1);
        assert_eq!(fitted.pixels[(RESOLUTION as usize - 1) * CHANNELS], 2);
        assert_eq!(
            fitted.pixels[(RESOLUTION as usize * RESOLUTION as usize - 1) * CHANNELS],
            4
        );
    }

    #[test]
    fn an_image_already_the_right_size_is_left_alone() {
        let exact = solid([7, 8, 9, 255], RESOLUTION);
        assert_eq!(fit(&exact, RESOLUTION), None);
    }

    #[test]
    fn a_neutral_layer_changes_nothing_it_multiplies() {
        assert_eq!(neutral(MapKind::Color), [255, 255, 255, 255]);
        assert_eq!(neutral(MapKind::Metalness)[0], 0);
        // Flat normal: (0, 0, 1) once decoded from the 0-1 range.
        assert_eq!(neutral(MapKind::Normal), [128, 128, 255, 255]);
    }
}
