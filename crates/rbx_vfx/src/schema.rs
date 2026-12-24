//! What each kind of layer takes: the one table the checks, the editor's
//! fields and the tool's help come from.

use serde_json::{Map, Value};

use crate::{props, track};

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
pub const PATHS: &[&str] = &["orbit", "spiral", "pull", "burst"];
pub const SHAPES: &[&str] = &["Block", "Ball", "Cylinder", "Wedge", "CornerWedge"];
pub const LIGHTS: &[&str] = &["PointLight", "SpotLight"];

const POSITION: Field = field(
    "position",
    Shape::VectorTrack,
    "where it is, in studs from the effect's origin",
);
const TURN: Field = field(
    "turn",
    Shape::VectorTrack,
    "its rotation in degrees (x, y, z)",
);
const PATH: Field = field(
    "path",
    Shape::Path,
    "movement added to position: {\"type\": orbit, spiral, pull or burst, \"radius\", \"turns\", \"tilt\", \"arms\", \"ease\"}",
);

const PARTICLES: &[Field] = &[
    field(
        "burst",
        Shape::Whole(0, 1000),
        "particles thrown out at the start",
    ),
    field(
        "rate",
        Shape::NumberTrack(0.0, 1000.0),
        "particles a second while it runs",
    ),
    field("texture", Shape::Text, "the particle's image, an asset id"),
    POSITION,
    TURN,
    field(
        "area",
        Shape::Vector,
        "the size of the box they come out of; leave out for a point",
    ),
    field(
        "count",
        Shape::Whole(1, 16),
        "how many emitters, spread along the path",
    ),
    PATH,
    field(
        "props",
        Shape::Props("ParticleEmitter"),
        "any other ParticleEmitter property",
    ),
];
const PART: &[Field] = &[
    field(
        "shape",
        Shape::Choice(SHAPES),
        "Block, Ball, Cylinder, Wedge or CornerWedge",
    ),
    field("mesh", Shape::Text, "a mesh asset id, instead of a shape"),
    field("texture", Shape::Text, "the mesh's texture, an asset id"),
    field("material", Shape::Text, "Neon unless said"),
    field(
        "count",
        Shape::Whole(1, 600),
        "how many copies, spread along the path",
    ),
    field(
        "stagger",
        Shape::Number(0.0, 30.0),
        "seconds the last copy starts after the first",
    ),
    field("size", Shape::SizeTrack, "in studs"),
    field(
        "vary",
        Shape::Number(0.0, 1.0),
        "how much the copies' sizes differ, 0 to 1",
    ),
    POSITION,
    TURN,
    field(
        "color",
        Shape::ColorTrack,
        "\"#rrggbb\" or [r, g, b] from 0 to 255",
    ),
    field(
        "transparency",
        Shape::NumberTrack(0.0, 1.0),
        "0 is solid, 1 gone",
    ),
    PATH,
    field(
        "aim",
        Shape::Flag,
        "point the part's length (z) along its path",
    ),
    field("props", Shape::Props("Part"), "any other part property"),
];
const BEAM: &[Field] = &[
    field("from", Shape::VectorTrack, "one end"),
    field("to", Shape::VectorTrack, "the other end"),
    field(
        "width",
        Shape::NumberTrack(0.0, 500.0),
        "in studs, at both ends",
    ),
    field(
        "transparency",
        Shape::NumberTrack(0.0, 1.0),
        "over its whole length",
    ),
    field("texture", Shape::Text, "an asset id"),
    field("props", Shape::Props("Beam"), "any other Beam property"),
];
const TRAIL: &[Field] = &[
    POSITION,
    PATH,
    field(
        "count",
        Shape::Whole(1, 100),
        "how many trails, spread along the path",
    ),
    field("width", Shape::Number(0.01, 100.0), "in studs"),
    field("texture", Shape::Text, "an asset id"),
    field("props", Shape::Props("Trail"), "any other Trail property"),
];
const LIGHT: &[Field] = &[
    field("class", Shape::Choice(LIGHTS), "PointLight or SpotLight"),
    POSITION,
    TURN,
    field(
        "color",
        Shape::ColorTrack,
        "\"#rrggbb\" or [r, g, b] from 0 to 255",
    ),
    field(
        "brightness",
        Shape::NumberTrack(0.0, 100.0),
        "1 is a lamp, 8 a flash",
    ),
    field("range", Shape::NumberTrack(0.0, 60.0), "in studs"),
    PATH,
    field(
        "props",
        Shape::Props("SpotLight"),
        "any other light property",
    ),
];
const SOUND: &[Field] = &[
    field("sound", Shape::Text, "an asset id"),
    POSITION,
    field("volume", Shape::NumberTrack(0.0, 10.0), "0.5 unless said"),
    field(
        "speed",
        Shape::NumberTrack(0.0, 20.0),
        "playback speed, which is also its pitch",
    ),
    field("props", Shape::Props("Sound"), "any other Sound property"),
];
const CAMERA: &[Field] = &[
    field(
        "from",
        Shape::VectorTrack,
        "where the camera stands; leave out to only shake the player's own",
    ),
    field("look_at", Shape::VectorTrack, "the point it faces"),
    field(
        "fov",
        Shape::NumberTrack(1.0, 120.0),
        "field of view in degrees",
    ),
    field("roll", Shape::NumberTrack(-180.0, 180.0), "tilt in degrees"),
    field(
        "shake",
        Shape::NumberTrack(0.0, 10.0),
        "in degrees; 1.5 is a big blast",
    ),
];
const LIGHTING: &[Field] = &[
    field(
        "lighting",
        Shape::PropTracks("Lighting"),
        "tracks of Lighting's own properties; null is what the place had",
    ),
    field(
        "grade",
        Shape::PropTracks("ColorCorrectionEffect"),
        "tracks of a ColorCorrectionEffect of its own",
    ),
    field(
        "bloom",
        Shape::PropTracks("BloomEffect"),
        "tracks of a BloomEffect of its own",
    ),
];

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Particles,
        Kind::Part,
        Kind::Beam,
        Kind::Trail,
        Kind::Light,
        Kind::Sound,
        Kind::Camera,
        Kind::Lighting,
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
        }
    }

    pub fn named(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.name() == name)
    }

    pub(crate) fn list() -> String {
        Kind::ALL.map(Kind::name).join(", ")
    }

    pub fn fields(self) -> &'static [Field] {
        match self {
            Kind::Particles => PARTICLES,
            Kind::Part => PART,
            Kind::Beam => BEAM,
            Kind::Trail => TRAIL,
            Kind::Light => LIGHT,
            Kind::Sound => SOUND,
            Kind::Camera => CAMERA,
            Kind::Lighting => LIGHTING,
        }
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
        };
        layer["kind"] = json!(self.name());
        layer["name"] = json!(self.title());
        layer
    }
}

type Mended = Option<(Value, String)>;

fn ranged(value: f32, low: f32, high: f32) -> Option<String> {
    (!(low..=high).contains(&value)).then(|| format!("{value} was brought into {low} to {high}"))
}

impl Shape {
    /// `Ok(None)` takes the value as it is, `Ok(Some)` one brought into
    /// range and what was done, `Err` says what would do.
    pub(crate) fn check(self, value: &Value) -> Result<Mended, String> {
        let plain = |value: &Value| {
            value
                .as_f64()
                .map(|v| v as f32)
                .ok_or_else(|| "must be a number".to_owned())
        };
        match self {
            Shape::Number(low, high) => {
                let v = plain(value)?;
                Ok(ranged(v, low, high).map(|note| (Value::from(v.clamp(low, high)), note)))
            }
            Shape::Whole(low, high) => {
                let v = plain(value)?;
                let whole = v.round().clamp(low as f32, high as f32);
                Ok((whole != v).then(|| {
                    (
                        Value::from(whole as u32),
                        format!("{v} was set to {whole} (it takes {low} to {high})"),
                    )
                }))
            }
            Shape::NumberTrack(low, high) => track::numbers(value)?
                .keys
                .iter()
                .try_for_each(|key| {
                    match key.value.as_ref().and_then(|v| ranged(v[0], low, high)) {
                        Some(_) => Err(format!("takes {low} to {high}")),
                        None => Ok(()),
                    }
                })
                .map(|()| None),
            Shape::VectorTrack => track::vectors(value, false).map(|_| None),
            Shape::SizeTrack => track::vectors(value, true).map(|_| None),
            Shape::ColorTrack => track::colors(value).map(|_| None),
            Shape::Vector => track::vector(value, false).map(|_| None),
            Shape::Text => value
                .as_str()
                .map(|_| None)
                .ok_or_else(|| "must be text".to_owned()),
            Shape::Choice(of) => match value.as_str() {
                Some(text) if of.contains(&text) => Ok(None),
                _ => Err(format!("must be one of {}", of.join(", "))),
            },
            Shape::Flag => value
                .as_bool()
                .map(|_| None)
                .ok_or_else(|| "must be true or false".to_owned()),
            Shape::Props(class) => props::check(class, value).map(|()| None),
            Shape::PropTracks(class) => props::tracks(class, value).map(|_| None),
            Shape::Path => path(value).map(|()| None),
        }
    }
}

fn path(value: &Value) -> Result<(), String> {
    let held = value.as_object().ok_or("must be an object with a `type`")?;
    match held.get("type").and_then(Value::as_str) {
        Some(kind) if PATHS.contains(&kind) => {}
        _ => return Err(format!("`type` must be one of {}", PATHS.join(", "))),
    }
    for (key, value) in held {
        let fine = match key.as_str() {
            "type" => true,
            "radius" | "turns" | "tilt" | "arms" => value.is_number(),
            "ease" => value.as_str().is_some_and(|e| EASES.contains(&e)),
            _ => {
                return Err(format!(
                    "a path has no `{key}`; it takes type, radius, turns, tilt, arms and ease"
                ))
            }
        };
        if !fine {
            return Err(match key.as_str() {
                "ease" => format!("`ease` must be one of {}", EASES.join(", ")),
                _ => format!("`{key}` must be a number"),
            });
        }
    }
    Ok(())
}
