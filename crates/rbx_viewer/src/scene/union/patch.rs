//! The union half of `Scene::resync_part`: re-reading one legacy
//! `UnionOperation`/`NegateOperation` off the DOM and rebuilding whatever it
//! draws as, a computed mesh or the additive pieces recovered from its
//! operation tree, against a boolean this place has already carved.
//!
//! A boolean is a function of the asset's bytes alone, so the tree and mesh
//! [`super::resolve`] carved are kept by whoever owns the place
//! (`load::Resident`) and re-read here. Moving or recolouring a union is then
//! a matrix and a colour, never a BSP build. Only a union that arrived with
//! its own tree, in a shape the place never had, is carved here ([`carve`]).

use std::sync::Arc;

use rbx_assets::AssetRef;
use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::super::material::Catalog;
use super::super::{Part, Resolved, ResolvedInstance};
use super::{baked, from_operation, Entry, Evaluated, Evaluations};

/// The single-instance counterpart of [`super::plan`], see
/// `filemesh::patch::replan`.
pub(in crate::scene) fn replan(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    referent: Ref,
    materials: &mut Catalog,
) -> Option<Entry> {
    from_operation(dom, database, referent, materials)
}

/// Carves the tree `entry`'s union carries inline. `false` where it names
/// assets nested in it that have not been downloaded, which only a load
/// asks for.
pub(in crate::scene) fn carve(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    entry: &Entry,
    evaluations: &mut Evaluations,
) -> bool {
    let Some(instance) = dom.get(entry.referent) else {
        return false;
    };
    let properties = instance.properties();
    let Some(document) = super::inline_document(instance.class(), properties) else {
        return false;
    };
    let bake = super::tree::child_data(properties).and_then(|_| baked::mesh_data(properties));
    let nested = Default::default();
    let size = Some(entry.initial_size);
    let evaluated = super::evaluate(document, database, &nested, size, bake);
    let Some(evaluated) = evaluated else {
        return false;
    };
    let known = &mut evaluations.known;
    known.insert(entry.asset.clone(), evaluated.map(Arc::new));
    true
}

impl Evaluations {
    /// What this place carved for `asset`, or `None` when nothing was: its
    /// bytes never downloaded, or they did not parse as an operation tree.
    /// Either way a fresh [`super::resolve`] leaves the union drawing as its
    /// own box, which is what makes both answerable without a reload, see
    /// [`Evaluations::is_known`] for the one case that is not.
    pub(in crate::scene) fn of(&self, asset: &AssetRef) -> Option<&Evaluated> {
        self.known.get(asset)?.as_deref()
    }
}

impl Evaluated {
    /// Whether the boolean itself succeeded, i.e. whether this asset draws as
    /// one computed mesh rather than as its recovered pieces.
    pub(in crate::scene) fn is_carved(&self) -> bool {
        self.mesh.is_some()
    }

    /// The computed mesh under both the keys a union can draw it by.
    pub(in crate::scene) fn meshes(
        &self,
        asset: &AssetRef,
    ) -> impl Iterator<Item = (AssetRef, Arc<rbx_mesh::SkinnedMesh>)> {
        let keys = [super::painted_key(asset), asset.clone()];
        let mesh = self.mesh.clone();
        keys.into_iter()
            .filter_map(move |key| Some((key, mesh.clone()?)))
    }
}

impl Entry {
    pub(in crate::scene) fn asset(&self) -> &AssetRef {
        &self.asset
    }

    /// Whether the tree is the union's own `ChildData`/`ChildData2` rather
    /// than an asset: nothing to download, only a plan to carve it from.
    pub(in crate::scene) fn is_inline(&self) -> bool {
        self.inline
    }

    /// Whether a fresh [`super::resolve`] would drop this union's *mesh* as
    /// fully transparent, see `filemesh::Entry::is_invisible`. Says nothing
    /// about a union drawn as its pieces: those carry the transparency of the
    /// parts they were recovered from, and `resolve` draws them whatever the
    /// union's own `Transparency` says.
    pub(in crate::scene) fn is_invisible(&self) -> bool {
        self.alpha <= 0.0
    }

    /// The instance [`super::resolve`] would build for this entry against
    /// its computed mesh, `None` where a fresh resolution would drop it
    /// (fully transparent) or would need a mesh `resolved` does not hold,
    /// which only a load computes and uploads.
    ///
    /// Where `UsePartColor` is off the colours are the mesh's own, so
    /// toggling it is a patch like any other rather than a rebuild.
    pub(in crate::scene) fn patched(&self, resolved: &Resolved) -> Option<ResolvedInstance> {
        let instance = self.instance();
        if self.alpha <= 0.0 || !resolved.meshes.contains_key(&instance.mesh) {
            return None;
        }
        Some(instance)
    }

    /// The pieces [`super::resolve`] would draw this union as when its
    /// boolean failed: the tree's additive leaves, each placed by this
    /// entry's own placement, in the tree's order, see `tree::Node::pieces`
    /// for why that order is what keeps a piece's identity stable.
    pub(in crate::scene) fn pieces(
        &self,
        evaluated: &Evaluated,
        database: &ReflectionDatabase,
        materials: &mut Catalog,
    ) -> Vec<Part> {
        evaluated
            .tree
            .pieces(self.placement(), self.referent, database, materials)
    }
}
