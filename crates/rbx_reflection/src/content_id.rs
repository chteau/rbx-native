//! Legacy ContentId properties (`Decal.Texture`, `MeshPart.MeshId`): saved as
//! a String, read as `""` when unset, and given their default only under a
//! newer `Content` twin (`TextureContent`, `MeshContent`).
//!
//! Release 645 split the two: a dump from before it spells every ContentId
//! `Content` and lists none of the true Content properties, while the bundled
//! one, like any newer dump, spells them `ContentId`. Whichever spelling the
//! dump uses is the one matched here.

use rbx_dom::{Content, Variant};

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
}
