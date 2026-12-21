use rbx_lua::Runtime;
use rbx_reflection::ReflectionDatabase;

const PLACE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/tests/TestPlace.rbxl"
));

fn runtime() -> Runtime {
    Runtime::new(
        rbx_binary::deserialize(PLACE).unwrap(),
        ReflectionDatabase::embedded(),
    )
    .unwrap()
}

fn lines(src: &str) -> Vec<String> {
    runtime().run(src).unwrap().lines().to_vec()
}

#[test]
fn enum_api() {
    let out = lines(
        r#"
        local item = Enum.Material.Plastic
        print(item:IsA("Material"), item:IsA("Font"))
        print(Enum.Material:FromName("Plastic") == item, Enum.Material:FromName("Nope"))
        print(Enum.Material:FromValue(item.Value) == item, Enum.Material:FromValue(-5))
        print(typeof(Enum.Material), typeof(item), typeof(Enum))
        "#,
    );
    assert_eq!(out[0], "true false");
    assert_eq!(out[1], "true nil");
    assert_eq!(out[2], "true nil");
    assert_eq!(out[3], "Enum EnumItem Enums");
}

#[test]
fn game_api() {
    let out = lines(
        r#"
        print(game:IsA("DataModel"), game:IsA("ServiceProvider"), game:IsA("Instance"), game:IsA("Part"))
        print(game:FindService("Workspace") == workspace, game:FindService("Players") == nil or true)
        print(game:GetFullName(), game.PlaceId, game.GameId, game.CreatorId, game.PlaceVersion)
        print(game.JobId == "", game.CreatorType == Enum.CreatorType.User)
        "#,
    );
    assert_eq!(out[0], "true true true false");
    assert_eq!(out[1], "true true");
    assert_eq!(out[2], "game 0 0 0 0");
    assert_eq!(out[3], "true true");
}

#[test]
fn version_global() {
    let out = lines("print(version())");
    assert_eq!(out[0], env!("CARGO_PKG_VERSION"));
}

#[test]
fn debug_id_is_stable() {
    let out = lines(
        r#"
        local a = Instance.new("Part")
        local b = Instance.new("Part")
        print(a:GetDebugId() == a:GetDebugId(), a:GetDebugId() ~= b:GetDebugId())
        "#,
    );
    assert_eq!(out[0], "true true");
}

#[test]
fn model_bounds() {
    let out = lines(
        r#"
        local model = Instance.new("Model")
        local a = Instance.new("Part")
        a.Size = Vector3.new(2, 2, 2)
        a.CFrame = CFrame.new(0, 0, 0)
        a.Parent = model
        local b = Instance.new("Part")
        b.Size = Vector3.new(2, 2, 2)
        b.CFrame = CFrame.new(10, 0, 0)
        b.Parent = model
        local size = model:GetExtentsSize()
        print(string.format("%.3f %.3f %.3f", size.X, size.Y, size.Z))
        local cf, s = model:GetBoundingBox()
        print(string.format("%.3f %.3f %.3f", cf.X, cf.Y, cf.Z))
        print(string.format("%.3f", s.X))
        "#,
    );
    assert_eq!(out[0], "12.000 2.000 2.000");
    assert_eq!(out[1], "5.000 0.000 0.000");
    assert_eq!(out[2], "12.000");
}

/// With no `PrimaryPart` and no `WorldPivot`, Studio squares a model's box
/// to the part covering the most ground, whatever order they came in; the
/// numbers are Studio's own.
#[test]
fn a_model_without_a_primary_part_is_squared_to_its_widest_part() {
    let out = lines(
        r#"
        local A = CFrame.new(0, 50, 0) * CFrame.Angles(0, 0, 0.3)
        local C = CFrame.new(3, 52, 1) * CFrame.Angles(0.2, 0.4, 0)
        local function part(cf, size)
            local p = Instance.new("Part")
            p.Size = size or Vector3.new(4, 1, 2)
            p.CFrame = cf
            return p
        end
        local function show(...)
            local m = Instance.new("Model")
            for _, p in { ... } do p.Parent = m end
            local cf, s = m:GetBoundingBox()
            print(string.format("%.3f %.3f %.3f | %.3f %.3f %.3f", s.X, s.Y, s.Z, cf.X, cf.Y, cf.Z))
            return m
        end
        show(part(A))
        show(part(A), part(C))
        show(part(C), part(A))
        show(part(A, Vector3.new(6, 1, 2)), part(C))
        local m = show(part(A), part(C))
        m.PrimaryPart = m:GetChildren()[1]
        print(string.format("%.3f", m:GetExtentsSize().X))
        m.PrimaryPart = nil
        print(string.format("%.3f", m:GetExtentsSize().X))
        "#,
    );
    assert_eq!(
        out,
        [
            "4.000 1.000 2.000 | 0.000 50.000 0.000",
            "6.823 3.905 4.389 | 1.235 50.686 0.172",
            "6.823 3.905 4.389 | 1.235 50.686 0.172",
            "7.725 4.195 4.706 | 0.757 50.538 0.172",
            "6.823 3.905 4.389 | 1.235 50.686 0.172",
            "7.725",
            "6.823",
        ]
    );
}

#[test]
fn part_queries_and_non_models() {
    let out = lines(
        r#"
        local p = Instance.new("Part")
        print(#p:GetTouchingParts(), #p:GetConnectedParts())
        print(pcall(function() return p:GetBoundingBox() end))
        "#,
    );
    assert_eq!(out[0], "0 0");
    assert!(out[1].starts_with("false"));
    assert!(out[1].contains("GetBoundingBox is not a valid member of Part"));
}

#[test]
fn text_scaled_and_text_wrapped_move_together() {
    let out = lines(
        r#"
        local label = Instance.new("TextLabel")
        label.TextScaled = true
        print(label.TextWrapped)
        label.TextWrapped = false
        print(label.TextScaled)
        label.TextWrapped = true
        label.TextScaled = true
        label.TextScaled = false
        print(label.TextWrapped)
        label.TextWrapped = false
        label.TextWrapped = true
        print(label.TextScaled)
        "#,
    );
    // The real client's answers (`gui_text_scaled` fidelity recording).
    assert_eq!(out, ["true", "false", "true", "false"]);
}

#[test]
fn a_ui_blurs_transparency_stays_between_zero_and_one() {
    let out = lines(
        r#"
        local blur = Instance.new("UIBlur")
        blur.Transparency = 2
        print(blur.Transparency)
        blur.Transparency = -1
        print(blur.Transparency)
        blur.Transparency = 0.5
        print(blur.Transparency)
        "#,
    );
    // Studio 0.750's Command Bar reads back the same.
    assert_eq!(out, ["1", "0", "0.5"]);
}
