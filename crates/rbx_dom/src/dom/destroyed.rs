//! Destroyed instances a script still holds: Roblox keeps one readable and
//! writable (its `Parent` stays nil) for as long as anything refers to it.

use std::sync::Arc;

use super::WeakDom;
use crate::change::Change;
use crate::error::DomError;
use crate::instance::Instance;
use crate::reference::Ref;

impl WeakDom {
    /// [`WeakDom::remove`], logged the same way, except that each removed
    /// instance `keep` picks is kept, childless, out of every tree:
    /// [`WeakDom::get`] no longer finds it, [`WeakDom::destroyed`] does, and
    /// `set_property`, `remove_property` and `set_name` still write to it
    /// (unlogged, as it is in no place) until [`WeakDom::forget`].
    pub fn remove_keeping(&mut self, referent: Ref, keep: impl Fn(Ref) -> bool) -> Vec<Ref> {
        if !self.instances.contains_key(&referent) {
            return Vec::new();
        }
        self.detach(referent);

        let mut removed = Vec::new();
        let mut stack = vec![referent];
        while let Some(current) = stack.pop() {
            if let Some(mut instance) = self.instances.remove(&current) {
                stack.extend_from_slice(instance.children());
                self.parents.remove(&current);
                self.joints.went(current);
                removed.push(current);
                self.log(Change::Removed(current));
                if keep(current) {
                    Arc::make_mut(&mut instance).children_mut().clear();
                    self.destroyed.insert(current, instance);
                }
            }
        }
        removed
    }

    /// [`WeakDom::remove`] for where nothing says which instances a script
    /// holds: all are kept until whoever knows has gone through
    /// [`WeakDom::take_loose`].
    pub fn remove_loose(&mut self, referent: Ref) {
        let removed = self.remove_keeping(referent, |_| true);
        self.loose.extend(removed);
    }

    /// What [`WeakDom::remove_loose`] kept since the last call: still to
    /// [`WeakDom::forget`], unless a script holds it.
    pub fn take_loose(&mut self) -> Vec<Ref> {
        std::mem::take(&mut self.loose)
    }

    /// A destroyed instance [`WeakDom::remove_keeping`] kept.
    pub fn destroyed(&self, referent: Ref) -> Option<&Instance> {
        self.destroyed.get(&referent).map(Arc::as_ref)
    }

    /// The instance, live or destroyed and kept.
    pub fn get_or_destroyed(&self, referent: Ref) -> Option<&Instance> {
        self.get(referent).or_else(|| self.destroyed(referent))
    }

    /// Keeps `instance` as destroyed, as [`WeakDom::remove_keeping`] would
    /// have, for a copy of this DOM that never held it.
    pub fn keep_destroyed(&mut self, mut instance: Arc<Instance>) {
        Arc::make_mut(&mut instance).children_mut().clear();
        self.destroyed.insert(instance.referent(), instance);
    }

    /// Lets go of a kept destroyed instance. What was parented under it
    /// since is parented to nil.
    pub fn forget(&mut self, referent: Ref) {
        let Some(gone) = self.destroyed.remove(&referent) else {
            return;
        };
        for &child in gone.children() {
            self.unparent(child);
        }
    }

    /// An instance that can hold children: live, or destroyed and kept
    /// (Roblox lets one be parented under those too).
    pub(super) fn holder(&mut self, referent: Ref) -> Option<&mut Arc<Instance>> {
        match self.instances.get_mut(&referent) {
            Some(instance) => Some(instance),
            None => self.destroyed.get_mut(&referent),
        }
    }

    /// The instance, live or destroyed, shared with this DOM rather than
    /// copied: cheap to hold on to while the DOM changes.
    pub fn shared(&self, referent: Ref) -> Option<Arc<Instance>> {
        self.instances
            .get(&referent)
            .or_else(|| self.destroyed.get(&referent))
            .cloned()
    }

    pub(super) fn writable(&mut self, referent: Ref) -> Result<(&mut Instance, bool), DomError> {
        let live = self.instances.contains_key(&referent);
        let instance = if live {
            self.instances.get_mut(&referent)
        } else {
            self.destroyed.get_mut(&referent)
        };
        instance
            .map(|instance| (Arc::make_mut(instance), live))
            .ok_or(DomError::UnknownInstance(referent))
    }
}
