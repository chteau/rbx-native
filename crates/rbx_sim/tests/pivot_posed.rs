//! `PivotTo` on a model whose limbs a joint's `Transform` poses.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session, Simulation};

fn place(source: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let mut roots = dom.root_refs().iter().copied();
    let service = roots
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.name() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Test", Some(service));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    dom
}

/// The limb stays where it is seen, right after and a frame later, let go in
/// the same frame or not, and the root stands where it was put (Studio).
#[test]
fn a_pivoted_model_keeps_its_pose() {
    let dom = place(
        r#"
local Run = game:GetService("RunService")
local POSE = CFrame.Angles(math.rad(90), 0, 0)
local x = 0
for _, anchored in { false, true } do
	for _, kind in { "same", "away", "let go" } do
		x += 20
		local m = Instance.new("Model")
		local function part(n, y)
			local p = Instance.new("Part")
			p.Name, p.Size, p.CanCollide, p.CFrame, p.Parent = n, Vector3.new(1, 2, 1), false, CFrame.new(x, y, 0), m
			return p
		end
		local a, b = part("HumanoidRootPart", 30), part("Limb", 28)
		a.Anchored, m.PrimaryPart = anchored, a
		local j = Instance.new("Motor6D")
		j.Part0, j.Part1, j.C0, j.C1, j.Parent = a, b, CFrame.new(0, -1, 0), CFrame.new(0, 1, 0), a
		m.Parent = workspace
		local h = Instance.new("Humanoid") h.RequiresNeck, h.Parent = false, m
		local an = Instance.new("Animator") an.Parent = h
		local t = Instance.new("Animation") t.AnimationId = "rbxassetid://1"
		an:LoadAnimation(t)
		h:ChangeState(Enum.HumanoidStateType.Physics)
		local hold = Run.PreSimulation:Connect(function()
			j.Transform = POSE
			if not anchored then
				a.CFrame = CFrame.new(x, 30, 0)
				a.AssemblyLinearVelocity, a.AssemblyAngularVelocity = Vector3.zero, Vector3.zero
			end
		end)
		task.wait(0.3)
		Run.PostSimulation:Wait()
		local function off() return (a.CFrame:PointToObjectSpace(b.Position) - Vector3.new(0, -1, -1)).Magnitude < 0.1 end
		if kind == "let go" then hold:Disconnect() end
		local to = CFrame.new(x, 30, kind == "same" and 0 or 3)
		m:PivotTo(to)
		if kind == "let go" then j.Enabled = false end
		local now = off()
		Run.PreSimulation:Wait()
		hold:Disconnect()
		local before = off()
		m:PivotTo(to)
		Run.PostSimulation:Wait()
		print(anchored, kind, now, before, off(), (a.Position - to.Position).Magnitude < 0.2)
	end
end
print("done")
"#,
    );
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.start();
    let mut lines = Vec::new();
    while sim.time() < 10.0 && !lines.iter().any(|l: &String| l == "done") {
        sim.step();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    lines.retain(|l| !l.starts_with("Failed to load animation"));
    let mut wanted = Vec::new();
    for anchored in ["false", "true"] {
        for kind in ["same", "away", "let go"] {
            wanted.push(format!("{anchored} {kind} true true true true"));
        }
    }
    wanted.push("done".into());
    assert_eq!(lines, wanted);
}

/// A player's character, whose client simulates it, that just left a seat:
/// the server pivots it and it lands there, its limbs posed.
#[test]
fn a_character_out_of_a_seat_lands_where_it_is_pivoted() {
    let dom = place(
        r#"
local floor = Instance.new("Part")
floor.Anchored, floor.Size, floor.Position, floor.Parent = true, Vector3.new(400, 2, 400), Vector3.new(0, 99, 0), workspace
local seat = Instance.new("VehicleSeat")
seat.Anchored, seat.Size, seat.CFrame, seat.Parent = true, Vector3.new(2, 1, 2), CFrame.new(12, 103, 12), workspace
game:GetService("Players").PlayerAdded:Connect(function(player)
	local model = player.CharacterAdded:Wait()
	local hum = model:WaitForChild("Humanoid")
	local root = model:WaitForChild("HumanoidRootPart")
	task.wait(2)
	local n = 0
	for _, joint in model:GetDescendants() do
		if joint:IsA("Motor6D") and joint.Part0 ~= root then
			n += 1
			game:GetService("RunService").PreSimulation:Connect(function()
				joint.Transform = CFrame.Angles(math.rad(80), 0, 0)
			end)
		end
	end
	print("posed", n)
	for i, how in { "pivot", "cframe" } do
		seat:Sit(hum)
		task.wait(1)
		local weld = seat:FindFirstChild("SeatWeld")
		print(how, "sat", weld ~= nil)
		weld:Destroy()
		hum.Sit = false
		local to = CFrame.new(60, 103, -40 * i)
		if how == "pivot" then model:PivotTo(to) else root.CFrame = to end
		-- The pivot is the head's, which its neck poses.
		local put = root.Position
		task.wait(0.5)
		local at = root.Position - put
		print("seat", (seat.Position - Vector3.new(12, 103, 12)).Magnitude < 0.01)
		print("landed", how, string.format("%.2f", Vector3.new(at.X, 0, at.Z).Magnitude))
	end
	print("done")
end)
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(8.0);
    let output = session.take_output().into_iter();
    let lines: Vec<String> = output
        .flat_map(|(_, o)| o.lines().to_vec())
        .filter(|l| !l.starts_with("Failed to load animation"))
        .collect();
    assert_eq!(lines.len(), 8, "{lines:?}");
    let stays = lines.iter().filter(|l| *l == "seat true").count();
    assert_eq!(stays, 2, "the seat stays: {lines:?}");
    for how in ["pivot", "cframe"] {
        let landed = lines
            .iter()
            .find_map(|l| l.strip_prefix(&format!("landed {how} ")));
        let off: f64 = landed.expect("it landed").parse().unwrap();
        assert!(off < 0.05, "{how}: {off} studs off");
    }
}
