//! A `MaterialVariant`'s physical properties in a running game, where the
//! world is already built when it turns up.

use rbx_dom::{PhysicalProperties, Variant};
use rbx_reflection::ReflectionDatabase;
use rbx_sim::{conformance, Simulation};

#[test]
fn a_variant_put_in_place_in_play_changes_the_parts_that_use_it() {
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
    let variant = dom.new_instance("MaterialVariant", "Lead", Some(service));
    let plastic = ReflectionDatabase::embedded().enum_value("Material", "Plastic");
    for (name, value) in [
        ("BaseMaterial", Variant::Enum(plastic.unwrap())),
        (
            "CustomPhysicalProperties",
            Variant::PhysicalProperties(PhysicalProperties::Custom {
                density: 3.0,
                friction: 0.1,
                elasticity: 0.9,
                friction_weight: 1.0,
                elasticity_weight: 1.0,
            }),
        ),
    ] {
        let _ = dom.set_property(variant, name, value);
    }
    let script = dom.new_instance("Script", "Variant", Some(service));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            r#"
local p = Instance.new("Part")
p.Size, p.Material = Vector3.new(2, 2, 2), Enum.Material.Plastic
p.Position = Vector3.new(0, 500, 0)
p.MaterialVariant = "Lead"
p.Parent = workspace
local function say(step)
	task.wait(0.1)
	print(string.format("%s %.2f %.2f", step, p.Mass, p.AssemblyMass))
end
say("missing")
local variant = game:GetService("ServerScriptService").Lead
variant.Parent = game:GetService("MaterialService")
say("added")
variant.Parent = nil
say("taken out")
variant.Parent = game:GetService("MaterialService")
say("back")
variant:Destroy()
say("destroyed")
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
            "missing 5.60 5.60",
            "added 24.00 24.00",
            "taken out 5.60 5.60",
            "back 24.00 24.00",
            "destroyed 5.60 5.60",
            "done"
        ]
    );
}
