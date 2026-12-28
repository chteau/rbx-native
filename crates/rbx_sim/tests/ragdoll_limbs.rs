//! What a humanoid's state does to its limbs, against Studio 0.751.

use rbx_dom::Variant;
use rbx_sim::{conformance, Simulation};

/// The limbs collide in the states that leave the body to physics and stop
/// once it is up again, so a body in `Physics` stands on its own feet.
#[test]
fn the_limbs_collide_while_the_body_is_limp() {
    let mut dom = conformance::bare_place();
    let service = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.name() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Limbs", Some(service));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            r#"
local floor = Instance.new("Part")
floor.Anchored, floor.Size, floor.Position = true, Vector3.new(100, 2, 100), Vector3.new(0, 499, 0)
floor.Parent = workspace
local model = Instance.new("Model")
local function part(name, size, position)
	local part = Instance.new("Part")
	part.Name, part.Size, part.Position = name, size, position
	part.Parent = model
	return part
end
local root = part("HumanoidRootPart", Vector3.new(2, 2, 1), Vector3.new(0, 503, 0))
model.PrimaryPart = root
local names = {}
for name, at in {
	Head = { Vector3.new(1, 1, 1), 1.5 }, Torso = { Vector3.new(2, 2, 1), 0 },
	["Left Leg"] = { Vector3.new(1, 2, 1), -2, -0.5 }, ["Right Leg"] = { Vector3.new(1, 2, 1), -2, 0.5 },
} do
	local limb = part(name, at[1], root.Position + Vector3.new(at[3] or 0, at[2], 0))
	local weld = Instance.new("WeldConstraint")
	weld.Part0, weld.Part1, weld.Parent = root, limb, limb
end
local humanoid = Instance.new("Humanoid")
humanoid.RigType = Enum.HumanoidRigType.R6
humanoid.RequiresNeck = false
humanoid.Parent = model
model.Parent = workspace
local leg = model["Left Leg"]
task.wait(1)
print("up", leg.CanCollide)
for _, state in { "Physics", "FallingDown" } do
	humanoid:ChangeState(Enum.HumanoidStateType[state])
	task.wait(0.4)
	print(state, leg.CanCollide, leg.Position.Y > 500.4)
	humanoid:ChangeState(Enum.HumanoidStateType.GettingUp)
	task.wait(0.2)
	print("again", leg.CanCollide)
end
humanoid.PlatformStand = true
task.wait(0.1)
print("platform", leg.CanCollide)
print("done")
"#
            .into(),
        ),
    );
    dom.take_changes();
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.start();
    let mut lines = Vec::new();
    while sim.time() < 10.0 && !lines.iter().any(|l: &String| l == "done") {
        sim.step();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    assert_eq!(
        lines,
        [
            "up false",
            "Physics true true",
            "again false",
            "FallingDown true true",
            "again false",
            "platform false",
            "done"
        ]
    );
}

/// A limb let go in the frame a script also moved its root stays where the
/// joint's `Transform` had it, whether the `Animator` has a track or not,
/// and goes along with the root. Studio was measured with a track, the root
/// moved once and the joint switched off, on a loose root and an anchored one.
#[test]
fn a_limb_let_go_as_its_root_moves_keeps_its_pose() {
    let mut dom = conformance::bare_place();
    let mut roots = dom.root_refs().iter().copied();
    let service = roots
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.name() == "ServerScriptService")
        })
        .unwrap();
    let script = dom.new_instance("Script", "Pose", Some(service));
    let source = r#"
local Run = game:GetService("RunService")
local POSE = CFrame.Angles(math.rad(90), 0, 0)
local x = 0
for _, kind in { "track", "no track", "anchored" } do
	local track = kind ~= "no track"
	for _, let in { "off", "destroyed", "moved twice", "stays" } do
		x += 20
		local at = CFrame.new(x, 30, 0)
		local m = Instance.new("Model")
		local function part(n, y)
			local p = Instance.new("Part")
			p.Name, p.Size, p.CanCollide, p.CFrame, p.Parent = n, Vector3.new(1, 2, 1), false, CFrame.new(x, y, 0), m
			return p
		end
		local a, b = part("HumanoidRootPart", 30), part("Limb", 28)
		a.Anchored = kind == "anchored"
		local j = Instance.new("Motor6D")
		j.Part0, j.Part1, j.C0, j.C1, j.Parent = a, b, CFrame.new(0, -1, 0), CFrame.new(0, 1, 0), a
		m.Parent = workspace
		local h = Instance.new("Humanoid") h.RequiresNeck, h.Parent = false, m
		local an = Instance.new("Animator") an.Parent = h
		if track then
			local t = Instance.new("Animation") t.AnimationId = "rbxassetid://1"
			an:LoadAnimation(t)
		end
		h:ChangeState(Enum.HumanoidStateType.Physics)
		local hold = Run.PreSimulation:Connect(function()
			j.Transform, a.CFrame = POSE, at
			a.AssemblyLinearVelocity, a.AssemblyAngularVelocity = Vector3.zero, Vector3.zero
		end)
		task.wait(0.3)
		Run.PostSimulation:Wait()
		hold:Disconnect()
		if let ~= "stays" then a.CFrame = at * CFrame.new(0, 1, 0) end
		if let == "moved twice" then a.CFrame = at * CFrame.new(0, 3, 0) * CFrame.Angles(0, 1, 0) end
		if let == "destroyed" then j:Destroy() else j.Enabled = false end
		-- Anchored, the root stays as the limb falls for this one step.
		Run.PostSimulation:Wait()
		local is = a.CFrame:PointToObjectSpace(b.Position)
		print(kind, let, (is - Vector3.new(0, -1, -1)).Magnitude < 0.1)
	end
end
print("done")
"#;
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.start();
    let mut lines = Vec::new();
    while sim.time() < 10.0 && !lines.iter().any(|l: &String| l == "done") {
        sim.step();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    lines.retain(|l| !l.starts_with("Failed to load animation"));
    assert_eq!(
        lines,
        [
            "track off true",
            "track destroyed true",
            "track moved twice true",
            "track stays true",
            "no track off true",
            "no track destroyed true",
            "no track moved twice true",
            "no track stays true",
            "anchored off true",
            "anchored destroyed true",
            "anchored moved twice true",
            "anchored stays true",
            "done"
        ]
    );
}
