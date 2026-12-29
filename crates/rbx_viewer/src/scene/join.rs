//! Joining what landed, or what a character put on, into the scene for the
//! parts it changes alone; [`Scene::resolve_file_meshes`] does it for all.

use crate::hash::FastSet;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rbx_assets::AssetRef;
use rbx_dom::Ref;

use super::filemesh::join::Reached;
use super::{Drawn, GuiViewport, PartSync, Scene, Slot};
use crate::assets::Image;

/// What [`Scene::join`] changed, for the renderer to follow.
#[derive(Default)]
pub(crate) struct Joined {
    pub(crate) parts: Vec<(Ref, PartSync)>,
    /// Meshes whose key may still stand for another shape on the GPU.
    pub(crate) reshaped: Vec<AssetRef>,
    /// Skinned meshes of theirs that do not stand at rest.
    pub(crate) posed: Vec<AssetRef>,
}

impl Scene {
    /// Whether a patch left mesh parts for a join to finish.
    pub(crate) fn owes_join(&self) -> bool {
        !self.owed.is_empty()
    }

    /// The mesh parts that `assets` landing, `models` changing clothes and
    /// the patches since the last join leave to resolve again, about `most`
    /// of them at a time.
    pub(crate) fn reached(
        &self,
        assets: &HashSet<&AssetRef>,
        models: &FastSet<Ref>,
        most: usize,
    ) -> Reached {
        self.file_mesh_plan
            .reached(assets, models, &self.owed, most)
    }

    /// How many parts are made of a material one of `assets` is a map of,
    /// `None` where no material names any.
    pub(crate) fn made_of(&self, assets: &HashSet<&AssetRef>) -> Option<usize> {
        if assets.is_empty() {
            return None;
        }
        let named: Vec<bool> = (0..self.materials.layers() as u32)
            .map(|layer| (self.materials.maps_of(layer).iter()).any(|map| assets.contains(map)))
            .collect();
        named.contains(&true).then(|| {
            (self.parts.iter())
                .filter(|part| named.get(part.material.layer as usize) == Some(&true))
                .count()
        })
    }

    /// [`Scene::resolve_materials`], answering which parts look different
    /// for it and whether one in a `ViewportFrame` may.
    pub(crate) fn join_materials(
        &mut self,
        images: HashMap<AssetRef, Arc<Image>>,
    ) -> (Vec<Ref>, bool) {
        self.materials.resolve(images);
        let slots: Vec<Slot> = (0..self.materials.layers() as u32)
            .map(|layer| self.materials.slot(layer))
            .collect();
        let again = |material: &mut Slot| {
            let now = slots.get(material.layer as usize).copied();
            let now = now.unwrap_or_else(Slot::plastic);
            let differs = *material != now;
            *material = now;
            differs
        };
        let mut seen: FastSet<Ref> = FastSet::default();
        let mut changed = Vec::new();
        for part in &mut self.parts {
            if again(&mut part.material) && seen.insert(part.referent()) {
                changed.push(part.referent());
            }
        }
        for instance in &mut self.resolved_file_meshes.instances {
            if again(&mut instance.material) && seen.insert(instance.referent) {
                changed.push(instance.referent);
            }
        }
        let mut framed = false;
        self.each_viewport(&mut |viewport: &mut GuiViewport| {
            for part in &mut viewport.parts {
                again(&mut part.material);
                framed = true;
            }
            let meshes = viewport.meshes.instances.iter_mut();
            for instance in meshes.chain(&mut viewport.unions.instances) {
                again(&mut instance.material);
                framed = true;
            }
        });
        (changed, framed)
    }

    /// What `referent` is drawn as, for the renderer to write again. `None`
    /// for what isn't drawn at all.
    pub(crate) fn drawn_as(&self, referent: Ref) -> Option<PartSync> {
        let (at, pieces) = self.standing_of(referent);
        let part = self.parts[at?];
        let placement = part.placement();
        let drawn = if pieces > 0 {
            let pieces = (self.parts.iter())
                .filter(|piece| piece.referent() == referent && !piece.id.is_whole())
                .copied()
                .collect();
            Drawn::Pieces { placement, pieces }
        } else if !part.suppressed {
            Drawn::Box(part)
        } else {
            let index = self.resolved_file_meshes.slot_of(referent)?;
            Drawn::Mesh { index, placement }
        };
        Some(PartSync {
            drawn,
            dropped: 0..0,
            moved: false,
        })
    }

    /// How many mesh parts the scene plans.
    pub(crate) fn mesh_parts(&self) -> usize {
        self.file_mesh_plan.len()
    }

    /// Resolves the parts `reached` against the assets they name.
    pub(crate) fn join(
        &mut self,
        reached: &Reached,
        meshes: HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
        images: HashMap<AssetRef, Arc<Image>>,
    ) -> Joined {
        self.owed.clone_from(&reached.rest);
        self.file_mesh_plan
            .surfaces
            .clone_from(&self.hidden_surfaces);
        let fresh = self
            .file_mesh_plan
            .resolve_parts(&reached.parts, meshes, images);
        let hides: FastSet<Ref> = reached
            .parts
            .iter()
            .copied()
            .filter(|&part| {
                self.standing_of(part)
                    .0
                    .is_some_and(|at| self.parts[at].isolated_out)
            })
            .collect();
        let taken = self
            .resolved_file_meshes
            .take_in(&reached.parts, fresh, |part| hides.contains(&part));

        for part in &reached.parts {
            if let Some(slot) = self.resolved_file_meshes.slot_of(*part) {
                let material = &mut self.resolved_file_meshes.instances[slot].material;
                *material = self.materials.slot(material.layer);
            }
        }

        let poses = &self.file_mesh_plan.poses;
        let resolved = &mut self.resolved_file_meshes;
        let mut posed = Vec::new();
        for part in &reached.parts {
            let Some(rig) = resolved.rigs.get_mut(part) else {
                continue;
            };
            if rig.repose(poses) {
                if !resolved.skins_on_gpu {
                    resolved.meshes.insert(rig.key.clone(), rig.posed());
                }
                posed.push(rig.key.clone());
            }
        }

        let mut parts = Vec::new();
        for part in taken.meshed {
            let Some(at) = self.standing_of(part).0 else {
                continue;
            };
            self.parts[at].suppressed = true;
            let drawn = match self.resolved_file_meshes.slot_of(part) {
                Some(index) => Drawn::Mesh {
                    index,
                    placement: self.parts[at].placement(),
                },
                None => Drawn::Gone,
            };
            parts.push((
                part,
                PartSync {
                    drawn,
                    dropped: 0..0,
                    moved: false,
                },
            ));
        }
        Joined {
            parts,
            reshaped: taken.reshaped,
            posed,
        }
    }

    /// Lets go of the meshes and images of characters that left.
    pub(crate) fn sweep_meshes(&mut self) {
        let named = self.file_mesh_plan.names();
        self.resolved_file_meshes.sweep(named);
    }
}
