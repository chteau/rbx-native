//! Humanoids against what places set on them: collision groups, spawn
//! placement and content properties.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session, Simulation};

fn place(source: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let sss = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "ServerScriptService")
        })
        .expect("ServerScriptService");
    let script = dom.new_instance("Script", "Test", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    dom
}

fn run(source: &str, seconds: f64) -> Vec<String> {
    run_in(place(source), seconds)
}

fn run_in(dom: WeakDom, seconds: f64) -> Vec<String> {
    let mut sim = Simulation::new(dom).expect("the place runs");
    sim.start();
    let mut lines = sim.take_output().lines().to_vec();
    for _ in 0..(seconds * rbx_sim::FRAME_HZ) as usize {
        sim.step();
        lines.extend(sim.take_output().lines().iter().cloned());
    }
    lines
}

/// Two noobs in Workspace, all their parts in a group that doesn't collide
/// with itself, B dropped onto A, A walking off.
fn stacked(root_collide: &str) -> Vec<String> {
    let src = format!(
        r#"
local PhysicsService = game:GetService("PhysicsService")
PhysicsService:RegisterCollisionGroup("NPC")
PhysicsService:CollisionGroupSetCollidable("NPC", "NPC", false)
local a, b = workspace.A, workspace.B
for _, m in {{ a, b }} do
    for _, p in m:GetDescendants() do
        if p:IsA("BasePart") then p.CollisionGroup = "NPC" end
    end
    m.HumanoidRootPart.CanQuery = true
    local collide = {root_collide}
    if collide ~= nil then m.HumanoidRootPart.CanCollide = collide end
end
a:PivotTo(CFrame.new(0, 3, 0))
b:PivotTo(CFrame.new(0, 8, 0))
task.wait(0.5)
print(string.format("held %.1f", b.HumanoidRootPart.Position.Y))
a.Humanoid:MoveTo(Vector3.new(20, 0, 0))
local top, low = -1e9, 1e9
for i = 1, 180 do
    task.wait()
    for _, m in {{ a, b }} do
        top = math.max(top, m.HumanoidRootPart.Position.Y)
        low = math.min(low, m.HumanoidRootPart.Position.Y)
    end
end
print(string.format("top %.1f low %.1f", top, low))
"#
    );
    let mut dom = place(&src);
    let workspace = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
        .expect("Workspace");
    for name in ["A", "B"] {
        let model = rbx_sim::character::noob(&mut dom, name, Some(workspace));
        rbx_sim::character::finish(&mut dom, model, false);
    }
    dom.take_changes();
    run_in(dom, 5.0)
}

/// Roblox's humanoid never stands on a part its root can't collide with:
/// the noob dropped on top falls through the one below (same group, not
/// collidable with itself), whether or not their roots collide. Ours stood
/// it on the lower one's head, and a pair walking through each other
/// launched (y 8 to 360) with the lower one pushed through the floor.
#[test]
fn a_humanoid_never_stands_on_a_part_its_root_cannot_touch() {
    for collide in ["nil", "false"] {
        let out = stacked(collide);
        let read = |key: &str, at: usize| {
            out.iter()
                .find(|l| l.starts_with(key))
                .and_then(|l| l.split(' ').nth(at))
                .and_then(|n| n.parse::<f64>().ok())
                .unwrap_or_else(|| panic!("{key}: {out:?}"))
        };
        assert!(read("held", 1) < 5.0, "root CanCollide {collide}: {out:?}");
        assert!(read("top", 1) < 10.0, "root CanCollide {collide}: {out:?}");
        assert!(read("top", 3) > 1.0, "root CanCollide {collide}: {out:?}");
    }
}

/// `MeshPart.TextureID` and `TextureContent` are one property in Roblox: a
/// write to either reads back through the other. Ours kept a stale
/// `TextureContent` (one a file stored) after a write to `TextureID`.
#[test]
fn a_texture_id_and_its_content_are_one_property() {
    let out = run(
        r#"
local p = Instance.new("MeshPart")
p.TextureContent = Content.fromUri("rbxassetid://93624686488391")
p.TextureID = "rbxassetid://137463081965382"
print("id", p.TextureID, p.TextureContent.Uri)
p.TextureContent = Content.fromUri("rbxassetid://5")
print("content", p.TextureID, p.TextureContent.Uri)
p.TextureID = ""
print("cleared", p.TextureID, tostring(p.TextureContent.SourceType))
local d = Instance.new("Decal")
d.Texture = "rbxassetid://7"
print("decal", d.TextureContent.Uri)
local s = Instance.new("Sound")
s.AudioContent = Content.fromUri("rbxassetid://8")
print("sound", s.SoundId)
"#,
        0.1,
    );
    let want = [
        "id rbxassetid://137463081965382 rbxassetid://137463081965382",
        "content rbxassetid://5 rbxassetid://5",
        "cleared  Enum.ContentSourceType.None",
        "decal rbxassetid://7",
        "sound rbxassetid://8",
    ];
    for line in want {
        assert!(out.iter().any(|l| l == line), "{line}: {out:?}");
    }
}

const SPAWNED: &str = r#"
local loads = 0
game:GetService("Players").PlayerAdded:Connect(function(player)
    player.CharacterAdded:Connect(function(c)
        loads += 1
        local root = c:WaitForChild("HumanoidRootPart")
        print(string.format("added %d %s %.0f %.0f", loads, tostring(c.Parent), root.Position.X, root.Position.Z))
        c:PivotTo(CFrame.new(100, 20, 100))
        task.delay(1, function()
            print(string.format("later %d %.0f %.0f", loads, root.Position.X, root.Position.Z))
        end)
    end)
    task.delay(3, function()
        player:LoadCharacter()
    end)
end)
"#;

/// Where `CharacterAdded` sees the character, and whether a PivotTo there
/// sticks, as Studio 0.751 measured it on the first spawn and a
/// `LoadCharacter`: deferred signals see it on its SpawnLocation in
/// Workspace and the pivot holds; immediate ones see it unparented and the
/// spawn moves it afterwards.
fn spawned(behavior: u32) -> Vec<String> {
    let mut dom = place(SPAWNED);
    let workspace = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
        .expect("Workspace");
    let _ = dom.set_property(workspace, "SignalBehavior2", Variant::Enum(behavior));
    // Only this spawn: the bare place's own one goes off.
    let others: Vec<_> = dom
        .get(workspace)
        .map(|w| w.children().to_vec())
        .unwrap_or_default()
        .into_iter()
        .filter(|r| dom.get(*r).is_some_and(|i| i.class() == "SpawnLocation"))
        .collect();
    for other in others {
        let _ = dom.set_property(other, "Enabled", Variant::Bool(false));
    }
    let spawn = dom.new_instance("SpawnLocation", "SpawnLocation", Some(workspace));
    for (key, value) in [
        ("Anchored", Variant::Bool(true)),
        ("Neutral", Variant::Bool(true)),
        (
            "Size",
            Variant::Vector3(rbx_dom::Vector3Data {
                x: 6.0,
                y: 1.0,
                z: 6.0,
            }),
        ),
        (
            "CFrame",
            Variant::CFrame(rbx_dom::CFrameData {
                position: rbx_dom::Vector3Data {
                    x: 40.0,
                    y: 0.5,
                    z: -30.0,
                },
                rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            }),
        ),
    ] {
        let _ = dom.set_property(spawn, key, value);
    }
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(6.0);
    session
        .take_output()
        .into_iter()
        .flat_map(|(_, o)| o.lines().to_vec())
        .collect()
}

#[test]
fn deferred_character_added_sees_the_character_on_its_spawn() {
    let out = spawned(2);
    for load in 1..=2 {
        let added = format!("added {load} Workspace 40 -30");
        let later = format!("later {load} 100 100");
        assert!(out.iter().any(|l| *l == added), "{added}: {out:?}");
        assert!(out.iter().any(|l| *l == later), "{later}: {out:?}");
    }
}

#[test]
fn immediate_character_added_comes_before_the_spawn() {
    let out = spawned(1);
    for load in 1..=2 {
        let added = format!("added {load} nil");
        let later = format!("later {load} 40 -30");
        assert!(
            out.iter().any(|l| l.starts_with(&added)),
            "{added}: {out:?}"
        );
        assert!(out.iter().any(|l| *l == later), "{later}: {out:?}");
    }
}
