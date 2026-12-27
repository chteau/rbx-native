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
fn version_is_the_release_not_this_crates_own() {
    // Read from the workspace itself: this crate's number is what `version()`
    // is built from, so comparing with that would prove nothing.
    let workspace = include_str!("../../../Cargo.toml");
    let release = workspace
        .split("[workspace.package]")
        .nth(1)
        .and_then(|rest| rest.lines().find_map(|l| l.strip_prefix("version = ")))
        .expect("the workspace names a version")
        .trim_matches('"');
    let out = lines("print(version())");
    assert_eq!(out[0], release);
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

#[test]
fn camera_zoom_limits_hold_each_other_like_in_studio() {
    let out = lines(
        r#"
        local p = game:GetService("StarterPlayer")
        for _, v in { {20, 5}, {20, 30}, {20, -3}, {0.2, 0.5}, {1e6, 5}, {math.huge, 5}, {20, math.huge} } do
            p.CameraMinZoomDistance = 0.5
            p.CameraMaxZoomDistance = v[1]
            p.CameraMinZoomDistance = v[2]
            print(p.CameraMinZoomDistance, p.CameraMaxZoomDistance)
        end
        p.CameraMinZoomDistance = 0.5
        p.CameraMaxZoomDistance = 20
        p.CameraMinZoomDistance = 8
        p.CameraMaxZoomDistance = 3
        print(p.CameraMinZoomDistance, p.CameraMaxZoomDistance)
        "#,
    );
    assert_eq!(
        out,
        ["5 20", "20 20", "0.5 20", "0.5 0.5", "5 100000", "5 100000", "20 20", "8 8"]
    );
}

#[test]
fn written_values_settle_the_way_studio_stores_them() {
    let out = lines(
        r#"
        local part = Instance.new("Part")
        local function color(r, g, b)
            part.Color = Color3.new(r, g, b)
            local c = part.Color
            print(math.round(c.R * 255), math.round(c.G * 255), math.round(c.B * 255))
        end
        color(2, -1, 0.5) color(1.2, 0, 0) color(-0.1, 0.5, 1) color(0.5, 0.25, 0.999)
        local off = 0
        for n = 0, 255 do
            part.Color = Color3.fromRGB(n, n, n)
            if math.round(part.Color.R * 255) ~= n then off += 1 end
        end
        print("off", off)
        local label = Instance.new("TextLabel")
        for _, size in { 1000, 0, 14.5 } do label.TextSize = size print(label.TextSize) end
        label.ZIndex = 2.7 print(label.ZIndex)
        label.LayoutOrder = -2.7 print(label.LayoutOrder)
        label.BorderSizePixel = -3 print(label.BorderSizePixel)
        local int = Instance.new("IntValue")
        int.Value = 2.7 print(int.Value)
        local humanoid = Instance.new("Humanoid")
        humanoid.MaxHealth = 50 print(humanoid.Health)
        humanoid.Health = 80 print(humanoid.Health)
        humanoid.Health = -5 print(humanoid.Health)
        print(pcall(part.SetAttribute, part, "T", Vector3int16.new()))
        "#,
    );
    assert_eq!(
        out,
        [
            "254 1 255",
            "50 1 0",
            "231 255 255",
            "127 63 254",
            "off 0",
            "100",
            "1",
            "14",
            "2",
            "-2",
            "0",
            "3",
            "100",
            "50",
            "0",
            "false Vector3int16 is not a supported attribute type",
        ]
    );
}

#[test]
fn edit_queries_find_the_parts_in_the_place() {
    let out = lines(
        r#"
        local folder = Instance.new("Folder") folder.Parent = workspace
        local wall = Instance.new("Part") wall.Name = "Wall" wall.Parent = folder
        wall.Size, wall.Position = Vector3.new(10, 10, 1), Vector3.new(0, 500, -20)
        local rays = RaycastParams.new()
        rays.FilterType = Enum.RaycastFilterType.Include
        rays.FilterDescendantsInstances = { folder }
        local hit = workspace:Raycast(Vector3.new(0, 500, 0), Vector3.new(0, 0, -100), rays)
        print(hit.Instance, hit.Position, hit.Normal)
        local only = OverlapParams.new()
        only.FilterType = Enum.RaycastFilterType.Include
        only.FilterDescendantsInstances = { folder }
        print(#workspace:GetPartBoundsInBox(CFrame.new(0, 500, -20), Vector3.one, only))
        print(#workspace:GetPartBoundsInRadius(Vector3.new(0, 500, -17), 2, only),
            #workspace:GetPartBoundsInRadius(Vector3.new(0, 500, -17), 3, only))
        local other = wall:Clone() other.Name = "Other" other.Parent = folder
        print(#workspace:GetPartsInPart(wall, only), workspace:GetPartsInPart(wall, only)[1])
        "#,
    );
    assert_eq!(out, ["Wall 0, 500, -19.5 0, 0, 1", "1", "0 1", "1 Other"]);
}

#[test]
fn edit_signals_call_the_newest_connection_first() {
    let out = lines(
        r#"
        local got, event = {}, Instance.new("BindableEvent")
        event.Event:Connect(function() table.insert(got, "a") end)
        event.Event:Once(function() table.insert(got, "once") end)
        event.Event:Connect(function() table.insert(got, "c") end)
        event:Fire() task.wait() event:Fire() task.wait()
        print(table.concat(got, ","))
        "#,
    );
    assert_eq!(out[0], "c,once,a,c,a");
}

#[test]
fn ui_and_sound_values_stop_where_studio_stops_them() {
    let out = lines(
        r#"
        local function try(class, property, values)
            for _, value in values do
                local made = Instance.new(class)
                local ok, message = pcall(function() made[property] = value end)
                local read = made[property]
                print(if not ok then message elseif type(read) == "number"
                    then math.round(read * 100) / 100 else read)
            end
        end
        try("UIStroke", "ZIndex", { -5, 1.5 })
        try("AudioPlayer", "Volume", { -1, 11, 0 / 0 })
        try("UIPageLayout", "TweenTime", { -10, 100, 0 / 0 })
        try("UIGridLayout", "FillDirectionMaxCells", { -1, 3 })
        try("Part", "Shape", { 0.6, 2.5, -0.4, -1, 99.5, 0 / 0 })
        "#,
    );
    let refused =
        |n: i32| format!("Unable to assign property Shape. Invalid value {n} for enum PartType");
    assert_eq!(
        out,
        [
            "0",
            "1",
            "0",
            "10",
            "1",
            "0.01",
            "100",
            "0.01",
            "UIGridLayout.FillDirectionMaxCells must be set to a non-negative number",
            "3",
            "Enum.PartType.Ball",
            "Enum.PartType.Cylinder",
            "Enum.PartType.Ball",
            &refused(-1),
            &refused(99),
            "Enum.PartType.Ball",
        ]
    );
}

/// Studio 0.751 stores an `Instance` in an attribute. Ours reads and clones
/// like an `ObjectValue`'s `Value`: nil once the target is destroyed, and a
/// clone's points at the copy when the target was cloned along.
#[test]
fn an_attribute_holds_an_instance() {
    assert_eq!(
        lines(
            r#"
        local model = Instance.new("Model", workspace)
        local inside = Instance.new("Part", model)
        local outside = Instance.new("Part", workspace)
        model:SetAttribute("In", inside)
        model:SetAttribute("Out", outside)
        model:SetAttribute("Speed", 4)
        print(model:GetAttribute("In") == inside, model:GetAttributes().Out == outside)
        local copy = model:Clone()
        print(copy:GetAttribute("In") == copy:GetChildren()[1], copy:GetAttribute("Out") == outside)
        outside:Destroy()
        print(model:GetAttribute("Out"), model:GetAttributes().Out, model:GetAttribute("Speed"))
        model:SetAttribute("In", nil)
        print(model:GetAttribute("In"))
        "#
        ),
        ["true true", "true true", "nil nil 4", "nil"]
    );
}
