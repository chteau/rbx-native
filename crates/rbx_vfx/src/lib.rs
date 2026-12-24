//! An effect as a recipe: layers (particles, parts, lights, a camera, the
//! lighting) on one clock, written as plain JSON. A person edits it as bars
//! on a timeline, an assistant as text; [`compile::write`] turns it into
//! ordinary Roblox instances and one ModuleScript that plays them, so a
//! game needs nothing of ours to run it.
//!
//! What each kind of layer takes is one table, [`schema`]. The checks, the
//! editor's fields and the generated script all read it, so none of them
//! can know a setting the others don't.

pub mod compile;
mod layer;
mod lua;
mod props;
mod reach;
pub mod schema;
pub mod starters;
mod track;

use layer::{flag, name, number, rounded};
use serde_json::{json, Map, Value};

pub use schema::{Field, Kind, Shape};

/// The attribute the saved folder keeps its recipe in.
pub const RECIPE: &str = "RbxnEffect";
/// The saved ModuleScript's name.
pub const MODULE: &str = "Play";

pub const LENGTHS: (f32, f32) = (0.05, 60.0);
/// The shortest layer: a frame at 50 fps, so none falls between two.
pub const SHORTEST: f32 = 0.02;
pub const MOST_LAYERS: usize = 64;
/// Moving parts and trails at once, a heavy scene on a phone.
pub const MOST_PIECES: u32 = 1500;

#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub name: String,
    /// Seconds.
    pub length: f32,
    pub looped: bool,
    pub layers: Vec<Layer>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub name: String,
    pub kind: Kind,
    /// Seconds from the effect's start.
    pub start: f32,
    pub length: f32,
    /// Left out of the effect while it's worked on.
    pub muted: bool,
    /// The kind's own settings, checked against [`Kind::fields`].
    pub settings: Map<String, Value>,
}

/// A recipe that was read: what was put right on the way is in `notes`.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub effect: Effect,
    pub notes: Vec<String>,
}

impl Effect {
    pub fn new(name: &str) -> Effect {
        Effect {
            name: name.to_owned(),
            length: 2.0,
            looped: false,
            layers: Vec::new(),
        }
    }

    /// Reads a recipe. Every mistake is listed at once, each naming its
    /// layer and setting, so one round of corrections is enough.
    pub fn read(recipe: &Value) -> Result<Read, Vec<String>> {
        let Some(recipe) = recipe.as_object() else {
            return Err(vec!["the recipe must be an object".to_owned()]);
        };
        let mut wrong = Vec::new();
        let mut notes = Vec::new();
        for key in recipe.keys() {
            if !["name", "length", "looped", "layers"].contains(&key.as_str()) {
                wrong.push(format!(
                    "the recipe has no `{key}`: it takes name, length, looped and layers"
                ));
            }
        }
        let mut take = |read: Result<f32, String>| read.map_err(|e| wrong.push(e)).unwrap_or(2.0);
        let length = take(number(recipe.get("length"), "length", 2.0));
        let effect_name = name(recipe.get("name"), "Effect").unwrap_or_else(|e| {
            wrong.push(e);
            "Effect".to_owned()
        });
        let looped = flag(recipe.get("looped"), "looped").unwrap_or_else(|e| {
            wrong.push(e);
            false
        });
        let mut effect = Effect {
            name: effect_name,
            length: length.clamp(LENGTHS.0, LENGTHS.1),
            looped,
            layers: Vec::new(),
        };
        if effect.length != length {
            notes.push(format!("length {length} was set to {}", effect.length));
        }
        match recipe.get("layers") {
            None => {}
            Some(Value::Array(layers)) if layers.len() <= MOST_LAYERS => {
                for (at, layer) in layers.iter().enumerate() {
                    match Layer::read(layer, at, effect.length, &mut notes) {
                        Ok(layer) => effect.layers.push(layer),
                        Err(errors) => wrong.extend(errors),
                    }
                }
            }
            Some(Value::Array(_)) => {
                wrong.push(format!("an effect takes at most {MOST_LAYERS} layers"))
            }
            Some(_) => wrong.push("layers must be a list".to_owned()),
        }
        let pieces = effect.pieces();
        if pieces > MOST_PIECES {
            wrong.push(format!(
                "{pieces} parts and trails at once is too many: keep `count` to {MOST_PIECES} over the layers that overlap"
            ));
        }
        match wrong.is_empty() {
            true => Ok(Read { effect, notes }),
            false => Err(wrong),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "length": rounded(self.length),
            "looped": self.looped,
            "layers": self.layers.iter().map(Layer::to_json).collect::<Vec<_>>(),
        })
    }

    /// The most parts, trails and beams there are at once.
    pub fn pieces(&self) -> u32 {
        let shown = |t: f32| -> u32 {
            let there = |l: &&Layer| !l.muted && (l.start..l.start + l.length).contains(&t);
            self.layers.iter().filter(there).map(Layer::pieces).sum()
        };
        // It only ever rises where a layer starts.
        let most = self.layers.iter().map(|l| shown(l.start));
        most.max().unwrap_or(0)
    }

    /// When the last particle or trail is gone, in seconds.
    pub fn total(&self) -> f32 {
        self.layers
            .iter()
            .filter(|l| !l.muted)
            .map(|l| l.start + l.length + l.linger())
            .fold(self.length, f32::max)
            .min(self.length + 10.0)
    }

    /// The most particles in the air at once, near enough to judge the cost.
    pub fn particles(&self) -> u32 {
        let mut most = 0.0f32;
        let steps = 60;
        for step in 0..=steps {
            let t = self.total() * step as f32 / steps as f32;
            let alive: f32 = self
                .layers
                .iter()
                .filter(|l| !l.muted && l.kind == Kind::Particles)
                .map(|l| l.particles_at(t))
                .sum();
            most = most.max(alive);
        }
        most.round() as u32
    }

    /// Whether the effect brings its own shots.
    pub fn has_camera(&self) -> bool {
        self.layers
            .iter()
            .any(|l| !l.muted && l.kind == Kind::Camera && l.settings.contains_key("from"))
    }

    /// Changes layers by name. Each change is `{"name": ..., ...}`: settings
    /// given replace those held, `null` drops one, `"remove": true` takes
    /// the layer out, and a name nobody has adds a layer (it needs `kind`).
    /// Answers a whole recipe, for [`Effect::read`] to check.
    pub fn changed(&self, changes: &Value) -> Result<Value, String> {
        let changes = changes.as_array().ok_or("layer_changes must be a list")?;
        let mut recipe = self.to_json();
        let layers = recipe["layers"].as_array_mut().expect("a list, just made");
        for change in changes {
            let named = change
                .get("name")
                .and_then(Value::as_str)
                .ok_or("each layer change needs the layer's `name`")?;
            let at = layers.iter().position(|l| l["name"] == *named);
            let removed = change.get("remove").and_then(Value::as_bool) == Some(true);
            match (at, removed) {
                (Some(at), true) => {
                    layers.remove(at);
                }
                (None, true) => return Err(format!("there is no layer named {named}")),
                (Some(at), false) => merge(&mut layers[at], change),
                (None, false) if change.get("kind").is_some() => layers.push(change.clone()),
                (None, false) => {
                    let have: Vec<_> = self.layers.iter().map(|l| l.name.as_str()).collect();
                    return Err(format!(
                        "there is no layer named {named} (there are: {}); give it a `kind` to add it",
                        have.join(", ")
                    ));
                }
            }
        }
        Ok(recipe)
    }
}

/// `change` laid over `layer`; `props` and the lighting's groups merge one
/// level down, so changing one property keeps the others.
fn merge(layer: &mut Value, change: &Value) {
    let (Some(layer), Some(change)) = (layer.as_object_mut(), change.as_object()) else {
        return;
    };
    for (key, value) in change {
        match (layer.get_mut(key), value) {
            (_, Value::Null) => {
                layer.remove(key);
            }
            (Some(held @ Value::Object(_)), Value::Object(_)) => merge(held, value),
            _ => {
                layer.insert(key.clone(), value.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests;
