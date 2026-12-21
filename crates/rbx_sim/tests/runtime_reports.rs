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
