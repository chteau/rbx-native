//! The generated ModuleScript: the effect's layers as one Luau table, and
//! the player under it, the same for every effect.

use std::fmt::Write as _;

use serde_json::Value;

use crate::track::{self, Holds, Track};
use crate::{props, Effect, Layer, Shape};

const PLAYER: &str = include_str!("player.luau");

/// `templates` names each layer's template, in the layers' order.
pub(crate) fn module(effect: &Effect, templates: &[String]) -> String {
    let mut out = String::from(
        "--!nonstrict\n\
         -- Written by the effect editor: change the effect there, not here.\n\
         -- require(this).play(CFrame.new(0, 5, 0)) plays it once at that place;\n\
         -- call it from a LocalScript when it moves the camera or the lighting.\n",
    );
    let _ = writeln!(
        out,
        "local DATA = {{\n\tlength = {}, total = {}, looped = {},\n\tlayers = {{",
        number(effect.length),
        number(effect.total()),
        effect.looped
    );
    for (layer, template) in effect.layers.iter().zip(templates) {
        if !layer.muted {
            entry(&mut out, layer, template);
        }
    }
    out.push_str("\t},\n}\n\n");
    out.push_str(PLAYER);
    out
}

fn entry(out: &mut String, layer: &Layer, template: &str) {
    let _ = writeln!(
        out,
        "\t\t{{ kind = {:?}, template = {}, from = {}, to = {},",
        layer.kind.name(),
        text(template),
        number(layer.start),
        number(layer.start + layer.length)
    );
    for field in layer.kind.fields() {
        let Some(value) = layer.settings.get(field.key) else {
            continue;
        };
        if let Some(written) = setting(field.shape, value) {
            // `from` and `to` are the layer's own times in the table.
            let clash = matches!(field.key, "from" | "to");
            let mark = if clash { "_" } else { "" };
            let _ = writeln!(out, "\t\t\t{}{mark} = {written},", field.key);
        }
    }
    out.push_str("\t\t},\n");
}

/// `None` for what the template already carries.
fn setting(shape: Shape, value: &Value) -> Option<String> {
    Some(match shape {
        Shape::Number(..) | Shape::Whole(..) => number(value.as_f64()? as f32),
        Shape::NumberTrack(..) => track(&track::numbers(value).ok()?),
        Shape::VectorTrack => track(&track::vectors(value, false).ok()?),
        Shape::SizeTrack => track(&track::vectors(value, true).ok()?),
        Shape::ColorTrack => track(&track::colors(value).ok()?),
        Shape::Flag => value.as_bool()?.to_string(),
        Shape::PropTracks(class) => {
            let tracks = props::tracks(class, value).ok()?;
            let each: Vec<_> = tracks
                .iter()
                .map(|(name, held)| format!("{name} = {}", track(held)))
                .collect();
            format!("{{ {} }}", each.join(", "))
        }
        Shape::Path => {
            let part = |key: &str, default: f32| {
                number(
                    value
                        .get(key)
                        .and_then(Value::as_f64)
                        .map_or(default, |v| v as f32),
                )
            };
            format!(
                "{{ type = {:?}, radius = {}, turns = {}, tilt = {}, arms = {}, ease = {:?} }}",
                value.get("type")?.as_str()?,
                part("radius", 10.0),
                part("turns", if value["type"] == "burst" { 0.0 } else { 1.0 }),
                part("tilt", 0.0),
                part("arms", 2.0),
                value
                    .get("ease")
                    .and_then(Value::as_str)
                    .unwrap_or("linear"),
            )
        }
        Shape::Vector | Shape::Text | Shape::Choice(_) | Shape::Props(_) => return None,
    })
}

fn track(track: &Track) -> String {
    let keys: Vec<_> = track
        .keys
        .iter()
        .map(|key| {
            let value = match (&key.value, track.holds) {
                (None, _) => "false".to_owned(),
                (Some(v), Holds::Number) => number(v[0]),
                (Some(v), holds) => format!(
                    "{}({}, {}, {})",
                    if holds == Holds::Color {
                        "Color3.new"
                    } else {
                        "Vector3.new"
                    },
                    number(v[0]),
                    number(v[1]),
                    number(v[2])
                ),
            };
            format!("{{ {}, {value}, {:?} }}", number(key.at), key.ease)
        })
        .collect();
    format!("{{ {} }}", keys.join(", "))
}

fn number(value: f32) -> String {
    let rounded = (f64::from(value) * 10_000.0).round() / 10_000.0;
    // Never "-0", which reads as a mistake.
    format!("{}", rounded + 0.0)
}

fn text(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}
