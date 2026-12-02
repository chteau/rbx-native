use serde_json::{json, Value};

use crate::{Member, ReflectionDatabase};
use rbx_dom::Variant;

const API_DUMP_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/API-Dump.json"
));
const DEFAULTS_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/reflection-defaults.json"
));

fn bundled() -> ReflectionDatabase {
    ReflectionDatabase::from_json_str(API_DUMP_JSON)
        .and_then(|db| db.with_defaults(DEFAULTS_JSON))
        .unwrap()
}

fn classes(dump: &mut Value) -> &mut Vec<Value> {
    dump["Classes"].as_array_mut().unwrap()
}

/// The bundled dump as a later release might ship it: a new class, enum
/// and members, minus a class and a property that release retired.
fn newer() -> ReflectionDatabase {
    let mut dump: Value = serde_json::from_str(API_DUMP_JSON).unwrap();
    classes(&mut dump).retain(|class| class["Name"] != "Sparkles");
    for class in classes(&mut dump).iter_mut() {
        let name = class["Name"].as_str().map(str::to_owned);
        let members = class["Members"].as_array_mut().unwrap();
        match name.as_deref() {
            Some("BasePart") => members.retain(|m| m["Name"] != "Anchored"),
            Some("Part") => members.push(json!({
                "MemberType": "Property", "Name": "Sheen", "Category": "Appearance",
                "ValueType": {"Category": "Primitive", "Name": "float"},
                "Security": {"Read": "None", "Write": "None"},
                "Serialization": {"CanLoad": true, "CanSave": true}
            })),
            _ => {}
        }
    }
    classes(&mut dump).push(json!({
        "Name": "FutureWidget", "Superclass": "Instance", "Tags": [],
        "Members": [
            {"MemberType": "Property", "Name": "Glow", "Category": "Data",
             "ValueType": {"Category": "Primitive", "Name": "float"},
             "Security": {"Read": "None", "Write": "None"},
             "Serialization": {"CanLoad": true, "CanSave": true}},
            {"MemberType": "Property", "Name": "Mode", "Category": "Data",
             "ValueType": {"Category": "Enum", "Name": "FutureMode"},
             "Security": {"Read": "None", "Write": "None"},
             "Serialization": {"CanLoad": true, "CanSave": true}},
            {"MemberType": "Function", "Name": "Simulate", "Parameters": [],
             "ReturnType": {"Category": "Group", "Name": "Array"}, "Security": "None"},
            {"MemberType": "Event", "Name": "Pulsed", "Parameters": [], "Security": "None"}
        ]
    }));
    let enums = dump["Enums"].as_array_mut().unwrap();
    enums.push(json!({"Name": "FutureMode", "Items": [
        {"Name": "Calm", "Value": 0}, {"Name": "Wild", "Value": 1}
    ]}));
    for e in enums.iter_mut().filter(|e| e["Name"] == "Material") {
        e["Items"]
            .as_array_mut()
            .unwrap()
            .push(json!({"Name": "Starlight", "Value": 9999}));
    }
    ReflectionDatabase::from_json_str(&dump.to_string()).unwrap()
}

#[test]
fn a_newer_dump_adds_and_never_removes() {
    let mut db = bundled();
    let report = db.merge_newer(newer()).unwrap();
    assert_eq!(
        (
            report.classes,
            report.members,
            report.enums,
            report.enum_items
        ),
        (1, 1, 1, 1)
    );

    assert!(db.is_subclass_of("FutureWidget", "Instance"));
    assert_eq!(
        db.resolve_property("FutureWidget", "Glow")
            .unwrap()
            .value_type,
        "float"
    );
    assert!(db.resolve_property("Part", "Sheen").is_some());
    assert_eq!(db.enum_value("Material", "Starlight"), Some(9999));
    assert_eq!(db.enum_value("FutureMode", "Wild"), Some(1));
    match db.resolve_member("FutureWidget", "Simulate") {
        Some(("FutureWidget", Member::Function(f))) => assert!(f.returns_table()),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        db.resolve_member("FutureWidget", "Pulsed"),
        Some(("FutureWidget", Member::Event(_)))
    ));
    // Inherited members reach the new class too.
    assert!(matches!(
        db.resolve_member("FutureWidget", "Destroying"),
        Some(("Instance", Member::Event(_)))
    ));

    // What the newer release dropped is still known.
    assert!(db.class("Sparkles").is_some());
    assert!(db.resolve_property("Part", "Anchored").is_some());
    assert_eq!(db.enum_value("Material", "Plastic"), Some(256));
}

#[test]
fn what_a_newer_dump_adds_gets_a_default_and_recorded_ones_stay() {
    let mut db = bundled();
    let anchored = db.default_value("Part", "Anchored").cloned();
    db.merge_newer(newer()).unwrap();

    // Copied from another class's recorded `Instance` default.
    assert_eq!(
        db.default_value("FutureWidget", "Archivable"),
        Some(&Variant::Bool(true))
    );
    assert_eq!(
        db.default_value("FutureWidget", "Glow"),
        Some(&Variant::Float32(0.0))
    );
    assert_eq!(
        db.default_value("FutureWidget", "Mode"),
        Some(&Variant::Enum(0))
    );
    // Inherited by a creatable subclass of `Part`.
    assert_eq!(
        db.default_value("SpawnLocation", "Sheen"),
        Some(&Variant::Float32(0.0))
    );
    assert_eq!(db.default_value("Part", "Anchored").cloned(), anchored);
}

#[test]
fn a_dump_that_looks_wrong_changes_nothing() {
    let mut db = bundled();
    let mut dump: Value = serde_json::from_str(API_DUMP_JSON).unwrap();
    classes(&mut dump).retain(|class| class["Name"] != "Workspace");
    let stripped = ReflectionDatabase::from_json_str(&dump.to_string()).unwrap();
    assert!(db.merge_newer(stripped).unwrap_err().contains("Workspace"));

    let mut dump: Value = serde_json::from_str(API_DUMP_JSON).unwrap();
    classes(&mut dump).truncate(700);
    for core in [
        "Instance",
        "DataModel",
        "Workspace",
        "BasePart",
        "Part",
        "Model",
        "Script",
    ] {
        if !classes(&mut dump).iter().any(|c| c["Name"] == core) {
            let full: Value = serde_json::from_str(API_DUMP_JSON).unwrap();
            let class = full["Classes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["Name"] == core)
                .unwrap()
                .clone();
            classes(&mut dump).push(class);
        }
    }
    let small = ReflectionDatabase::from_json_str(&dump.to_string()).unwrap();
    assert!(db
        .merge_newer(small)
        .unwrap_err()
        .contains("classes against"));

    assert!(ReflectionDatabase::from_json_str("{\"Classes\": 3}").is_err());
    assert_eq!(db.class_names().count(), bundled().class_names().count());
}
