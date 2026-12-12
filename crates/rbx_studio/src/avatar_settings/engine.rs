//! The experience's own copy of these rules, which Roblox applies to
//! every place of the experience: the universe's `engineAvatarSettings`,
//! the JSON text Studio's Avatar Settings dock sends on Save changes
//! (seen on the wire, Studio 0.750):
//! `{"version": 3, "AvatarBodyRules": {"ScaleMode": 1, …}, …}`, one object
//! per rule class with every property, enums and IDs as numbers, a
//! `NumberRange` as `[min, max]` and a `Vector3` as `[x, y, z]`.
//! An experience nobody saved one for holds `"{ }"`.

use std::collections::HashSet;
use std::sync::Mutex;

use rbx_dom::{NumberRange, Variant, Vector3Data, WeakDom};
use rbx_reflection::ReflectionDatabase;
use serde_json::{Map, Value};

use super::{Rule, Rules, Writes};

/// The schema version Studio 0.750 writes.
const VERSION: u64 = 3;

const RULES: [Rule; 7] = [
    Rule::Root,
    Rule::Body,
    Rule::Clothing,
    Rule::Accessory,
    Rule::Animation,
    Rule::Collision,
    Rule::Ability,
];

/// Property names live in the reflection database, `Writes` wants them
/// `'static`, so each distinct one is leaked once.
fn intern(name: &str) -> &'static str {
    static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut guard = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    let set = guard.get_or_insert_with(HashSet::new);
    if let Some(found) = set.get(name) {
        return found;
    }
    let leaked: &'static str = Box::leak(name.to_string().into_boxed_str());
    set.insert(leaked);
    leaked
}

/// The properties written for `rule`: every one the database lists but the
/// `…Override`s, which a place that never set one doesn't carry and
/// Roblox fills in itself.
fn names(db: &ReflectionDatabase, rule: Rule) -> Vec<&'static str> {
    db.class(rule.class())
        .map(|class| {
            class
                .properties
                .iter()
                .filter(|p| !p.name.ends_with("Override"))
                .map(|p| intern(&p.name))
                .collect()
        })
        .unwrap_or_default()
}

fn to_json(value: &Variant) -> Option<Value> {
    Some(match value {
        Variant::Bool(b) => Value::Bool(*b),
        Variant::Enum(n) => Value::from(*n),
        Variant::Int64(n) => Value::from(*n),
        Variant::Int32(n) => Value::from(*n),
        Variant::Float32(n) => Value::from(f64::from(*n)),
        Variant::NumberRange(r) => Value::from(vec![f64::from(r.min), f64::from(r.max)]),
        Variant::Vector3(v) => Value::from(vec![f64::from(v.x), f64::from(v.y), f64::from(v.z)]),
        _ => return None,
    })
}

/// `json` read as the same kind as `like`; `None` when it doesn't fit.
fn from_json(json: &Value, like: &Variant) -> Option<Variant> {
    let numbers = || -> Option<Vec<f32>> {
        json.as_array()?
            .iter()
            .map(|n| n.as_f64().map(|n| n as f32))
            .collect()
    };
    Some(match like {
        Variant::Bool(_) => Variant::Bool(json.as_bool()?),
        Variant::Enum(_) => Variant::Enum(u32::try_from(json.as_u64()?).ok()?),
        Variant::Int64(_) => Variant::Int64(json.as_i64()?),
        Variant::Int32(_) => Variant::Int32(i32::try_from(json.as_i64()?).ok()?),
        Variant::Float32(_) => Variant::Float32(json.as_f64()? as f32),
        Variant::NumberRange(_) => match numbers()?.as_slice() {
            [min, max] => Variant::NumberRange(NumberRange {
                min: *min,
                max: *max,
            }),
            _ => return None,
        },
        Variant::Vector3(_) => match numbers()?.as_slice() {
            [x, y, z] => Variant::Vector3(Vector3Data {
                x: *x,
                y: *y,
                z: *z,
            }),
            _ => return None,
        },
        _ => return None,
    })
}

/// The place's rules as Studio would save them to the experience.
pub(crate) fn to_engine_json(dom: &WeakDom, db: &ReflectionDatabase) -> String {
    let rules = Rules::find(dom);
    let mut root = Map::new();
    root.insert("version".into(), Value::from(VERSION));
    for rule in RULES {
        let fields: Map<String, Value> = names(db, rule)
            .into_iter()
            .filter_map(|name| Some((name.to_owned(), to_json(&rules.value(dom, (rule, name)))?)))
            .collect();
        root.insert(rule.class().to_owned(), Value::Object(fields));
    }
    Value::Object(root).to_string()
}

/// Whether `text` holds any rules: `"{ }"`, empty or unreadable text is the
/// experience never having had them saved.
pub(crate) fn engine_is_set(text: &str) -> bool {
    serde_json::from_str::<Map<String, Value>>(text)
        .is_ok_and(|map| RULES.iter().any(|rule| map.contains_key(rule.class())))
}

/// The writes that make the place's rules the experience's `text`: every
/// property `text` carries in a shape its kind takes. Empty when it holds
/// none.
pub(crate) fn engine_writes(text: &str, dom: &WeakDom, db: &ReflectionDatabase) -> Writes {
    let Ok(map) = serde_json::from_str::<Map<String, Value>>(text) else {
        return Writes::new();
    };
    let rules = Rules::find(dom);
    let mut writes = Writes::new();
    for rule in RULES {
        let Some(Value::Object(fields)) = map.get(rule.class()) else {
            continue;
        };
        for name in names(db, rule) {
            let like = rules.value(dom, (rule, name));
            if let Some(value) = fields.get(name).and_then(|json| from_json(json, &like)) {
                writes.push(((rule, name), value));
            }
        }
    }
    writes
}

/// Whether the experience's `text` already says what the place's rules
/// say, compared property by property, so the JSON's spacing and float
/// spelling don't matter.
pub(crate) fn engine_matches(text: &str, dom: &WeakDom, db: &ReflectionDatabase) -> bool {
    let rules = Rules::find(dom);
    engine_is_set(text)
        && engine_writes(text, dom, db)
            .iter()
            .all(|(key, value)| rules.value(dom, *key) == *value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::avatar_settings::{apply, SCALE_MODE};

    fn db() -> ReflectionDatabase {
        ReflectionDatabase::embedded()
    }

    #[test]
    fn a_place_round_trips_through_the_experience_copy() {
        let db = db();
        let mut dom = WeakDom::new();
        apply(&mut dom, &vec![(SCALE_MODE, Variant::Enum(1))]);
        let text = to_engine_json(&dom, &db);
        assert!(engine_is_set(&text));
        assert!(engine_matches(&text, &dom, &db));
        let body: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(body["version"], 3);
        assert_eq!(body["AvatarBodyRules"]["ScaleMode"], 1);
        assert_eq!(
            body["AvatarCollisionRules"]["SingleColliderSize"],
            serde_json::json!([2.0, 3.0, 1.0])
        );
        assert!(body["AvatarBodyRules"].get("HeadOverride").is_none());
    }

    #[test]
    fn studio_s_text_reads_back_into_writes() {
        let db = db();
        let dom = WeakDom::new();
        // Trimmed from what Studio 0.750 saved for a Classic Movement,
        // Single Collider, Custom Scale setup.
        let studio = r#"{ "version": 3, "AvatarBodyRules": { "ScaleMode": 1,
            "CustomHeadScale": [ 0.949999988079071, 1 ] },
            "AvatarCollisionRules": { "CollisionMode": 1 },
            "AvatarAbilityRules": { "CharacterControllerMode": 1, "HighFidelityMotionEnabled": false } }"#;
        assert!(!engine_matches(studio, &dom, &db));
        let writes = engine_writes(studio, &dom, &db);
        assert!(writes.contains(&(SCALE_MODE, Variant::Enum(1))));
        assert!(writes.contains(&(
            (Rule::Body, "CustomHeadScale"),
            crate::avatar_settings::range(0.95, 1.0)
        )));
        let mut dom = dom;
        apply(&mut dom, &writes);
        assert!(engine_matches(studio, &dom, &db));
    }

    #[test]
    fn an_empty_copy_is_unset() {
        assert!(!engine_is_set("{ }"));
        assert!(!engine_is_set(""));
        assert!(engine_writes("{ }", &WeakDom::new(), &db()).is_empty());
    }

    #[test]
    fn an_untouched_place_writes_studio_s_collision_defaults() {
        let json: Value = serde_json::from_str(&to_engine_json(&WeakDom::new(), &db())).unwrap();
        let collision = &json["AvatarCollisionRules"];
        assert_eq!(collision["HitboxSize"], serde_json::json!([2.0, 5.5, 1.0]));
        assert_eq!(collision["BodyPartsCollidableOnDeath"], Value::Bool(true));
        assert_eq!(
            collision["SingleColliderSize"],
            serde_json::json!([2.0, 3.0, 1.0])
        );
    }
}
