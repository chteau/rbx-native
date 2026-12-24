//! A value over a layer's life: one value, or `[when, value]` and
//! `[when, value, ease]` keys.

use serde_json::Value;

use crate::schema::EASES;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Key {
    pub at: f32,
    /// One number or three; `None` is whatever the place had.
    pub value: Option<Vec<f32>>,
    /// How the way *to* this key goes.
    pub ease: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holds {
    Number,
    Vector,
    Color,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Track {
    pub holds: Holds,
    pub keys: Vec<Key>,
}

type One = fn(&Value) -> Result<Vec<f32>, String>;

/// Whether `value` is a list of keys and not one vector or colour.
pub(crate) fn keyed(value: &Value) -> Option<&Vec<Value>> {
    value
        .as_array()
        .filter(|list| list.first().is_some_and(Value::is_array))
}

fn read(value: &Value, holds: Holds, one: One) -> Result<Track, String> {
    let Some(list) = keyed(value) else {
        return Ok(Track {
            holds,
            keys: vec![Key {
                at: 0.0,
                value: Some(one(value)?),
                ease: "linear",
            }],
        });
    };
    let mut keys: Vec<Key> = Vec::new();
    for (n, key) in list.iter().enumerate() {
        let said = |e: &str| format!("key {}: {e}", n + 1);
        let key = key
            .as_array()
            .filter(|key| (2..=3).contains(&key.len()))
            .ok_or_else(|| said("must be [when, value] or [when, value, ease]"))?;
        let at = key[0]
            .as_f64()
            .filter(|at| (0.0..=1.0).contains(at))
            .ok_or_else(|| said("`when` goes from 0 (the layer's start) to 1 (its end)"))?
            as f32;
        if keys.last().is_some_and(|last| last.at > at) {
            return Err(said("keys must be in order of time"));
        }
        let ease = match key.get(2) {
            None => "linear",
            Some(ease) => EASES
                .iter()
                .copied()
                .find(|known| ease.as_str() == Some(known))
                .ok_or_else(|| said(&format!("ease must be one of {}", EASES.join(", "))))?,
        };
        let value = match &key[1] {
            Value::Null => None,
            value => Some(one(value).map_err(|e| said(&e))?),
        };
        keys.push(Key { at, value, ease });
    }
    Ok(Track { holds, keys })
}

pub(crate) fn number(value: &Value) -> Result<Vec<f32>, String> {
    value
        .as_f64()
        .map(|v| vec![v as f32])
        .ok_or_else(|| "must be a number".to_owned())
}

pub(crate) fn vector(value: &Value, one_for_all: bool) -> Result<Vec<f32>, String> {
    if let (true, Some(v)) = (one_for_all, value.as_f64()) {
        return Ok(vec![v as f32; 3]);
    }
    value
        .as_array()
        .filter(|list| list.len() == 3)
        .and_then(|list| {
            list.iter()
                .map(|v| v.as_f64().map(|v| v as f32))
                .collect::<Option<Vec<_>>>()
        })
        .ok_or_else(|| match one_for_all {
            true => "must be a number or three, [x, y, z]".to_owned(),
            false => "must be three numbers, [x, y, z]".to_owned(),
        })
}

/// From 0 to 1 each.
pub(crate) fn color(value: &Value) -> Result<Vec<f32>, String> {
    let wrong = || "must be \"#rrggbb\" or [r, g, b] from 0 to 255".to_owned();
    if let Some(text) = value.as_str() {
        let hex = text.strip_prefix('#').unwrap_or(text);
        let whole = (hex.len() == 6)
            .then(|| u32::from_str_radix(hex, 16).ok())
            .flatten()
            .ok_or_else(wrong)?;
        return Ok([16, 8, 0]
            .map(|shift| ((whole >> shift) & 255) as f32 / 255.0)
            .to_vec());
    }
    let list = vector(value, false).map_err(|_| wrong())?;
    match list.iter().all(|v| (0.0..=255.0).contains(v)) {
        true => Ok(list.into_iter().map(|v| v / 255.0).collect()),
        false => Err(wrong()),
    }
}

pub(crate) fn numbers(value: &Value) -> Result<Track, String> {
    read(value, Holds::Number, number)
}

pub(crate) fn vectors(value: &Value, one_for_all: bool) -> Result<Track, String> {
    match one_for_all {
        true => read(value, Holds::Vector, |v| vector(v, true)),
        false => read(value, Holds::Vector, |v| vector(v, false)),
    }
}

pub(crate) fn colors(value: &Value) -> Result<Track, String> {
    read(value, Holds::Color, color)
}
