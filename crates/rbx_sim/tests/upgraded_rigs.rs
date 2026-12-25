//! Characters joined the Avatar Joint Upgrade's way: kinematic
//! `AnimationConstraint`s with `BallSocketConstraint`s beside them, as
//! Studio 0.751 builds them.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Simulation};

/// A block R15 character's parts, `RigAttachment`s in place, unjoined.
const BODY: &str = r#"
local function body(at)
	local model = Instance.new("Model")
	local function part(name, size, y)
		local p = Instance.new("Part")
		p.Name, p.Size, p.CFrame = name, size, at + Vector3.new(0, y, 0)
		p.Parent = model
		return p
	end
	local function joint(name, a, b, y)
		for _, p in { a, b } do
			local at0 = Instance.new("Attachment")
			at0.Name = name .. "RigAttachment"
			at0.Position = Vector3.new(0, at.Y + y - p.Position.Y, 0)
			at0.Parent = p
		end
	end
	local root = part("HumanoidRootPart", Vector3.new(2, 2, 1), 0)
	local lower = part("LowerTorso", Vector3.new(2, 0.4, 1), -0.8)
	local upper = part("UpperTorso", Vector3.new(2, 1.6, 1), 0.2)
	local head = part("Head", Vector3.new(1, 1, 1), 1.5)
	local arm = part("RightUpperArm", Vector3.new(1, 1, 1), 0.5)
	joint("Root", root, lower, -1)
	joint("Waist", lower, upper, -0.6)
	joint("Neck", upper, head, 1)
	joint("RightShoulder", upper, arm, 0.5)
	model.PrimaryPart = root
	local humanoid = Instance.new("Humanoid")
	humanoid.HipHeight = 2
	humanoid.Parent = model
	humanoid:BuildRigFromAttachments()
	return model, humanoid, root
end
local function count(model, class, property)
	local n = 0
	for _, d in model:GetDescendants() do
		if d.ClassName == class and (property == nil or d[property]) then n += 1 end
	end
	return n
end
local floor = Instance.new("Part")
floor.Anchored, floor.Size, floor.Position = true, Vector3.new(200, 2, 200), Vector3.new(500, -1, 0)
floor.Parent = workspace
"#;

/// What `script` prints, up to "done". `disabled` turns the upgrade off.
fn run(script: &str, disabled: bool) -> Vec<String> {
    let mut dom: WeakDom = conformance::bare_place();
    let find = |dom: &WeakDom, class: &str| {
        let roots = dom.root_refs().iter().copied();
        roots
            .into_iter()
            .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
            .expect(class)
    };
    if disabled {
        let starter = find(&dom, "StarterPlayer");
        let _ = dom.set_property(
            starter,
            "AvatarJointUpgrade_SerializedRollout",
            Variant::Enum(1),
        );
    }
    let service = find(&dom, "ServerScriptService");
    let node = dom.new_instance("Script", "Rig", Some(service));
    let source = format!("{BODY}{script}\nprint(\"done\")");
    let _ = dom.set_property(node, "Source", Variant::String(source));
    dom.take_changes();
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.set_script_timeout(std::time::Duration::from_secs(86_400));
    sim.start();
    let mut lines: Vec<String> = Vec::new();
    while sim.time() < 20.0 && !lines.iter().any(|l| l == "done") {
        sim.step();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    lines
}

#[test]
fn a_rig_is_built_with_what_the_place_asks_for() {
    let script = r#"
local model, humanoid = body(CFrame.new(500, 10, 0))
print("joints", count(model, "Motor6D"), count(model, "AnimationConstraint", "IsKinematic"), count(model, "BallSocketConstraint"))
local socket = model:FindFirstChild("RightShoulderBallSocket", true)
if socket then
	print("shoulder", socket.Attachment0.Name, socket.UpperAngle, math.round(socket.MaxFrictionTorque * 10) / 10)
end
"#;
    let lines = run(script, false);
    assert_eq!(lines[0], "joints 0 4 3", "{lines:#?}");
    assert_eq!(lines[1], "shoulder JointRotation 110 38.5", "{lines:#?}");
    assert_eq!(run(script, true)[0], "joints 4 0 0");
}

/// Kinematic joints make one assembly of a character, one let go is an
/// assembly of its own from then on, and back.
#[test]
fn kinematic_joints_hold_a_character_together() {
    let lines = run(
        r#"
local model, humanoid, root = body(CFrame.new(500, 4, 0))
model.Parent = workspace
task.wait(0.2)
local whole = root.AssemblyMass
local arm = model.RightUpperArm
print("one", root == arm.AssemblyRootPart, math.round(whole * 100) / 100)
arm.RightShoulder.IsKinematic = false
task.wait(0.1)
print("loose", root ~= arm.AssemblyRootPart, math.round((whole - root.AssemblyMass) * 100) / 100)
arm.RightShoulder.IsKinematic = true
task.wait(0.1)
print("back", root == arm.AssemblyRootPart, math.abs(whole - root.AssemblyMass) < 0.01)
arm.RightShoulder.Transform = CFrame.Angles(math.rad(90), 0, 0)
task.wait(0.1)
print("posed", math.round(root.CFrame:ToObjectSpace(arm.CFrame).LookVector.Y))
"#,
        false,
    );
    assert_eq!(
        lines,
        [
            "one true 7",
            "loose true 0.7",
            "back true true",
            "posed 1",
            "done"
        ],
    );
}

/// Dead with `BreakJointsOnDeath` the joints go and the sockets are off;
/// without it the joints are off and the sockets hold a ragdoll.
#[test]
fn death_breaks_an_upgraded_rig_or_leaves_it_a_ragdoll() {
    let lines = run(
        r#"
for _, breaks in { true, false } do
	local model, humanoid, root = body(CFrame.new(if breaks then 490 else 510, 4, 0))
	humanoid.BreakJointsOnDeath = breaks
	model.Parent = workspace
	task.wait(0.2)
	humanoid.Health = 0
	task.wait(0.2)
	print(
		breaks,
		count(model, "AnimationConstraint"),
		count(model, "AnimationConstraint", "Enabled"),
		count(model, "BallSocketConstraint"),
		count(model, "BallSocketConstraint", "Enabled"),
		root == model.Head.AssemblyRootPart
	)
	if not breaks then
		task.wait(1.5)
		local neck = model.Head.NeckRigAttachment.WorldPosition - model.UpperTorso.NeckRigAttachment.WorldPosition
		print("neck holds", neck.Magnitude < 0.2, "fell", model.Head.Position.Y < 2)
	end
end
"#,
        false,
    );
    assert_eq!(
        lines,
        [
            "true 0 0 3 0 false",
            "false 4 0 3 3 false",
            "neck holds true fell true",
            "done"
        ],
    );
}
