//! Smooth terrain on the GPU: each chunk's surfaces (see
//! `rbx_terrain::mesh`) as vertex/index buffers.
//!
//! The solid surface draws through its own pipeline (see [`pipeline`]):
//! every vertex names the materials it blends and their weights, and the
//! shader looks each one's tint and texture layer up in a 23-entry table, so
//! a colour edit rewrites the table and no chunk. The vertices are in world
//! studs, which makes the material packs' projection continuous from one
//! chunk to the next. Water draws through the untextured file-mesh pipeline,
//! with one instance carrying the place's water look, in the translucent
//! pass. Grass grows on top of the solid surface, see [`grass`].

mod grass;
mod meshing;
mod pipeline;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap};

use glam::Vec3;
use rbx_terrain::mesh::{meshable_chunks, ChunkMesh};
use rbx_terrain::{ChunkKey, Material, Palette, VoxelGrid, CHUNK, VOXEL_STUDS};

use super::instance::InstanceRaw;
use super::mesh::Vertex;
use super::pipeline::{Bindings, Target};
use super::shadow::casters::MeshGeometry;
use crate::gpu::BufferInit;
use crate::quality::QualityProfile;
use crate::scene::terrain::Terrain;
use crate::scene::{Catalog, Slot};
use meshing::{Made, Meshing};
use pipeline::{MaterialRaw, TerrainVertex, MATERIALS};

const IDENTITY: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

struct Geometry {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

struct ChunkGpu {
    solid: Option<Geometry>,
    water: Option<Geometry>,
    /// The solid surface's positions, with its indices: the shadow pass's.
    caster: Option<MeshGeometry>,
    center: Vec3,
}

pub(super) struct TerrainGpu {
    chunks: HashMap<ChunkKey, ChunkGpu>,
    /// The voxels `chunks` shows, once `meshing` is done: what a rebuilt
    /// place is compared with, to keep the meshes that would come out the
    /// same. Shares its chunks with the scene's grid.
    grid: VoxelGrid,
    meshing: Meshing,
    pipeline: wgpu::RenderPipeline,
    table_layout: wgpu::BindGroupLayout,
    pub(super) grass: grass::Grass,
    /// Every material's tint and slot, one `MaterialRaw` per slot.
    table: wgpu::Buffer,
    table_group: wgpu::BindGroup,
    water_instance: wgpu::Buffer,
    /// The identity, as the shadow pass's per-instance record.
    caster_instance: wgpu::Buffer,
    has_water: bool,
    /// What the slots were made of in what is shown, which shapes it.
    palette: Palette,
    /// The slots grass grew on in what is shown ([`Terrain::grassy`]).
    grassy: u64,
}

fn chunk_center(key: ChunkKey) -> Vec3 {
    let origin = Vec3::from(key.origin().map(|v| v as f32 * VOXEL_STUDS));
    origin + Vec3::splat(CHUNK as f32 * VOXEL_STUDS * 0.5)
}

/// Half a chunk's diagonal: the sphere a chunk is culled against.
fn chunk_radius() -> f32 {
    (CHUNK as f32 * VOXEL_STUDS) * 0.5 * 3f32.sqrt()
}

impl TerrainGpu {
    /// Builds the pipeline, once per renderer: [`TerrainGpu::replace`] swaps
    /// the place under it.
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        (target, frame_layout, material_layout): (
            Target,
            &wgpu::BindGroupLayout,
            &wgpu::BindGroupLayout,
        ),
        (terrain, catalog, quality): (Option<&Terrain>, &Catalog, &QualityProfile),
    ) -> Self {
        let table_layout = pipeline::table_layout(device);
        let table = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rbxview terrain materials"),
            size: (std::mem::size_of::<MaterialRaw>() * MATERIALS) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let grass = grass::Grass::new(device, target, frame_layout);
        let mut gpu = TerrainGpu {
            chunks: HashMap::new(),
            grid: VoxelGrid::new(),
            meshing: Meshing::default(),
            pipeline: pipeline::build(
                device,
                target,
                (frame_layout, material_layout, &table_layout),
            ),
            table_group: device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rbxview terrain materials"),
                layout: &table_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: table.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: grass.look(),
                    },
                ],
            }),
            grass,
            table,
            water_instance: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rbxview terrain water"),
                size: std::mem::size_of::<InstanceRaw>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            caster_instance: buffer(
                device,
                "rbxview terrain caster",
                &IDENTITY,
                wgpu::BufferUsages::VERTEX,
            ),
            palette: Palette::default(),
            grassy: 0,
            has_water: false,
            table_layout,
        };
        gpu.grass.set_quality(quality);
        if let Some(terrain) = terrain {
            // A place opens with its ground there.
            let keys = meshable_chunks(&terrain.grid);
            gpu.grid = terrain.grid.clone();
            gpu.palette = terrain.palette.clone();
            gpu.grassy = terrain.grassy();
            gpu.land(meshing::now(
                device,
                (&terrain.grid, &gpu.palette, gpu.grassy),
                &keys,
            ));
            gpu.write_instances(queue, terrain, catalog);
        }
        gpu
    }

    /// Shows `terrain` in place of the last one, keeping every chunk that is
    /// the same in both.
    pub(super) fn replace(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        terrain: Option<&Terrain>,
        catalog: &Catalog,
    ) {
        match terrain {
            Some(terrain) => {
                let same = self.grassy == terrain.grassy()
                    && !self.palette.differs_in_base(&terrain.palette);
                let keys = match same {
                    true => self.grid.changed_meshes(&terrain.grid),
                    // Grass grows or goes anywhere, and so does rock.
                    false => (meshable_chunks(&self.grid).into_iter())
                        .chain(meshable_chunks(&terrain.grid))
                        .collect(),
                };
                self.remesh(device, terrain, &keys);
                self.write_instances(queue, terrain, catalog);
            }
            None => {
                self.chunks.clear();
                self.grass.clear();
                self.meshing.cancel();
                self.grid = VoxelGrid::new();
                self.has_water = false;
            }
        }
    }

    /// Rebuilds the pipelines for a new sample count.
    pub(super) fn set_target(
        &mut self,
        device: &wgpu::Device,
        target: Target,
        (frame_layout, material_layout): (&wgpu::BindGroupLayout, &wgpu::BindGroupLayout),
    ) {
        self.pipeline = pipeline::build(
            device,
            target,
            (frame_layout, material_layout, &self.table_layout),
        );
        self.grass.set_target(device, target, frame_layout);
    }

    /// The ground's and the grass's, for [`TerrainGpu::use_pipelines`].
    pub(super) fn pipelines(&self) -> [wgpu::RenderPipeline; 2] {
        [&self.pipeline, &self.grass.pipeline].map(Clone::clone)
    }

    pub(super) fn use_pipelines(&mut self, pipelines: [wgpu::RenderPipeline; 2]) {
        [self.pipeline, self.grass.pipeline] = pipelines;
    }

    pub(super) fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    pub(super) fn has_water(&self) -> bool {
        self.has_water
    }

    /// Re-meshes `keys`: now when they are few, else in the background, to
    /// land in [`TerrainGpu::collect`].
    pub(super) fn remesh(
        &mut self,
        device: &wgpu::Device,
        terrain: &Terrain,
        keys: &BTreeSet<ChunkKey>,
    ) {
        if keys.is_empty() {
            return;
        }
        self.grid = terrain.grid.clone();
        self.palette = terrain.palette.clone();
        self.grassy = terrain.grassy();
        if Meshing::is_small(keys) {
            self.meshing.settle(keys);
            self.land(meshing::now(
                device,
                (&self.grid, &self.palette, self.grassy),
                keys,
            ));
        } else {
            self.meshing.start(
                device,
                (&self.grid, &self.palette, self.grassy),
                keys,
                self.grass.eye(),
            );
        }
    }

    /// Whether chunks are still being made in the background.
    pub(super) fn is_meshing(&self) -> bool {
        self.meshing.is_pending()
    }

    /// Puts what the background finished on screen, and says whether there
    /// was any. Called before every frame.
    pub(super) fn collect(&mut self) -> bool {
        let landed = self.meshing.landed();
        let any = !landed.is_empty();
        self.land(landed);
        any
    }

    /// Waits for every chunk still being made.
    pub(super) fn finish(&mut self, device: &wgpu::Device) {
        if self.is_meshing() {
            let made = self
                .meshing
                .finish(device, (&self.grid, &self.palette, self.grassy));
            self.land(made);
        }
    }

    /// Swaps in chunks just made, dropping the ones left empty.
    fn land(&mut self, made: Vec<(ChunkKey, Made)>) {
        if made.is_empty() {
            return;
        }
        for (key, Made { chunk, patches }) in made {
            self.grass.set_patches(key, patches);
            match chunk {
                Some(chunk) => self.chunks.insert(key, chunk),
                None => self.chunks.remove(&key),
            };
        }
        self.has_water = self.chunks.values().any(|chunk| chunk.water.is_some());
    }

    /// Rewrites every material's tint and slot, the water's look and the
    /// grass's. Cheap: a few dozen small records.
    pub(super) fn write_instances(
        &mut self,
        queue: &wgpu::Queue,
        terrain: &Terrain,
        catalog: &Catalog,
    ) {
        let grassy = terrain.grassy();
        let table: [MaterialRaw; MATERIALS] = std::array::from_fn(|slot| {
            let material = Material::from_slot(slot as u8).unwrap_or_default();
            let faces = terrain.slots(catalog, material);
            let grassy = grassy >> slot & 1 != 0;
            MaterialRaw::new(terrain.tint_for(material, faces[0]), faces, grassy)
        });
        queue.write_buffer(&self.table, 0, bytemuck::cast_slice(&table));
        self.grass.set_look(terrain, catalog);
        queue.write_buffer(
            &self.water_instance,
            0,
            bytemuck::bytes_of(&water_instance(terrain)),
        );
    }

    /// The solid surfaces, through the terrain pipeline, which this binds
    /// along with every group it reads.
    pub(super) fn draw_opaque(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bindings: Bindings<'_>,
        visible: impl Fn(Vec3, f32) -> bool,
    ) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bindings.frame, &[]);
        pass.set_bind_group(1, bindings.materials, &[]);
        pass.set_bind_group(2, &self.table_group, &[]);
        let radius = chunk_radius();
        for chunk in self.chunks.values().filter(|c| visible(c.center, radius)) {
            if let Some(geometry) = &chunk.solid {
                draw(pass, geometry);
            }
        }
    }

    /// The water surfaces `visible` lets through, furthest chunk first so
    /// overlapping water blends in order. Expects the blended untextured
    /// pipeline bound.
    pub(super) fn draw_water(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        eye: Vec3,
        visible: impl Fn(Vec3, f32) -> bool,
    ) {
        pass.set_vertex_buffer(1, self.water_instance.slice(..));
        let radius = chunk_radius();
        let mut wet: Vec<&ChunkGpu> = self
            .chunks
            .values()
            .filter(|c| c.water.is_some() && visible(c.center, radius))
            .collect();
        wet.sort_by(|a, b| {
            (b.center - eye)
                .length_squared()
                .total_cmp(&(a.center - eye).length_squared())
        });
        for chunk in wet {
            if let Some(geometry) = &chunk.water {
                draw(pass, geometry);
            }
        }
    }

    /// The solid surfaces `visible` lets through, for a depth-only shadow
    /// pass whose mesh pipeline is already bound.
    pub(super) fn draw_casters(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        visible: impl Fn(Vec3, f32) -> bool,
    ) {
        pass.set_vertex_buffer(1, self.caster_instance.slice(..));
        let radius = chunk_radius();
        for caster in self
            .chunks
            .values()
            .filter(|c| visible(c.center, radius))
            .filter_map(|c| c.caster.as_ref())
        {
            pass.set_vertex_buffer(0, caster.vertices.slice(..));
            pass.set_index_buffer(caster.indices.slice(..), wgpu::IndexFormat::Uint32);
            super::submitted::count(caster.index_count, 0..1);
            pass.draw_indexed(0..caster.index_count, 0, 0..1);
        }
    }
}

fn draw(pass: &mut wgpu::RenderPass<'_>, geometry: &Geometry) {
    pass.set_vertex_buffer(0, geometry.vertices.slice(..));
    pass.set_index_buffer(geometry.indices.slice(..), wgpu::IndexFormat::Uint32);
    super::submitted::count(geometry.index_count, 0..1);
    pass.draw_indexed(0..geometry.index_count, 0, 0..1);
}

fn water_instance(terrain: &Terrain) -> InstanceRaw {
    let water = terrain.water;
    InstanceRaw::new(
        IDENTITY,
        water.color,
        1.0 - water.transparency,
        water.reflectance,
        water_slot(terrain.water_slot(), water.wave_size, water.wave_speed),
    )
}

/// Water has no pack to tile, so its studs-per-tile field carries the waves
/// instead: whole ripple cycles per shimmer period in the integer part
/// (from `WaterWaveSpeed`, so the loop stays seamless) and the wave height
/// (`WaterWaveSize`, 0 to 1) in the fraction. `material.wgsl`'s water branch
/// unpacks it.
fn water_slot(slot: Slot, size: f32, speed: f32) -> Slot {
    let cycles = (speed * 0.6).round().clamp(0.0, 60.0);
    Slot {
        studs_per_tile: cycles + size.clamp(0.0, 1.0) * 0.999,
        ..slot
    }
}

fn buffer<T: bytemuck::Pod>(
    device: &wgpu::Device,
    label: &str,
    contents: &[T],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(contents),
        usage,
    })
}

fn geometry<T: bytemuck::Pod>(device: &wgpu::Device, vertices: &[T], indices: &[u32]) -> Geometry {
    Geometry {
        vertices: buffer(
            device,
            "rbxview terrain vertices",
            vertices,
            wgpu::BufferUsages::VERTEX,
        ),
        indices: buffer(
            device,
            "rbxview terrain indices",
            indices,
            wgpu::BufferUsages::INDEX,
        ),
        index_count: indices.len() as u32,
    }
}

fn upload(device: &wgpu::Device, key: ChunkKey, mesh: &ChunkMesh) -> ChunkGpu {
    let surface = &mesh.solid;
    let solid = (!surface.is_empty()).then(|| {
        let vertices: Vec<TerrainVertex> = surface
            .positions
            .iter()
            .zip(&surface.normals)
            .zip(&mesh.blends)
            .map(|((p, n), blend)| TerrainVertex::new(*p, *n, blend))
            .collect();
        geometry(device, &vertices, &surface.indices)
    });
    // The same triangles, positions only; the index buffer is shared.
    let caster = solid.as_ref().map(|solid| MeshGeometry {
        vertices: buffer(
            device,
            "rbxview terrain caster vertices",
            &surface.positions,
            wgpu::BufferUsages::VERTEX,
        ),
        indices: solid.indices.clone(),
        index_count: solid.index_count,
    });
    let water = (!mesh.water.is_empty()).then(|| {
        let vertices: Vec<Vertex> = mesh
            .water
            .positions
            .iter()
            .zip(&mesh.water.normals)
            .map(|(p, n)| Vertex::new(*p, *n))
            .collect();
        geometry(device, &vertices, &mesh.water.indices)
    });
    ChunkGpu {
        solid,
        water,
        caster,
        center: chunk_center(key),
    }
}
