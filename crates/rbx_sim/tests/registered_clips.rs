//! `RegisterKeyframeSequence` in a Local Run, as Studio 0.751's Play answers
//! it (see `animation/registered.rs`).

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session};

const MAKE: &str = r#"
local KSP = game:GetService("KeyframeSequenceProvider")
local ACP = game:GetService("AnimationClipProvider")
local function clip(length, turn)
    local s = Instance.new("KeyframeSequence")
    for i = 0, 2 do
        local k = Instance.new("Keyframe")
        k.Time = i * length / 2
        local a = Instance.new("Pose")
        a.Name = "HumanoidRootPart"
        a.Parent = k
        local b = Instance.new("Pose")
        b.Name = "Arm"
        b.CFrame = CFrame.Angles(0, 0, turn * i)
        b.Parent = a
        k.Parent = s
    end
    return s
end
"#;

const SERVER: &str = r#"
local s = clip(1, 0.5)
local id = KSP:RegisterKeyframeSequence(s)
print("id", #id, string.match(id, "^%x+$") == id)
print("same", KSP:RegisterKeyframeSequence(s:Clone()) == id, ACP:RegisterAnimationClip(s) == id)
print("other", KSP:RegisterKeyframeSequence(clip(1, 0.4)) == id)
print("any", #KSP:RegisterKeyframeSequence(nil), #KSP:RegisterKeyframeSequence(workspace))
local back = KSP:GetKeyframeSequenceAsync(id)
print("back", back.ClassName, #back:GetKeyframes(), back == s, back.Parent)
print("active", pcall(KSP.RegisterActiveKeyframeSequence, KSP, s))
local ev = Instance.new("RemoteEvent")
ev.Name = "Ids"
ev.Parent = game.ReplicatedStorage
local function rig(name, theirs)
    local m = Instance.new("Model")
    m.Name = name
    local root = Instance.new("Part")
    root.Name, root.Anchored, root.Parent = "HumanoidRootPart", true, m
    local arm = Instance.new("Part")
    arm.Name, arm.Parent = "Arm", m
    local joint = Instance.new("Motor6D")
    joint.Part0, joint.Part1, joint.Parent = root, arm, arm
    local control = Instance.new("AnimationController")
    control.Parent = m
    local animator = Instance.new("Animator")
    animator.Parent = control
    m.Parent = workspace
    local a = Instance.new("Animation")
    a.AnimationId = theirs
    local track = animator:LoadAnimation(a)
    track:Play(0)
    print(name, "now", track.Length)
    task.wait(0.3)
    print(name, "later", string.format("%.1f", track.Length), joint.Transform ~= CFrame.identity)
end
rig("Mine", id)
ev.OnServerEvent:Connect(function(_, theirs)
    rig("Theirs", theirs)
end)
"#;

const CLIENT: &str = r#"
local ev = game.ReplicatedStorage:WaitForChild("Ids")
local mine = workspace:WaitForChild("Mine")
task.wait(0.1)
local track = mine.AnimationController.Animator:GetPlayingAnimationTracks()[1]
print("client sees", track ~= nil and string.format("%.1f", track.Length))
ev:FireServer(KSP:RegisterKeyframeSequence(clip(0.8, 1)))
"#;

fn place() -> WeakDom {
    let mut dom = conformance::bare_place();
    let root = |dom: &WeakDom, class: &str| {
        let found = |r: &&rbx_dom::Ref| dom.get(**r).is_some_and(|i| i.class() == class);
        dom.root_refs().iter().find(found).copied()
    };
    let scripts = root(&dom, "ServerScriptService").expect("ServerScriptService");
    let player = root(&dom, "StarterPlayer").expect("StarterPlayer");
    let starter = dom.get(player).unwrap().children()[0];
    for (class, parent, body) in [
        ("Script", scripts, SERVER),
        ("LocalScript", starter, CLIENT),
    ] {
        let script = dom.new_instance(class, "Probe", Some(parent));
        let _ = dom.set_property(script, "Source", Variant::String(format!("{MAKE}{body}")));
    }
    dom.take_changes();
    dom
}

fn lines(output: rbx_sim::Output) -> Vec<String> {
    let kept = |l: &&String| !l.contains("Failed to load animation");
    output.lines().iter().filter(kept).cloned().collect()
}

#[test]
fn a_clip_registered_in_play_plays_on_both_sides() {
    let mut session = Session::new(place()).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(2.0);
    assert_eq!(
        lines(session.server.take_output()),
        [
            "id 32 true",
            "same true true",
            "other false",
            "any 32 32",
            "back KeyframeSequence 3 false nil",
            "active false Usage error: RegisterActiveKeyframeSequence can only be used in Solo mode.",
            "Mine now 1",
            "Mine later 1.0 true",
            "Theirs now 0",
            "Theirs later 0.8 true",
        ]
    );
    assert_eq!(
        lines(session.clients[0].sim.take_output()),
        ["client sees 1.0"]
    );
}

/// A published game's server refuses, and so do the goldens' runs.
#[test]
fn outside_studio_it_is_refused() {
    let mut session = Session::new(place()).expect("the place runs");
    session.outside_studio();
    session.start();
    session.run_for(0.2);
    let said = session.server.take_output();
    assert!(said
        .lines()
        .iter()
        .any(|l| l.contains("can only be called from Studio")));
}
