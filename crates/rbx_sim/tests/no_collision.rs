//! `NoCollisionConstraint`: the two parts pass through each other, whenever
//! it comes, changes or goes.

use rbx_dom::Variant;
use rbx_sim::{conformance, Simulation};

const COMMON: &str = r#"
local function part(at, fixed, size)
	local p = Instance.new("Part")
	p.Size, p.Position, p.Anchored, p.Parent = size or Vector3.new(3, 3, 3), at, fixed, workspace
	return p
end
local function apart(a, b)
	local nc = Instance.new("NoCollisionConstraint")
	nc.Part0, nc.Part1, nc.Parent = a, b, b
	return nc
end
"#;

fn run(script: &str) -> Vec<String> {
    let mut dom = conformance::bare_place();
    let mut roots = dom.root_refs().iter().copied();
    let service = roots
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.name() == "ServerScriptService")
        })
        .unwrap();
    let source = format!("{COMMON}{script}\nprint(\"done\")");
    let at = dom.new_instance("Script", "Test", Some(service));
    let _ = dom.set_property(at, "Source", Variant::String(source));
    dom.take_changes();
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.start();
    let mut lines = Vec::new();
    while sim.time() < 20.0 && !lines.iter().any(|l: &String| l == "done") {
        sim.step();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    assert_eq!(lines.pop().as_deref(), Some("done"), "{lines:?}");
    lines
}

/// However it is set up, and only for the two parts it names.
#[test]
fn a_block_falls_through_the_part_it_is_kept_apart_from() {
    let lines = run(r#"
local function pair(x) return part(Vector3.new(x, 40, 0), true), part(Vector3.new(x, 46, 0), false) end
local blocks = {}
local low, up = pair(0) apart(low, up) blocks.plain = up
low, up = pair(10) blocks.none = up
low, up = pair(20) apart(low, up).Enabled = false blocks.off = up
low, up = pair(30) blocks.late = up
local nc = Instance.new("NoCollisionConstraint") nc.Parent = workspace nc.Part1 = low nc.Part0 = up
low, up = pair(40) blocks.stored = up
nc = apart(low, up) nc.Parent = game.ReplicatedStorage
low, up = pair(50) blocks.other = up
apart(low, part(Vector3.new(50, 60, 20), true))
low, up = pair(60) blocks.twice = up
apart(low, up) apart(low, up):Destroy()
low, up = pair(70) blocks.resized = up
apart(low, up) low.Size += Vector3.one
task.wait(0.8)
for _, name in { "plain", "none", "off", "late", "stored", "other", "twice", "resized" } do
	print(name, blocks[name].Position.Y < 40)
end
"#);
    let through = ["plain", "late", "twice", "resized"];
    for line in &lines {
        let (name, fell) = line.split_once(' ').unwrap();
        assert_eq!(fell == "true", through.contains(&name), "{line}");
    }
    assert_eq!(lines.len(), 8);
}

/// A resting block falls when the constraint comes and lands again when it
/// is switched off or destroyed, pushed out if it is inside by then.
#[test]
fn a_block_at_rest_falls_and_collisions_come_back() {
    for back in ["nc.Enabled = false", "nc:Destroy()", "nc.Part0 = nil"] {
        let lines = run(&format!(
            r#"
local low, up = part(Vector3.new(0, 40, 0), true), part(Vector3.new(0, 43, 0), false)
local began, ended = 0, 0
up.Touched:Connect(function() began += 1 end)
up.TouchEnded:Connect(function() ended += 1 end)
task.wait(3)
print("rests", up.Position.Y > 42.9)
local touches = began
local nc = apart(low, up)
task.wait(0.05)
print("let go", began == touches, ended)
local deep = up.Position.Y
print("falls", deep < 42.95 and deep > 42)
{back}
task.wait(1)
print("back", math.abs(up.Position.Y - 43) < 0.1, began > touches)
"#
        ));
        assert_eq!(
            lines,
            [
                "rests true",
                "let go true 1",
                "falls true",
                "back true true"
            ],
            "{back}"
        );
    }
}

/// Parts of one assembly never collide; once their weld is gone the
/// constraint still holds, and a part that isn't in it stops them.
#[test]
fn it_holds_when_an_assembly_comes_apart() {
    let lines = run(r#"
local floor = part(Vector3.new(0, 30, 0), true, Vector3.new(20, 2, 20))
local low, up = part(Vector3.new(0, 40, 0), true), part(Vector3.new(0, 43, 0), false)
local weld = Instance.new("WeldConstraint") weld.Part0, weld.Part1, weld.Parent = low, up, up
apart(low, up)
task.wait(0.3)
print("welded", math.abs(up.Position.Y - 43) < 0.01)
weld:Destroy()
task.wait(2)
print("on the floor", math.abs(up.Position.Y - 32.5) < 0.1)
"#);
    assert_eq!(lines, ["welded true", "on the floor true"]);
}

/// A character goes through what its parts are kept apart from: a floor
/// doesn't hold it up, and it stands on it again after.
#[test]
fn a_character_falls_through_its_floor() {
    let lines = run(r#"
local floor = part(Vector3.new(0, 40, 0), true, Vector3.new(20, 2, 20))
part(Vector3.new(0, 20, 0), true, Vector3.new(20, 2, 20))
local model = Instance.new("Model")
local root = part(Vector3.new(0, 44, 0), false, Vector3.new(2, 2, 1))
root.Name, root.Parent, model.PrimaryPart = "HumanoidRootPart", model, root
local head = part(Vector3.new(0, 45.5, 0), false, Vector3.one)
head.Name, head.Parent = "Head", model
local weld = Instance.new("WeldConstraint") weld.Part0, weld.Part1, weld.Parent = root, head, root
local humanoid = Instance.new("Humanoid")
humanoid.RequiresNeck, humanoid.HipHeight, humanoid.Parent = false, 2, model
model.Parent = workspace
task.wait(1)
local stands = root.Position.Y
print("stands", stands > 42)
local list = { apart(floor, root), apart(floor, head) }
task.wait(1.5)
print("fell", root.Position.Y < 30, root.Position.Y > 21)
for _, nc in list do nc:Destroy() end
root.CFrame = CFrame.new(0, 44, 0)
task.wait(1)
print("again", math.abs(root.Position.Y - stands) < 0.1)
"#);
    assert_eq!(lines, ["stands true", "fell true true", "again true"]);
}
