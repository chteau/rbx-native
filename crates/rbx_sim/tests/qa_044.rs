//! Runtime bugs a 0.4.3 Local Run QA pass found, each held to what Roblox
//! does.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session};

fn service(dom: &WeakDom, class: &str) -> rbx_dom::Ref {
    dom.root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
        .unwrap_or_else(|| panic!("{class}"))
}

/// A bare place with `server` as `ServerScriptService.Server`.
fn place(server: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let sss = service(&dom, "ServerScriptService");
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(server.into()));
    dom.take_changes();
    dom
}

/// The first `class` under `root`, depth first.
fn find(dom: &WeakDom, root: rbx_dom::Ref, class: &str) -> Option<rbx_dom::Ref> {
    dom.get(root)?.children().iter().find_map(|&c| {
        if dom.get(c)?.class() == class {
            Some(c)
        } else {
            find(dom, c, class)
        }
    })
}

fn lines(session: &mut Session) -> Vec<String> {
    session
        .take_output()
        .into_iter()
        .flat_map(|(_, o)| o.lines().to_vec())
        .collect()
}

/// Builds `workspace.NPCs` (noob rigs cloned from `ReplicatedStorage.Template`) and `workspace.Cars` (welded bodies
/// on hinged wheels with a seat) from Luau.
const CROWD: &str = r#"
local npcs = Instance.new("Folder")
npcs.Name = "NPCs"
npcs.Parent = workspace
for i = 1, NPCS do
	local rig = game:GetService("ReplicatedStorage").Template:Clone()
	rig.Name = "NPC" .. i
	rig:PivotTo(CFrame.new((i % 8) * 6, 5, 40 + math.floor(i / 8) * 6))
	rig.Parent = npcs
end
local cars = Instance.new("Folder")
cars.Name = "Cars"
cars.Parent = workspace
for i = 1, CARS do
	local car = Instance.new("Model")
	car.Name = "Car" .. i
	local x, z = -60 - (i % 4) * 14, (i // 4) * 10
	local body = Instance.new("Part")
	body.Name = "Body"
	body.Size = Vector3.new(6, 1, 10)
	body.CFrame = CFrame.new(x, 3, z)
	body.Parent = car
	car.PrimaryPart = body
	local seat = Instance.new("VehicleSeat")
	seat.Size = Vector3.new(2, 1, 2)
	seat.CFrame = CFrame.new(x, 4, z)
	seat.Parent = car
	local weld = Instance.new("WeldConstraint")
	weld.Part0, weld.Part1 = body, seat
	weld.Parent = seat
	for k = 1, 12 do
		local trim = Instance.new("Part")
		trim.Size = Vector3.new(1, 1, 1)
		trim.CFrame = CFrame.new(x - 2.5 + (k % 6), 4, z - 4 + (k // 6) * 8)
		trim.Parent = car
		local w = Instance.new("WeldConstraint")
		w.Part0, w.Part1 = body, trim
		w.Parent = trim
	end
	for _, c in { Vector3.new(-3.5, -1, -4), Vector3.new(3.5, -1, -4), Vector3.new(-3.5, -1, 4), Vector3.new(3.5, -1, 4) } do
		local wheel = Instance.new("Part")
		wheel.Shape = Enum.PartType.Cylinder
		wheel.Size = Vector3.new(1, 2, 2)
		wheel.CFrame = body.CFrame * CFrame.new(c)
		wheel.Parent = car
		local a0 = Instance.new("Attachment")
		a0.Position = c
		a0.Parent = body
		local a1 = Instance.new("Attachment")
		a1.Parent = wheel
		local hinge = Instance.new("HingeConstraint")
		hinge.Attachment0, hinge.Attachment1 = a0, a1
		hinge.Parent = wheel
		local spring = Instance.new("SpringConstraint")
		spring.Attachment0, spring.Attachment1 = a0, a1
		spring.Parent = wheel
	end
	car.Parent = cars
end
"#;

fn crowd(npcs: usize, cars: usize, then: &str) -> WeakDom {
    let source = CROWD
        .replace("NPCS", &npcs.to_string())
        .replace("CARS", &cars.to_string());
    let mut dom = place(&format!("{source}\n{then}"));
    let storage = service(&dom, "ReplicatedStorage");
    rbx_sim::character::noob(&mut dom, "Template", Some(storage));
    dom.take_changes();
    dom
}

/// Bug 1: the server moving whole folders of rigs and cars into
/// ServerStorage mid-play takes them out of both worlds; nothing panics.
#[test]
fn reparenting_big_folders_out_of_workspace() {
    let dom = crowd(
        24,
        12,
        r#"
task.wait(2)
workspace.NPCs.Parent = game:GetService("ServerStorage")
task.wait(0.5)
workspace.Cars.Parent = game:GetService("ServerStorage")
task.wait(0.5)
print("moved", workspace:FindFirstChild("NPCs") == nil, workspace:FindFirstChild("Cars") == nil)
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(4.0);
    let out = lines(&mut session);
    assert!(out.iter().any(|l| l == "moved true true"), "{out:#?}");
    let client = session.clients[0].sim.dom();
    let workspace = service(&client, "Workspace");
    let names: Vec<String> = client
        .get(workspace)
        .unwrap()
        .children()
        .iter()
        .filter_map(|c| client.get(*c).map(|i| i.name().to_string()))
        .collect();
    assert!(
        !names.iter().any(|n| n == "NPCs" || n == "Cars"),
        "{names:?}"
    );
}

/// Bug 3: the server seating a player's character (`Seat:Sit`) holds: the
/// client's own reports from before the seat reached it don't undo it, and
/// the client's humanoid goes Seated as in Roblox.
#[test]
fn a_server_sit_holds_on_a_client_character() {
    let dom = place(
        r#"
local seat = Instance.new("Seat")
seat.Anchored = true
seat.Size = Vector3.new(2, 1, 2)
seat.CFrame = CFrame.new(12, 1, 12)
seat.Parent = workspace
game:GetService("Players").PlayerAdded:Connect(function(player)
	local char = player.CharacterAdded:Wait()
	local hum = char:WaitForChild("Humanoid")
	task.wait(2)
	seat:Sit(hum)
	for _, t in { 0.05, 0.5, 2 } do
		task.wait(t)
		print("occupant", seat.Occupant == hum, hum.Sit)
	end
end)
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    // A little latency, as any real link has: the client's reports from
    // before the seat reached it are still on their way.
    let way = rbx_sim::link::Way {
        latency: 0.03,
        jitter: 0.0,
        loss: 0.0,
    };
    session.set_network(rbx_sim::link::Network { down: way, up: way });
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(5.5);
    let out = lines(&mut session);
    let held: Vec<&String> = out.iter().filter(|l| l.starts_with("occupant")).collect();
    assert_eq!(held, ["occupant true true"; 3], "{out:#?}");
    let client = session.clients[0].sim.dom();
    let humanoid = find(&client, service(&client, "Workspace"), "Humanoid").expect("a humanoid");
    assert_eq!(
        client.get(humanoid).unwrap().properties().get("Sit"),
        Some(&Variant::Bool(true))
    );
}
