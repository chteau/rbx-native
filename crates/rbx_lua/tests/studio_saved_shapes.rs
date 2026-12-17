//! Properties and attributes as Studio 0.751 saves them, read and written by
//! a script: what its Command Bar prints for the same file.

use rbx_dom::{CFrameData, Instance, Ref, UDim, Variant, Vector3Data, WeakDom};
use rbx_lua::Runtime;
use rbx_reflection::ReflectionDatabase;

const WORKSPACE: Ref = Ref::new(1);
const CORNER: Ref = Ref::new(2);
const SCREEN: Ref = Ref::new(3);
const WELD: Ref = Ref::new(4);
const MODEL: Ref = Ref::new(5);

fn radius(offset: i32) -> Variant {
    Variant::UDim(UDim { scale: 0.0, offset })
}

fn at(x: f32, y: f32, z: f32) -> CFrameData {
    CFrameData {
        position: Vector3Data { x, y, z },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    }
}

/// A `UICorner`, a `ScreenGui`, a `WeldConstraint` and a `Model`, holding
/// what a place Studio saved holds for them.
fn runtime() -> Runtime {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(WORKSPACE, "Workspace", "Workspace"));
    let mut corner = Instance::new(CORNER, "UICorner", "Corner");
    for key in [
        "TopLeftRadius",
        "TopRightRadius",
        "BottomRightRadius",
        "BottomLeftRadius",
    ] {
        corner.properties_mut().insert(key.into(), radius(12));
    }
    dom.insert(corner);
    let mut screen = Instance::new(SCREEN, "ScreenGui", "Screen");
    screen
        .properties_mut()
        .insert("ScreenInsets".into(), Variant::Enum(1));
    dom.insert(screen);
    let mut weld = Instance::new(WELD, "WeldConstraint", "Weld");
    weld.properties_mut()
        .insert("State".into(), Variant::Int32(0));
    dom.insert(weld);
    let mut model = Instance::new(MODEL, "Model", "Model");
    model.properties_mut().insert(
        "WorldPivotData".into(),
        Variant::OptionalCFrame(Some(at(20.0, 2.0, 20.0))),
    );
    dom.insert(model);
    for child in [CORNER, SCREEN, WELD, MODEL] {
        dom.set_parent(child, Some(WORKSPACE));
    }
    Runtime::new(dom, ReflectionDatabase::embedded()).expect("runtime must start")
}

fn run(runtime: &mut Runtime, source: &str) -> Vec<String> {
    runtime
        .run(source)
        .expect("script must run")
        .lines()
        .to_vec()
}

#[test]
fn saved_shapes_read_as_studio_reads_them() {
    let mut runtime = runtime();
    let lines = run(
        &mut runtime,
        r#"
        local w = workspace
        print(w.Corner.CornerRadius, w.Screen.IgnoreGuiInset, w.Weld.Enabled)
        print(w.Model.WorldPivot.Position, w.Model:GetPivot().Position)
        "#,
    );
    assert_eq!(lines, ["0, 12 true false", "20, 2, 20 20, 2, 20"]);
}

#[test]
fn writes_land_where_studio_saves_them() {
    let mut runtime = runtime();
    run(
        &mut runtime,
        r#"
        local w = workspace
        w.Corner.CornerRadius = UDim.new(0, 20)
        w.Screen.IgnoreGuiInset = false
        w.Weld.Enabled = true
        "#,
    );
    let dom = runtime.dom();
    let get = |referent: Ref, key: &str| dom.get(referent).unwrap().properties().get(key).cloned();
    assert_eq!(get(CORNER, "BottomLeftRadius"), Some(radius(20)));
    assert_eq!(get(CORNER, "TopLeftRadius"), Some(radius(20)));
    assert_eq!(get(SCREEN, "ScreenInsets"), Some(Variant::Enum(2)));
    assert_eq!(get(WELD, "State"), Some(Variant::Int32(3)));
    assert_eq!(get(WELD, "Enabled"), None);
}

#[test]
fn new_instances_follow_studio() {
    let mut runtime = runtime();
    let lines = run(
        &mut runtime,
        r#"
        local c = Instance.new("UICorner") print(c.CornerRadius)
        c.CornerRadius = UDim.new(0.25, 3) print(c.TopRightRadius)
        local s = Instance.new("ScreenGui") print(s.IgnoreGuiInset)
        s.IgnoreGuiInset = true print(s.ScreenInsets)
        local f = Instance.new("Frame") f.BackgroundTransparency = 0.5 print(f.Transparency)
        f.Transparency = 0.25 print(f.BackgroundTransparency)
        local wc = Instance.new("WeldConstraint") print(wc.Enabled)
        wc.Enabled = false print(wc.Enabled)
        "#,
    );
    assert_eq!(
        lines,
        [
            "0, 8",
            "0.25, 3",
            "false",
            "Enum.ScreenInsets.DeviceSafeInsets",
            "0.5",
            "0.25",
            "true",
            "false",
        ]
    );
}

#[test]
fn every_attribute_type_round_trips() {
    let mut runtime = runtime();
    let lines = run(
        &mut runtime,
        r#"
        local p = Instance.new("Part")
        local values = {
            cf = CFrame.new(1, 2, 3), u = UDim.new(0.25, 7), u2 = UDim2.new(0.5, 10, 1, -4),
            nr = NumberRange.new(1, 5), ns = NumberSequence.new(0, 1),
            cs = ColorSequence.new(Color3.new(1, 0, 0)), rect = Rect.new(1, 2, 3, 4),
            font = Font.new("rbxasset://fonts/families/GothamSSm.json", Enum.FontWeight.Bold),
        }
        for name, value in values do p:SetAttribute(name, value) end
        local all = p:GetAttributes()
        local names = {}
        for name, value in values do
            if p:GetAttribute(name) == value and all[name] == value then table.insert(names, name) end
        end
        table.sort(names)
        print(table.concat(names, " "))
        "#,
    );
    assert_eq!(lines, ["cf cs font nr ns rect u u2"]);
}

#[test]
fn a_font_prints_like_studio() {
    let mut runtime = runtime();
    let lines = run(
        &mut runtime,
        r#"print(Font.new("rbxasset://fonts/families/GothamSSm.json", Enum.FontWeight.Bold, Enum.FontStyle.Italic))"#,
    );
    assert_eq!(
        lines,
        ["Font { Family = rbxasset://fonts/families/GothamSSm.json, Weight = Bold, Style = Italic }"]
    );
}
