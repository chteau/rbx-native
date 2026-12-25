//! What each kind of layer takes: the one table the checks, the editor's
//! fields and the tool's help come from.

use serde_json::{Map, Value};

mod checks;
mod fields;

pub(crate) use checks::{palette, tilt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Particles,
    Part,
    Beam,
    Trail,
    Light,
    Sound,
    Camera,
    Lighting,
    Figure,
}

/// What a setting holds. A track is one value, or a list of
/// `[when, value]` or `[when, value, ease]` keys, `when` from 0 to 1 over
/// the layer's own life.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Number(f32, f32),
    Whole(u32, u32),
    NumberTrack(f32, f32),
    VectorTrack,
    /// Like `VectorTrack`, one number standing for all three.
    SizeTrack,
    ColorTrack,
    Color,
    /// A list of colours the copies share out.
    Palette,
    Vector,
    Text,
    Choice(&'static [&'static str]),
    Flag,
    /// Properties of this class by their Roblox names.
    Props(&'static str),
    /// Tracks of this class's properties; a key's `null` is the value the
    /// place had.
    PropTracks(&'static str),
    Path,
    /// `[x, y, z]` tracks by the limb they turn.
    Pose,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    pub key: &'static str,
    pub shape: Shape,
    /// What it does, for the tool's help and the editor's tooltip.
    pub help: &'static str,
}

const fn field(key: &'static str, shape: Shape, help: &'static str) -> Field {
    Field { key, shape, help }
}

pub const EASES: &[&str] = &["linear", "in", "out", "inout", "step"];
pub const PATHS: &[&str] = &["orbit", "spiral", "pull", "burst", "sphere", "scatter"];
/// What a figure's `pose` turns, in degrees; `bob` moves it, in studs.
pub const LIMBS: &[&str] = &[
    "torso",
    "head",
    "left_arm",
    "right_arm",
    "left_leg",
    "right_leg",
    "bob",
];
pub const SHAPES: &[&str] = &["Block", "Ball", "Cylinder", "Wedge", "CornerWedge"];
pub const LIGHTS: &[&str] = &["PointLight", "SpotLight"];

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Particles,
        Kind::Part,
        Kind::Beam,
        Kind::Trail,
        Kind::Light,
        Kind::Sound,
        Kind::Camera,
        Kind::Lighting,
        Kind::Figure,
    ];

    /// How a recipe spells it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Particles => "particles",
            Kind::Part => "part",
            Kind::Beam => "beam",
            Kind::Trail => "trail",
            Kind::Light => "light",
            Kind::Sound => "sound",
            Kind::Camera => "camera",
            Kind::Lighting => "lighting",
            Kind::Figure => "figure",
        }
    }

    /// What a new layer of it is called.
    pub fn title(self) -> &'static str {
        match self {
            Kind::Particles => "Particles",
            Kind::Part => "Part",
            Kind::Beam => "Beam",
            Kind::Trail => "Trail",
            Kind::Light => "Light",
            Kind::Sound => "Sound",
            Kind::Camera => "Camera",
            Kind::Lighting => "Lighting",
            Kind::Figure => "Figure",
        }
    }

    pub fn named(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.name() == name)
    }

    pub(crate) fn list() -> String {
        Kind::ALL.map(Kind::name).join(", ")
    }

    pub fn fields(self) -> &'static [Field] {
        fields::of(self)
    }

    pub fn field(self, key: &str) -> Option<&'static Field> {
        self.fields().iter().find(|field| field.key == key)
    }

    /// A layer that would do nothing, told while the recipe is being read.
    pub(crate) fn lacks(self, settings: &Map<String, Value>) -> Option<String> {
        let none = |keys: &[&str]| keys.iter().all(|key| !settings.contains_key(*key));
        let text = match self {
            Kind::Particles if none(&["burst", "rate"]) => {
                "nothing would come out: set `burst`, `rate` or both"
            }
            Kind::Sound if none(&["sound"]) => "needs `sound`, an asset id",
            Kind::Camera if none(&["from", "shake"]) => "needs `from` and `look_at`, or `shake`",
            Kind::Camera if !none(&["from"]) && none(&["look_at"]) => {
                "`from` needs a `look_at` to face"
            }
            Kind::Lighting if none(&["lighting", "grade", "bloom"]) => {
                "changes nothing: set `lighting`, `grade` or `bloom`"
            }
            _ => return None,
        };
        Some(text.to_owned())
    }

    /// What a layer added by hand starts with: something to see.
    pub fn sample(self) -> Value {
        use serde_json::json;
        let mut layer = match self {
            Kind::Particles => json!({
                "rate": 40,
                "props": {"Lifetime": [0.6, 1.2], "Speed": [4, 8], "Size": [[0, 0.6], [1, 0]],
                    "SpreadAngle": [25, 25], "LightEmission": 1, "Color": "#ffd9a0"}
            }),
            Kind::Part => json!({
                "shape": "Ball", "size": [[0, 0.5], [1, 8, "out"]],
                "transparency": [[0, 0.2], [1, 1]], "color": "#fff0d8"
            }),
            Kind::Beam => {
                json!({"from": [0, 0, 0], "to": [0, 12, 0], "width": [[0, 0], [0.2, 2], [1, 0]]})
            }
            Kind::Trail => json!({
                "count": 3, "width": 0.4, "path": {"type": "orbit", "radius": 5, "turns": 2},
                "props": {"Lifetime": 0.5, "LightEmission": 1, "Transparency": [[0, 0], [1, 1]]}
            }),
            Kind::Light => json!({"color": "#ffc98a", "brightness": [[0, 8], [1, 0]], "range": 24}),
            Kind::Sound => json!({"sound": "rbxasset://sounds/electronicpingshort.wav"}),
            Kind::Camera => {
                json!({"from": [[0, [0, 6, 26]], [1, [0, 6, 22], "inout"]], "look_at": [0, 4, 0]})
            }
            Kind::Lighting => json!({"grade": {"Brightness": [[0, 0], [0.5, -0.3], [1, 0]]}}),
            Kind::Figure => json!({
                "position": [0, 0, 0], "cycles": 2, "smear": 1,
                "pose": {
                    "left_arm": [[0, [-70, 0, 0]], [0.5, [70, 0, 0], "inout"], [1, [-70, 0, 0], "inout"]],
                    "right_arm": [[0, [70, 0, 0]], [0.5, [-70, 0, 0], "inout"], [1, [70, 0, 0], "inout"]],
                    "left_leg": [[0, [60, 0, 0]], [0.5, [-60, 0, 0], "inout"], [1, [60, 0, 0], "inout"]],
                    "right_leg": [[0, [-60, 0, 0]], [0.5, [60, 0, 0], "inout"], [1, [-60, 0, 0], "inout"]]
                }
            }),
        };
        layer["kind"] = json!(self.name());
        layer["name"] = json!(self.title());
        layer
    }
}
