//! Instances as JSON text, Studio 0.750's "Copy as JSON" and its paste.
//!
//! Measured in Studio 0.750, black box: Explorer › Copy As › Copy as JSON
//! (and plain Copy, which puts the same text on the system clipboard), then
//! the text read back, and hand-written JSON pasted the other way.
//!
//! **Copy.** One selected instance is a single object indented by four
//! spaces. More than one is an array: each object starts at the margin and
//! its members are indented by a tab. There are no descendants and no
//! trailing newline. Studio writes its members in hash order, so ours are
//! sorted instead, `ClassName` first. Each member is:
//! - `ClassName`, and `Name` when it isn't the class name.
//! - Every property that differs from a fresh instance, as the string
//!   Roblox's `tostring` gives. A ref is left out.
//! - Attributes as `"$Name"`. A string or a boolean is itself, a number is a
//!   bare JSON number written with no space after the colon, and any other
//!   type is `null`.
//! - Tags as `".Tag": true`.
//!
//! **Paste.** The text has to be JSON, either one object or an array of
//! objects. In an array every object needs a `ClassName`, and one bad
//! object fails the whole paste. A single object with no `ClassName`, or
//! with the class every selected instance has, is written over the
//! selection. Anything else makes new instances. Then:
//! - A property's string, number or boolean is read as that property's text
//!   form. A key that names no writable property is skipped.
//! - `$` attributes take strings, booleans and numbers with a fraction. A
//!   JSON integer literal is skipped without a word in Output, like Studio.
//! - `.` tags are added on `true` and removed on `false`.

use std::collections::BTreeMap;

use rbx_dom::attributes;
use rbx_dom::{
    CFrameData, ColorSequence, NumberSequence, PhysicalProperties, Ref, Variant, WeakDom,
};
use rbx_reflection::ReflectionDatabase;
use serde_json::{Map, Value};

use crate::properties::attributes::{ATTRIBUTES_PROPERTY, TAGS_PROPERTY};
use crate::properties::edit;

/// The JSON Studio's Copy as JSON writes for `refs`, or `None` for none.
pub(in crate::shell) fn copy_text(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    refs: &[Ref],
) -> Option<String> {
    let objects: Vec<Vec<String>> = refs
        .iter()
        .filter_map(|&reference| members(dom, db, reference))
        .collect();
    match objects.as_slice() {
        [] => None,
        [one] => Some(format!("{{\n    {}\n}}", one.join(",\n    "))),
        many => Some(format!(
            "[\n{}\n]",
            many.iter()
                .map(|members| format!("{{\n\t{}\n}}", members.join(",\n\t")))
                .collect::<Vec<_>>()
                .join(",\n")
        )),
    }
}

fn quoted(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

fn member(key: &str, value: &str) -> String {
    format!("{}: {}", quoted(key), value)
}

fn members(dom: &WeakDom, db: &ReflectionDatabase, reference: Ref) -> Option<Vec<String>> {
    let instance = dom.get(reference)?;
    let class = instance.class();
    let mut out = vec![member("ClassName", &quoted(class))];
    if instance.name() != class {
        out.push(member("Name", &quoted(instance.name())));
    }
    let mut properties = BTreeMap::new();
    for (stored, value) in instance.properties() {
        let name = db.canonical_name(class, stored);
        let Some(descriptor) = db.resolve_property(class, name) else {
            continue;
        };
        if name == "Name"
            || !settable(descriptor)
            || descriptor.is_deprecated()
            || db.default_value(class, name) == Some(value)
        {
            continue;
        }
        if let Some(text) = studio_text(db, &descriptor.value_type, value) {
            properties.insert(name.to_owned(), text);
        }
    }
    out.extend(
        properties
            .iter()
            .map(|(name, text)| member(name, &quoted(text))),
    );
    let props = instance.properties();
    for (name, value) in attributes::decode(props.get(ATTRIBUTES_PROPERTY)) {
        let key = quoted(&format!("${name}"));
        out.push(match value {
            Variant::String(text) => format!("{key}: {}", quoted(&text)),
            Variant::Bool(flag) => format!("{key}: {flag}"),
            Variant::Float64(n) if n.is_finite() => format!("{key}:{n}"),
            _ => format!("{key}: null"),
        });
    }
    for tag in attributes::tags(props.get(TAGS_PROPERTY)) {
        out.push(member(&format!(".{tag}"), "true"));
    }
    Some(out)
}

/// Whether a script may set the property: Studio's "scriptable, writable"
/// test. Not `is_read_only`, which also counts properties saved under
/// another name (`Size` is saved as `size`).
fn settable(descriptor: &rbx_reflection::PropertyDescriptor) -> bool {
    descriptor.script_writable
        && !descriptor.roblox_write
        && !descriptor.tags.iter().any(|tag| tag == "ReadOnly")
}

/// C's `%.<digits>g`: that many significant digits, trailing zeros dropped,
/// an exponent once the number runs past them.
fn g(value: f64, digits: usize) -> String {
    if !value.is_finite() {
        return value.to_string().to_lowercase();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.into();
    }
    let sci = format!("{value:.*e}", digits - 1);
    let (mantissa, exponent) = sci.split_once('e').expect("`e` formatting has an exponent");
    let exponent: i32 = exponent.parse().expect("an integer exponent");
    let trim = |text: String| match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    };
    if exponent >= -4 && exponent < digits as i32 {
        trim(format!(
            "{value:.*}",
            (digits as i32 - 1 - exponent) as usize
        ))
    } else {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!(
            "{}e{sign}{:02}",
            trim(mantissa.to_owned()),
            exponent.unsigned_abs()
        )
    }
}

/// A float the way Roblox's `tostring` spells one inside a vector or a
/// `CFrame` (`0.87758255`, `28.6480007`).
fn f9(value: f32) -> String {
    g(value.into(), 9)
}

fn list(values: impl IntoIterator<Item = String>) -> String {
    values.into_iter().collect::<Vec<_>>().join(", ")
}

/// `value` as Studio's Copy as JSON writes it, `None` for a type it leaves
/// out (a ref) or one not measured.
fn studio_text(db: &ReflectionDatabase, value_type: &str, value: &Variant) -> Option<String> {
    let g6 = |v: f32| g(v.into(), 6);
    Some(match value {
        Variant::Bool(flag) => flag.to_string(),
        Variant::Int32(n) => n.to_string(),
        Variant::Int64(n) => n.to_string(),
        Variant::Float32(n) => f9(*n),
        Variant::Float64(n) => g(*n, 20),
        Variant::String(text) => text.clone(),
        Variant::Content(rbx_dom::Content::Uri(uri)) => uri.clone(),
        Variant::Enum(n) => db.enum_name(value_type, *n)?.to_owned(),
        Variant::Vector2(v) => list([f9(v.x), f9(v.y)]),
        Variant::Vector3(v) => list([f9(v.x), f9(v.y), f9(v.z)]),
        Variant::Vector3int16 { x, y, z } => list([x, y, z].map(|n| n.to_string())),
        Variant::CFrame(frame) => cframe_text(frame),
        Variant::Color3(c) => list([g6(c.r), g6(c.g), g6(c.b)]),
        Variant::Color3uint8 { r, g: green, b } => {
            list([r, green, b].map(|n| g6(f32::from(*n) / 255.0)))
        }
        Variant::UDim(u) => list([f9(u.scale), u.offset.to_string()]),
        Variant::UDim2(u) => format!(
            "{{{}, {}}}, {{{}, {}}}",
            f9(u.x.scale),
            u.x.offset,
            f9(u.y.scale),
            u.y.offset
        ),
        Variant::NumberRange(range) => format!("{} {} ", g6(range.min), g6(range.max)),
        Variant::NumberSequence(sequence) => sequence
            .keypoints
            .iter()
            .map(|k| format!("{} {} {} ", g6(k.time), g6(k.value), g6(k.envelope)))
            .collect(),
        Variant::ColorSequence(sequence) => sequence
            .keypoints
            .iter()
            .map(|k| {
                let c = k.color;
                let parts = [k.time, c.r, c.g, c.b, k.envelope];
                parts.map(|v| format!("{} ", g6(v))).concat()
            })
            .collect(),
        Variant::PhysicalProperties(PhysicalProperties::Custom {
            density,
            friction,
            elasticity,
            friction_weight,
            elasticity_weight,
        }) => {
            // The sixth is AcousticAbsorption, which isn't stored here: 1
            // is its value on a custom set Studio writes.
            let parts = [*density, *friction, *elasticity, *friction_weight];
            list(parts.into_iter().chain([*elasticity_weight, 1.0]).map(f9))
        }
        _ => return None,
    })
}

fn cframe_text(frame: &CFrameData) -> String {
    let p = frame.position;
    list([p.x, p.y, p.z].into_iter().chain(frame.rotation).map(f9))
}

/// What a JSON paste does, worked out before anything is touched so a bad
/// object fails the whole paste.
#[derive(Debug, PartialEq)]
pub(in crate::shell) enum Paste {
    /// Writes the one object over every selected instance.
    Override(Map<String, Value>),
    /// Makes a new instance per object, in order.
    Create(Vec<(String, Map<String, Value>)>),
}

/// Reads clipboard `text` the way Studio's paste reads it, given the
/// classes of what's selected. The error is the line Studio puts in Output.
pub(in crate::shell) fn read(
    db: &ReflectionDatabase,
    text: &str,
    selected_classes: &[&str],
) -> Result<Paste, String> {
    let objects = match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(object)) => {
            let class = object.get("ClassName").and_then(Value::as_str);
            let overrides = match class {
                None => true,
                Some(class) => {
                    !selected_classes.is_empty() && selected_classes.iter().all(|c| *c == class)
                }
            };
            if overrides {
                return Ok(Paste::Override(object));
            }
            vec![object]
        }
        Ok(Value::Array(items)) => items
            .into_iter()
            .map(|item| match item {
                Value::Object(object) if object.get("ClassName").is_some_and(Value::is_string) => {
                    Ok(object)
                }
                _ => Err(t!("clipjson-needs-class").to_string()),
            })
            .collect::<Result<_, _>>()?,
        _ => return Err(t!("clipjson-not-json").to_string()),
    };
    objects
        .into_iter()
        .map(|object| {
            let class = object["ClassName"].as_str().unwrap_or_default().to_owned();
            if db.is_service(&class) {
                Err(t!("clipjson-service", class = class.clone()).to_string())
            } else if db.class(&class).is_none() || !db.is_creatable(&class) {
                Err(t!("clipjson-unknown-class", class = class.clone()).to_string())
            } else {
                Ok((class, object))
            }
        })
        .collect::<Result<_, _>>()
        .map(Paste::Create)
}

/// Writes one pasted object's members onto `reference`.
pub(in crate::shell) fn apply(
    dom: &mut WeakDom,
    db: &ReflectionDatabase,
    reference: Ref,
    object: &Map<String, Value>,
) {
    let has_cframe = object.contains_key("CFrame");
    for (key, value) in object {
        if key == "ClassName" {
            continue;
        }
        if let Some(name) = key.strip_prefix('$') {
            let attribute = match value {
                Value::String(text) => Variant::String(text.clone()),
                Value::Bool(flag) => Variant::Bool(*flag),
                Value::Number(n) if n.is_f64() => Variant::Float64(n.as_f64().unwrap_or_default()),
                _ => continue,
            };
            set_attribute(dom, reference, name, &attribute);
            continue;
        }
        if let Some(tag) = key.strip_prefix('.') {
            if let Value::Bool(on) = value {
                set_tag(dom, reference, tag, *on);
            }
            continue;
        }
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(flag) => flag.to_string(),
            _ => continue,
        };
        // A part's derived `Position` only matters with no `CFrame` beside
        // it. A GUI object's `Position` is a property of its own.
        if key == "Position" && (has_cframe || move_to(dom, db, reference, &text)) {
            continue;
        }
        set_property(dom, db, reference, key, &text);
    }
}

/// Sets property `name` from Studio's text for it. A name that isn't a
/// writable property, or text that doesn't read, is skipped like Studio
/// skips it.
fn set_property(
    dom: &mut WeakDom,
    db: &ReflectionDatabase,
    reference: Ref,
    name: &str,
    text: &str,
) {
    let Some(instance) = dom.get(reference) else {
        return;
    };
    let class = instance.class().to_owned();
    let Some(descriptor) = db.resolve_property(&class, name) else {
        return;
    };
    if !settable(descriptor) {
        return;
    }
    let Some((key, current)) = db
        .stored_or_default(instance, name)
        .map(|(key, value)| (key.to_owned(), value.clone()))
    else {
        let _ = edit::commit(dom, db, reference, name, text);
        return;
    };
    // The panel's own parser reads most of Studio's spellings; these are
    // written differently there (a colour is 0 to 255 in the panel, 0 to 1
    // here).
    let value = match current {
        Variant::Color3(_) => numbers(text, 3).map(|n| {
            Variant::Color3(rbx_dom::Color3Data {
                r: n[0],
                g: n[1],
                b: n[2],
            })
        }),
        Variant::Color3uint8 { .. } => numbers(text, 3).map(|n| {
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            Variant::Color3uint8 {
                r: byte(n[0]),
                g: byte(n[1]),
                b: byte(n[2]),
            }
        }),
        Variant::NumberRange(_) => numbers(text, 2).map(|n| {
            Variant::NumberRange(rbx_dom::NumberRange {
                min: n[0],
                max: n[1],
            })
        }),
        Variant::NumberSequence(_) => number_sequence(text).map(Variant::NumberSequence),
        Variant::ColorSequence(_) => color_sequence(text).map(Variant::ColorSequence),
        Variant::PhysicalProperties(_) => numbers(text, 6).map(|n| {
            Variant::PhysicalProperties(PhysicalProperties::Custom {
                density: n[0],
                friction: n[1],
                elasticity: n[2],
                friction_weight: n[3],
                elasticity_weight: n[4],
            })
        }),
        Variant::Ref(_) => return,
        _ => {
            let _ = edit::commit(dom, db, reference, name, text);
            return;
        }
    };
    if let Some(value) = value {
        let _ = dom.set_property(reference, &key, value);
    }
}

/// Moves a part's `CFrame` to `text`. False when `reference` has no
/// `CFrame`, so `Position` is some other property.
fn move_to(dom: &mut WeakDom, db: &ReflectionDatabase, reference: Ref, text: &str) -> bool {
    let Some(instance) = dom.get(reference) else {
        return false;
    };
    let Some((key, Variant::CFrame(frame))) = db
        .stored_or_default(instance, "CFrame")
        .map(|(key, value)| (key.to_owned(), value.clone()))
    else {
        return false;
    };
    if let Some(n) = numbers(text, 3) {
        let position = rbx_dom::Vector3Data {
            x: n[0],
            y: n[1],
            z: n[2],
        };
        let _ = dom.set_property(
            reference,
            &key,
            Variant::CFrame(CFrameData { position, ..frame }),
        );
    }
    true
}

/// Exactly `count` numbers split on commas and spaces, or `None`.
fn numbers(text: &str, count: usize) -> Option<Vec<f32>> {
    let n = all_numbers(text)?;
    (n.len() == count).then_some(n)
}

fn all_numbers(text: &str) -> Option<Vec<f32>> {
    text.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().ok())
        .collect()
}

fn number_sequence(text: &str) -> Option<NumberSequence> {
    let n = all_numbers(text)?;
    if n.len() < 6 || n.len() % 3 != 0 {
        return None;
    }
    let keypoints = n
        .chunks(3)
        .map(|k| rbx_dom::NumberSequenceKeypoint {
            time: k[0],
            value: k[1],
            envelope: k[2],
        })
        .collect();
    Some(NumberSequence { keypoints })
}

fn color_sequence(text: &str) -> Option<ColorSequence> {
    let n = all_numbers(text)?;
    if n.len() < 10 || n.len() % 5 != 0 {
        return None;
    }
    let keypoints = n
        .chunks(5)
        .map(|k| rbx_dom::ColorSequenceKeypoint {
            time: k[0],
            color: rbx_dom::Color3Data {
                r: k[1],
                g: k[2],
                b: k[3],
            },
            envelope: k[4],
        })
        .collect();
    Some(ColorSequence { keypoints })
}

fn set_attribute(dom: &mut WeakDom, reference: Ref, name: &str, value: &Variant) {
    let Some(instance) = dom.get(reference) else {
        return;
    };
    let current = instance.properties().get(ATTRIBUTES_PROPERTY);
    if let Some(blob) = attributes::set_attribute(current, name, Some(value), None) {
        let _ = dom.set_property(reference, ATTRIBUTES_PROPERTY, blob);
    }
}

fn set_tag(dom: &mut WeakDom, reference: Ref, tag: &str, on: bool) {
    let Some(instance) = dom.get(reference) else {
        return;
    };
    let mut tags: Vec<String> = attributes::tags(instance.properties().get(TAGS_PROPERTY))
        .into_iter()
        .map(str::to_owned)
        .collect();
    let has = tags.iter().any(|t| t == tag);
    match (on, has) {
        (true, false) => tags.push(tag.to_owned()),
        (false, true) => tags.retain(|t| t != tag),
        _ => return,
    }
    let refs: Vec<&str> = tags.iter().map(String::as_str).collect();
    let text = attributes::encode_tags(&refs);
    let _ = dom.set_property(reference, TAGS_PROPERTY, Variant::String(text));
}

#[cfg(test)]
mod tests;
