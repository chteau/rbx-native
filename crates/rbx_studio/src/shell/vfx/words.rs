//! A setting's value as a person writes it, "0.4 to 0.9" or "0, 5, 0", and
//! back into what the recipe holds. Plain JSON is taken too.

use serde_json::{json, Value};

/// What a key holds when the place's own value is meant.
const PLACE: &str = "place";

fn numbers(value: &Value) -> Option<Vec<f64>> {
    value.as_array()?.iter().map(Value::as_f64).collect()
}

pub(super) fn is_list_of_colors(value: &Value) -> bool {
    let list = value.as_array().filter(|list| !list.is_empty());
    list.is_some_and(|list| list.iter().all(Value::is_string))
}

/// Whether `path` ends at a key's own time: `[..., "2", "0"]`.
fn is_when(path: &[String]) -> bool {
    let number = |s: &String| s.bytes().all(|b| b.is_ascii_digit());
    matches!(path, [.., n, last] if last == "0" && number(n))
}

pub(super) fn shown(path: &[String], value: &Value) -> String {
    if let (true, Some(when)) = (is_when(path), value.as_f64()) {
        return format!("{}%", (when * 1000.0).round() / 10.0);
    }
    let in_key = path.last().is_some_and(|k| k == "1") && path.len() > 2;
    match (value, numbers(value).as_deref()) {
        (Value::Null, _) if in_key => PLACE.to_owned(),
        (Value::Null, _) => String::new(),
        (Value::String(text), _) => text.clone(),
        // Two angles, not from one to the other.
        (_, Some([a, b])) if path.last().is_some_and(|k| k.ends_with("Angle")) => {
            format!("{a}, {b}")
        }
        (_, Some([a, b])) => format!("{a} to {b}"),
        (_, Some([a, b, c])) => format!("{a}, {b}, {c}"),
        (value, _) => value.to_string(),
    }
}

pub(super) fn read(text: &str) -> Value {
    if text == PLACE {
        return Value::Null;
    }
    let number = |s: &str| s.trim().parse::<f64>().ok();
    if let Some(percent) = text.strip_suffix('%').and_then(number) {
        return json!(percent / 100.0);
    }
    if let Some((a, b)) = text.split_once(" to ") {
        if let (Some(a), Some(b)) = (number(a), number(b)) {
            return json!([a, b]);
        }
    }
    let list: Option<Vec<f64>> = text.split(',').map(number).collect();
    if let Some(list) = list.filter(|list| list.len() > 1) {
        return json!(list);
    }
    serde_json::from_str(text).unwrap_or_else(|_| json!(text))
}

/// `LightEmission` as "Light emission", for a name with no word of its own.
pub(super) fn spaced(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        match c {
            '_' => out.push(' '),
            c if c.is_ascii_uppercase() && !out.is_empty() => {
                if !out.ends_with(|c: char| c.is_ascii_uppercase() || c == ' ') {
                    out.push(' ');
                }
                out.push(c.to_ascii_lowercase());
            }
            c if out.is_empty() => out.extend(c.to_uppercase()),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|&k| k.to_owned()).collect()
    }

    #[test]
    fn a_value_reads_back_as_it_was_shown() {
        for (keys, value, text) in [
            (&["props", "Lifetime"][..], json!([0.4, 0.9]), "0.4 to 0.9"),
            (&["props", "SpreadAngle"], json!([20.0, 30.0]), "20, 30"),
            (&["position"], json!([0.0, 5.5, -2.0]), "0, 5.5, -2"),
            (&["size", "1", "0"], json!(0.25), "25%"),
            (&["props", "Color"], json!("#ff8800"), "#ff8800"),
            (&["lighting", "Brightness", "0", "1"], json!(null), "place"),
        ] {
            assert_eq!(shown(&path(keys), &value), text);
            assert_eq!(read(text), value, "{text}");
        }
        assert_eq!(read("[[0, 1], [1, 2]]"), json!([[0, 1], [1, 2]]));
        assert_eq!(shown(&path(&["rate"]), &json!(null)), "");
    }

    #[test]
    fn a_property_reads_as_words() {
        assert_eq!(spaced("LightEmission"), "Light emission");
        assert_eq!(spaced("ZOffset"), "Zoffset");
        assert_eq!(spaced("left_arm"), "Left arm");
    }
}
