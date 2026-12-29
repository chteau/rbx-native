//! Bugs a game hit while driving the engine from its own scripts: pivoting
//! a welded model every frame, toggling `Script.Enabled`, seating and
//! prompt holds started by code, and box overlap queries.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session};

/// A bare place with `client` as a LocalScript in StarterPlayerScripts and
/// each `(name, source)` of `server` as a Script in ServerScriptService.
fn place(client: &str, server: &[(&str, &str)]) -> WeakDom {
    let mut dom = conformance::bare_place();
    let find = |dom: &WeakDom, class: &str| {
        dom.root_refs()
            .iter()
            .copied()
            .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
    };
    if !client.is_empty() {
        let starter = find(&dom, "StarterPlayer").expect("StarterPlayer");
        let scripts = dom
            .get(starter)
            .and_then(|s| {
                s.children().iter().copied().find(|c| {
                    dom.get(*c)
                        .is_some_and(|i| i.class() == "StarterPlayerScripts")
                })
            })
            .expect("StarterPlayerScripts");
        let local = dom.new_instance("LocalScript", "Probe", Some(scripts));
        let _ = dom.set_property(local, "Source", Variant::String(client.into()));
    }
    let sss = find(&dom, "ServerScriptService").expect("ServerScriptService");
    for (name, source) in server {
        let script = dom.new_instance("Script", name, Some(sss));
        let _ = dom.set_property(script, "Source", Variant::String((*source).into()));
    }
    dom.take_changes();
    dom
}

fn play(client: &str, server: &[(&str, &str)], seconds: f64) -> Vec<String> {
    let mut session = Session::new(place(client, server)).expect("the place runs");
    session.set_fetcher(std::sync::Arc::new(rbx_assets::MemoryFetcher::new()));
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(seconds);
    session
        .take_output()
        .into_iter()
        .flat_map(|(_, o)| o.lines().to_vec())
        .collect()
}

fn has(out: &[String], line: &str) {
    assert!(out.iter().any(|l| l == line), "{line}: {out:?}");
}

/// An anchored model of welded parts, pivoted every Heartbeat by a turn
/// and a step, moves rigidly and lands where the same CFrame maths puts
/// it, as in Roblox; ours drifted to NaN within about a second.
#[test]
fn pivoting_a_welded_model_every_frame_stays_exact() {
    let out = play(
        "",
        &[(
            "Car",
            r#"
local car = Instance.new("Model")
local body = Instance.new("Part")
body.Anchored = true
body.Size = Vector3.new(6, 1, 10)
body.CFrame = CFrame.new(0, 20, 0) * CFrame.Angles(0, 0.4, 0)
body.Parent = car
local parts = {}
for i, offset in { Vector3.new(3, -1, 4), Vector3.new(-3, -1, 4), Vector3.new(0, 1.5, -2) } do
    local p = Instance.new("Part")
    p.Size = Vector3.new(1, 2, 2)
    p.CFrame = body.CFrame * CFrame.new(offset) * CFrame.Angles(0.3 * i, 0, 0.2)
    p.Parent = car
    local weld = Instance.new("WeldConstraint")
    weld.Part0 = body
    weld.Part1 = p
    weld.Parent = p
    parts[i] = { p, body.CFrame:ToObjectSpace(p.CFrame) }
end
car.PrimaryPart = body
car.Parent = workspace
local step = CFrame.new(0.3, 0, -0.7) * CFrame.Angles(0.01, 0.05, 0.02)
local expected = car:GetPivot()
local frames = 0
local connection
connection = game:GetService("RunService").Heartbeat:Connect(function()
    expected = expected * step
    car:PivotTo(car:GetPivot() * step)
    frames += 1
    if frames < 120 then
        return
    end
    connection:Disconnect()
    local pivot = car:GetPivot()
    print("off", (pivot.Position - expected.Position).Magnitude < 0.01)
    local rigid = true
    for _, entry in parts do
        local relative = body.CFrame:ToObjectSpace(entry[1].CFrame)
        -- Written so a NaN fails it.
        if not ((relative.Position - entry[2].Position).Magnitude < 0.01
            and relative.LookVector:Dot(entry[2].LookVector) > 0.9999) then
            rigid = false
        end
    end
    print("rigid", rigid)
end)
"#,
        )],
        3.0,
    );
    has(&out, "off true");
    has(&out, "rigid true");
}

/// Disabling a script stops its threads and disconnects what it
/// connected; enabling it again runs it fresh, once. Ours re-ran it with
/// the old connections and loops still alive.
#[test]
fn toggling_script_enabled_runs_it_fresh() {
    let out = play(
        "",
        &[
            (
                "Target",
                r#"
print("started")
workspace:GetAttributeChangedSignal("Ping"):Connect(function()
    print("ping", workspace:GetAttribute("Ping"))
end)
local counter = game:GetService("ReplicatedStorage")
while task.wait(0.05) do
    counter:SetAttribute("Ticks", (counter:GetAttribute("Ticks") or 0) + 1)
end
"#,
            ),
            (
                "Toggle",
                r#"
local target = script.Parent:WaitForChild("Target")
task.wait(0.5)
target.Enabled = false
local counter = game:GetService("ReplicatedStorage")
local ticks = counter:GetAttribute("Ticks")
workspace:SetAttribute("Ping", 1)
task.wait(0.5)
print("stopped", counter:GetAttribute("Ticks") == ticks)
target.Enabled = true
task.wait(0.2)
workspace:SetAttribute("Ping", 2)
"#,
            ),
        ],
        2.0,
    );
    let count = |line: &str| out.iter().filter(|l| *l == line).count();
    assert_eq!(count("started"), 2, "{out:?}");
    assert_eq!(count("ping 1"), 0, "{out:?}");
    assert_eq!(count("ping 2"), 1, "{out:?}");
    has(&out, "stopped true");
}

/// `Seat:Sit` from a server script seats the player's character: a
/// SeatWeld from the seat to its root, `Occupant`, `Sit` and `SeatPart`, as
/// Studio 0.751 does.
#[test]
fn seat_sit_from_the_server_seats_a_players_character() {
    let out = play(
        "",
        &[(
            "Seat",
            r#"
local seat = Instance.new("Seat")
seat.Anchored = true
seat.Position = Vector3.new(20, 1, 20)
seat.Parent = workspace
local player = game:GetService("Players").PlayerAdded:Wait()
local character = player.Character or player.CharacterAdded:Wait()
local humanoid = character:WaitForChild("Humanoid")
task.wait(0.5)
seat:Sit(humanoid)
task.wait(0.5)
local weld = seat:FindFirstChild("SeatWeld")
print("seated", seat.Occupant == humanoid, humanoid.Sit, humanoid.SeatPart == seat)
print("weld", weld ~= nil and weld.Part0 == seat and weld.Part1 == character.HumanoidRootPart)
print("near", (character.HumanoidRootPart.Position - seat.Position).Magnitude < 4)
"#,
        )],
        3.0,
    );
    has(&out, "seated true true true");
    has(&out, "weld true");
    has(&out, "near true");
}

/// `InputHoldBegin` from a LocalScript holds a shown prompt:
/// PromptButtonHoldBegan at once, then Triggered on the client and the
/// server after its `HoldDuration`. Studio 0.751 ignores it on a prompt it
/// isn't showing (out of reach, or another one on the same key closer).
#[test]
fn prompt_hold_from_a_local_script_triggers_it() {
    let out = play(
        r#"
local prompt = workspace:WaitForChild("Box"):WaitForChild("ProximityPrompt")
local started = 0
prompt.PromptButtonHoldBegan:Connect(function()
    started = time()
    print("client hold")
end)
prompt.Triggered:Connect(function()
    print("client triggered", time() - started >= 0.25)
end)
task.wait(1)
prompt:InputHoldBegin()
task.wait(0.6)
prompt:InputHoldEnd()
"#,
        &[(
            "Prompt",
            r#"
local player = game:GetService("Players").PlayerAdded:Wait()
local character = player.Character or player.CharacterAdded:Wait()
local root = character:WaitForChild("HumanoidRootPart")
local box = Instance.new("Part")
box.Name = "Box"
box.Anchored = true
box.Position = root.Position + Vector3.new(0, 0, -4)
local prompt = Instance.new("ProximityPrompt")
prompt.HoldDuration = 0.3
prompt.Parent = box
prompt.Triggered:Connect(function(who)
    print("server triggered", who == player)
end)
box.Parent = workspace
"#,
        )],
        3.0,
    );
    has(&out, "client hold");
    has(&out, "client triggered true");
    has(&out, "server triggered true");
}

/// `GetPartBoundsInBox` answers with the parts whose bounds meet the box,
/// on Workspace and on a WorldModel, from a server script.
#[test]
fn get_part_bounds_in_box_returns_the_parts() {
    let out = play(
        "",
        &[(
            "Query",
            r#"
local function part(parent, position)
    local p = Instance.new("Part")
    p.Anchored = true
    p.Size = Vector3.new(4, 4, 4)
    p.Position = position
    p.Parent = parent
    return p
end
local inWorld = part(workspace, Vector3.new(0, 50, 0))
local model = Instance.new("WorldModel")
model.Parent = workspace
local inModel = part(model, Vector3.new(100, 50, 0))
task.wait()
local found = workspace:GetPartBoundsInBox(CFrame.new(0, 50, 0), Vector3.new(1, 1, 1))
print("workspace", typeof(found), #found, found[1] == inWorld)
local inside = model:GetPartBoundsInBox(CFrame.new(100, 50, 0), Vector3.new(1, 1, 1))
print("worldmodel", typeof(inside), #inside, inside[1] == inModel)
"#,
        )],
        1.0,
    );
    has(&out, "workspace table 1 true");
    has(&out, "worldmodel table 1 true");
}

/// A value in `shared` that was there when a script loaded reads what it is
/// now, not what it was then, as `_G`'s does.
#[test]
fn shared_reads_what_another_script_wrote_since() {
    let out = play(
        "",
        &[
            (
                "Reader",
                r#"
if script.Name == "Reader" then return end
print("reader", shared.score, shared.state.round)
task.wait(0.5)
print("reader later", shared.score, shared.state.round)
"#,
            ),
            (
                "Writer",
                r#"
shared.score = 1
shared.state = { round = 1 }
local late = script.Parent.Reader:Clone()
late.Name = "Late"
late.Parent = script.Parent
task.wait(0.2)
shared.score = 2
shared.state = { round = 2 }
"#,
            ),
        ],
        1.5,
    );
    has(&out, "reader 1 1");
    has(&out, "reader later 2 2");
}
