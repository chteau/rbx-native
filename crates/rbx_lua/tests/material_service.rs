//! `Lighting.Technology`, `MaterialService`'s `<Material>Name` properties
//! and its base material overrides, from the Command Bar (which MCP's
//! `execute_luau` shares) and from a plugin. Every expected line is what
//! real Studio 0.751 printed for the same code in that context.

use std::path::PathBuf;

use rbx_dom::{Variant, WeakDom};
use rbx_lua::plugin::{Context, Input, Origin, OutputKind, PluginHost, PluginSource, SourceBody};
use rbx_lua::Runtime;
use rbx_reflection::ReflectionDatabase;

/// The same probe Studio ran in every context.
const PROBE: &str = r#"
local L = game:GetService("Lighting")
local M = game:GetService("MaterialService")
local function t(f) print(pcall(f)) end
t(function() return L.Technology end)
t(function() L.Technology = Enum.Technology.Future end)
t(function() return L.LightingStyle end)
t(function() L.LightingStyle = Enum.LightingStyle.Realistic end)
t(function() L.PrioritizeLightingQuality = true end)
t(function() return M.BrickName end)
t(function() M.BrickName = "X" end)
t(function() return M:GetBaseMaterialOverride(Enum.Material.Wood) end)
t(function() M:SetBaseMaterialOverride(Enum.Material.Wood, "Foo") return M:GetBaseMaterialOverride(Enum.Material.Wood) end)
"#;

/// What Studio's Command Bar and a plugin both printed for [`PROBE`].
const EDIT: [&str; 9] = [
    "false The current thread cannot read 'Technology' (lacking capability RobloxScript)",
    "false The current thread cannot write 'Technology' (lacking capability RobloxScript)",
    "true Enum.LightingStyle.Soft",
    "true",
    "true",
    "false BrickName is not a valid member of MaterialService \"MaterialService\"",
    "false BrickName is not a valid member of MaterialService \"MaterialService\"",
    "true Wood",
    "true Foo",
];

fn command_bar(dom: WeakDom, source: &str) -> (Vec<String>, WeakDom) {
    let mut runtime = Runtime::new(dom, ReflectionDatabase::embedded()).unwrap();
    let output = runtime.run(source).unwrap_or_else(|e| panic!("{e:?}"));
    let lines = output.lines().to_vec();
    (lines, runtime.into_dom())
}

fn empty() -> WeakDom {
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let lighting = dom.new_instance("Lighting", "Lighting", None);
    dom.set_property(lighting, "LightingStyle", Variant::Enum(1))
        .unwrap();
    dom.take_changes();
    dom
}

#[test]
fn the_command_bar_reads_and_refuses_what_studio_does() {
    assert_eq!(command_bar(empty(), PROBE).0, EDIT);
}

#[test]
fn a_plugin_reads_and_refuses_what_studio_does() {
    let dir = std::env::temp_dir().join(format!("rbx_lua_material_service_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut host = PluginHost::new(ReflectionDatabase::embedded(), Some(dir.clone()));
    host.add(PluginSource {
        name: "Probe".to_string(),
        body: SourceBody::Luau(PROBE.to_string()),
        origin: Origin::Roblox {
            path: PathBuf::from("Probe.lua"),
        },
    });
    let mut dom = empty();
    let out = host.dispatch(&mut dom, Context::default(), Input::Start);
    let _ = std::fs::remove_dir_all(&dir);
    let lines: Vec<String> = out
        .output
        .iter()
        .inspect(|l| assert_ne!(l.kind, OutputKind::Error, "{}", l.text))
        .map(|l| l.text.clone())
        .collect();
    assert_eq!(lines, EDIT);
}

#[test]
fn overrides_take_any_name_but_only_materials_with_a_name_property() {
    let (lines, _) = command_bar(
        empty(),
        r#"
local M = game:GetService("MaterialService")
local function t(f) print(pcall(f)) end
local changed = {}
M.Changed:Connect(function(p) table.insert(changed, p) end)
t(function() return M:GetBaseMaterialOverride(Enum.Material.Air) end)
t(function() return M:GetBaseMaterialOverride(Enum.Material.Neon) end)
t(function() return M:GetBaseMaterialOverride("Slate") end)
t(function() return M:GetBaseMaterialOverride(848) end)
t(function() return M:GetBaseMaterialOverride() end)
t(function() return M:GetBaseMaterialOverride("Nope") end)
t(function() M:SetBaseMaterialOverride(Enum.Material.Slate, "Nope") return M:GetBaseMaterialOverride(Enum.Material.Slate) end)
t(function() M:SetBaseMaterialOverride(Enum.Material.Slate, "") return M:GetBaseMaterialOverride(Enum.Material.Slate) end)
t(function() M:SetBaseMaterialOverride(Enum.Material.Water, "W") end)
t(function() M:SetBaseMaterialOverride(Enum.Material.Slate) end)
t(function() M:SetBaseMaterialOverride(Enum.Material.Slate, 5) return M:GetBaseMaterialOverride(Enum.Material.Slate) end)
t(function() return M.GetBaseMaterialOverride(Enum.Material.Brick) end)
t(function() M:SetBaseMaterialOverride("Nope", "x") end)
t(function() return M:GetPropertyChangedSignal("SlateName") end)
task.wait()
print(#changed)
"#,
    );
    assert_eq!(
        lines,
        [
            "false GetBaseMaterialOverride failed: Material 'Air' is not supported.",
            "false GetBaseMaterialOverride failed: Material 'Neon' is not supported.",
            "true Slate",
            "true Brick",
            "false Argument 1 missing or nil",
            "false Unable to cast string to Material",
            "true Nope",
            "true ",
            "false SetBaseMaterialOverride failed: Material 'Water' is not supported.",
            "false Argument 2 missing or nil",
            "true 5",
            "false Expected ':' not '.' calling member function GetBaseMaterialOverride",
            "false Unable to cast string to Material",
            "false SlateName is not a scriptable property.",
            "0",
        ]
    );
}

#[test]
fn an_override_is_the_name_property_and_survives_a_save() {
    let (_, dom) = command_bar(
        empty(),
        r#"game:GetService("MaterialService"):SetBaseMaterialOverride(Enum.Material.Brick, "BrickVar")"#,
    );
    let bytes = rbx_binary::serialize(&dom).unwrap();
    let reloaded = rbx_binary::deserialize(&bytes).unwrap();
    let service = reloaded
        .root_refs()
        .iter()
        .find_map(|&r| reloaded.get(r).filter(|i| i.class() == "MaterialService"))
        .expect("the service is saved");
    assert_eq!(
        service.properties().get("BrickName"),
        Some(&Variant::String("BrickVar".into()))
    );
    let (lines, _) = command_bar(
        reloaded,
        r#"print(game:GetService("MaterialService"):GetBaseMaterialOverride(Enum.Material.Brick))"#,
    );
    assert_eq!(lines, ["BrickVar"]);
}

#[test]
fn get_material_variant_finds_one_anywhere_under_the_service() {
    let (lines, _) = command_bar(
        empty(),
        r#"
            local MS = game:GetService("MaterialService")
            local f = Instance.new("Folder") f.Parent = MS
            local v = Instance.new("MaterialVariant") v.Name = "Bar" v.BaseMaterial = Enum.Material.Slate v.Parent = f
            local w = Instance.new("MaterialVariant") w.Name = "Ws" w.BaseMaterial = Enum.Material.Slate w.Parent = workspace
            print(MS:GetMaterialVariant(Enum.Material.Slate, "Bar") == v, MS:GetMaterialVariant("Slate", "Bar") == v,
                MS:GetMaterialVariant(Enum.Material.Brick, "Bar"), MS:GetMaterialVariant(Enum.Material.Slate, "Ws"))
            print(pcall(MS.GetMaterialVariant, MS, Enum.Material.Slate))
            "#,
    );
    assert_eq!(
        lines,
        ["true true nil nil", "false Argument 2 missing or nil"]
    );
}
