//! What [`crate::headless::Headless`] asks to tell which part of the place
//! an asset that landed is for, so only that part is joined again.

use crate::hash::FastSet;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rbx_assets::AssetRef;
use rbx_dom::Ref;

use super::{Loaded, Resident};
use crate::assets::Image;
use crate::scene::MeshReach;
use crate::textures::FaceInstance;

type Meshes = HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>;
type Images = HashMap<AssetRef, Arc<Image>>;

impl Loaded {
    /// Whether one of `landed` is drawn by more than the parts naming it:
    /// the sky, the surfaces of a body that clothes hide, a union, whose
    /// pieces join the scene as parts of their own.
    pub(crate) fn is_shared(&self, landed: &HashSet<&AssetRef>) -> bool {
        if landed.is_empty() {
            return false;
        }
        let hit = |refs: &[AssetRef]| refs.iter().any(|reference| landed.contains(reference));
        hit(&self.scene.hidden_surface_assets())
            || (self.decor_plan.sky_references()).any(|reference| landed.contains(reference))
            || (self.scene.union_assets().iter()).any(|(_, reference)| landed.contains(reference))
            || self.nested.iter().any(|asset| landed.contains(asset))
    }

    /// Whether `asset` is one of the sky's.
    pub(crate) fn is_sky(&self, asset: &AssetRef) -> bool {
        (self.decor_plan.sky_references()).any(|reference| reference == asset)
    }

    /// Whether some of the sky is still on its way.
    pub(crate) fn awaits_sky(&self, resident: &Resident) -> bool {
        (self.decor_plan.sky_references()).any(|reference| resident.is_fetching(reference))
    }

    /// Joins the materials to the maps that are here, see
    /// [`crate::scene::Scene::join_materials`].
    pub(crate) fn join_materials(&mut self, resident: &mut Resident) -> (Vec<Ref>, bool) {
        let references = match self.toggles.materials {
            true => self.scene.material_assets(),
            false => Vec::new(),
        };
        self.also_wants(&references);
        let (images, _) = resident.material_maps(&references);
        self.scene.join_materials(images)
    }

    /// Whether the GUI draws one of `landed`, or sets text with it.
    pub(crate) fn gui_shows(&mut self, landed: &HashSet<&AssetRef>) -> bool {
        if landed.is_empty() {
            return false;
        }
        let hit = |refs: &[AssetRef]| refs.iter().any(|reference| landed.contains(reference));
        let (meshes, textures) = self.scene.viewport_mesh_assets();
        // The default family lands on behalf of one that is nowhere.
        let default = landed.contains(&crate::fonts::Face::default().family);
        let unions = self.scene.viewport_union_assets().unwrap_or_default();
        hit(&self.scene.gui_assets())
            || hit(&unions)
            || hit(&meshes)
            || hit(&textures)
            || self.scene.gui_fonts().iter().any(|face| {
                landed.contains(&face.family)
                    || (default && !self.fonts.families.contains_key(&face.family))
                    || (self.fonts.entry_of(face))
                        .is_some_and(|entry| landed.contains(&entry.asset))
            })
    }

    /// Whether a particle, a beam, a trail or an adornment draws one of
    /// `landed`.
    pub(crate) fn effects_show(&self, landed: &HashSet<&AssetRef>) -> bool {
        !landed.is_empty()
            && (self.effect_images().iter()).any(|reference| landed.contains(reference))
    }

    /// Everything the parts `reached` are drawn with that is here, the rest
    /// asked for.
    pub(crate) fn fetch_joined(
        &mut self,
        resident: &mut Resident,
        reached: &MeshReach,
    ) -> (Meshes, Images) {
        self.also_wants(&reached.meshes);
        let (meshes, _) = resident.meshes(&reached.meshes);
        if !self.toggles.textures {
            return (meshes, Images::new());
        }
        self.also_wants(&reached.images);
        let (images, _) = resident.images(&reached.images);
        (meshes, images)
    }

    /// The faces planned on one of `parts` or cut from one of `images`,
    /// each with its part.
    pub(crate) fn faces_among(
        &self,
        parts: &FastSet<Ref>,
        images: &HashSet<&AssetRef>,
    ) -> Vec<(Ref, AssetRef, FaceInstance)> {
        self.decor_plan
            .faces_among(parts, images)
            .map(|planned| (planned.part, planned.reference.clone(), planned.face))
            .collect()
    }

    /// The cuts of clothing on `part`, where it stands now.
    pub(crate) fn cuts_on(&self, part: Ref) -> Vec<(AssetRef, FaceInstance)> {
        self.decor_plan.cuts_on(part)
    }
}
