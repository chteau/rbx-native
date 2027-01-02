//! What each of the 64 slots a voxel can name is: `Terrain.Materials`, which
//! custom terrain materials (`Terrain:SetMaterialSlot`) live in, beside the
//! older `MaterialColors`.
//!
//! Roblox documents neither the property nor its bytes. Read from places
//! Studio 0.751 saved: a shared string of little-endian words, a version (1)
//! and how many slots follow, then for each its number, its colour as three
//! bytes, its base's `Enum.Material` value and its `MaterialVariant`'s name
//! after the name's length. Slots nobody set are left out; Air and Water
//! never appear.

use crate::{Material, MaterialColors};

const VERSION: u32 = 1;

/// How Studio writes a slot that was reset: the ground made of it stays, and
/// is drawn in glowing magenta. Nothing but these three says so.
const INVALID_COLOR: [u8; 3] = [0xff, 0x00, 0xfe];
const INVALID_BASE: Material = Material::Sand;
const INVALID_VARIANT: &str = "__RBX_InvalidMaterialVariant__";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    /// One of the materials with a name ([`Material::ALL`]).
    pub base: Material,
    /// A `MaterialVariant`'s name, empty for `base` itself.
    pub variant: String,
    pub color: [u8; 3],
}

impl Look {
    fn invalid() -> Look {
        Look {
            base: INVALID_BASE,
            variant: INVALID_VARIANT.to_owned(),
            color: INVALID_COLOR,
        }
    }

    pub fn is_invalid(&self) -> bool {
        self.variant == INVALID_VARIANT
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    /// What `GetMaterialColor` answers. Setting a slot leaves it alone.
    colors: MaterialColors,
    /// By slot, `None` for one never set.
    looks: Vec<Option<Look>>,
    /// Whether the place has a `Materials` of its own, or needs one now.
    stored: bool,
}

impl From<MaterialColors> for Palette {
    /// A place without `Materials`: the default slots in its colours.
    fn from(colors: MaterialColors) -> Self {
        let look = |slot| {
            let base = Material::from_slot(slot).filter(|m| m.is_solid() && !m.is_custom())?;
            Some(Look {
                base,
                variant: String::new(),
                color: colors.get(base),
            })
        };
        Palette {
            colors,
            looks: (0..Material::SLOTS as u8).map(look).collect(),
            stored: false,
        }
    }
}

impl Default for Palette {
    fn default() -> Self {
        MaterialColors::default().into()
    }
}

impl Palette {
    /// `materials` are `Terrain.Materials`' bytes, empty without it. Ones that
    /// make no sense are as good as none.
    pub fn new(colors: MaterialColors, materials: &[u8]) -> Palette {
        let mut palette = Palette::from(colors);
        if let Some(looks) = decode(materials) {
            palette.looks = looks;
            palette.stored = true;
        }
        palette
    }

    /// `Terrain.Materials`, `None` for a place that has no use for it.
    pub fn encode(&self) -> Option<Vec<u8>> {
        if !self.stored {
            return None;
        }
        let set = || (self.looks.iter().enumerate()).filter_map(|(at, l)| Some((at, l.as_ref()?)));
        let mut out = Vec::new();
        out.extend(VERSION.to_le_bytes());
        out.extend((set().count() as u32).to_le_bytes());
        for (slot, look) in set() {
            out.extend((slot as u32).to_le_bytes());
            out.extend(look.color);
            out.extend(look.base.enum_value().to_le_bytes());
            out.extend((look.variant.len() as u32).to_le_bytes());
            out.extend(look.variant.as_bytes());
        }
        Some(out)
    }

    pub fn colors(&self) -> &MaterialColors {
        &self.colors
    }

    /// `SetMaterialColor`: the material's colour, and its own slot's as long
    /// as that is still made of it. Custom slots of it keep theirs.
    pub fn set_color(&mut self, material: Material, color: [u8; 3]) {
        self.colors.set(material, color);
        if let Some(Some(look)) = self.looks.get_mut(usize::from(material.slot())) {
            if look.base == material && !look.is_invalid() {
                look.color = color;
            }
        }
    }

    /// Whether voxels may be written as `material`.
    pub fn is_set(&self, material: Material) -> bool {
        !material.is_solid() || self.slot(material).is_some()
    }

    fn slot(&self, material: Material) -> Option<&Look> {
        self.looks.get(usize::from(material.slot()))?.as_ref()
    }

    /// What `material` is, `None` for Air, Water, and a slot that was reset
    /// or never set.
    pub fn look(&self, material: Material) -> Option<&Look> {
        self.slot(material).filter(|look| !look.is_invalid())
    }

    /// Solid slots only, and only named bases.
    pub fn set(&mut self, material: Material, look: Look) {
        let named = look.base.is_solid() && !look.base.is_custom();
        if material.is_solid() && named {
            self.looks[usize::from(material.slot())] = Some(look);
            self.stored = true;
        }
    }

    /// Air and Water can't be.
    pub fn reset(&mut self, material: Material) {
        if material.is_solid() {
            self.looks[usize::from(material.slot())] = Some(Look::invalid());
            self.stored = true;
        }
    }

    /// The named material `material` behaves as: Grass where a slot has
    /// nothing, as a ray finds in Studio.
    pub fn base(&self, material: Material) -> Material {
        match material.is_solid() {
            true => self.look(material).map_or(Material::Grass, |l| l.base),
            false => material,
        }
    }

    /// Whether any slot is made of something else than in `other`.
    pub fn differs_in_base(&self, other: &Palette) -> bool {
        Material::slots().any(|m| self.base(m) != other.base(m))
    }
}

fn decode(mut bytes: &[u8]) -> Option<Vec<Option<Look>>> {
    fn take<'a>(bytes: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
        let (taken, rest) = bytes.split_at_checked(len)?;
        *bytes = rest;
        Some(taken)
    }
    fn word(bytes: &mut &[u8]) -> Option<u32> {
        Some(u32::from_le_bytes(take(bytes, 4)?.try_into().ok()?))
    }
    if word(&mut bytes)? != VERSION {
        return None;
    }
    let mut looks = vec![None; Material::SLOTS];
    for _ in 0..word(&mut bytes)? {
        let slot = u8::try_from(word(&mut bytes)?).ok()?;
        let color = take(&mut bytes, 3)?.try_into().ok()?;
        let base = Material::from_enum_value(word(&mut bytes)?)?;
        let len = word(&mut bytes)? as usize;
        let variant = String::from_utf8_lossy(take(&mut bytes, len)?).into_owned();
        let slot = Material::from_slot(slot).filter(|m| m.is_solid())?;
        looks[usize::from(slot.slot())] = Some(Look {
            base: Some(base).filter(|m| m.is_solid())?,
            variant,
            color,
        });
    }
    bytes.is_empty().then_some(looks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(base: Material, variant: &str, color: [u8; 3]) -> Look {
        Look {
            base,
            variant: variant.into(),
            color,
        }
    }

    fn slot(slot: u8) -> Material {
        Material::from_slot(slot).unwrap()
    }

    /// Two slots out of a file Studio 0.751 saved, and one it had reset.
    #[test]
    fn studios_bytes_read_and_write_the_same() {
        let bytes = [
            &[1, 0, 0, 0, 3, 0, 0, 0][..],
            &[2, 0, 0, 0, 9, 8, 7, 0x30, 5, 0, 0, 0, 0, 0, 0],
            &[23, 0, 0, 0, 200, 40, 10, 0x14, 3, 0, 0, 5, 0, 0, 0],
            b"Lava2",
            &[30, 0, 0, 0, 0xff, 0, 0xfe, 0x10, 5, 0, 0, 30, 0, 0, 0],
            b"__RBX_InvalidMaterialVariant__",
        ]
        .concat();
        let palette = Palette::new(MaterialColors::default(), &bytes);
        let found = |at| palette.look(slot(at));
        assert_eq!(found(2), Some(&look(Material::Snow, "", [9, 8, 7])));
        let lava = look(Material::Basalt, "Lava2", [200, 40, 10]);
        assert_eq!(found(23), Some(&lava));
        assert_eq!(found(30), None);
        assert!(palette.is_set(slot(30)) && !palette.is_set(slot(31)));
        assert_eq!(palette.encode().as_deref(), Some(&bytes[..]));
        for broken in [&bytes[..40], &[], &[2, 0, 0, 0, 0, 0, 0, 0]] {
            let palette = Palette::new(MaterialColors::default(), broken);
            assert_eq!(palette, Palette::default());
            assert_eq!(palette.encode(), None);
        }
    }

    #[test]
    fn a_colour_reaches_only_its_own_slot() {
        let mut palette = Palette::default();
        palette.set(slot(40), look(Material::Basalt, "", [5; 3]));
        palette.set_color(Material::Basalt, [50, 60, 70]);
        let color = |p: &Palette, at| p.look(slot(at)).unwrap().color;
        assert_eq!(color(&palette, 40), [5; 3]);
        assert_eq!(color(&palette, 13), [50, 60, 70]);
        // Setting the slot doesn't change what the material's colour is.
        palette.set(slot(13), look(Material::Basalt, "", [1; 3]));
        assert_eq!(palette.colors().get(Material::Basalt), [50, 60, 70]);
        // Mud's slot isn't Mud any more.
        palette.set(Material::Mud, look(Material::Ice, "", [4; 3]));
        palette.set_color(Material::Mud, [6; 3]);
        assert_eq!(color(&palette, 12), [4; 3]);
        assert_eq!(palette.colors().get(Material::Mud), [6; 3]);
        assert_eq!(palette.base(Material::Mud), Material::Ice);
        palette.reset(Material::Mud);
        assert_eq!(palette.base(Material::Mud), Material::Grass);
        assert_eq!(palette.base(Material::Water), Material::Water);
    }
}
