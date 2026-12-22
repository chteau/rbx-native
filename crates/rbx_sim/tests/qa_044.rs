//! Runtime bugs a 0.4.3 Local Run QA pass found, each held to what Roblox
//! does.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session};

fn service(dom: &WeakDom, class: &str) -> rbx_dom::Ref {
    dom.root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
        .unwrap_or_else(|| panic!("{class}"))
}

/// A bare place with `server` as `ServerScriptService.Server`.
fn place(server: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let sss = service(&dom, "ServerScriptService");
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(server.into()));
    dom.take_changes();
    dom
}

/// [`place`] with `client` as a LocalScript in StarterPlayerScripts.
fn place_with(server: &str, client: &str) -> WeakDom {
    let mut dom = place(server);
    let starter = service(&dom, "StarterPlayer");
    let found = dom.get(starter).and_then(|s| {
        s.children().iter().copied().find(|c| {
            dom.get(*c)
                .is_some_and(|i| i.class() == "StarterPlayerScripts")
        })
    });
    let scripts = found.unwrap_or_else(|| {
        dom.new_instance(
            "StarterPlayerScripts",
            "StarterPlayerScripts",
            Some(starter),
        )
    });
    let local = dom.new_instance("LocalScript", "Client", Some(scripts));
    let _ = dom.set_property(local, "Source", Variant::String(client.into()));
    dom.take_changes();
    dom
}

/// The first `class` under `root`, depth first.
fn find(dom: &WeakDom, root: rbx_dom::Ref, class: &str) -> Option<rbx_dom::Ref> {
    dom.get(root)?.children().iter().find_map(|&c| {
        if dom.get(c)?.class() == class {
            Some(c)
        } else {
            find(dom, c, class)
        }
    })
}

fn lines(session: &mut Session) -> Vec<String> {
    session
        .take_output()
        .into_iter()
        .flat_map(|(_, o)| o.lines().to_vec())
        .collect()
}

/// Builds `workspace.NPCs` (noob rigs cloned from `ReplicatedStorage.Template`) and `workspace.Cars` (welded bodies
/// on hinged wheels with a seat) from Luau.
const CROWD: &str = r#"
local npcs = Instance.new("Folder")
npcs.Name = "NPCs"
npcs.Parent = workspace
for i = 1, NPCS do
	local rig = game:GetService("ReplicatedStorage").Template:Clone()
	rig.Name = "NPC" .. i
	rig:PivotTo(CFrame.new((i % 8) * 6, 5, 40 + math.floor(i / 8) * 6))
	rig.Parent = npcs
end
local cars = Instance.new("Folder")
cars.Name = "Cars"
cars.Parent = workspace
for i = 1, CARS do
	local car = Instance.new("Model")
	car.Name = "Car" .. i
	local x, z = -60 - (i % 4) * 14, (i // 4) * 10
	local body = Instance.new("Part")
	body.Name = "Body"
	body.Size = Vector3.new(6, 1, 10)
	body.CFrame = CFrame.new(x, 3, z)
	body.Parent = car
	car.PrimaryPart = body
	local seat = Instance.new("VehicleSeat")
	seat.Size = Vector3.new(2, 1, 2)
	seat.CFrame = CFrame.new(x, 4, z)
	seat.Parent = car
	local weld = Instance.new("WeldConstraint")
	weld.Part0, weld.Part1 = body, seat
	weld.Parent = seat
	for k = 1, 12 do
		local trim = Instance.new("Part")
		trim.Size = Vector3.new(1, 1, 1)
		trim.CFrame = CFrame.new(x - 2.5 + (k % 6), 4, z - 4 + (k // 6) * 8)
		trim.Parent = car
		local w = Instance.new("WeldConstraint")
		w.Part0, w.Part1 = body, trim
		w.Parent = trim
	end
	for _, c in { Vector3.new(-3.5, -1, -4), Vector3.new(3.5, -1, -4), Vector3.new(-3.5, -1, 4), Vector3.new(3.5, -1, 4) } do
		local wheel = Instance.new("Part")
		wheel.Shape = Enum.PartType.Cylinder
		wheel.Size = Vector3.new(1, 2, 2)
		wheel.CFrame = body.CFrame * CFrame.new(c)
		wheel.Parent = car
		local a0 = Instance.new("Attachment")
		a0.Position = c
		a0.Parent = body
		local a1 = Instance.new("Attachment")
		a1.Parent = wheel
		local hinge = Instance.new("HingeConstraint")
		hinge.Attachment0, hinge.Attachment1 = a0, a1
		hinge.Parent = wheel
		local spring = Instance.new("SpringConstraint")
		spring.Attachment0, spring.Attachment1 = a0, a1
		spring.Parent = wheel
	end
	car.Parent = cars
end
"#;

fn crowd(npcs: usize, cars: usize, then: &str) -> WeakDom {
    let source = CROWD
        .replace("NPCS", &npcs.to_string())
        .replace("CARS", &cars.to_string());
    let mut dom = place(&format!("{source}\n{then}"));
    let storage = service(&dom, "ReplicatedStorage");
    rbx_sim::character::noob(&mut dom, "Template", Some(storage));
    dom.take_changes();
    dom
}

/// Bug 1: the server moving whole folders of rigs and cars into
/// ServerStorage mid-play takes them out of both worlds; nothing panics.
#[test]
fn reparenting_big_folders_out_of_workspace() {
    let dom = crowd(
        24,
        12,
        r#"
task.wait(2)
workspace.NPCs.Parent = game:GetService("ServerStorage")
task.wait(0.5)
workspace.Cars.Parent = game:GetService("ServerStorage")
task.wait(0.5)
print("moved", workspace:FindFirstChild("NPCs") == nil, workspace:FindFirstChild("Cars") == nil)
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(4.0);
    let out = lines(&mut session);
    assert!(out.iter().any(|l| l == "moved true true"), "{out:#?}");
    let client = session.clients[0].sim.dom();
    let workspace = service(&client, "Workspace");
    let names: Vec<String> = client
        .get(workspace)
        .unwrap()
        .children()
        .iter()
        .filter_map(|c| client.get(*c).map(|i| i.name().to_string()))
        .collect();
    assert!(
        !names.iter().any(|n| n == "NPCs" || n == "Cars"),
        "{names:?}"
    );
}

/// Bug 3: the server seating a player's character (`Seat:Sit`) holds: the
/// client's own reports from before the seat reached it don't undo it, and
/// the client's humanoid goes Seated as in Roblox.
#[test]
fn a_server_sit_holds_on_a_client_character() {
    let dom = place(
        r#"
local seat = Instance.new("Seat")
seat.Anchored = true
seat.Size = Vector3.new(2, 1, 2)
seat.CFrame = CFrame.new(12, 1, 12)
seat.Parent = workspace
game:GetService("Players").PlayerAdded:Connect(function(player)
	local char = player.CharacterAdded:Wait()
	local hum = char:WaitForChild("Humanoid")
	task.wait(2)
	seat:Sit(hum)
	for _, t in { 0.05, 0.5, 2 } do
		task.wait(t)
		print("occupant", seat.Occupant == hum, hum.Sit)
	end
end)
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    // A little latency, as any real link has: the client's reports from
    // before the seat reached it are still on their way.
    let way = rbx_sim::link::Way {
        latency: 0.03,
        jitter: 0.0,
        loss: 0.0,
    };
    session.set_network(rbx_sim::link::Network { down: way, up: way });
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(5.5);
    let out = lines(&mut session);
    let held: Vec<&String> = out.iter().filter(|l| l.starts_with("occupant")).collect();
    assert_eq!(held, ["occupant true true"; 3], "{out:#?}");
    let client = session.clients[0].sim.dom();
    let humanoid = find(&client, service(&client, "Workspace"), "Humanoid").expect("a humanoid");
    assert_eq!(
        client.get(humanoid).unwrap().properties().get("Sit"),
        Some(&Variant::Bool(true))
    );
}

/// Floors a sidewalk can be: each variant's parts, built at `x` with
/// their top at `y`, and the NPC stood on top.
const FLOORS: &str = r#"
local function part(props)
	local p = Instance.new(props.class or "Part")
	p.Anchored = true
	for k, v in props do
		if k ~= "class" then
			p[k] = v
		end
	end
	p.Parent = workspace
	return p
end
local variants = {
	plain = function(x, y) part({ Size = Vector3.new(12, 1, 12), CFrame = CFrame.new(x, y - 0.5, 0) }) end,
	thin = function(x, y) part({ Size = Vector3.new(12, 0.05, 12), CFrame = CFrame.new(x, y - 0.025, 0) }) end,
	long = function(x, y) part({ Size = Vector3.new(12, 1, 2048), CFrame = CFrame.new(x, y - 0.5, 0) }) end,
	far = function(x, y) part({ Size = Vector3.new(12, 1, 12), CFrame = CFrame.new(x, y - 0.5, 9000) }) end,
	seam = function(x, y)
		part({ Size = Vector3.new(12, 1, 6), CFrame = CFrame.new(x, y - 0.5, -3) })
		part({ Size = Vector3.new(12, 1, 6), CFrame = CFrame.new(x, y - 0.5, 3) })
	end,
	step = function(x, y)
		part({ Size = Vector3.new(12, 1, 6), CFrame = CFrame.new(x, y - 0.5, -3) })
		part({ Size = Vector3.new(12, 1, 6), CFrame = CFrame.new(x, y - 0.55, 3) })
	end,
	turned = function(x, y) part({ Size = Vector3.new(12, 1, 12), CFrame = CFrame.new(x, y - 0.5, 0) * CFrame.Angles(0, math.rad(90), 0) }) end,
	flipped = function(x, y) part({ Size = Vector3.new(12, 1, 12), CFrame = CFrame.new(x, y - 0.5, 0) * CFrame.Angles(math.pi, 0, 0) }) end,
	upright = function(x, y) part({ Size = Vector3.new(1, 12, 12), CFrame = CFrame.new(x, y - 0.5, 0) * CFrame.Angles(0, 0, math.rad(90)) }) end,
	tilted = function(x, y) part({ Size = Vector3.new(12, 1, 12), CFrame = CFrame.new(x, y - 0.5, 0) * CFrame.Angles(math.rad(0.5), 0, 0) }) end,
	mesh = function(x, y) part({ class = "MeshPart", Size = Vector3.new(12, 1, 12), CFrame = CFrame.new(x, y - 0.5, 0) }) end,
	noquery = function(x, y) part({ Size = Vector3.new(12, 1, 12), CFrame = CFrame.new(x, y - 0.5, 0), CanQuery = false }) end,
	wedge = function(x, y) part({ class = "WedgePart", Size = Vector3.new(12, 1, 12), CFrame = CFrame.new(x, y - 1.5, 0) * CFrame.Angles(0, 0, 0) }) part({ Size = Vector3.new(12, 1, 12), CFrame = CFrame.new(x, y - 0.5, 0) }) end,
	textured = function(x, y)
		local p = part({ Size = Vector3.new(12, 1, 12), CFrame = CFrame.new(x, y - 0.5, 0), Material = Enum.Material.Concrete })
		Instance.new("Texture", p).Face = Enum.NormalId.Top
	end,
}
local order = {}
for name in variants do
	table.insert(order, name)
end
table.sort(order)
local counts = {}
if PLAYER then
	local player = game:GetService("Players").PlayerAdded:Wait()
	local char = player.Character or player.CharacterAdded:Wait()
	local hum = char:WaitForChild("Humanoid")
	task.wait(1)
	local current
	hum.StateChanged:Connect(function(_, new)
		if current then
			counts[current] += 1
		end
	end)
	for i, name in order do
		local x, y = i * 60, 20
		variants[name](x, y)
		char:PivotTo(CFrame.new(x, y + 3, name == "far" and 9000 or 0))
		task.wait(1.5)
		counts[name] = 0
		current = name
		task.wait(2)
		current = nil
		print(name, counts[name], hum:GetState().Name, math.floor(char.HumanoidRootPart.Position.Y * 100 + 0.5) / 100)
	end
	return
end
for i, name in order do
	local x, y = i * 60, 20
	variants[name](x, y)
	local rig = game:GetService("ReplicatedStorage").Template:Clone()
	rig.Name = name
	rig:PivotTo(CFrame.new(x, y + 3, name == "far" and 9000 or 0))
	rig.Parent = workspace
	counts[name] = 0
	local hum = rig:FindFirstChildOfClass("Humanoid")
	task.delay(2, function()
		hum.StateChanged:Connect(function(_, new)
			counts[name] += 1
		end)
	end)
end
task.wait(6)
for _, name in order do
	local rig = workspace[name]
	print(name, counts[name], rig.Humanoid:GetState().Name, math.floor(rig.HumanoidRootPart.Position.Y * 100 + 0.5) / 100)
end
"#;

/// What [`FLOORS`] printed about a floor with any state change on it. Without
/// Roblox's own assets at hand the output also says an animation didn't load.
fn flickers(out: &[String]) -> Vec<&String> {
    out.iter()
        .filter(|l| !l.starts_with("Failed to load animation"))
        .filter(|l| l.split(' ').nth(1).is_some_and(|n| n != "0"))
        .collect()
}

/// Bug 8: a character standing still on a flat anchored floor stays
/// Running, whatever the floor: no Freefall and Landed back and forth.
#[test]
fn standing_still_stays_running_on_any_floor() {
    let mut dom = place(&FLOORS.replace("PLAYER", "false"));
    let storage = service(&dom, "ReplicatedStorage");
    rbx_sim::character::noob(&mut dom, "Template", Some(storage));
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.run_for(7.0);
    let out = lines(&mut session);
    println!("{out:#?}");
    assert!(flickers(&out).is_empty(), "{out:#?}");
}

/// Bug 8, a player's own character, which its client simulates.
#[test]
fn a_player_standing_still_stays_running_on_any_floor() {
    let mut dom = place(&FLOORS.replace("PLAYER", "true"));
    let storage = service(&dom, "ReplicatedStorage");
    rbx_sim::character::noob(&mut dom, "Template", Some(storage));
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(55.0);
    let out = lines(&mut session);
    println!("{out:#?}");
    assert!(flickers(&out).is_empty(), "{out:#?}");
}

/// Bug 4: a prompt on an NPC's root, two studs away, held for 1.7 s with a
/// 1.2 s `HoldDuration`: shown once (the NPC's own torso, around its root,
/// doesn't hide it), triggered once, and its default card has a size and
/// sits in CoreGui, not the game's PlayerGui.
#[test]
fn holding_an_npcs_prompt_triggers_it() {
    let mut dom = place_with(
        r#"
local Players = game:GetService("Players")
local player = Players.PlayerAdded:Wait()
local char = player.Character or player.CharacterAdded:Wait()
local root = char:WaitForChild("HumanoidRootPart")
task.wait(0.5)
local npc = game:GetService("ReplicatedStorage").Template:Clone()
npc.Name = "Vendor"
npc:PivotTo(root.CFrame * CFrame.new(0, 0, -3) * CFrame.Angles(0, math.pi, 0))
local prompt = Instance.new("ProximityPrompt")
prompt.HoldDuration = 1.2
prompt.ActionText = "Talk"
prompt.Parent = npc.HumanoidRootPart
npc.Parent = workspace
prompt.Triggered:Connect(function(who) print("triggered", who.Name) end)
"#,
        r#"
local pps = game:GetService("ProximityPromptService")
pps.PromptShown:Connect(function(p)
	print("shown")
	task.wait(0.1)
	print("in PlayerGui", game.Players.LocalPlayer.PlayerGui:FindFirstChild("ProximityPrompts") ~= nil)
end)
pps.PromptHidden:Connect(function() print("hidden") end)
pps.PromptButtonHoldEnded:Connect(function() print("hold ended") end)
"#,
    );
    let storage = service(&dom, "ReplicatedStorage");
    rbx_sim::character::noob(&mut dom, "Template", Some(storage));
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(3.0);
    let key = |down| rbx_sim::Input::Key {
        code: "E".into(),
        down,
    };
    session.input(0, key(true));
    session.run_for(1.7);
    session.input(0, key(false));
    session.run_for(0.5);
    let out = lines(&mut session);
    let count = |line: &str| out.iter().filter(|l| *l == line).count();
    assert_eq!(count("shown"), 1, "{out:#?}");
    assert_eq!(count("hidden"), 0, "{out:#?}");
    assert_eq!(count("in PlayerGui false"), 1, "{out:#?}");
    assert_eq!(count("triggered Player1"), 1, "{out:#?}");
    // The card is in CoreGui, as Roblox keeps it: out of the game's reach.
    let client = session.sim(rbx_sim::Peer::Client(0)).expect("a client");
    let dom = client.dom();
    let core = service(&dom, "CoreGui");
    let card = find(&dom, core, "BillboardGui")
        .and_then(|r| dom.get(r))
        .expect("the prompt's card");
    assert!(
        matches!(card.properties().get("Size"), Some(Variant::UDim2(s)) if s.x.offset > 0 && s.y.offset == 72),
        "{:?}",
        card.properties().get("Size")
    );
}

/// A Frame with `AutomaticSize` Y holding a Frame that is also `AutomaticSize`
/// Y with a `UIListLayout`: the inner one grows with its items, and the outer
/// one grows with it, as in Roblox.
#[test]
fn a_nested_automatic_size_grows_its_parent_too() {
    let dom = place_with(
        "",
        r#"
local gui = Instance.new("ScreenGui")
local outer = Instance.new("Frame")
outer.Size = UDim2.fromOffset(200, 0)
outer.AutomaticSize = Enum.AutomaticSize.Y
outer.Parent = gui
local inner = Instance.new("Frame")
inner.Size = UDim2.new(1, 0, 0, 0)
inner.AutomaticSize = Enum.AutomaticSize.Y
inner.Parent = outer
Instance.new("UIListLayout").Parent = inner
for i = 1, 3 do
	local item = Instance.new("Frame")
	item.Size = UDim2.new(1, 0, 0, 30)
	item.Parent = inner
end
gui.Parent = game.Players.LocalPlayer.PlayerGui
task.wait(0.2)
print("sizes", inner.AbsoluteSize.Y, outer.AbsoluteSize.Y)
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(2.0);
    let out = lines(&mut session);
    assert!(out.iter().any(|l| l == "sizes 90 90"), "{out:#?}");
}

/// `Lighting:GetSunDirection()` answers a Vector3 on both sides: noon at the
/// tropic is straight up, 6:00 is due +X. The moon's has X and Y turned round
/// and Z kept.
#[test]
fn the_sun_direction_is_a_vector_on_the_client_and_the_server() {
    let probe = r#"
local L = game:GetService("Lighting")
L.GeographicLatitude = 23.5
L.ClockTime = 12
local noon = L:GetSunDirection()
L.ClockTime = 6
local dawn = L:GetSunDirection()
print(SIDE, typeof(noon), math.round(noon.Y * 100), math.round(dawn.X * 100))
L.GeographicLatitude = 0
L.ClockTime = 0
local moon = L:GetMoonDirection()
print(SIDE, "moon", math.round(moon.Y * 100), math.round(moon.Z * 100))
"#;
    let dom = place_with(
        &probe.replace("SIDE", "'server'"),
        &probe.replace("SIDE", "'client'"),
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(1.0);
    let out = lines(&mut session);
    for side in ["server", "client"] {
        for line in ["Vector3 100 100", "moon 92 -40"] {
            assert!(out.contains(&format!("{side} {line}")), "{out:#?}");
        }
    }
}

/// Code run from outside the game (MCP's execute_luau, the Command Bar
/// during play) shares the game's `_G` and module cache, as Studio's
/// command bar does: a module it requires is the game's very table.
#[test]
fn outside_code_shares_the_games_g_and_modules() {
    let mut dom = place(
        r#"
local M = require(game.ReplicatedStorage.Tuning)
_G.owner = "game"
while not (M.tune == 5 and _G.seen) do
	task.wait(0.05)
end
print("shared")
"#,
    );
    let storage = service(&dom, "ReplicatedStorage");
    let module = dom.new_instance("ModuleScript", "Tuning", Some(storage));
    let _ = dom.set_property(
        module,
        "Source",
        Variant::String("return { tune = 1 }".into()),
    );
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.run_for(0.5);
    let sim = session.sim(rbx_sim::Peer::Server).expect("a server");
    let reported = sim.vm().start_reported(
        "local M = require(game.ReplicatedStorage.Tuning) M.tune = 5 _G.seen = true return _G.owner",
        "return function(v) return tostring(v) end",
    );
    session.run_for(0.5);
    let answer = reported.borrow().clone();
    assert_eq!(answer, Some(Ok("game".to_owned())));
    let out = lines(&mut session);
    assert!(out.iter().any(|l| l == "shared"), "{out:#?}");
}

/// Two 8.5 stud boxes whose corners touch leave no gap at all between them:
/// a path from one side of that corner to the other goes around the boxes
/// (or fails), never through the corner.
#[test]
fn a_path_never_squeezes_through_two_touching_corners() {
    let dom = place(
        r#"
local floor = Instance.new("Part")
floor.Anchored = true
floor.Size = Vector3.new(120, 1, 120)
floor.Position = Vector3.new(0, -0.5, 0)
floor.Parent = workspace
local corners = { Vector3.new(0, 0, 0), Vector3.new(0.3, 0, 0.6), Vector3.new(0.5, 0, 0.5), Vector3.new(964.37, 0, -224.81), Vector3.new(-0.21, 0, 0.77) }
for _, c in corners do
	local boxes = {}
	for _, at in { Vector3.new(-4.25, 4.25, -4.25), Vector3.new(4.25, 4.25, 4.25) } do
		local box = Instance.new("Part")
		box.Anchored = true
		box.Size = Vector3.new(8.5, 8.5, 8.5)
		box.Position = c + at
		box.Parent = workspace
		table.insert(boxes, box)
	end
	floor.Position = c + Vector3.new(0, -0.5, 0)
	local path = game:GetService("PathfindingService"):CreatePath({ AgentRadius = 2, AgentCanJump = false })
	path:ComputeAsync(c + Vector3.new(-6, 0, 6), c + Vector3.new(6, 0, -6))
	local through = false
	for _, w in path:GetWaypoints() do
		local p = w.Position - c
		if math.abs(p.X) < 1.5 and math.abs(p.Z) < 1.5 then
			through = true
		end
	end
	print("path", path.Status.Name, through)
	for _, box in boxes do
		box:Destroy()
	end
end
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.run_for(2.0);
    let out = lines(&mut session);
    let paths: Vec<&String> = out.iter().filter(|l| l.starts_with("path ")).collect();
    assert_eq!(paths.len(), 5, "{out:#?}");
    assert!(paths.iter().all(|l| l.ends_with(" false")), "{out:#?}");
}

/// Escape reaches the game as Roblox delivers it while its menu takes the
/// key: `InputBegan` fires, with gameProcessedEvent true.
#[test]
fn escape_reaches_the_game_processed() {
    let dom = place_with(
        "",
        r#"
game:GetService("UserInputService").InputBegan:Connect(function(input, processed)
	if input.KeyCode == Enum.KeyCode.Escape then
		print("escape", processed)
	end
end)
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(1.0);
    for down in [true, false] {
        session.input(
            0,
            rbx_sim::Input::Key {
                code: "Escape".into(),
                down,
            },
        );
    }
    session.run_for(0.5);
    let out = lines(&mut session);
    assert!(out.iter().any(|l| l == "escape true"), "{out:#?}");
}

/// A frame's `CurrentCamera` pose rides on the frame itself, as the hidden
/// `CameraCFrame`/`CameraFieldOfView`: a preview camera a script never
/// parents (or keeps in `Workspace`) is still what the frame looks through,
/// and every later move of it reaches the frame.
#[test]
fn a_viewport_frame_carries_its_cameras_pose() {
    let dom = place_with(
        "",
        r#"
local gui = Instance.new("ScreenGui")
for _, name in { "Loose", "InWorkspace" } do
	local vf = Instance.new("ViewportFrame")
	vf.Name = name
	vf.Parent = gui
	local cam = Instance.new("Camera")
	if name == "InWorkspace" then cam.Parent = workspace end
	vf.CurrentCamera = cam
	cam.FieldOfView = 30
	cam.CFrame = CFrame.new(0, 4, -14)
end
gui.Parent = game.Players.LocalPlayer.PlayerGui
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(1.0);
    let sim = session.sim(rbx_sim::Peer::Client(0)).expect("the client");
    let dom = sim.dom();
    for name in ["Loose", "InWorkspace"] {
        let mut stack = dom.root_refs().to_vec();
        let frame = std::iter::from_fn(|| {
            let at = stack.pop()?;
            let instance = dom.get(at)?;
            stack.extend(instance.children());
            Some(instance)
        })
        .find(|i| i.class() == "ViewportFrame" && i.name() == name)
        .unwrap_or_else(|| panic!("{name}"));
        let properties = frame.properties();
        match properties.get("CameraCFrame") {
            Some(Variant::CFrame(cframe)) => assert_eq!(
                [cframe.position.x, cframe.position.y, cframe.position.z],
                [0.0, 4.0, -14.0],
                "{name}"
            ),
            other => panic!("{name}: {other:?}"),
        }
        match properties.get("CameraFieldOfView") {
            Some(Variant::Float32(fov)) => assert!((fov - 30f32.to_radians()).abs() < 1e-5),
            other => panic!("{name}: {other:?}"),
        }
    }
}
