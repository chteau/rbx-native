//! The character of a game that has none of its own, closed off from
//! Roblox: ours, on the rig the place asks for, moving. One test, for a
//! process is closed off for good.

use std::time::{Duration, Instant};

use rbx_dom::{Variant, WeakDom};
use rbx_player::bundle::{self, Bundle, Meta};
use rbx_player::game::{Game, Start};
use rbx_player::store::close_off;

const PROBE: &str = r#"
local character = game:GetService("Players").LocalPlayer.Character
	or game:GetService("Players").LocalPlayer.CharacterAdded:Wait()
local humanoid = character:WaitForChild("Humanoid")
local animator = humanoid:WaitForChild("Animator")
task.wait(1)
local lengths = 0
for _, track in animator:GetPlayingAnimationTracks() do
	lengths += track.Length
end
print("rig", humanoid.RigType.Name, character:FindFirstChild("UpperTorso") ~= nil)
local root = character.HumanoidRootPart
local ignore = RaycastParams.new()
ignore.FilterDescendantsInstances = { character }
local floor = workspace:Raycast(root.Position, Vector3.new(0, -20, 0), ignore)
print("stands", floor and math.abs(floor.Distance - 3) < 0.1, floor and floor.Distance)
local hand = character:FindFirstChild("LeftHand") or character["Left Arm"]
print("arm", hand.ClassName, "moves", lengths > 1)
local neutral = Color3.fromRGB(163, 162, 165)
print("colored", character.Head.Color ~= neutral and character.Head.Color == hand.Color, character.Head.Color)
print("done")
"#;

/// A server's: an NPC made from a description, in the colours it names.
const NPC: &str = r#"
local Players = game:GetService("Players")
local look = Instance.new("HumanoidDescription")
look.TorsoColor = Color3.fromRGB(255, 0, 0)
local r15 = Players:CreateHumanoidModelFromDescription(look, Enum.HumanoidRigType.R15)
local r6 = Players:CreateHumanoidModelFromDescription(look, Enum.HumanoidRigType.R6)
print("npc", r15.UpperTorso.Color == look.TorsoColor, r6.Torso.Color == look.TorsoColor, r15.Humanoid.RigType.Name, r6.Humanoid.RigType.Name)
local theirs = Players:GetHumanoidDescriptionFromUserId(1)
print("look", theirs.ClassName, theirs.HeadColor)
"#;

/// A place on `kind` of rig with a script that says what it was given.
fn place(kind: u32) -> Vec<u8> {
    let mut dom = rbx_sim::conformance::bare_place();
    let root = |dom: &WeakDom, class: &str| {
        let mut roots = dom.root_refs().iter().copied();
        roots.find(|r| dom.get(*r).unwrap().class() == class)
    };
    let player = root(&dom, "StarterPlayer").unwrap();
    dom.set_property(player, "GameSettingsAvatar", Variant::Enum(kind))
        .unwrap();
    let scripts = dom.get(player).unwrap().children()[0];
    let script = dom.new_instance("LocalScript", "Probe", Some(scripts));
    dom.set_property(script, "Source", Variant::String(PROBE.into()))
        .unwrap();
    let scripts = root(&dom, "ServerScriptService").unwrap();
    let script = dom.new_instance("Script", "Npc", Some(scripts));
    dom.set_property(script, "Source", Variant::String(NPC.into()))
        .unwrap();
    rbx_binary::serialize(&dom).unwrap()
}

fn printed(place: Vec<u8>) -> Vec<String> {
    let game = Game::start(place, Start::default()).unwrap();
    let mut printed = Vec::new();
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(60) {
        while let Some(frame) = game.frame() {
            assert_eq!(frame.ended, None);
            printed.extend(frame.output);
        }
        if printed.iter().any(|line| line.contains("done")) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    printed
}

#[test]
fn players_get_our_character_on_the_rig_the_place_asks_for() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("game");
    let bytes = bundle::write(&Meta::default(), &place(1), &[]).unwrap();
    std::fs::write(&path, bytes).unwrap();
    assert!(close_off(&Bundle::open(&path).unwrap()));

    // `GameAvatarType`: R6, R15, and the player's choice.
    for (kind, rig, mesh) in [
        (0, "rig R6 false", "arm Part moves true"),
        (1, "rig R15 true", "arm MeshPart moves true"),
        (2, "rig R15 true", "arm MeshPart moves true"),
    ] {
        let printed = printed(place(kind));
        for line in [
            rig,
            mesh,
            "stands true",
            "colored true",
            "npc true true R15 R6",
            "look HumanoidDescription",
        ] {
            let found = printed.iter().any(|l| l.contains(line));
            assert!(found, "{kind}: no {line} in {printed:#?}");
        }
        let failed = printed.iter().find(|l| l.contains("Failed to load"));
        assert_eq!(failed, None);
    }
}
