//! What a script holds goes on taking reads and writes once it left the
//! game, as in Roblox: destroyed by the server, streamed out, respawned.

mod common;

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_sim::{conformance, Session};

fn service(dom: &WeakDom, class: &str) -> Ref {
    *dom.root_refs()
        .iter()
        .find(|r| dom.get(**r).is_some_and(|i| i.class() == class))
        .expect(class)
}

/// A one-player session of `server` and `client` (a LocalScript in
/// ReplicatedFirst) after `seconds`, and what they printed.
fn play(streaming: bool, server: &str, client: &str, seconds: f64) -> (Vec<String>, Session) {
    let mut dom = conformance::bare_place();
    let workspace = service(&dom, "Workspace");
    let _ = dom.set_property(workspace, "StreamingEnabled", Variant::Bool(streaming));
    let _ = dom.set_property(workspace, "StreamOutBehavior", Variant::Enum(2));
    for (class, holder, source) in [
        ("Script", "ServerScriptService", server),
        ("LocalScript", "ReplicatedFirst", client),
    ] {
        let holder = service(&dom, holder);
        let script = dom.new_instance(class, class, Some(holder));
        let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    }
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(seconds);
    let lines = session
        .take_output()
        .into_iter()
        .flat_map(|(_, o)| o.lines().to_vec())
        .filter(|l| !common::animation_warning(l))
        .collect();
    (lines, session)
}

/// Writes to every joint and part of a character that a respawn replaced.
/// The handles are taken one by one while others come and go, so some are
/// made as the collector is busy with an older one of the same instance.
#[test]
fn a_replaced_character_takes_writes() {
    for streaming in [false, true] {
        let (out, _) = play(
            streaming,
            r#"
game:GetService("Players").PlayerAdded:Connect(function(player)
    for _ = 1, 3 do task.wait(2) player:LoadCharacter() end
end)
"#,
            r#"
local player = game:GetService("Players").LocalPlayer
local gone = 0
player.CharacterAdded:Connect(function(character)
    character:WaitForChild("HumanoidRootPart")
    task.wait(0.2)
    local held = {}
    for i = 1, #character:GetDescendants() do
        for k = 1, 20 do local junk = table.create(1000, k) end
        held[i] = character:GetDescendants()[i]
    end
    character.AncestryChanged:Connect(function()
        if character.Parent then return end
        task.wait(0.1)
        gone += 1
        for _, d in held do
            d.Name = "x"
            if d:IsA("Motor6D") then
                d.C0 = CFrame.new(1, 2, 3)
                assert(d.C0 == CFrame.new(1, 2, 3))
            end
            if d:IsA("BasePart") then
                Instance.new("Folder").Parent = d
                d:SetAttribute("A", 1)
                d.CFrame = CFrame.new(0, 5, 0)
            end
            assert(d.Parent == nil and d.Name == "x")
        end
        assert(not pcall(function() character.Parent = workspace end))
        print("gone", gone)
    end)
end)
"#,
            7.0,
        );
        assert_eq!(out, ["gone 1", "gone 2", "gone 3"], "streaming {streaming}");
    }
}

/// A streamed-out part is parented to nil with its insides, takes writes,
/// and is the same object with the server's values when it streams back in.
/// Destroyed on the server while it's out, its Parent locks.
#[test]
fn a_streamed_out_part_takes_writes_and_comes_back() {
    let (out, _) = play(
        true,
        r#"
local car = Instance.new("Part")
car.Name = "Car"
car.Anchored = true
car.Position = Vector3.new(20, 5, 0)
local motor = Instance.new("Motor6D")
motor.Name = "Motor"
motor.Parent = car
car.Parent = workspace
task.wait(3)
car.Position = Vector3.new(5000, 5, 0)
task.wait(3)
car.Position = Vector3.new(20, 5, 0)
task.wait(3)
car.Position = Vector3.new(5000, 5, 0)
task.wait(3)
car:Destroy()
"#,
        r#"
local car = workspace:WaitForChild("Car")
local motor = car:WaitForChild("Motor")
local function out()
    while car.Parent do car.AncestryChanged:Wait() end
    motor.C0 = CFrame.new(1, 2, 3)
    car.Name = "Mine"
    local folder = Instance.new("Folder")
    folder.Parent = car
    print("out", motor.C0.Position, motor.Parent == car, folder.Parent == car, car.Name)
end
out()
while not car.Parent do car.AncestryChanged:Wait() end
task.wait()
print("back", workspace:FindFirstChild("Car") == car, motor.Parent == car, motor.C0.Position)
out()
motor.Destroying:Wait()
task.wait()
motor.C0 = CFrame.new(4, 5, 6)
Instance.new("Folder").Parent = car
print("destroyed", motor.C0.Position, motor.Parent, pcall(function() car.Parent = workspace end))
"#,
        14.0,
    );
    assert_eq!(
        out,
        [
            "out 1, 2, 3 true true Mine",
            "back true true 0, 0, 0",
            "out 1, 2, 3 true true Mine",
            "destroyed 4, 5, 6 nil false The Parent property of Mine is locked, current parent: NULL, new parent Workspace",
        ]
    );
}

/// What the engine itself replaces (a tool's grip) lives on for the script
/// holding it, and is let go when none does.
#[test]
fn a_dropped_grip_takes_writes_and_is_let_go() {
    let (out, session) = play(
        false,
        r#"
local player = game:GetService("Players").PlayerAdded:Wait()
local character = player.Character or player.CharacterAdded:Wait()
task.wait(1)
local tool = Instance.new("Tool")
local handle = Instance.new("Part")
handle.Name = "Handle"
handle.Parent = tool
tool.Parent = character
task.wait(0.5)
local grip = character:FindFirstChild("RightGrip", true)
tool.Parent = player.Backpack
task.wait(0.5)
grip.C0 = CFrame.new(1, 2, 3)
print("grip", grip.Parent, grip.C0.Position)
grip = nil
for i = 1, 200 do table.create(100000, i) if i % 20 == 0 then task.wait() end end
"#,
        "",
        4.0,
    );
    assert_eq!(out, ["grip nil 1, 2, 3"]);
    let dom = session.server.dom();
    let left = (0..dom.next_ref())
        .map(Ref::new)
        .filter(|r| dom.destroyed(*r).is_some_and(|i| i.name() == "RightGrip"))
        .count();
    assert_eq!(left, 0);
}
