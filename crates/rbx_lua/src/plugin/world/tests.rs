use rbx_dom::WeakDom;

use crate::plugin::testing::test_vm;

fn eval(src: &str) -> String {
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let (lua, _env, _dom) = test_vm(dom, true);
    lua.load(src).eval::<String>().unwrap()
}

const WALL: &str = r#"
    local ws = game:GetService("Workspace")
    local wall = Instance.new("Part")
    wall.Size = Vector3.new(2, 10, 10)
    wall.Position = Vector3.new(10, 0, 0)
    wall.Parent = ws
"#;

#[test]
fn raycast_hits_nearest_face() {
    let out = eval(&format!(
        r#"{WALL}
        local hit = ws:Raycast(Vector3.new(0, 0, 0), Vector3.new(50, 0, 0))
        return string.format("%.2f %.2f %.2f", hit.Position.X, hit.Normal.X, hit.Distance)"#
    ));
    assert_eq!(out, "9.00 -1.00 9.00");
}

#[test]
fn raycast_miss_and_exclude() {
    let out = eval(&format!(
        r#"{WALL}
        local miss = ws:Raycast(Vector3.new(0, 50, 0), Vector3.new(50, 0, 0))
        local params = RaycastParams.new()
        params.FilterDescendantsInstances = {{wall}}
        local skipped = ws:Raycast(Vector3.new(0, 0, 0), Vector3.new(50, 0, 0), params)
        return tostring(miss) .. " " .. tostring(skipped)"#
    ));
    assert_eq!(out, "nil nil");
}

#[test]
fn bounds_in_box_finds_overlapping_parts() {
    let out = eval(&format!(
        r#"{WALL}
        local near = ws:GetPartBoundsInBox(CFrame.new(10, 0, 0), Vector3.new(1, 1, 1))
        local far = ws:GetPartBoundsInBox(CFrame.new(-30, 0, 0), Vector3.new(1, 1, 1))
        return #near .. " " .. #far"#
    ));
    assert_eq!(out, "1 0");
}

#[test]
fn text_size_scales_with_length_and_wraps() {
    let out = eval(
        r#"local ts = game:GetService("TextService")
        local one = ts:GetTextSize("aaaa", 10, Enum.Font.SourceSans, Vector2.new(1000, 1000))
        local wrapped = ts:GetTextSize("aaaa", 10, Enum.Font.SourceSans, Vector2.new(15, 1000))
        return one.X .. " " .. one.Y .. " " .. wrapped.Y"#,
    );
    assert_eq!(out, "20 10 20");
}

#[test]
fn a_tween_plays_over_the_frames_it_takes() {
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let (lua, env, _dom) = test_vm(dom, true);
    lua.load(
        r#"part = Instance.new("Part")
        local tween = game:GetService("TweenService"):Create(
            part, TweenInfo.new(1, Enum.EasingStyle.Linear), {Transparency = 0.5})
        tween.Completed:Connect(function(s) state = s end)
        tween:Play()"#,
    )
    .exec()
    .unwrap();
    let read = || {
        lua.load(r#"return part.Transparency .. " " .. tostring(state)"#)
            .eval::<String>()
            .unwrap()
    };
    let frame = |dt| crate::engine::frame::fire(&lua, 0.0, dt, |fired| fired.unwrap());
    assert_eq!(read(), "0 nil");
    assert!(crate::engine::frame::listened(&env.engine));
    frame(0.5);
    assert_eq!(read(), "0.25 nil");
    frame(0.5);
    assert_eq!(read(), "0.5 Enum.PlaybackState.Completed");
    assert!(!crate::engine::frame::listened(&env.engine));
}

#[test]
fn marketplace_errors() {
    let out = eval(
        r#"local ok, err = pcall(function() return game:GetService("MarketplaceService"):PromptPurchase(nil, 1) end)
        return tostring(ok) .. " " .. tostring(err):match("not available in rbx%-native")"#,
    );
    assert_eq!(out, "false not available in rbx-native");
}

#[test]
fn players_exists_on_a_place_without_one() {
    let out = eval(
        r#"local players = game:GetService("Players")
        return players.ClassName .. " " .. tostring(game:GetService("Players") == players)"#,
    );
    assert_eq!(out, "Players true");
}

#[test]
fn load_asset_wraps_the_asset_in_a_model_parented_to_nil() {
    super::mock_models();
    let out = eval(
        r#"local model = game:GetService("InsertService"):LoadAsset(1)
        local part = model:FindFirstChild("Crate")
        return model.ClassName .. " " .. model.Name .. " " .. tostring(model.Parent)
            .. " " .. part.ClassName .. " " .. part.Face.ClassName"#,
    );
    assert_eq!(out, "Model Model nil Part Decal");
}

#[test]
fn get_objects_returns_the_asset_s_own_roots() {
    super::mock_models();
    let out = eval(
        r#"local list = game:GetObjects("rbxassetid://1")
        local again = game:GetObjects("http://www.roblox.com/asset/?id=1")
        return #list .. " " .. list[1].Name .. " " .. tostring(list[1].Parent) .. " " .. #again"#,
    );
    assert_eq!(out, "1 Crate nil 1");
}

#[test]
fn a_missing_asset_errors_like_studio() {
    super::mock_models();
    let out = eval(
        r#"local ok, err = pcall(function()
            return game:GetService("InsertService"):LoadAsset(2)
        end)
        return tostring(ok) .. " " .. err"#,
    );
    assert!(out.ends_with("Request asset was not found"), "{out}");
    assert!(out.starts_with("false "), "{out}");
}

#[test]
fn bounds_in_box_answers_on_every_world_root() {
    let out = eval(&format!(
        r#"{WALL}
        local params = OverlapParams.new()
        local plain = workspace:GetPartBoundsInBox(CFrame.new(10, 0, 0), Vector3.new(1, 1, 1))
        local with = ws:GetPartBoundsInBox(CFrame.new(10, 0, 0), Vector3.new(1, 1, 1), params)
        local model = Instance.new("WorldModel")
        model.Parent = ws
        local inside = wall:Clone()
        inside.Position = Vector3.new(100, 0, 0)
        inside.Parent = model
        local found = model:GetPartBoundsInBox(CFrame.new(100, 0, 0), Vector3.new(1, 1, 1))
        return typeof(plain) .. #plain .. " " .. #with .. " " .. typeof(found) .. tostring(found and found[1] == inside)"#
    ));
    assert_eq!(out, "table1 1 tabletrue");
}

/// A `WorldModel` is a world of its own: Workspace's queries don't return
/// the parts in one, here in Edit as in a run.
#[test]
fn workspace_queries_skip_parts_in_a_world_model() {
    let out = eval(&format!(
        r#"{WALL}
        local model = Instance.new("WorldModel")
        model.Parent = ws
        local inside = wall:Clone()
        inside.Position = Vector3.new(100, 0, 0)
        inside.Parent = model
        local at = CFrame.new(100, 0, 0)
        local box = ws:GetPartBoundsInBox(at, Vector3.new(1, 1, 1))
        local ray = ws:Raycast(Vector3.new(100, 50, 0), Vector3.new(0, -100, 0))
        local own = model:Raycast(Vector3.new(100, 50, 0), Vector3.new(0, -100, 0))
        return #box .. " " .. tostring(ray) .. " " .. tostring(own and own.Instance == inside)"#
    ));
    assert_eq!(out, "0 nil true");
}
