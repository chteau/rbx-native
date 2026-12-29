//! Keeping a copy of a peer's DataModel in step, for whoever draws it: what
//! a frame's change log means for a picture that only holds what is in the
//! game's tree. The editor's viewport and the standalone player share it.

use rbx_dom::{Change, Ref, WeakDom};
use rustc_hash::FxHashSet as HashSet;

/// What a copy of `dom` needs after `changes`, as `WeakDom::snapshot` has
/// it, with whatever left the game's tree (parented to nil, or under
/// something that is) taken out of the copy rather than hung at its root.
pub fn snapshots(dom: &WeakDom, changes: &[Change]) -> Vec<rbx_dom::Snapshot> {
    dom.snapshot(changes)
        .into_iter()
        .map(|snapshot| {
            let at = snapshot.referent();
            // The roots last: a list to go through, for the few in no tree.
            let hidden = !dom.in_tree(at) && !dom.root_refs().contains(&at);
            if hidden {
                rbx_dom::Snapshot::absent(at)
            } else {
                snapshot
            }
        })
        .collect()
}

/// `changes` with everything under what left the game's tree (parented to
/// nil, or under something that is) named as removed, and everything under
/// what came back into it named as added. The log names only the top of
/// such a subtree, while the shown copy drops the whole of it (see
/// [`snapshots`]) and the picture takes out each instance it is told of: a
/// script keeping a folder of parts aside left them drawn, and got the
/// folder back empty.
pub fn whole_moves(dom: &WeakDom, changes: Vec<Change>) -> Vec<Change> {
    let mut seen = HashSet::default();
    let mut out = changes;
    for at in 0..out.len() {
        let Change::Parent { referent, old, .. } = out[at] else {
            continue;
        };
        let gone = hidden(dom, referent);
        // Moved within the tree: the copy has what it carries. (A parent
        // destroyed since says nothing of where it was, so it counts as out.)
        if !gone && old.is_some_and(|old| dom.in_tree(old)) {
            continue;
        }
        let mut stack = vec![referent];
        while let Some(at) = stack.pop() {
            if !seen.insert(at) {
                continue;
            }
            for &child in dom.get(at).map(|i| i.children()).unwrap_or_default() {
                out.push(if gone {
                    Change::Removed(child)
                } else {
                    Change::Added(child)
                });
                stack.push(child);
            }
        }
    }
    out
}

/// `snapshots` as the copy `dom` takes them: what a script made at the
/// root level (an `InputObject`, a service it asked for) or parented to
/// nil stays out, as the old in-thread mirror kept it, unless the copy
/// already has it there. `CoreGui` comes in all the same: prompt cards and
/// chat bubbles are in it, and left out they were never drawn.
pub fn mirror_shown(dom: &mut WeakDom, snapshots: &mut [rbx_dom::Snapshot]) {
    for snapshot in snapshots.iter_mut() {
        let at = snapshot.referent();
        let rooted =
            dom.get(at).is_some() && dom.parent(at).is_none() && dom.root_refs().contains(&at);
        if snapshot.at_root() && !rooted && snapshot.class() != Some("CoreGui") {
            *snapshot = rbx_dom::Snapshot::absent(at);
        }
    }
    dom.mirror(snapshots.to_vec());
}

/// Whether `referent` is parentless (an engine-made `InputObject`, a
/// script's `Instance.new`) or under something that is.
pub fn hidden(from: &WeakDom, referent: Ref) -> bool {
    from.parent(referent).is_none() || !from.in_tree(referent)
}

/// `changes` without a repeated write to the same property.
pub fn dedupe(mut changes: Vec<Change>) -> Vec<Change> {
    let first: Vec<bool> = {
        let mut seen: HashSet<(Ref, &str)> = HashSet::default();
        let kept = changes.iter().map(|change| match change {
            Change::Property { referent, name } => seen.insert((*referent, name.as_str())),
            _ => true,
        });
        kept.collect()
    };
    let mut first = first.into_iter();
    changes.retain(|_| first.next().unwrap_or(true));
    changes
}

#[cfg(test)]
mod tests {
    use rbx_dom::Variant;

    use super::*;

    #[test]
    fn a_repeated_write_is_kept_once() {
        let mut dom = WeakDom::new();
        let part = dom.new_instance("Part", "Part", None);
        dom.take_changes();
        for on in [true, false] {
            dom.set_property(part, "Anchored", Variant::Bool(on))
                .unwrap();
        }
        assert_eq!(dedupe(dom.take_changes()).len(), 1);
    }

    #[test]
    fn what_is_left_of_a_log_keeps_its_order() {
        let write = |id: u32, name: &str| Change::Property {
            referent: Ref::new(id),
            name: name.to_string(),
        };
        let added = Change::Added(Ref::new(2));
        let log = vec![
            write(1, "CFrame"),
            added.clone(),
            write(1, "CFrame"),
            write(2, "CFrame"),
            added.clone(),
            write(1, "Size"),
            write(2, "CFrame"),
        ];
        let left = vec![
            write(1, "CFrame"),
            added.clone(),
            write(2, "CFrame"),
            added,
            write(1, "Size"),
        ];
        assert_eq!(dedupe(log), left);
    }

    #[test]
    fn a_copy_leaves_out_what_a_script_made_at_the_root() {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        dom.take_changes();
        let mut copy = dom.clone();
        let stray = dom.new_instance("Folder", "Stray", None);
        let part = dom.new_instance("Part", "Part", Some(workspace));
        let changes = whole_moves(&dom, dedupe(dom.changes().to_vec()));
        mirror_shown(&mut copy, &mut snapshots(&dom, &changes));
        assert!(copy.get(part).is_some());
        assert!(copy.get(stray).is_none());
    }
}
