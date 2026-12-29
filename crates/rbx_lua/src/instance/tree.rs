//! Tree walks that `WeakDom` does not expose directly.

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

/// An instance's parent, from the DOM's own reverse edges: an instance with no
/// parent can still have children, and those are out of reach of a walk from
/// the roots.
pub(crate) fn parent_of(dom: &WeakDom, target: Ref) -> Option<Ref> {
    dom.parent(target)
}

/// `Instance:GetFullName`: names from the topmost ancestor down, joined by
/// periods and left unescaped. The `DataModel` is not a DOM node, so a service
/// is already the top; an unparented instance is a root too.
pub(crate) fn full_name(dom: &WeakDom, target: Ref) -> Option<String> {
    let mut names = Vec::new();
    let mut at = Some(target);
    while let Some(current) = at {
        names.push(dom.get_or_destroyed(current)?.name().to_string());
        at = parent_of(dom, current);
    }
    names.reverse();
    Some(names.join("."))
}

/// The instance in the tree whose [`full_name`] is `name` (the first, when
/// names repeat or hold dots of their own).
pub(crate) fn by_full_name(dom: &WeakDom, name: &str) -> Option<Ref> {
    fn under(dom: &WeakDom, among: &[Ref], rest: &str) -> Option<Ref> {
        among.iter().find_map(|r| {
            let instance = dom.get(*r)?;
            match rest.strip_prefix(instance.name())? {
                "" => Some(*r),
                more => under(dom, instance.children(), more.strip_prefix('.')?),
            }
        })
    }
    under(dom, dom.root_refs(), name)
}

/// Up `target`'s parents, not down `ancestor`'s subtree: `IsDescendantOf`
/// against a big Workspace stays cheap.
pub(crate) fn is_ancestor_of(dom: &WeakDom, ancestor: Ref, target: Ref) -> bool {
    let mut at = Some(target);
    while let Some(current) = at {
        if current == ancestor {
            return true;
        }
        at = parent_of(dom, current);
    }
    false
}

/// Whether `target` is in the place, under `game`. Services and unparented
/// instances are both DOM roots, so it is when its topmost ancestor (or it
/// itself) is a service.
pub(crate) fn in_place(dom: &WeakDom, db: &ReflectionDatabase, target: Ref) -> bool {
    let mut top = target;
    while let Some(parent) = parent_of(dom, top) {
        top = parent;
    }
    dom.get(top).is_some_and(|i| db.is_service(i.class()))
}

/// Depth-first pre-order descendants, the order Roblox's `GetDescendants` uses.
pub(crate) fn descendants(dom: &WeakDom, root: Ref) -> Vec<Ref> {
    let mut found = Vec::new();
    let Some(instance) = dom.get_or_destroyed(root) else {
        return found;
    };
    for &child in instance.children() {
        found.push(child);
        found.extend(descendants(dom, child));
    }
    found
}

pub(crate) fn find_child(dom: &WeakDom, parent: Ref, name: &str, recursive: bool) -> Option<Ref> {
    let children = dom
        .get_or_destroyed(parent)
        .map(|i| i.children().to_vec())?;
    for child in &children {
        if dom
            .get_or_destroyed(*child)
            .is_some_and(|i| i.name() == name)
        {
            return Some(*child);
        }
    }
    if !recursive {
        return None;
    }
    children
        .iter()
        .find_map(|child| find_child(dom, *child, name, true))
}

/// The first child (or, with `recursive`, descendant in pre-order) that
/// `test` accepts: the shared walk behind `FindFirstChildOfClass` and
/// `FindFirstChildWhichIsA`.
pub(crate) fn find_child_where(
    dom: &WeakDom,
    parent: Ref,
    recursive: bool,
    test: &dyn Fn(&rbx_dom::Instance) -> bool,
) -> Option<Ref> {
    let children = dom
        .get_or_destroyed(parent)
        .map(|i| i.children().to_vec())?;
    for child in &children {
        if dom.get_or_destroyed(*child).is_some_and(test) {
            return Some(*child);
        }
        if recursive {
            if let Some(found) = find_child_where(dom, *child, true, test) {
                return Some(found);
            }
        }
    }
    None
}

/// The nearest ancestor that `test` accepts, for the `FindFirstAncestor*`
/// family. The instance itself is never a candidate.
pub(crate) fn find_ancestor_where(
    dom: &WeakDom,
    target: Ref,
    test: &dyn Fn(&rbx_dom::Instance) -> bool,
) -> Option<Ref> {
    let mut at = parent_of(dom, target);
    while let Some(current) = at {
        if dom.get_or_destroyed(current).is_some_and(test) {
            return Some(current);
        }
        at = parent_of(dom, current);
    }
    None
}

/// Whether `Clone` copies `referent`: not when its `Archivable` is off.
pub(crate) fn archivable(dom: &WeakDom, referent: Ref) -> bool {
    dom.get_or_destroyed(referent).is_none_or(|instance| {
        !["archivable", "Archivable"].iter().any(|key| {
            matches!(
                instance.properties().get(key),
                Some(rbx_dom::Variant::Bool(false))
            )
        })
    })
}

/// Copies a subtree under fresh referents, the way `Instance:Clone` does: a
/// reference to an instance inside the copied subtree (a joint's `Part0`, a
/// model's `PrimaryPart`, an `Instance` attribute) points at its copy; one outside stays as it was,
/// and so does one to a descendant left out for not being `Archivable`.
/// Returns the copy, and each original's copy.
pub(crate) fn deep_clone(
    dom: &mut WeakDom,
    source: Ref,
    parent: Option<Ref>,
) -> Option<(Ref, std::collections::HashMap<Ref, Ref>)> {
    let mut copies = std::collections::HashMap::new();
    let copy = copy_tree(dom, source, parent, &mut copies)?;
    for new in copies.values() {
        let Some(instance) = dom.get_mut(*new) else {
            continue;
        };
        let moved = |target: Ref| copies.get(&target).copied().unwrap_or(target);
        let mut changed = Vec::new();
        for (name, value) in instance.properties() {
            let new = match value {
                Variant::Ref(target) if copies.contains_key(target) => {
                    Some(Variant::Ref(moved(*target)))
                }
                _ if name == "AttributesSerialize" => {
                    rbx_dom::attributes::remap_refs(value, |target| Some(moved(target)))
                }
                _ => None,
            };
            changed.extend(new.map(|new| (*name, new)));
        }
        for (name, value) in changed {
            instance.properties_mut().insert(name, value);
        }
    }
    Some((copy, copies))
}

/// `Instance.fromExisting`: `source`'s class, name and properties in a new
/// instance without a parent, its children left out.
pub(crate) fn copy_one(dom: &mut WeakDom, source: Ref) -> Option<Ref> {
    let (class, name, properties) = {
        let instance = dom.get_or_destroyed(source)?;
        (
            instance.class().to_string(),
            instance.name().to_string(),
            instance.properties().clone(),
        )
    };
    let copy = dom.new_instance(&class, &name, None);
    if let Some(instance) = dom.get_mut(copy) {
        *instance.properties_mut() = properties;
    }
    Some(copy)
}

fn copy_tree(
    dom: &mut WeakDom,
    source: Ref,
    parent: Option<Ref>,
    copies: &mut std::collections::HashMap<Ref, Ref>,
) -> Option<Ref> {
    let (class, name, properties, children) = {
        let instance = dom.get_or_destroyed(source)?;
        (
            instance.class().to_string(),
            instance.name().to_string(),
            instance.properties().clone(),
            instance.children().to_vec(),
        )
    };

    let copy = dom.new_instance(&class, &name, parent);
    // Bulk-assigning the properties bypasses the change log on purpose: the
    // `Added` record `new_instance` already emitted tells consumers to read the
    // whole instance, so one record per copied property would be noise.
    if let Some(instance) = dom.get_mut(copy) {
        *instance.properties_mut() = properties;
    }
    copies.insert(source, copy);
    for child in children {
        if archivable(dom, child) {
            copy_tree(dom, child, Some(copy), copies);
        }
    }
    Some(copy)
}
