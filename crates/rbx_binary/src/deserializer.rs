//! Core deserialization logic that orchestrates binary file parsing into an in-memory DOM.
//!
//! The process reads chunks in any order, resolves references, and applies properties and
//! parent-child relationships to construct a tree of instances.

use std::collections::HashMap;

use rbx_dom::{read_columns, Instance, PropName, Ref, Variant, WeakDom};

use crate::chunk::{read_chunks, Chunk};
use crate::chunks::{inst, prnt, prop, sstr};
use crate::error::BinaryError;
use crate::header::parse_header;

// The instance name lives in a dedicated field of the DOM rather than in the
// property map, so it is redirected instead of stored twice.
const NAME_PROPERTY: &str = "Name";

/// The instances an INST chunk declares, in its order: PROP value arrays are
/// indexed positionally against this list. `None` marks a referent we refused
/// (negative id), which keeps the positions of the following ones correct.
struct Class {
    name: String,
    instances: Vec<Option<Instance>>,
}

/// Every INST chunk's class in the file's order, and which one of them each
/// class id stands for.
#[derive(Default)]
struct Classes {
    all: Vec<Class>,
    of_id: HashMap<i32, usize>,
}

/// Deserializes a Roblox binary file (.rbxm or .rbxl) into a DOM tree.
///
/// The file is split into a header and chunks. Chunks are materialized up front because
/// nothing guarantees their order: PROP chunks may precede the SSTR table whose entries they index.
/// Instances are created first, then properties applied, then parent-child relationships established.
pub fn deserialize(bytes: &[u8]) -> Result<WeakDom, BinaryError> {
    deserialize_with_names(bytes).map(|(dom, _)| dom)
}

/// [`deserialize`], and every `(class, property)` pair the file holds values
/// for. The format stores a property once per class, not per instance, so
/// this is how a caller that treats properties by name learns what the
/// place holds without visiting every instance.
pub fn deserialize_with_names(
    bytes: &[u8],
) -> Result<(WeakDom, Vec<(String, String)>), BinaryError> {
    let (_header, body) = parse_header(bytes)?;
    // Chunks are materialized up front because nothing guarantees their order:
    // a PROP chunk may precede the SSTR table whose entries it indexes.
    let chunks: Vec<Chunk> = read_chunks(body).collect::<Result<_, _>>()?;

    let mut dom = WeakDom::new();
    let mut classes = instances(&chunks)?;
    let shared = shared_strings(&chunks)?;

    let mut names = apply_properties(&chunks, &mut classes, &shared);
    for instance in classes.all.into_iter().flat_map(|c| c.instances).flatten() {
        dom.insert(instance);
    }
    apply_parents(&mut dom, &chunks)?;
    names.extend(rbx_reflection::ReflectionDatabase::shared().fill_content_ids(&mut dom));

    Ok((dom, names))
}

fn chunks_named<'a>(chunks: &'a [Chunk], name: &str) -> impl Iterator<Item = &'a Chunk> + 'a {
    let name = name.to_owned();
    chunks.iter().filter(move |chunk| chunk.name_str() == name)
}

// The instances of each class, still out of the tree: a property's values come
// in their order, so filling them in here saves a place's millions of lookups
// by referent.
fn instances(chunks: &[Chunk]) -> Result<Classes, BinaryError> {
    let mut classes = Classes::default();
    for chunk in chunks_named(chunks, "INST") {
        let parsed = inst::parse(&chunk.data)?;
        let class = parsed.class_name.as_str();
        // Instances start out named after their class; the Name property
        // overwrites it below when the file carries one.
        let instances = parsed.referents.iter().map(|&referent| {
            let referent = Ref::new(u32::try_from(referent).ok()?);
            Some(Instance::new(referent, class, class))
        });
        let instances = instances.collect();
        classes.of_id.insert(parsed.class_id, classes.all.len());
        classes.all.push(Class {
            name: parsed.class_name,
            instances,
        });
    }
    Ok(classes)
}

fn shared_strings(chunks: &[Chunk]) -> Result<Vec<rbx_dom::Blob>, BinaryError> {
    match chunks_named(chunks, "SSTR").next() {
        Some(chunk) => sstr::parse(&chunk.data),
        None => Ok(Vec::new()),
    }
}

// Property decoding is best-effort by design: a property whose class is unknown
// or whose payload we cannot walk is skipped or stored as `Variant::Unknown`,
// never turned into a hard failure of the whole file.
fn apply_properties(
    chunks: &[Chunk],
    classes: &mut Classes,
    shared: &[rbx_dom::Blob],
) -> Vec<(String, String)> {
    let mut names = Vec::new();
    // By class, its properties in the file's order.
    let mut held: Vec<Vec<prop::PropHeader>> = Vec::new();
    held.resize_with(classes.all.len(), Vec::new);
    for chunk in chunks_named(chunks, "PROP") {
        let Ok(header) = prop::parse_header(&chunk.data) else {
            continue;
        };
        let Some(&at) = classes.of_id.get(&header.class_id) else {
            continue;
        };
        names.push((classes.all[at].name.clone(), header.name.clone()));
        held[at].push(header);
    }
    for (Class { instances, .. }, held) in classes.all.iter_mut().zip(held) {
        apply_class(instances, &held, shared);
    }
    names
}

fn apply_class(
    instances: &mut [Option<Instance>],
    held: &[prop::PropHeader],
    shared: &[rbx_dom::Blob],
) {
    let count = instances.len();
    // The last of a name is the one that counts, and `Name` isn't a
    // property here.
    let last: HashMap<PropName, usize> = (held.iter().enumerate())
        .filter(|(_, header)| header.name != NAME_PROPERTY)
        .map(|(at, header)| (header.name.as_str().into(), at))
        .collect();
    let (made, left) = read_columns(count, last.keys().copied().collect(), |name| {
        let header = &held[last[&name]];
        // Whole, or it is filled in below for those it has a value for.
        prop::decode(header, count, shared).into_iter().collect()
    });
    for (instance, properties) in instances.iter_mut().zip(made) {
        if let Some(instance) = instance {
            *instance.properties_mut() = properties;
        }
    }
    for header in held {
        let key = PropName::from(header.name.as_str());
        if header.name != NAME_PROPERTY && !left.contains(&key) {
            continue;
        }
        let values = prop::decode(header, count, shared);
        for (instance, value) in instances.iter_mut().zip(values) {
            let (Some(instance), Some(value)) = (instance, value) else {
                continue;
            };
            match (header.name.as_str(), value) {
                (NAME_PROPERTY, Variant::String(name)) => instance.set_name(name),
                (_, value) => {
                    instance.properties_mut().insert(key, value);
                }
            }
        }
    }
}

fn apply_parents(dom: &mut WeakDom, chunks: &[Chunk]) -> Result<(), BinaryError> {
    let mut links = Vec::new();
    for chunk in chunks_named(chunks, "PRNT") {
        for link in prnt::parse(&chunk.data)? {
            let Some(child) = u32::try_from(link.child).ok().map(Ref::new) else {
                continue;
            };
            if dom.get(child).is_none() {
                continue;
            }

            // A dangling parent is treated like no parent at all: keeping the
            // child at the root is better than dropping it from the tree.
            let parent = if link.parent == prnt::NO_PARENT {
                None
            } else {
                u32::try_from(link.parent)
                    .ok()
                    .map(Ref::new)
                    .filter(|parent| dom.get(*parent).is_some())
            };

            links.push((child, parent));
        }
    }
    dom.set_parents(&links);

    Ok(())
}
