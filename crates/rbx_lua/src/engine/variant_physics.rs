//! What a `MaterialVariant` makes a part weigh and how it slides. A part
//! takes the `CustomPhysicalProperties` of the variant it names, or of the
//! one that overrides its material for the whole place
//! (`MaterialService:SetBaseMaterialOverride`), unless it has its own.
//! Measured in Studio 0.751: a variant of another base material, or one
//! with nothing custom, changes nothing.

use rbx_dom::{Instance, PhysicalProperties, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

/// The custom properties `part` gets from a variant, when it has none.
pub fn variant_physics(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    part: Ref,
) -> Option<PhysicalProperties> {
    // Hardly any place has a variant, and this runs for every part.
    let service = dom
        .root_refs()
        .iter()
        .filter_map(|r| dom.get(*r))
        .find(|i| i.class() == "MaterialService")
        .filter(|i| !i.children().is_empty())?;
    let part = dom.get(part)?;
    if custom(db, part).is_some() {
        return None;
    }
    let material = material(db, part, "Material")?;
    let name = text(db, part, "MaterialVariant").or_else(|| {
        let material = db.enum_name("Material", material)?;
        text(db, service, &format!("{material}Name"))
    })?;
    let mut stack = service.children().to_vec();
    while let Some(at) = stack.pop() {
        let Some(instance) = dom.get(at) else {
            continue;
        };
        if instance.class() == "MaterialVariant"
            && instance.name() == name
            && self::material(db, instance, "BaseMaterial") == Some(material)
        {
            return custom(db, instance);
        }
        stack.extend(instance.children());
    }
    None
}

fn custom(db: &ReflectionDatabase, instance: &Instance) -> Option<PhysicalProperties> {
    match db.stored_or_default(instance, "CustomPhysicalProperties") {
        Some((_, Variant::PhysicalProperties(own @ PhysicalProperties::Custom { .. }))) => {
            Some(*own)
        }
        _ => None,
    }
}

fn text(db: &ReflectionDatabase, instance: &Instance, property: &str) -> Option<String> {
    match db.stored_or_default(instance, property) {
        Some((_, Variant::String(text))) if !text.is_empty() => Some(text.clone()),
        _ => None,
    }
}

fn material(db: &ReflectionDatabase, instance: &Instance, property: &str) -> Option<u32> {
    match db.stored_or_default(instance, property) {
        Some((_, Variant::Enum(raw))) => Some(*raw),
        _ => None,
    }
}
