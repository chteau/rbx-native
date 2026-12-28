//! Command bar runs checked against what Studio's command bar prints for
//! the same code in edit mode.

use rbx_dom::Variant;

use super::*;

fn lines(source: &str) -> Vec<String> {
    lines_with(source, None)
}

/// `signal_behavior` is the Workspace's stored `SignalBehavior2`.
fn lines_with(source: &str, signal_behavior: Option<u32>) -> Vec<String> {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    if let Some(behavior) = signal_behavior {
        dom.set_property(workspace, "SignalBehavior2", Variant::Enum(behavior))
            .unwrap();
    }
    match Runtime::new(dom, ReflectionDatabase::embedded())
        .unwrap()
        .run(source)
    {
        Ok(output) => output.lines().to_vec(),
        Err(error) => panic!("{error} after {:?}", error.output.lines()),
    }
}

#[test]
fn an_on_invoke_that_yields_hands_back_its_value() {
    let printed = lines(
        "local f = Instance.new('BindableFunction') \
         f.OnInvoke = function(x) task.wait(0.01) return x * 2, 'done' end \
         print(f:Invoke(21)) \
         local r = Instance.new('RemoteFunction') \
         r.OnServerInvoke = function(player, x) task.wait() return player, x end \
         print(r:InvokeServer(5)) \
         print(pcall(function() return Instance.new('BindableFunction'):Invoke() end))",
    );
    assert_eq!(
        printed,
        [
            "42 done",
            "nil 5",
            "false OnInvoke is not set on this BindableFunction"
        ]
    );
}

#[test]
fn parenting_fires_changed_for_parent() {
    let printed = lines(
        "local p = Instance.new('Part') local got = {} local n = 0 \
         p.Changed:Connect(function(name) table.insert(got, name) end) \
         p:GetPropertyChangedSignal('Parent'):Connect(function() n += 1 end) \
         p.Parent = workspace p.Parent = nil task.wait() \
         print(table.concat(got, ','), n) \
         local v = Instance.new('IntValue') local heard = 0 \
         v.Changed:Connect(function() heard += 1 end) \
         v.Parent = workspace task.wait() print(heard)",
    );
    assert_eq!(printed, ["Parent,Parent 2", "0"]);
}

#[test]
fn a_destroyed_instance_has_its_parent_locked() {
    let printed = lines(
        "local p = Instance.new('Part') p:Destroy() \
         print(pcall(function() p.Parent = workspace end)) \
         print(pcall(function() p.Parent = nil end))",
    );
    assert_eq!(
        printed,
        [
            "false The Parent property of Part is locked, current parent: NULL, new parent Workspace",
            "true",
        ]
    );
}

#[test]
fn a_destroyed_instance_stays_readable_and_writable() {
    let printed = lines(
        "local p = Instance.new('Part') p.Name = 'A' p.Parent = workspace \
         local c = Instance.new('Folder', p) p:Destroy() \
         print(p.Name, p.Parent, c.Parent, #p:GetChildren()) \
         p.Name = 'x' p.Transparency = 0.5 print(p.Name, p.Transparency, p:GetFullName()) \
         print(pcall(function() p.Parent = workspace end)) \
         print(p:FindFirstChild('Folder'), p:IsDescendantOf(game)) \
         print(pcall(function() p:ClearAllChildren() end)) \
         local copy = p:Clone() print(copy.Name, copy.Transparency, copy.Parent)",
    );
    assert_eq!(
        printed,
        [
            "A nil nil 0",
            "x 0.5 x",
            "false The Parent property of x is locked, current parent: NULL, new parent Workspace",
            "nil false",
            "true",
            "x 0.5 nil",
        ]
    );
}

#[test]
fn clear_all_children_keeps_a_held_child_as_destroy_does() {
    let printed = lines(
        "local f = Instance.new('Folder', workspace) local k = Instance.new('Part', f) \
         f:ClearAllChildren() k.Name = 'K' print(k.Name, k.Parent, #f:GetChildren()) \
         print(pcall(function() k.Parent = workspace end))",
    );
    assert_eq!(
        printed,
        [
            "K nil 0",
            "false The Parent property of K is locked, current parent: NULL, new parent Workspace",
        ]
    );
}

#[test]
fn a_destroyed_instance_is_let_go_with_its_last_handle() {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let mut runtime = Runtime::new(dom, ReflectionDatabase::embedded()).unwrap();
    runtime
        .run("_G.p = Instance.new('Part', workspace)")
        .unwrap();
    let part = runtime.dom().get(workspace).unwrap().children()[0];
    runtime.run("_G.p:Destroy()").unwrap();
    assert!(runtime.dom().get(part).is_none());
    assert!(runtime.dom().destroyed(part).is_some());
    runtime.run("_G.p = nil").unwrap();
    runtime.lua.gc_collect().unwrap();
    runtime.lua.gc_collect().unwrap();
    assert!(runtime.dom().destroyed(part).is_none());
}

#[test]
fn edit_mode_has_no_players_and_is_not_running() {
    let printed = lines(
        "local players = game:GetService('Players') \
         print(#players:GetPlayers(), players.LocalPlayer) \
         local rs = game:GetService('RunService') \
         print(rs:IsStudio(), rs:IsEdit(), rs:IsClient(), rs:IsServer(), rs:IsRunning(), rs:IsRunMode())",
    );
    assert_eq!(printed, ["0 nil", "true true true true false false"]);
}

#[test]
fn fire_waits_for_the_next_resumption_point_under_deferred_signals() {
    let source = "local e = Instance.new('BindableEvent') local v \
                  e.Event:Connect(function(a) v = a end) \
                  e:Fire(5) print(v) task.wait() print(v)";
    // Studio, on a place saved with `SignalBehavior` Deferred.
    assert_eq!(lines_with(source, Some(2)), ["nil", "5"]);
    // `Default` is still `Immediate` (Roblox's SignalBehavior reference).
    assert_eq!(lines_with(source, Some(0)), ["5", "5"]);
    assert_eq!(lines(source), ["5", "5"]);
}

#[test]
fn shared_g_and_globals_outlive_a_run() {
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let mut runtime = Runtime::new(dom, ReflectionDatabase::embedded()).unwrap();
    runtime.run("shared.count = 1 _G.n = 2 x = 3").unwrap();
    let output = runtime.run(
        "shared.count += 1 \
         print(typeof(shared), shared.count, _G.n, x, _G.print, rawequal(_G, getfenv()))",
    );
    assert_eq!(output.unwrap().lines(), ["table 2 2 3 nil false"]);
}

#[test]
fn editables_work_in_the_command_bar_and_a_fixed_mesh_still_grows() {
    // What Studio 0.748's command bar printed for the same calls.
    let printed = lines(
        "local A = game:GetService('AssetService') \
         local m = A:CreateEditableMesh() \
         local a = m:AddVertex(Vector3.zero) \
         m:AddTriangle(a, m:AddVertex(Vector3.xAxis), m:AddVertex(Vector3.zAxis)) \
         local f = A:CreateEditableMeshAsync(Content.fromObject(m)) \
         print(f.FixedSize, m:IdDebugString(f:AddVertex(Vector3.one))) \
         f:RemoveFace(f:GetFaces()[1]) print(#f:GetFaces()) \
         local n = 0 \
         for i = 1, 30 do if A:CreateEditableImage({ Size = Vector2.new(1024, 1024) }) then n += 1 end end \
         print(n)",
    );
    assert_eq!(printed, ["true v4", "0", "30"]);
}

#[test]
fn offsets_take_any_number_and_cut_it() {
    // OpenArena sizes its ViewportFrames with fractional pixels.
    let printed = lines("print(UDim2.fromOffset(1.5, -2.7)) print(UDim.new(0, 9.9))");
    assert_eq!(printed, ["{0, 1}, {0, -2}", "0, 9"]);
}

/// The bar's `InsertService:LoadAsset` and `game:GetObjects` download the
/// asset (mocked here: asset 1 is a `Part` named `Crate`, 4 an image);
/// `LoadAsset` refuses in Studio's words.
#[test]
fn load_asset_and_get_objects_download_the_asset() {
    crate::plugin::world::mock_models();
    let printed = lines(
        "local model = game:GetService('InsertService'):LoadAsset(1) \
         print(model.ClassName, model.Name, model.Parent, model.Crate.ClassName) \
         local objects = game:GetObjects('rbxassetid://1') \
         print(#objects, objects[1].Name, objects[1].Parent) \
         for _, id in { 7, 0, 4 } do \
             print(pcall(function() return game:GetService('InsertService'):LoadAsset(id) end)) \
         end \
         print(pcall(game.GetObjects, game, 'rbxassetid://7'))",
    );
    assert_eq!(
        printed,
        [
            "Model Model nil Part",
            "1 Crate nil",
            "false Request asset was not found",
            "false Request asset was not found",
            "false Asset is not trusted for this place",
            "false DataModel:GetObjects() failed because HTTP 404 (Not Found)",
        ]
    );
}

/// An avatar builder whose models are a `Model` named `Built` with a
/// `Humanoid`, and whose user 5 wears hat 55.
fn mock_avatars() {
    crate::set_avatar_builder(crate::AvatarBuilder {
        describe: Box::new(|id| {
            if id != 5 {
                return Err(format!("User {id} has no avatar"));
            }
            let mut dom = WeakDom::new();
            let d = dom.new_instance("HumanoidDescription", "HumanoidDescription", None);
            let hat = rbx_dom::Variant::String("55".into());
            let _ = dom.set_property(d, "HatAccessory", hat);
            Ok(dom)
        }),
        build: Box::new(|description, _, r6| {
            let root = description.root_refs()[0];
            assert_eq!(
                description.get(root).unwrap().class(),
                "HumanoidDescription"
            );
            let mut dom = WeakDom::new();
            let model = dom.new_instance("Model", if r6 { "Built R6" } else { "Built" }, None);
            dom.new_instance("Humanoid", "Humanoid", Some(model));
            Ok(dom)
        }),
    });
}

/// The bar's `Players:CreateHumanoidModelFromDescription` returns a model
/// from the editor's avatar builder, parented to nil, wearing a copy of the
/// description.
#[test]
fn create_humanoid_model_from_description_builds_in_edit() {
    mock_avatars();
    let printed = lines(
        "local Players = game:GetService('Players') \
         local d = Instance.new('HumanoidDescription') d.HatAccessory = '5' \
         local m = Players:CreateHumanoidModelFromDescription(d, Enum.HumanoidRigType.R15) \
         local applied = m.Humanoid:FindFirstChildOfClass('HumanoidDescription') \
         print(m.Name, m.Parent, applied.HatAccessory, applied ~= d) \
         print(Players:CreateHumanoidModelFromDescription(d, Enum.HumanoidRigType.R6).Name) \
         print(pcall(Players.CreateHumanoidModelFromDescription, Players, nil))",
    );
    assert_eq!(
        printed,
        [
            "Built nil 5 true",
            "Built R6",
            "false Argument 1 missing or nil"
        ]
    );
}

#[test]
fn a_user_s_avatar_is_looked_up_and_built_in_edit() {
    mock_avatars();
    let printed = lines(
        "local Players = game:GetService('Players') \
         local d = Players:GetHumanoidDescriptionFromUserId(5) \
         print(d.ClassName, d.Parent, d.HatAccessory) \
         for _, name in { 'CreateHumanoidModelFromUserId', 'CreateHumanoidModelFromUserIdAsync' } do \
             local m = Players[name](Players, 5) \
             print(m.Name, m.Parent, m.Humanoid:FindFirstChildOfClass('HumanoidDescription').HatAccessory) \
         end \
         print(pcall(Players.CreateHumanoidModelFromUserId, Players, 6)) \
         print(pcall(Players.GetHumanoidDescriptionFromUserIdAsync, Players, nil))",
    );
    assert_eq!(
        printed,
        [
            "HumanoidDescription nil 55",
            "Built nil 55",
            "Built nil 55",
            "false User 6 has no avatar",
            "false Unable to cast nil to int64",
        ]
    );
}

/// The instance cache lets a handle go before the collector finalizes it, so
/// a second handle can be made in between: the first one's end must not
/// count as the last.
#[test]
fn a_handle_made_while_an_old_one_is_collected_still_holds() {
    let printed = lines(
        "local bad = 0 \
         for round = 1, 300 do \
             local names = {} \
             for i = 1, 40 do Instance.new('Folder', workspace).Name = 'F' .. i end \
             for i = 1, 40 do local junk = table.create(200, i) names[i] = workspace['F' .. i].Name end \
             local held = {} \
             for i = 1, 40 do local junk = table.create(200, i) held[i] = workspace['F' .. i] end \
             for i = 1, 40 do local junk = table.create(200, i) held[i]:Destroy() end \
             for i = 1, 40 do if not pcall(function() held[i].Name = 'x' end) then bad += 1 end end \
         end print(bad)",
    );
    assert_eq!(printed, ["0"]);
}

#[test]
fn a_destroyed_parent_takes_new_children() {
    let printed = lines(
        "local p = Instance.new('Part', workspace) p.Name = 'P' p:Destroy() \
         local a = Instance.new('Folder') a.Name = 'A' a.Parent = p \
         local b = Instance.new('Folder', p) b.Name = 'B' Instance.new('Model', a) \
         print(a.Parent == p, b.Parent == p, #p:GetChildren(), #p:GetDescendants(), p.A == a) \
         print(a:GetFullName(), a:IsDescendantOf(p), a:IsDescendantOf(game)) \
         a.Parent = workspace print(#p:GetChildren(), workspace.A.Model.ClassName) \
         p:Destroy() print(b.Parent, #p:GetChildren()) \
         print(pcall(function() b.Parent = p end))",
    );
    assert_eq!(
        printed,
        [
            "true true 2 3 true",
            "P.A true false",
            "1 Model",
            "nil 0",
            "false The Parent property of B is locked, current parent: NULL, new parent P",
        ]
    );
}

#[test]
fn what_is_under_a_destroyed_parent_goes_with_it() {
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let mut runtime = Runtime::new(dom, ReflectionDatabase::embedded()).unwrap();
    let count = |runtime: &Runtime| {
        let dom = runtime.dom();
        (0..dom.next_ref())
            .filter(|&r| dom.get(rbx_dom::Ref::new(r)).is_some())
            .count()
    };
    let before = count(&runtime);
    runtime
        .run(
            "_G.p = Instance.new('Part', workspace) _G.p:Destroy() \
             for i = 1, 10 do Instance.new('Folder', Instance.new('Folder', _G.p)) end \
             _G.kept = Instance.new('Model', Instance.new('Folder', _G.p))",
        )
        .unwrap();
    assert_eq!(count(&runtime), before + 22);
    runtime.run("_G.p = nil").unwrap();
    runtime.lua.gc_collect().unwrap();
    runtime.lua.gc_collect().unwrap();
    assert_eq!(count(&runtime), before + 1);
    let printed = runtime
        .run("print(_G.kept.Parent) _G.kept.Parent = workspace print(_G.kept.Parent)")
        .unwrap();
    assert_eq!(printed.lines(), ["nil", "Workspace"]);
}
