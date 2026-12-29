//! [`super::resolve`] for a few parts of the place: what an asset that landed
//! or a character that got dressed changes, and no more.
//!
//! Resolving the whole place again costs what the place holds. In a city that
//! is a quarter of a second with nothing drawn, for one hat.

use crate::hash::FastSet;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rbx_assets::AssetRef;
use rbx_dom::Ref;

use super::{resolve_entries, wrap, Entry, Plan, Resolved};
use crate::assets::Image;

/// The parts [`Plan::reached`] found, and every asset they are drawn with.
#[derive(Default)]
pub(crate) struct Reached {
    pub(crate) parts: FastSet<Ref>,
    pub(crate) meshes: Vec<AssetRef>,
    pub(crate) images: Vec<AssetRef>,
    /// Those past the most asked for, still owed.
    pub(crate) rest: FastSet<Ref>,
}

/// What [`Resolved::take_in`] changed.
#[derive(Default)]
pub(crate) struct Joined {
    /// Parts whose mesh is here, drawn or not (a see-through one is not).
    pub(crate) meshed: FastSet<Ref>,
    /// Meshes under a key that already stood for another shape.
    pub(crate) reshaped: Vec<AssetRef>,
}

impl Entry {
    fn draws_with(&self, assets: &HashSet<&AssetRef>) -> bool {
        let (mesh, images) = self.assets();
        assets.contains(&mesh)
            || images.iter().any(|image| assets.contains(image))
            || self
                .wrap
                .iter()
                .any(|w| w.meshes().any(|m| assets.contains(m)))
    }

    /// The characters whose clothes are fitted together with this part.
    fn characters(&self) -> impl Iterator<Item = Ref> + '_ {
        self.model
            .into_iter()
            .chain(self.dressing.iter().map(|dressing| dressing.model()))
            .chain(self.wrap.iter().map(|wrap| wrap.character))
    }
}

impl Plan {
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// The parts drawn with one of `assets`, the clothed parts of `models`
    /// and the parts in `owed`, each with everything on the same character
    /// that is dressed or fitted along with it. Past `most` of the first and
    /// last kind the others are only listed.
    pub(crate) fn reached(
        &self,
        assets: &HashSet<&AssetRef>,
        models: &FastSet<Ref>,
        owed: &FastSet<Ref>,
        most: usize,
    ) -> Reached {
        let mut characters = models.clone();
        let mut parts = FastSet::default();
        let mut rest = FastSet::default();
        for entry in self.entries.iter() {
            if owed.contains(&entry.referent) || !assets.is_empty() && entry.draws_with(assets) {
                if parts.len() >= most {
                    rest.insert(entry.referent);
                    continue;
                }
                parts.insert(entry.referent);
                characters.extend(entry.characters());
            }
        }
        if !characters.is_empty() {
            for entry in self.entries.iter() {
                let dressed = entry.dressing.as_ref().map(|dressing| dressing.model());
                if dressed.is_some_and(|model| characters.contains(&model)) {
                    parts.insert(entry.referent);
                }
                let Some(wrap) = &entry.wrap else {
                    continue;
                };
                if characters.contains(&wrap.character) {
                    parts.insert(entry.referent);
                    // The faces its clothes hide are cut out of the body.
                    parts.extend(wrap.bodies());
                }
            }
        }
        let mut meshes = HashSet::new();
        let mut images = HashSet::new();
        parts.retain(|part| {
            let Some(entry) = self.entries.of(*part) else {
                return false;
            };
            let (mesh, painted) = entry.assets();
            meshes.insert(mesh);
            images.extend(painted);
            meshes.extend(entry.wrap.iter().flat_map(wrap::Wrap::meshes).cloned());
            true
        });
        rest.retain(|part| !parts.contains(part));
        Reached {
            rest,
            parts,
            meshes: meshes.into_iter().collect(),
            images: images.into_iter().collect(),
        }
    }

    /// Every asset some entry names.
    pub(crate) fn names(&self) -> HashSet<AssetRef> {
        let mut named = HashSet::new();
        for entry in self.entries.iter() {
            let (mesh, images) = entry.assets();
            named.insert(mesh);
            named.extend(images);
            named.extend(entry.wrap.iter().flat_map(wrap::Wrap::meshes).cloned());
        }
        named
    }

    /// [`super::resolve`] for `parts` alone.
    pub(crate) fn resolve_parts(
        &self,
        parts: &FastSet<Ref>,
        meshes: HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
        images: HashMap<AssetRef, Arc<Image>>,
    ) -> (Resolved, FastSet<Ref>) {
        // In the plan's order, which layers of clothing fall back on.
        let entries: Vec<Entry> = self
            .entries
            .iter()
            .filter(|entry| parts.contains(&entry.referent))
            .cloned()
            .collect();
        resolve_entries(self, &entries, meshes, images)
    }
}

impl Resolved {
    /// Puts what `parts` resolved to in place of what stood for them.
    /// `hidden` are those whose mesh is here; the others keep their box.
    pub(crate) fn take_in(
        &mut self,
        parts: &FastSet<Ref>,
        (mut fresh, hidden): (Resolved, FastSet<Ref>),
        isolated_out: impl Fn(Ref) -> bool,
    ) -> Joined {
        let slots: Vec<usize> = std::mem::take(&mut fresh.appearances)
            .into_iter()
            .map(|appearance| {
                let known = self.appearances.iter().position(|a| *a == appearance);
                known.unwrap_or_else(|| {
                    self.appearances.push(appearance);
                    self.appearances.len() - 1
                })
            })
            .collect();
        for part in parts {
            self.remove(*part);
            self.rigs.remove(part);
        }
        let mut reshaped = Vec::new();
        for (key, mesh) in fresh.meshes {
            if let Some(held) = self.meshes.insert(key.clone(), mesh.clone()) {
                if !Arc::ptr_eq(&held, &mesh) {
                    reshaped.push(key);
                }
            }
        }
        self.images.extend(fresh.images);
        self.rigs.extend(fresh.rigs);
        for mut instance in fresh.instances {
            instance.appearance = instance.appearance.map(|slot| slots[slot]);
            instance.isolated_out = isolated_out(instance.referent);
            self.push(instance);
        }
        Joined {
            meshed: hidden,
            reshaped,
        }
    }

    /// Lets go of every mesh and image nothing drawn or planned names any
    /// more, which is what characters that left were wearing.
    pub(crate) fn sweep(&mut self, mut named: HashSet<AssetRef>) {
        for instance in &self.instances {
            named.insert(instance.mesh.clone());
            named.extend(instance.texture.clone());
        }
        for appearance in &self.appearances {
            named.extend(appearance.images().cloned());
        }
        named.extend(self.rigs.values().map(|rig| rig.key.clone()));
        self.meshes.retain(|key, _| named.contains(key));
        self.images.retain(|key, _| named.contains(key));
    }
}
