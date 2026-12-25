//! Reading the `Decal` and `Texture` children of one BasePart, and the
//! `AdGui` children, which are the same thing in the only state this viewer
//! can draw them in.

use rbx_assets::AssetRef;
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::clothing::{self, Garment, Limb, Wardrobe};
use super::face::{self, Mapping, NormalId};
use super::FaceInstance;
use crate::scene::{self, Placement};

const DECAL_ANCESTOR: &str = "Decal";
/// The immersive-ad surface. Not a `SurfaceGui` (the two are siblings under
/// `SurfaceGuiBase`) and not a GUI tree at all: what it shows is served at
/// run time, and what it shows when nothing is served is one image on one
/// face, which is a `Decal` in all but name, so it is read as one here
/// rather than given a canvas of its own.
const AD_GUI_CLASS: &str = "AdGui";

/// `Enum.ResamplerMode.Pixelated`; `Default` (filtered) is 0.
const PIXELATED: u32 = 1;

/// Collects the face instances of one part, each projected onto the unit mesh
/// `placement` describes.
///
// A MeshPart's own MeshId/TextureID and its SurfaceAppearance are not read
// here: both belong to real mesh geometry, which `scene::filemesh` resolves and
// `renderer::filemesh` draws. A part still drawing its fallback box keeps that
// box bare rather than having a mesh texture plastered over it.
pub(super) fn faces(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    referent: Ref,
    placement: &Placement,
) -> Vec<(AssetRef, FaceInstance)> {
    let Some(part) = dom.get(referent) else {
        return Vec::new();
    };

    let no_face = scene::hides_face(dom, database, referent);
    let mut found: Vec<(AssetRef, FaceInstance)> = part
        .children()
        .iter()
        .filter(|&&child| !(no_face && dom.get(child).is_some_and(|c| c.name() == "face")))
        .filter_map(|&child| {
            if is_face_instance(dom, database, child) {
                painted(dom, child, placement)
            } else if is_ad_gui(dom, database, child) {
                advertised(dom, child, referent, placement)
            } else {
                None
            }
        })
        .collect();
    found.extend(worn(dom, referent, placement));
    let base = match part.properties().get("Color3uint8") {
        Some(&Variant::Color3uint8 { r, g, b }) => [r, g, b],
        _ => scene::FALLBACK_COLOR,
    };
    for (_, face) in &mut found {
        face.base = base;
    }
    found
}

/// Asset references reach us either as a plain string or wrapped in a `Content`,
/// depending on how old the file's serializer was.
///
/// `pub(crate)`: `scene::filemesh` reads the same `MeshId`/`TextureID` shape off
/// `MeshPart`/`SpecialMesh` properties.
pub(crate) fn asset_uri(value: &Variant) -> Option<&str> {
    match value {
        Variant::String(text) => Some(text),
        Variant::Content(rbx_dom::Content::Uri(uri)) => Some(uri),
        _ => None,
    }
}

/// A legacy ContentId property (`MeshId`, `TextureID`), or its `Content`
/// twin when the legacy one is unset: Studio now saves a MeshPart's mesh
/// and texture under `MeshContent`/`TextureContent` alone.
pub(crate) fn content_property<'a>(
    properties: &'a rbx_dom::Properties,
    legacy: &str,
) -> Option<&'a Variant> {
    let set = |value: &&Variant| asset_uri(value).is_some_and(|uri| !uri.is_empty());
    properties.get(legacy).filter(set).or_else(|| {
        let stem = legacy
            .strip_suffix("Id")
            .or_else(|| legacy.strip_suffix("ID"))
            .unwrap_or(legacy);
        properties
            .get(format!("{stem}Content").as_str())
            .filter(set)
    })
}

const EDITABLE: &str = "editable/";

/// The key a `Content::Object` property's `EditableImage`/`EditableMesh` is
/// drawn under: its pixels or triangles come from `rbx_dom::editable`, never
/// from a download.
pub(crate) fn editable_key(value: &Variant) -> Option<AssetRef> {
    match value {
        Variant::Content(rbx_dom::Content::Object(referent))
            if rbx_dom::editable::get(*referent).is_some() =>
        {
            Some(AssetRef::Thumb(format!("{EDITABLE}{}", referent.value())))
        }
        _ => None,
    }
}

/// [`editable_key`] with the object's version in it, for a 3D pass that
/// keeps what a key decoded to: an edit after the first draw then names new
/// pixels or triangles instead of finding the first ones cached.
pub(crate) fn editable_version_key(value: &Variant) -> Option<AssetRef> {
    let Variant::Content(rbx_dom::Content::Object(referent)) = value else {
        return None;
    };
    let version = rbx_dom::editable::get(*referent)?.version();
    Some(AssetRef::Thumb(format!(
        "{EDITABLE}{}@{version}",
        referent.value()
    )))
}

/// The referent an [`editable_key`] or [`editable_version_key`] names, and
/// the version the latter was taken at.
fn editable_parts(reference: &AssetRef) -> Option<(Ref, Option<u64>)> {
    let AssetRef::Thumb(key) = reference else {
        return None;
    };
    let key = key.strip_prefix(EDITABLE)?;
    let (referent, version) = match key.split_once('@') {
        Some((referent, version)) => (referent, Some(version.parse().ok()?)),
        None => (key, None),
    };
    Some((Ref::new(referent.parse().ok()?), version))
}

/// The editable object an [`editable_key`] names.
pub(crate) fn editable_of(reference: &AssetRef) -> Option<rbx_dom::editable::Editable> {
    rbx_dom::editable::get(editable_parts(reference)?.0)
}

/// Whether `reference` is an [`editable_version_key`] its object has since
/// moved past, or one whose object is gone: nothing will ask for it again.
pub(crate) fn editable_stale(reference: &AssetRef) -> bool {
    match editable_parts(reference) {
        Some((referent, Some(version))) => {
            rbx_dom::editable::get(referent).is_none_or(|editable| editable.version() != version)
        }
        _ => false,
    }
}

/// Turns one `Decal`/`Texture` into a projection onto its part's own mesh.
///
/// A `Texture` tiles every `StudsPerTile` studs while a `Decal` stretches; the
/// two are told apart by whether those properties are there at all, rather than
/// by class name, so a subclass nobody has written yet still lands on the right
/// branch.
fn painted(
    dom: &WeakDom,
    referent: Ref,
    placement: &Placement,
) -> Option<(AssetRef, FaceInstance)> {
    let instance = dom.get(referent)?;
    let properties = instance.properties();

    // A script's `EditableImage` comes through `TextureContent`.
    let reference = content_property(properties, "Texture")
        .and_then(|value| AssetRef::parse(asset_uri(value)?).ok())
        .or_else(|| {
            properties
                .get("TextureContent")
                .and_then(editable_version_key)
        })?;
    if reference == AssetRef::Empty {
        return None;
    }
    // A fresh `Instance.new("Decal")` holds no `Face` until one is set, and
    // reads as `FaceInstance.Face`'s own default; skipping it left a live
    // decal undrawn and its image never asked for (so a bad one never
    // warned), while the same decal saved and reopened drew.
    let face = match properties.get("Face") {
        Some(&Variant::Enum(raw)) => NormalId::from_ordinal(raw)?,
        _ => NormalId::Front,
    };
    // Likewise a fresh `Texture` has no tiling properties yet; it still
    // tiles at the class's own 2 studs rather than stretching like a decal.
    let tile =
        |name| number(properties.get(name)).or((instance.class() == "Texture").then_some(2.0));

    let mapping = match (tile("StudsPerTileU"), tile("StudsPerTileV")) {
        (Some(u), Some(v)) => Mapping::Tiled {
            studs: [u, v],
            offset: [
                number(properties.get("OffsetStudsU")).unwrap_or(0.0),
                number(properties.get("OffsetStudsV")).unwrap_or(0.0),
            ],
        },
        _ => Mapping::Stretched,
    };

    let alpha = 1.0
        - number(properties.get("Transparency"))
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);
    // An invisible decal still costs a draw and a texture upload, so it is
    // dropped here rather than blended away to nothing on the GPU.
    if alpha <= 0.0 {
        return None;
    }

    Some((
        reference,
        FaceInstance {
            cut: 0,
            mesh: None,
            referent,
            kind: placement.kind,
            model: placement.model,
            // The part's own extent, not the raw `size` property: a mesh child's
            // Scale and a Ball's clamp to a true sphere both change what the unit
            // mesh actually spans, and a tiled Texture is measured in studs of
            // the surface it lies on.
            projection: face::projection(face, placement.kind, placement.size, mapping),
            tint: match properties.get("Color3") {
                Some(&Variant::Color3(color)) => {
                    [color.r, color.g, color.b].map(scene::srgb_to_linear)
                }
                _ => [1.0; 3],
            },
            alpha,
            base: scene::FALLBACK_COLOR,
            pixelated: matches!(
                properties.get("ResampleMode"),
                Some(&Variant::Enum(PIXELATED))
            ),
        },
    ))
}

/// The clothes of a classic R6 limb: its cut of each garment's template on
/// each face of the box, pants first so the shirt lies over them.
///
/// Only a plain `Part` is dressed here. An R15 limb is a `MeshPart`, whose
/// UVs are not the template's: `scene::filemesh` re-maps those.
fn worn(dom: &WeakDom, referent: Ref, placement: &Placement) -> Vec<(AssetRef, FaceInstance)> {
    let Some(part) = dom.get(referent).filter(|part| part.class() == "Part") else {
        return Vec::new();
    };
    let Some(limb) = Limb::r6(part.name()) else {
        return Vec::new();
    };
    let Some(wardrobe) = dom
        .parent(referent)
        .and_then(|model| Wardrobe::of(dom, model))
    else {
        return Vec::new();
    };

    let mut faces = Vec::new();
    for (garment, layer) in wardrobe.for_limb(limb) {
        let cuts: &[NormalId] = match garment {
            Garment::Graphic => &[NormalId::Front],
            _ => &clothing::FACES,
        };
        for (index, &face) in cuts.iter().enumerate() {
            let projection = match garment {
                Garment::Graphic => clothing::whole(face),
                _ => clothing::projection(limb, face),
            };
            faces.push((
                layer.image.clone(),
                FaceInstance {
                    mesh: None,
                    referent,
                    cut: 1 + garment as u8 * 6 + index as u8,
                    kind: placement.kind,
                    model: placement.model,
                    projection,
                    tint: layer.tint.map(scene::srgb_to_linear),
                    alpha: 1.0,
                    base: scene::FALLBACK_COLOR,
                    pixelated: false,
                },
            ));
        }
    }
    faces
}

/// An `AdGui`'s own fallback image, laid on the face it adorns.
///
/// Roblox documents an ad surface as showing "the creator-supplied
/// `FallbackImage`, or a default Roblox fallback image when that property is
/// empty" whenever no ad is available, which, in a viewer that serves no
/// ads, is always. The creator's image is drawn; Roblox's own default is not
/// this project's to ship, so an `AdGui` with no `FallbackImage` draws
/// nothing rather than a stand-in for someone else's artwork.
///
/// `Adornee` is honoured only where it names the part this is a child of:
/// the decor plan is a walk of each part's own children (see [`faces`]), so
/// an ad surface adorned to a part somewhere else in the tree is left
/// undrawn rather than drawn on the wrong one.
fn advertised(
    dom: &WeakDom,
    referent: Ref,
    part: Ref,
    placement: &Placement,
) -> Option<(AssetRef, FaceInstance)> {
    let properties = dom.get(referent)?.properties();
    if !matches!(properties.get("Enabled"), None | Some(Variant::Bool(true))) {
        return None;
    }
    if let Some(Variant::Ref(adornee)) = properties.get("Adornee") {
        if *adornee != part {
            return None;
        }
    }

    let reference = AssetRef::parse(asset_uri(properties.get("FallbackImage")?)?).ok()?;
    if reference == AssetRef::Empty {
        return None;
    }
    let face = match properties.get("Face") {
        Some(&Variant::Enum(raw)) => NormalId::from_ordinal(raw)?,
        // `SurfaceGuiBase.Face`'s own default.
        _ => NormalId::Front,
    };

    Some((
        reference,
        FaceInstance {
            cut: 0,
            mesh: None,
            referent,
            kind: placement.kind,
            model: placement.model,
            projection: face::projection(face, placement.kind, placement.size, Mapping::Stretched),
            tint: [1.0; 3],
            alpha: 1.0,
            base: scene::FALLBACK_COLOR,
            pixelated: false,
        },
    ))
}

fn is_ad_gui(dom: &WeakDom, database: &ReflectionDatabase, referent: Ref) -> bool {
    dom.get(referent)
        .is_some_and(|instance| database.is_subclass_of(instance.class(), AD_GUI_CLASS))
}

fn number(value: Option<&Variant>) -> Option<f32> {
    match value? {
        Variant::Float32(v) => Some(*v),
        Variant::Float64(v) => Some(*v as f32),
        Variant::Int32(v) => Some(*v as f32),
        _ => None,
    }
}

fn is_face_instance(dom: &WeakDom, database: &ReflectionDatabase, referent: Ref) -> bool {
    dom.get(referent).is_some_and(|instance| {
        database.is_subclass_of(instance.class(), DECAL_ANCESTOR) && !is_makeup(dom, instance)
    })
}

/// Whether `decal` is face makeup: a `WrapTextureTransfer` child says its
/// image is laid in the head's own UVs, not projected onto a face of the part
/// (`scene::filemesh` paints it into the head's colour map).
pub(crate) fn is_makeup(dom: &WeakDom, decal: &rbx_dom::Instance) -> bool {
    decal.children().iter().any(|&child| {
        dom.get(child)
            .is_some_and(|child| child.class() == "WrapTextureTransfer")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uri_is_read_from_a_string_or_a_content_property() {
        let text = Variant::String("rbxassetid://1".to_string());
        assert_eq!(asset_uri(&text), Some("rbxassetid://1"));

        let content = Variant::Content(rbx_dom::Content::Uri("rbxasset://sky/sun.jpg".to_string()));
        assert_eq!(asset_uri(&content), Some("rbxasset://sky/sun.jpg"));

        assert_eq!(asset_uri(&Variant::Float32(1.0)), None);
        assert_eq!(asset_uri(&Variant::Content(rbx_dom::Content::None)), None);
    }

    #[test]
    fn an_unset_content_id_falls_back_to_its_content_twin() {
        let uri = |s: &str| Variant::Content(rbx_dom::Content::Uri(s.to_string()));
        let mut properties = rbx_dom::Properties::new();
        properties.insert("MeshId".into(), Variant::String(String::new()));
        properties.insert("MeshContent".into(), uri("rbxassetid://7"));
        properties.insert("TextureContent".into(), uri("rbxassetid://8"));
        let read = |name| content_property(&properties, name).and_then(asset_uri);
        assert_eq!(read("MeshId"), Some("rbxassetid://7"));
        assert_eq!(read("TextureID"), Some("rbxassetid://8"));
        properties.insert("MeshId".into(), Variant::String("rbxassetid://9".into()));
        assert_eq!(
            content_property(&properties, "MeshId").and_then(asset_uri),
            Some("rbxassetid://9")
        );
    }

    fn r6_character(pants: &str, shirt: &str, graphic: &str) -> (WeakDom, Ref) {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let model = dom.new_instance("Model", "Rig", Some(workspace));
        for (class, key, value) in [
            ("Pants", "PantsTemplate", pants),
            ("Shirt", "ShirtTemplate", shirt),
            ("ShirtGraphic", "Graphic", graphic),
        ] {
            let cloth = dom.new_instance(class, class, Some(model));
            dom.set_property(
                cloth,
                key,
                Variant::Content(rbx_dom::Content::Uri(value.to_string())),
            )
            .unwrap();
        }
        let torso = dom.new_instance("Part", "Torso", Some(model));
        (dom, torso)
    }

    fn unit_placement() -> Placement {
        Placement {
            kind: crate::scene::ShapeKind::Box,
            model: glam::Mat4::IDENTITY,
            size: glam::Vec3::ONE,
        }
    }

    /// Classic clothing is not a decal, but an R6 limb wears it as six of them.
    #[test]
    fn an_r6_torso_wears_pants_then_shirt_then_graphic() {
        let (dom, torso) = r6_character(
            "http://www.roblox.com/asset/?id=3 ",
            "rbxassetid://2",
            "rbxassetid://1",
        );
        let database = ReflectionDatabase::embedded();
        let drawn = faces(&dom, &database, torso, &unit_placement());
        let images: Vec<_> = drawn.iter().map(|(image, _)| image.clone()).collect();

        assert_eq!(drawn.len(), 13);
        assert_eq!(images[0], AssetRef::Id(3));
        assert_eq!(images[6], AssetRef::Id(2));
        assert_eq!(images[12], AssetRef::Id(1));
        // The torso's front cell of the 585x559 template.
        let front = &drawn[6..12]
            .iter()
            .find(|(_, face)| (face.projection.normal - glam::Vec3::NEG_Z).length() < 1e-5)
            .unwrap()
            .1
            .projection;
        assert!((front.uv_offset[0] - 231.0 / 585.0).abs() < 1e-5);
        assert!((front.uv_scale[1] - 128.0 / 559.0).abs() < 1e-5);
    }

    /// Legs take pants only, and a part that is not a limb takes nothing.
    #[test]
    fn legs_are_not_shirted_and_other_parts_are_not_dressed() {
        let (mut dom, torso) = r6_character("rbxassetid://3", "rbxassetid://2", "");
        let model = dom.parent(torso).unwrap();
        let leg = dom.new_instance("Part", "Left Leg", Some(model));
        let hat = dom.new_instance("Part", "Handle", Some(model));
        let database = ReflectionDatabase::embedded();
        let legs = faces(&dom, &database, leg, &unit_placement());
        assert_eq!(legs.len(), 6);
        assert!(legs.iter().all(|(image, _)| *image == AssetRef::Id(3)));
        assert!(faces(&dom, &database, hat, &unit_placement()).is_empty());
    }

    /// A Decal or Texture made with `Instance.new` and only its image set
    /// draws on the Front face, and the Texture tiles at 2 studs.
    #[test]
    fn a_fresh_decal_and_texture_draw_on_the_front_face() {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let part = dom.new_instance("Part", "Wall", Some(workspace));
        for class in ["Decal", "Texture"] {
            let made = dom.new_instance(class, class, Some(part));
            dom.set_property(made, "Texture", Variant::String("rbxassetid://9".into()))
                .unwrap();
        }
        let database = ReflectionDatabase::embedded();
        let placement = Placement {
            kind: crate::scene::ShapeKind::Box,
            model: glam::Mat4::from_scale(glam::Vec3::new(8.0, 4.0, 1.0)),
            size: glam::Vec3::new(8.0, 4.0, 1.0),
        };

        let drawn = faces(&dom, &database, part, &placement);
        assert_eq!(drawn.len(), 2);
        for (image, face) in &drawn {
            assert_eq!(*image, AssetRef::Id(9));
            assert!((face.projection.normal - glam::Vec3::NEG_Z).length() < 1e-5);
        }
        // Stretched once across the face for the decal, 4 tiles across the
        // 8-stud face for the texture.
        assert_eq!(drawn[0].1.projection.uv_scale[0], 1.0);
        assert!((drawn[1].1.projection.uv_scale[0] - 4.0).abs() < 1e-5);
    }

    /// Studio 0.751 (issue #631): an R6 rig wearing a dynamic head keeps the
    /// classic `face` decal on its `Head`, and draws it nowhere, because the
    /// head's `SpecialMesh` is tagged `NoFace`. Without the tag, or out of
    /// the rig, the decal draws.
    #[test]
    fn a_no_face_head_of_an_r6_rig_hides_its_face_decal() {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let rig = dom.new_instance("Model", "Rig", Some(workspace));
        dom.new_instance("Humanoid", "Humanoid", Some(rig));
        let mut head = |parent, tags: &str| {
            let head = dom.new_instance("Part", "Head", Some(parent));
            let face = dom.new_instance("Decal", "face", Some(head));
            dom.set_property(face, "Texture", Variant::String("rbxassetid://9".into()))
                .unwrap();
            let mesh = dom.new_instance("SpecialMesh", "Mesh", Some(head));
            dom.set_property(mesh, "Tags", Variant::String(tags.into()))
                .unwrap();
            head
        };
        let heads = [
            (head(rig, "NoFace"), 0),
            (head(rig, ""), 1),
            (head(workspace, "NoFace"), 1),
        ];
        let database = ReflectionDatabase::embedded();
        for (head, drawn) in heads {
            assert_eq!(faces(&dom, &database, head, &unit_placement()).len(), drawn);
        }
    }

    /// `ResampleMode.Pixelated` on a Decal or Texture marks its face; the
    /// default (and a file that never wrote it) stays filtered.
    #[test]
    fn resample_mode_pixelated_marks_the_face() {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let part = dom.new_instance("Part", "Wall", Some(workspace));
        for (class, mode) in [("Decal", Some(1)), ("Texture", Some(0)), ("Texture", None)] {
            let made = dom.new_instance(class, class, Some(part));
            dom.set_property(made, "Texture", Variant::String("rbxassetid://9".into()))
                .unwrap();
            if let Some(mode) = mode {
                dom.set_property(made, "ResampleMode", Variant::Enum(mode))
                    .unwrap();
            }
        }
        let database = ReflectionDatabase::embedded();

        let drawn = faces(&dom, &database, part, &unit_placement());
        let flags: Vec<bool> = drawn.iter().map(|(_, face)| face.pixelated).collect();
        assert_eq!(flags, vec![true, false, false]);
    }

    /// A Decal showing a script's `EditableImage` through `TextureContent`
    /// draws it, under a key that moves with each edit so the edit is
    /// redrawn, and the key it had before reads as stale.
    #[test]
    fn a_decal_draws_an_editable_image_and_its_edits() {
        use rbx_dom::editable::{lock, publish, Editable, Pixels};
        let pixels = std::sync::Arc::new(std::sync::Mutex::new(Pixels {
            width: 1,
            height: 1,
            rgba: vec![255; 4],
            version: 1,
        }));
        let image = publish(Editable::Image(pixels.clone()));
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let part = dom.new_instance("Part", "Wall", Some(workspace));
        let decal = dom.new_instance("Decal", "Decal", Some(part));
        dom.set_property(decal, "Texture", Variant::String(String::new()))
            .unwrap();
        dom.set_property(
            decal,
            "TextureContent",
            Variant::Content(rbx_dom::Content::Object(image)),
        )
        .unwrap();
        let database = ReflectionDatabase::embedded();

        let first = faces(&dom, &database, part, &unit_placement());
        assert_eq!(first.len(), 1);
        let before = first[0].0.clone();
        assert!(matches!(editable_of(&before), Some(Editable::Image(_))));
        assert!(!editable_stale(&before));

        lock(&pixels).version = 2;
        let after = faces(&dom, &database, part, &unit_placement())[0].0.clone();
        assert_ne!(after, before);
        assert!(editable_stale(&before));
        assert!(!editable_stale(&after));
        rbx_dom::editable::withdraw(image);
        assert!(editable_stale(&after));
    }

    /// A place with an ad surface on it draws the creator's own fallback
    /// image on the face it adorns, since this viewer serves no ads, and
    /// draws nothing at all where the creator supplied none.
    #[test]
    fn an_ad_surface_draws_its_fallback_image_on_its_own_face() {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let part = dom.new_instance("Part", "Billboard", Some(workspace));
        let ad = dom.new_instance("AdGui", "AdGui", Some(part));
        let database = ReflectionDatabase::embedded();
        let placement = Placement {
            kind: crate::scene::ShapeKind::Box,
            model: glam::Mat4::from_scale(glam::Vec3::new(20.0, 10.0, 1.0)),
            size: glam::Vec3::new(20.0, 10.0, 1.0),
        };

        assert!(
            faces(&dom, &database, part, &placement).is_empty(),
            "no fallback image, nothing to draw"
        );

        dom.set_property(
            ad,
            "FallbackImage",
            Variant::Content(rbx_dom::Content::Uri("rbxassetid://12345".to_string())),
        )
        .unwrap();
        // `NormalId.Right`, from the API dump.
        dom.set_property(ad, "Face", Variant::Enum(0)).unwrap();

        let drawn = faces(&dom, &database, part, &placement);
        assert_eq!(drawn.len(), 1);
        assert_eq!(drawn[0].0, AssetRef::Id(12345));
        assert_eq!(drawn[0].1.referent, ad);
        assert_eq!(drawn[0].1.alpha, 1.0);
        // On the face it named, pointing out of the part's own +X.
        assert!((drawn[0].1.projection.normal - glam::Vec3::X).length() < 1e-5);
    }

    /// An ad surface adorned to another part belongs to that part, not to
    /// the one it happens to be parented under.
    #[test]
    fn an_ad_surface_adorned_elsewhere_is_not_drawn_here() {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let part = dom.new_instance("Part", "Holder", Some(workspace));
        let other = dom.new_instance("Part", "Other", Some(workspace));
        let ad = dom.new_instance("AdGui", "AdGui", Some(part));
        dom.set_property(
            ad,
            "FallbackImage",
            Variant::Content(rbx_dom::Content::Uri("rbxassetid://12345".to_string())),
        )
        .unwrap();
        dom.set_property(ad, "Adornee", Variant::Ref(other))
            .unwrap();

        let placement = Placement {
            kind: crate::scene::ShapeKind::Box,
            model: glam::Mat4::IDENTITY,
            size: glam::Vec3::ONE,
        };
        assert!(faces(&dom, &ReflectionDatabase::embedded(), part, &placement).is_empty());
    }

    #[test]
    fn numbers_are_read_whatever_width_the_file_stored_them_at() {
        assert_eq!(number(Some(&Variant::Float32(8.0))), Some(8.0));
        assert_eq!(number(Some(&Variant::Float64(8.0))), Some(8.0));
        assert_eq!(number(Some(&Variant::Int32(8))), Some(8.0));
        assert_eq!(number(Some(&Variant::Bool(true))), None);
        assert_eq!(number(None), None);
    }
}
