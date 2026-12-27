//! Legacy ContentId properties (`Decal.Texture`, `MeshPart.MeshId`): saved as
//! a String, read as `""` when unset, and given their default only under a
//! newer `Content` twin (`TextureContent`, `MeshContent`).
//!
//! Release 645 split the two: a dump from before it spells every ContentId
//! `Content` and lists none of the true Content properties, while the bundled
//! one, like any newer dump, spells them `ContentId`. Whichever spelling the
//! dump uses is the one matched here.

use std::collections::{BTreeSet, HashMap};

use rbx_dom::twin::{agreed_uri, twin_shaped, twin_uri};
use rbx_dom::{Content, Instance, PropName, Ref, Variant, WeakDom};

use crate::class::ClassDescriptor;
use crate::database::ReflectionDatabase;

/// The dump's name for a ContentId: `ContentId` once it has the split,
/// `Content` before it.
pub(crate) fn spelling<'a>(classes: impl IntoIterator<Item = &'a ClassDescriptor>) -> &'static str {
    let split = classes
        .into_iter()
        .flat_map(|class| &class.properties)
        .any(|property| property.value_type == "ContentId");
    if split {
        "ContentId"
    } else {
        "Content"
    }
}

/// ContentIds whose `Content` twin goes by another name: the sky's faces
/// (short names), and a few the Content rename gave a new word. Studio 0.749
/// reads `SoundId`, `Asset` and `Graphic` back through these twins; it keeps
/// `HSRAssetId` from scripts, so that one goes by its name alone, and when
/// it's set, leaving its twin out of a file reads the same in Studio.
const RENAMED_TWINS: [(&str, &str); 10] = [
    ("SoundId", "Audio"),
    ("Asset", "Audio"),
    ("Graphic", "Texture"),
    ("HSRAssetId", "HSR"),
    ("SkyboxBk", "SkyboxBack"),
    ("SkyboxDn", "SkyboxDown"),
    ("SkyboxFt", "SkyboxFront"),
    ("SkyboxLf", "SkyboxLeft"),
    ("SkyboxRt", "SkyboxRight"),
    ("SkyboxUp", "SkyboxUp"),
];

impl ReflectionDatabase {
    /// Whether `class` (or a superclass) declares `name` as a ContentId.
    pub fn is_content_id(&self, class: &str, name: &str) -> bool {
        self.resolve_property(class, name)
            .is_some_and(|property| property.value_type == self.content_id_type)
    }

    /// What an unset ContentId holds on a fresh `class`, as the String it is
    /// saved as: its `Content` twin's default URI where the class records
    /// one (`ParticleEmitter.Texture` is the sparkles texture), else `""`.
    /// `None` for any other property. A ContentId with no
    /// [twin](Self::content_twin) has an empty default.
    pub fn content_id_default(&self, class: &str, name: &str) -> Option<Variant> {
        if !self.is_content_id(class, name) {
            return None;
        }
        let uri = match self
            .content_twin(class, name)
            .and_then(|twin| self.default_value(class, &twin))
        {
            Some(Variant::Content(Content::Uri(uri))) => uri.clone(),
            _ => String::new(),
        };
        Some(Variant::String(uri))
    }

    /// The `Content` property a ContentId stands in for on `class`, found by
    /// name as `<name>Content`, `<name minus Id>Content` or a renamed one
    /// (`Sound.SoundId` is `AudioContent`); `None` when it has none.
    pub fn content_twin(&self, class: &str, name: &str) -> Option<String> {
        let stem = name
            .strip_suffix("Id")
            .or_else(|| name.strip_suffix("ID"))
            .unwrap_or(name);
        let renamed = RENAMED_TWINS
            .iter()
            .find(|(old, _)| *old == name)
            .map(|(_, base)| *base);
        [Some(name), Some(stem), renamed]
            .into_iter()
            .flatten()
            .map(|base| format!("{base}Content"))
            .find(|twin| self.is_content(class, twin))
    }

    /// The ContentId a `Content` property is the twin of on `class`
    /// (`MeshPart.TextureContent` is `TextureID`'s, `Sound.AudioContent`
    /// `SoundId`'s): the other name of the same property. `None` when it
    /// has none.
    pub fn content_id_of_twin(&self, class: &str, twin: &str) -> Option<String> {
        let base = twin.strip_suffix("Content")?;
        let renamed = RENAMED_TWINS
            .iter()
            .filter(|(_, new)| *new == base)
            .map(|(old, _)| (*old).to_owned());
        [base.to_owned(), format!("{base}Id"), format!("{base}ID")]
            .into_iter()
            .chain(renamed)
            .find(|name| {
                self.is_content_id(class, name)
                    && self.content_twin(class, name).as_deref() == Some(twin)
            })
    }

    /// `name` and its twin on `class`, whichever half `name` is: what keeps
    /// the two agreeing (see [`rbx_dom::twin`]).
    pub fn twin_pair(&self, class: &str, name: &str) -> Option<TwinPair> {
        if self.is_content_id(class, name) {
            let twin = self.content_twin(class, name)?;
            Some(TwinPair { twin, is_id: true })
        } else {
            let twin = self.content_id_of_twin(class, name)?;
            Some(TwinPair { twin, is_id: false })
        }
    }

    /// The `Content` half a file holds `name` as on `class`, when `name` is
    /// the ContentId half of a pair. Studio saves that half alone, reads
    /// both names from it, and warns about a file with the two ("Content
    /// property redundancy").
    pub fn saved_twin(&self, class: &str, name: &str) -> Option<String> {
        self.twin_pair(class, name)
            .filter(|pair| pair.is_id)
            .map(|pair| pair.twin)
            .filter(|twin| {
                self.resolve_property(class, twin)
                    .is_some_and(|property| property.can_save)
            })
    }

    /// The other half of `name`'s twin pair on `class`, either way round.
    pub fn twin_of(&self, class: &str, name: &str) -> Option<String> {
        self.twin_pair(class, name).map(|pair| pair.twin)
    }

    /// What `instance`'s `name` is written to a file as, when its twin
    /// holds a different value: the one both are written with. `None`
    /// when they agree, or `name` has no twin there.
    pub fn agreed_twin_value(
        &self,
        instance: &Instance,
        name: &str,
        value: &Variant,
    ) -> Option<Variant> {
        twin_uri(value)?;
        let pair = self.twin_pair(instance.class(), name)?;
        pair.agreed(value, instance.properties().get(pair.twin.as_str())?)
    }

    /// Brings every instance whose ContentId and `Content` twin disagree
    /// (a file Studio refuses to open) to one value, by
    /// [`rbx_dom::twin::agreed_uri`]'s rule. Returns each instance fixed
    /// with the ContentId's name. Unlogged, as a file being read is.
    pub fn reconcile_content_twins(&self, dom: &mut WeakDom) -> Vec<(Ref, String)> {
        let mut fixed = Vec::new();
        let mut stack = dom.root_refs().to_vec();
        while let Some(referent) = stack.pop() {
            let Some(instance) = dom.get_mut(referent) else {
                continue;
            };
            stack.extend(instance.children().iter().copied());
            // Only a `…Content` key can be a twin, and an instance holds a
            // handful, so this is cheap on a big place.
            let found: Vec<(String, String, Variant, Variant)> = instance
                .properties()
                .iter()
                .filter(|(key, value)| {
                    matches!(value, Variant::Content(_)) && key.as_str().ends_with("Content")
                })
                .filter_map(|(key, value)| {
                    let id = self.content_id_of_twin(instance.class(), key.as_str())?;
                    let held = instance.properties().get(id.as_str())?;
                    let uri = agreed_uri(held, value)?;
                    Some((
                        key.to_string(),
                        id,
                        twin_shaped(value, uri),
                        twin_shaped(held, uri),
                    ))
                })
                .collect();
            for (content, id, content_value, id_value) in found {
                let properties = instance.properties_mut();
                properties.insert(content.as_str().into(), content_value);
                properties.insert(id.as_str().into(), id_value);
                fixed.push((referent, id));
            }
        }
        fixed
    }

    /// Gives every instance that holds only the `Content` half of a pair its
    /// ContentId too, for a file just read: Studio saves `MeshContent` and
    /// `AudioContent` alone now, while scripts and most of what draws or
    /// plays an asset ask for `MeshId` and `SoundId`. Returns each class and
    /// ContentId it filled in, once. Unlogged, as a file being read is.
    pub fn fill_content_ids(&self, dom: &mut WeakDom) -> Vec<(String, String)> {
        // A place holds thousands of instances of a few dozen classes.
        let mut ids: HashMap<String, HashMap<PropName, Option<PropName>>> = HashMap::new();
        let mut filled = BTreeSet::new();
        let mut stack = dom.root_refs().to_vec();
        while let Some(referent) = stack.pop() {
            let Some(instance) = dom.get_mut(referent) else {
                continue;
            };
            stack.extend(instance.children().iter().copied());
            let mut missing: Vec<(PropName, Variant)> = Vec::new();
            for (key, value) in instance.properties().iter() {
                if !matches!(value, Variant::Content(_)) || !key.as_str().ends_with("Content") {
                    continue;
                }
                let class = instance.class();
                if !ids.contains_key(class) {
                    ids.insert(class.to_owned(), HashMap::new());
                }
                let id = ids.get_mut(class).and_then(|of_class| {
                    *of_class.entry(*key).or_insert_with(|| {
                        let id = self.content_id_of_twin(class, key.as_str())?;
                        Some(id.as_str().into())
                    })
                });
                if let (Some(id), Some(uri)) = (id, twin_uri(value)) {
                    if !instance.properties().contains_key(id.as_str()) {
                        missing.push((id, Variant::String(uri.to_owned())));
                    }
                }
            }
            for (id, value) in missing {
                filled.insert((instance.class().to_owned(), id));
                instance.properties_mut().insert(id, value);
            }
        }
        filled
            .into_iter()
            .map(|(class, id)| (class, id.to_string()))
            .collect()
    }

    /// Every `Content` property `class` saves to a file, its own and
    /// inherited, with what a fresh instance holds there: its default, or
    /// none. Studio writes each one into a place, set or not.
    pub fn saved_contents<'a>(
        &'a self,
        class: &'a str,
    ) -> impl Iterator<Item = (&'a str, Content)> + 'a {
        self.lineage(class)
            .filter_map(|name| self.class(name))
            .flat_map(|descriptor| &descriptor.properties)
            .filter(|property| property.can_save && self.is_content(class, &property.name))
            .map(move |property| {
                let fresh = match self.default_value(class, &property.name) {
                    Some(Variant::Content(content)) => content.clone(),
                    _ => Content::None,
                };
                (property.name.as_str(), fresh)
            })
    }

    /// Whether `name` is a true `Content` property on `class`: a dump from
    /// before the split spells ContentIds `Content` and has none.
    fn is_content(&self, class: &str, name: &str) -> bool {
        self.content_id_type != "Content"
            && self
                .resolve_property(class, name)
                .is_some_and(|property| property.value_type == "Content")
    }
}

/// A ContentId or `Content` property and its twin (see
/// [`ReflectionDatabase::twin_pair`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TwinPair {
    /// The other half's name.
    pub twin: String,
    /// Whether the half this was asked about is the ContentId one.
    is_id: bool,
}

impl TwinPair {
    /// Whether the half this was asked about is the ContentId one.
    pub fn is_id(&self) -> bool {
        self.is_id
    }

    /// What this half should hold, in its own shape, when it is `value`
    /// and its twin `held`: `None` when the two agree.
    pub fn agreed(&self, value: &Variant, held: &Variant) -> Option<Variant> {
        let uri = if self.is_id {
            agreed_uri(value, held)
        } else {
            agreed_uri(held, value)
        }?;
        Some(twin_shaped(value, uri))
    }
}

#[cfg(all(test, feature = "embedded-dump"))]
mod tests {
    use super::*;

    fn default(class: &str, name: &str) -> Option<Variant> {
        ReflectionDatabase::shared().content_id_default(class, name)
    }

    fn string(text: &str) -> Option<Variant> {
        Some(Variant::String(text.to_owned()))
    }

    #[test]
    fn legacy_asset_ids_are_content_ids_and_their_content_twins_are_not() {
        let db = ReflectionDatabase::shared();
        assert!(db.is_content_id("Decal", "Texture"));
        assert!(db.is_content_id("MeshPart", "MeshId"));
        // Declared on `Decal`, inherited by `Texture`.
        assert!(db.is_content_id("Texture", "Texture"));
        assert!(!db.is_content_id("Decal", "TextureContent"));
        assert!(!db.is_content_id("Decal", "Transparency"));
        assert!(!db.is_content_id("NotARealClass", "Texture"));
    }

    #[test]
    fn saved_types_follow_the_dump_and_name_the_blobs_it_leaves_out() {
        let db = ReflectionDatabase::shared();
        assert_eq!(db.saved_type("ImageLabel", "Image"), Some("ContentId"));
        assert_eq!(db.saved_type("ImageLabel", "ImageContent"), Some("Content"));
        assert_eq!(db.saved_type("Script", "Source"), Some("ProtectedString"));
        assert_eq!(
            db.saved_type("Terrain", "MaterialColors"),
            Some("BinaryString")
        );
        assert_eq!(db.saved_type("Part", "Tags"), Some("BinaryString"));
        assert_eq!(db.saved_type("Part", "Name"), Some("string"));
        assert_eq!(db.saved_type("Part", "NotAProperty"), None);
    }

    #[test]
    fn an_unset_content_id_takes_its_twins_default() {
        assert_eq!(
            default("ParticleEmitter", "Texture"),
            string("rbxasset://textures/particles/sparkles_main.dds")
        );
        assert!(matches!(
            default("Sky", "SkyboxBk"),
            Some(Variant::String(uri)) if uri.contains("sky512_bk")
        ));
        assert!(matches!(
            default("Sky", "SunTextureId"),
            Some(Variant::String(uri)) if uri.contains("sun")
        ));
        assert_eq!(default("Decal", "Texture"), string(""));
        assert_eq!(default("Sound", "SoundId"), string(""));
        assert_eq!(default("Decal", "Transparency"), None);
    }

    /// Setting the Id in Studio 0.749's Command Bar reads back through each
    /// of these Contents (all but `HSRAssetId`, which scripts can't touch).
    #[test]
    fn content_ids_find_their_twins_renamed_or_not() {
        let db = ReflectionDatabase::shared();
        let twin = |class: &str, name: &str| db.content_twin(class, name);
        assert_eq!(
            twin("MeshPart", "TextureID").as_deref(),
            Some("TextureContent")
        );
        assert_eq!(twin("Decal", "Texture").as_deref(), Some("TextureContent"));
        assert_eq!(
            twin("Sky", "SkyboxBk").as_deref(),
            Some("SkyboxBackContent")
        );
        assert_eq!(twin("Sound", "SoundId").as_deref(), Some("AudioContent"));
        assert_eq!(
            twin("AudioPlayer", "Asset").as_deref(),
            Some("AudioContent")
        );
        assert_eq!(
            twin("ShirtGraphic", "Graphic").as_deref(),
            Some("TextureContent")
        );
        assert_eq!(
            twin("WrapLayer", "HSRAssetId").as_deref(),
            Some("HSRContent")
        );
        assert_eq!(twin("Sound", "Volume"), None);
    }

    #[test]
    fn saved_contents_take_the_class_default_or_none() {
        let db = ReflectionDatabase::shared();
        let saved: Vec<_> = db.saved_contents("ParticleEmitter").collect();
        assert!(saved.contains(&(
            "TextureContent",
            Content::Uri("rbxasset://textures/particles/sparkles_main.dds".into())
        )));
        let mesh: Vec<_> = db
            .saved_contents("MeshPart")
            .map(|(name, _)| name)
            .collect();
        assert!(mesh.contains(&"MeshContent") && mesh.contains(&"TextureContent"));
        // Never saved, so never written.
        assert!(!db
            .saved_contents("Decal")
            .any(|(name, _)| name == "ColorMapContent"));
        assert!(db
            .saved_contents("MeshPart")
            .all(|(_, content)| content == Content::None));
    }

    /// How Studio 0.751 saves a `Sound` and a `MeshPart`.
    #[test]
    fn an_instance_with_only_the_content_half_gets_its_content_id() {
        let mut dom = WeakDom::new();
        let uri = |s: &str| Variant::Content(Content::Uri(s.to_owned()));
        let mut add = |class: &str, pairs: Vec<(&str, Variant)>| {
            let referent = Ref::new(dom.next_ref());
            let mut instance = Instance::new(referent, class, class);
            for (name, value) in pairs {
                instance.properties_mut().insert(name.into(), value);
            }
            dom.insert(instance);
            referent
        };
        let sound = add("Sound", vec![("AudioContent", uri("rbxassetid://1"))]);
        let mesh = add(
            "MeshPart",
            vec![
                ("MeshContent", uri("rbxassetid://2")),
                ("TextureContent", Variant::Content(Content::None)),
            ],
        );
        let both = add(
            "Decal",
            vec![
                ("Texture", Variant::String("rbxassetid://3".into())),
                ("TextureContent", uri("rbxassetid://3")),
            ],
        );
        let filled = ReflectionDatabase::shared().fill_content_ids(&mut dom);
        let pair = |class: &str, id: &str| (class.to_owned(), id.to_owned());
        assert_eq!(
            filled,
            [
                pair("MeshPart", "MeshId"),
                pair("MeshPart", "TextureID"),
                pair("Sound", "SoundId")
            ]
        );
        let held = |referent, name: &str| dom.get(referent).unwrap().properties()[name].clone();
        assert_eq!(
            held(sound, "SoundId"),
            Variant::String("rbxassetid://1".into())
        );
        assert_eq!(
            held(mesh, "MeshId"),
            Variant::String("rbxassetid://2".into())
        );
        assert_eq!(held(mesh, "TextureID"), Variant::String(String::new()));
        assert_eq!(
            held(both, "Texture"),
            Variant::String("rbxassetid://3".into())
        );
    }

    #[test]
    fn reconciling_brings_each_disagreeing_pair_to_one_value() {
        let db = ReflectionDatabase::shared();
        let mut dom = WeakDom::new();
        let uri = |s: &str| Variant::Content(Content::Uri(s.to_owned()));
        let string = |s: &str| Variant::String(s.to_owned());
        let mut add = |class: &str, pairs: Vec<(&str, Variant)>| {
            let referent = Ref::new(dom.next_ref());
            let mut instance = Instance::new(referent, class, class);
            for (name, value) in pairs {
                instance.properties_mut().insert(name.into(), value);
            }
            dom.insert(instance);
            referent
        };
        let trunk = add(
            "MeshPart",
            vec![
                ("TextureID", string("rbxassetid://1")),
                ("TextureContent", uri("rbxassetid://2")),
                ("MeshContent", uri("rbxassetid://3")),
            ],
        );
        let decal = add(
            "Decal",
            vec![
                ("Texture", string("rbxassetid://4")),
                ("TextureContent", Variant::Content(Content::None)),
            ],
        );
        let agreeing = add(
            "ImageLabel",
            vec![
                ("Image", string("rbxassetid://5")),
                ("ImageContent", uri("rbxassetid://5")),
            ],
        );

        let mut fixed = db.reconcile_content_twins(&mut dom);
        fixed.sort();
        assert_eq!(
            fixed,
            [
                (trunk, "TextureID".to_owned()),
                (decal, "Texture".to_owned())
            ]
        );
        let got = |r: Ref, name: &str| dom.get(r).unwrap().properties().get(name).cloned();
        assert_eq!(got(trunk, "TextureID"), Some(string("rbxassetid://2")));
        assert_eq!(got(decal, "TextureContent"), Some(uri("rbxassetid://4")));
        assert_eq!(got(agreeing, "ImageContent"), Some(uri("rbxassetid://5")));
        assert_eq!(got(trunk, "MeshId"), None);
    }
}
