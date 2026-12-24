//! One layer: read, written back and measured.

use serde_json::{json, Map, Value};

use crate::{Kind, Layer, LENGTHS, SHORTEST};

pub(crate) fn number(value: Option<&Value>, name: &str, default: f32) -> Result<f32, String> {
    match value {
        None | Some(Value::Null) => Ok(default),
        Some(value) => value
            .as_f64()
            .map(|v| v as f32)
            .ok_or_else(|| format!("{name} must be a number")),
    }
}

pub(crate) fn flag(value: Option<&Value>, name: &str) -> Result<bool, String> {
    match value {
        None | Some(Value::Null) => Ok(false),
        Some(value) => value
            .as_bool()
            .ok_or_else(|| format!("{name} must be true or false")),
    }
}

/// A name an instance and a path can both carry.
pub(crate) fn name(value: Option<&Value>, default: &str) -> Result<String, String> {
    let text = match value {
        None | Some(Value::Null) => default,
        Some(value) => value.as_str().ok_or("name must be text")?,
    };
    let clean: String = text
        .chars()
        .filter(|c| !c.is_control() && *c != '.')
        .take(60)
        .collect();
    Ok(match clean.trim() {
        "" => default.to_owned(),
        clean => clean.to_owned(),
    })
}

pub(crate) fn rounded(value: f32) -> f64 {
    (f64::from(value) * 1000.0).round() / 1000.0
}

impl Layer {
    pub fn read(
        value: &Value,
        at: usize,
        room: f32,
        notes: &mut Vec<String>,
    ) -> Result<Layer, Vec<String>> {
        let shown = match value.get("name").and_then(Value::as_str) {
            Some(name) => format!("layer \"{name}\""),
            None => format!("layer {}", at + 1),
        };
        let said = |e: String| format!("{shown}: {e}");
        let Some(held) = value.as_object() else {
            return Err(vec![said("must be an object".into())]);
        };
        let Some(kind) = held.get("kind").and_then(Value::as_str) else {
            return Err(vec![said(format!("needs a `kind`: {}", Kind::list()))]);
        };
        let Some(kind) = Kind::named(kind) else {
            return Err(vec![said(format!(
                "there is no kind `{kind}`; there are {}",
                Kind::list()
            ))]);
        };
        let mut wrong = Vec::new();
        let mut take =
            |read: Result<f32, String>, or: f32| read.map_err(|e| wrong.push(e)).unwrap_or(or);
        let start = take(number(held.get("start"), "start", 0.0), 0.0).clamp(0.0, LENGTHS.1);
        let length = take(
            number(held.get("length"), "length", (room - start).max(SHORTEST)),
            1.0,
        )
        .clamp(SHORTEST, LENGTHS.1);
        let muted = flag(held.get("muted"), "muted").unwrap_or_else(|e| {
            wrong.push(e);
            false
        });
        let name = name(held.get("name"), kind.title()).unwrap_or_else(|e| {
            wrong.push(e);
            kind.title().to_owned()
        });
        let mut settings = Map::new();
        for (key, value) in held {
            if ["name", "kind", "start", "length", "muted"].contains(&key.as_str())
                || value.is_null()
            {
                continue;
            }
            match kind.field(key) {
                Some(field) => match field.shape.check(value) {
                    Ok(None) => {
                        settings.insert(key.clone(), value.clone());
                    }
                    Ok(Some((value, note))) => {
                        notes.push(said(format!("{key}: {note}")));
                        settings.insert(key.clone(), value);
                    }
                    Err(e) => wrong.push(format!("{key}: {e}")),
                },
                None => {
                    let takes: Vec<_> = kind.fields().iter().map(|f| f.key).collect();
                    wrong.push(format!(
                        "a {} layer has no `{key}`; it takes {}",
                        kind.name(),
                        takes.join(", ")
                    ));
                }
            }
        }
        if let Some(problem) = kind.lacks(&settings) {
            wrong.push(problem);
        }
        if start >= room {
            notes.push(said(format!("starts at {start} s, after the effect ended")));
        }
        if !wrong.is_empty() {
            return Err(wrong.into_iter().map(said).collect());
        }
        Ok(Layer {
            name,
            kind,
            start,
            length,
            muted,
            settings,
        })
    }

    pub fn to_json(&self) -> Value {
        let mut out = Map::new();
        out.insert("name".into(), json!(self.name));
        out.insert("kind".into(), json!(self.kind.name()));
        out.insert("start".into(), json!(rounded(self.start)));
        out.insert("length".into(), json!(rounded(self.length)));
        if self.muted {
            out.insert("muted".into(), json!(true));
        }
        out.extend(self.settings.clone());
        Value::Object(out)
    }

    fn setting(&self, key: &str) -> Option<f32> {
        self.settings
            .get(key)
            .and_then(Value::as_f64)
            .map(|v| v as f32)
    }

    /// How many copies of its part, trail or emitter the layer has.
    pub fn count(&self) -> u32 {
        self.setting("count").map_or(1, |n| n as u32).max(1)
    }

    /// The parts, trails and beams it makes, twins and smears counted.
    pub(crate) fn pieces(&self) -> u32 {
        let twins = 1 + u32::from(self.settings.contains_key("mirror"));
        let links = match self.setting("jag") {
            Some(jag) if jag > 0.0 => self.setting("segments").unwrap_or(10.0) as u32,
            _ => 1,
        };
        match self.kind {
            Kind::Part => self.count() * twins,
            Kind::Trail => self.count(),
            Kind::Beam => self.count() * links,
            Kind::Figure => (6 + 20 * u32::from(self.settings.contains_key("smear"))) * twins,
            _ => 0,
        }
    }

    pub(crate) fn property(&self, name: &str) -> Option<&Value> {
        self.settings.get("props")?.get(name)
    }

    /// How long what it leaves behind stays after the layer ends.
    pub(crate) fn linger(&self) -> f32 {
        let longest = |value: Option<&Value>, default: f32| match value {
            Some(Value::Array(range)) => range
                .iter()
                .filter_map(Value::as_f64)
                .fold(0.0f32, |a, v| a.max(v as f32)),
            Some(value) => value.as_f64().map_or(default, |v| v as f32),
            None => default,
        };
        match self.kind {
            Kind::Particles => longest(self.property("Lifetime"), 10.0).min(20.0),
            Kind::Trail => longest(self.property("Lifetime"), 2.0).min(20.0),
            _ => 0.0,
        }
    }

    pub(crate) fn particles_at(&self, t: f32) -> f32 {
        let life = self.linger().max(0.01);
        let rate = match self.settings.get("rate") {
            Some(Value::Array(keys)) => keys
                .iter()
                .filter_map(|k| k.get(1)?.as_f64())
                .fold(0.0f32, |a, v| a.max(v as f32)),
            Some(value) => value.as_f64().unwrap_or(0.0) as f32,
            None => 0.0,
        };
        let end = self.start + self.length;
        let flowing = (t.min(end) - self.start.max(t - life)).max(0.0) * rate;
        let burst = match (self.start..self.start + life).contains(&t) {
            true => self.setting("burst").unwrap_or(0.0),
            false => 0.0,
        };
        (flowing + burst) * self.count() as f32
    }
}
