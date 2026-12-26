//! How fast an `AnimationConstraint` that isn't kinematic follows its
//! `Transform`, against Studio 0.751.

use rbx_dom::Variant;
use rbx_sim::{conformance, Simulation};

/// A part at rest on the joint, its `Transform` then turned 20 degrees: the
/// turn it has made 7 and 20 frames later.
const SCRIPT: &str = r#"
local rows = {}
for i, set in { { 0.02, 0.5 }, { 0.02, 1 }, { 0.02, 2 }, { 0.05, 0.5 }, { 0.05, 1 }, { 0.05, 2 }, { 0.1, 1 }, { 1, 1 } } do
	local at = Vector3.new(i * 20, 500, 0)
	local block = Instance.new("Part")
	block.Anchored, block.CanCollide, block.Position = true, false, at
	block.Parent = workspace
	local limb = Instance.new("Part")
	limb.Size, limb.CanCollide, limb.Position = Vector3.new(2, 4, 1), false, at
	limb.Parent = workspace
	local joint = Instance.new("AnimationConstraint")
	joint.IsKinematic, joint.MaxForce, joint.MaxTorque = false, 1e9, 1e9
	joint.AngularStrength, joint.AngularDamping = set[1], set[2]
	joint.Attachment0 = Instance.new("Attachment", block)
	joint.Attachment1 = Instance.new("Attachment", limb)
	joint.Parent = block
	table.insert(rows, { limb = limb, joint = joint, tag = set[1] .. "/" .. set[2] })
end
for _ = 1, 20 do task.wait() end
for _, row in rows do row.joint.Transform = CFrame.Angles(0, 0, math.rad(20)) end
local t = 0
for _, stop in { 7 / 60, 20 / 60 } do
	while t < stop - 0.004 do t += task.wait() end
	for _, row in rows do
		local right = row.limb.CFrame.RightVector
		print("turned", row.tag, math.round(stop * 60), string.format("%.2f", math.deg(math.atan2(right.Y, right.X))))
	end
end
print("done")
"#;

/// Strength and damping as Studio answered them, in the script's order.
const STUDIO: [(&str, f64, f64); 8] = [
    ("0.02/0.5", 6.85, 19.56),
    ("0.02/1", 5.06, 13.72),
    ("0.02/2", 3.27, 8.68),
    ("0.05/0.5", 17.81, 20.39),
    ("0.05/1", 12.58, 19.34),
    ("0.05/2", 7.97, 15.42),
    ("0.1/1", 17.60, 19.98),
    ("1/1", 20.0, 20.0),
];

#[test]
fn a_joint_is_as_quick_as_its_strength_and_damping() {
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
    let script = dom.new_instance("Script", "Joints", Some(service));
    let _ = dom.set_property(script, "Source", Variant::String(SCRIPT.into()));
    dom.take_changes();
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.start();
    let mut lines = Vec::new();
    while sim.time() < 10.0 && !lines.iter().any(|l: &String| l == "done") {
        sim.step();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    let turned = |tag: &str, stop: &str| -> f64 {
        let start = format!("turned {tag} {stop} ");
        lines
            .iter()
            .find_map(|l| l.strip_prefix(&start))
            .and_then(|turn| turn.parse().ok())
            .unwrap_or_else(|| panic!("{start}in {lines:#?}"))
    };
    for (tag, early, late) in STUDIO {
        for (stop, studio) in [("7", early), ("20", late)] {
            let ours = turned(tag, stop);
            assert!(
                (ours - studio).abs() < 2.0,
                "{tag} after {stop} frames: Studio {studio}, ours {ours}; {lines:#?}"
            );
        }
    }
}
