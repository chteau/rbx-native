//! Which instances are of a class that holds parts together. A game asks
//! what a part is joined to while it spawns things, and finding the few
//! thousand joints among a big place's couple of hundred thousand instances
//! took several milliseconds after every spawn.

use rustc_hash::FxHashSet as HashSet;

use super::WeakDom;
use crate::reference::Ref;

/// Every class that joins two parts rigidly: `JointInstance` and what
/// inherits from it, and the newer welds.
const CLASSES: &[&str] = &[
    "AnimationConstraint",
    "DynamicRotate",
    "Glue",
    "JointInstance",
    "ManualGlue",
    "ManualSurfaceJointInstance",
    "ManualWeld",
    "Motor",
    "Motor6D",
    "RigidConstraint",
    "Rotate",
    "RotateP",
    "RotateV",
    "Snap",
    "VelocityMotor",
    "Weld",
    "WeldConstraint",
];

/// The joints among a DOM's live instances, kept as they come and go.
#[derive(Debug, Clone, Default)]
pub(super) struct Joints(HashSet<Ref>);

impl Joints {
    pub(super) fn came(&mut self, referent: Ref, class: &str) {
        if WeakDom::is_joint_class(class) {
            self.0.insert(referent);
        } else {
            self.went(referent);
        }
    }

    pub(super) fn went(&mut self, referent: Ref) {
        if !self.0.is_empty() {
            self.0.remove(&referent);
        }
    }
}

impl WeakDom {
    pub fn is_joint_class(class: &str) -> bool {
        CLASSES.binary_search(&class).is_ok()
    }

    /// Every live instance of a class that joins parts, wherever it hangs
    /// and whether it is enabled or not, in no particular order.
    pub fn joints(&self) -> impl ExactSizeIterator<Item = Ref> + '_ {
        self.joints.0.iter().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Instance;

    fn walked(dom: &WeakDom) -> Vec<Ref> {
        let mut found: Vec<Ref> = (dom.instances.iter())
            .filter(|(_, i)| WeakDom::is_joint_class(i.class()))
            .map(|(r, _)| r)
            .collect();
        found.sort_unstable();
        found
    }

    fn kept(dom: &WeakDom) -> Vec<Ref> {
        let mut found: Vec<Ref> = dom.joints().collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn the_joints_are_those_a_walk_finds_whatever_is_done_to_the_tree() {
        assert!(CLASSES.is_sorted());
        let mut dom = WeakDom::new();
        let mut far = dom.clone();
        let model = dom.new_instance("Model", "Model", None);
        let arm = dom.new_instance("Part", "Arm", Some(model));
        let weld = dom.new_instance("Weld", "Weld", Some(arm));
        dom.new_instance("Motor6D", "Neck", Some(model));
        dom.insert(Instance::new(Ref::new(90), "Snap", "Snap"));
        assert_eq!(kept(&dom).len(), 3);
        assert_eq!(kept(&dom), walked(&dom));

        let log = dom.take_changes();
        far.mirror(dom.snapshot(&log));
        assert_eq!(kept(&far), kept(&dom));

        dom.set_class(weld, "Folder").unwrap();
        assert_eq!(kept(&dom), walked(&dom));
        dom.set_class(weld, "Glue").unwrap();
        assert_eq!(kept(&dom).len(), 3);

        let mut other = WeakDom::new();
        dom.move_subtrees(&[Ref::new(90)], &mut other);
        assert_eq!((kept(&dom).len(), kept(&other).len()), (2, 1));

        dom.remove_keeping(arm, |_| true);
        assert_eq!(kept(&dom).len(), 1);
        assert_eq!(kept(&dom), walked(&dom));

        let log = dom.take_changes();
        far.mirror(dom.snapshot(&log));
        assert_eq!(kept(&far), walked(&far));
        // A move to another DOM isn't logged, so the copy still has that one.
        assert_eq!(kept(&far), [kept(&dom), vec![Ref::new(90)]].concat());
    }
}
