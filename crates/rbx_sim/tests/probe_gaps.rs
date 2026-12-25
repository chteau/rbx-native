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

fn place_with(server: &str, client: &str) -> WeakDom {
    let mut dom = place(server);
    let starter = service(&dom, "StarterPlayer");
    let found = dom.get(starter).and_then(|s| {
        s.children().iter().copied().find(|c| {
            dom.get(*c)
                .is_some_and(|i| i.class() == "StarterPlayerScripts")
        })
    });
    let scripts = found.unwrap_or_else(|| {
        dom.new_instance(
            "StarterPlayerScripts",
            "StarterPlayerScripts",
            Some(starter),
        )
    });
    let local = dom.new_instance("LocalScript", "Client", Some(scripts));
    let _ = dom.set_property(local, "Source", Variant::String(client.into()));
    dom.take_changes();
    dom
}

/// `server` with the conformance `Harness` in scope (its plain-part
/// characters).
fn with_harness(server: &str) -> String {
    format!(
        "local Harness = (function()\n{}\nend)()\n{server}",
        include_str!("../conformance/tests/Harness.luau")
    )
}

fn run(server: &str, seconds: f64) -> Vec<String> {
    let mut session = Session::new(place(server)).expect("the place runs");
    session.start();
    session.run_for(seconds);
    lines(&mut session)
}

fn lines(session: &mut Session) -> Vec<String> {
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

/// A client's PlayerGui holds Roblox's own `Freecam`, `Chat` and
/// `BubbleChat` ScreenGuis, enabled and under the top bar, which the server
/// doesn't see; a shown prompt's card isn't in it (it's in CoreGui).
#[test]
fn a_player_gui_holds_robloxs_screens_and_no_prompt_card() {
    let dom = place_with(
        r#"
local player = game:GetService("Players").PlayerAdded:Wait()
local character = player.Character or player.CharacterAdded:Wait()
local part = Instance.new("Part")
part.Anchored = true
part.Position = character:WaitForChild("HumanoidRootPart").Position + Vector3.new(0, 0, -3)
part.Parent = workspace
Instance.new("ProximityPrompt").Parent = part
task.wait(2)
print("server", #player.PlayerGui:GetChildren())
"#,
        r#"
local shown = false
game:GetService("ProximityPromptService").PromptShown:Connect(function() shown = true end)
task.wait(2)
local gui = game:GetService("Players").LocalPlayer.PlayerGui
local names = {}
for _, screen in gui:GetChildren() do
	local inset = game:GetService("GuiService"):GetGuiInset()
	local full = workspace.CurrentCamera.ViewportSize - Vector2.new(0, inset.Y)
	table.insert(names, string.format("%s %s %s %s", screen.Name, tostring(screen.Enabled), tostring(screen.IgnoreGuiInset), tostring(screen.AbsoluteSize == full)))
end
table.sort(names)
print("client", shown, table.concat(names, ", "))
"#,
    );
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(4.0);
    let out = lines(&mut session);
    assert!(out.iter().any(|l| l == "server 0"), "{out:#?}");
    assert!(
        out.iter().any(|l| l
            == "client true BubbleChat true false true, Chat true false true, Freecam true false true"),
        "{out:#?}"
    );
}

/// A rig with hip rig attachments rests its thighs on the seat: Studio's
/// default R15 (hips 1 under the root, upper legs 0.9727 deep) gets a
/// SeatWeld C1 of 1.486 down and its root 1.986 over the seat's centre. One
/// without them keeps the 0.5 the HumanoidSeat golden has.
#[test]
fn a_seated_rig_sits_on_its_hips() {
    let out = run(
        &with_harness(
            r#"
Harness.floor(Vector3.zero, Vector3.new(200, 2, 200))
local function sit(hips, x)
	local seat = Instance.new("Seat")
	seat.Anchored, seat.Size, seat.CFrame = true, Vector3.new(2, 1, 2), CFrame.new(x, 3, 0)
	seat.Parent = workspace
	local model, humanoid, root = Harness.character(Vector3.new(x, 0, 8), "R15")
	if hips then
		for _, side in { -1, 1 } do
			local a = Instance.new("Attachment")
			a.Name = if side < 0 then "LeftHipRigAttachment" else "RightHipRigAttachment"
			a.Position = Vector3.new(side * 0.5, -0.2, 0)
			a.Parent = model.LowerTorso
			local leg = if side < 0 then model.LeftUpperLeg else model.RightUpperLeg
			leg.Size = Vector3.new(leg.Size.X, leg.Size.Y, 0.9727)
		end
	end
	task.wait(0.5)
	seat:Sit(humanoid)
	task.wait(0.5)
	local c1 = seat.SeatWeld.C1.Position
	local offset = seat.CFrame:ToObjectSpace(root.CFrame).Position
	print(string.format("seat %s %.3f %.3f", tostring(hips), c1.Y, offset.Y))
end
sit(false, 0)
sit(true, 20)
"#,
        ),
        3.0,
    );
    assert!(
        out.iter().any(|l| l == "seat false -0.500 1.000"),
        "{out:#?}"
    );
    assert!(
        out.iter().any(|l| l == "seat true -1.486 1.986"),
        "{out:#?}"
    );
}

/// `MoveTo` 30 studs off at WalkSpeed 16: `MoveToFinished(true)` after
/// 1.85 s of game time, 0.68 studs short, Studio's numbers. (The probe's
/// miss in Local Run was the server running slow against the wall clock,
/// not the arrival.)
#[test]
fn move_to_finishes_when_studio_does() {
    let out = run(
        &with_harness(
            r#"
Harness.floor(Vector3.zero, Vector3.new(200, 2, 200))
local _, humanoid, root = Harness.character(Vector3.zero, "R15")
task.wait(2)
local target = root.Position + Vector3.new(30, 0, 0)
local started, finished = time(), nil
humanoid.MoveToFinished:Connect(function(reached) finished = { reached, time() - started } end)
humanoid:MoveTo(target)
-- Read as the probe does: on the heartbeat after the event.
while not finished do game:GetService("RunService").Heartbeat:Wait() end
local flat = (root.Position - target) * Vector3.new(1, 0, 1)
print(string.format("finished %s %.2f %.2f", tostring(finished[1]), finished[2], flat.Magnitude))
"#,
        ),
        6.0,
    );
    let line = out
        .iter()
        .find(|l| l.starts_with("finished "))
        .expect("MoveToFinished");
    let fields: Vec<&str> = line.split(' ').collect();
    let after: f64 = fields[2].parse().unwrap();
    let short: f64 = fields[3].parse().unwrap();
    assert_eq!(fields[1], "true", "{line}");
    assert!((after - 1.85).abs() < 0.05, "{line}");
    assert!((short - 0.677).abs() < 0.1, "{line}");
}

/// A character its client simulates loses its joints on the server too:
/// the client's `Dead` can get there before the server's own look at
/// `Health`. Studio reads 0 joints one frame after `Health = 0`.
#[test]
fn a_client_owned_character_loses_its_joints_on_death() {
    let dom = place(&with_harness(
        r#"
Harness.floor(Vector3.zero, Vector3.new(200, 2, 200))
local player = game:GetService("Players").PlayerAdded:Wait()
local model, humanoid, root = Harness.character(Vector3.new(12, 0, 0), "R15")
root:SetNetworkOwner(player)
task.wait(1)
local function motors()
	local n = 0
	for _, d in model:GetDescendants() do
		if d:IsA("Motor6D") then n += 1 end
	end
	return n
end
print("owner", root:GetNetworkOwner() == player, motors())
humanoid.Health = 0
task.wait(0.5)
print("dead", humanoid:GetState().Name, motors(), model.LeftHand.CanCollide)
"#,
    ));
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(3.0);
    let out = lines(&mut session);
    assert!(out.iter().any(|l| l == "owner true 15"), "{out:#?}");
    assert!(out.iter().any(|l| l == "dead Dead 0 true"), "{out:#?}");
}
