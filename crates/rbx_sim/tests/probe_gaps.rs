//! Gaps an engine probe found between Local Run and Studio, measured in the
//! same place in both: Studio's numbers are the expected ones.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session};

fn service(dom: &WeakDom, class: &str) -> rbx_dom::Ref {
    dom.root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
        .unwrap_or_else(|| panic!("{class}"))
}

fn place(server: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let sss = service(&dom, "ServerScriptService");
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(server.into()));
    dom.take_changes();
    dom
}

fn run(server: &str, seconds: f64) -> Vec<String> {
    let mut session = Session::new(place(server)).expect("the place runs");
    session.start();
    session.run_for(seconds);
    session
        .take_output()
        .into_iter()
        .flat_map(|(_, o)| o.lines().to_vec())
        .collect()
}

/// Around the end of a long wall the path turns two clean corners, as
/// Studio's does: 24 waypoints 4 studs apart, not a staircase of 27.
#[test]
fn a_path_round_a_wall_end_turns_two_corners() {
    let out = run(
        r#"
local origin = Vector3.new(6000, 300, 6000)
local function part(props)
	local p = Instance.new("Part")
	p.Anchored = true
	for k, v in props do p[k] = v end
	p.Parent = workspace
end
part({ Size = Vector3.new(400, 2, 400), CFrame = CFrame.new(origin) })
part({ Size = Vector3.new(2, 20, 60), CFrame = CFrame.new(origin + Vector3.new(0, 11, -120)) })
local path = game:GetService("PathfindingService"):CreatePath({ AgentRadius = 2, AgentHeight = 5, AgentCanJump = false })
path:ComputeAsync(origin + Vector3.new(-30, 4, -120), origin + Vector3.new(30, 4, -120))
print("path", path.Status.Name, #path:GetWaypoints())
"#,
        1.0,
    );
    assert!(out.iter().any(|l| l == "path Success 24"), "{out:#?}");
}
