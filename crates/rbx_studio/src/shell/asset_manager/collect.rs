//! The assets a place uses, each once: what kind it is, the instances that
//! use it and the scripts that write its id. Reading a big place takes a
//! moment, so this runs on a background thread over a copy of the DOM.

use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::assets::IconName;
use rbx_assets::{refs, AssetRef};
use rbx_dom::{Change, Content, Instance, Ref, Variant, WeakDom};

use super::comments::without_comments;
use crate::shell::image_size::is_image_property;

const SCRIPTS: [&str; 3] = ["Script", "LocalScript", "ModuleScript"];

/// What an asset is, which is also the folder it shows in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(in crate::shell) enum Kind {
    Image,
    Mesh,
    Sound,
    Animation,
    Video,
    Font,
    Model,
    /// A map of a `SurfaceAppearance`, `MaterialVariant` or `TerrainDetail`.
    Material,
    /// An id only a script writes, until Roblox says what it is.
    Other,
}

impl Kind {
    pub(super) const FOLDERS: [Kind; 8] = [
        Kind::Image,
        Kind::Mesh,
        Kind::Sound,
        Kind::Animation,
        Kind::Video,
        Kind::Font,
        Kind::Model,
        Kind::Material,
    ];

    /// One asset's kind, under its name.
    pub(super) fn label(self) -> &'static str {
        match self {
            Kind::Image => t!("assetmanager-kind-image"),
            Kind::Mesh => t!("assetmanager-kind-mesh"),
            Kind::Sound => t!("assetmanager-kind-audio"),
            Kind::Animation => t!("assetmanager-kind-animation"),
            Kind::Video => t!("assetmanager-kind-video"),
            Kind::Font => t!("assetmanager-kind-font"),
            Kind::Model => t!("assetmanager-kind-model"),
            Kind::Material => t!("assetmanager-kind-material"),
            Kind::Other => t!("assetmanager-kind-other"),
        }
    }

    pub(super) fn icon(self) -> IconName {
        match self {
            Kind::Image => IconName::Image,
            Kind::Mesh => IconName::Box,
            Kind::Sound => IconName::Music,
            Kind::Animation => IconName::PersonStanding,
            Kind::Video => IconName::Film,
            Kind::Font => IconName::Type,
            Kind::Model => IconName::Package,
            Kind::Material => IconName::SwatchBook,
            Kind::Other => IconName::FileCode,
        }
    }

    /// Whether Roblox draws a picture of one worth showing. It has the same
    /// drawing for every sound, animation and font.
    pub(super) fn pictured(self) -> bool {
        matches!(
            self,
            Kind::Image | Kind::Material | Kind::Mesh | Kind::Model | Kind::Video | Kind::Other
        )
    }

    /// Whether its own file is a picture.
    pub(super) fn is_picture(self) -> bool {
        matches!(self, Kind::Image | Kind::Material)
    }

    /// Roblox's word for an asset's type, from its site or Open Cloud.
    pub(super) fn of_type(asset_type: &str) -> Kind {
        let plain: String = asset_type
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        match plain.as_str() {
            "image" | "decal" => Kind::Image,
            "mesh" | "meshpart" | "solidmodel" => Kind::Mesh,
            "audio" => Kind::Sound,
            "video" => Kind::Video,
            "fontfamily" | "font" | "fontface" => Kind::Font,
            "" | "plugin" | "place" | "badge" | "gamepass" | "lua" | "html" | "text" => Kind::Other,
            kind if kind.ends_with("animation") => Kind::Animation,
            // Models and packages, and every accessory, garment and body
            // part, which are models too.
            _ => Kind::Model,
        }
    }

    /// The kind `class`'s `property` takes, by the name Roblox gives it.
    pub(in crate::shell) fn of_property(class: &str, property: &str) -> Option<Kind> {
        if is_image_property(property) {
            return Some(match class {
                "SurfaceAppearance" | "MaterialVariant" | "TerrainDetail" => Kind::Material,
                _ => Kind::Image,
            });
        }
        Some(match property {
            "SoundId" | "AudioContent" => Kind::Sound,
            "Asset" | "AssetId" if class == "AudioPlayer" => Kind::Sound,
            "AssetId" if class.ends_with("Operation") => Kind::Mesh,
            "Video" | "VideoContent" => Kind::Video,
            "FontFace" => Kind::Font,
            "PackageId" | "AssetId" => Kind::Model,
            name if name.contains("Animation") => Kind::Animation,
            name if name.contains("Mesh") => Kind::Mesh,
            _ if class == "HumanoidDescription" => Kind::Model,
            _ => return None,
        })
    }
}

/// One asset, a tile of the browser.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::shell) struct Asset {
    pub(super) key: AssetRef,
    pub(super) kind: Kind,
    /// What the place calls it, until its own name is known: the first
    /// instance that uses it, or a Roblox file's name. May be empty.
    pub(super) name: String,
    /// The instances with a property or an attribute set to it.
    pub(super) users: Vec<Ref>,
    /// The scripts, and other long text, that write it.
    pub(super) texts: Vec<Ref>,
    /// Nothing uses it: every script that writes it has it in a comment or
    /// is switched off.
    pub(super) idle: bool,
    /// When it was added to an inventory; empty elsewhere.
    pub(super) added: String,
}

impl Asset {
    pub(super) fn new(key: AssetRef, kind: Kind, name: String) -> Asset {
        Asset {
            key,
            kind,
            name,
            users: Vec::new(),
            texts: Vec::new(),
            idle: false,
            added: String::new(),
        }
    }

    pub(super) fn id(&self) -> Option<u64> {
        id_of(&self.key)
    }
}

pub(super) fn id_of(key: &AssetRef) -> Option<u64> {
    match key {
        AssetRef::Id(id) => Some(*id),
        _ => None,
    }
}

/// The file name in `rbxasset://sounds/bass.wav`, without its ending.
fn file_name(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Every instance of `dom`, parents first.
pub(super) fn everything(dom: &WeakDom) -> Vec<Ref> {
    let mut found: Vec<Ref> = dom.root_refs().to_vec();
    let mut at = 0;
    while let Some(instance) = found.get(at).and_then(|&next| dom.get(next)) {
        found.extend(instance.children().iter().copied());
        at += 1;
    }
    found
}

/// Every asset `dom` uses, by id, then Roblox's own files by path.
pub(super) fn collect(dom: &WeakDom) -> Vec<Asset> {
    let mut found: BTreeMap<AssetRef, Asset> = BTreeMap::new();
    let mut stack: Vec<Ref> = dom.root_refs().iter().rev().copied().collect();
    while let Some(at) = stack.pop() {
        let Some(instance) = dom.get(at) else {
            continue;
        };
        stack.extend(instance.children().iter().rev().copied());
        let all = refs::in_instance(dom, at);
        if all.is_empty() {
            continue;
        }
        let named = named_in(instance);
        let mut running = None;
        for key in &all {
            if matches!(key, AssetRef::Thumb(_) | AssetRef::Empty) {
                continue;
            }
            let asset = found.entry(key.clone()).or_insert_with(|| {
                let name = match key {
                    AssetRef::Native(path) => file_name(path).to_owned(),
                    _ => String::new(),
                };
                Asset {
                    idle: true,
                    ..Asset::new(key.clone(), Kind::Other, name)
                }
            });
            match named.iter().find(|(name, _)| name == key) {
                Some((_, kind)) => {
                    asset.idle = false;
                    asset.users.push(at);
                    if asset.kind == Kind::Other {
                        asset.kind = kind.unwrap_or(Kind::Other);
                    }
                    if asset.name.is_empty() {
                        asset.name = instance.name().to_owned();
                    }
                }
                None => {
                    asset.texts.push(at);
                    let running = running.get_or_insert_with(|| running_refs(instance, &all));
                    asset.idle &= !running.contains(key);
                }
            }
        }
    }
    found.into_values().collect()
}

/// What `instance`'s properties and attributes are set to, with the kind
/// each property takes.
fn named_in(instance: &Instance) -> Vec<(AssetRef, Option<Kind>)> {
    let class = instance.class();
    let properties = instance
        .properties()
        .iter()
        .filter(|(name, _)| !matches!(name.as_str(), "Source" | "AttributesSerialize"))
        .flat_map(|(name, value)| {
            let kind = Kind::of_property(class, name);
            refs::named(class, name, value)
                .into_iter()
                .map(move |key| (key, kind))
        });
    let attributes = instance.attributes();
    let attributes = attributes
        .values()
        .flat_map(|value| refs::named("", "", value))
        .map(|key| (key, None));
    properties.chain(attributes).collect()
}

/// The ones of `all` that `instance` can really ask for: none for a script
/// that is switched off, and none that sit in a comment.
fn running_refs(instance: &Instance, all: &BTreeSet<AssetRef>) -> BTreeSet<AssetRef> {
    if !SCRIPTS.contains(&instance.class()) {
        return all.clone();
    }
    let flag = |name: &str| match instance.properties().get(name) {
        Some(Variant::Bool(on)) => Some(*on),
        _ => None,
    };
    let mut running = BTreeSet::new();
    if flag("Disabled") == Some(true) || flag("Enabled") == Some(false) {
        return running;
    }
    if let Some(Variant::String(source)) = instance.properties().get("Source") {
        refs::in_text(&without_comments(source), &mut running);
    }
    running
}

/// Whether `changes` can have changed what [`collect`] finds. A part being
/// dragged can't.
pub(super) fn touches_assets(dom: &WeakDom, changes: &[Change]) -> bool {
    changes.iter().any(|change| {
        let Change::Property { referent, name } = change else {
            return true;
        };
        let Some(instance) = dom.get(*referent) else {
            return true;
        };
        match instance.properties().get(name) {
            None
            | Some(
                Variant::String(_)
                | Variant::Content(_)
                | Variant::Font(_)
                | Variant::Unknown { .. },
            ) => true,
            // An avatar's items are plain numbers, and a script's switch
            // decides whether its ids count.
            Some(Variant::Bool(_)) => matches!(name.as_str(), "Disabled" | "Enabled"),
            Some(_) => instance.class().ends_with("Description"),
        }
    })
}

/// The first `limit` images the place uses, as (id, `Instance.Property`).
pub(in crate::shell) fn place_images(dom: &WeakDom, limit: usize) -> Vec<(u64, String)> {
    let mut found: Vec<(u64, String)> = Vec::new();
    let mut stack: Vec<Ref> = dom.root_refs().iter().rev().copied().collect();
    while let Some(at) = stack.pop() {
        let Some(instance) = dom.get(at) else {
            continue;
        };
        stack.extend(instance.children().iter().rev().copied());
        for (name, value) in instance.properties() {
            let (Variant::Content(Content::Uri(uri)) | Variant::String(uri)) = value else {
                continue;
            };
            if !is_image_property(name) {
                continue;
            }
            let Some(id) = asset_id(uri) else { continue };
            if !found.iter().any(|(have, _)| *have == id) {
                found.push((id, format!("{}.{}", instance.name(), name.as_str())));
                if found.len() == limit {
                    return found;
                }
            }
        }
    }
    found
}

/// The number in `rbxassetid://N` and `…/asset/?id=N` alike, `None` for
/// anything else.
pub(in crate::shell) fn asset_id(text: &str) -> Option<u64> {
    AssetRef::parse(text)
        .ok()
        .and_then(|key| id_of(&key))
        .filter(|&id| id != 0)
}

/// The asset somebody typed or pasted: an id, a content string, or a link
/// to the asset's page.
pub(in crate::shell) fn typed_asset(text: &str) -> Option<AssetRef> {
    let text = text.trim();
    if let Ok(id) = text.parse::<u64>() {
        return (id != 0).then_some(AssetRef::Id(id));
    }
    match AssetRef::parse(text) {
        Ok(AssetRef::Id(0) | AssetRef::Empty | AssetRef::Thumb(_)) => return None,
        Ok(key) => return Some(key),
        Err(_) => {}
    }
    let lower = text.to_ascii_lowercase();
    if !lower.contains("roblox.com/") {
        return None;
    }
    ["/asset/", "/library/", "/catalog/", "/bundles/"]
        .iter()
        .find_map(|part| {
            let (_, tail) = lower.split_once(part)?;
            let digits = tail.split(|c: char| !c.is_ascii_digit()).next()?;
            digits.parse::<u64>().ok().filter(|&id| id != 0)
        })
        .map(AssetRef::Id)
}

#[cfg(test)]
#[path = "tests/collect.rs"]
mod tests;
