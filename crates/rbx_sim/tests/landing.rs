//! What lands while sliding, against Studio 0.751.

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
    let script = dom.new_instance("Script", "Landing", Some(service));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.start();
    let mut lines = Vec::new();
    while sim.time() < 10.0 && !lines.iter().any(|l: &String| l == "done") {
        sim.step();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    lines
}

/// It lands flat and stays flat, losing `friction * (1 + elasticity)` of the
/// speed it falls at: it used to tip over the one contact its face is solved
/// at, and a fast one leapt off the floor.
#[test]
fn a_block_landing_as_it_slides_stays_flat() {
    let lines = printed(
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
"#,
    );
    assert_eq!(
        lines,
        ["true true true", "true true true", "true true true", "done"]
    );
}

/// A cube on friction 1 is right at its tipping point: Studio's slides flat,
/// and one 5% taller goes over.
#[test]
fn a_cube_at_its_tipping_point_stays_flat() {
    let lines = printed(
        r#"
local RunService = game:GetService("RunService")
local properties = PhysicalProperties.new(0.7, 1, 0, 100, 100)
local function part(size, position, anchored)
	local part = Instance.new("Part")
	part.Size, part.Position, part.Anchored = size, position, anchored
	part.CustomPhysicalProperties = properties
	part.Parent = workspace
	return part
end
part(Vector3.new(800, 2, 800), Vector3.new(0, 499, 0), true)
for _, case in { { 2, 1.01 }, { 2, 5 }, { 2.1, 1.06 } } do
	local block = part(Vector3.new(2, case[1], 2), Vector3.new(-300, 500 + case[2], 0), false)
	block.AssemblyLinearVelocity = Vector3.new(100, 0, 0)
	local lowest = 1
	for _ = 1, 90 do
		RunService.Heartbeat:Wait()
		lowest = math.min(lowest, block.CFrame.UpVector.Y)
	end
	print(lowest > 0.999)
	block:Destroy()
end
print("done")
"#,
    );
    assert_eq!(lines, ["true", "true", "false", "done"]);
}

/// The whole body bounces when a limb hits the ground, not the limb alone.
/// Studio 0.751: one that lands at 82 studs/s leaves at half of that, and one
/// also thrown at 60 slides 50 studs. It stayed on the ground and stopped at
/// 40 before.
#[test]
fn a_limp_body_bounces_whole_and_slides_as_far_as_in_studio() {
    let lines = printed(
        r#"
local RunService = game:GetService("RunService")
local function part(size, cframe, parent)
	local part = Instance.new("Part")
	part.Size, part.CFrame, part.Parent = size, cframe, parent
	return part
end
local floor = part(Vector3.new(800, 4, 800), CFrame.new(0, 498, 0), workspace)
floor.Anchored = true
local LIMBS = {
	{ Vector3.new(1.2, 1.2, 1.2), Vector3.new(0, 1.6, 0), Vector3.new(0, 1, 0) },
	{ Vector3.new(1, 2, 1), Vector3.new(-1.5, 0, 0), Vector3.new(-1.5, 0.75, 0) },
	{ Vector3.new(1, 2, 1), Vector3.new(1.5, 0, 0), Vector3.new(1.5, 0.75, 0) },
	{ Vector3.new(1, 2, 1), Vector3.new(-0.5, -2, 0), Vector3.new(-0.5, -1, 0) },
	{ Vector3.new(1, 2, 1), Vector3.new(0.5, -2, 0), Vector3.new(0.5, -1, 0) },
}
local function limp(at, speed)
	local model = Instance.new("Model")
	model.Parent = workspace
	local torso = part(Vector3.new(2, 2, 1), at, model)
	for _, limb in LIMBS do
		local limbPart = part(limb[1], at * CFrame.new(limb[2]), model)
		local a, b = Instance.new("Attachment"), Instance.new("Attachment")
		a.Parent, b.Parent = torso, limbPart
		a.WorldCFrame, b.WorldCFrame = at * CFrame.new(limb[3]), at * CFrame.new(limb[3])
		local socket = Instance.new("BallSocketConstraint")
		socket.Attachment0, socket.Attachment1 = a, b
		socket.LimitsEnabled, socket.UpperAngle = true, 45
		socket.TwistLimitsEnabled = true
		socket.Parent = limbPart
	end
	for _, piece in model:GetChildren() do
		piece.AssemblyLinearVelocity = Vector3.new(speed, 0, 0)
	end
	return torso
end
local dropped, thrown = limp(CFrame.new(0, 520, -200), 0), {}
for i = 0, 9 do
	table.insert(thrown, limp(CFrame.new(-300, 520, i * 20) * CFrame.Angles(0, i * 0.63, 0), 60))
end
local rose = 0
for _ = 1, 360 do
	RunService.Heartbeat:Wait()
	rose = math.max(rose, dropped.AssemblyLinearVelocity.Y)
end
local slid = 0
for _, torso in thrown do
	slid += (torso.Position.X + 300) / #thrown
end
print(math.abs(rose - 41) < 6, math.abs(slid - 50) < 6)
if math.abs(rose - 41) >= 6 or math.abs(slid - 50) >= 6 then
	print(rose, slid)
end
print("done")
"#,
    );
    assert_eq!(lines, ["true true", "done"]);
}

/// Sixteen balls dropped from slightly different heights, sideways on a flat
/// floor and onto a ramp that throws them forward: a ball rubs on the ground
/// halfway up how deep it went in, so it rolls off slower than one bounced
/// right at the surface (which went 8% too far). Studio's average distance
/// after 4 s is 108.35 and 156.55.
#[test]
fn balls_roll_as_far_as_studios_after_landing() {
    let lines = printed(
        r#"
local RunService = game:GetService("RunService")
local function part(size, cframe, anchored, ball)
	local part = Instance.new("Part")
	part.Size, part.CFrame, part.Anchored = size, cframe, anchored
	if ball then
		part.Shape = Enum.PartType.Ball
	end
	part.Parent = workspace
	return part
end
local flat, thrown = {}, {}
for i = 0, 15 do
	local up = i * 0.13
	local at = Vector3.new(i * 60, 1000, 0)
	part(Vector3.new(40, 4, 700), CFrame.new(at + Vector3.new(0, -2, 250)), true)
	local ball = part(Vector3.one * 4, CFrame.new(at + Vector3.new(0, 22 + up, 0)), false, true)
	ball.AssemblyLinearVelocity = Vector3.new(0, 0, 40)
	table.insert(flat, ball)
	at += Vector3.new(0, 0, 2000)
	part(Vector3.new(40, 4, 700), CFrame.new(at + Vector3.new(0, -2, 250)), true)
	local tilt = CFrame.Angles(math.rad(25), 0, 0)
	part(Vector3.new(20, 2, 60), CFrame.new(at + Vector3.new(0, 14, 0)) * tilt, true)
	table.insert(thrown, part(Vector3.one * 4, CFrame.new(at + Vector3.new(0, 32 + up, 20)), false, true))
end
for _ = 1, 240 do
	RunService.Heartbeat:Wait()
end
local function mean(balls, from)
	local sum = 0
	for _, ball in balls do
		sum += ball.Position.Z - from
	end
	return sum / #balls
end
print(mean(flat, 0))
print(mean(thrown, 2000))
print("done")
"#,
    );
    let far = |line: usize| lines[line].parse::<f64>().unwrap();
    assert!((far(0) - 108.35).abs() < 2.5, "{lines:?}");
    assert!((far(1) - 156.55).abs() < 3.5, "{lines:?}");
}

/// Sixteen blocks tumbling off a ramp all lie still after 6 s, as every one
/// does in Studio. Some rocked from corner to corner for good: each landing
/// lifted them by what the corner went in by turning as well.
#[test]
fn a_tumbling_block_comes_to_rest() {
    let lines = printed(
        r#"
local RunService = game:GetService("RunService")
local function part(size, cframe, anchored)
	local part = Instance.new("Part")
	part.Size, part.CFrame, part.Anchored = size, cframe, anchored
	part.Parent = workspace
	return part
end
local blocks = {}
for i = 0, 15 do
	local at = Vector3.new(i * 60, 1000, 0)
	part(Vector3.new(50, 4, 700), CFrame.new(at + Vector3.new(0, -2, 250)), true)
	local tilt = CFrame.Angles(math.rad(25), 0, 0)
	part(Vector3.new(20, 2, 60), CFrame.new(at + Vector3.new(0, 14, 0)) * tilt, true)
	table.insert(blocks, part(Vector3.new(4, 2, 4), CFrame.new(at + Vector3.new(0, 32 + i * 0.13, 20)), false))
end
for _ = 1, 360 do
	RunService.Heartbeat:Wait()
end
local turning = 0
for _ = 1, 30 do
	RunService.Heartbeat:Wait()
	for _, block in blocks do
		if block.AssemblyAngularVelocity.Magnitude > 0.05 then
			turning += 1
		end
	end
end
print(turning)
print("done")
"#,
    );
    assert_eq!(lines, ["0", "done"]);
}
