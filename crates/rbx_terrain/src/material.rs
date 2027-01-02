//! The 23 materials every place's terrain has, in the order `SmoothGrid`
//! stores them.
//!
//! The order is Roblox's own terrain material table. It is the same order
//! `MaterialColors` lays its 23 colour slots out in (rbx-dom's
//! `docs/binary-strings.md`), and decoding a real place's `SmoothGrid` with it
//! gives a CrackedLava/Rock/Slate/Sandstone/Grass layering that matches what
//! the place shows. Two independent readers of the format use the same table.

/// A terrain voxel's material: the slot `SmoothGrid` stores in the low six
/// bits of a run's lead byte. The first 23 have a name and a constant here;
/// the rest are a place's own, and which material any slot is made of is up
/// to the place too (see [`crate::Palette`]).
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Material(u8);

#[allow(non_upper_case_globals)]
impl Material {
    pub const Air: Material = Material(0);
    pub const Water: Material = Material(1);
    pub const Grass: Material = Material(2);
    pub const Slate: Material = Material(3);
    pub const Concrete: Material = Material(4);
    pub const Brick: Material = Material(5);
    pub const Sand: Material = Material(6);
    pub const WoodPlanks: Material = Material(7);
    pub const Rock: Material = Material(8);
    pub const Glacier: Material = Material(9);
    pub const Snow: Material = Material(10);
    pub const Sandstone: Material = Material(11);
    pub const Mud: Material = Material(12);
    pub const Basalt: Material = Material(13);
    pub const Ground: Material = Material(14);
    pub const CrackedLava: Material = Material(15);
    pub const Asphalt: Material = Material(16);
    pub const Cobblestone: Material = Material(17);
    pub const Ice: Material = Material(18);
    pub const LeafyGrass: Material = Material(19);
    pub const Salt: Material = Material(20);
    pub const Limestone: Material = Material(21);
    pub const Pavement: Material = Material(22);
}

impl std::fmt::Debug for Material {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.is_custom() {
            true => write!(f, "Slot{}", self.0),
            false => f.write_str(self.name()),
        }
    }
}

/// `(material, name, Enum.Material value)` for every slot, in slot order.
/// The enum values come from the API dump, not from the slot numbers: the two
/// orders are unrelated.
const TABLE: [(Material, &str, u32); 23] = [
    (Material::Air, "Air", 1792),
    (Material::Water, "Water", 2048),
    (Material::Grass, "Grass", 1280),
    (Material::Slate, "Slate", 800),
    (Material::Concrete, "Concrete", 816),
    (Material::Brick, "Brick", 848),
    (Material::Sand, "Sand", 1296),
    (Material::WoodPlanks, "WoodPlanks", 528),
    (Material::Rock, "Rock", 896),
    (Material::Glacier, "Glacier", 1552),
    (Material::Snow, "Snow", 1328),
    (Material::Sandstone, "Sandstone", 912),
    (Material::Mud, "Mud", 1344),
    (Material::Basalt, "Basalt", 788),
    (Material::Ground, "Ground", 1360),
    (Material::CrackedLava, "CrackedLava", 804),
    (Material::Asphalt, "Asphalt", 1376),
    (Material::Cobblestone, "Cobblestone", 880),
    (Material::Ice, "Ice", 1536),
    (Material::LeafyGrass, "LeafyGrass", 1284),
    (Material::Salt, "Salt", 1392),
    (Material::Limestone, "Limestone", 820),
    (Material::Pavement, "Pavement", 836),
];

impl Material {
    /// How many a voxel has room for.
    pub const SLOTS: usize = 64;

    /// The ones with a name.
    pub const ALL: [Material; 23] = {
        let mut all = [Material::Air; 23];
        let mut slot = 0;
        while slot < 23 {
            all[slot] = TABLE[slot].0;
            slot += 1;
        }
        all
    };

    /// The materials a brush can lay down: everything but Air.
    pub fn paintable() -> impl Iterator<Item = Material> {
        Self::ALL.into_iter().skip(1)
    }

    pub fn from_slot(slot: u8) -> Option<Material> {
        (usize::from(slot) < Self::SLOTS).then_some(Material(slot))
    }

    /// Every slot, in order.
    pub fn slots() -> impl Iterator<Item = Material> {
        (0..Self::SLOTS as u8).map(Material)
    }

    pub fn slot(self) -> u8 {
        self.0
    }

    /// Whether this is one of a place's own slots, past the named ones.
    pub fn is_custom(self) -> bool {
        usize::from(self.0) >= TABLE.len()
    }

    fn entry(self) -> &'static (Material, &'static str, u32) {
        // What `ReadVoxels` calls a custom slot, whatever it is made of.
        TABLE
            .get(usize::from(self.0))
            .unwrap_or(&TABLE[usize::from(Material::Grass.0)])
    }

    /// The name scripts see: Grass for a custom slot.
    pub fn name(self) -> &'static str {
        self.entry().1
    }

    pub fn from_name(name: &str) -> Option<Material> {
        TABLE
            .iter()
            .find(|entry| entry.1 == name)
            .map(|entry| entry.0)
    }

    /// The `Enum.Material` value, which is what `rbx_materials` and part
    /// rendering key their textures by.
    pub fn enum_value(self) -> u32 {
        self.entry().2
    }

    pub fn from_enum_value(value: u32) -> Option<Material> {
        TABLE
            .iter()
            .find(|entry| entry.2 == value)
            .map(|entry| entry.0)
    }

    /// Anything that is neither Air nor Water: what the solid surface is made
    /// of.
    pub fn is_solid(self) -> bool {
        self > Material::Water
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_round_trip_and_the_rest_are_custom() {
        for (slot, material) in Material::ALL.iter().enumerate() {
            assert_eq!(material.slot() as usize, slot);
            assert_eq!(Material::from_slot(slot as u8), Some(*material));
            assert_eq!(Material::from_name(material.name()), Some(*material));
            assert_eq!(
                Material::from_enum_value(material.enum_value()),
                Some(*material)
            );
        }
        let custom = Material::from_slot(23).unwrap();
        assert!(custom.is_custom() && custom.is_solid());
        assert_eq!((custom.slot(), custom.name()), (23, "Grass"));
        assert_ne!(custom, Material::Grass);
        assert_eq!(Material::from_slot(64), None);
        assert_eq!(Material::Pavement.slot(), 22);
    }

    #[test]
    fn enum_values_match_the_api_dump() {
        // Spot checks on the ones whose slot and enum order differ most.
        assert_eq!(Material::WoodPlanks.enum_value(), 528);
        assert_eq!(Material::Glacier.enum_value(), 1552);
        assert_eq!(Material::Ice.enum_value(), 1536);
        assert_eq!(Material::Water.enum_value(), 2048);
    }

    #[test]
    fn only_air_and_water_are_not_solid() {
        assert!(!Material::Air.is_solid());
        assert!(!Material::Water.is_solid());
        assert!(Material::paintable().all(|m| m != Material::Air));
        assert!(Material::Grass.is_solid());
    }
}
