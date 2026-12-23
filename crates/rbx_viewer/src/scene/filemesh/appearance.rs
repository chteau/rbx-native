//! The `SurfaceAppearance` child of a `MeshPart`: a PBR map set authored in the
//! mesh's own UVs, which replaces both the mesh's `TextureID` and the texture
//! pack the part's `BasePart.Material` would otherwise project onto it.
//!
//! Pure DOM extraction like the rest of `scene`; `renderer::filemesh::appearance`
//! uploads what this names.

use std::collections::HashMap;
use std::sync::Arc;

use rbx_assets::AssetRef;
use rbx_dom::{Instance, Variant, WeakDom};
use rbx_materials::MapKind;

use crate::assets::Image;
use crate::scene::material::property_of;

const CLASS: &str = "SurfaceAppearance";
/// `Enum.AlphaMode.Transparency`. The other value, 0, is `Overlay`.
const TRANSPARENCY: u32 = 1;
/// `Enum.ResamplerMode.Pixelated`; `Default` (filtered) is 0.
const PIXELATED: u32 = 1;

/// What the `ColorMap`'s alpha channel is taken to mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum AlphaMode {
    /// The part's own `Color` shows through wherever the map is not opaque.
    #[default]
    Overlay,
    /// The alpha is real transparency and the surface has to be blended.
    Transparency,
}

/// One `SurfaceAppearance`, reduced to what the renderer needs.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Appearance {
    /// The four maps in [`MapKind::ALL`] order, so the GPU side indexes them
    /// exactly as it indexes a material pack.
    pub(crate) maps: [Option<AssetRef>; 4],
    pub(crate) alpha_mode: AlphaMode,
    /// `SurfaceAppearance.Color`, linearized: a tint over the colour map.
    pub(crate) tint: [f32; 3],
    /// `EmissiveMaskContent`: a grayscale mask, black where the surface does
    /// not glow and white where it does.
    pub(crate) emissive_mask: Option<AssetRef>,
    /// `EmissiveTint` (linearized) times `EmissiveStrength`.
    pub(crate) emissive: [f32; 3],
    /// `ResampleMode.Pixelated`: every map is sampled nearest.
    pub(crate) pixelated: bool,
}

/// The emissive colour multiplier; a negative or non-finite strength glows
/// nowhere rather than subtracting light.
fn emissive_color(tint: [f32; 3], strength: f32) -> [f32; 3] {
    let strength = if strength.is_finite() && strength > 0.0 {
        strength
    } else {
        0.0
    };
    tint.map(|channel| channel * strength)
}

impl Appearance {
    /// Every image it samples.
    pub(super) fn images(&self) -> impl Iterator<Item = &AssetRef> {
        self.maps.iter().flatten().chain(&self.emissive_mask)
    }

    /// The same set with every map that failed to download dropped, so the GPU
    /// side only ever sees references it can upload.
    pub(super) fn resolved(&self, images: &HashMap<AssetRef, Arc<Image>>) -> Appearance {
        let maps = self
            .maps
            .clone()
            .map(|map| map.filter(|reference| images.contains_key(reference)));
        // The alpha mode describes the colour map, so once that map is gone
        // there is nothing left to blend, and Overlay is the mode whose
        // neutral fallback leaves the part's own colour alone.
        let alpha_mode = match maps[MapKind::Color.index()] {
            Some(_) => self.alpha_mode,
            None => AlphaMode::Overlay,
        };

        Appearance {
            maps,
            alpha_mode,
            tint: self.tint,
            emissive_mask: self
                .emissive_mask
                .clone()
                .filter(|reference| images.contains_key(reference)),
            emissive: self.emissive,
            pixelated: self.pixelated,
        }
    }

    /// Whether its instances belong in the blended pass: only `Transparency`
    /// reads the colour map's alpha as transparency, and only a map that
    /// actually carries one changes anything.
    pub(crate) fn is_translucent(&self, images: &HashMap<AssetRef, Arc<Image>>) -> bool {
        self.alpha_mode == AlphaMode::Transparency
            && self.maps[MapKind::Color.index()]
                .as_ref()
                .and_then(|reference| images.get(reference))
                .is_some_and(|image| image.has_alpha())
    }
}

/// Reads the first `SurfaceAppearance` child of a part.
///
/// Studio only ever creates one; a file carrying several (the fixture's `Head`
/// does) is resolved the way the engine resolves it, by keeping the first.
pub(crate) fn of(dom: &WeakDom, part: &Instance) -> Option<Appearance> {
    let child = part.children().iter().find_map(|&referent| {
        let child = dom.get(referent)?;
        (child.class() == CLASS).then_some(child)
    })?;
    let properties = child.properties();

    // `TexturePack` is deliberately not read: it is the layered-clothing bundle
    // these four maps were unpacked from, so following it would paint twice.
    // Roblox's own import leaves the legacy map empty and names the image
    // in its `Content` twin (`ColorMapContent`).
    let maps = MapKind::ALL.map(|kind| {
        let legacy = property_of(kind);
        [legacy.to_owned(), format!("{legacy}Content")]
            .iter()
            .find_map(|key| super::parsed_asset_ref(properties.get(key.as_str())?))
    });
    let alpha_mode = match properties.get("AlphaMode") {
        Some(&Variant::Enum(TRANSPARENCY)) => AlphaMode::Transparency,
        _ => AlphaMode::Overlay,
    };
    let tint = match properties.get("Color") {
        Some(&Variant::Color3(color)) => {
            [color.r, color.g, color.b].map(crate::scene::srgb_to_linear)
        }
        _ => [1.0; 3],
    };

    let emissive_tint = match properties.get("EmissiveTint") {
        Some(&Variant::Color3(color)) => {
            [color.r, color.g, color.b].map(crate::scene::srgb_to_linear)
        }
        _ => [1.0; 3],
    };
    let strength = match properties.get("EmissiveStrength") {
        Some(&Variant::Float32(value)) => value,
        _ => 1.0,
    };

    Some(Appearance {
        maps,
        alpha_mode,
        tint,
        emissive_mask: properties
            .get("EmissiveMaskContent")
            .and_then(super::parsed_asset_ref),
        emissive: emissive_color(emissive_tint, strength),
        pixelated: matches!(
            properties.get("ResampleMode"),
            Some(&Variant::Enum(PIXELATED))
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_mode_pixelated_is_read() {
        let mut dom = WeakDom::new();
        let part = dom.new_instance("MeshPart", "Mesh", None);
        let appearance = dom.new_instance(CLASS, CLASS, Some(part));
        let read = |dom: &WeakDom| of(dom, dom.get(part).unwrap()).unwrap().pixelated;
        assert!(!read(&dom));
        dom.set_property(appearance, "ResampleMode", Variant::Enum(PIXELATED))
            .unwrap();
        assert!(read(&dom));
    }

    #[test]
    fn strength_scales_the_tint() {
        assert_eq!(emissive_color([1.0, 0.0, 0.0], 2.0), [2.0, 0.0, 0.0]);
    }

    #[test]
    fn default_emissive_is_white_at_unit_strength() {
        assert_eq!(emissive_color([1.0; 3], 1.0), [1.0; 3]);
    }

    #[test]
    fn negative_or_non_finite_strength_is_no_glow() {
        assert_eq!(emissive_color([1.0; 3], -3.0), [0.0; 3]);
        assert_eq!(emissive_color([1.0; 3], f32::NAN), [0.0; 3]);
        assert_eq!(emissive_color([1.0; 3], f32::INFINITY), [0.0; 3]);
    }
}
