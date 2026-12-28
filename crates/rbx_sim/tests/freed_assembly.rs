//! A welded vehicle scripts drive anchored, then let go: nothing jumps.

mod common;

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session};

fn add_script(dom: &mut WeakDom, class: &str, service: &str, source: &str) {
    let service = *dom
        .root_refs()
        .iter()
        .find(|r| dom.get(**r).is_some_and(|i| i.class() == service))
        .expect("the service");
    let script = dom.new_instance(class, class, Some(service));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
}

/// What a one-player session of `server` and `client` prints until "done".
fn play(server: &str, client: &str) -> Vec<String> {
    let mut dom = conformance::bare_place();
    let server = format!("{CAR}{server}\nprint('done')");
    add_script(&mut dom, "Script", "ServerScriptService", &server);
    add_script(&mut dom, "LocalScript", "ReplicatedFirst", client);
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    let mut lines = Vec::new();
    while session.time() < 30.0 && !lines.iter().any(|l| l == "done") {
        session.step();
        for (_, output) in session.take_output() {
            let shown = output.lines().iter();
            lines.extend(shown.filter(|l| !common::animation_warning(l)).cloned());
        }
    }
    assert_eq!(lines.pop().as_deref(), Some("done"), "{lines:#?}");
    lines
}

const CAR: &str = r#"
local Run = game:GetService("RunService")
local player = game:GetService("Players").PlayerAdded:Wait()
task.wait(1)
local lane = 0
local function weld(root, p, class)
	local w = Instance.new(class or "WeldConstraint")
	if class then w.C0 = root.CFrame:ToObjectSpace(p.CFrame) end
	w.Part0, w.Part1, w.Parent = root, p, p
end
local function car(held)
	lane += 60
	local m = Instance.new("Model")
	m.Name = "Car"
	local parts, offs = {}, {}
	for i, spec in { { "Root", "Part", nil, 0, 0 }, { "Hood", "Part", nil, 1.5, -4 }, { "Seat", "Seat", nil, 1.5, 0 }, { "Left", "Part", "Motor6D", -1, 3 }, { "Right", "Part", "Weld", -1, 4 } } do
		local p = Instance.new(spec[2])
		p.Name, p.Size = spec[1], if i == 1 then Vector3.new(6, 2, 12) else Vector3.new(2, 1, 2)
		p.CFrame = CFrame.new(0, 300, lane) * CFrame.new(0, spec[4], spec[5]) * CFrame.Angles(0, i - 1, 0)
		p.Anchored, p.Parent = i == 1 or held, m
		parts[i], offs[i] = p, CFrame.new(0, 300, lane):ToObjectSpace(p.CFrame)
		if i > 1 then weld(parts[1], p, spec[3]) end
	end
	m.PrimaryPart, m.Parent = parts[1], workspace
	return m, parts, offs
end
-- where a part is off from its place on the root, and the root (sideways) from `to`
local function off(parts, offs, to)
	local away = ((parts[1].Position - to.Position) * Vector3.new(1, 0, 1)).Magnitude
	local line = if away > 0.05 then string.format("Root %.1f ", away) else ""
	for i, p in parts do
		local d = (parts[1].CFrame:PointToObjectSpace(p.Position) - offs[i].Position).Magnitude
		if d > 0.05 then line ..= string.format("%s %.1f ", p.Name, d) end
	end
	return if line == "" then "together" else line
end
"#;

/// Driven a few hundred studs, its anchoring or its parts change and it
/// moves once more before the next step, and then it's let go. What a
/// script had just let go or welded on stayed behind, and the weld kept it
/// there.
#[test]
fn what_was_just_let_go_or_welded_on_comes_along() {
    let lines = play(
        r#"
workspace.Gravity = 0
for _, held in { true, false } do
	for _, change in { "nothing", "let go", "all let go", "weld", "weld to a piece", "loose weld", "loose both", "hold" } do
		for _, how in { "CFrame", "PivotTo", "BulkMoveTo" } do
			local m, parts, offs = car(held)
			local root = parts[1]
			local to = root.CFrame
			local function move(way)
				if way == "CFrame" then root.CFrame = to
				elseif way == "PivotTo" then m:PivotTo(to)
				else workspace:BulkMoveTo({ root }, { to }, Enum.BulkMoveMode.FireCFrameChanged) end
			end
			local loose
			if string.find(change, "loose") then
				loose = Instance.new("Part")
				loose.CFrame, loose.Parent = to * CFrame.new(400, 40, 0), workspace
			end
			task.wait()
			for i = 1, 10 do
				to *= CFrame.new(40, 0, 0) * CFrame.Angles(0, 0.02, 0)
				move("PivotTo")
				task.wait()
			end
			if change == "loose both" then
				for _, p in parts do p.Anchored = false end
				task.wait()
			end
			if change == "let go" then for i = 2, #parts do parts[i].Anchored = false end
			elseif change == "all let go" then for _, p in parts do p.Anchored = false end
			elseif change == "hold" then for _, p in parts do p.Anchored = true end
			elseif change ~= "nothing" then
				local p = loose or Instance.new("Part")
				p.Name, p.CFrame, p.Parent = "New", to * CFrame.new(0, 4, 0), m
				table.insert(parts, p)
				table.insert(offs, CFrame.new(0, 4, 0))
				weld(if change == "weld to a piece" and not held then parts[2] else root, p)
			end
			to *= CFrame.new(50, 0, 0)
			move(how)
			task.wait()
			local moved = off(parts, offs, to)
			for i = #parts, 1, -1 do parts[i].Anchored = false end
			Run.PostSimulation:Wait()
			local freed = off(parts, offs, to)
			task.wait(0.1)
			local line = `{held} {change} {how}: {moved}`
			if freed ~= "together" or off(parts, offs, to) ~= "together" then line ..= ` then {freed}, {off(parts, offs, to)}` end
			-- anchored parts stay where they are when the root moves alone,
			-- and their welds take them back once they're let go
			local stays = how ~= "PivotTo" and (change == "hold" or held and (change == "nothing" or string.find(change, "weld") ~= nil))
			local expected = "together"
			if stays then expected = "Hood 50.0 Seat 50.0 Left 50.0 Right 50.0 " end
			if line ~= `{held} {change} {how}: {expected}` then print(line) end
			m:Destroy()
		end
	end
end
"#,
        "",
    );
    assert!(lines.is_empty(), "{lines:#?}");
}

/// Where a part welded 3 studs above another is to it, a step after each,
/// as Studio has it for every kind of weld: one let go is back where its
/// weld holds it, however far apart they were moved while anchored.
#[test]
fn a_part_let_go_is_back_on_its_weld() {
    let lines = play(
        r#"
workspace.Gravity = 0
local function rig(class, held)
	lane += 60
	local a, b = Instance.new("Part"), Instance.new("Part")
	a.Size, a.CFrame, a.Anchored, a.Parent = Vector3.new(6, 2, 12), CFrame.new(0, 300, lane), true, workspace
	b.CFrame, b.Anchored, b.Parent = CFrame.new(0, 303, lane), held, workspace
	local w = Instance.new(class)
	if class ~= "WeldConstraint" then w.C0 = CFrame.new(0, 3, 0) end
	w.Part0, w.Part1, w.Parent = a, b, a
	task.wait(0.1)
	return a, b
end
for _, class in { "WeldConstraint", "Weld", "Motor6D" } do
	local function at(a, b)
		Run.PostSimulation:Wait()
		task.wait()
		local v = a.CFrame:PointToObjectSpace(b.Position)
		return string.format("%.0f,%.0f,%.0f at %.0f", v.X, v.Y, v.Z, a.Position.X)
	end
	local by = Vector3.new(50, 0, 0)
	local a, b = rig(class, true)
	b.Anchored = false
	a.CFrame += by
	local freed = at(a, b)
	a, b = rig(class, true)
	a.CFrame += by
	local held = at(a, b)
	b.Anchored = false
	local back = at(a, b)
	a.CFrame += by
	local after = at(a, b)
	a, b = rig(class, true)
	a.CFrame += by
	b.Anchored = false
	a.CFrame += by
	local between = at(a, b)
	a, b = rig(class, false)
	a.CFrame += by
	print(class, freed, held, back, after, between, at(a, b))
end
"#,
        "",
    );
    let at = "0,3,0 at 50 -50,3,0 at 50 0,3,0 at 50 0,3,0 at 100 0,3,0 at 100 0,3,0 at 50";
    let want = ["WeldConstraint", "Weld", "Motor6D"].map(|class| format!("{class} {at}"));
    assert_eq!(lines, want);
}

/// The server moves a `SeatWeld` while the player's own script holds the
/// character anchored: the character shifts on the seat. On the client the
/// car was pulled to the character, and once it was the player's to
/// simulate it stood there for everybody.
#[test]
fn a_held_rider_doesnt_pull_the_car() {
    let lines = play(
        r#"
local character = player.Character
local m, parts, offs = car(false)
local floor = Instance.new("Part")
floor.Anchored, floor.Size, floor.CFrame, floor.Parent = true, Vector3.new(100, 1, 50), parts[1].CFrame * CFrame.new(0, -2.01, 0), workspace
local to = parts[1].CFrame
character:PivotTo(to * CFrame.new(-5, 3, 0))
task.wait(0.3)
player:SetAttribute("Hold", true)
task.wait(0.2)
parts[1].Anchored = false
m.Seat:Sit(character.Humanoid)
task.wait(0.1)
local seatWeld = m.Seat.SeatWeld
seatWeld.C0 = CFrame.new(0.3, 1.5, -0.6) * seatWeld.C1
task.wait(0.2)
player:SetAttribute("Hold", nil)
task.wait(0.4)
local sits = (m.Seat.CFrame:PointToObjectSpace(character.HumanoidRootPart.Position) - Vector3.new(0.3, 1.5, -0.6)).Magnitude
print((parts[1].Position - to.Position).Magnitude < 0.3, sits < 0.05, parts[1]:GetNetworkOwner() == player)
"#,
        r#"
local player = game:GetService("Players").LocalPlayer
player:GetAttributeChangedSignal("Hold"):Connect(function()
	player.Character.HumanoidRootPart.Anchored = player:GetAttribute("Hold") == true
end)
"#,
    );
    assert_eq!(lines, ["true true true"]);
}
