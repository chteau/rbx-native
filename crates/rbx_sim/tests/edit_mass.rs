//! What parts weigh to a script in Edit: what they weigh in Play.

use rbx_dom::WeakDom;
use rbx_lua::Runtime;
use rbx_reflection::ReflectionDatabase;

const SCRIPT: &str = r#"
local function part(size)
	local p = Instance.new("Part")
	p.Size = size
	p.Parent = workspace
	return p
end
local function say(...)
	local row = {}
	for _, v in { ... } do
		table.insert(row, if type(v) == "number" then string.format("%.3f", v) else tostring(v))
	end
	print(table.concat(row, " "))
end

local root = part(Vector3.new(2, 2, 1))
say("alone", root.Mass, root:GetMass(), root.AssemblyMass)
say("density", root.CurrentPhysicalProperties.Density)

-- An upgraded rig's joint is no weld: each limb is its own assembly.
local limb = part(Vector3.new(1, 2, 1))
local joint = Instance.new("AnimationConstraint")
joint.Attachment0 = Instance.new("Attachment", root)
joint.Attachment1 = Instance.new("Attachment", limb)
joint.Parent = root
say("rig", root.AssemblyMass)

local weld = Instance.new("WeldConstraint")
weld.Part0, weld.Part1, weld.Parent = root, limb, root
say("welded", root.AssemblyMass, limb.AssemblyMass, limb.Mass)

local ball = part(Vector3.new(2, 2, 2))
ball.Shape = Enum.PartType.Ball
say("ball", ball.Mass)
ball.CustomPhysicalProperties = PhysicalProperties.new(2, 0.1, 0.2)
say("custom", ball.CurrentPhysicalProperties.Density, ball.Mass)

local loose = Instance.new("Part")
loose.Size = Vector3.new(1, 1, 1)
say("loose", loose.Mass, loose.AssemblyMass)
"#;

#[test]
fn parts_have_their_mass_in_edit() {
    rbx_sim::physics::serve_edit_masses();
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    let output = Runtime::new(dom, ReflectionDatabase::embedded())
        .unwrap()
        .run(SCRIPT)
        .expect("the script runs");
    assert_eq!(
        output.lines(),
        [
            "alone 2.800 2.800 2.800",
            "density 0.700",
            "rig 2.800",
            "welded 4.200 4.200 1.400",
            "ball 2.932",
            "custom 2.000 8.378",
            "loose 0.700 0.700",
        ]
    );
}

/// The steps of a probe run in Studio 0.751, with its answers.
const VARIANT: &str = r#"
local service = game:GetService("MaterialService")
local variant = Instance.new("MaterialVariant")
variant.Name, variant.BaseMaterial = "Lead", Enum.Material.Plastic
variant.CustomPhysicalProperties = PhysicalProperties.new(3, 0.1, 0.9)
variant.Parent = service
local p = Instance.new("Part")
p.Size, p.Material = Vector3.new(2, 2, 2), Enum.Material.Plastic
p.Parent = workspace
local function say(step)
	local now = p.CurrentPhysicalProperties
	print(string.format("%s %.2f %.2f %.2f", step, p.Mass, now.Density, now.Friction))
end
say("none")
p.MaterialVariant = "Lead"
say("variant")
p.CustomPhysicalProperties = PhysicalProperties.new(1.5, 0.3, 0.5)
say("own")
p.CustomPhysicalProperties = nil
p.Material = Enum.Material.Wood
say("another base")
p.Material = Enum.Material.Plastic
variant.Name = "Tin"
say("renamed")
p.MaterialVariant = ""
service:SetBaseMaterialOverride(Enum.Material.Plastic, "Tin")
say("override")
variant.CustomPhysicalProperties = nil
say("nothing custom")
"#;

#[test]
fn a_material_variant_sets_what_a_part_weighs() {
    rbx_sim::physics::serve_edit_masses();
    let mut dom = WeakDom::new();
    dom.new_instance("Workspace", "Workspace", None);
    dom.new_instance("MaterialService", "MaterialService", None);
    let output = Runtime::new(dom, ReflectionDatabase::embedded())
        .unwrap()
        .run(VARIANT)
        .expect("the script runs");
    assert_eq!(
        output.lines(),
        [
            "none 5.60 0.70 0.30",
            "variant 24.00 3.00 0.10",
            "own 12.00 1.50 0.30",
            "another base 2.80 0.35 0.48",
            "renamed 5.60 0.70 0.30",
            "override 24.00 3.00 0.10",
            "nothing custom 5.60 0.70 0.30",
        ]
    );
}
