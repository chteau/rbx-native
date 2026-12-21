//! Bugs found by playing real games in Local Run: GUI under a UIScale,
//! attributes a client sets, client output, characters without parts.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session};

/// A bare place with `source` as a LocalScript in StarterPlayerScripts
/// and `server` as a Script in ServerScriptService.
fn place(source: &str, server: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let find = |dom: &WeakDom, class: &str| {
        dom.root_refs()
            .iter()
            .copied()
            .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
    };
    let starter = find(&dom, "StarterPlayer").expect("StarterPlayer");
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
    let local = dom.new_instance("LocalScript", "Probe", Some(scripts));
    let _ = dom.set_property(local, "Source", Variant::String(source.into()));
    if !server.is_empty() {
        let sss = find(&dom, "ServerScriptService").expect("ServerScriptService");
        let script = dom.new_instance("Script", "Server", Some(sss));
        let _ = dom.set_property(script, "Source", Variant::String(server.into()));
    }
    dom.take_changes();
    dom
}

fn play(source: &str, server: &str, seconds: f64) -> (Vec<String>, Session) {
    play_in(place(source, server), seconds)
}

fn play_in(dom: WeakDom, seconds: f64) -> (Vec<String>, Session) {
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(seconds);
    let lines = session
        .take_output()
        .into_iter()
        .flat_map(|(_, o)| o.lines().to_vec())
        .collect();
    (lines, session)
}

/// A frame sized 1/0.6 of its screen under a 0.6 `UIScale` fills the
/// screen, and a 236x64 child comes out 141.6x38.4, as in Roblox; ours
/// ignored the scale, so the absolute numbers (and clicks aimed by them)
/// were off.
#[test]
fn absolute_size_and_position_follow_ui_scale() {
    let (out, _) = play(
        r#"
local gui = Instance.new("ScreenGui")
gui.IgnoreGuiInset = true
local root = Instance.new("Frame")
root.Name = "Root"
root.Size = UDim2.fromScale(1 / 0.6, 1 / 0.6)
local scale = Instance.new("UIScale")
scale.Scale = 0.6
scale.Parent = root
local child = Instance.new("TextButton")
child.Position = UDim2.fromOffset(100, 50)
child.Size = UDim2.fromOffset(236, 64)
child.Parent = root
root.Parent = gui
gui.Parent = game:GetService("Players").LocalPlayer:WaitForChild("PlayerGui")
task.wait(0.2)
local s = gui.AbsoluteSize
print(string.format("root %.1f %.1f", root.AbsoluteSize.X / s.X, root.AbsoluteSize.Y / s.Y))
local at = child.AbsolutePosition - root.AbsolutePosition
print(string.format("child %.1f %.1f at %.1f %.1f", child.AbsoluteSize.X, child.AbsoluteSize.Y, at.X, at.Y))
local centre = child.AbsolutePosition + child.AbsoluteSize / 2
local hits = game:GetService("Players").LocalPlayer.PlayerGui:GetGuiObjectsAtPosition(centre.X, centre.Y)
print("hit", hits[1] == child)
"#,
        "",
        1.5,
    );
    for line in ["root 1.0 1.0", "child 141.6 38.4 at 60.0 30.0", "hit true"] {
        assert!(out.iter().any(|l| l == line), "{line}: {out:?}");
    }
}

/// Attributes a LocalScript sets on its own character and player stay
/// when the server changes other attributes there; ours replaced the
/// client's whole set with the server's on any server attribute change.
#[test]
fn attributes_a_client_sets_survive_server_attribute_changes() {
    let (out, _) = play(
        r#"
local player = game:GetService("Players").LocalPlayer
player:SetAttribute("CameraBob", true)
local character = player.Character or player.CharacterAdded:Wait()
character:SetAttribute("Ragdolled", true)
task.wait(1.5)
print("player", player:GetAttribute("CameraBob"), player:GetAttribute("Coins"))
print("character", character:GetAttribute("Ragdolled"), character:GetAttribute("Stamina"))
"#,
        r#"
local Players = game:GetService("Players")
Players.PlayerAdded:Connect(function(player)
    player.CharacterAdded:Connect(function(character)
        for i = 1, 20 do
            task.wait(0.05)
            character:SetAttribute("Stamina", i)
            player:SetAttribute("Coins", i)
        end
    end)
end)
"#,
        3.0,
    );
    for line in ["player true 20", "character true 20"] {
        assert!(out.iter().any(|l| l == line), "{line}: {out:?}");
    }
}

/// A client's own prints, warnings and errors are in its
/// `LogService:GetLogHistory()` and fire `MessageOut`, as on Roblox: from a
/// LocalScript, a task, a required ModuleScript and a `RunContext` Client
/// Script alike.
#[test]
fn a_clients_output_is_in_its_log_history() {
    let (out, mut session) = play(
        r#"
local LogService = game:GetService("LogService")
local seen = 0
LogService.MessageOut:Connect(function() seen += 1 end)
print("hello from the client")
warn("careful")
task.spawn(function() error("client boom") end)
local module = Instance.new("ModuleScript")
module.Source = "print('module print') error('module boom')"
module.Parent = script
pcall(require, module)
local ctx = Instance.new("Script")
ctx.RunContext = Enum.RunContext.Client
ctx.Source = "print('context print') error('context boom')"
ctx.Parent = game:GetService("Players").LocalPlayer:WaitForChild("PlayerScripts")
task.wait(0.5)
local all = {}
for _, e in LogService:GetLogHistory() do table.insert(all, e.message) end
for _, want in {"module print", "module boom", "context print", "context boom"} do
    if not table.concat(all, " | "):find(want, 1, true) then print("missing", want) end
end
local kinds = {}
for _, e in LogService:GetLogHistory() do
    table.insert(kinds, e.messageType.Name)
end
print("history", #LogService:GetLogHistory() >= 3, seen >= 3, table.concat(kinds, ","))
"#,
        "",
        1.5,
    );
    assert!(!out.iter().any(|l| l.starts_with("missing")), "{out:?}");
    let line = out.iter().find(|l| l.starts_with("history")).cloned();
    let client = session.clients[0].sim.take_output();
    assert!(
        line.as_deref()
            .is_some_and(|l| l.starts_with("history true true")),
        "{line:?} {out:?} {:?}",
        client.lines()
    );
}

/// `GetPivot`/`PivotTo` answer on a model a script made with nothing in it,
/// one whose parts are gone, and a destroyed one: ours said they weren't
/// members of Model, which an NPC script hit every frame.
#[test]
fn pivots_work_on_empty_and_destroyed_models() {
    let (out, _) = play(
        "",
        r#"
local function try(label, f)
    local ok, e = pcall(f)
    print(label, ok and "ok" or e)
end
local empty = Instance.new("Model")
empty.Parent = workspace
try("empty get", function() assert(empty:GetPivot() == CFrame.new()) end)
try("empty to", function()
    empty:PivotTo(CFrame.new(1, 2, 3))
    assert(empty:GetPivot().Position == Vector3.new(1, 2, 3))
end)
local lost = Instance.new("Model")
local part = Instance.new("Part")
part.Parent = lost
lost.Parent = workspace
part:Destroy()
try("lost", function() lost:PivotTo(lost:GetPivot() + Vector3.new(0, 1, 0)) end)
local gone = Instance.new("Model")
local root = Instance.new("Part")
root.Position = Vector3.new(5, 6, 7)
root.Parent = gone
gone.PrimaryPart = root
gone.Parent = workspace
gone:Destroy()
try("destroyed", function() gone:PivotTo(gone:GetPivot()) end)
"#,
        0.5,
    );
    for line in ["empty get ok", "empty to ok", "lost ok", "destroyed ok"] {
        assert!(out.iter().any(|l| l == line), "{line}: {out:?}");
    }
}

/// A character whose parts are all gone with `RequiresNeck` off lives on,
/// as in Studio 0.751: no `Died`, no respawn, and `GetState` still reads
/// the state it was in, not None.
#[test]
fn a_neckless_character_without_parts_keeps_its_state() {
    let (out, _) = play(
        "",
        r#"
local Players = game:GetService("Players")
local player = Players:GetPlayers()[1] or Players.PlayerAdded:Wait()
local character = player.Character or player.CharacterAdded:Wait()
local humanoid = character:WaitForChild("Humanoid")
humanoid.RequiresNeck = false
task.wait(0.5)
local died = false
humanoid.Died:Connect(function() died = true end)
for _, part in character:GetDescendants() do
    if part:IsA("BasePart") then part:Destroy() end
end
task.wait(1)
print("after", humanoid.Health, humanoid:GetState().Name, died, player.Character == character)
"#,
        3.0,
    );
    let line = out.iter().find(|l| l.starts_with("after")).cloned();
    let line = line.unwrap_or_default();
    assert!(
        line.starts_with("after 100 ") && line.ends_with(" false true"),
        "{out:?}"
    );
    assert!(!line.contains("None") && !line.contains("Dead"), "{line}");
}

/// A made-up asset an in-memory fetcher serves stays out of the disk asset
/// cache: kept, it stood in for the real asset of that id in every later
/// run on the machine (a test's fake animation under id 1 did).
#[test]
fn a_memory_fetchers_assets_stay_out_of_the_disk_cache() {
    const ID: u64 = 7_700_000_000_123;
    let mut module = WeakDom::new();
    let script = module.new_instance("ModuleScript", "MainModule", None);
    let _ = module.set_property(
        script,
        "Source",
        Variant::String("return 'from memory'".into()),
    );
    let bytes = rbx_binary::serialize(&module).expect("serializes");
    let fetcher = rbx_assets::MemoryFetcher::new();
    fetcher.insert(ID, bytes);
    let mut session =
        Session::new(place("", &format!("print('got', require({ID}))"))).expect("the place runs");
    session.set_fetcher(std::sync::Arc::new(fetcher));
    session.start();
    session.run_for(0.5);
    let out = session.server.take_output();
    assert!(
        out.lines().iter().any(|l| l.contains("got from memory")),
        "{:?}",
        out.lines()
    );
    let cache = rbx_assets::AssetCache::new(None).expect("a cache");
    assert!(cache.get_id(ID).is_none(), "the fake asset was kept");
}

/// A script's write to a part fires the properties Roblox derives from
/// it, as Studio measured each write's sorted `Changed` names; ours fired
/// the stored one only, so `GetPropertyChangedSignal("Position")` never
/// ran for a move. A part a model's `PivotTo` carries fires `CFrame` only.
#[test]
fn a_part_write_fires_the_properties_it_derives() {
    let (out, _) = play(
        "",
        r#"
local function names(write)
    local p = Instance.new("Part") p.Anchored = true p.Parent = workspace
    task.wait()
    local n = {} p.Changed:Connect(function(k) table.insert(n, k) end)
    write(p) task.wait()
    table.sort(n) return table.concat(n, ",")
end
local moved = "AssemblyCenterOfMass,CFrame,Orientation,Position,Rotation"
print("cframe", names(function(p) p.CFrame = CFrame.new(1, 2, 3) * CFrame.Angles(0, 1, 0) end) == moved)
print("position", names(function(p) p.Position = Vector3.new(4, 5, 6) end) == moved)
print("orientation", names(function(p) p.Orientation = Vector3.new(0, 45, 0) end) == moved)
print("pivotto", names(function(p) p:PivotTo(CFrame.new(0, 10, 0)) end) == moved)
print("color", names(function(p) p.Color = Color3.new(0, 0, 1) end))
print("brickcolor", names(function(p) p.BrickColor = BrickColor.new("Bright red") end))
print("size", names(function(p) p.Size = Vector3.new(2, 3, 4) end))
local m = Instance.new("Model") local a = Instance.new("Part") a.Anchored = true a.Parent = m m.Parent = workspace
task.wait()
local n = {} a.Changed:Connect(function(k) table.insert(n, k) end)
m:PivotTo(CFrame.new(0, 20, 0)) task.wait() table.sort(n)
print("model child", table.concat(n, ","))
local p = Instance.new("Part") p.Anchored = true p.Parent = workspace
local count = 0 p:GetPropertyChangedSignal("Position"):Connect(function() count += 1 end)
p.CFrame = CFrame.new(1, 2, 3) task.wait()
print("position signal", count)
"#,
        1.0,
    );
    for line in [
        "cframe true",
        "position true",
        "orientation true",
        "pivotto true",
        "color BrickColor,Color",
        "brickcolor BrickColor,Color",
        "size AssemblyMass,Mass,Size",
        "model child CFrame",
        "position signal 1",
    ] {
        assert!(out.iter().any(|l| l == line), "{line}: {out:?}");
    }
}

/// `SetAttribute` fires `AttributeChanged` for the name it changed only,
/// and removing an attribute fires too, as in Studio; ours fired every
/// attribute present and nothing for a removal.
#[test]
fn an_attribute_write_fires_its_own_name_only() {
    let (out, _) = play(
        "",
        r#"
local p = Instance.new("Part") local log = {}
p:SetAttribute("A", 1) p:SetAttribute("B", 1) p:SetAttribute("C", 1)
task.wait()
p.AttributeChanged:Connect(function(n) table.insert(log, "AC:" .. n) end)
p:GetAttributeChangedSignal("B"):Connect(function() table.insert(log, "GB") end)
p:SetAttribute("A", 2)
task.wait()
table.insert(log, "|")
p:SetAttribute("C", nil)
task.wait()
print("fanout", table.concat(log, ","), p:GetAttribute("C"))
local q = Instance.new("Part") q:SetAttribute("A", 1) q:SetAttribute("B", 1) task.wait()
local b = 0 q:GetAttributeChangedSignal("B"):Connect(function() b += 1 end)
local gone = 0 q:GetAttributeChangedSignal("A"):Connect(function() gone += 1 end)
q:SetAttribute("A", 2) task.wait() q:SetAttribute("A", nil) task.wait()
print("repro", b, gone)
"#,
        1.0,
    );
    for line in ["fanout AC:A,|,AC:C nil", "repro 0 2"] {
        assert!(out.iter().any(|l| l == line), "{line}: {out:?}");
    }
}

/// `FireClient` from `PlayerAdded` reaches a handler the client connects
/// seconds later, in order, as Roblox queues it; ours lost it with the
/// joining client's first frame.
#[test]
fn fire_client_from_player_added_waits_for_the_client() {
    let (out, _) = play(
        r#"
local early = game:GetService("ReplicatedStorage"):WaitForChild("Early")
task.wait(3)
local got = {}
early.OnClientEvent:Connect(function(x) table.insert(got, x) end)
task.wait(1)
print("early", table.concat(got, ","))
"#,
        r#"
local early = Instance.new("RemoteEvent") early.Name = "Early"
early.Parent = game:GetService("ReplicatedStorage")
game:GetService("Players").PlayerAdded:Connect(function(p)
    early:FireClient(p, "first")
    early:FireClient(p, "second")
end)
"#,
        5.0,
    );
    assert!(out.iter().any(|l| l == "early first,second"), "{out:?}");
}

/// On a respawn the client's `CharacterAdded` gets the model parented
/// but without its Humanoid yet, which `WaitForChild` then finds within a
/// frame, as Studio measured; ours handed over the whole character.
#[test]
fn a_clients_character_added_comes_before_the_humanoid() {
    let (out, _) = play(
        r#"
local Players = game:GetService("Players")
local RunService = game:GetService("RunService")
local lp = Players.LocalPlayer
lp.CharacterAdded:Connect(function(c)
    local had = c:FindFirstChild("Humanoid") ~= nil
    local frames = 0
    local beat = RunService.Heartbeat:Connect(function() frames += 1 end)
    local humanoid = c:WaitForChild("Humanoid", 5)
    beat:Disconnect()
    print("added", tostring(c.Parent), had, humanoid ~= nil, frames <= 1)
end)
"#,
        r#"
game:GetService("Players").PlayerAdded:Connect(function(p)
    p.CharacterAdded:Wait()
    task.wait(1)
    p:LoadCharacter()
end)
"#,
        4.0,
    );
    assert!(
        out.iter().any(|l| l == "added Workspace false true true"),
        "{out:?}"
    );
/// A client reading `PrimaryPart` on a model the server destroyed gets nil,
/// as on Roblox, where ours threw "instance has been destroyed".
#[test]
fn a_model_the_server_destroyed_reads_back_on_the_client() {
    for streaming in [false, true] {
        for how in [
            "model:Destroy()",
            "model.Parent = nil",
            "game:GetService('Debris'):AddItem(model, 0)",
            "holder:ClearAllChildren()",
            "holder:Destroy()",
        ] {
            a_destroyed_model_reads_back(streaming, how);
        }
    }
}

fn a_destroyed_model_reads_back(streaming: bool, how: &str) {
    let mut dom = place(
        r#"
local model = workspace:WaitForChild("Holder"):WaitForChild("Car")
local seen = {}
game:GetService("RunService").PreRender:Connect(function()
    local ok, primary = pcall(function() return model.PrimaryPart end)
    local key = tostring(ok) .. " " .. tostring(primary) .. " " .. tostring(model.Parent)
    if not seen[key] then
        seen[key] = true
        print("read", key)
    end
end)
"#,
        &r#"
local model = Instance.new("Model")
model.Name = "Car"
local part = Instance.new("Part")
part.Anchored = true
part.Parent = model
model.PrimaryPart = part
local holder = Instance.new("Folder")
holder.Name = "Holder"
holder.Parent = workspace
model.Parent = holder
task.wait(1)
HOW
"#
        .replace("HOW", how),
    );
    let workspace = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
        .expect("Workspace");
    let _ = dom.set_property(workspace, "StreamingEnabled", Variant::Bool(streaming));
    dom.take_changes();
    let (out, _) = play_in(dom, 2.5);
    assert!(
        !out.iter().any(|l| l.starts_with("read false")),
        "streaming {streaming}, {how}: {out:?}"
    );
    if how != "model.Parent = nil" {
        assert!(
            out.iter().any(|l| l == "read true nil nil"),
            "streaming {streaming}, {how}: {out:?}"
        );
    }
}
