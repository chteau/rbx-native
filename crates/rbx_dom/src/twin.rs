//! A legacy ContentId (`MeshPart.TextureID`, `Sound.SoundId`) and its
//! `Content` twin (`TextureContent`, `AudioContent`) are one property in
//! Roblox, and Studio refuses to open a file where the two hold different
//! values ("Content property conflict"). This crate has no reflection data
//! to pair them, so `rbx_reflection` installs the pairing with
//! [`set_twin_rule`] and [`WeakDom::set_property`](crate::WeakDom::set_property)
//! carries a write to one half over to the other half an instance holds.

use std::sync::OnceLock;

use crate::{Content, Variant};

/// The other half of `name`'s twin pair on `class`, either way round.
pub type TwinRule = fn(class: &str, name: &str) -> Option<String>;

static TWIN_RULE: OnceLock<TwinRule> = OnceLock::new();

/// Installs the pairing once per process; later calls are ignored.
pub fn set_twin_rule(rule: TwinRule) {
    let _ = TWIN_RULE.set(rule);
}

pub(crate) fn twin_of(class: &str, name: &str) -> Option<String> {
    TWIN_RULE.get()?(class, name)
}

/// The URI either half spells, `""` for none. `None` for an object, which
/// has no text and so can't conflict with one in a file.
pub fn twin_uri(value: &Variant) -> Option<&str> {
    match value {
        Variant::String(text) => Some(text),
        Variant::Content(Content::Uri(uri)) => Some(uri),
        Variant::Content(Content::None) => Some(""),
        _ => None,
    }
}

/// `uri` in the shape `like` holds its value: a ContentId is a String, but
/// one read from an `.rbxlx` can be a `Content`.
pub fn twin_shaped(like: &Variant, uri: &str) -> Variant {
    match like {
        Variant::String(_) => Variant::String(uri.to_owned()),
        _ if uri.is_empty() => Variant::Content(Content::None),
        _ => Variant::Content(Content::Uri(uri.to_owned())),
    }
}

/// What both halves should hold when the ContentId half `id` and the
/// `Content` half `content` disagree; `None` when they agree (or either is
/// an object).
///
/// The `Content` half wins when it holds a URI. Assets Roblox writes now
/// carry only that half (no `MeshId`/`TextureID` at all), so a half fresh
/// from Roblox, such as a reimported model's texture, is always that one,
/// and the stale value is the legacy half left behind. A `Content` that is
/// none means unset, so a set ContentId wins over it.
pub fn agreed_uri<'a>(id: &'a Variant, content: &'a Variant) -> Option<&'a str> {
    let (id, content) = (twin_uri(id)?, twin_uri(content)?);
    if id == content {
        None
    } else if content.is_empty() {
        Some(id)
    } else {
        Some(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Ref, WeakDom};

    fn rule(class: &str, name: &str) -> Option<String> {
        match (class, name) {
            ("MeshPart", "TextureID") => Some("TextureContent".into()),
            ("MeshPart", "TextureContent") => Some("TextureID".into()),
            _ => None,
        }
    }

    fn uri(s: &str) -> Variant {
        Variant::Content(Content::Uri(s.to_owned()))
    }

    fn get(dom: &WeakDom, r: Ref, name: &str) -> Option<Variant> {
        dom.get(r).unwrap().properties().get(name).cloned()
    }

    #[test]
    fn a_write_to_one_half_reaches_the_held_other_half() {
        set_twin_rule(rule);
        let mut dom = WeakDom::new();
        let both = dom.new_instance("MeshPart", "Both", None);
        dom.set_property(both, "TextureID", Variant::String("a".into()))
            .unwrap();
        dom.set_property(both, "TextureContent", uri("a")).unwrap();

        dom.set_property(both, "TextureContent", uri("b")).unwrap();
        assert_eq!(
            get(&dom, both, "TextureID"),
            Some(Variant::String("b".into()))
        );
        dom.set_property(both, "TextureID", Variant::String(String::new()))
            .unwrap();
        assert_eq!(
            get(&dom, both, "TextureContent"),
            Some(Variant::Content(Content::None))
        );
        // Both writes are in the log, so undo and the viewport see them.
        let logged = dom
            .take_changes()
            .into_iter()
            .filter(|c| matches!(c, crate::Change::Property { name, .. } if name == "TextureID"))
            .count();
        assert_eq!(logged, 3);

        // A half the instance doesn't hold stays out of it.
        let one = dom.new_instance("MeshPart", "One", None);
        dom.set_property(one, "TextureContent", uri("c")).unwrap();
        assert_eq!(get(&dom, one, "TextureID"), None);
    }

    #[test]
    fn the_content_half_wins_unless_unset() {
        let id = Variant::String("id".into());
        assert_eq!(agreed_uri(&id, &uri("content")), Some("content"));
        assert_eq!(
            agreed_uri(&id, &Variant::Content(Content::None)),
            Some("id")
        );
        assert_eq!(
            agreed_uri(&Variant::String(String::new()), &uri("c")),
            Some("c")
        );
        assert_eq!(agreed_uri(&id, &uri("id")), None);
        assert_eq!(
            agreed_uri(&id, &Variant::Content(Content::Object(Ref::new(1)))),
            None
        );
    }
}
