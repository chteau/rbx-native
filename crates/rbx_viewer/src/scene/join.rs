//! Joining what landed, or what a character put on, into the scene for the
//! parts it changes alone; [`Scene::resolve_file_meshes`] does it for all.

use crate::hash::FastSet;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rbx_assets::AssetRef;
use rbx_dom::Ref;

use super::filemesh::join::Reached;
use super::{Drawn, PartSync, Scene};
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
    /// the patches since the last join leave to resolve again.
    pub(crate) fn reached(&self, assets: &HashSet<&AssetRef>, models: &FastSet<Ref>) -> Reached {
        self.file_mesh_plan.reached(assets, models, &self.owed)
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
        self.owed.clear();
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
