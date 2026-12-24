//! The steps, as they are written in JSON: `{"do": "push", "faces":
//! {"facing": [0, 1, 0]}, "by": 2}`. Lengths are studs, turns are degrees,
//! Y is up and -Z is front, as everywhere in Roblox.

use serde::{Deserialize, Serialize};

use crate::select::Select;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub steps: Vec<Step>,
    /// Edges bent less than this many degrees are shaded round.
    #[serde(default = "smooth")]
    pub smooth: f64,
}

fn smooth() -> f64 {
    40.0
}

impl Recipe {
    pub fn new(steps: Vec<Step>) -> Recipe {
        Recipe {
            steps,
            smooth: smooth(),
        }
    }

    /// Reads a recipe, or a bare list of steps. The error names the step
    /// at fault, which serde alone would not.
    pub fn parse(text: &str) -> Result<Recipe, String> {
        let value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        Recipe::from_value(value)
    }

    pub fn from_value(value: serde_json::Value) -> Result<Recipe, String> {
        let (steps, smooth) = match value {
            serde_json::Value::Array(steps) => (steps, smooth()),
            serde_json::Value::Object(mut map) => {
                let steps = match map.remove("steps") {
                    Some(serde_json::Value::Array(steps)) => steps,
                    _ => return Err("a model needs a `steps` list".into()),
                };
                let angle = match map.remove("smooth") {
                    Some(v) => v.as_f64().ok_or("`smooth` is a number of degrees")?,
                    None => smooth(),
                };
                if let Some(extra) = map.keys().next() {
                    return Err(format!(
                        "a model has no `{extra}`, only `steps` and `smooth`"
                    ));
                }
                (steps, angle)
            }
            _ => return Err("a model is a list of steps".into()),
        };
        let steps = steps
            .into_iter()
            .enumerate()
            .map(|(at, step)| Step::read(step).map_err(|e| format!("step {}: {e}", at + 1)))
            .collect::<Result<_, _>>()?;
        Ok(Recipe { steps, smooth })
    }

    /// The recipe with some of its steps changed: each of `changes` says
    /// which by its place (`"step"`, from 1) and gives fields to lay over
    /// it, `null` to take one away, or `"remove": true`. A new `do` starts
    /// that step over. Places are those before any change.
    pub fn changed(&self, changes: &[serde_json::Value]) -> Result<Recipe, String> {
        let mut steps: Vec<Option<serde_json::Value>> = self
            .steps
            .iter()
            .map(|s| serde_json::to_value(s).ok())
            .collect();
        for change in changes {
            let mut change = change
                .as_object()
                .cloned()
                .ok_or("a step change is an object")?;
            let at = change
                .remove("step")
                .and_then(|n| n.as_u64())
                .ok_or("a step change says which `step`, from 1")? as usize;
            let count = steps.len();
            let slot = at
                .checked_sub(1)
                .and_then(|i| steps.get_mut(i))
                .ok_or_else(|| format!("there is no step {at}, there are {count}"))?;
            if change.remove("remove") == Some(serde_json::Value::Bool(true)) {
                *slot = None;
                continue;
            }
            if change.contains_key("do") {
                *slot = Some(serde_json::Value::Object(change));
                continue;
            }
            let Some(step) = slot.as_mut().and_then(|s| s.as_object_mut()) else {
                return Err(format!("step {at} was removed by another change"));
            };
            for (field, value) in change {
                if value.is_null() {
                    step.remove(&field);
                } else {
                    step.insert(field, value);
                }
            }
        }
        let steps = steps.into_iter().flatten().collect();
        let mut recipe = Recipe::from_value(serde_json::Value::Array(steps))?;
        recipe.smooth = self.smooth;
        Ok(recipe)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub(crate) fn index(self) -> usize {
        self as usize
    }

    pub fn unit(self) -> glam::DVec3 {
        [glam::DVec3::X, glam::DVec3::Y, glam::DVec3::Z][self.index()]
    }
}

/// What every shape takes: a name later steps can call it by, where its
/// middle is, how it's turned and its colour.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub at: [f64; 3],
    #[serde(skip_serializing_if = "is_zero")]
    pub turn: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
}

fn is_zero(v: &[f64; 3]) -> bool {
    *v == [0.0; 3]
}

fn sides() -> u32 {
    16
}

fn one() -> u32 {
    1
}

fn unit() -> f64 {
    1.0
}

fn sharp() -> f64 {
    30.0
}

fn seed() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Step {
    /// A block.
    Box {
        size: [f64; 3],
        #[serde(flatten)]
        look: Look,
    },
    /// A standing cylinder, a cone with `top` 0.
    Cylinder {
        radius: f64,
        height: f64,
        /// The radius at the top, `radius` when not given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        top: Option<f64>,
        #[serde(default = "sides")]
        sides: u32,
        #[serde(flatten)]
        look: Look,
    },
    /// A ball or an egg, of even four-sided faces.
    Ball {
        size: [f64; 3],
        /// Faces along one side of the box it's blown up from.
        #[serde(default = "ball_detail")]
        detail: u32,
        #[serde(flatten)]
        look: Look,
    },
    /// A profile of `[radius, height]` points from bottom to top, spun
    /// round Y: bottles, wheels, columns.
    Lathe {
        profile: Vec<[f64; 2]>,
        #[serde(default = "sides")]
        sides: u32,
        #[serde(flatten)]
        look: Look,
    },
    /// A flat outline of `[x, y]` points, `depth` thick along Z.
    Outline {
        points: Vec<[f64; 2]>,
        depth: f64,
        #[serde(flatten)]
        look: Look,
    },
    /// A round tube along a path: pipes, handles, branches.
    Tube {
        path: Vec<[f64; 3]>,
        /// One radius, or one per path point.
        radius: Radius,
        #[serde(default = "tube_sides")]
        sides: u32,
        #[serde(flatten)]
        look: Look,
    },
    /// Pulls faces out along the way they look, or in with a negative
    /// `by`, walls growing behind them.
    Push {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        by: f64,
        /// How large the pushed face ends up.
        #[serde(default = "unit")]
        scale: f64,
    },
    /// A smaller copy of the faces inside themselves, with a rim of `by`.
    Inset {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        by: f64,
        /// Every face on its own instead of touching ones together.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        each: bool,
    },
    Move {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        by: [f64; 3],
    },
    /// Turns faces about their own middle, or about `about`.
    Turn {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        by: [f64; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        about: Option<[f64; 3]>,
    },
    Scale {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        by: [f64; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        about: Option<[f64; 3]>,
    },
    /// Cuts the sharp edges off the faces picked, rounder with more
    /// `rounds`.
    Bevel {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        width: f64,
        #[serde(default = "one")]
        rounds: u32,
        /// Edges bent less than this many degrees are left alone.
        #[serde(default = "sharp")]
        sharper_than: f64,
    },
    /// A line of new edges where a plane crosses, to push or move from.
    Slice {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        axis: Axis,
        at: Vec<f64>,
    },
    /// Rounds the whole shape over by splitting every face.
    Smooth {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
        #[serde(default = "one")]
        times: u32,
    },
    /// Adds the other half, flipped over a plane across `axis`.
    Mirror {
        axis: Axis,
        #[serde(default)]
        at: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    /// `count` in all, each one `by` further and `turn` more about `about`.
    Repeat {
        count: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        by: [f64; 3],
        #[serde(default, skip_serializing_if = "is_zero")]
        turn: [f64; 3],
        #[serde(default, skip_serializing_if = "is_zero")]
        about: [f64; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    /// Takes the shape named `tool` away from everything else, or from the
    /// shape named `from`.
    Carve {
        tool: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
    },
    /// Joins everything into one skin, with nothing left inside.
    Join {},
    /// Bends upright things sideways by `degrees` over their height.
    Bend {
        degrees: f64,
        /// The axis it bends about, `x` or `z`.
        #[serde(default = "bend_axis")]
        axis: Axis,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    /// Turns the top against the bottom.
    Twist {
        degrees: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    /// Scales the top to `top` and everything between evenly.
    Taper {
        top: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    /// Bumps for rocks, bark and ground: up to `by` studs, `size` across.
    Rough {
        by: f64,
        #[serde(default = "unit")]
        size: f64,
        #[serde(default = "seed")]
        seed: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    Paint {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        color: [u8; 3],
    },
    /// Takes a whole shape out again.
    Remove { part: String },
}

fn ball_detail() -> u32 {
    4
}

fn tube_sides() -> u32 {
    8
}

fn bend_axis() -> Axis {
    Axis::Z
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Radius {
    One(f64),
    Each(Vec<f64>),
}

const LOOK: [&str; 4] = ["name", "at", "turn", "color"];

impl Step {
    /// The word `do` holds, and every field that kind takes: a field
    /// misspelled has to be said, not passed over.
    const KINDS: [(&'static str, &'static [&'static str], bool); 24] = [
        ("box", &["size"], true),
        ("cylinder", &["radius", "height", "top", "sides"], true),
        ("ball", &["size", "detail"], true),
        ("lathe", &["profile", "sides"], true),
        ("outline", &["points", "depth"], true),
        ("tube", &["path", "radius", "sides"], true),
        ("push", &["faces", "by", "scale"], false),
        ("inset", &["faces", "by", "each"], false),
        ("move", &["faces", "by"], false),
        ("turn", &["faces", "by", "about"], false),
        ("scale", &["faces", "by", "about"], false),
        (
            "bevel",
            &["faces", "width", "rounds", "sharper_than"],
            false,
        ),
        ("slice", &["faces", "axis", "at"], false),
        ("smooth", &["part", "times"], false),
        ("mirror", &["axis", "at", "part"], false),
        ("repeat", &["count", "by", "turn", "about", "part"], false),
        ("carve", &["tool", "from"], false),
        ("join", &[], false),
        ("bend", &["degrees", "axis", "part"], false),
        ("twist", &["degrees", "part"], false),
        ("taper", &["top", "part"], false),
        ("rough", &["by", "size", "seed", "part"], false),
        ("paint", &["faces", "color"], false),
        ("remove", &["part"], false),
    ];

    pub fn read(value: serde_json::Value) -> Result<Step, String> {
        let map = value.as_object().ok_or("a step is an object")?;
        let word = map
            .get("do")
            .and_then(|v| v.as_str())
            .ok_or("a step says what to `do`")?;
        let kinds = Step::KINDS.iter();
        let Some((_, fields, look)) = kinds.clone().find(|(name, ..)| *name == word) else {
            let known: Vec<_> = kinds.map(|(name, ..)| *name).collect();
            return Err(format!("there's no \"{word}\", only {}", known.join(", ")));
        };
        let taken =
            |key: &str| key == "do" || fields.contains(&key) || (*look && LOOK.contains(&key));
        if let Some(wrong) = map.keys().find(|key| !taken(key)) {
            let mut known = fields.to_vec();
            if *look {
                known.extend(LOOK);
            }
            return Err(format!(
                "{word} has no `{wrong}`, it takes {}",
                known.join(", ")
            ));
        }
        let word = word.to_owned();
        serde_json::from_value(value).map_err(|e| format!("{word}: {e}"))
    }

    /// Every word a step can start with.
    pub fn words() -> impl Iterator<Item = &'static str> {
        Step::KINDS.iter().map(|(word, ..)| *word)
    }

    /// What this step can be given, `name` and `at` and so on last.
    pub fn fields(&self) -> Vec<&'static str> {
        let word = self.word();
        let kind = Step::KINDS.iter().find(|(name, ..)| *name == word);
        let mut fields = kind.map_or(Vec::new(), |(_, fields, _)| fields.to_vec());
        if kind.is_some_and(|(.., look)| *look) {
            fields.extend(LOOK);
        }
        fields
    }

    /// The step with one field given another value, or none (`null`), which
    /// brings the usual one back.
    pub fn with(&self, field: &str, value: serde_json::Value) -> Result<Step, String> {
        let mut json = serde_json::to_value(self).map_err(|e| e.to_string())?;
        if let Some(map) = json.as_object_mut() {
            if value.is_null() {
                map.remove(field);
            } else {
                map.insert(field.to_owned(), value);
            }
        }
        Step::read(json)
    }

    /// The word this step is written with.
    pub fn word(&self) -> &'static str {
        match self {
            Step::Box { .. } => "box",
            Step::Cylinder { .. } => "cylinder",
            Step::Ball { .. } => "ball",
            Step::Lathe { .. } => "lathe",
            Step::Outline { .. } => "outline",
            Step::Tube { .. } => "tube",
            Step::Push { .. } => "push",
            Step::Inset { .. } => "inset",
            Step::Move { .. } => "move",
            Step::Turn { .. } => "turn",
            Step::Scale { .. } => "scale",
            Step::Bevel { .. } => "bevel",
            Step::Slice { .. } => "slice",
            Step::Smooth { .. } => "smooth",
            Step::Mirror { .. } => "mirror",
            Step::Repeat { .. } => "repeat",
            Step::Carve { .. } => "carve",
            Step::Join {} => "join",
            Step::Bend { .. } => "bend",
            Step::Twist { .. } => "twist",
            Step::Taper { .. } => "taper",
            Step::Rough { .. } => "rough",
            Step::Paint { .. } => "paint",
            Step::Remove { .. } => "remove",
        }
    }
}
