//! Our own materials, painted from noise the first time a place wears them.
//!
//! Every built-in material Roblox draws with pictures has one here under the
//! same name: a colour map that multiplies the part's own `Color` (so it
//! stays close to white and close to grey), a normal map, a roughness map
//! and, for the metals, a metalness map. All of them repeat seamlessly.

mod built;
mod canvas;
mod earth;
mod metal;
mod soft;
mod stone;
mod tone;
mod wood;

pub use tone::{before_2022, on_ground};

use std::sync::{Arc, Mutex, OnceLock};

use crate::noise::Field;
use crate::Pixels;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Map {
    Color,
    Normal,
    Metalness,
    Roughness,
}

impl Map {
    pub const ALL: [Map; 4] = [Map::Color, Map::Normal, Map::Metalness, Map::Roughness];

    pub fn name(self) -> &'static str {
        match self {
            Map::Color => "color",
            Map::Normal => "normal",
            Map::Metalness => "metalness",
            Map::Roughness => "roughness",
        }
    }
}

/// One of our materials.
pub struct Material {
    /// As `Enum.Material` writes it.
    pub name: &'static str,
    /// How many studs the pictures cover before they repeat. Ours, wider
    /// than Roblox's where a short repeat would show.
    pub studs_per_tile: f32,
    metal: bool,
    /// Drawn shifted from patch to patch so no repeat shows, for
    /// what nature or a paving machine laid with no pattern to keep.
    pub organic: bool,
    paint: fn(usize) -> Surface,
}

impl Material {
    /// Whether it has this map; one without is no metal at all.
    pub fn has(&self, map: Map) -> bool {
        map != Map::Metalness || self.metal
    }

    /// Where `map` answers under `rbxasset://`.
    pub fn path(&self, map: Map) -> String {
        let name = self.name.to_ascii_lowercase();
        format!("{}materials/{name}/{}", crate::PREFIX, map.name())
    }
}

const fn material(
    name: &'static str,
    studs_per_tile: f32,
    paint: fn(usize) -> Surface,
) -> Material {
    Material {
        name,
        studs_per_tile,
        metal: false,
        organic: false,
        paint,
    }
}

const fn organic(name: &'static str, studs_per_tile: f32, paint: fn(usize) -> Surface) -> Material {
    Material {
        organic: true,
        ..material(name, studs_per_tile, paint)
    }
}

const fn metal(name: &'static str, studs_per_tile: f32, paint: fn(usize) -> Surface) -> Material {
    Material {
        metal: true,
        ..material(name, studs_per_tile, paint)
    }
}

static MATERIALS: [Material; 41] = [
    organic("Asphalt", 10., built::asphalt),
    organic("Basalt", 12., stone::basalt),
    material("Brick", 6., built::brick),
    material("Cardboard", 8., soft::cardboard),
    material("Carpet", 4., soft::carpet),
    material("CeramicTiles", 8., built::ceramic_tiles),
    material("ClayRoofTiles", 8., built::clay_roof_tiles),
    material("Cobblestone", 9., stone::cobblestone),
    organic("Concrete", 14., built::concrete),
    metal("CorrodedMetal", 12., metal::corroded),
    material("CrackedLava", 14., stone::cracked_lava),
    metal("DiamondPlate", 4., metal::diamond_plate),
    material("Fabric", 3., soft::fabric),
    metal("Foil", 8., metal::foil),
    material("Glacier", 16., stone::glacier),
    material("Glass", 14., built::glass),
    organic("Granite", 7., stone::granite),
    organic("Grass", 8., earth::grass),
    organic("Ground", 11., earth::ground),
    material("Ice", 14., stone::ice),
    organic("LeafyGrass", 9., earth::leafy_grass),
    material("Leather", 4., soft::leather),
    organic("Limestone", 12., stone::limestone),
    material("Marble", 14., stone::marble),
    metal("Metal", 8., metal::brushed),
    organic("Mud", 11., earth::mud),
    material("Pavement", 10., built::pavement),
    organic("Pebble", 7., earth::pebble),
    organic("Plaster", 12., built::plaster),
    organic("Rock", 14., stone::rock),
    material("RoofShingles", 8., built::roof_shingles),
    material("Rubber", 4., soft::rubber),
    organic("Salt", 10., earth::salt),
    organic("Sand", 10., earth::sand),
    material("Sandstone", 12., stone::sandstone),
    organic("Slate", 10., stone::slate),
    organic("Snow", 12., earth::snow),
    material("Wood", 8., wood::wood),
    material("WoodPlanks", 8., wood::planks),
    // Studio's plastic has a grain too fine to see, so ours are bare; the
    // two rows keep the list whole.
    material("Plastic", 10., built::plastic),
    material("SmoothPlastic", 10., built::plastic),
];

pub fn all() -> impl Iterator<Item = &'static Material> {
    MATERIALS.iter().filter(|m| !is_bare(m))
}

fn is_bare(material: &Material) -> bool {
    matches!(material.name, "Plastic" | "SmoothPlastic")
}

/// Our material for `Enum.Material`'s `name`, in any case. `None` for the
/// ones that are nothing but the part's colour (the plastics, `Neon`,
/// `ForceField`, `Air`, `Water`).
pub fn material_named(name: &str) -> Option<&'static Material> {
    all().find(|m| m.name.eq_ignore_ascii_case(name))
}

/// What a painter makes of a material.
pub(crate) struct Surface {
    /// Studs above the lowest point, or thereabouts.
    height: Field,
    /// Linear light, what the part's colour is multiplied by.
    color: Vec<[f32; 3]>,
    roughness: Field,
    metalness: Option<Field>,
    /// How much hollows darken, per stud below what is around them.
    hollows: f32,
}

impl Surface {
    fn new(
        height: Field,
        hollows: f32,
        color: impl Fn(usize) -> [f32; 3],
        roughness: impl Fn(usize) -> f32,
    ) -> Surface {
        let count = height.values.len();
        Surface {
            color: (0..count).map(color).collect(),
            roughness: Field {
                side: height.side,
                values: (0..count).map(roughness).collect(),
            },
            metalness: None,
            hollows,
            height,
        }
    }

    fn metal(mut self, metalness: impl Fn(usize) -> f32) -> Surface {
        self.metalness = Some(Field {
            side: self.height.side,
            values: (0..self.height.values.len()).map(metalness).collect(),
        });
        self
    }
}

/// The four pictures of a material, in [`Map::ALL`] order.
type Drawn = [Option<Arc<Pixels>>; 4];

fn drawn(material: &Material, side: usize) -> Drawn {
    let mut surface = (material.paint)(side);
    tone::set(material.name, &mut surface);
    let pixel = material.studs_per_tile / side as f32;
    [
        Some(color_map(&surface)),
        Some(normal_map(&surface.height, pixel)),
        surface.metalness.as_ref().map(grey_map),
        Some(grey_map(&surface.roughness)),
    ]
    .map(|map| map.map(Arc::new))
}

fn color_map(surface: &Surface) -> Pixels {
    let height = &surface.height;
    let around = height.blurred((height.side / 128).max(1));
    let encode = encode_table();
    let mut rgba = Vec::with_capacity(height.values.len() * 4);
    for ((color, h), around) in surface.color.iter().zip(&height.values).zip(&around.values) {
        let below = (around - h) * surface.hollows;
        // Crests catch a little more light than flat ground does.
        let shade = match below > 0. {
            true => 1. / (1. + below + below * below),
            false => 1. + 0.25 * (-below).min(0.6),
        };
        rgba.extend(
            color.map(|c| encode[((c * shade).clamp(0., 1.) * (encode.len() - 1) as f32) as usize]),
        );
        rgba.push(u8::MAX);
    }
    Pixels::square(height.side, rgba)
}

/// Linear light to sRGB bytes, looked up: `powf` per pixel is most of a
/// material's cost otherwise.
fn encode_table() -> &'static [u8; 4096] {
    static TABLE: OnceLock<[u8; 4096]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            let c = (i as f32 + 0.5) / 4096.;
            let encoded = match c <= 0.003_130_8 {
                true => c * 12.92,
                false => 1.055 * c.powf(1. / 2.4) - 0.055,
            };
            (encoded * 255.).round() as u8
        })
    })
}

/// `pixel` is a pixel's width in studs, as `height` counts.
fn normal_map(height: &Field, pixel: f32) -> Pixels {
    let side = height.side;
    let v = &height.values;
    let mut rgba = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        let (above, below) = (((y + side - 1) % side) * side, ((y + 1) % side) * side);
        for x in 0..side {
            let row = y * side;
            let dx = v[row + (x + 1) % side] - v[row + (x + side - 1) % side];
            let dy = v[below + x] - v[above + x];
            // Red to the right, green up the picture.
            let (nx, ny) = (-dx / (2. * pixel), dy / (2. * pixel));
            let length = (nx * nx + ny * ny + 1.).sqrt();
            let byte = |c: f32| ((c / length * 0.5 + 0.5) * 255.).round() as u8;
            rgba.extend([byte(nx), byte(ny), byte(1.), u8::MAX]);
        }
    }
    Pixels::square(side, rgba)
}

fn grey_map(values: &Field) -> Pixels {
    let mut rgba = Vec::with_capacity(values.values.len() * 4);
    for v in &values.values {
        let byte = (v.clamp(0., 1.) * 255.).round() as u8;
        rgba.extend([byte, byte, byte, u8::MAX]);
    }
    Pixels::square(values.side, rgba)
}

/// A material's maps, painted together and asked for one after the other,
/// often from several threads at once. Each is let go of as it is handed out.
#[derive(Default)]
struct Set {
    maps: Mutex<Option<Drawn>>,
}

/// How many sets wait for the rest of their maps to be asked for. Nobody may
/// ever ask: a material's colour put on a sign, say.
const WAITING: usize = 16;

/// `material`'s `map`, `side` pixels square.
pub fn draw(material: &'static Material, map: Map, side: u32) -> Option<Arc<Pixels>> {
    type Sets = Vec<((&'static str, u32), Arc<Set>)>;
    static SETS: Mutex<Sets> = Mutex::new(Vec::new());
    if !material.has(map) {
        return None;
    }
    let key = (material.name, side);
    let sets = || SETS.lock().unwrap_or_else(|e| e.into_inner());
    let set = {
        let mut sets = sets();
        match sets.iter().find(|(of, _)| *of == key) {
            Some((_, set)) => set.clone(),
            None => {
                if sets.len() >= WAITING {
                    sets.remove(0);
                }
                let set = Arc::<Set>::default();
                sets.push((key, set.clone()));
                set
            }
        }
    };
    // Held while painting: the others after this set wait for it.
    let mut maps = set.maps.lock().unwrap_or_else(|e| e.into_inner());
    let maps = maps.get_or_insert_with(|| drawn(material, side as usize));
    let made = maps[map as usize].take();
    if maps.iter().all(Option::is_none) {
        sets().retain(|(_, other)| !Arc::ptr_eq(other, &set));
    }
    // Asked for a second time before the rest were.
    made.or_else(|| drawn(material, side as usize)[map as usize].take())
}

#[cfg(test)]
mod tests;
