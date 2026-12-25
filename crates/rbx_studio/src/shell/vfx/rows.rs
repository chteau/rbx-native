//! Which rows the panel shows for a layer: its kind's own settings, those a
//! beginner looks for first and those in use, the rest behind "more".

use rbx_vfx::{schema, Kind, Layer, Shape};
use serde_json::{Map, Value};

use super::edit::{at, keys};
use super::words::{is_list_of_colors, spaced};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    Timing,
    Look,
    Movement,
}

/// What a row edits: `path` into the layer's recipe.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Row {
    pub(super) path: Vec<String>,
    /// The setting's name in the recipe; the panel has words for it.
    pub(super) key: String,
    pub(super) help: &'static str,
    pub(super) control: Control,
    pub(super) group: Group,
    /// Not in use and not among the first things to try.
    pub(super) extra: bool,
    /// Whether it changes over the layer now; `None` if it can't.
    pub(super) changes: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Control {
    Text,
    Color,
    Choice(&'static [&'static str]),
    Flag,
    /// A field that adds "Name = value" under `path`.
    Add,
    /// Only a title: the keys under it are rows of their own.
    Keys,
    /// The key, or the colour, number `n` of the value at `path`.
    Key {
        n: usize,
        color: bool,
        /// Without it, one of a plain list of colours.
        timed: bool,
        eased: bool,
    },
}

/// Settings and properties a new layer is mostly made with.
fn first(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Particles => &["rate", "burst", "texture", "position", "area"],
        Kind::Part => &[
            "shape",
            "count",
            "size",
            "color",
            "transparency",
            "position",
        ],
        Kind::Beam => &["from", "to", "width", "transparency", "count", "jag"],
        Kind::Trail => &["count", "width", "position"],
        Kind::Light => &["color", "brightness", "range", "position", "flicker"],
        Kind::Sound => &["sound", "volume", "speed"],
        Kind::Camera => &["from", "look_at", "fov", "shake"],
        Kind::Lighting => &[],
        Kind::Figure => &[
            "position", "turn", "scale", "cycles", "smear", "skin", "shirt", "trousers",
        ],
    }
}

fn first_properties(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Particles => &[
            "Color",
            "Size",
            "Transparency",
            "Lifetime",
            "Speed",
            "SpreadAngle",
            "LightEmission",
        ],
        Kind::Beam | Kind::Trail => &["Color", "LightEmission", "Brightness"],
        _ => &[],
    }
}

fn group(key: &str) -> Group {
    match key {
        "position" | "turn" | "path" | "aim" | "along" | "tumble" | "stagger" | "from" | "to"
        | "look_at" | "cycles" | "pose" | "smear" => Group::Movement,
        _ => Group::Look,
    }
}

fn is_color(key: &str) -> bool {
    key.contains("Color") || key.starts_with("ColorShift") || key.ends_with("Ambient")
}

struct Rows<'a> {
    recipe: &'a Value,
    rows: Vec<Row>,
}

impl Rows<'_> {
    fn push(&mut self, path: &[&str], help: &'static str, control: Control, extra: bool) {
        let key = path.last().unwrap_or(&"");
        self.rows.push(Row {
            path: path.iter().map(|&p| p.to_owned()).collect(),
            key: (*key).to_owned(),
            help,
            control,
            group: group(path[0]),
            extra,
            changes: None,
        });
    }

    /// A value that may hold still or have keys.
    fn value(&mut self, path: &[&str], help: &'static str, color: bool, eased: bool, extra: bool) {
        let owned: Vec<String> = path.iter().map(|&p| p.to_owned()).collect();
        let held = at(self.recipe, &owned).unwrap_or(&Value::Null);
        let timed = keys(held).is_some();
        if !timed && !is_list_of_colors(held) {
            let control = match color {
                true => Control::Color,
                false => Control::Text,
            };
            self.push(path, help, control, extra);
            if let Some(row) = self.rows.last_mut() {
                row.changes = (!held.is_null()).then_some(false);
            }
            return;
        }
        let count = held.as_array().map_or(0, Vec::len);
        self.push(path, help, Control::Keys, false);
        if let Some(row) = self.rows.last_mut() {
            row.changes = Some(true);
        }
        for n in 0..count {
            let control = Control::Key {
                n,
                color,
                timed,
                eased,
            };
            self.push(path, help, control, false);
        }
    }
}

/// The panel's rows for `layer`, in its kind's own order.
pub(super) fn rows(layer: &Layer) -> Vec<Row> {
    let recipe = layer.to_json();
    let mut made = Rows {
        recipe: &recipe,
        rows: Vec::new(),
    };
    for key in ["name", "start", "length"] {
        made.push(&[key], "", Control::Text, false);
    }
    for row in &mut made.rows {
        row.group = Group::Timing;
    }
    let settings = &layer.settings;
    for field in layer.kind.fields() {
        let (key, help) = (field.key, field.help);
        let extra = !settings.contains_key(key) && !first(layer.kind).contains(&key);
        match field.shape {
            Shape::Choice(of) => made.push(&[key], help, Control::Choice(of), extra),
            Shape::Flag => made.push(&[key], help, Control::Flag, extra),
            Shape::Color => made.push(&[key], help, Control::Color, extra),
            Shape::ColorTrack | Shape::Palette => made.value(&[key], help, true, true, extra),
            Shape::NumberTrack(..) | Shape::VectorTrack | Shape::SizeTrack => {
                made.value(&[key], help, false, true, extra)
            }
            Shape::Path => path(&mut made, layer, key, help),
            Shape::Pose => {
                for limb in schema::LIMBS {
                    let held = settings.get(key).is_some_and(|p| p.get(limb).is_some());
                    made.value(&[key, limb], help, false, true, !held);
                }
            }
            Shape::Props(_) | Shape::PropTracks(_) => {
                let eased = matches!(field.shape, Shape::PropTracks(_));
                let held = settings.get(key).and_then(Value::as_object);
                let known = first_properties(layer.kind);
                let mine = held.into_iter().flat_map(Map::keys).map(String::as_str);
                let others = mine.filter(|name| !known.contains(name));
                for name in known.iter().copied().chain(others) {
                    made.value(&[key, name], help, is_color(name), eased, false);
                }
                made.push(&[key], help, Control::Add, held.is_some() && !eased);
            }
            Shape::Number(..) | Shape::Whole(..) | Shape::Vector | Shape::Text => {
                made.push(&[key], help, Control::Text, extra)
            }
        }
    }
    made.rows
}

fn path(made: &mut Rows, layer: &Layer, key: &'static str, help: &'static str) {
    made.push(&[key, "type"], help, Control::Choice(schema::PATHS), false);
    let kind = layer.settings.get(key).and_then(|p| p.get("type"));
    let Some(kind) = kind.and_then(Value::as_str) else {
        return;
    };
    made.value(&[key, "radius"], help, false, true, false);
    for part in ["turns", "arms", "loose", "arc", "height"] {
        let only = match part {
            "arms" | "loose" => "spiral",
            "arc" => "orbit",
            "height" => "scatter",
            _ => kind,
        };
        if only == kind {
            made.push(&[key, part], help, Control::Text, false);
        }
    }
    made.value(&[key, "tilt"], help, false, true, false);
    let ease = Control::Choice(schema::EASES);
    made.push(&[key, "ease"], help, ease, true);
}

/// A name for a setting the panel has no word for.
pub(super) fn plain_name(key: &str) -> String {
    spaced(key)
}

#[cfg(test)]
#[path = "rows/tests.rs"]
mod tests;
