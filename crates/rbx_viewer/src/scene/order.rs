//! Where an instance stands in the tree, for a list kept in tree order
//! that gains one member without the whole tree being walked again.

use rbx_dom::{Ref, WeakDom};

/// `referent`'s place in the tree as a pre-order walk, siblings first to
/// last, reaches it: the index of each of its ancestors among its own
/// siblings, from the root level down, and its own last. Two of these
/// compare the way the walk orders their instances, an ancestor before
/// what is under it.
///
/// `None` for an instance the walk would not reach: gone, or hanging off
/// something that is.
pub(crate) fn place(dom: &WeakDom, referent: Ref) -> Option<Vec<usize>> {
    let among = |siblings: &[Ref], child: Ref| siblings.iter().position(|&r| r == child);
    let mut place = Vec::new();
    let mut at = referent;
    dom.get(at)?;
    while let Some(parent) = dom.parent(at) {
        place.push(among(dom.get(parent)?.children(), at)?);
        at = parent;
    }
    place.push(among(dom.root_refs(), at)?);
    place.reverse();
    Some(place)
}

/// Puts `new` into `list`, which is in tree order, where tree order has
/// it. `false`, with `list` as it was, when a place cannot be read: `new`'s
/// own, or that of a member looked at on the way, gone from the DOM while
/// still listed.
///
/// A bisection, so a list of thousands reads a dozen places for one more
/// member rather than every instance of the place.
pub(crate) fn insert<T>(
    dom: &WeakDom,
    list: &mut Vec<T>,
    referent_of: impl Fn(&T) -> Ref,
    new: T,
) -> bool {
    insert_by(dom, list, referent_of, new, |place| place)
}

/// As [`insert`], for a list in the order `scene::descendants` walks in:
/// an ancestor before what is under it too, but the last of any siblings
/// first.
pub(crate) fn insert_last_first<T>(
    dom: &WeakDom,
    list: &mut Vec<T>,
    referent_of: impl Fn(&T) -> Ref,
    new: T,
) -> bool {
    insert_by(dom, list, referent_of, new, |place| {
        place.into_iter().map(|at| usize::MAX - at).collect()
    })
}

fn insert_by<T>(
    dom: &WeakDom,
    list: &mut Vec<T>,
    referent_of: impl Fn(&T) -> Ref,
    new: T,
    key: impl Fn(Vec<usize>) -> Vec<usize>,
) -> bool {
    let place = |referent| place(dom, referent).map(&key);
    let Some(wanted) = place(referent_of(&new)) else {
        return false;
    };
    let (mut low, mut high) = (0, list.len());
    while low < high {
        let middle = low + (high - low) / 2;
        let Some(there) = place(referent_of(&list[middle])) else {
            return false;
        };
        if there < wanted {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    list.insert(low, new);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `A { B { D }, C }`, `E`.
    fn tree() -> (WeakDom, [Ref; 5]) {
        let mut dom = WeakDom::new();
        let a = dom.new_instance("Folder", "A", None);
        let b = dom.new_instance("Folder", "B", Some(a));
        let c = dom.new_instance("Folder", "C", Some(a));
        let d = dom.new_instance("Folder", "D", Some(b));
        let e = dom.new_instance("Folder", "E", None);
        (dom, [a, b, c, d, e])
    }

    #[test]
    fn a_member_put_back_into_the_scenes_walk_lands_where_the_walk_has_it() {
        let (dom, _) = tree();
        let walked: Vec<Ref> = crate::scene::descendants(&dom).collect();
        assert_eq!(walked.len(), 5);
        for missing in 0..walked.len() {
            let mut list = walked.clone();
            let taken = list.remove(missing);
            assert!(insert_last_first(&dom, &mut list, |r| *r, taken));
            assert_eq!(list, walked);
        }
    }

    #[test]
    fn places_compare_in_pre_order() {
        let (dom, [a, b, c, d, e]) = tree();
        let places: Vec<_> = [a, b, d, c, e]
            .iter()
            .map(|&referent| place(&dom, referent).unwrap())
            .collect();
        assert!(
            places.windows(2).all(|pair| pair[0] < pair[1]),
            "{places:?}"
        );
        assert_eq!(place(&dom, Ref::new(999)), None);
    }

    #[test]
    fn a_member_is_inserted_where_the_walk_would_list_it() {
        let (dom, [a, b, c, d, e]) = tree();
        for missing in [a, b, d, c, e] {
            let whole = [a, b, d, c, e];
            let mut list: Vec<Ref> = whole.iter().copied().filter(|&r| r != missing).collect();
            assert!(insert(&dom, &mut list, |&r| r, missing));
            assert_eq!(list, whole);
        }
    }

    #[test]
    fn a_member_gone_from_the_dom_leaves_the_list_alone() {
        let (mut dom, [a, b, c, d, e]) = tree();
        dom.remove(c);
        // The bisection lands on the dead member.
        let mut list = vec![a, c, e];
        assert!(!insert(&dom, &mut list, |&r| r, d));
        assert_eq!(list, [a, c, e]);
        // The new member is the dead one.
        let mut list = vec![a, b, e];
        assert!(!insert(&dom, &mut list, |&r| r, c));
        assert_eq!(list, [a, b, e]);
    }
}
