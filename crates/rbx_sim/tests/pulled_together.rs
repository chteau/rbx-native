//! A `Weld` or another such joint pulls its two parts together, as
//! measured in Studio.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session};

fn service(dom: &WeakDom, class: &str) -> rbx_dom::Ref {
    let mut roots = dom.root_refs().iter().copied();
    roots
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
        .unwrap_or_else(|| panic!("{class}"))
}

fn place(server: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let sss = service(&dom, "ServerScriptService");
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(server.into()));
    dom.take_changes();
    dom
}

fn lines(session: &mut Session) -> Vec<String> {
    let output = session.take_output().into_iter();
    output
        .flat_map(|(_, o)| o.lines().to_vec())
        // A character's clips can't be fetched on every machine.
        .filter(|l| !l.starts_with("Failed to load animation"))
        .collect()
}

/// The server moving a seated character by its `SeatWeld` moves it for the
/// player sitting there too, whose client simulates it: the height of the
/// root over the seat, before and after.
#[test]
fn a_seat_weld_moved_on_the_server_moves_the_player() {
    for anchored in ["true", "false"] {
        let dom = place(
            &r#"
local seat = Instance.new("VehicleSeat")
seat.Anchored = ANCHORED
seat.Size = Vector3.new(2, 1, 2)
seat.CFrame = CFrame.new(12, 3, 12)
seat.Parent = workspace
local function say(when, hum)
	local at = seat.CFrame:PointToObjectSpace(hum.Parent.HumanoidRootPart.Position)
	print(when, string.format("%.2f", at.Y))
end
game:GetService("Players").PlayerAdded:Connect(function(player)
	local hum = player.CharacterAdded:Wait():WaitForChild("Humanoid")
	task.wait(2)
	seat:Sit(hum)
	task.wait(1)
	say("sat", hum)
	seat.SeatWeld.C0 *= CFrame.new(0, 0, 0.8)
	task.wait(1)
	say("moved", hum)
end)
"#
            .replace("ANCHORED", anchored),
        );
        let mut session = Session::new(dom).expect("the place runs");
        session.start();
        session.join("Player1", 1, None).expect("joins");
        session.run_for(6.0);
        let out = lines(&mut session);
        assert_eq!(out, ["sat 1.00", "moved 1.80"], "anchored: {anchored}");
        let client = session.clients[0].sim.dom();
        let height = |name: &str| {
            let mut stack = vec![service(&client, "Workspace")];
            while let Some(r) = stack.pop() {
                let i = client.get(r).unwrap();
                if let (true, Some(Variant::CFrame(at))) =
                    (i.name() == name, i.properties().get("CFrame"))
                {
                    return at.position.y;
                }
                stack.extend(i.children());
            }
            panic!("no {name}")
        };
        let over = height("HumanoidRootPart") - height("VehicleSeat");
        assert!((over - 1.8).abs() < 0.02, "on the client: {over}");
    }
}

/// Studio's answers, `a` then `b`, each as how far it is from where `a` was
/// made: 10 studs apart, `b` held 2 over `a`.
#[test]
fn a_joint_pulls_its_parts_together() {
    let dom = place(
        r#"
workspace.Gravity = 0
local x = 0
local big = Vector3.new(8, 8, 8)
local function part(dx, size, anchored, parent)
	local p = Instance.new("Part")
	p.Anchored = anchored or false
	p.CanCollide = false
	p.Size = size or Vector3.new(4, 1, 4)
	p.CFrame = CFrame.new(x + dx, 500, 60)
	p.Parent = parent or workspace
	return p
end
local function weld(a, b, class, parent)
	local w = Instance.new(class or "Weld")
	w.Part0 = a
	w.Part1 = b
	w.C0 = CFrame.new(0, 2, 0)
	w.Parent = parent or a
	return w
end
local function say(name, ...)
	task.wait(0.05)
	local line = { name .. ":" }
	for _, p in { ... } do
		table.insert(line, string.format("%d,%d", math.round(p.Position.X - x), math.round(p.Position.Y - 500)))
	end
	print(table.concat(line, " "))
end
for _, class in { "Weld", "Motor6D", "Motor", "Snap" } do
	x += 100
	local a, b = part(0, nil, true), part(10)
	weld(a, b, class)
	say(class .. " to an anchored part", a, b)
	x += 100
	a, b = part(0), part(10, nil, true)
	weld(a, b, class)
	say(class .. " to an anchored Part1", a, b)
end
x += 100
local a, b = part(0, nil, true), part(10, nil, true)
weld(a, b)
say("both anchored", a, b)
x += 100
a, b = part(0, big), part(10)
weld(a, b)
say("a bigger", a, b)
x += 100
a, b = part(0), part(10, big)
weld(a, b)
say("b bigger", a, b)
x += 100
a, b = part(0), part(10)
a.RootPriority = 5
weld(a, b)
say("a priority", a, b)
x += 100
a, b = part(0), part(10, big)
b.Massless = true
weld(a, b)
say("b massless", a, b)

x += 100
a, b = part(0, nil, true), part(10)
local w = weld(a, b)
task.wait(0.05)
w.C0 = CFrame.new(0, 3, 0)
w.C1 = CFrame.new(0, -2, 0)
say("c0 and c1", a, b)

x += 100
a, b = part(0, nil, true), part(10)
local c, d = part(20), part(30)
weld(b, c)
local held = Instance.new("WeldConstraint")
held.Part0 = c
held.Part1 = d
held.Parent = c
task.wait(0.05)
w = weld(a, b)
task.wait(0.05)
w.C0 = CFrame.new(0, 7, 0)
say("chain", a, b, c, d)
w.Part1 = c
say("chain to c", a, b, c, d)
w.Enabled = false
w.C0 = CFrame.new(0, 1, 0)
say("switched off", a, b, c, d)
w.Enabled = true
say("switched on", a, b, c, d)

x += 100
local model = Instance.new("Model")
a, b = part(0, nil, true, model), part(10, nil, false, model)
weld(a, b)
say("outside", a, b)
model.Parent = workspace
say("brought in", a, b)
x += 100
a, b = part(0, nil, true), part(10, nil, true)
weld(a, b, nil, game:GetService("ReplicatedStorage"))
say("weld elsewhere", a, b)
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.run_for(4.0);
    let want = [
        "Weld to an anchored part: 0,0 0,2",
        "Weld to an anchored Part1: 10,-2 10,0",
        "Motor6D to an anchored part: 0,0 0,2",
        "Motor6D to an anchored Part1: 10,-2 10,0",
        "Motor to an anchored part: 0,0 0,2",
        "Motor to an anchored Part1: 10,-2 10,0",
        "Snap to an anchored part: 0,0 0,2",
        "Snap to an anchored Part1: 10,-2 10,0",
        "both anchored: 0,0 10,0",
        "a bigger: 0,0 0,2",
        "b bigger: 10,-2 10,0",
        "a priority: 0,0 0,2",
        "b massless: 0,0 0,2",
        "c0 and c1: 0,0 0,5",
        "chain: 0,0 0,7 0,9 10,9",
        "chain to c: 0,0 0,5 0,7 10,7",
        "switched off: 0,0 0,5 0,7 10,7",
        "switched on: 0,0 0,-1 0,1 10,1",
        "outside: 0,0 10,0",
        "brought in: 0,0 0,2",
        "weld elsewhere: 0,0 10,0",
    ];
    assert_eq!(lines(&mut session), want);
}

/// What a new joint holds, already in its place, comes along when a part is moved in the same
/// frame, by another event, before physics knows the joint.
#[test]
fn a_joint_made_and_moved_in_one_frame_holds() {
    let dom = place(
        r#"
workspace.Gravity = 0
local function part(size, y)
	local p = Instance.new("Part")
	p.Size = size
	p.CFrame = CFrame.new(0, y, 0)
	p.Parent = workspace
	return p
end
local car, rider = part(Vector3.new(8, 2, 12), 50), part(Vector3.new(1, 1, 1), 53)
task.wait(0.5)
local RS = game:GetService("RunService")
RS.Stepped:Once(function()
	local w = Instance.new("Weld")
	w.Part0 = car
	w.Part1 = rider
	w.C0 = CFrame.new(0, 3, 0)
	w.Parent = car
end)
RS.PreSimulation:Once(function()
	car.CFrame = CFrame.new(300, 80, 0)
end)
task.wait(0.5)
local at = car.CFrame:PointToObjectSpace(rider.Position)
print(string.format("%.1f %.1f %.1f, car %.0f", at.X, at.Y, at.Z, car.Position.X))
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.run_for(2.0);
    assert_eq!(lines(&mut session), ["0.0 3.0 0.0, car 300"]);
}

/// What an assembly's moved part takes along stays with it when something
/// else is welded on before the next step.
#[test]
fn an_assembly_moved_while_another_part_is_welded_on_stays_whole() {
    let dom = place(
        r#"
workspace.Gravity = 0
local function part(size, at, parent)
	local p = Instance.new("Part")
	p.Size = size
	p.CFrame = at
	p.Parent = parent
	return p
end
local car = part(Vector3.new(8, 2, 12), CFrame.new(0, 50, 0), workspace)
local rider = part(Vector3.one, CFrame.new(0, 53, 0), workspace)
local w = Instance.new("Weld")
w.Part0 = car
w.Part1 = rider
w.C0 = CFrame.new(0, 3, 0)
w.Parent = car
task.wait(0.5)
car.CFrame = CFrame.new(300, 80, 0)
local bag = part(Vector3.one, CFrame.new(300, 82, 0), nil)
local with = Instance.new("WeldConstraint")
with.Part0 = car
with.Part1 = bag
with.Parent = bag
bag.Parent = workspace
task.wait(0.5)
for _, p in { rider, bag } do
	local at = car.CFrame:PointToObjectSpace(p.Position)
	print(string.format("%.1f %.1f %.1f, car %.0f", at.X, at.Y, at.Z, car.Position.X))
end
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.run_for(2.0);
    assert_eq!(
        lines(&mut session),
        ["0.0 3.0 0.0, car 300", "0.0 2.0 0.0, car 300"]
    );
}

/// A script that swings a weld by its `C0` every frame: the part stays
/// where `C0` says. Each pull used to double what its rotation was off by,
/// so it was at NaN within half a second.
#[test]
fn a_weld_swung_every_frame_holds() {
    let dom = place(
        r#"
local base = Instance.new("Part")
base.Anchored = true
base.CFrame = CFrame.new(20, 30, 20)
local arm = Instance.new("Part")
arm.CanCollide = false
local weld = Instance.new("Weld")
weld.Part0, weld.Part1, weld.Parent = base, arm, arm
base.Parent, arm.Parent = workspace, workspace
for i = 1, 200 do
	weld.C0 = CFrame.new(0, 1, -0.5) * CFrame.Angles(i * 0.05, 0, math.sin(i * 0.05) * 0.3)
	task.wait()
end
task.wait()
local off = (base.CFrame * weld.C0):ToObjectSpace(arm.CFrame)
print("holds", off.Position.Magnitude < 1e-3 and (off.LookVector - Vector3.new(0, 0, -1)).Magnitude < 1e-3)
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.run_for(5.0);
    assert_eq!(lines(&mut session), ["holds true"]);
}
