//! A big terrain's colliders are built as things get near them: what
//! happens on it has to be what happens on a small one, whose colliders are
//! all there from the start.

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
    let script = dom.new_instance("Script", "Ground", Some(service));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.start();
    let mut lines = Vec::new();
    while sim.time() < 40.0 && !lines.iter().any(|l: &String| l == "done") {
        sim.step();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    lines
}

const SCENE: &str = r#"
local RunService = game:GetService("RunService")
local terrain = workspace.Terrain
-- Smooth ground: where a block comes to rest on real rock hangs on the order
-- its contacts are solved in.
local Rock, Air, Water = Enum.Material.Limestone, Enum.Material.Air, Enum.Material.Water
-- Tops at 0, far apart, one of them across a corner of eight chunks.
local sites = { Vector3.new(1024, 0, 1024), Vector3.new(-1900, 0, 70), Vector3.new(60, 0, -2500) }
for _, site in sites do
	terrain:FillBlock(CFrame.new(site - Vector3.yAxis * 16), Vector3.new(64, 32, 64), Rock)
end
local function show(name, value)
	print(name, string.format("%.2f", value))
end
local function part(position, shape)
	local part = Instance.new("Part")
	part.Shape = shape or Enum.PartType.Block
	part.Size, part.Position = Vector3.one * 4, position
	part.Parent = workspace
	return part
end
local function settle(part)
	for _ = 1, 150 do
		RunService.Heartbeat:Wait()
	end
	return part.Position.Y
end
for i, site in sites do
	-- Dropped, thrown down hard from high up, and a ball.
	show("dropped " .. i, settle(part(site + Vector3.new(8, 10, 8))))
	local thrown = part(site + Vector3.new(-8, 300, 8))
	thrown.AssemblyLinearVelocity = Vector3.new(0, -400, 0)
	show("thrown " .. i, settle(thrown))
	show("ball " .. i, settle(part(site + Vector3.new(8, 10, -8), Enum.PartType.Ball)))
end
-- Moved by a script from one site onto another.
local mover = part(sites[1] + Vector3.new(0, 10, 0))
settle(mover)
mover.CFrame = CFrame.new(sites[2] + Vector3.new(0, 4.5, -20))
show("moved", settle(mover))
-- The ground under it dug out, then filled back in on top of it.
terrain:FillBlock(CFrame.new(mover.Position - Vector3.yAxis * 6), Vector3.new(24, 16, 24), Air)
show("dug", settle(mover))
terrain:FillBlock(CFrame.new(sites[2] + Vector3.new(0, 4, -20)), Vector3.new(24, 8, 24), Rock)
show("raised", settle(part(sites[2] + Vector3.new(0, 20, -20))))
-- Water put where there was none.
terrain:FillBlock(CFrame.new(sites[3] + Vector3.new(0, 8, 0)), Vector3.new(64, 16, 64), Water)
show("afloat", settle(part(sites[3] + Vector3.new(0, 20, 20))))
terrain:FillBlock(CFrame.new(sites[3] + Vector3.new(0, 8, 0)), Vector3.new(64, 16, 64), Air)

-- A character put down somewhere else finds its floor as soon.
local rig = Instance.new("Model")
local root = part(sites[1] + Vector3.new(-20, 3, -20))
root.Name, root.Size, root.Parent = "HumanoidRootPart", Vector3.new(2, 2, 1), rig
local head = part(root.Position + Vector3.yAxis * 1.5)
head.Name, head.Size, head.Parent = "Head", Vector3.one, rig
local weld = Instance.new("WeldConstraint")
weld.Part0, weld.Part1, weld.Parent = root, head, root
local humanoid = Instance.new("Humanoid")
humanoid.HipHeight, humanoid.Parent = 2, rig
rig.PrimaryPart, rig.Parent = root, workspace
for i, site in { sites[1], sites[3], sites[2] } do
	rig:PivotTo(CFrame.new(site + Vector3.new(-20, 5, 20)))
	local states = {}
	for _ = 1, 40 do
		RunService.Heartbeat:Wait()
		table.insert(states, humanoid.FloorMaterial.Name)
	end
	show("character " .. i, root.Position.Y)
	print("floors " .. i, table.concat(states, " "))
end
for i, site in sites do
	local hit = workspace:Raycast(site + Vector3.new(9.5, 50, 9.5), Vector3.new(3, -100, -2))
	print("ray " .. i, hit and hit.Material.Name, hit and hit.Position.Y > 0)
end
print("done")
"#;

/// Enough little rocks out of the way of everything to make a big terrain.
const FAR_AWAY: &str = r#"
for i = 0, 80 do
	workspace.Terrain:FillBlock(
		CFrame.new(-5000 + i * 128, -300, 6000), Vector3.new(16, 16, 16), Enum.Material.Rock)
end
"#;

#[test]
fn a_big_terrain_holds_things_up_like_a_small_one() {
    let small = printed(SCENE);
    let big = printed(&format!("{FAR_AWAY}{SCENE}"));
    assert_eq!(small.last().map(String::as_str), Some("done"), "{small:#?}");
    assert!(
        small.iter().any(|l| l.starts_with("character 3 ")) && small.len() > 20,
        "{small:#?}"
    );
    assert_eq!(small, big);
}

/// What lies asleep on the ground falls when the ground is dug away, as in
/// Studio, and what lies next to the hole stays.
#[test]
fn digging_wakes_what_rests_on_it() {
    let lines = printed(
        r#"
local terrain = workspace.Terrain
-- Away from the baseplate.
local site = Vector3.new(1000, 0, 0)
terrain:FillBlock(CFrame.new(site - Vector3.yAxis * 16), Vector3.new(64, 32, 64), Enum.Material.Grass)
local function part(x)
	local part = Instance.new("Part")
	part.Size, part.Position = Vector3.one * 4, site + Vector3.new(x, 4.5, 0)
	part.Parent = workspace
	return part
end
local over, beside = part(-16), part(16)
task.wait(3)
terrain:FillBlock(CFrame.new(site + Vector3.new(-16, -2, 0)), Vector3.new(24, 16, 24), Enum.Material.Air)
task.wait(2)
print(string.format("%.1f %.1f", over.Position.Y, beside.Position.Y))
print("done")
"#,
    );
    assert_eq!(lines, ["-6.0 4.0", "done"]);
}
