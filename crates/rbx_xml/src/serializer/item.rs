use std::collections::BTreeMap;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use md5::{Digest, Md5};
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::value;
use super::writer::Writer;
use crate::attr_refs;
use crate::error::XmlError;

/// The binary type id of Terrain's `VoxelGridAssetContentMap`.
const CONTENT_MAP_TYPE_ID: u8 = 0x23;
const WORLD_PIVOT: &str = "WorldPivot";
const WORLD_PIVOT_DATA: &str = "WorldPivotData";

/// Properties Studio types as NetworkAssetRef (the same list as `rbx_binary`'s
/// writer): a SharedString it only accepts as a `<NetAssetRef>` element. A
/// union's `SolidMeshHolder` holds its whole CSG geometry.
const NET_ASSET_REF_PROPERTIES: &[&str] = &["SolidMeshHolder"];

pub(super) fn write_item<'a>(
    writer: &mut Writer,
    dom: &'a WeakDom,
    this: Ref,
    shared: &mut BTreeMap<String, &'a [u8]>,
    fill_contents: bool,
) -> Result<(), XmlError> {
    // `this` always comes from `dom`'s own `root_refs`/`children`, so it is
    // always present; a missing entry would mean `WeakDom`'s own tree invariant
    // (every referent in `children`/`root_refs` has a matching instance) broke.
    let instance = dom
        .get(this)
        .expect("WeakDom tree invariant: referent listed as a child/root must exist");

    writer.open(
        "Item",
        &[("class", instance.class()), ("referent", &referent(this))],
    );

    writer.open("Properties", &[]);
    // The DOM keeps the instance name in its own field rather than the property
    // map (see `deserializer`'s `NAME_PROPERTY` redirect), so it is written back
    // as an ordinary `string` property here to match.
    value::string_property(writer, instance.name());
    let db = ReflectionDatabase::shared();
    let edited_pivot = matches!(
        instance.properties().get(WORLD_PIVOT),
        Some(Variant::CFrame(_))
    );
    for (name, prop_value) in instance.properties() {
        // `WorldPivot` itself never saves (`CanSave` false in the API dump):
        // Studio reads a model's pivot from `WorldPivotData`, so an edit made
        // here is written there.
        if name == WORLD_PIVOT_DATA && edited_pivot {
            continue;
        }
        if let (WORLD_PIVOT, Variant::CFrame(frame)) = (name.as_str(), prop_value) {
            let saved = db.saved_type(instance.class(), WORLD_PIVOT_DATA);
            let pivot = Variant::OptionalCFrame(Some(*frame));
            value::encode(writer, WORLD_PIVOT_DATA, &pivot, saved)?;
            continue;
        }
        let name = name.as_str();
        let saved = db.saved_type(instance.class(), name);
        // One property under two names is written once, as Studio does: a
        // ContentId goes as the `Content` twin held next to it.
        if matches!(prop_value, Variant::String(_) | Variant::Content(_))
            && db
                .saved_twin(instance.class(), name)
                .is_some_and(|twin| instance.properties().contains_key(twin.as_str()))
        {
            continue;
        }
        // The two can disagree: the one written is the one Studio would take.
        if let Some(agreed) = db.agreed_twin_value(instance, name, prop_value) {
            value::encode(writer, name, &agreed, saved)?;
            continue;
        }
        if let Some((blob, refs)) = attr_refs::split(name, prop_value) {
            value::encode(writer, name, &blob, saved)?;
            // One whose target is not in the file has nothing to name.
            for (name, target) in refs.into_iter().filter(|(_, to)| dom.in_tree(*to)) {
                value::encode(writer, &name, &Variant::Ref(target), None)?;
            }
            continue;
        }
        let net_asset_ref = NET_ASSET_REF_PROPERTIES.contains(&name);
        match prop_value {
            Variant::Unknown { type_id: 0x1C, raw } => {
                let key = STANDARD.encode(Md5::digest(raw));
                let tag = if net_asset_ref {
                    "NetAssetRef"
                } else {
                    "SharedString"
                };
                writer.leaf(tag, &[("name", name)], &key);
                shared.insert(key, raw);
            }
            // The legacy always-empty String shape of a NetAssetRef property,
            // which Studio refuses to convert; its own save has none.
            _ if net_asset_ref => {}
            // Terrain's `VoxelGridAssetContentMap`, which every place Studio
            // 0.744 saves carries, is a binary-only kind with no XML tag we
            // know, and refusing it would fail every such save. Studio opens
            // the place without it and writes it back itself. Any other
            // unknown kind still refuses (see `value::encode`).
            Variant::Unknown {
                type_id: CONTENT_MAP_TYPE_ID,
                ..
            } => {}
            _ => value::encode(writer, name, prop_value, saved)?,
        }
    }
    if fill_contents {
        write_unheld_contents(writer, db, instance)?;
    }
    writer.close("Properties");

    for &child in instance.children() {
        write_item(writer, dom, child, shared, fill_contents)?;
    }

    writer.close("Item");
    Ok(())
}

/// Every Content property `instance`'s class saves that it doesn't hold, as
/// what a fresh one holds there: Studio writes them all, set or not. Not
/// next to a ContentId twin the instance holds, though: that already
/// carries the value, and Studio refuses a file whose twins disagree.
fn write_unheld_contents(
    writer: &mut Writer,
    db: &ReflectionDatabase,
    instance: &rbx_dom::Instance,
) -> Result<(), XmlError> {
    let class = instance.class();
    let held = instance.properties();
    let twins: Vec<String> = held
        .keys()
        .filter(|name| db.is_content_id(class, name))
        .filter_map(|name| db.content_twin(class, name))
        .collect();
    for (name, fresh) in db.saved_contents(class) {
        if !held.contains_key(name) && !twins.iter().any(|twin| twin == name) {
            value::encode(writer, name, &Variant::Content(fresh), Some("Content"))?;
        }
    }
    Ok(())
}

/// Formats a `Ref` as the referent string this serializer's `Item`s and `Ref`/
/// `Content` properties use; shared with `serializer::value` so both sides agree.
pub(crate) fn referent(r: Ref) -> String {
    format!("RBX{}", r.value())
}
