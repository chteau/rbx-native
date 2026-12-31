//! The assets a property names outright, as its whole value, apart from
//! those its text only mentions, and putting another in their place.

use rbx_dom::{attributes, Content, Instance, Variant};

use super::{DESCRIPTION_IDS, DESCRIPTION_LISTS};
use crate::AssetRef;

const ATTRIBUTES: &str = "AttributesSerialize";

fn holds_id(class: &str, name: &str) -> bool {
    (class == "HumanoidDescription" && DESCRIPTION_IDS.contains(&name))
        || (matches!(class, "AccessoryDescription" | "BodyPartDescription") && name == "AssetId")
}

fn holds_list(class: &str, name: &str) -> bool {
    class == "HumanoidDescription" && DESCRIPTION_LISTS.contains(&name)
}

fn numbered(id: f64) -> Option<AssetRef> {
    (id >= 1.0).then_some(AssetRef::Id(id as u64))
}

fn listed(item: &str) -> Option<AssetRef> {
    item.trim().parse().ok().and_then(numbered)
}

/// The assets `value` names as `class`'s property `name`: a content id, a
/// font's family, a HumanoidDescription's numbers. Text that has one
/// somewhere inside it (a script's source) names none.
pub fn named(class: &str, name: &str, value: &Variant) -> Vec<AssetRef> {
    let parsed = |uri: &str| AssetRef::parse(uri).ok();
    let number = |id: f64| holds_id(class, name).then(|| numbered(id)).flatten();
    let found = match value {
        Variant::String(list) if holds_list(class, name) => {
            return list.split(',').filter_map(listed).collect();
        }
        Variant::Content(Content::Uri(uri)) => parsed(uri),
        Variant::Font(font) => parsed(&font.family),
        // A value that is one asset string as a whole keeps its spaces
        // (`rbxasset://sounds/Rocket shot.wav`).
        Variant::String(text) if text.contains("://") && !text.contains('\n') => parsed(text),
        Variant::Int64(id) => number(*id as f64),
        Variant::Int32(id) => number(f64::from(*id)),
        Variant::Float64(id) => number(*id),
        Variant::Float32(id) => number(f64::from(*id)),
        _ => None,
    };
    found
        .filter(|found| *found != AssetRef::Empty)
        .into_iter()
        .collect()
}

/// `value` with `to` wherever it names `from`; `None` when it doesn't, or
/// when `to` isn't something the property can hold (a file's path in a
/// number).
fn renamed(
    class: &str,
    name: &str,
    value: &Variant,
    from: &AssetRef,
    to: &AssetRef,
) -> Option<Variant> {
    if !named(class, name, value).contains(from) {
        return None;
    }
    let id = match to {
        AssetRef::Id(id) => Some(*id),
        _ => None,
    };
    Some(match value {
        Variant::String(list) if holds_list(class, name) => {
            let id = id?.to_string();
            let items: Vec<&str> = list
                .split(',')
                .map(|item| match listed(item).as_ref() == Some(from) {
                    true => id.as_str(),
                    false => item.trim(),
                })
                .collect();
            Variant::String(items.join(","))
        }
        Variant::String(_) => Variant::String(to.uri()),
        Variant::Font(font) => {
            let mut font = font.clone();
            font.family = to.uri();
            // Studio's note of where the old family's face was found.
            font.cached_face_id = None;
            Variant::Font(font)
        }
        Variant::Int64(_) => Variant::Int64(i64::try_from(id?).ok()?),
        Variant::Int32(_) => Variant::Int32(i32::try_from(id?).ok()?),
        Variant::Float64(_) => Variant::Float64(id? as f64),
        Variant::Float32(_) => Variant::Float32(id? as f32),
        _ => Variant::Content(Content::Uri(to.uri())),
    })
}

/// The properties to write for `instance` to use `to` where it uses `from`,
/// attributes included. Text that only mentions the asset, a script's
/// source above all, is left alone.
pub fn replaced(instance: &Instance, from: &AssetRef, to: &AssetRef) -> Vec<(String, Variant)> {
    let class = instance.class();
    let mut writes: Vec<(String, Variant)> = instance
        .properties()
        .iter()
        .filter(|(name, _)| !matches!(name.as_str(), "Source" | ATTRIBUTES))
        .filter_map(|(name, value)| {
            let value = renamed(class, name, value, from, to)?;
            Some((name.as_str().to_owned(), value))
        })
        .collect();
    let mut blob = instance.properties().get(ATTRIBUTES).cloned();
    let mut changed = false;
    for (name, value) in instance.attributes() {
        let Some(value) = renamed("", "", &value, from, to) else {
            continue;
        };
        if let Some(next) = attributes::set_attribute(blob.as_ref(), &name, Some(&value), None) {
            blob = Some(next);
            changed = true;
        }
    }
    writes.extend(
        blob.filter(|_| changed)
            .map(|blob| (ATTRIBUTES.to_owned(), blob)),
    );
    writes
}

#[cfg(test)]
mod tests {
    use rbx_dom::{Font, WeakDom};

    use super::*;

    const FROM: AssetRef = AssetRef::Id(5);
    const TO: AssetRef = AssetRef::Id(77);

    fn text(value: &str) -> Variant {
        Variant::String(value.into())
    }

    #[test]
    fn a_property_naming_the_asset_gets_the_other_one_in_its_own_type() {
        let uri = Variant::Content(Content::Uri("http://www.roblox.com/asset/?id=5".into()));
        assert_eq!(
            renamed("Decal", "Texture", &uri, &FROM, &TO),
            Some(Variant::Content(Content::Uri("rbxassetid://77".into())))
        );
        let id = Variant::Int64(5);
        assert_eq!(
            renamed("HumanoidDescription", "Shirt", &id, &FROM, &TO),
            Some(Variant::Int64(77))
        );
        assert_eq!(
            renamed(
                "HumanoidDescription",
                "HatAccessory",
                &text("4, 5,6"),
                &FROM,
                &TO
            ),
            Some(text("4,77,6"))
        );
        let mut font = Font::from_legacy(4).unwrap();
        font.family = "rbxassetid://5".into();
        let Some(Variant::Font(font)) =
            renamed("TextLabel", "FontFace", &Variant::Font(font), &FROM, &TO)
        else {
            panic!("the font keeps its type");
        };
        assert_eq!(font.family, "rbxassetid://77");
    }

    #[test]
    fn numbers_and_text_that_are_not_the_asset_stay() {
        assert_eq!(
            renamed("IntValue", "Value", &Variant::Int64(5), &FROM, &TO),
            None
        );
        assert_eq!(
            renamed(
                "StringValue",
                "Value",
                &text("see rbxassetid://5"),
                &FROM,
                &TO
            ),
            None
        );
        // A path has no number to write.
        let file = AssetRef::Native("a.png".into());
        let id = Variant::Int64(5);
        assert_eq!(
            renamed("HumanoidDescription", "Shirt", &id, &FROM, &file),
            None
        );
    }

    #[test]
    fn attributes_are_written_and_a_script_never_is() {
        let mut dom = WeakDom::new();
        let script = dom.new_instance("Script", "Main", None);
        dom.set_property(script, "Source", text("rbxassetid://5"))
            .unwrap();
        let blob = attributes::set_attribute(None, "Icon", Some(&text("rbxassetid://5")), None);
        let blob = attributes::set_attribute(blob.as_ref(), "Note", Some(&text("hi")), None);
        dom.set_property(script, ATTRIBUTES, blob.unwrap()).unwrap();

        let writes = replaced(dom.get(script).unwrap(), &FROM, &TO);
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].0, ATTRIBUTES);
        let read = attributes::decode(Some(&writes[0].1));
        assert_eq!(read["Icon"], text("rbxassetid://77"));
        assert_eq!(read["Note"], text("hi"));
    }
}
