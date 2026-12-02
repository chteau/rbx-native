//! Local edits as items: what changed between the last synced copy of the
//! place (`shadow`) and the editor's DOM, expressed as creates, deletes,
//! reparents and property changes the server understands.

use crate::{
    encode::{self, SharedSent},
    model::Model,
    schema::Schema,
    value::Value,
};
use rbx_dom::{Ref, Variant, WeakDom};
use std::collections::HashSet;

pub struct Local {
    /// Ready-to-send items, in an order the server accepts.
    pub items: Vec<Vec<u8>>,
    /// Things that could not be sent, for the output panel.
    pub notes: Vec<String>,
}

fn value_of(model: &Model, v: &Variant) -> Option<Value> {
    Some(match v {
        Variant::Bool(b) => Value::Bool(*b),
        Variant::Int32(i) => Value::Int(i64::from(*i)),
        Variant::Int64(i) => Value::Int(*i),
        Variant::Float32(f) => Value::Float32(*f),
        Variant::Float64(f) => Value::Float64(*f),
        Variant::String(s) => Value::String(s.clone()),
        Variant::Enum(e) => Value::Enum(*e),
        Variant::Color3(c) => Value::Color3([c.r, c.g, c.b]),
        Variant::Color3uint8 { r, g, b } => Value::Color3u8([*r, *g, *b]),
        Variant::Vector2(v) => Value::Vector2([v.x, v.y]),
        Variant::Vector3(v) => Value::Vector3([v.x, v.y, v.z]),
        Variant::CFrame(c) => Value::CFrame {
            pos: [c.position.x, c.position.y, c.position.z],
            rot: c.rotation,
        },
        Variant::Ref(r) => Value::Ref(Some(model.server_id(*r)?)),
        Variant::Unknown { type_id: 0x08, raw } => Value::Binary(raw.clone()),
        Variant::Unknown { type_id: 0x06, raw } if raw.len() == 16 => {
            Value::Shared(raw.as_slice().try_into().ok()?)
        }
        Variant::Unknown { type_id, raw } => Value::Raw {
            ty: *type_id,
            bytes: raw.clone(),
        },
        _ => return None,
    })
}

fn wire_prop(prop: &str) -> &str {
    if prop == "AttributesSerialize" {
        "AttributesReplicate"
    } else {
        prop
    }
}

/// Server id of `r`'s parent, `Some(0)` for none.
fn parent_id(model: &Model, dom: &WeakDom, r: Ref) -> Option<u64> {
    match dom.parent(r) {
        Some(p) => model.server_id(p),
        None => Some(0),
    }
}

pub fn local_items(
    s: &Schema,
    model: &mut Model,
    shadow: &WeakDom,
    dom: &WeakDom,
    next_id: &mut u64,
    sent: &mut SharedSent,
) -> Local {
    let mut out = Local {
        items: vec![],
        notes: vec![],
    };
    let live = |r: Ref| dom.get(r).is_some();

    // Deleted: mapped in the shadow, gone from the DOM. Only subtree roots.
    let gone: HashSet<Ref> = shadow
        .root_refs()
        .iter()
        .flat_map(|r| descendants(shadow, *r))
        .filter(|r| !live(*r) && model.server_id(*r).is_some())
        .collect();
    for r in &gone {
        if shadow.parent(*r).is_none_or(|p| !gone.contains(&p)) {
            out.items.push(encode::delete(model.server_id(*r).unwrap()));
        }
    }
    for r in &gone {
        model.unbind(*r);
    }

    // Created: in the DOM, not yet mapped. Parents before children.
    let mut order = Vec::new();
    for root in dom.root_refs() {
        order.extend(descendants(dom, *root));
    }
    for r in order.iter().copied() {
        if model.server_id(r).is_some() || model.ignored(r) {
            continue;
        }
        // Under something the server never got: nothing to attach it to.
        let Some(parent) = parent_id(model, dom, r) else {
            model.ignore(r);
            continue;
        };
        let inst = dom.get(r).unwrap();
        let id = *next_id;
        *next_id += 1;
        let mut props: Vec<(String, Value)> =
            vec![("Name".into(), Value::String(inst.name().to_string()))];
        let mut refs = Vec::new();
        for (k, v) in inst.properties() {
            if k == "SmoothGrid" || k == "PhysicsGrid" {
                continue; // terrain goes as its own packets (`terrain`)
            }
            match value_of(model, v) {
                Some(Value::Ref(_)) | None if matches!(v, Variant::Ref(_)) => {
                    refs.push((k.clone(), v.clone()))
                }
                Some(val) => props.push((wire_prop(k).to_string(), val)),
                None => out
                    .notes
                    .push(format!("{}.{k}: no wire form", inst.class())),
            }
        }
        match encode::create(s, id, inst.class(), parent, &props, sent) {
            Ok((bytes, skipped)) => {
                out.items.push(bytes);
                out.notes.extend(
                    skipped
                        .into_iter()
                        .filter(|(_, why)| !why.starts_with("sent as"))
                        .map(|(n, why)| format!("{}.{n}: {why}", inst.class())),
                );
                model.bind(id, r);
                for (k, v) in refs {
                    if let Some(val) = value_of(model, &v) {
                        if let Ok(it) = encode::change(s, id, inst.class(), &k, &val, sent) {
                            out.items.push(it);
                        }
                    }
                }
            }
            Err(e) => {
                out.notes.push(e);
                model.ignore(r);
            }
        }
    }

    // Changed: mapped on both sides.
    for r in order {
        let Some(id) = model.server_id(r) else {
            continue;
        };
        let (Some(new), Some(old)) = (dom.get(r), shadow.get(r)) else {
            continue;
        };
        if parent_id(model, dom, r) != parent_id(model, shadow, r) {
            if let Some(p) = parent_id(model, dom, r) {
                if let Ok(it) = encode::reparent(s, id, p) {
                    out.items.push(it);
                }
            }
        }
        let mut changed: Vec<(&str, Option<&Variant>)> = Vec::new();
        if new.name() != old.name() {
            changed.push(("Name", None));
        }
        for (k, v) in new.properties() {
            if k != "SmoothGrid" && k != "PhysicsGrid" && old.properties().get(k) != Some(v) {
                changed.push((k, Some(v)));
            }
        }
        for (k, v) in changed {
            let val = match v {
                None => Some(Value::String(new.name().to_string())),
                Some(v) => value_of(model, v),
            };
            let Some(val) = val else { continue };
            match encode::change(s, id, new.class(), wire_prop(k), &val, sent) {
                Ok(it) => out.items.push(it),
                Err(e) => out.notes.push(e),
            }
        }
    }
    out
}

fn descendants(dom: &WeakDom, root: Ref) -> Vec<Ref> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(r) = stack.pop() {
        out.push(r);
        if let Some(i) = dom.get(r) {
            stack.extend(i.children().iter().rev());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        items::{Decoder, Item},
        schema::{Class, Prop},
    };
    use rbx_dom::Variant;

    fn schema() -> Schema {
        let prop = |name: &str, ty| Prop {
            name: name.into(),
            ty,
            enum_id: None,
        };
        let part = Class {
            name: "Part".into(),
            props: vec![
                prop("Anchored", 0x09),
                prop("Name", 0x31),
                prop("Transparency", 0x0b),
            ],
            events: vec![],
        };
        let ws = Class {
            name: "Workspace".into(),
            props: vec![prop("Name", 0x31)],
            events: vec![],
        };
        let mut s = Schema {
            classes: vec![ws, part],
            ..Schema::default()
        };
        for (ci, c) in s.classes.iter().enumerate() {
            for pi in 0..c.props.len() {
                s.global_props.push((ci as u16, pi as u16));
            }
        }
        s
    }

    /// What the editor does to its DOM reaches the server as items that decode
    /// to the same creates, changes and deletes.
    #[test]
    fn local_edits_become_items() {
        let s = schema();
        let mut model = Model::new();
        let mut dom = WeakDom::new();
        let ws = dom.new_instance("Workspace", "Workspace", None);
        model.bind(1, ws);
        let shadow = dom.clone();
        let part = dom.new_instance("Part", "P", Some(ws));
        dom.set_property(part, "Anchored", Variant::Bool(true))
            .unwrap();
        let (mut next, mut sent) = (6u64 << 32 | 1, SharedSent::new());
        let local = local_items(&s, &mut model, &shadow, &dom, &mut next, &mut sent);
        assert!(local.notes.is_empty(), "{:?}", local.notes);

        let mut d = Decoder::default();
        d.schema = Some(s.clone());
        let items = d.message(&encode::frame(&local.items)).unwrap();
        let id = model.server_id(part).unwrap();
        assert!(
            matches!(&items[..], [Item::New { id: got, class, parent: Some(1), props }] if *got == id && class == "Part"
            && props.contains(&("Anchored".to_string(), Value::Bool(true))))
        );

        // A change after that, then a delete.
        let shadow = dom.clone();
        dom.set_property(part, "Transparency", Variant::Float32(0.5))
            .unwrap();
        let local = local_items(&s, &mut model, &shadow, &dom, &mut next, &mut sent);
        let items = d.message(&encode::frame(&local.items)).unwrap();
        assert!(
            matches!(&items[..], [Item::Change { prop, value: Value::Float32(f), .. }] if prop == "Transparency" && *f == 0.5)
        );

        let shadow = dom.clone();
        dom.remove(part);
        let local = local_items(&s, &mut model, &shadow, &dom, &mut next, &mut sent);
        let items = d.message(&encode::frame(&local.items)).unwrap();
        assert_eq!(items, vec![Item::Delete { id }]);
        assert!(model.server_id(part).is_none());
    }
}
