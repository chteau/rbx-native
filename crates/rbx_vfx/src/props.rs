//! Roblox properties written as plain JSON, read by the type the API dump
//! gives them: `"Size": [[0, 1], [1, 4]]`, `"Lifetime": [0.5, 1]`,
//! `"Orientation": "VelocityParallel"`.

use rbx_dom::{
    Color3Data, ColorSequence, ColorSequenceKeypoint, NumberRange, NumberSequence,
    NumberSequenceKeypoint, Variant, Vector2Data, Vector3Data,
};
use rbx_reflection::ReflectionDatabase;
use serde_json::Value;

use crate::track::{self, Track};

/// Set by the layer itself, or not for a recipe to set.
const OURS: [&str; 6] = [
    "Name",
    "Parent",
    "Enabled",
    "Attachment0",
    "Attachment1",
    "CFrame",
];

fn object(value: &Value) -> Result<&serde_json::Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| "must be an object of properties".to_owned())
}

fn kind_of<'a>(class: &str, name: &str) -> Result<&'a str, String> {
    let known = ReflectionDatabase::shared().resolve_property(class, name);
    match known {
        Some(property) if !property.is_read_only() && !OURS.contains(&name) => {
            Ok(&property.value_type)
        }
        // Worked out from another that is saved, but a script can set it.
        Some(property) if name == "ClockTime" => Ok(&property.value_type),
        Some(_) => Err(format!("`{name}` can't be set here")),
        None => Err(format!("a {class} has no property `{name}`")),
    }
}

pub(crate) fn check(class: &str, value: &Value) -> Result<(), String> {
    for (name, value) in object(value)? {
        read(class, name, value)?;
    }
    Ok(())
}

/// `value` as `class`'s property `name` holds it.
pub(crate) fn read(class: &str, name: &str, value: &Value) -> Result<Variant, String> {
    let kind = kind_of(class, name)?;
    let said = |e: String| format!("`{name}` {e}");
    let one = |v: Vec<f32>| v[0];
    Ok(match kind {
        "float" => Variant::Float32(one(track::number(value).map_err(said)?)),
        "double" => Variant::Float64(one(track::number(value).map_err(said)?).into()),
        "int" => Variant::Int32(one(track::number(value).map_err(said)?) as i32),
        "int64" => Variant::Int64(one(track::number(value).map_err(said)?) as i64),
        "bool" => Variant::Bool(
            value
                .as_bool()
                .ok_or_else(|| said("must be true or false".into()))?,
        ),
        "string" | "ContentId" | "Content" => Variant::String(
            value
                .as_str()
                .ok_or_else(|| said("must be text".into()))?
                .to_owned(),
        ),
        "Color3" => Variant::Color3(color(&track::color(value).map_err(said)?)),
        "Vector3" => {
            let v = track::vector(value, true).map_err(said)?;
            Variant::Vector3(Vector3Data {
                x: v[0],
                y: v[1],
                z: v[2],
            })
        }
        "Vector2" => {
            let v = pair(value).ok_or_else(|| said("must be two numbers, [x, y]".into()))?;
            Variant::Vector2(Vector2Data { x: v.0, y: v.1 })
        }
        "NumberRange" => {
            let v = pair(value)
                .filter(|v| v.0 <= v.1)
                .ok_or_else(|| said("must be a number or [lowest, highest]".into()))?;
            Variant::NumberRange(NumberRange { min: v.0, max: v.1 })
        }
        "NumberSequence" => Variant::NumberSequence(numbers(value).map_err(said)?),
        "ColorSequence" => Variant::ColorSequence(colors(value).map_err(said)?),
        kind => return choice(kind, value).map_err(said),
    })
}

fn choice(kind: &str, value: &Value) -> Result<Variant, String> {
    let db = ReflectionDatabase::shared();
    let Some(items) = db.enum_items(kind) else {
        return Err(format!("holds a {kind}, which a recipe can't write"));
    };
    let wanted = value.as_str().unwrap_or_default();
    let wanted = wanted.rsplit('.').next().unwrap_or(wanted);
    db.enum_value(kind, wanted)
        .map(Variant::Enum)
        .ok_or_else(|| {
            let names: Vec<_> = items
                .iter()
                .take(24)
                .map(|(name, _)| name.as_str())
                .collect();
            format!("must be one of {}", names.join(", "))
        })
}

pub(crate) fn color(v: &[f32]) -> Color3Data {
    Color3Data {
        r: v[0],
        g: v[1],
        b: v[2],
    }
}

/// Two numbers, or one standing for both.
fn pair(value: &Value) -> Option<(f32, f32)> {
    if let Some(v) = value.as_f64() {
        return Some((v as f32, v as f32));
    }
    match value.as_array()?.as_slice() {
        [a, b] => Some((a.as_f64()? as f32, b.as_f64()? as f32)),
        _ => None,
    }
}

/// Roblox refuses a sequence that doesn't run from 0 to 1, or longer than
/// this; the ends are filled in here since it's what everyone means.
const MOST_KEYS: usize = 20;

fn numbers(value: &Value) -> Result<NumberSequence, String> {
    let key = |time, value, envelope| NumberSequenceKeypoint {
        time,
        value,
        envelope,
    };
    let mut keypoints = Vec::new();
    match track::keyed(value) {
        None => {
            let v = track::number(value)
                .map_err(|_| "must be a number or a list of [when, value, spread] keys")?[0];
            keypoints.extend([key(0.0, v, 0.0), key(1.0, v, 0.0)]);
        }
        Some(list) => {
            for item in list {
                let numbers: Option<Vec<f32>> = item
                    .as_array()
                    .map(|k| k.iter().map(|v| v.as_f64().map(|v| v as f32)).collect())
                    .unwrap_or_default();
                match numbers.as_deref() {
                    Some([t, v]) => keypoints.push(key(*t, *v, 0.0)),
                    Some([t, v, spread]) => keypoints.push(key(*t, *v, *spread)),
                    _ => return Err("keys must be [when, value] or [when, value, spread]".into()),
                }
            }
            order(keypoints.iter().map(|k| k.time))?;
            let (first, last) = (keypoints[0], keypoints[keypoints.len() - 1]);
            if first.time > 0.0 {
                keypoints.insert(0, NumberSequenceKeypoint { time: 0.0, ..first });
            }
            if last.time < 1.0 {
                keypoints.push(NumberSequenceKeypoint { time: 1.0, ..last });
            }
        }
    }
    match keypoints.len() <= MOST_KEYS {
        true => Ok(NumberSequence { keypoints }),
        false => Err(format!("takes at most {MOST_KEYS} keys")),
    }
}

fn order(times: impl Iterator<Item = f32>) -> Result<(), String> {
    let mut last = 0.0;
    for time in times {
        if !(last..=1.0).contains(&time) {
            return Err("keys must go from 0 to 1, in order".to_owned());
        }
        last = time;
    }
    Ok(())
}

/// One colour, a list of colours evenly spaced, or `[when, colour]` keys.
fn colors(value: &Value) -> Result<ColorSequence, String> {
    let key = |time, v: &[f32]| ColorSequenceKeypoint {
        time,
        color: color(v),
        envelope: 0.0,
    };
    let even = value
        .as_array()
        .filter(|list| list.len() > 1 && list.iter().all(Value::is_string));
    let mut keypoints = Vec::new();
    if let Some(list) = even {
        for (n, one) in list.iter().enumerate() {
            let at = n as f32 / (list.len() - 1) as f32;
            keypoints.push(key(at, &track::color(one)?));
        }
    } else {
        let track = track::colors(value)?;
        for one in &track.keys {
            let v = one.value.as_ref().ok_or("a key here needs a colour")?;
            keypoints.push(key(one.at, v));
        }
        let (first, last) = (keypoints[0], keypoints[keypoints.len() - 1]);
        if first.time > 0.0 {
            keypoints.insert(0, ColorSequenceKeypoint { time: 0.0, ..first });
        }
        if last.time < 1.0 {
            keypoints.push(ColorSequenceKeypoint { time: 1.0, ..last });
        }
    }
    match keypoints.len() <= MOST_KEYS {
        true => Ok(ColorSequence { keypoints }),
        false => Err(format!("takes at most {MOST_KEYS} keys")),
    }
}

/// Every property in `value` as a track, by name.
pub(crate) fn tracks(class: &str, value: &Value) -> Result<Vec<(String, Track)>, String> {
    let mut found = Vec::new();
    for (name, value) in object(value)? {
        let said = |e: String| format!("`{name}` {e}");
        let track = match kind_of(class, name)? {
            "float" | "double" | "int" => track::numbers(value).map_err(said)?,
            "Color3" => track::colors(value).map_err(said)?,
            kind => {
                return Err(said(format!(
                    "holds a {kind}, which can't change over time"
                )))
            }
        };
        found.push((name.clone(), track));
    }
    Ok(found)
}
