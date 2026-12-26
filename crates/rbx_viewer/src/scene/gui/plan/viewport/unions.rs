//! A `ViewportFrame`'s unions: planned with the frame, joined to the very
//! booleans the workspace's are carved with, so one drawn in both is carved
//! once. Until then the union's box stands in, as it does in the workspace.

use std::collections::HashMap;
use std::sync::Arc;

use glam::Mat4;
use rbx_assets::AssetRef;
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::scene::union::{self, Evaluations, Plan};
use crate::scene::{cframe_matrix, Catalog, Part, PartId, Resolved, ResolvedInstance};

#[derive(Clone, Default)]
pub(crate) struct ViewportUnions {
    plan: Arc<Plan>,
    pub(crate) instances: Vec<ResolvedInstance>,
    meshes: HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
    /// The pieces drawn for a union whose boolean failed, each where it
    /// stands in that union.
    pieces: Vec<(PartId, Mat4)>,
    /// Every union has its answer: nothing is left to join, however often a
    /// GUI re-plan elsewhere asks.
    settled: bool,
}

impl ViewportUnions {
    pub(super) fn new(plan: Plan) -> Self {
        ViewportUnions {
            settled: plan.is_empty(),
            plan: Arc::new(plan),
            ..ViewportUnions::default()
        }
    }

    /// The plan, while some of its unions are not joined yet.
    pub(crate) fn pending(&self) -> Option<&Plan> {
        (!self.settled).then_some(&*self.plan)
    }

    /// Joins the plan to what `evaluations` holds or `assets` lets it carve,
    /// and hides the box of every union that has something to draw instead.
    pub(crate) fn resolve(
        &mut self,
        parts: &mut Vec<Part>,
        assets: &HashMap<AssetRef, Vec<u8>>,
        database: &ReflectionDatabase,
        materials: &mut Catalog,
        evaluations: &mut Evaluations,
    ) {
        if self.settled {
            return;
        }
        let resolution = union::resolve(&self.plan, assets, database, materials, evaluations);
        for part in parts.iter_mut() {
            if resolution.hidden.contains(&part.referent()) {
                part.suppressed = true;
            }
        }
        parts.retain(|part| part.id.is_whole());
        self.pieces = (resolution.parts.iter())
            .filter_map(|piece| {
                let union = self.plan.placement_of(piece.referent())?;
                Some((piece.id, union.inverse() * piece.transform))
            })
            .collect();
        parts.extend(resolution.parts);
        self.instances = resolution.instances;
        self.meshes = resolution.meshes;
        // Only what is drawn is uploaded.
        self.meshes
            .retain(|mesh, _| self.instances.iter().any(|drawn| drawn.mesh == *mesh));
        if self.plan.is_answered(evaluations) {
            self.settled = true;
            Arc::make_mut(&mut self.plan).drop_documents();
        }
    }

    /// `referent`, which a game only moved, drawn where it stands now.
    /// `None` where it has no place to stand any more.
    pub(super) fn repose(
        &mut self,
        dom: &WeakDom,
        parts: &mut [Part],
        referent: Ref,
    ) -> Option<()> {
        if self.plan.placement_of(referent).is_none() {
            return Some(());
        }
        let Some(Variant::CFrame(cframe)) = dom.get(referent)?.properties().get("CFrame") else {
            return None;
        };
        let plan = Arc::make_mut(&mut self.plan);
        plan.place(referent, cframe_matrix(cframe));
        let placement = plan.placement_of(referent)?;
        for instance in &mut self.instances {
            if instance.referent == referent {
                instance.model = placement;
            }
        }
        if self.pieces.is_empty() {
            return Some(());
        }
        for part in parts.iter_mut().filter(|part| part.referent() == referent) {
            if let Some((_, local)) = self.pieces.iter().find(|(id, _)| *id == part.id) {
                part.transform = placement * *local;
            }
        }
        Some(())
    }

    /// Adds the unions to what the frame's meshes resolved to.
    pub(super) fn join(&self, resolved: &mut Resolved) {
        let meshes = self.meshes.iter();
        resolved
            .meshes
            .extend(meshes.map(|(key, mesh)| (key.clone(), Arc::clone(mesh))));
        for instance in &self.instances {
            resolved.push(instance.clone());
        }
    }
}

/// Two frames draw the same unions when the same instances stand in the same
/// places: a mesh's key already says what it was carved from.
impl PartialEq for ViewportUnions {
    fn eq(&self, other: &Self) -> bool {
        let same = |a: &ResolvedInstance, b: &ResolvedInstance| {
            a.referent == b.referent
                && a.mesh == b.mesh
                && a.material == b.material
                && a.model == b.model
                && a.color == b.color
                && a.alpha == b.alpha
                && a.reflectance == b.reflectance
        };
        self.instances.len() == other.instances.len()
            && (self.instances.iter().zip(&other.instances)).all(|(a, b)| same(a, b))
    }
}

impl std::fmt::Debug for ViewportUnions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewportUnions")
            .field("instances", &self.instances.len())
            .field("settled", &self.settled)
            .finish()
    }
}

#[cfg(test)]
#[path = "unions_tests.rs"]
mod tests;
