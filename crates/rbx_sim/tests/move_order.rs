//! When a frame reads `Humanoid:Move`, against Studio 0.751.

use rbx_dom::Variant;
use rbx_sim::{conformance, Simulation};

/// What `source`, a server script in an empty place, prints until "done".
fn printed(source: &str) -> Vec<String> {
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
    let script = dom.new_instance("Script", "MoveOrder", Some(service));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.start();
    let mut lines = Vec::new();
    while sim.time() < 20.0 && !lines.iter().any(|l: &String| l == "done") {
        sim.step();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    lines
}

/// Each event asks for a walk every frame, alone and then with a stop asked
/// for in `PreAnimation`, as the controls' own `Move` is before that. Studio:
/// about 16 studs in a second alone, none at all once something stops it.
#[test]
fn a_move_after_pre_animation_waits_for_the_next_frame() {
    let lines = printed(
        r#"
local RunService = game:GetService("RunService")
local floor = Instance.new("Part")
floor.Size, floor.CFrame, floor.Anchored = Vector3.new(400, 1, 40), CFrame.new(0, 500, 0), true
floor.Parent = workspace
for _, event in { "Stepped", "PreSimulation", "PostSimulation", "Heartbeat" } do
	local rig = Instance.new("Model")
	local root = Instance.new("Part")
	root.Name, root.Size, root.CFrame = "HumanoidRootPart", Vector3.new(2, 2, 1), CFrame.new(-100, 503.5, 0)
	root.Parent = rig
	local humanoid = Instance.new("Humanoid")
	humanoid.RequiresNeck, humanoid.HipHeight, humanoid.RigType = false, 2, Enum.HumanoidRigType.R15
	humanoid.Parent = rig
	rig.PrimaryPart = root
	rig.Parent = workspace
	task.wait(1)
	local function walked()
		local from = root.Position
		local walk = RunService[event]:Connect(function() humanoid:Move(Vector3.xAxis) end)
		task.wait(1)
		walk:Disconnect()
		return (root.Position - from).Magnitude
	end
	local alone = walked()
	humanoid:Move(Vector3.zero)
	task.wait(0.5)
	local stop = RunService.PreAnimation:Connect(function() humanoid:Move(Vector3.zero) end)
	local stopped = walked()
	stop:Disconnect()
	rig:Destroy()
	print(event, alone > 13 and alone < 17, stopped < 0.5)
end
print("done")
"#,
    );
    assert_eq!(
        lines,
        [
            "Stepped true true",
            "PreSimulation true true",
            "PostSimulation true true",
            "Heartbeat true true",
            "done"
        ],
    );
}
