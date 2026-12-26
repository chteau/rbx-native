//! Bugs found by playing real games in Local Run: GUI under a UIScale,
//! attributes a client sets, client output, characters without parts.

use rbx_dom::{Ref, Variant, WeakDom};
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
    // The module and the Client-context Script are in the place file: a
    // game script may write neither `Source` nor `RunContext`.
    let mut dom = place(
        r#"
local LogService = game:GetService("LogService")
local seen = 0
LogService.MessageOut:Connect(function() seen += 1 end)
print("hello from the client")
warn("careful")
task.spawn(function() error("client boom") end)
pcall(require, script:WaitForChild("Module"))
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
    );
    let named = |dom: &WeakDom, among: &[rbx_dom::Ref], name: &str| {
        among
            .iter()
            .copied()
            .find(|r| dom.get(*r).is_some_and(|i| i.name() == name))
    };
    let probe = named(&dom, dom.root_refs(), "StarterPlayer")
        .and_then(|s| named(&dom, dom.get(s)?.children(), "StarterPlayerScripts"))
        .and_then(|s| named(&dom, dom.get(s)?.children(), "Probe"))
        .expect("the probe");
    let module = dom.new_instance("ModuleScript", "Module", Some(probe));
    let source = "print('module print') error('module boom')";
    let _ = dom.set_property(module, "Source", Variant::String(source.into()));
    let ctx = dom.new_instance("Script", "Context", dom.parent(probe));
    let _ = dom.set_property(ctx, "RunContext", Variant::Enum(2));
    let source = "print('context print') error('context boom')";
    let _ = dom.set_property(ctx, "Source", Variant::String(source.into()));
    dom.take_changes();
    let (out, mut session) = play_in(dom, 1.5);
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
    // Loaded on a thread of its own, which a busy machine may hold up past
    // any number of steps.
    let started = std::time::Instant::now();
    let mut out: Vec<String> = Vec::new();
    while !out.iter().any(|l| l.contains("got from memory")) {
        assert!(started.elapsed().as_secs() < 30, "{out:?}");
        session.run_for(0.1);
        out.extend(session.server.take_output().lines().iter().cloned());
    }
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
}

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

/// Runs `body` with `check(name, ok, ...)` in scope, which prints what it
/// was shown when `ok` is false, then a closing `done`; fails on any line
/// `check` printed.
fn checked(body: &str) {
    let source = format!(
        r#"
local function check(name, ok, ...)
	if not ok then
		local shown = {{}}
		for _, v in {{...}} do table.insert(shown, tostring(v)) end
		print("FAIL " .. name .. " " .. table.concat(shown, " | "))
	end
end
local gui = Instance.new("ScreenGui")
gui.ResetOnSpawn = false
{body}
print("done")
"#
    );
    let (out, _) = play(&source, "", 2.0);
    let failed: Vec<_> = out.iter().filter(|l| l.starts_with("FAIL")).collect();
    assert!(failed.is_empty(), "{failed:#?}");
    assert!(out.iter().any(|l| l == "done"), "{out:?}");
}

/// A text label sizes itself to its text and reports `TextBounds` and
/// `TextFits`; ours left them 0 and false and an `AutomaticSize` label 0x0,
/// so everything after it in a list moved up (the probe's list, where
/// Studio has the label 82x20 with `TextBounds` 82,20).
#[test]
fn labels_size_to_their_text() {
    checked(
        r#"
local root = Instance.new("Frame") root.Size = UDim2.fromOffset(300, 400) root.Position = UDim2.fromOffset(100, 100) root.Parent = gui
local list = Instance.new("UIListLayout") list.Padding = UDim.new(0, 5) list.SortOrder = Enum.SortOrder.LayoutOrder list.HorizontalAlignment = Enum.HorizontalAlignment.Center list.Parent = root
local lab = Instance.new("TextLabel") lab.Size = UDim2.new() lab.AutomaticSize = Enum.AutomaticSize.XY lab.Text = "Hello World" lab.TextSize = 20 lab.Font = Enum.Font.SourceSans lab.LayoutOrder = 1 lab.Parent = root
local wrap = Instance.new("TextLabel") wrap.Size = UDim2.fromOffset(80, 0) wrap.AutomaticSize = Enum.AutomaticSize.Y wrap.TextWrapped = true wrap.Text = "The quick brown fox jumps over the lazy dog" wrap.TextSize = 18 wrap.Font = Enum.Font.Gotham wrap.LayoutOrder = 2 wrap.Parent = root
local sc = Instance.new("TextLabel") sc.Size = UDim2.fromOffset(120, 40) sc.TextScaled = true sc.Text = "Scaled text here" sc.LayoutOrder = 3 sc.Parent = root
local small = Instance.new("TextLabel") small.Size = UDim2.fromOffset(30, 10) small.Text = "Too long to fit" small.TextSize = 14 small.LayoutOrder = 4 small.Parent = root
local padded = Instance.new("TextLabel") padded.Size = UDim2.new() padded.AutomaticSize = Enum.AutomaticSize.XY padded.Text = "Padded" padded.TextSize = 20 padded.LayoutOrder = 5 padded.Parent = root
local pad = Instance.new("UIPadding") pad.PaddingLeft = UDim.new(0, 6) pad.PaddingRight = UDim.new(0, 4) pad.PaddingTop = UDim.new(0, 3) pad.PaddingBottom = UDim.new(0, 2) pad.Parent = padded
gui.Parent = game:GetService("Players").LocalPlayer:WaitForChild("PlayerGui")
task.wait(0.3)
check("bounds", lab.TextBounds.X > 40 and lab.TextBounds.Y == 20, lab.TextBounds)
check("auto size", lab.AbsoluteSize == lab.TextBounds, lab.AbsoluteSize, lab.TextBounds)
check("fits", lab.TextFits and sc.TextFits and not small.TextFits, lab.TextFits, sc.TextFits, small.TextFits)
check("wraps", wrap.TextBounds.Y > 36 and wrap.AbsoluteSize == Vector2.new(80, wrap.TextBounds.Y), wrap.TextBounds, wrap.AbsoluteSize)
check("after label", wrap.AbsolutePosition.Y == lab.AbsolutePosition.Y + 25, wrap.AbsolutePosition, lab.AbsolutePosition)
check("after wrap", sc.AbsolutePosition.Y == wrap.AbsolutePosition.Y + wrap.AbsoluteSize.Y + 5, sc.AbsolutePosition)
check("padding", padded.AbsoluteSize == padded.TextBounds + Vector2.new(10, 5), padded.AbsoluteSize, padded.TextBounds)
"#,
    );
}

/// `UIListLayout` and `UIGridLayout` report `AbsoluteContentSize`, in screen
/// pixels under a `UIScale`, and its change fires when an item is added;
/// ours left it 0,0 (Studio: the probe's grid 200,100, the same lists under
/// a 0.5 scale 40,34 and 100,50, a horizontal list 209,40 not counting its
/// parent's padding or a hidden item).
#[test]
fn layouts_report_their_content_size() {
    checked(
        r#"
local grid = Instance.new("Frame") grid.Size = UDim2.fromOffset(250, 100) grid.Parent = gui
local gl = Instance.new("UIGridLayout") gl.CellSize = UDim2.fromOffset(60, 30) gl.CellPadding = UDim2.fromOffset(10, 5) gl.Parent = grid
for i = 1, 7 do Instance.new("Frame", grid) end
local half = Instance.new("Frame") half.Size = UDim2.fromOffset(400, 400) half.Parent = gui
Instance.new("UIScale", half).Scale = 0.5
local lst = Instance.new("Frame") lst.Size = UDim2.fromOffset(200, 300) lst.Parent = half
local ll = Instance.new("UIListLayout") ll.Padding = UDim.new(0, 4) ll.Parent = lst
for i = 1, 3 do local f = Instance.new("Frame") f.Size = UDim2.fromOffset(50 + i * 10, 20) f.Parent = lst end
local grd = Instance.new("Frame") grd.Size = UDim2.fromOffset(250, 100) grd.Parent = half
local hgl = gl:Clone() hgl.Parent = grd
for i = 1, 7 do Instance.new("Frame", grd) end
local row = Instance.new("Frame") row.Size = UDim2.fromOffset(300, 50) row.Parent = gui
local hl = Instance.new("UIListLayout") hl.FillDirection = Enum.FillDirection.Horizontal hl.Padding = UDim.new(0, 3) hl.Parent = row
local hp = Instance.new("UIPadding") hp.PaddingLeft = UDim.new(0, 7) hp.PaddingTop = UDim.new(0, 5) hp.Parent = row
for i = 1, 4 do local f = Instance.new("Frame") f.Size = UDim2.fromOffset(20 * i, 10 * i) f.Parent = row end
local hidden = Instance.new("Frame") hidden.Size = UDim2.fromOffset(500, 500) hidden.Visible = false hidden.Parent = row
gui.Parent = game:GetService("Players").LocalPlayer:WaitForChild("PlayerGui")
task.wait(0.3)
check("grid", gl.AbsoluteContentSize == Vector2.new(200, 100), gl.AbsoluteContentSize)
check("scaled list", ll.AbsoluteContentSize == Vector2.new(40, 34), ll.AbsoluteContentSize)
check("scaled grid", hgl.AbsoluteContentSize == Vector2.new(100, 50), hgl.AbsoluteContentSize)
check("row", hl.AbsoluteContentSize == Vector2.new(209, 40), hl.AbsoluteContentSize)
local fired = 0
gl:GetPropertyChangedSignal("AbsoluteContentSize"):Connect(function() fired += 1 end)
for i = 1, 3 do Instance.new("Frame", grid) end
task.wait(0.3)
check("changed", fired == 1 and gl.AbsoluteContentSize == Vector2.new(200, 135), fired, gl.AbsoluteContentSize)
"#,
    );
}

/// `ScrollingFrame.AutomaticCanvasSize` grows `AbsoluteCanvasSize` to hold
/// the content and the frame's padding, the usual scrolling-list pattern;
/// ours ignored it. Every number is Studio's for the same frames.
#[test]
fn automatic_canvas_size_holds_the_content() {
    checked(
        r#"
local function scroller(auto, canvas)
	local s = Instance.new("ScrollingFrame") s.Size = UDim2.fromOffset(200, 150) s.CanvasSize = canvas s.AutomaticCanvasSize = auto s.Parent = gui
	return s
end
local function rows(s, n) for i = 1, n do local f = Instance.new("Frame") f.Size = UDim2.new(1, 0, 0, 40) f.Parent = s end end
local s1 = scroller(Enum.AutomaticSize.Y, UDim2.new())
local s1l = Instance.new("UIListLayout") s1l.Padding = UDim.new(0, 5) s1l.Parent = s1
rows(s1, 8)
local s1p = Instance.new("UIPadding") s1p.PaddingTop = UDim.new(0, 8) s1p.PaddingBottom = UDim.new(0, 6) s1p.Parent = s1
local s2 = scroller(Enum.AutomaticSize.XY, UDim2.new())
local a = Instance.new("Frame") a.Size = UDim2.fromOffset(300, 50) a.Position = UDim2.fromOffset(20, 400) a.Parent = s2
local b = Instance.new("Frame") b.Size = UDim2.new(0.5, 0, 0, 20) b.Position = UDim2.fromOffset(0, 10) b.Parent = s2
local s3 = scroller(Enum.AutomaticSize.Y, UDim2.fromOffset(0, 900))
Instance.new("UIListLayout", s3) rows(s3, 3)
local s5 = scroller(Enum.AutomaticSize.Y, UDim2.new())
local s5g = Instance.new("UIGridLayout") s5g.CellSize = UDim2.fromOffset(50, 50) s5g.Parent = s5
for i = 1, 9 do Instance.new("Frame", s5) end
local s6 = scroller(Enum.AutomaticSize.Y, UDim2.new())
Instance.new("UIScale", s6).Scale = 2
local s6l = Instance.new("UIListLayout", s6) rows(s6, 5)
local twice = scroller(Enum.AutomaticSize.None, UDim2.fromScale(0, 2))
local bare = scroller(Enum.AutomaticSize.None, UDim2.new())
gui.Parent = game:GetService("Players").LocalPlayer:WaitForChild("PlayerGui")
task.wait(0.3)
check("padded list", s1.AbsoluteCanvasSize == Vector2.new(200, 369) and s1l.AbsoluteContentSize == Vector2.new(200, 355), s1.AbsoluteCanvasSize, s1l.AbsoluteContentSize)
check("offsets", s2.AbsoluteCanvasSize == Vector2.new(320, 450), s2.AbsoluteCanvasSize)
check("canvas size wins", s3.AbsoluteCanvasSize == Vector2.new(200, 900), s3.AbsoluteCanvasSize)
check("grid", s5.AbsoluteCanvasSize == Vector2.new(200, 160) and s5g.AbsoluteContentSize == Vector2.new(160, 160), s5.AbsoluteCanvasSize, s5g.AbsoluteContentSize)
check("scaled", s6.AbsoluteCanvasSize == Vector2.new(400, 400) and s6l.AbsoluteContentSize == Vector2.new(400, 400), s6.AbsoluteCanvasSize, s6l.AbsoluteContentSize)
check("scale of parent", twice.AbsoluteCanvasSize == Vector2.new(200, 2 * gui.AbsoluteSize.Y), twice.AbsoluteCanvasSize, gui.AbsoluteSize)
check("never below the frame", bare.AbsoluteCanvasSize == Vector2.new(200, 150), bare.AbsoluteCanvasSize)
rows(s1, 1)
task.wait(0.3)
check("grows", s1.AbsoluteCanvasSize == Vector2.new(200, 414), s1.AbsoluteCanvasSize)
"#,
    );
}

/// A server script that builds an anchored root with four followers and
/// prints where each stands from the root after every kind of move.
const WELDED_RIG: &str = r#"
local function part(name, anchored, at)
    local p = Instance.new("Part")
    p.Name = name p.Anchored = anchored p.Size = Vector3.new(2, 1, 2) p.CFrame = at
    return p
end
local model = Instance.new("Model") model.Name = "Rig"
local root = part("Root", true, CFrame.new(0, 20, 0))
local a = part("Constraint", false, CFrame.new(3, 20, 0))
local b = part("Weld", false, CFrame.new(0, 23, 0))
local c = part("Motor", false, CFrame.new(0, 20, 3))
local d = part("Held", true, CFrame.new(-3, 20, 0))
for _, p in { root, a, b, c, d } do p.Parent = model end
model.PrimaryPart = root
local function join(class, to, c0)
    local j = Instance.new(class) j.Part0 = root j.Part1 = to
    if c0 then j.C0 = c0 end
    j.Parent = root
end
join("WeldConstraint", a) join("Weld", b, CFrame.new(0, 3, 0)) join("Motor6D", c, CFrame.new(0, 0, 3))
join("WeldConstraint", d)
model.Parent = workspace
local function rel(p)
    local v = root.CFrame:ToObjectSpace(p.CFrame).Position
    return string.format("%.1f,%.1f,%.1f", v.X, v.Y, v.Z)
end
local stage = 0
local function at(tag)
    task.wait(0.1)
    print(tag, rel(a), rel(b), rel(c), string.format("%.1f", d.Position.X))
    stage += 1
    model:SetAttribute("Stage", tag)
    task.wait(0.2)
end
local positions = 0
root:GetPropertyChangedSignal("Position"):Connect(function() positions += 1 end)
local cframes = 0
root:GetPropertyChangedSignal("CFrame"):Connect(function() cframes += 1 end)
task.wait(0.5)
at("start")
root.CFrame = CFrame.new(10, 20, 0) at("cframe")
workspace:BulkMoveTo({ root }, { CFrame.new(20, 20, 0) * CFrame.Angles(0, math.pi / 2, 0) }) at("bulk")
print("signals", positions, cframes)
workspace:BulkMoveTo({ root }, { CFrame.new(30, 20, 0) }, Enum.BulkMoveMode.FireCFrameChanged) at("quiet")
print("signals", positions, cframes)
model:PivotTo(CFrame.new(40, 20, 0)) at("pivot")
a.Position += Vector3.new(0, 5, 0) at("position")
for i = 1, 30 do
    workspace:BulkMoveTo({ root }, { CFrame.new(40 + i, 20, 0) })
    task.wait()
end
at("driven")
c.CFrame = CFrame.new(100, 20, 3) at("follower")
print("root", root.Position.X)
"#;

/// An anchored root moved by script takes what is welded to it along:
/// `CFrame`, `BulkMoveTo` (either mode) and the model's `PivotTo` keep a
/// `WeldConstraint`'s offset and a `Weld`'s or `Motor6D`'s `C0`, on the
/// server and on a client. Another anchored part welded to it stays (two
/// anchored parts are two assemblies), a `Position` write moves a
/// `WeldConstraint`'s part alone and keeps the new offset, and a follower's
/// `CFrame` takes the root along. Ours moved the root's collider and left
/// every follower where it was.
#[test]
fn welded_parts_follow_an_anchored_root_moved_by_script() {
    let (out, _) = play(
        r#"
local rig = workspace:WaitForChild("Rig")
local root = rig:WaitForChild("Root")
local parts = { rig:WaitForChild("Constraint"), rig:WaitForChild("Weld"), rig:WaitForChild("Motor") }
rig:GetAttributeChangedSignal("Stage"):Connect(function()
    task.wait(0.1)
    local line = { "client", rig:GetAttribute("Stage") }
    for _, p in parts do
        local v = root.CFrame:ToObjectSpace(p.CFrame).Position
        table.insert(line, string.format("%.1f,%.1f,%.1f", v.X, v.Y, v.Z))
    end
    table.insert(line, string.format("%.1f", rig.Held.Position.X))
    print(table.concat(line, " "))
end)
"#,
        WELDED_RIG,
        6.0,
    );
    let together = "3.0,0.0,0.0 0.0,3.0,0.0 0.0,0.0,3.0";
    let raised = "3.0,5.0,0.0 0.0,3.0,0.0 0.0,0.0,3.0";
    for (tag, rig, held) in [
        ("start", together, "-3.0"),
        ("cframe", together, "-3.0"),
        ("bulk", together, "-3.0"),
        ("quiet", together, "-3.0"),
        ("pivot", together, "7.0"),
        ("position", raised, "7.0"),
        ("driven", raised, "7.0"),
        ("follower", raised, "7.0"),
    ] {
        for side in ["", "client "] {
            let line = format!("{side}{tag} {rig} {held}");
            assert!(out.contains(&line), "{line}: {out:#?}");
        }
    }
    // The default mode fires what a script's write does, the quiet one
    // `CFrame` alone.
    for line in ["signals 2 2", "signals 2 3", "root 100"] {
        assert!(out.iter().any(|l| l == line), "{line}: {out:#?}");
    }
}

/// `Seat:Sit` called right in `CharacterAdded` seats the character. With
/// immediate signals the handler runs before the character is parented
/// (PlayersCharacter `added:nil`), and ours dropped the call. The SeatWeld's
/// `C0` and `C1` read turned a quarter back about X, as Roblox's do, with
/// the character upright on the seat all the same.
#[test]
fn seat_sit_in_character_added_seats_the_character() {
    for deferred in [false, true] {
        let mut dom = place(
            "",
            r#"
local seat = Instance.new("Seat")
seat.Anchored = true
seat.Position = Vector3.new(20, 1, 20)
seat.Parent = workspace
game:GetService("Players").PlayerAdded:Connect(function(player)
    player.CharacterAdded:Connect(function(character)
        local humanoid = character:WaitForChild("Humanoid")
        seat:Sit(humanoid)
        print("at once", humanoid.Sit, seat.Occupant == humanoid)
        task.wait(1)
        print("seated", seat.Occupant == humanoid, humanoid.Sit, humanoid.SeatPart == seat, humanoid:GetState().Name)
        local weld = seat:FindFirstChild("SeatWeld")
        print("weld", weld ~= nil and weld.Part1 == character.HumanoidRootPart)
        local turned = CFrame.Angles(-math.pi / 2, 0, 0)
        print("ends", weld.C0:FuzzyEq(CFrame.new(0, seat.Size.Y / 2, 0) * turned), weld.C1.Rotation:FuzzyEq(turned))
        local root = character.HumanoidRootPart
        print("upright", root.CFrame:FuzzyEq(seat.CFrame * weld.C0 * weld.C1:Inverse(), 0.01), root.CFrame.UpVector:FuzzyEq(Vector3.yAxis, 0.01))
        print("near", (character.HumanoidRootPart.Position - seat.Position).Magnitude < 4)
    end)
end)
"#,
        );
        if deferred {
            let workspace = dom
                .root_refs()
                .iter()
                .copied()
                .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
                .expect("Workspace");
            let _ = dom.set_property(workspace, "SignalBehavior", Variant::Enum(2));
            dom.take_changes();
        }
        let (out, _) = play_in(dom, 3.0);
        // With immediate signals the handler runs before the character is
        // in Workspace: the sit lands once it is.
        let at_once = if deferred {
            "at once true true"
        } else {
            "at once false false"
        };
        for line in [
            at_once,
            "seated true true true Seated",
            "weld true",
            "ends true true",
            "upright true true",
            "near true",
        ] {
            assert!(
                out.iter().any(|l| l == line),
                "{line} ({deferred}): {out:#?}"
            );
        }
    }
}

/// `InputHoldBegin` and `InputHoldEnd` on a prompt, from a LocalScript on
/// one the player is shown and from a server Script: with a
/// `HoldDuration`, `PromptButtonHoldBegan` then `Triggered` once it has
/// passed, and with none `Triggered` at once.
#[test]
fn prompt_input_hold_triggers_from_a_client_and_from_the_server() {
    let (out, _) = play(
        r#"
local quick = workspace:WaitForChild("Quick"):WaitForChild("ProximityPrompt")
local slow = workspace:WaitForChild("Slow"):WaitForChild("ProximityPrompt")
for name, prompt in { quick = quick, slow = slow } do
    prompt.PromptButtonHoldBegan:Connect(function() print("client", name, "hold began") end)
    prompt.PromptButtonHoldEnded:Connect(function() print("client", name, "hold ended") end)
    prompt.Triggered:Connect(function() print("client", name, "triggered") end)
    prompt.TriggerEnded:Connect(function() print("client", name, "trigger ended") end)
end
task.wait(1)
quick:InputHoldBegin()
quick:InputHoldEnd()
task.wait(0.2)
slow:InputHoldBegin()
task.wait(0.1)
print("client slow early")
task.wait(0.5)
slow:InputHoldEnd()
"#,
        r#"
local Players = game:GetService("Players")
local player = Players.PlayerAdded:Wait()
local character = player.Character or player.CharacterAdded:Wait()
local root = character:WaitForChild("HumanoidRootPart")
local function prompt(name, hold, offset)
    local box = Instance.new("Part")
    box.Name = name box.Anchored = true box.Position = root.Position + offset
    local p = Instance.new("ProximityPrompt")
    p.HoldDuration = hold p.RequiresLineOfSight = false
    p.KeyboardKeyCode = name == "Quick" and Enum.KeyCode.E or Enum.KeyCode.F
    p.Parent = box
    p.PromptButtonHoldBegan:Connect(function(who) print("server", name, "hold began", who and who.Name) end)
    p.PromptButtonHoldEnded:Connect(function(who) print("server", name, "hold ended", who and who.Name) end)
    p.Triggered:Connect(function(who) print("server", name, "triggered", who and who.Name) end)
    p.TriggerEnded:Connect(function(who) print("server", name, "trigger ended", who and who.Name) end)
    box.Parent = workspace
    return p
end
prompt("Quick", 0, Vector3.new(3, 0, -3))
prompt("Slow", 0.3, Vector3.new(-3, 0, -3))
local far = prompt("Far", 0.3, Vector3.new(0, 0, -500))
local farQuick = prompt("FarQuick", 0, Vector3.new(0, 0, -520))
task.wait(2.5)
farQuick:InputHoldBegin()
farQuick:InputHoldEnd()
far:InputHoldBegin()
task.wait(0.1)
print("server far early")
task.wait(0.5)
far:InputHoldEnd()
"#,
        5.0,
    );
    let order = |lines: &[&str]| {
        let mut from = 0;
        for line in lines {
            match out[from..].iter().position(|l| l == line) {
                Some(at) => from += at + 1,
                None => panic!("{line} (in order {lines:?}): {out:#?}"),
            }
        }
    };
    order(&["client quick triggered", "client quick trigger ended"]);
    order(&[
        "server Quick triggered Player1",
        "server Quick trigger ended Player1",
    ]);
    order(&[
        "client slow hold began",
        "client slow early",
        "client slow triggered",
        "client slow trigger ended",
        "client slow hold ended",
    ]);
    order(&[
        "server Slow hold began Player1",
        "server Slow triggered Player1",
        "server Slow trigger ended Player1",
        "server Slow hold ended Player1",
    ]);
    order(&[
        "server FarQuick triggered nil",
        "server FarQuick trigger ended nil",
    ]);
    order(&[
        "server Far hold began nil",
        "server far early",
        "server Far triggered nil",
        "server Far trigger ended nil",
        "server Far hold ended nil",
    ]);
}

/// Letting go of a prompt of Style Custom ends it like any other. There's
/// no card of ours to empty then, and looking for one stopped the script
/// that called `InputHoldEnd`.
#[test]
fn letting_go_of_a_custom_styled_prompt_ends_it() {
    let (out, _) = play(
        r#"
for _, name in { "Quick", "Slow" } do
    local prompt = workspace:WaitForChild(name):WaitForChild("ProximityPrompt")
    prompt.PromptButtonHoldEnded:Connect(function() print(name, "hold ended") end)
    prompt.TriggerEnded:Connect(function() print(name, "trigger ended") end)
    task.wait(1)
    prompt:InputHoldBegin()
    task.wait(0.6)
    prompt:InputHoldEnd()
    task.wait(0.1)
    print(name, "script goes on")
end
"#,
        r#"
local player = game.Players.PlayerAdded:Wait()
local character = player.Character or player.CharacterAdded:Wait()
local root = character:WaitForChild("HumanoidRootPart")
for name, hold in { Quick = 0, Slow = 0.3 } do
    local box = Instance.new("Part")
    box.Name = name box.Anchored = true
    box.Position = root.Position + Vector3.new(if name == "Quick" then 3 else -3, 0, -3)
    local p = Instance.new("ProximityPrompt")
    p.Style = Enum.ProximityPromptStyle.Custom
    p.HoldDuration = hold p.RequiresLineOfSight = false
    p.KeyboardKeyCode = if name == "Quick" then Enum.KeyCode.E else Enum.KeyCode.F
    p.Parent = box
    box.Parent = workspace
end
"#,
        6.0,
    );
    for line in [
        "Quick trigger ended",
        "Quick script goes on",
        "Slow trigger ended",
        "Slow hold ended",
        "Slow script goes on",
    ] {
        assert!(out.iter().any(|l| l == line), "{line}: {out:#?}");
    }
}

/// A LocalScript holding a model the server then destroys keeps using it
/// every frame without an error, as in Roblox, where a destroyed instance
/// still answers its properties and methods: reads, queries, an
/// `ObjectValue` pointing at it, a tween made on its part (ours said the
/// part had no such property).
#[test]
fn a_destroyed_models_members_keep_working_on_the_client() {
    for streaming in [false, true] {
        for how in ["model:Destroy()", "holder:Destroy()", "part:Destroy()"] {
            let mut dom = place(
                r#"
local RunService = game:GetService("RunService")
local model = workspace:WaitForChild("Holder"):WaitForChild("Car")
local part = model:WaitForChild("Part")
local value = workspace:WaitForChild("Ref")
local hum = model:WaitForChild("Humanoid")
local tries = {
    primary = function() return model.PrimaryPart end,
    name = function() return model.Name end,
    parent = function() return model.Parent end,
    children = function() return #model:GetChildren() end,
    descendants = function() return #model:GetDescendants() end,
    find = function() return model:FindFirstChild("Part") end,
    findclass = function() return model:FindFirstChildWhichIsA("BasePart") end,
    findofclass = function() return model:FindFirstChildOfClass("Humanoid") end,
    pivot = function() return model:GetPivot() end,
    bounds = function() return model:GetBoundingBox() end,
    extents = function() return model:GetExtentsSize() end,
    scale = function() return model:GetScale() end,
    attribute = function() return model:GetAttribute("Speed") end,
    attributes = function() return model:GetAttributes() end,
    tags = function() return model:GetTags() end,
    hastag = function() return model:HasTag("Car") end,
    isA = function() return model:IsA("Model") end,
    descendant = function() return model:IsDescendantOf(workspace) end,
    ancestor = function() return model:IsAncestorOf(part) end,
    full = function() return model:GetFullName() end,
    str = function() return tostring(model) end,
    worldpivot = function() return model.WorldPivot end,
    partpos = function() return part.Position end,
    partcf = function() return part.CFrame end,
    partsize = function() return part.Size end,
    partparent = function() return part.Parent end,
    partvel = function() return part.AssemblyLinearVelocity end,
    partmass = function() return part:GetMass() end,
    partamass = function() return part.AssemblyMass end,
    partroot = function() return part.AssemblyRootPart end,
    parttouching = function() return #part:GetTouchingParts() end,
    partjoints = function() return #part:GetConnectedParts() end,
    partpivot = function() return part:GetPivot() end,
    value = function() return value.Value end,
    valueprimary = function() local v = value.Value return v and v.PrimaryPart end,
    setattr = function() model:SetAttribute("X", 1) end,
    setname = function() model.Name = "Car" end,
    connect = function() model.AncestryChanged:Connect(function() end):Disconnect() end,
    changed = function() part:GetPropertyChangedSignal("Position"):Connect(function() end):Disconnect() end,
    health = function() return hum.Health end,
    state = function() return hum:GetState() end,
    humroot = function() return hum.RootPart end,
    move = function() hum:Move(Vector3.zero) end,
    animator = function() return hum:FindFirstChildOfClass("Animator") end,
    player = function() return game:GetService("Players"):GetPlayerFromCharacter(model) end,
    raycast = function() local p = RaycastParams.new() p.FilterDescendantsInstances = { model } return workspace:Raycast(Vector3.new(0, 50, 0), Vector3.new(0, -100, 0), p) end,
    distance = function() return game:GetService("Players").LocalPlayer:DistanceFromCharacter(part.Position) end,
    pivotto = function() model:PivotTo(CFrame.new()) end,
    setcf = function() part.CFrame = CFrame.new() end,
    clone = function() return model:Clone() end,
    waitchild = function() return model:WaitForChild("Part", 0.01) end,
    tween = function() game:GetService("TweenService"):Create(part, TweenInfo.new(1), { Transparency = 1 }):Play() end,
    w2s = function() return workspace.CurrentCamera:WorldToViewportPoint(part.Position) end,
    collection = function() return #game:GetService("CollectionService"):GetTagged("Car") end,
}
local seen = {}
RunService.RenderStepped:Connect(function()
    for name, try in tries do
        local ok, err = pcall(try)
        if not ok and not seen[name] then
            seen[name] = true
            print("THREW", name, err)
        end
    end
end)
while part.Parent do task.wait() end
task.wait(0.3)
print("gone")
"#,
                &r#"
local model = Instance.new("Model")
model.Name = "Car"
model:SetAttribute("Speed", 3)
model:AddTag("Car")
local part = Instance.new("Part")
part.Anchored = true
part.Position = Vector3.new(0, 10, 0)
part.Parent = model
local hum = Instance.new("Humanoid") hum.Parent = model
model.PrimaryPart = part
local holder = Instance.new("Folder")
holder.Name = "Holder"
holder.Parent = workspace
model.Parent = holder
local ref = Instance.new("ObjectValue") ref.Name = "Ref" ref.Value = model ref.Parent = workspace
task.wait(0.6)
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
            let (out, _) = play_in(dom, 1.8);
            assert!(
                out.iter().any(|l| l == "gone") && !out.iter().any(|l| l.contains("THREW")),
                "streaming {streaming}, {how}: {out:#?}"
            );
        }
    }
}

/// A child of `parent` with this class, made when it isn't there.
fn child(dom: &mut WeakDom, parent: Option<Ref>, class: &str) -> Ref {
    let found = match parent {
        Some(parent) => dom.get(parent).map(|p| p.children().to_vec()),
        None => Some(dom.root_refs().to_vec()),
    }
    .unwrap_or_default()
    .into_iter()
    .find(|c| dom.get(*c).is_some_and(|i| i.class() == class));
    found.unwrap_or_else(|| dom.new_instance(class, class, parent))
}

/// LocalScripts wherever a client runs them (StarterPlayerScripts,
/// StarterGui, a ScreenGui, ReplicatedFirst, StarterCharacterScripts) and
/// the ModuleScript they require: every print, warning and error, the ones
/// of the first frame too, reaches the client's output and its
/// `LogService` (`MessageOut` and `GetLogHistory`).
#[test]
fn every_client_scripts_output_reaches_the_console_and_log_service() {
    let mut dom = place(
        r#"
local LogService = game:GetService("LogService")
local heard = {}
LogService.MessageOut:Connect(function(message, kind) heard[message] = kind.Name end)
task.wait(2)
local history = {}
for _, e in LogService:GetLogHistory() do history[e.message] = true end
local missed = {}
for _, from in { "First", "Gui", "Screen", "Character", "Players" } do
    for _, what in { "print", "module", "warn", "late" } do
        local message = from .. " " .. what
        if what ~= "late" or from ~= "Players" then
            if not heard[message] and from ~= "First" then table.insert(missed, "MessageOut " .. message) end
            if not history[message] then table.insert(missed, "history " .. message) end
        end
    end
end
print("missed", #missed, table.concat(missed, ", "))
"#,
        "",
    );
    let source = |from: &str| {
        format!(
            r#"
print("{from} print")
require(game:GetService("ReplicatedStorage"):WaitForChild("Shared"))("{from}")
warn("{from} warn")
task.spawn(function() error("{from} error") end)
task.wait(0.5)
print("{from} late")
"#
        )
    };
    let storage = child(&mut dom, None, "ReplicatedStorage");
    let module = dom.new_instance("ModuleScript", "Shared", Some(storage));
    let _ = dom.set_property(
        module,
        "Source",
        Variant::String("return function(from) print(from .. ' module') end".into()),
    );
    let first = child(&mut dom, None, "ReplicatedFirst");
    let gui = child(&mut dom, None, "StarterGui");
    let screen = dom.new_instance("ScreenGui", "ScreenGui", Some(gui));
    let player = child(&mut dom, None, "StarterPlayer");
    let character = child(&mut dom, Some(player), "StarterCharacterScripts");
    let scripts = child(&mut dom, Some(player), "StarterPlayerScripts");
    for (from, parent) in [
        ("First", first),
        ("Gui", gui),
        ("Screen", screen),
        ("Character", character),
        ("Players", scripts),
    ] {
        let script = dom.new_instance("LocalScript", from, Some(parent));
        let _ = dom.set_property(script, "Source", Variant::String(source(from)));
    }
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(4.0);
    let client: Vec<String> = session
        .take_output()
        .into_iter()
        .filter(|(peer, _)| matches!(peer, rbx_sim::Peer::Client(_)))
        .flat_map(|(_, o)| o.lines().to_vec())
        .collect();
    for from in ["First", "Gui", "Screen", "Character", "Players"] {
        for what in ["print", "module", "warn", "error", "late"] {
            let line = format!("{from} {what}");
            assert!(
                client.iter().any(|l| l.contains(&line)),
                "{line}: {client:#?}"
            );
        }
    }
    assert!(client.iter().any(|l| l == "missed 0 "), "{client:#?}");
}

/// Workspace's spatial queries leave out the parts in a `WorldModel` (one
/// under Workspace, one in a `ViewportFrame` there): it is a world of its
/// own, and its own queries still find them. Ours returned them from
/// `Raycast`, `GetPartBoundsInBox`, `GetPartBoundsInRadius`,
/// `GetPartsInPart` and `FindPartsInRegion3`.
#[test]
fn workspace_queries_leave_out_world_model_parts() {
    let (out, _) = play(
        "",
        r#"
local function part(parent, position)
    local p = Instance.new("Part")
    p.Anchored = true p.Size = Vector3.new(4, 4, 4) p.Position = position p.Parent = parent
    return p
end
local at = Vector3.new(0, 50, 0)
local model = Instance.new("WorldModel") model.Parent = workspace
local inModel = part(model, at)
local gui = Instance.new("SurfaceGui") gui.Parent = workspace
local frame = Instance.new("ViewportFrame") frame.Parent = gui
local framed = Instance.new("WorldModel") framed.Parent = frame
part(framed, at)
part(frame, at)
task.wait()
local probe = part(nil, at)
local function count()
    local region = Region3.new(at - Vector3.one, at + Vector3.one)
    probe.Parent = workspace
    local inPart = #workspace:GetPartsInPart(probe)
    probe.Parent = nil
    return table.concat({
        workspace:Raycast(at + Vector3.new(0, 20, 0), Vector3.new(0, -40, 0)) and 1 or 0,
        #workspace:GetPartBoundsInBox(CFrame.new(at), Vector3.one),
        #workspace:GetPartBoundsInRadius(at, 1),
        inPart,
        #workspace:FindPartsInRegion3(region),
        workspace:Blockcast(CFrame.new(at + Vector3.new(0, 20, 0)), Vector3.one, Vector3.new(0, -40, 0)) and 1 or 0,
    }, " ")
end
print("empty", count())
local own = model:Raycast(at + Vector3.new(0, 20, 0), Vector3.new(0, -40, 0))
print("own", own and own.Instance == inModel, #model:GetPartBoundsInBox(CFrame.new(at), Vector3.one))
-- Moved into Workspace it is found, moved back into the WorldModel it isn't.
inModel.Parent = workspace
task.wait()
print("out", count())
inModel.Parent = model
task.wait()
print("back", count())
"#,
        1.0,
    );
    for line in [
        "empty 0 0 0 0 0 0",
        "own true 1",
        "out 1 1 1 1 1 1",
        "back 0 0 0 0 0 0",
    ] {
        assert!(out.iter().any(|l| l == line), "{line}: {out:#?}");
    }
}
