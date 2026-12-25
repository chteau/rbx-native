//! A `ViewportFrame`'s `MeshPart`s and file `SpecialMesh`es (an
//! `EditableMesh` behind one included): planned with the frame, resolved
//! against the very meshes and images the workspace's are, once those are
//! in. Until then, and for good where one never arrives, the part's box
//! stands in, as it does in the workspace.

use crate::hash::FastSet;
use std::collections::HashMap;
use std::sync::Arc;

use crate::assets::Image;
use crate::scene::filemesh::{self, Appearance, Plan};
use crate::scene::{Part, Resolved, ResolvedInstance};
use rbx_assets::AssetRef;
use rbx_dom::Ref;

#[derive(Clone, Default)]
pub(crate) struct ViewportMeshes {
    plan: Arc<Plan>,
    pub(crate) instances: Vec<ResolvedInstance>,
    meshes: HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
    images: HashMap<AssetRef, Arc<Image>>,
    appearances: Vec<Appearance>,
    /// The assets the last join was made from, and the parts it hid. Every
    /// GUI re-plan anywhere asks every frame to join again, and a join is a
    /// whole `filemesh::resolve` (an avatar's clothing and layered garments
    /// with it): twenty avatar frames in a shop made each batch cost
    /// seconds. One over the very same assets keeps the answer it has.
    joined: Option<Joined>,
    /// How many joins actually ran, for the tests.
    #[cfg(test)]
    pub(crate) joins: usize,
}

/// What [`ViewportMeshes::resolve`] last joined from: the same `Arc`s
/// again give the same answer, since the plan never changes under it.
#[derive(Clone)]
struct Joined {
    meshes: HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
    images: HashMap<AssetRef, Arc<Image>>,
    hidden: FastSet<Ref>,
}

impl ViewportMeshes {
    pub(super) fn new(plan: Plan) -> Self {
        ViewportMeshes {
            plan: Arc::new(plan),
            ..ViewportMeshes::default()
        }
    }

    /// The mesh and texture assets the frame wants.
    pub(crate) fn assets(&self, meshes: &mut Vec<AssetRef>, textures: &mut Vec<AssetRef>) {
        meshes.extend(self.plan.mesh_refs());
        textures.extend(self.plan.texture_refs());
    }

    /// Joins the plan to whichever of `meshes` and `images` it names, and
    /// hides the box of every part that got real geometry. Safe to call
    /// again over more of them.
    pub(crate) fn resolve(
        &mut self,
        parts: &mut [Part],
        meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
        images: &HashMap<AssetRef, Arc<Image>>,
    ) {
        let (mut wanted_meshes, mut wanted_images) = (Vec::new(), Vec::new());
        self.assets(&mut wanted_meshes, &mut wanted_images);
        let (meshes, images) = (pick(&wanted_meshes, meshes), pick(&wanted_images, images));
        let unchanged = self
            .joined
            .as_ref()
            .is_some_and(|joined| same(&joined.meshes, &meshes) && same(&joined.images, &images));
        if !unchanged {
            let (resolved, hidden) = filemesh::resolve(&self.plan, meshes.clone(), images.clone());
            self.instances = resolved.instances;
            self.meshes = resolved.meshes;
            self.images = resolved.images;
            self.appearances = resolved.appearances;
            self.joined = Some(Joined {
                meshes,
                images,
                hidden,
            });
            #[cfg(test)]
            {
                self.joins += 1;
            }
        }
        let hidden = self.joined.as_ref().map(|joined| &joined.hidden);
        for part in parts.iter_mut() {
            if hidden.is_some_and(|hidden| hidden.contains(&part.referent())) {
                part.suppressed = true;
            }
        }
    }

    /// `referent`, which a game only moved, drawn where it stands now:
    /// its instance's model matrix, with no new join. `Some(true)` where the
    /// frame has to join again (a layered garment is fitted to where the
    /// body stands), `None` where the part can't be read as a mesh any more.
    pub(crate) fn repose(
        &mut self,
        dom: &rbx_dom::WeakDom,
        database: &rbx_reflection::ReflectionDatabase,
        referent: Ref,
    ) -> Option<bool> {
        if !self.plan.draws(referent) {
            return Some(false);
        }
        Arc::make_mut(&mut self.plan).refit(dom, database, referent)?;
        if self.plan.wraps() {
            self.joined = None;
            return Some(true);
        }
        let Some(joined) = &self.joined else {
            return Some(false);
        };
        if let Some(model) = self.plan.model_of(referent, &joined.meshes) {
            for instance in &mut self.instances {
                if instance.referent == referent {
                    instance.model = model;
                }
            }
        }
        Some(false)
    }

    /// What the renderer draws the frame's meshes from.
    pub(crate) fn resolved(&self) -> Resolved {
        let mut resolved = Resolved::default();
        resolved.meshes.clone_from(&self.meshes);
        resolved.images.clone_from(&self.images);
        resolved.appearances.clone_from(&self.appearances);
        for instance in &self.instances {
            resolved.push(instance.clone());
        }
        resolved
    }
}

/// Two frames draw the same meshes when they resolved the same instances
/// in the same places, which is all a layout compares them for.
impl PartialEq for ViewportMeshes {
    fn eq(&self, other: &Self) -> bool {
        let key = |i: &ResolvedInstance| {
            (
                i.referent,
                i.mesh.clone(),
                i.texture.clone(),
                i.model,
                i.color,
                i.alpha,
            )
        };
        Arc::ptr_eq(&self.plan, &other.plan)
            && self.instances.len() == other.instances.len()
            && self
                .instances
                .iter()
                .zip(&other.instances)
                .all(|(a, b)| key(a) == key(b))
    }
}

impl std::fmt::Debug for ViewportMeshes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewportMeshes")
            .field("instances", &self.instances.len())
            .finish()
    }
}

/// Whether two picks hold the very same assets.
fn same<T>(a: &HashMap<AssetRef, Arc<T>>, b: &HashMap<AssetRef, Arc<T>>) -> bool {
    a.len() == b.len()
        && a.iter()
            .all(|(key, value)| b.get(key).is_some_and(|other| Arc::ptr_eq(value, other)))
}

/// The entries of `from` that `wanted` names.
fn pick<T>(wanted: &[AssetRef], from: &HashMap<AssetRef, Arc<T>>) -> HashMap<AssetRef, Arc<T>> {
    wanted
        .iter()
        .filter_map(|reference| Some((reference.clone(), Arc::clone(from.get(reference)?))))
        .collect()
}
