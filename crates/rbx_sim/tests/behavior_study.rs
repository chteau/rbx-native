//! Differences from Roblox found by running the same probes in Studio
//! 0.751 and in Local Run: each test holds what Studio printed.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session};

fn service(dom: &WeakDom, class: &str) -> rbx_dom::Ref {
    dom.root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
        .unwrap_or_else(|| panic!("{class}"))
}

/// A bare place with `server` as `ServerScriptService.Server` and `client`
/// as a LocalScript in StarterPlayerScripts (when not empty).
fn place(server: &str, client: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let sss = service(&dom, "ServerScriptService");
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(server.into()));
    if !client.is_empty() {
        let starter = service(&dom, "StarterPlayer");
        let scripts = dom
            .get(starter)
            .and_then(|s| {
                s.children().iter().copied().find(|c| {
                    dom.get(*c)
                        .is_some_and(|i| i.class() == "StarterPlayerScripts")
                })
            })
            .unwrap_or_else(|| {
                dom.new_instance(
                    "StarterPlayerScripts",
                    "StarterPlayerScripts",
                    Some(starter),
                )
            });
        let local = dom.new_instance("LocalScript", "Client", Some(scripts));
        let _ = dom.set_property(local, "Source", Variant::String(client.into()));
    }
    dom.take_changes();
    dom
}

fn deferred(mut dom: WeakDom) -> WeakDom {
    let workspace = service(&dom, "Workspace");
    let _ = dom.set_property(workspace, "SignalBehavior2", Variant::Enum(2));
    dom.take_changes();
    dom
}

fn play_in(dom: WeakDom, seconds: f64) -> (Vec<String>, Session) {
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(seconds);
    let lines = lines(&mut session);
    (lines, session)
}

fn lines(session: &mut Session) -> Vec<String> {
    session
        .take_output()
        .into_iter()
        .flat_map(|(_, o)| o.lines().to_vec())
        .collect()
}

fn play(server: &str, seconds: f64) -> Vec<String> {
    play_in(place(server, ""), seconds).0
}

#[track_caller]
fn has(out: &[String], line: &str) {
    assert!(out.iter().any(|l| l == line), "{line}: {out:#?}");
}

const SHIELD: &str = r#"
game:GetService("Players").PlayerAdded:Connect(function(player)
	player.CharacterAdded:Connect(function(char)
		local hum = char:WaitForChild("Humanoid")
		task.wait(0.5)
		print("field", char:FindFirstChildOfClass("ForceField") ~= nil)
		hum:TakeDamage(10)
		print("shielded", hum.Health)
		task.wait(10)
		print("field later", char:FindFirstChildOfClass("ForceField") ~= nil)
		hum:TakeDamage(10)
		print("open", hum.Health)
	end)
end)
"#;

/// Finding 7: a character spawned on a SpawnLocation (`Duration` 10) has
/// a ForceField for that long, and `TakeDamage` does nothing meanwhile.
#[test]
fn a_spawn_shields_the_character_for_its_duration() {
    let out = play(SHIELD, 12.0);
    for line in ["field true", "shielded 100", "field later false", "open 90"] {
        has(&out, line);
    }
}

/// Finding 7: `Duration = 0` gives no ForceField.
#[test]
fn a_spawn_with_no_duration_gives_no_force_field() {
    let mut dom = place(SHIELD, "");
    let workspace = service(&dom, "Workspace");
    let spawn = dom
        .get(workspace)
        .and_then(|w| {
            w.children()
                .iter()
                .copied()
                .find(|c| dom.get(*c).is_some_and(|i| i.class() == "SpawnLocation"))
        })
        .expect("a spawn");
    let _ = dom.set_property(spawn, "Duration", Variant::Int32(0));
    dom.take_changes();
    let (out, _) = play_in(dom, 2.0);
    has(&out, "field false");
    has(&out, "shielded 90");
}

/// Finding 9: what the API dump keeps for plugins, Open Cloud and the
/// local user raises Roblox's capability error from a game script.
#[test]
fn capability_gated_properties_refuse_game_scripts() {
    let out = play(
        r#"
local function W(obj, prop, val) print(prop, select(2, pcall(function() obj[prop] = val end))) end
local function R(obj, prop) print(prop, select(2, pcall(function() return obj[prop] end))) end
W(workspace, "FallenPartsDestroyHeight", -400)
W(workspace, "StreamingEnabled", false)
W(Instance.new("Script"), "Source", "print(1)")
W(Instance.new("ModuleScript"), "Source", "return 1")
R(script, "Source")
W(Instance.new("MeshPart"), "CollisionFidelity", Enum.CollisionFidelity.Box)
W(Instance.new("MeshPart"), "RenderFidelity", Enum.RenderFidelity.Performance)
W(Instance.new("Model"), "LevelOfDetail", Enum.ModelLevelOfDetail.Disabled)
R(Instance.new("Model"), "LevelOfDetail")
R(workspace, "StreamingTargetRadius")
W(Instance.new("Script"), "RunContext", Enum.RunContext.Client)
W(Instance.new("UnionOperation"), "SmoothingAngle", 30)
W(game:GetService("Players"), "UseStrafingAnimations", true)
W(workspace, "FilteringEnabled", false)
W(workspace, "InterpolationThrottling", Enum.InterpolationThrottlingMode.Default)
W(game:GetService("HttpService"), "HttpEnabled", true)
-- Ordinary members stay open.
print("open", pcall(function() workspace.Gravity = 100 return workspace.FallenPartsDestroyHeight end))
"#,
        0.5,
    );
    let refused = |verb: &str, name: &str, capability: &str| {
        format!(
            "{name} The current thread cannot {verb} '{name}' (lacking capability {capability})"
        )
    };
    for name in [
        "FallenPartsDestroyHeight",
        "StreamingEnabled",
        "CollisionFidelity",
        "RenderFidelity",
        "RunContext",
        "SmoothingAngle",
        "UseStrafingAnimations",
    ] {
        has(&out, &refused("write", name, "PluginOrOpenCloud"));
    }
    for name in ["Source", "LevelOfDetail"] {
        has(&out, &refused("write", name, "PluginOrOpenCloud"));
        has(&out, &refused("read", name, "PluginOrOpenCloud"));
    }
    assert_eq!(
        out.iter()
            .filter(|l| **l == refused("write", "Source", "PluginOrOpenCloud"))
            .count(),
        2,
        "{out:#?}"
    );
    has(
        &out,
        &refused("read", "StreamingTargetRadius", "PluginOrOpenCloud"),
    );
    has(&out, &refused("write", "FilteringEnabled", "Plugin"));
    has(&out, &refused("write", "InterpolationThrottling", "Plugin"));
    has(&out, &refused("write", "HttpEnabled", "LocalUser"));
    has(&out, "open true -500");
}

/// Finding 9: a Command Bar line runs as the local user's plugin-level
/// code in Studio, and keeps those members.
#[test]
fn the_command_bar_keeps_plugin_level_properties() {
    let (_, mut session) = play_in(place("", ""), 0.2);
    session.server.run_command(
        r#"workspace.FallenPartsDestroyHeight = -400
print("bar", workspace.FallenPartsDestroyHeight, pcall(function() game:GetService("HttpService").HttpEnabled = true end))"#,
    );
    session.run_for(0.2);
    has(&lines(&mut session), "bar -400 true");
}

/// Finding 10: `Clone` leaves out what isn't `Archivable`, references to
/// it keep pointing at the original, a non-archivable root clones to nil,
/// and a player's character is not archivable.
#[test]
fn clone_respects_archivable() {
    let out = play(
        r#"
local m = Instance.new("Model")
local a = Instance.new("Part") a.Name = "A" a.Parent = m
local b = Instance.new("Part") b.Name = "B" b.Archivable = false b.Parent = m
local o = Instance.new("ObjectValue") o.Value = b o.Parent = m
local w = Instance.new("WeldConstraint") w.Part0 = a w.Part1 = b w.Parent = m
local c = m:Clone()
print("clone", #m:GetChildren(), #c:GetChildren(), c:FindFirstChild("B"),
	c:FindFirstChildOfClass("ObjectValue").Value == b, c.WeldConstraint.Part1 == b, c.WeldConstraint.Part0 == c.A)
m.Archivable = false
print("root", m:Clone())
game:GetService("Players").PlayerAdded:Connect(function(player)
	local char = player.Character or player.CharacterAdded:Wait()
	print("character", char.Archivable, char:Clone())
	char.Archivable = true
	print("archivable character", char:Clone() ~= nil)
end)
"#,
        1.0,
    );
    for line in [
        "clone 4 3 nil true true true",
        "root nil",
        "character false nil",
        "archivable character true",
    ] {
        has(&out, line);
    }
}

/// Finding 11: a table fired through a BindableEvent arrives as a copy,
/// nested tables too, without its metatable; functions, instances and
/// datatypes go through as they are.
#[test]
fn a_bindable_event_copies_tables() {
    let out = play(
        r#"
local b = Instance.new("BindableEvent")
local t = setmetatable({ n = { 1 }, f = function() end, i = workspace, v = Vector3.new(1, 2, 3) }, { __index = {} })
b.Event:Connect(function(x)
	print("bindable", x == t, getmetatable(x), x.n == t.n, x.n[1], x.f == t.f, x.i == workspace, x.v == t.v)
	x.n[1] = 2
end)
b:Fire(t)
task.wait()
print("sender", t.n[1])
"#,
        0.5,
    );
    has(&out, "bindable false nil false 1 true true true");
    has(&out, "sender 1");
}

/// Finding 12: `ScriptContext.Error` gets the message, a trace of
/// `<full name>, line N` lines and the script; `LogService.MessageOut`
/// gets the message alone, then the stack as three `MessageInfo` lines.
#[test]
fn script_errors_reach_script_context_and_message_out_as_in_roblox() {
    let out = play(
        r#"
game:GetService("ScriptContext").Error:Connect(function(message, trace, from)
	print("error|" .. message .. "|" .. (trace:gsub("\n", "\\n")) .. "|" .. tostring(from and from:GetFullName()))
end)
game:GetService("LogService").MessageOut:Connect(function(message, kind)
	if message:find("E_spawn") or message:find("^Stack") or message:find("^Script '") then
		print("log|" .. (message:gsub("\n", "\\n")) .. "|" .. kind.Name)
	end
end)
task.spawn(function() error("E_spawn") end)
"#,
        0.5,
    );
    for line in [
        "error|ServerScriptService.Server:10: E_spawn|ServerScriptService.Server, line 10\\n|ServerScriptService.Server",
        "log|ServerScriptService.Server:10: E_spawn|MessageError",
        "log|Stack Begin|MessageInfo",
        "log|Script 'ServerScriptService.Server', Line 10|MessageInfo",
        "log|Stack End|MessageInfo",
    ] {
        has(&out, line);
    }
}

/// Finding 13: under Deferred signals a `Destroying` handler runs after
/// `Destroy` returns, finds the Parent locked, and the destroyed
/// instance's own `Changed` never fires.
#[test]
fn destroying_is_deferred_and_the_parent_locked() {
    let dom = deferred(place(
        r#"
local p = Instance.new("Part")
p.Parent = workspace
task.wait()
local changed = {}
local conn = p.Changed:Connect(function(name) table.insert(changed, name) end)
p.Destroying:Connect(function()
	print("handler", pcall(function() p.Parent = workspace end))
	print("parent", p.Parent)
end)
p:Destroy()
print("after", conn.Connected)
task.wait(0.2)
print("changed", table.concat(changed, ","))
"#,
        "",
    ));
    let (out, _) = play_in(dom, 1.0);
    let at = |line: &str| {
        out.iter()
            .position(|l| l == line)
            .unwrap_or_else(|| panic!("{line}: {out:#?}"))
    };
    let handler = at(
        "handler false The Parent property of Part is locked, current parent: NULL, new parent Workspace",
    );
    assert!(at("after false") < handler, "{out:#?}");
    has(&out, "parent nil");
    has(&out, "changed ");
}

/// Finding 14: the server reads a standing player's floor, as the client
/// does.
#[test]
fn the_server_reads_a_players_floor_material() {
    let read = r#"
local player = game:GetService("Players").LocalPlayer or game:GetService("Players").PlayerAdded:Wait()
local char = player.Character or player.CharacterAdded:Wait()
local hum = char:WaitForChild("Humanoid")
task.wait(3)
print(game:GetService("RunService"):IsServer() and "server" or "client", hum.FloorMaterial, hum:GetState())
"#;
    let (out, _) = play_in(place(read, read), 4.0);
    has(
        &out,
        "server Enum.Material.Plastic Enum.HumanoidStateType.Running",
    );
    has(
        &out,
        "client Enum.Material.Plastic Enum.HumanoidStateType.Running",
    );
}

/// Findings 15 to 18 and 20: `Part.Size` is kept within [0.001, 2048],
/// a Humanoid's health within [0, MaxHealth] and its speed and jump at 0
/// or more, an empty Model has bounds, a script-built Model's
/// `WorldPivot` is its parts' centre, and assignments coerce.
#[test]
fn property_writes_clamp_and_coerce() {
    let out = play(
        r#"
local p = Instance.new("Part")
p.Size = Vector3.new(0, -1, 5000)
print("size", string.format("%.3f %.3f %.0f", p.Size.X, p.Size.Y, p.Size.Z))
local h = Instance.new("Humanoid")
h.Health = -5 print("health", h.Health)
h.Health = 500 print("health", h.Health)
h.WalkSpeed = -5 h.JumpPower = -5 h.JumpHeight = -5 h.HipHeight = -5
print("humanoid", h.WalkSpeed, h.JumpPower, h.JumpHeight, h.HipHeight)
local cf, size = Instance.new("Model"):GetBoundingBox()
print("empty", cf == CFrame.identity, size, Instance.new("Model"):GetExtentsSize())
local gone = Instance.new("Model") gone:Destroy()
print("destroyed", pcall(function() return select(2, gone:GetBoundingBox()) end))
local m = Instance.new("Model")
local q = Instance.new("Part") q.Position = Vector3.new(10, 0, 0) q.Parent = m
print("pivot", m.WorldPivot.Position, m:GetPivot().Position)
p.Transparency = "0.5" print("string", p.Transparency)
local v = Instance.new("IntValue")
v.Value = 2.7 print("int", v.Value)
v.Value = -2.5 print("int", v.Value)
print("bool", pcall(function() p.Anchored = "yes" end))
print("word", pcall(function() p.Transparency = "half" end))
"#,
        0.5,
    );
    for line in [
        "size 0.001 0.001 2048",
        "health 0",
        "health 100",
        "humanoid 0 0 0 -5",
        "empty true 0, 0, 0 0, 0, 0",
        "destroyed true 0, 0, 0",
        "pivot 10, 0, 0 10, 0, 0",
        "string 0.5",
        "int 3",
        "int -3",
        "bool true",
        "word false Unable to assign property Transparency. number expected, got string",
    ] {
        has(&out, line);
    }
}

/// Finding 19: `SetAttribute` refuses names Roblox does, in its words.
#[test]
fn attribute_names_are_validated() {
    let out = play(
        r#"
local function E(...) print(select(2, pcall(workspace.SetAttribute, workspace, ...))) end
E("bad name!", 1)
E("RBXThing", 1)
E(string.rep("a", 101), 1)
E("T", {})
print("fine", pcall(workspace.SetAttribute, workspace, string.rep("a", 100) , 1), workspace:GetAttribute("Good_1"))
"#,
        0.5,
    );
    for line in [
        "Attribute name contains illegal character ' ' (\"bad name!\")".to_owned(),
        "Attempt to assign attribute RBXThing. CoreScript permission required".to_owned(),
        format!(
            "Attribute name exceeds 100 character limit (\"{}\")",
            "a".repeat(101)
        ),
        "Array is not a supported attribute type".to_owned(),
        "fine true nil".to_owned(),
    ] {
        has(&out, &line);
    }
}

/// Finding 21: a ReplicatedFirst script's first line finds
/// `LocalPlayer.PlayerGui`.
#[test]
fn player_gui_is_there_when_replicated_first_runs() {
    let mut dom = place("", "");
    let first = service(&dom, "ReplicatedFirst");
    let script = dom.new_instance("LocalScript", "First", Some(first));
    let source = r#"print("first", game:GetService("Players").LocalPlayer:FindFirstChild("PlayerGui") ~= nil)
task.wait(1)
local gui = game:GetService("Players").LocalPlayer:FindFirstChildOfClass("PlayerGui")
print("later", gui ~= nil, #game:GetService("Players").LocalPlayer:GetChildren() > 1)"#;
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    let (out, _) = play_in(dom, 2.0);
    has(&out, "first true");
    has(&out, "later true true");
}

/// Finding 22: under Deferred signals a `CharacterRemoving` handler finds
/// the old character already out and `Player.Character` moved on.
#[test]
fn character_removing_runs_after_the_swap_under_deferred() {
    let dom = deferred(place(
        r#"
local Players = game:GetService("Players")
Players.RespawnTime = 0.5
Players.PlayerAdded:Connect(function(player)
	player.CharacterRemoving:Connect(function(old)
		print("removing", old.Parent, player.Character == old)
	end)
	local char = player.Character or player.CharacterAdded:Wait()
	task.wait(0.5)
	player:LoadCharacter()
	print("loaded")
	task.wait(0.5)
	player.Character:WaitForChild("Humanoid").Health = 0
end)
"#,
        "",
    ));
    let (out, _) = play_in(dom, 4.0);
    has(&out, "loaded");
    assert_eq!(
        out.iter().filter(|l| *l == "removing nil false").count(),
        2,
        "{out:#?}"
    );
}

/// Finding 24: `loadstring` is off for a place's scripts unless the place
/// file turns `ServerScriptService.LoadStringEnabled` on, and always on a
/// client.
#[test]
fn loadstring_follows_load_string_enabled() {
    let source = r#"
local kind = game:GetService("RunService"):IsServer() and "server" or "client"
print(kind, pcall(function() return loadstring("return 1")() end))
"#;
    let (out, _) = play_in(place(source, source), 1.0);
    has(&out, "server false loadstring() is not available");
    has(&out, "client false loadstring() is not available");
    let mut dom = place(source, source);
    let sss = service(&dom, "ServerScriptService");
    let _ = dom.set_property(sss, "LoadStringEnabled", Variant::Bool(true));
    dom.take_changes();
    let (out, _) = play_in(dom, 1.0);
    has(&out, "server true 1");
    has(&out, "client false loadstring() is not available");
}

/// Findings 25 to 29, 31, 35 and 36: Roblox's refusals and wording.
#[test]
fn refusals_read_as_in_roblox() {
    let out = play(
        r#"
local function E(key, f) print(key, select(2, pcall(f))) end
E("readonly", function() game:GetService("Players").MaxPlayers = 5 end)
E("destroy", function() game:GetService("Lighting"):Destroy() end)
E("unparent", function() workspace.Parent = nil end)
print("services", game:FindFirstChild("Lighting") ~= nil, game:FindFirstChild("Workspace") == workspace)
E("self", function() local p = Instance.new("Part") p.Parent = p end)
E("cycle", function() local a = Instance.new("Folder") local b = Instance.new("Folder") b.Parent = a a.Parent = b end)
E("new", function() return Instance.new("Nope") end)
E("enum", function() Instance.new("Part").Material = "Nope" end)
E("orphan", function() return Instance.new("Part"):GetNetworkOwner() end)
E("http", function() return game:GetService("HttpService"):GetAsync("http://example.invalid") end)
local unit = Vector3.zero.Unit
print("unit", unit.X ~= unit.X, unit.Y ~= unit.Y, unit.Z ~= unit.Z, Vector3.new("a"))
print("brick", typeof(BrickColor.random()), typeof(BrickColor.Random()))
E("cancel", function() task.cancel(coroutine.running()) end)
game:GetService("ScriptContext").Error:Connect(function(message) print("uncaught", message) end)
task.spawn(function() error() end)
task.spawn(function() error({}) end)
"#,
        0.5,
    );
    for line in [
        "readonly Unable to assign property MaxPlayers. Property is read only",
        "destroy The Parent property of Lighting is locked",
        "unparent The Parent property of Workspace is locked, current parent: game, new parent NULL",
        "services true true",
        "self Attempt to set Part as its own parent",
        "cycle Attempt to set parent of Folder to Folder.Folder would result in circular reference",
        "new Unable to create an Instance of type \"Nope\"",
        "enum Unable to assign property Material. Invalid value \"Nope\" for enum Material",
        "orphan Can only call Network Ownership API on a part that is descendent of Workspace",
        "http HTTP requests are not enabled. Enable via Experience Settings",
        "unit true true true 0, 0, 0",
        "brick BrickColor BrickColor",
        "cancel ServerScriptService.Server:16: cannot cancel thread",
    ] {
        has(&out, line);
    }
    assert_eq!(
        out.iter()
            .filter(|l| *l == "uncaught Error occurred, no output from Luau.")
            .count(),
        2,
        "{out:#?}"
    );
}

/// Finding 32: a client frame runs `RenderStepped` before `PreRender`.
#[test]
fn render_stepped_runs_before_pre_render() {
    let (out, _) = play_in(
        place(
            "",
            r#"
local RunService = game:GetService("RunService")
local log = {}
RunService.PreRender:Once(function() table.insert(log, "PreRender") end)
RunService.RenderStepped:Once(function() table.insert(log, "RenderStepped") end)
RunService.Heartbeat:Wait()
RunService.Heartbeat:Wait()
print("frame", table.concat(log, ","))
"#,
        ),
        1.5,
    );
    has(&out, "frame RenderStepped,PreRender");
}

/// Finding 30: `tostring` of `Enum`, an enum and an item's `EnumType`.
#[test]
fn enums_print_as_in_roblox() {
    let out = play(
        r#"print("enums", Enum, Enum.Material, Enum.Material.Plastic.EnumType, Enum.Material.Plastic)"#,
        0.2,
    );
    has(&out, "enums Enums Material Material Enum.Material.Plastic");
}

/// Finding 23: `Invoke` with no `OnInvoke` yet waits for one.
/// Finding 33: Studio's own calls raise the capability error.
#[test]
fn invoke_waits_and_studio_calls_are_refused() {
    let out = play(
        r#"
local f = Instance.new("BindableFunction")
local thread = task.spawn(function() print("invoked", pcall(f.Invoke, f, 2)) end)
task.wait(0.2)
print("status", coroutine.status(thread))
f.OnInvoke = function(n) return "late", n end
task.wait(0.2)
local function E(key, call) print(key, select(2, pcall(call))) end
E("settings", function() return settings() end)
E("IsEdit", function() return game:GetService("RunService"):IsEdit() end)
E("Run", function() return game:GetService("RunService"):Run() end)
E("Get", function() return game:GetService("Selection"):Get() end)
E("TryBeginRecording", function() return game:GetService("ChangeHistoryService"):TryBeginRecording("x") end)
print("studio", game:GetService("RunService"):IsStudio())
"#,
        1.0,
    );
    has(&out, "status suspended");
    has(&out, "invoked true late 2");
    for (name, capability) in [
        ("settings", "Plugin"),
        ("IsEdit", "PluginOrOpenCloud"),
        ("Run", "Plugin"),
        ("Get", "Plugin"),
        ("TryBeginRecording", "Plugin"),
    ] {
        has(
            &out,
            &format!(
                "{name} The current thread cannot call '{name}' (lacking capability {capability})"
            ),
        );
    }
    has(&out, "studio true");
}

/// Round 1, finding 37: Studio prints `Workspace Workspace nil`.
#[test]
fn debris_with_no_lifetime_waits_a_frame() {
    let out = play(
        r#"
        local p = Instance.new("Part")
        p.Anchored = true
        p.Parent = workspace
        game:GetService("Debris"):AddItem(p, 0)
        local a = p.Parent and p.Parent.Name or "nil"
        task.wait()
        local b = p.Parent and p.Parent.Name or "nil"
        task.wait(0.1)
        print(a, b, p.Parent and p.Parent.Name or "nil")
        "#,
        1.0,
    );
    assert!(
        out.iter().any(|l| l == "Workspace Workspace nil"),
        "{out:?}"
    );
}

/// Finding 34: `GetService("CoreGui")` and `GetService("StudioService")`
/// give a game script (server or local) nil, so indexing the result
/// errors; the Command Bar keeps both.
#[test]
fn core_and_studio_services_are_hidden_from_game_scripts() {
    const PROBE: &str = r#"
print("core", game:GetService("CoreGui"), game:GetService("StudioService"),
    pcall(function() return game:GetService("CoreGui"):GetChildren() end))
"#;
    let (out, mut session) = play_in(place(PROBE, PROBE), 0.5);
    let hidden = out
        .iter()
        .filter(|l| {
            l.starts_with("core nil nil false ")
                && l.ends_with("attempt to index nil with 'GetChildren'")
        })
        .count();
    assert_eq!(hidden, 2, "server and client: {out:#?}");
    session.server.run_command(
        r#"print("bar", game:GetService("CoreGui"), game:GetService("StudioService"))"#,
    );
    session.run_for(0.2);
    has(&lines(&mut session), "bar CoreGui StudioService");
}

/// Finding 38: a destroyed instance still takes attributes (Studio reads
/// back 1), and only its Parent is locked.
#[test]
fn a_destroyed_instance_keeps_its_attributes() {
    let out = play(
        r#"
local m = Instance.new("Model")
m.Parent = workspace
m:Destroy()
m:SetAttribute("A", 1)
print("attr", m:GetAttribute("A"), m:GetAttributes().A)
m:SetAttribute("A", nil)
print("cleared", m:GetAttribute("A"))
print("parent", pcall(function() m.Parent = workspace end))
"#,
        0.3,
    );
    has(&out, "attr 1 1");
    has(&out, "cleared nil");
    assert!(
        out.iter()
            .any(|l| l.starts_with("parent false")
                && l.contains("Parent property of Model is locked")),
        "{out:#?}"
    );
}
