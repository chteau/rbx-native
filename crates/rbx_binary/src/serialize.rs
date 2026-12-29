//! Binary format serialization: the encode counterpart of the whole `deserialize` pipeline.
//!
//! Entry point: [`serialize`]. Builds a class/referent layout from the DOM, then writes
//! the header and chunks the reader expects: SSTR, one INST+PROP group per class,
//! PRNT, END.

mod chunk;
mod inst;
mod plan;
mod prnt;
mod prop;
mod sstr;
mod writer;

use std::collections::{BTreeSet, HashMap};

use rbx_dom::twin::{twin_shaped, twin_uri};
use rbx_dom::{Content, Ref, Variant, WeakDom};
use thiserror::Error;

use plan::Plan;
use sstr::{SharedStringTable, SHARED_STRING_TYPE_ID};
use writer::Writer;

const MAGIC: &[u8; 8] = b"<roblox!";
const SIGNATURE: [u8; 6] = [0x89, 0xFF, 0x0D, 0x0A, 0x1A, 0x0A];

// The DOM stores the instance name in a dedicated field rather than the property
// map; the wire format has no such distinction, so it is written back as an
// ordinary String property on every class, same as `deserializer` reads it.
const NAME_PROPERTY: &str = "Name";

/// Errors that can occur while turning a DOM into a binary file.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum SerializeError {
    /// No encoder is registered for this `Variant` kind or wire type id.
    #[error("no binary encoder for the `{0}` property kind")]
    Unsupported(&'static str),

    /// A property has a value on some instances of a class but not others, which the
    /// binary format can only express for `Ref` properties (via the null referent).
    #[error(
        "{class}.{property} is missing a value on some instances of the class but not \
         others, which the binary format cannot express for this property type"
    )]
    InconsistentProperty { class: String, property: String },

    /// Instances of the same class disagree on the `Variant` shape of one property.
    #[error("{class}.{property} mixes incompatible value shapes across instances")]
    TypeMismatch { class: String, property: String },

    /// `Variant::Unknown` blobs of different byte lengths across a class's instances:
    /// the reader's generic fallback can only split a payload into equal-size slices.
    #[error(
        "{class}.{property} carries Unknown blobs of different byte lengths, which the \
         reader's generic fallback cannot losslessly split back apart"
    )]
    VariableLengthUnknown { class: String, property: String },
}

impl SerializeError {
    pub(crate) fn missing(class: &str, property: &str) -> Self {
        SerializeError::InconsistentProperty {
            class: class.to_owned(),
            property: property.to_owned(),
        }
    }

    pub(crate) fn mismatch(class: &str, property: &str) -> Self {
        SerializeError::TypeMismatch {
            class: class.to_owned(),
            property: property.to_owned(),
        }
    }
}

/// Serializes a DOM tree into a Roblox binary file (.rbxm or .rbxl layout).
///
/// The output is a fresh encoding, not a byte-for-byte replica of any file the DOM
/// might have been read from: referents are reused from the DOM's own `Ref` values,
/// but class ids, chunk order and property order are assigned deterministically here.
/// `deserialize(&serialize(&dom)?)` reconstructs an equivalent tree.
///
/// A property some instances of a class hold and others don't is written
/// with a neutral value for the others, see [`serialize_with_defaults`],
/// which a caller that knows each class's defaults should use instead.
pub fn serialize(dom: &WeakDom) -> Result<Vec<u8>, SerializeError> {
    serialize_with_defaults(dom, |_, _| None)
}

/// [`serialize`], with `default(class, property)` answering what an
/// instance of `class` that holds no `property` has: the binary format
/// stores one value per instance for every property any instance of the
/// class holds, and whatever fills the gap is what Studio loads. The class
/// default is the only honest fill, a zero turns a pasted part's
/// `archivable` column into `false` for every other part, and Studio drops
/// non-archivable instances from its next save. A property the lookup
/// cannot answer for falls back to the neutral value.
pub fn serialize_with_defaults(
    dom: &WeakDom,
    default: impl Fn(&str, &str) -> Option<Variant>,
) -> Result<Vec<u8>, SerializeError> {
    let plan = plan::build(dom);
    let ids = file_ids(dom, &plan);
    let ids = ids.as_ref();
    // Built in a pass of its own, before any PROP chunk is written: the table is
    // deduplicated across the *whole file*, so every group's content must be seen
    // before the first index referencing it can be assigned.
    let table = build_shared_string_table(dom, &plan, ids, &default);

    let mut out = Vec::with_capacity(4096);
    out.extend_from_slice(&file_header(&plan));
    out.extend(chunk::write_chunk(b"SSTR", &table.write()));

    // Every INST before any PROP, as Studio writes them: Studio resolves an
    // `Instance` attribute (`AttributesSerialize` type `0x25`) as it reads the
    // PROP chunk, and a target whose INST chunk has not been read yet stays an
    // unresolved `InstanceHandle` for good.
    for class in &plan.classes {
        out.extend(chunk::write_chunk(b"INST", &inst::write(class, ids)));
    }
    for class in &plan.classes {
        for name in property_names(dom, class) {
            let values = collect_values(dom, class, &name, ids, &default);
            // Every instance this one pointed at is gone (a place whose only
            // `CurrentCamera` was removed): nothing is left to say, not even
            // which type it was.
            if values.iter().all(Option::is_none) {
                continue;
            }
            let (type_id, payload) = prop::encode(&class.class_name, &name, &values, &table)?;
            out.extend(chunk::write_chunk(
                b"PROP",
                &prop_header(class.class_id, &name, type_id, &payload),
            ));
        }
    }

    out.extend(chunk::write_chunk(b"PRNT", &prnt::write(&plan, ids)));
    out.extend(chunk::write_end());

    Ok(out)
}

/// What the file calls each instance, by its referent in the DOM: `0..count`
/// in file order. `None` when they are numbered like that already. Studio
/// refuses a file whose referent is not below the header's instance count
/// ("Invalid id 415/404"), and a DOM that has had instances removed holds
/// exactly such gaps. A reference to an instance that is not in the tree is
/// dropped, as it would be written as null anyway. An `Instance` attribute has
/// no null to write: one naming a destroyed instance needs this even when the
/// numbering has no gap, so its entry goes instead of an id the file does not
/// hold.
///
/// Applied as each column is written: a renumbered copy of the DOM would take
/// as much memory again as the place.
pub(crate) type FileIds = HashMap<Ref, Ref>;

fn file_ids(dom: &WeakDom, plan: &Plan) -> Option<FileIds> {
    let order = &plan.order;
    let attribute_refs_exist = |referent: Ref| {
        let blob = dom
            .get(referent)
            .and_then(|i| i.properties().get("AttributesSerialize"));
        rbx_dom::attributes::refs(blob).all(|target| (target.value() as usize) < order.len())
    };
    if order.iter().enumerate().all(|(index, &referent)| {
        referent.value() as usize == index && attribute_refs_exist(referent)
    }) {
        return None;
    }
    Some(
        order
            .iter()
            .enumerate()
            .map(|(index, &referent)| (referent, Ref::new(index as u32)))
            .collect(),
    )
}

/// The number written for `referent`, one of the plan's own.
pub(crate) fn file_id(ids: Option<&FileIds>, referent: Ref) -> i32 {
    ids.and_then(|ids| ids.get(&referent))
        .unwrap_or(&referent)
        .value() as i32
}

/// `values` as the file names the instances they point at.
fn renumber(ids: &FileIds, name: &str, values: &mut [Option<Variant>]) {
    for value in values {
        let renamed = match value {
            Some(Variant::Ref(r)) => ids.get(r).map(|&r| Variant::Ref(r)),
            Some(Variant::Content(Content::Object(r))) => {
                ids.get(r).map(|&r| Variant::Content(Content::Object(r)))
            }
            Some(blob) if name == "AttributesSerialize" => {
                match rbx_dom::attributes::remap_refs(blob, |r| ids.get(&r).copied()) {
                    Some(blob) => Some(blob),
                    None => continue,
                }
            }
            _ => continue,
        };
        *value = renamed;
    }
}

fn build_shared_string_table(
    dom: &WeakDom,
    plan: &Plan,
    ids: Option<&FileIds>,
    default: &impl Fn(&str, &str) -> Option<Variant>,
) -> SharedStringTable {
    let mut table = SharedStringTable::new();
    for class in &plan.classes {
        for name in property_names(dom, class) {
            let values = collect_values(dom, class, &name, ids, default);
            sstr::collect_group(&mut table, &values);
        }
    }
    table
}

fn file_header(plan: &Plan) -> [u8; 32] {
    let mut header = [0u8; 32];
    header[0..8].copy_from_slice(MAGIC);
    header[8..14].copy_from_slice(&SIGNATURE);
    header[14..16].copy_from_slice(&0u16.to_le_bytes());
    header[16..20].copy_from_slice(&(plan.classes.len() as i32).to_le_bytes());
    header[20..24].copy_from_slice(&(plan.order.len() as i32).to_le_bytes());
    header
}

fn prop_header(class_id: i32, name: &str, type_id: u8, payload: &[u8]) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.i32(class_id);
    writer.sized_name(name);
    writer.u8(type_id);
    writer.bytes(payload);
    writer.into_bytes()
}

// Alphabetical union of every property key set on any instance of `class`, plus the
// synthetic "Name" property every class carries.
const WORLD_PIVOT: &str = "WorldPivot";
const WORLD_PIVOT_DATA: &str = "WorldPivotData";

fn property_names(dom: &WeakDom, class: &plan::ClassPlan) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = class
        .referents
        .iter()
        .filter_map(|&referent| dom.get(referent))
        .flat_map(|instance| instance.properties().keys())
        .map(|name| name.to_string())
        .collect();
    names.retain(|name| {
        !is_legacy_brick_color(dom, class, name)
            && !has_no_wire_type(dom, class, name)
            && !is_legacy_net_asset_ref(dom, class, name)
    });
    // One property under two names is written once, as Studio does. An
    // instance that holds only the ContentId is in the `Content` column too
    // (see `agree_with_twins`).
    let db = rbx_reflection::ReflectionDatabase::shared();
    let twice: Vec<String> = names
        .iter()
        .filter(|name| {
            db.saved_twin(&class.class_name, name)
                .is_some_and(|twin| names.contains(&twin))
        })
        .cloned()
        .collect();
    for name in twice {
        names.remove(&name);
    }
    // `WorldPivot` itself never saves (`CanSave` false in the API dump):
    // Studio reads a model's pivot from `WorldPivotData`, so an edit made
    // here is written there (see `collect_values`).
    if names.remove(WORLD_PIVOT) {
        names.insert(WORLD_PIVOT_DATA.to_owned());
    }
    names.insert(NAME_PROPERTY.to_owned());
    names
}

/// Properties current Studio types as NetworkAssetRef, saved as SharedString
/// (0x1C) columns (`NetAssetRef` in XML). A union's `SolidMeshHolder` is its
/// whole CSG geometry (its `MeshData2` stays empty), so it must survive a
/// re-save byte for byte. Old places carry it as an always-empty String column
/// instead, and current Studio refuses such a file ("Unexpected format 1
/// (expected 28) << NetworkAssetRef"); a column with no SharedString value is
/// that legacy shape and is left out.
const NET_ASSET_REF_PROPERTIES: &[&str] = &["SolidMeshHolder"];

fn is_legacy_net_asset_ref(dom: &WeakDom, class: &plan::ClassPlan, name: &str) -> bool {
    NET_ASSET_REF_PROPERTIES.contains(&name)
        && !class.referents.iter().any(|&referent| {
            dom.get(referent).is_some_and(|i| {
                matches!(
                    i.properties().get(name),
                    Some(Variant::Unknown {
                        type_id: SHARED_STRING_TYPE_ID,
                        ..
                    })
                )
            })
        })
}

// The type id `rbx_xml` tags a property with when its XML element names a
// type that has no binary counterpart (and an unresolved SharedString key).
// No binary type 0xFF exists, so writing it makes a file Studio cannot read.
// Studio itself drops an unknown XML element on load, so its next save has
// no such property either; leaving the column out matches that.
const NO_WIRE_TYPE: u8 = 0xFF;

fn has_no_wire_type(dom: &WeakDom, class: &plan::ClassPlan, name: &str) -> bool {
    class.referents.iter().any(|&referent| {
        dom.get(referent).is_some_and(|i| {
            matches!(
                i.properties().get(name),
                Some(Variant::Unknown {
                    type_id: NO_WIRE_TYPE,
                    ..
                })
            )
        })
    })
}

// An old model saved `BasePart.BrickColor` (and the GUI and `BodyColors`
// BrickColors) as `<int>`, which reads back as an Int32. Studio never saves
// these (the API dump's `CanSave` is false; the Color3 twin is what it
// writes), and current Studio refuses the whole file when one arrives as an
// Int32 column ("Unexpected format 3 (expected 11) << BrickColor"). So such a
// column is left out, as Studio's own save would.
fn is_legacy_brick_color(dom: &WeakDom, class: &plan::ClassPlan, name: &str) -> bool {
    let load_only = rbx_reflection::ReflectionDatabase::shared()
        .resolve_property(&class.class_name, name)
        .is_some_and(|p| p.value_type == "BrickColor" && !p.can_save);
    load_only
        && class.referents.iter().any(|&referent| {
            dom.get(referent)
                .is_some_and(|i| matches!(i.properties().get(name), Some(Variant::Int32(_))))
        })
}

fn collect_values(
    dom: &WeakDom,
    class: &plan::ClassPlan,
    name: &str,
    ids: Option<&FileIds>,
    default: &impl Fn(&str, &str) -> Option<Variant>,
) -> Vec<Option<Variant>> {
    let mut values: Vec<Option<Variant>> = class
        .referents
        .iter()
        .map(|&referent| {
            let instance = dom.get(referent)?;
            if name == NAME_PROPERTY {
                Some(Variant::String(instance.name().to_owned()))
            } else if let (WORLD_PIVOT_DATA, Some(Variant::CFrame(frame))) =
                (name, instance.properties().get(WORLD_PIVOT))
            {
                Some(Variant::OptionalCFrame(Some(*frame)))
            } else {
                instance.properties().get(name).cloned()
            }
        })
        .collect();
    agree_with_twins(dom, class, name, &mut values);
    unify_content_ids(&class.class_name, name, &mut values);
    prop::null_dangling_objects(dom, &mut values);
    if let Some(ids) = ids {
        renumber(ids, name, &mut values);
    }
    if values.iter().any(Option::is_none) {
        fill_missing(&mut values, default(&class.class_name, name));
    }
    values
}

// A ContentId and its `Content` twin (`TextureID`, `TextureContent`) are one
// property, written as the `Content` one. Where an instance's two disagree it
// gets the value `rbx_dom::twin::agreed_uri` picks, and where it holds only the
// ContentId (made by a script, next to others read from a file) it gets that.
fn agree_with_twins(
    dom: &WeakDom,
    class: &plan::ClassPlan,
    name: &str,
    values: &mut [Option<Variant>],
) {
    let Some(pair) =
        rbx_reflection::ReflectionDatabase::shared().twin_pair(&class.class_name, name)
    else {
        return;
    };
    for (value, &referent) in values.iter_mut().zip(&class.referents) {
        let held = dom
            .get(referent)
            .and_then(|instance| instance.properties().get(pair.twin.as_str()));
        if let (Some(current), Some(held)) = (value.as_ref(), held) {
            if let Some(agreed) = pair.agreed(current, held) {
                *value = Some(agreed);
            }
        } else if let (None, false, Some(uri)) =
            (value.as_ref(), pair.is_id(), held.and_then(twin_uri))
        {
            *value = Some(twin_shaped(&Variant::Content(Content::None), uri));
        }
    }
}

// A file stores a legacy ContentId property (`Decal.Texture`, `MeshPart.MeshId`)
// as a String column, while a script or a Properties edit sets it as a
// `Content`. Either way it is written the way Roblox saves it: a `None` or
// `Uri` content becomes its URI (empty for none), the text a ContentId holds.
// That applies to a property the API dump types as a ContentId, and to any
// other column that already holds a String next to a `Content`, which can only
// be one property in two shapes. An `Object` content has no String spelling,
// so it is left as is and still errors as a mismatch.
fn unify_content_ids(class: &str, name: &str, values: &mut [Option<Variant>]) {
    use rbx_dom::Content;

    let holds_string = values.iter().any(|v| matches!(v, Some(Variant::String(_))));
    if !holds_string && !rbx_reflection::ReflectionDatabase::shared().is_content_id(class, name) {
        return;
    }
    for value in values.iter_mut() {
        let uri = match value {
            Some(Variant::Content(Content::None)) => String::new(),
            Some(Variant::Content(Content::Uri(uri))) => std::mem::take(uri),
            _ => continue,
        };
        *value = Some(Variant::String(uri));
    }
}

// A script that sets only some properties on a freshly created instance (e.g.
// `Instance.new("Part", workspace)`) leaves the rest absent, while a file-loaded
// instance of the same class carries all of them; the binary format needs one
// value per instance in a PROP chunk regardless. The gap is filled with
// `default`, the class default, where it has the column's own type, and
// otherwise with the type's neutral value. Kinds with neither (sequences,
// `Font`, `Unknown` blobs, and anything else not matched below) are left as
// `None`, which `prop::encode`'s `map_dense` still rejects with
// `InconsistentProperty`.
//
// `Ref` is deliberately not filled here even though it has a "null" value: the
// existing per-instance encoder already writes `None` as the null referent
// (-1) without erroring, so there is nothing missing to fix for that kind.
fn fill_missing(values: &mut [Option<Variant>], default: Option<Variant>) {
    let Some(sample) = values.iter().flatten().next() else {
        return;
    };
    let same_type =
        |value: &Variant| std::mem::discriminant(value) == std::mem::discriminant(sample);
    let Some(neutral) = default.filter(same_type).or_else(|| neutral_for(sample)) else {
        return;
    };
    for value in values.iter_mut() {
        if value.is_none() {
            *value = Some(neutral.clone());
        }
    }
}

/// The type-appropriate "nothing set" value for a property, used to fill
/// instances that never had it assigned. `None` means the kind has no obvious
/// neutral value, so a missing instance is left missing (and still errors).
fn neutral_for(sample: &Variant) -> Option<Variant> {
    use rbx_dom::{CFrameData, Color3Data, Content, UDim, UDim2, UniqueId, Vector3Data};

    match sample {
        Variant::Bool(_) => Some(Variant::Bool(false)),
        Variant::Int32(_) => Some(Variant::Int32(0)),
        Variant::Int64(_) => Some(Variant::Int64(0)),
        Variant::Float32(_) => Some(Variant::Float32(0.0)),
        Variant::Float64(_) => Some(Variant::Float64(0.0)),
        Variant::String(_) => Some(Variant::String(String::new())),
        // A String or SharedString kept as raw bytes (what a non-UTF-8 String
        // and every SharedString read back as): empty bytes, the same empty
        // value. Other unknown wire types have no known empty encoding.
        Variant::Unknown { type_id, .. } if matches!(*type_id, 0x01 | 0x1C) => {
            Some(Variant::Unknown {
                type_id: *type_id,
                raw: Default::default(),
            })
        }
        Variant::Vector3(_) => Some(Variant::Vector3(Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        })),
        Variant::Color3(_) => Some(Variant::Color3(Color3Data {
            r: 0.0,
            g: 0.0,
            b: 0.0,
        })),
        // Byte-packed sibling of `Color3`: same neutral, black.
        Variant::Color3uint8 { .. } => Some(Variant::Color3uint8 { r: 0, g: 0, b: 0 }),
        Variant::CFrame(_) => Some(Variant::CFrame(CFrameData {
            position: Vector3Data {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        })),
        Variant::UDim(_) => Some(Variant::UDim(UDim {
            scale: 0.0,
            offset: 0,
        })),
        Variant::UDim2(_) => Some(Variant::UDim2(UDim2 {
            x: UDim {
                scale: 0.0,
                offset: 0,
            },
            y: UDim {
                scale: 0.0,
                offset: 0,
            },
        })),
        Variant::Enum(_) => Some(Variant::Enum(0)),
        // Old asset files (a hat's `Handle`) still save a part's legacy
        // `BrickColor`; parts made since carry only `Color`, which is what
        // the engine reads. Roblox's default brick colour, Medium stone grey.
        Variant::BrickColor(_) => Some(Variant::BrickColor(rbx_dom::DEFAULT_BRICK_COLOR)),
        Variant::Content(_) => Some(Variant::Content(Content::None)),
        // A bitset of engine capabilities, same shape as an enum ordinal: 0 means
        // none granted, which is what an instance with no value implies anyway.
        Variant::SecurityCapabilities(_) => Some(Variant::SecurityCapabilities(0)),
        // `Default` is exactly what "no custom physical properties were ever set"
        // means for a fresh instance.
        Variant::PhysicalProperties(_) => Some(Variant::PhysicalProperties(
            rbx_dom::PhysicalProperties::Default,
        )),
        // All-zero is what the format itself already uses for an unset id: the
        // real fixture's `HistoryId` (a `UniqueId`) is all-zero on every instance
        // that never went through a save session (see
        // `test_place_history_ids_are_all_blank` in `rbx_binary`'s integration
        // tests), so it is not a value this crate invents.
        Variant::UniqueId(_) => Some(Variant::UniqueId(UniqueId {
            index: 0,
            time: 0,
            random: 0,
        })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deserialize;

    #[test]
    fn referents_are_renumbered_below_the_instance_count_after_a_removal() {
        let mut dom = WeakDom::new();
        let root = dom.new_instance("Folder", "Root", None);
        let gone = dom.new_instance("Part", "Gone", Some(root));
        let kept = dom.new_instance("Part", "Kept", Some(root));
        let pointer = dom.new_instance("ObjectValue", "Pointer", Some(root));
        dom.set_property(pointer, "Value", Variant::Ref(kept))
            .unwrap();
        dom.remove(gone);

        let bytes = serialize(&dom).unwrap();
        let back = deserialize(&bytes).unwrap();
        let ids: Vec<u32> = back
            .root_refs()
            .iter()
            .flat_map(|&r| {
                std::iter::once(r).chain(back.get(r).unwrap().children().iter().copied())
            })
            .map(|r| r.value())
            .collect();
        assert!(ids.iter().all(|&id| (id as usize) < 3), "{ids:?}");
        let pointer = back
            .get(back.get(back.root_refs()[0]).unwrap().children()[1])
            .unwrap();
        let Some(Variant::Ref(target)) = pointer.properties().get("Value") else {
            panic!("Value lost");
        };
        assert_eq!(back.get(*target).unwrap().name(), "Kept");
    }

    /// `B` is the last instance made, so without it the numbering has no
    /// gap and only the attribute says the file needs rewriting.
    #[test]
    fn an_instance_attribute_is_saved_until_its_target_is_gone() {
        use rbx_dom::attributes;

        let mut dom = WeakDom::new();
        let a = dom.new_instance("Part", "A", None);
        let b = dom.new_instance("Part", "B", None);
        let blob = attributes::set_attribute(None, "Target", Some(&Variant::Ref(b)), None);
        let blob =
            attributes::set_attribute(blob.as_ref(), "Speed", Some(&Variant::Float64(2.0)), None);
        dom.set_property(a, "AttributesSerialize", blob.unwrap())
            .unwrap();
        let saved = |dom: &WeakDom| {
            let back = deserialize(&serialize(dom).unwrap()).unwrap();
            let read = back.get(back.root_refs()[0]).unwrap().attributes();
            let target = match read.get("Target") {
                Some(Variant::Ref(r)) => Some(back.get(*r).unwrap().name().to_owned()),
                _ => None,
            };
            (read["Speed"].clone(), target)
        };

        assert_eq!(saved(&dom), (Variant::Float64(2.0), Some("B".to_owned())));
        dom.remove(b);
        assert_eq!(saved(&dom), (Variant::Float64(2.0), None));
    }

    #[test]
    fn a_value_one_instance_lacks_is_filled_with_the_given_default() {
        let mut dom = WeakDom::new();
        let stored = dom.new_instance("Part", "Stored", None);
        let bare = dom.new_instance("Part", "Bare", None);
        dom.set_property(stored, "CanCollide", Variant::Bool(false))
            .unwrap();
        // A default of the wrong type is no default at all.
        dom.set_property(stored, "Transparency", Variant::Float32(0.5))
            .unwrap();

        let bytes = serialize_with_defaults(&dom, |class, property| match (class, property) {
            ("Part", "CanCollide") => Some(Variant::Bool(true)),
            ("Part", "Transparency") => Some(Variant::String("nope".into())),
            _ => None,
        })
        .unwrap();
        let reloaded = deserialize(&bytes).unwrap();

        let bare = reloaded.get(bare).unwrap().properties();
        assert_eq!(bare.get("CanCollide"), Some(&Variant::Bool(true)));
        assert_eq!(bare.get("Transparency"), Some(&Variant::Float32(0.0)));
    }

    #[test]
    fn header_round_trips_through_the_parser() {
        let mut dom = WeakDom::new();
        dom.new_instance("Folder", "A", None);
        dom.new_instance("Part", "B", None);

        let bytes = serialize(&dom).unwrap();
        let (header, _) = crate::parse_header(&bytes).unwrap();

        assert_eq!(header.num_types, 2);
        assert_eq!(header.num_instances, 2);
    }

    #[test]
    fn an_empty_dom_serializes_and_deserializes_to_an_empty_dom() {
        let dom = WeakDom::new();
        let bytes = serialize(&dom).unwrap();
        let round_tripped = deserialize(&bytes).unwrap();

        assert!(round_tripped.root_refs().is_empty());
    }

    #[test]
    fn a_single_instance_round_trips_its_name_and_class() {
        let mut dom = WeakDom::new();
        let referent = dom.new_instance("Part", "MyPart", None);

        let bytes = serialize(&dom).unwrap();
        let round_tripped = deserialize(&bytes).unwrap();

        let instance = round_tripped.get(Ref::new(referent.value())).unwrap();
        assert_eq!(instance.class(), "Part");
        assert_eq!(instance.name(), "MyPart");
    }

    #[test]
    fn a_legacy_string_solid_mesh_holder_is_not_written() {
        // marked.rbxl's unions carry an empty String `SolidMeshHolder`, and current
        // Studio refuses that column ("Unexpected format 1 (expected 28)").
        let mut dom = WeakDom::new();
        let union = dom.new_instance("UnionOperation", "Rock", None);
        dom.set_property(union, "SolidMeshHolder", Variant::String(String::new()))
            .unwrap();
        dom.set_property(union, "Anchored", Variant::Bool(true))
            .unwrap();

        let round_tripped = deserialize(&serialize(&dom).unwrap()).unwrap();

        let props = round_tripped
            .get(Ref::new(union.value()))
            .unwrap()
            .properties();
        assert!(!props.contains_key("SolidMeshHolder"));
        assert_eq!(props.get("Anchored"), Some(&Variant::Bool(true)));
    }

    #[test]
    fn a_shared_string_solid_mesh_holder_keeps_its_geometry() {
        // Current Studio keeps a union's geometry here. A legacy String sibling in
        // the same column goes out as an empty SharedString beside it.
        let geometry = Variant::Unknown {
            type_id: SHARED_STRING_TYPE_ID,
            raw: vec![0xC5, 0x00, 0xFF, 0x10].into(),
        };
        let mut dom = WeakDom::new();
        let new = dom.new_instance("UnionOperation", "New", None);
        let old = dom.new_instance("UnionOperation", "Old", None);
        dom.set_property(new, "SolidMeshHolder", geometry.clone())
            .unwrap();
        dom.set_property(old, "SolidMeshHolder", Variant::String(String::new()))
            .unwrap();

        let round_tripped = deserialize(&serialize(&dom).unwrap()).unwrap();
        let holder = |r: Ref| round_tripped.get(r).unwrap().properties()["SolidMeshHolder"].clone();

        assert_eq!(holder(new), geometry);
        assert_eq!(
            holder(old),
            Variant::Unknown {
                type_id: SHARED_STRING_TYPE_ID,
                raw: Default::default()
            }
        );
    }

    #[test]
    fn a_property_missing_on_some_instances_is_filled_with_its_neutral_value() {
        // Simulates a file-loaded Part (several properties set) alongside a bare
        // `Instance.new("Part", workspace)` (none set): the binary format needs a
        // value on every instance, so the missing ones must be filled rather than
        // rejected.
        let mut dom = WeakDom::new();
        let loaded = dom.new_instance("Part", "Loaded", None);
        dom.set_property(loaded, "Transparency", Variant::Float32(0.5))
            .unwrap();
        dom.set_property(loaded, "Anchored", Variant::Bool(true))
            .unwrap();
        let bare = dom.new_instance("Part", "Bare", None);

        let bytes = serialize(&dom).unwrap();
        let round_tripped = deserialize(&bytes).unwrap();

        let bare = round_tripped
            .get(Ref::new(bare.value()))
            .expect("the bare instance round-trips");
        assert_eq!(
            bare.properties().get("Transparency"),
            Some(&Variant::Float32(0.0))
        );
        assert_eq!(
            bare.properties().get("Anchored"),
            Some(&Variant::Bool(false))
        );
    }

    #[test]
    fn a_legacy_int_brick_color_is_left_out_as_studio_would() {
        let mut dom = WeakDom::new();
        let hat = dom.new_instance("Part", "Handle", None);
        dom.set_property(hat, "BrickColor", Variant::Int32(194))
            .unwrap();
        let team = dom.new_instance("SpawnLocation", "Spawn", None);
        dom.set_property(team, "TeamColor", Variant::BrickColor(23))
            .unwrap();
        dom.new_instance("Part", "Baseplate", None);

        let round_tripped = deserialize(&serialize(&dom).unwrap()).unwrap();

        let hat = round_tripped.get(Ref::new(hat.value())).unwrap();
        assert_eq!(hat.properties().get("BrickColor"), None);
        let team = round_tripped.get(Ref::new(team.value())).unwrap();
        assert_eq!(
            team.properties().get("TeamColor"),
            Some(&Variant::BrickColor(23)),
            "a BrickColor Studio does save is kept"
        );
    }

    #[test]
    fn an_xml_only_unknown_tag_is_left_out_instead_of_written_as_type_ff() {
        let mut dom = WeakDom::new();
        let part = dom.new_instance("Part", "Odd", None);
        let raw = b"mystery".to_vec();
        dom.set_property(
            part,
            "Future",
            Variant::Unknown {
                type_id: 0xFF,
                raw: raw.into(),
            },
        )
        .unwrap();
        dom.set_property(part, "Anchored", Variant::Bool(true))
            .unwrap();

        let bytes = serialize(&dom).unwrap();
        assert!(!bytes.windows(6).any(|w| w == b"Future"));
        let round_tripped = deserialize(&bytes).unwrap();
        let part = round_tripped.get(Ref::new(part.value())).unwrap();
        assert_eq!(part.properties().get("Future"), None);
        assert_eq!(
            part.properties().get("Anchored"),
            Some(&Variant::Bool(true))
        );
    }

    #[test]
    fn a_contentid_column_mixing_string_and_content_saves_as_strings() {
        use rbx_dom::Content;

        // One Decal as a file loads it, one set from Luau or the Properties
        // panel, and one with no Texture at all.
        let mut dom = WeakDom::new();
        let loaded = dom.new_instance("Decal", "Loaded", None);
        let set = dom.new_instance("Decal", "Set", None);
        let cleared = dom.new_instance("Decal", "Cleared", None);
        let texture = |uri: &str| Variant::String(uri.to_owned());
        dom.set_property(loaded, "Texture", texture("rbxassetid://1"))
            .unwrap();
        dom.set_property(
            set,
            "Texture",
            Variant::Content(Content::Uri("rbxassetid://2".into())),
        )
        .unwrap();
        dom.set_property(cleared, "Texture", Variant::Content(Content::None))
            .unwrap();

        let reloaded = deserialize(&serialize(&dom).unwrap()).unwrap();

        let got = |r: Ref| {
            reloaded
                .get(r)
                .unwrap()
                .properties()
                .get("Texture")
                .cloned()
        };
        assert_eq!(got(loaded), Some(texture("rbxassetid://1")));
        assert_eq!(got(set), Some(texture("rbxassetid://2")));
        assert_eq!(got(cleared), Some(texture("")));
    }

    #[test]
    fn an_all_content_contentid_column_is_written_as_strings() {
        use rbx_dom::Content;

        // Every Decal created from Luau: `Texture` holds only `Content`.
        let mut dom = WeakDom::new();
        let set = dom.new_instance("Decal", "Set", None);
        let cleared = dom.new_instance("Decal", "Cleared", None);
        let uri = Variant::Content(Content::Uri("rbxassetid://2".into()));
        dom.set_property(set, "Texture", uri.clone()).unwrap();
        dom.set_property(cleared, "Texture", Variant::Content(Content::None))
            .unwrap();
        // A true Content property keeps its own shape.
        dom.set_property(set, "TextureContent", uri.clone())
            .unwrap();
        dom.set_property(cleared, "TextureContent", Variant::Content(Content::None))
            .unwrap();

        let reloaded = deserialize(&serialize(&dom).unwrap()).unwrap();

        let got = |r: Ref, name: &str| reloaded.get(r).unwrap().properties().get(name).cloned();
        let string = |s: &str| Some(Variant::String(s.to_owned()));
        assert_eq!(got(set, "Texture"), string("rbxassetid://2"));
        assert_eq!(got(cleared, "Texture"), string(""));
        assert_eq!(got(set, "TextureContent"), Some(uri));
    }

    /// A hat's handle from an old asset file keeps a legacy `BrickColor`
    /// that the character's own parts don't have.
    #[test]
    fn a_legacy_brick_color_on_some_parts_only_still_saves() {
        let mut dom = WeakDom::new();
        let handle = dom.new_instance("Part", "Handle", None);
        let head = dom.new_instance("Part", "Head", None);
        dom.set_property(handle, "BrickColor", Variant::BrickColor(21))
            .unwrap();

        let reloaded = deserialize(&serialize(&dom).unwrap()).unwrap();

        let got = |r: Ref| {
            reloaded
                .get(r)
                .unwrap()
                .properties()
                .get("BrickColor")
                .cloned()
        };
        assert_eq!(got(handle), Some(Variant::BrickColor(21)));
        assert_eq!(
            got(head),
            Some(Variant::BrickColor(rbx_dom::DEFAULT_BRICK_COLOR))
        );
    }

    #[test]
    fn a_kind_with_no_neutral_value_is_still_rejected_when_missing() {
        use rbx_dom::NumberSequence;

        let mut dom = WeakDom::new();
        let a = dom.new_instance("ParticleEmitter", "A", None);
        let _b = dom.new_instance("ParticleEmitter", "B", None);
        dom.set_property(
            a,
            "Transparency",
            Variant::NumberSequence(NumberSequence { keypoints: vec![] }),
        )
        .unwrap();

        let err = serialize(&dom).unwrap_err();
        assert!(matches!(err, SerializeError::InconsistentProperty { .. }));
    }

    /// Studio saves one of the two names and warns about a file with both
    /// ("Content property redundancy").
    #[test]
    fn a_content_and_its_id_are_written_once() {
        let mut dom = WeakDom::new();
        let read = dom.new_instance("MeshPart", "Read", None);
        let made = dom.new_instance("MeshPart", "Made", None);
        let old = dom.new_instance("Decal", "Old", None);
        let string = |s: &str| Variant::String(s.to_owned());
        let uri = |s: &str| Variant::Content(Content::Uri(s.to_owned()));
        dom.set_property(read, "MeshId", string("rbxassetid://1"))
            .unwrap();
        dom.set_property(read, "MeshContent", uri("rbxassetid://1"))
            .unwrap();
        // Holds only the ContentId, in a column that is written as `Content`.
        dom.set_property(made, "MeshId", string("rbxassetid://2"))
            .unwrap();
        dom.set_property(old, "Texture", string("rbxassetid://3"))
            .unwrap();

        let bytes = serialize(&dom).unwrap();
        let (_, body) = crate::header::parse_header(&bytes).unwrap();
        let columns: Vec<String> = crate::chunk::read_chunks(body)
            .map(|chunk| chunk.unwrap())
            .filter(|chunk| chunk.name_str() == "PROP")
            .map(|chunk| crate::chunks::prop::parse_header(&chunk.data).unwrap().name)
            .collect();
        assert!(columns.iter().any(|name| name == "MeshContent"));
        assert!(!columns.iter().any(|name| name == "MeshId"));
        // Nothing holds the `Content` half: the ContentId stays.
        assert!(columns.iter().any(|name| name == "Texture"));

        let reloaded = deserialize(&bytes).unwrap();
        let got = |r: Ref, name: &str| reloaded.get(r).unwrap().properties().get(name).cloned();
        assert_eq!(got(read, "MeshId"), Some(string("rbxassetid://1")));
        assert_eq!(got(made, "MeshId"), Some(string("rbxassetid://2")));
        assert_eq!(got(made, "MeshContent"), Some(uri("rbxassetid://2")));
        assert_eq!(got(old, "Texture"), Some(string("rbxassetid://3")));
    }

    /// Studio refuses a file whose `TextureID` and `TextureContent` hold
    /// different values: each pair is written agreeing, the `Content` half
    /// winning, or the ContentId when the `Content` half is unset.
    #[test]
    fn disagreeing_twins_are_written_agreeing() {
        use rbx_dom::{Content, Instance};

        let mut dom = WeakDom::new();
        let uri = |s: &str| Variant::Content(Content::Uri(s.to_owned()));
        let string = |s: &str| Variant::String(s.to_owned());
        // Straight into the property map, as a file read leaves them.
        let mut add = |class: &str, pairs: [(&str, Variant); 2]| {
            let referent = Ref::new(dom.next_ref());
            let mut instance = Instance::new(referent, class, class);
            for (name, value) in pairs {
                instance.properties_mut().insert(name.into(), value);
            }
            dom.insert(instance);
            referent
        };
        let stale = add(
            "MeshPart",
            [
                ("TextureID", string("rbxassetid://1")),
                ("TextureContent", uri("rbxassetid://2")),
            ],
        );
        let unset = add(
            "MeshPart",
            [
                ("TextureID", string("rbxassetid://3")),
                ("TextureContent", Variant::Content(Content::None)),
            ],
        );
        let sound = add(
            "Sound",
            [
                ("SoundId", string("rbxassetid://4")),
                ("AudioContent", uri("rbxassetid://5")),
            ],
        );

        let reloaded = deserialize(&serialize(&dom).unwrap()).unwrap();
        let got = |r: Ref, name: &str| reloaded.get(r).unwrap().properties().get(name).cloned();
        assert_eq!(got(stale, "TextureID"), Some(string("rbxassetid://2")));
        assert_eq!(got(stale, "TextureContent"), Some(uri("rbxassetid://2")));
        assert_eq!(got(unset, "TextureID"), Some(string("rbxassetid://3")));
        assert_eq!(got(unset, "TextureContent"), Some(uri("rbxassetid://3")));
        assert_eq!(got(sound, "SoundId"), Some(string("rbxassetid://5")));
        assert_eq!(got(sound, "AudioContent"), Some(uri("rbxassetid://5")));
    }
}
