//! A ray against the real triangles of a downloaded file mesh, and the handle
//! that lets a hit test read the geometry the render thread already parsed
//! to draw it.

use crate::hash::{FastMap, FastSet};
use std::collections::HashMap;
use std::sync::Arc;

use crate::assets::Image;
use crate::scene::{AlphaMode, Kind, Scene, Slot};
use glam::{Mat4, Vec3};
use rbx_assets::AssetRef;
use rbx_dom::{Ref, WeakDom};
use rbx_mesh::Mesh;
use rbx_reflection::ReflectionDatabase;

use super::shape::Local;
use super::Ray;

mod face;
mod search;
pub(super) use face::flat_face;
pub use face::FlatFace;
use search::nearest_of_all;
pub(super) use search::Pickable;

/// Every file mesh a loaded place resolved, shared with whoever hit-tests
/// against it.
///
/// Cloning is cheap: the map and every mesh in it sit behind `Arc`s, so the
/// render thread that parsed them and the thread that picks against them read
/// the very same vertices, the geometry that is actually on screen, without
/// a copy of it. Empty by default, which is also the right answer for a place
/// whose meshes have not downloaded: a file-mesh part then picks as the
/// fallback box it is drawn as.
///
/// Also carries the decoded image each textured mesh instance is drawn with,
/// the `SurfaceAppearance` maps of each one wearing a set, and the texture
/// pack of each part whose `Material` has one, by the part it stands for,
/// which nothing picks against but an export writes out beside the triangles
/// (see `crate::export`).
#[derive(Clone, Default)]
pub struct Meshes {
    meshes: Arc<HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>>,
    /// What a hit test keeps beside each mesh, its box worked out once here
    /// rather than on every test: a hover tests the ray against every
    /// file-mesh part in the place, and only the few whose box it crosses
    /// are worth a triangle.
    picks: Arc<HashMap<AssetRef, Arc<Pickable>>>,
    /// What [`super::parts_along`] resolved against this set last, see
    /// [`super::index`].
    index: super::index::Slot,
    textures: Arc<FastMap<Ref, Arc<Image>>>,
    surfaces: Arc<FastMap<Ref, Surface>>,
    materials: Arc<FastMap<Ref, Arc<Pack>>>,
    /// Every part drawn as one of the materials no texture captures (Neon,
    /// Glass, ForceField); the rest are plain.
    kinds: Arc<FastMap<Ref, Kind>>,
    /// The additive pieces each union whose boolean could not be run is
    /// drawn as instead (see `scene::union`).
    pieces: Arc<FastMap<Ref, Vec<Piece>>>,
    /// The roots an isolated view draws (see `Headless::set_isolation`), or
    /// `None` while the whole place does. Carried with the meshes because a
    /// click has to reach exactly what is on screen, and this handle is the
    /// one thing the host's hit test already takes from the renderer.
    isolation: Option<Arc<FastSet<Ref>>>,
    /// Instances (and what hangs under them) the editor's layer filter or
    /// an isolation leaves undrawn.
    hidden: Arc<FastSet<Ref>>,
}

/// One recovered piece of a union, as the scene draws it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Piece {
    pub(crate) kind: crate::scene::ShapeKind,
    /// Unit shape to world.
    pub(crate) transform: Mat4,
    /// Linear.
    pub(crate) color: [f32; 3],
    pub(crate) alpha: f32,
}

/// A textured `Material`'s maps as the renderer projects them (see
/// `renderer/material.wgsl`): [`rbx_materials::MapKind::ALL`] order, tiled
/// every `studs_per_tile` along the part.
#[derive(Debug, Clone)]
pub(crate) struct Pack {
    pub(crate) maps: [Option<Arc<Image>>; 4],
    pub(crate) studs_per_tile: f32,
}

/// A `SurfaceAppearance` as the renderer binds it: the maps that decoded, in
/// [`rbx_materials::MapKind::ALL`] order, and the tint and alpha mode the
/// shader reads beside them (see `renderer/appearance.wgsl`).
#[derive(Debug, Clone)]
pub(crate) struct Surface {
    pub(crate) maps: [Option<Arc<Image>>; 4],
    pub(crate) tint: [f32; 3],
    pub(crate) alpha_mode: AlphaMode,
}

impl Meshes {
    pub(crate) fn new(
        meshes: HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
        textures: FastMap<Ref, Arc<Image>>,
    ) -> Self {
        Self::reusing(meshes, textures, &Meshes::default())
    }

    /// [`Meshes::new`], taking over what `previous` already worked out for
    /// any mesh it holds the very same copy of: an asset landing rebuilds the
    /// set, and every tree grown for the meshes that were already there
    /// would otherwise be grown again.
    pub(crate) fn reusing(
        meshes: HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
        textures: FastMap<Ref, Arc<Image>>,
        previous: &Meshes,
    ) -> Self {
        let picks: HashMap<AssetRef, Arc<Pickable>> = meshes
            .iter()
            .map(|(asset, mesh)| {
                let kept = previous
                    .meshes
                    .get(asset)
                    .filter(|old| Arc::ptr_eq(old, mesh))
                    .and_then(|_| previous.picks.get(asset));
                let pickable = kept.map_or_else(|| Arc::new(Pickable::of(mesh)), Arc::clone);
                (asset.clone(), pickable)
            })
            .collect();
        #[cfg(not(target_arch = "wasm32"))]
        search::plant(
            meshes
                .iter()
                .filter_map(|(asset, mesh)| Some((mesh, picks.get(asset)?))),
        );
        Meshes {
            meshes: Arc::new(meshes),
            picks: Arc::new(picks),
            index: Default::default(),
            textures: Arc::new(textures),
            surfaces: Arc::default(),
            materials: Arc::default(),
            kinds: Arc::default(),
            pieces: Arc::default(),
            isolation: None,
            hidden: Arc::default(),
        }
    }

    pub(crate) fn with_isolation(
        mut self,
        roots: Option<FastSet<Ref>>,
        hidden: FastSet<Ref>,
    ) -> Self {
        self.isolation = roots.map(Arc::new);
        self.hidden = Arc::new(hidden);
        // What a ray can reach depends on both, so a clone told otherwise
        // starts its own cache.
        self.index = Default::default();
        self
    }

    /// Whether `referent` is drawn as far as an isolation goes: always while
    /// nothing is isolated, and otherwise only when it is one of the roots
    /// or sits beneath one in `dom` (if there are roots) and is not hidden.
    /// Asked of the host's own DOM rather than
    /// of the scene the renderer built, so a part the host has just moved
    /// under a root is reachable on the very next click.
    pub fn shows(&self, dom: &WeakDom, referent: Ref) -> bool {
        let parent_of = |at| dom.parent(at);
        self.isolation
            .as_ref()
            .is_none_or(|roots| crate::scene::isolation_within(roots, referent, parent_of))
            && !crate::scene::isolation_within(&self.hidden, referent, parent_of)
    }

    pub(crate) fn with_materials(mut self, materials: FastMap<Ref, Arc<Pack>>) -> Self {
        self.materials = Arc::new(materials);
        self
    }

    pub(crate) fn with_kinds(mut self, kinds: FastMap<Ref, Kind>) -> Self {
        self.kinds = Arc::new(kinds);
        self
    }

    pub(crate) fn with_pieces(mut self, pieces: FastMap<Ref, Vec<Piece>>) -> Self {
        self.pieces = Arc::new(pieces);
        self
    }

    pub(crate) fn with_surfaces(mut self, surfaces: FastMap<Ref, Surface>) -> Self {
        self.surfaces = Arc::new(surfaces);
        self
    }

    /// What the scene resolved, textures as the renderer binds them: the
    /// `TextureID`/`TextureId` that downloaded, and none under a
    /// `SurfaceAppearance`, whose own maps come instead; and every part's
    /// material pack where it shades as a textured one right now.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn of(scene: &Scene) -> Self {
        Self::after(scene, &Meshes::default())
    }

    /// [`Meshes::of`], taking over what `previous` worked out for the meshes
    /// it shares with `scene` (see [`Meshes::reusing`]).
    pub(crate) fn after(scene: &Scene, previous: &Meshes) -> Self {
        let resolved = scene.resolved_file_meshes();
        let mut textures = FastMap::default();
        let mut surfaces = FastMap::default();
        for instance in &resolved.instances {
            if let Some(appearance) = instance
                .appearance
                .and_then(|index| resolved.appearances.get(index))
            {
                let maps = appearance
                    .maps
                    .clone()
                    .map(|map| map.and_then(|map| resolved.images.get(&map).cloned()));
                surfaces.entry(instance.referent).or_insert(Surface {
                    maps,
                    tint: appearance.tint,
                    alpha_mode: appearance.alpha_mode,
                });
            }
            let image = instance
                .texture
                .as_ref()
                .and_then(|t| resolved.images.get(t));
            if let Some(image) = image {
                textures
                    .entry(instance.referent)
                    .or_insert_with(|| Arc::clone(image));
            }
        }
        // One pack per layer, however many parts are made of it.
        let catalog = scene.materials();
        let mut packs: FastMap<u32, Option<Arc<Pack>>> = FastMap::default();
        let mut materials = FastMap::default();
        let mut kinds = FastMap::default();
        let mut pieces: FastMap<Ref, Vec<Piece>> = FastMap::default();
        for part in scene.parts() {
            if part.id.piece_index().is_some() {
                pieces.entry(part.id.referent()).or_default().push(Piece {
                    kind: part.kind,
                    transform: part.transform,
                    color: part.color,
                    alpha: part.alpha,
                });
            }
        }
        let slots = scene
            .parts()
            .iter()
            .map(|part| (part.id.referent(), part.material))
            .chain(resolved.instances.iter().map(|i| (i.referent, i.material)));
        for (referent, Slot { layer, .. }) in slots {
            // Re-read rather than trusted: the slot a part was built with
            // is plastic until its pack lands (see `Catalog::slot`).
            let slot = catalog.slot(layer);
            if matches!(slot.kind, Kind::Neon | Kind::Glass | Kind::ForceField) {
                kinds.entry(referent).or_insert(slot.kind);
            }
            let pack = packs.entry(layer).or_insert_with(|| {
                // Glass reads its pack too (`mapped_shade`); only Neon and
                // ForceField shade procedurally.
                matches!(slot.kind, Kind::Textured | Kind::Glass).then(|| {
                    Arc::new(Pack {
                        maps: rbx_materials::MapKind::ALL
                            .map(|kind| catalog.shared_image(layer as usize, kind).cloned()),
                        studs_per_tile: slot.studs_per_tile,
                    })
                })
            });
            if let Some(pack) = pack {
                materials
                    .entry(referent)
                    .or_insert_with(|| Arc::clone(pack));
            }
        }
        let mut meshes = resolved.meshes.clone();
        // The GPU deforms what the renderer draws; picking and export need
        // the same shape on the CPU.
        if resolved.skins_on_gpu {
            for rig in resolved.rigs.values() {
                meshes.insert(rig.key.clone(), rig.posed());
            }
        }
        Meshes::reusing(meshes, textures, previous)
            .with_surfaces(surfaces)
            .with_materials(materials)
            .with_kinds(kinds)
            .with_pieces(pieces)
            .with_isolation(
                scene
                    .isolation()
                    .and_then(|isolation| isolation.roots().cloned()),
                scene
                    .isolation()
                    .map(|isolation| isolation.hidden().clone())
                    .unwrap_or_default(),
            )
    }

    /// The meshes of every file-mesh part under `roots`, downloaded (or read
    /// from the cache) and decoded, so an export of a model that is not
    /// loaded in a viewport draws the same triangles the viewport would.
    /// Blocks on the network; call it off the UI thread. Where a mesh will
    /// not come, answers every failure instead: an export would otherwise
    /// quietly swap the part for its fallback box.
    pub fn fetched(
        dom: &WeakDom,
        database: &ReflectionDatabase,
        roots: &[Ref],
    ) -> Result<Meshes, Vec<String>> {
        Self::fetched_with(dom, database, roots, |wanted| {
            crate::assets::load_meshes(wanted)
                .into_iter()
                .map(|(asset, result)| (asset, result.map_err(|failure| failure.warning)))
                .collect()
        })
    }

    /// [`Meshes::fetched`] with `load` answering for the assets it names,
    /// each once.
    pub fn fetched_with(
        dom: &WeakDom,
        database: &ReflectionDatabase,
        roots: &[Ref],
        load: impl FnOnce(&[AssetRef]) -> Vec<(AssetRef, Result<rbx_mesh::SkinnedMesh, String>)>,
    ) -> Result<Meshes, Vec<String>> {
        let mut wanted = Vec::new();
        for &root in roots {
            for referent in crate::scene::descendants_of(dom, root) {
                if !crate::scene::is_drawable(dom, database, referent) {
                    continue;
                }
                if let Some((asset, _)) = crate::scene::file_mesh_fit(dom, database, referent) {
                    if !wanted.contains(&asset) {
                        wanted.push(asset);
                    }
                }
            }
        }
        let mut meshes = HashMap::new();
        let mut failures = Vec::new();
        for (asset, result) in load(&wanted) {
            match result {
                Ok(mesh) => {
                    meshes.insert(asset, Arc::new(mesh));
                }
                Err(warning) => failures.push(warning),
            }
        }
        if failures.is_empty() {
            Ok(Meshes::new(meshes, FastMap::default()))
        } else {
            failures.sort();
            Err(failures)
        }
    }

    pub fn get(&self, asset: &AssetRef) -> Option<&Arc<rbx_mesh::SkinnedMesh>> {
        self.meshes.get(asset)
    }

    /// The geometry `referent` is drawn with when it draws `asset`: a
    /// skinned mesh part's current pose (see `scene::filemesh::skinned`),
    /// otherwise the asset itself. The pose keeps the asset's bounds, so the
    /// fit worked out from either is the same.
    pub(crate) fn drawn(
        &self,
        referent: Ref,
        asset: &AssetRef,
    ) -> Option<&Arc<rbx_mesh::SkinnedMesh>> {
        self.meshes
            .get(&crate::scene::skinned_mesh_key(referent, asset))
            .or_else(|| self.meshes.get(asset))
    }

    pub(super) fn index(&self) -> &super::index::Slot {
        &self.index
    }

    /// [`Meshes::drawn`] together with what a hit test keeps beside it.
    pub(super) fn drawn_pickable(
        &self,
        referent: Ref,
        asset: &AssetRef,
    ) -> Option<(&Arc<rbx_mesh::SkinnedMesh>, &Arc<Pickable>)> {
        let posed = crate::scene::skinned_mesh_key(referent, asset);
        let key = if self.meshes.contains_key(&posed) {
            &posed
        } else {
            asset
        };
        Some((self.meshes.get(key)?, self.picks.get(key)?))
    }

    pub(crate) fn texture(&self, referent: Ref) -> Option<&Arc<Image>> {
        self.textures.get(&referent)
    }

    pub(crate) fn surface(&self, referent: Ref) -> Option<&Surface> {
        self.surfaces.get(&referent)
    }

    pub(crate) fn material(&self, referent: Ref) -> Option<&Pack> {
        self.materials.get(&referent).map(Arc::as_ref)
    }

    pub(crate) fn kind(&self, referent: Ref) -> Kind {
        self.kinds.get(&referent).copied().unwrap_or(Kind::Plastic)
    }

    pub(crate) fn pieces(&self, referent: Ref) -> &[Piece] {
        self.pieces.get(&referent).map_or(&[], Vec::as_slice)
    }
}

/// How far along `ray` it first meets any triangle of `mesh` carried through
/// `model`, or `None` when it threads between them all or the mesh lies
/// behind the ray's origin.
///
/// Back faces count: a ray starting inside a closed mesh meets its far side
/// from within, which keeps a part the camera sits in selectable. There is no
/// "inside" answer of 0 as the solids have, since an arbitrary mesh need not
/// even be closed.
///
/// `pickable` must be `mesh`'s own (see [`Pickable::of`]).
pub(super) fn hit(mesh: &Mesh, pickable: &Pickable, model: Mat4, ray: Ray) -> Option<f32> {
    let local = Local::of(model, ray)?;
    let (distance, ..) = pickable.nearest(mesh, &local)?;
    Some(distance / local.per_stud)
}

/// Where `ray` first meets `mesh` carried through `model`, and that
/// triangle's unit normal turned to face the ray, both in world space. Facing
/// the ray rather than trusting the winding, because a downloaded mesh's
/// winding is whatever its author exported.
pub(super) fn surface(
    mesh: &Mesh,
    pickable: &Pickable,
    model: Mat4,
    ray: Ray,
) -> Option<(Vec3, Vec3)> {
    let local = Local::of(model, ray)?;
    let (distance, normal, _) = pickable.nearest(mesh, &local)?;
    let normal = model.inverse().transpose().transform_vector3(normal);
    let normal = if normal.dot(ray.direction) > 0.0 {
        -normal
    } else {
        normal
    };
    Some((ray.at(distance / local.per_stud), normal.try_normalize()?))
}

#[cfg(test)]
#[path = "mesh/tests.rs"]
mod tests;
