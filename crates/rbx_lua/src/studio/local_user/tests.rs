//! Each expectation is what Studio 0.749's Command Bar printed for the
//! same line (2026-12-09).

use rbx_dom::{Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::Runtime;

fn runtime() -> Runtime {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let camera = dom.new_instance("Camera", "Camera", Some(workspace));
    let _ = dom.set_property(workspace, "CurrentCamera", Variant::Ref(camera));
    Runtime::new(dom, ReflectionDatabase::embedded()).unwrap()
}

fn lines(source: &str) -> Vec<String> {
    match runtime().run(source) {
        Ok(output) => output.lines().to_vec(),
        Err(error) => panic!("{error} after {:?}", error.output.lines()),
    }
}

/// What `pcall(f)` gives, as one line.
fn call(body: &str) -> String {
    let source = format!(
        "local r = table.pack(pcall(function() {body} end)) \
         for i = 1, r.n do r[i] = tostring(r[i]) end print(table.concat(r, ' | '))"
    );
    lines(&source).remove(0)
}

#[test]
fn arguments_are_checked_from_the_last_one() {
    let ns = "game:GetService('NotificationService')";
    assert_eq!(
        call(&format!("{ns}:ScheduleNotification(1)")),
        "false | Argument 4 missing or nil"
    );
    assert_eq!(
        call(&format!("{ns}:CancelNotification(nil, 1)")),
        "false | Argument 1 missing or nil"
    );
    assert_eq!(
        call(&format!("{ns}:CancelNotification('x', 1)")),
        "false | Unable to cast string to int64"
    );
    assert_eq!(
        call(&format!("{ns}:ScheduleNotification(1, 1, 'x', 1)")),
        "true"
    );
    assert_eq!(
        call(&format!("return {ns}:GetScheduledNotifications(1)")),
        "false | Notification Service Not Available"
    );
    // An explicit nil passes for an instance, and a default fills a gap.
    assert_eq!(
        call("game:GetService('Players'):WhisperChat('x', nil)"),
        "true"
    );
    assert_eq!(
        call("game:GetService('Players'):WhisperChat()"),
        "false | Argument 2 missing or nil"
    );
    let gui = "game:GetService('GuiService')";
    assert_eq!(
        call(&format!(
            "{gui}:SetUiMessage(Enum.UiMessageType.UiMessageError)"
        )),
        "true"
    );
    assert_eq!(
        call(&format!("{gui}:SetUiMessage('UiMessageInfo', 'x')")),
        "true"
    );
    assert_eq!(
        call(&format!("{gui}:SetUiMessage('Nope', 'x')")),
        "false | Unable to cast string to UiMessageType"
    );
}

#[test]
fn what_needs_roblox_fails_as_in_studio() {
    let http = "game:GetService('HttpService')";
    assert_eq!(
        call(&format!(
            "return {http}:RequestAccessTokenScopesAsync({{}})"
        )),
        "false | Failed to obtain access token with requested scopes"
    );
    assert_eq!(
        call(&format!(
            "return {http}:RequestAccessTokenScopesAsync({{'a:read'}})"
        )),
        "false | Scope 'a:read' has not been granted"
    );
    assert_eq!(
        call("game:GetService('Players'):ReportAbuse(nil, 'x', 'y')"),
        "false | You can only report-abuse from a client machine"
    );
    assert_eq!(
        call("game:GetService('MarketplaceService'):PromptThirdPartyPurchase(Instance.new('Part'), 'x')"),
        "false | MarketplaceService:PromptThirdPartyPurchase(): player should be of type Player."
    );
    // Studio's edit DataModel has no IXPService.
    assert_eq!(call("return game:GetService('IXPService')"), "true | nil");
}

#[test]
fn script_hash_is_the_md5_of_its_source() {
    assert_eq!(
        call("local s = Instance.new('Script') s.Source = 'print(1)' return s:GetHash()"),
        "true | 186bdbe41e79ea696410ba0a9e8d2762"
    );
    assert_eq!(
        call("local s = Instance.new('LocalScript') s.Source = 'é' return s:GetHash()"),
        "true | 66ddcd97cfdeabb2f6fb8a999b4bc76f"
    );
    assert_eq!(
        call("return Instance.new('ModuleScript').GetHash"),
        "false | GetHash is not a valid member of ModuleScript \"ModuleScript\""
    );
}

#[test]
fn fast_flags_are_the_linked_luau_ones() {
    assert_eq!(
        call("return game:GetFastFlag('LuauNoInline')"),
        "true | true"
    );
    assert_eq!(
        call("return game:GetFastInt('LuauRecursionLimit')"),
        "true | 1000"
    );
    assert_eq!(
        call("return game:GetFastInt('LuauNoInline')"),
        "false | Flag 'LuauNoInline' referenced from Lua as 'int', but it was defined as 'flag'"
    );
    assert_eq!(
        call("return game:GetFastFlag('LuauRecursionLimit')"),
        "false | Flag 'LuauRecursionLimit' referenced from Lua as 'flag', but it was defined as 'int'"
    );
    assert_eq!(
        call("return game:GetFastFlag('DebugLuauNoInline')"),
        "false | Flag DebugLuauNoInline referenced from Lua isn't defined in C++ code"
    );
    assert_eq!(
        call("return game:GetEngineFeature('Anything')"),
        "true | false"
    );
    assert_eq!(
        call("return game:Load()"),
        "false | Argument 1 missing or nil"
    );
}

#[test]
fn the_local_player_comes_and_goes() {
    let out = lines(
        "local players = game:GetService('Players') \
         local p = players:CreateLocalPlayer() \
         print(p.Name, p.DisplayName, p.UserId, p.Parent, players.LocalPlayer == p) \
         print(pcall(players.CreateLocalPlayer, players)) \
         local rig = Instance.new('Model') rig.Parent = workspace p.Character = rig \
         p:RemoveCharacter() print(p.Character, rig.Parent) \
         print(#players:GetPlayers(), pcall(game:GetService('MarketplaceService').PromptThirdPartyPurchase, \
             game:GetService('MarketplaceService'), p, 'x')) \
         players:ResetLocalPlayer() print(p.Parent, players.LocalPlayer, #players:GetPlayers())",
    );
    assert_eq!(
        out,
        [
            "Player Player 0 Players true",
            "false Local player already exists",
            "nil Workspace",
            "1 true",
            "nil nil 0",
        ]
    );
}

#[test]
fn virtual_user_records_like_studio() {
    let out = lines(
        "local vu = game:GetService('VirtualUser') \
         print(pcall(vu.StopRecording, vu)) \
         print(pcall(vu.SetKeyDown, vu, 'ab')) \
         vu:StartRecording() \
         print(pcall(vu.StartRecording, vu)) \
         vu:Button1Down(Vector2.new(300, 200), CFrame.new(1.5, 2.25, -3) * CFrame.Angles(0.3, 0.2, 0.1)) \
         vu:Button2Down(Vector2.new(5, 5), CFrame.new(7, 8, 9)) \
         vu:MoveMouse(Vector2.new(5, 5)) \
         vu:ClickButton1(Vector2.new(5, 5)) \
         vu:SetKeyUp('z') vu:SetKeyDown('A') vu:SetKeyDown('A') vu:TypeKey('1') \
         print((string.gsub(vu:StopRecording(), 'wait%([%d.e-]+%)', 'wait(t)'))) \
         print(workspace.CurrentCamera.CFrame.Position)",
    );
    let recorded = "-- Begin Recording\n\
        local virtualUser = game:GetService('VirtualUser')\n\
        virtualUser:CaptureController()\n\
        wait(t)\n\
        virtualUser:Button1Down(Vector2.new(1, 1), CFrame.new(1.5, 2.25, -3, 0.153439, 0.0911575, 0.0640713, 0.981856))\n\
        wait(t)\n\
        virtualUser:Button1Down(Vector2.new(1, 1), CFrame.new(7, 8, 9, 0, 0, 0, 1))\n\
        wait(t)\n\
        virtualUser:Button1Up(Vector2.new(1, 1), CFrame.new(7, 8, 9, 0, 0, 0, 1))\n\
        wait(t)\n\
        virtualUser:SetKeyDown('0x41')\n\
        wait(t)\n\
        virtualUser:SetKeyDown('0x31')\n\
        wait(t)\n\
        virtualUser:SetKeUp('0x31')\n\
        -- End Recording\n";
    assert_eq!(
        out,
        [
            "false Not recording",
            "false Unsupported key ab",
            "false Already recording",
            recorded,
            "7, 8, 9",
        ]
    );
}

#[test]
fn local_ik_solve_moves_a_free_assembly() {
    let out = lines(
        "local ps = game:GetService('PhysicsService') \
         local a = Instance.new('Part') a.CFrame = CFrame.new(0, 30, 0) \
         local b = Instance.new('Part') b.CFrame = CFrame.new(0, 34, 0) \
         local w = Instance.new('WeldConstraint') w.Part0, w.Part1 = a, b w.Parent = a \
         a.Parent, b.Parent = workspace, workspace \
         ps:LocalIkSolve(b, CFrame.new(6, 30, 0), 1, 1) print(a.Position, b.Position) \
         local anchored = Instance.new('Part') anchored.Anchored = true anchored.Parent = workspace \
         ps:LocalIkSolve(anchored, CFrame.new(5, 0, 0), 1, 1) print(anchored.Position) \
         local outside = Instance.new('Part') outside.Position = Vector3.new(1, 2, 3) \
         ps:LocalIkSolve(outside, CFrame.new(5, 0, 0), 0, 0) print(outside.Position) \
         print(pcall(ps.LocalIkSolve, ps, a)) \
         local function turned(target, translate, rotate) \
             local p = Instance.new('Part') p.CFrame = CFrame.new(0, 40, 0) p.Parent = workspace \
             ps:LocalIkSolve(p, target, translate, rotate) \
             local _, angle = p.CFrame:ToAxisAngle() \
             return string.format('%.2f %.3f', math.deg(angle), p.Position.X) \
         end \
         local quarter = CFrame.new(10, 40, 0) * CFrame.Angles(0, math.pi / 2, 0) \
         print(turned(quarter, 1, 1), turned(quarter, 0.1, 0.5), turned(CFrame.new(0, 40, 0) * CFrame.Angles(0, 0.5, 0), 1, 1))",
    );
    assert_eq!(
        out,
        [
            "6, 26, 0 6, 30, 0",
            "0, 0, 0",
            "1, 2, 3",
            "false Argument 4 missing or nil",
            "47.98 10.000 16.31 8.147 28.65 0.000",
        ]
    );
}

#[test]
fn small_members_answer_as_in_studio() {
    let out = lines(
        "local cp = game:GetService('ContentProvider') \
         print(cp.BaseUrl) cp:SetBaseUrl('https://example.com') print(cp.BaseUrl) \
         print(DebuggerManager().DebuggingEnabled, DebuggerManager():EnableDebugging()) \
         print(workspace:ExperimentalSolverIsEnabled(), workspace:SetPhysicsThrottleEnabled(false)) \
         print(game:GetService('Debris'):SetLegacyMaxItems(true)) \
         print(game.CloseLate, workspace.CurrentCamera.FirstPersonTransition, \
             game:GetService('Players').PlayerConnecting) \
         print(game:Shutdown())",
    );
    assert_eq!(
        out,
        [
            "https://www.roblox.com/",
            "https://example.com/",
            "true",
            "true",
            "",
            "Signal CloseLate Signal FirstPersonTransition Signal PlayerConnecting",
            "",
        ]
    );
}
