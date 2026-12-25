//! The words a step is written with, and the fields each takes.

use crate::select::Select;
use crate::step::{Axis, Step};

const LOOK: [&str; 5] = ["name", "at", "turn", "color", "mirror"];

impl Step {
    /// One colour on `faces`.
    pub fn paint(faces: Select, color: [u8; 3]) -> Step {
        Step::Paint {
            faces,
            color: Some(color),
            to: None,
            along: Axis::Y,
            vary: 0.0,
            seed: 1,
        }
    }

    /// The word `do` holds, and every field that kind takes: a field
    /// misspelled has to be said, not passed over.
    pub(crate) const KINDS: [(&'static str, &'static [&'static str], bool); 30] = [
        ("box", &["size"], true),
        ("cylinder", &["radius", "height", "top", "sides"], true),
        ("ball", &["size", "detail"], true),
        ("lathe", &["profile", "sides"], true),
        ("outline", &["points", "depth"], true),
        ("tube", &["path", "radius", "sides"], true),
        ("hull", &["points"], true),
        ("loft", &["sections", "sides"], true),
        (
            "spike",
            &[
                "length", "width", "thick", "base", "belly", "bend", "cuts", "tip",
            ],
            true,
        ),
        ("sheet", &["points", "thick"], true),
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
        (
            "paint",
            &["faces", "color", "to", "along", "vary", "seed"],
            false,
        ),
        (
            "cover",
            &[
                "with", "faces", "spacing", "rows", "along", "lift", "vary", "seed",
            ],
            false,
        ),
        (
            "bone",
            &["name", "at", "parent", "faces", "cut", "mirror"],
            false,
        ),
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
        Step::fields_of(self.word())
    }

    /// [`Step::fields`] of the step written with `word`.
    pub fn fields_of(word: &str) -> Vec<&'static str> {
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
            Step::Hull { .. } => "hull",
            Step::Loft { .. } => "loft",
            Step::Spike { .. } => "spike",
            Step::Sheet { .. } => "sheet",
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
            Step::Cover { .. } => "cover",
            Step::Bone { .. } => "bone",
            Step::Remove { .. } => "remove",
        }
    }
}
