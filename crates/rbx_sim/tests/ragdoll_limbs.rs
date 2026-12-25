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
