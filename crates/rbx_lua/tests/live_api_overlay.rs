//! A class only a newer Roblox API dump has, laid over the bundled one the
//! way the editor does at startup: scripts create it, set and read its
//! properties, connect to its events, call its unimplemented methods, and
//! the place formats save and load it.
//!
//! Its own test binary: the overlay goes into the process-wide database,
//! which has to happen before anything else builds it.

use rbx_dom::{Variant, WeakDom};
use rbx_lua::{LineKind, Runtime};
use rbx_reflection::{ActiveDump, ReflectionDatabase};
use serde_json::{json, Value};

const API_DUMP_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/API-Dump.json"
));

fn database() -> ReflectionDatabase {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        let mut dump: Value = serde_json::from_str(API_DUMP_JSON).unwrap();
        dump["Classes"].as_array_mut().unwrap().push(json!({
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
                {"MemberType": "Function", "Name": "Reset", "Parameters": [],
                 "ReturnType": {"Category": "Primitive", "Name": "void"}, "Security": "None"},
                {"MemberType": "Event", "Name": "Pulsed", "Parameters": [], "Security": "None"}
            ]
        }));
        dump["Enums"]
            .as_array_mut()
            .unwrap()
            .push(json!({"Name": "FutureMode", "Items": [
                {"Name": "Calm", "Value": 0}, {"Name": "Wild", "Value": 1}
            ]}));
        assert!(ReflectionDatabase::install_overlay(
            dump.to_string(),
            "version-test".to_owned()
        ));
    });
    ReflectionDatabase::embedded()
}

fn place() -> WeakDom {
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    dom
}

#[test]
fn the_overlay_is_what_the_shared_database_answers_from() {
    database();
    match ReflectionDatabase::active_dump() {
        ActiveDump::Fetched { version, added } => {
            assert_eq!(version, "version-test");
            assert_eq!((added.classes, added.enums), (1, 1));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_script_drives_a_class_only_the_overlay_has() {
    let mut runtime = Runtime::new(place(), database()).unwrap();
    let output = runtime
        .run(
            r#"
            local w = Instance.new("FutureWidget")
            w.Name = "Widget"
            w.Parent = workspace
            local seen = {}
            w.Changed:Connect(function(name) table.insert(seen, name) end)
            w:GetPropertyChangedSignal("Glow"):Connect(function() table.insert(seen, "glow") end)
            w.Glow = 0.5
            w.Mode = Enum.FutureMode.Wild
            task.wait()
            print(w.Glow, w.Mode, w.Archivable, table.concat(seen, ","))
            local first, second = w:Simulate(), w:Simulate()
            print(type(first), #first, w:Reset())
            local connection = w.Pulsed:Connect(function() end)
            print(typeof(connection), connection.Connected)
            print(pcall(function() return w.Nope end))
            "#,
        )
        .unwrap();
    let warnings: Vec<&String> = output
        .lines()
        .iter()
        .zip(output.kinds())
        .filter(|(_, kind)| **kind == LineKind::Warn)
        .map(|(line, _)| line)
        .collect();
    assert_eq!(
        warnings,
        [
            "FutureWidget.Simulate isn't simulated by Local Run yet",
            "FutureWidget.Reset isn't simulated by Local Run yet",
            "FutureWidget.Pulsed isn't simulated by Local Run yet",
        ]
    );
    let printed: Vec<&String> = output
        .lines()
        .iter()
        .zip(output.kinds())
        .filter(|(_, kind)| **kind == LineKind::Print)
        .map(|(line, _)| line)
        .collect();
    assert_eq!(
        printed,
        [
            "0.5 Enum.FutureMode.Wild true Glow,glow,Mode",
            "table 0 nil",
            "RBXScriptConnection true",
            "false Nope is not a valid member of FutureWidget \"Workspace.Widget\"",
        ]
    );

    let dom = runtime.into_dom();
    for reloaded in [
        rbx_binary::deserialize(&rbx_binary::serialize(&dom).unwrap()).unwrap(),
        rbx_xml::deserialize(&rbx_xml::serialize(&dom).unwrap()).unwrap(),
    ] {
        let workspace = reloaded.get(reloaded.root_refs()[0]).unwrap();
        let widget = reloaded.get(workspace.children()[0]).unwrap();
        assert_eq!(widget.class(), "FutureWidget");
        assert_eq!(
            widget.properties().get("Glow"),
            Some(&Variant::Float32(0.5))
        );
        assert_eq!(widget.properties().get("Mode"), Some(&Variant::Enum(1)));
    }
}
