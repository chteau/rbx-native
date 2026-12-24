//! Whether a setting holds what its shape takes.

use serde_json::Value;

use super::{Shape, EASES, LIMBS, PATHS};
use crate::{props, track};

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
            Shape::Color => track::color(value).map(|_| None),
            Shape::Palette => palette(value).map(|_| None),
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
            Shape::Pose => pose(value).map(|()| None),
        }
    }
}

/// Every colour of a palette.
pub(crate) fn palette(value: &Value) -> Result<Vec<Vec<f32>>, String> {
    let wrong = || "must be a list of colours, [\"#ff8800\", \"#ffffff\"]".to_owned();
    let list = value
        .as_array()
        .filter(|l| !l.is_empty())
        .ok_or_else(wrong)?;
    list.iter()
        .map(|one| track::color(one).map_err(|_| wrong()))
        .collect()
}

/// A path's `tilt`: one number turns it about x, three about each axis.
pub(crate) fn tilt(value: &Value) -> Result<track::Track, String> {
    if let Some(x) = value.as_f64() {
        return track::vectors(&serde_json::json!([x, 0.0, 0.0]), false);
    }
    track::vectors(value, false)
}

fn pose(value: &Value) -> Result<(), String> {
    let held = value.as_object().ok_or("must be an object of limbs")?;
    for (limb, value) in held {
        if !LIMBS.contains(&limb.as_str()) {
            return Err(format!(
                "there is no `{limb}`; there are {}",
                LIMBS.join(", ")
            ));
        }
        track::vectors(value, false).map_err(|e| format!("`{limb}` {e}"))?;
    }
    Ok(())
}

fn path(value: &Value) -> Result<(), String> {
    let held = value.as_object().ok_or("must be an object with a `type`")?;
    match held.get("type").and_then(Value::as_str) {
        Some(kind) if PATHS.contains(&kind) => {}
        _ => return Err(format!("`type` must be one of {}", PATHS.join(", "))),
    }
    for (key, value) in held {
        match key.as_str() {
            "type" => {}
            "radius" => track::numbers(value)
                .map(|_| ())
                .map_err(|e| format!("`radius` {e}"))?,
            "tilt" => tilt(value)
                .map(|_| ())
                .map_err(|_| "`tilt` must be a number or [x, y, z] degrees".to_owned())?,
            "turns" | "arms" | "arc" | "height" | "loose" if value.is_number() => {}
            "turns" | "arms" | "arc" | "height" | "loose" => return Err(format!("`{key}` must be a number")),
            "ease" if value.as_str().is_some_and(|e| EASES.contains(&e)) => {}
            "ease" => return Err(format!("`ease` must be one of {}", EASES.join(", "))),
            _ => {
                return Err(format!(
                    "a path has no `{key}`; it takes type, radius, turns, tilt, arms, arc, height, loose and ease"
                ))
            }
        }
    }
    Ok(())
}
