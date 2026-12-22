//! A block that lands while sliding, against Studio 0.751.

use rbx_dom::Variant;
use rbx_sim::{conformance, Simulation};

/// It lands flat and stays flat, losing `friction * (1 + elasticity)` of the
/// speed it falls at: it used to tip over the one contact its face is solved
/// at, and a fast one leapt off the floor.
#[test]
fn a_block_landing_as_it_slides_stays_flat() {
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
    let script = dom.new_instance("Script", "Landing", Some(service));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            r#"
local RunService = game:GetService("RunService")
local function part(size, cframe, properties, anchored)
	local part = Instance.new("Part")
	part.Size, part.CFrame, part.Anchored = size, cframe, anchored
	part.CustomPhysicalProperties = properties
	part.Parent = workspace
	return part
end
for _, case in { { 0.3, 0.5, 40 }, { 0.3, 0, 40 }, { 0.8, 0, 100 } } do
	local friction, elasticity, speed = table.unpack(case)
	local properties = PhysicalProperties.new(0.7, friction, elasticity, 100, 100)
	local floor = part(Vector3.new(400, 2, 400), CFrame.new(0, 499, 0), properties, true)
	local block = part(Vector3.new(2, 2, 2), CFrame.new(0, 506, 0), properties, false)
	block.AssemblyLinearVelocity = Vector3.new(speed, 0, 0)
	local fell, rose, spun = 0, 0, 0
	repeat
		fell = math.min(fell, block.AssemblyLinearVelocity.Y)
		RunService.Heartbeat:Wait()
	until block.AssemblyLinearVelocity.X < speed - 1
	local lost = (speed - block.AssemblyLinearVelocity.X) / -fell
	for _ = 1, 8 do
		rose = math.max(rose, block.AssemblyLinearVelocity.Y)
		spun = math.max(spun, block.AssemblyAngularVelocity.Magnitude)
		RunService.Heartbeat:Wait()
	end
	local expected = friction * (1 + elasticity)
	local bounce = -fell * elasticity
	print(math.abs(lost - expected) < 0.15 * expected + 0.05, rose <= bounce + 3, spun < 2)
	block:Destroy()
	floor:Destroy()
end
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
        ["true true true", "true true true", "true true true", "done"]
    );
}
