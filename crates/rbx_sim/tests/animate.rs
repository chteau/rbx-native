//! The default `Animate` script on a played character: it runs on the
//! owner's client and plays the pose the humanoid is in.

mod common;

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Input, Session};

/// A bare place with `source` as a LocalScript in StarterPlayerScripts.
fn place(source: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let starter_player = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterPlayer"))
        .expect("StarterPlayer");
    let starter = dom.get(starter_player).unwrap().children()[0];
    let script = dom.new_instance("LocalScript", "Probe", Some(starter));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    dom
}

fn client_output(source: &str, seconds: f64) -> Vec<String> {
    let mut session = Session::new(place(source)).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(seconds);
    session.clients[0]
        .sim
        .take_output()
        .lines()
        .iter()
        .filter(|l| !common::animation_warning(l))
        .map(|l| l.to_string())
        .collect()
}

const PLAYING: &str = r#"
local function playing(a)
    local names = {}
    for _, t in a:GetPlayingAnimationTracks() do
        table.insert(names, t.Animation.Parent.Name .. "/" .. t.Name)
    end
    table.sort(names)
    return table.concat(names, " ")
end
local p = game:GetService("Players").LocalPlayer
local c = p.Character or p.CharacterAdded:Wait()
local h = c:WaitForChild("Humanoid")
local a = h:WaitForChild("Animator")
"#;

/// The character that spawned before the client arrived still animates:
/// its `Animate` starts with the player and idles. The two idles take
/// turns at random with a crossfade, so for a moment both can be playing.
#[test]
fn the_first_character_idles() {
    let output = client_output(
        &format!("{PLAYING}task.wait(1)\nprint('playing', playing(a))"),
        2.0,
    );
    assert!(
        output.iter().any(|l| matches!(
            l.as_str(),
            "playing idle/Animation1"
                | "playing idle/Animation2"
                | "playing idle/Animation1 idle/Animation2"
        )),
        "{output:#?}"
    );
}

fn key(session: &mut Session, code: &str, down: bool) {
    session.clients[0].sim.input(Input::Key {
        code: code.into(),
        down,
    });
}

fn playing_now(session: &mut Session) -> String {
    session.clients[0].sim.take_output();
    session.run_for(0.05);
    let out = session.clients[0].sim.take_output();
    out.lines()
        .iter()
        .find_map(|l| l.strip_prefix("playing ").map(str::to_owned))
        .unwrap_or_default()
}

/// Walking with W at 16 studs/s swaps idle for run; Space plays jump.
#[test]
fn walking_and_jumping_play_their_poses() {
    let mut session = Session::new(place(&format!(
        "{PLAYING}local seen = {{}}
game:GetService('RunService').Heartbeat:Connect(function()
    local now = playing(a)
    for name in string.gmatch(now, '%S+') do seen[name] = true end
    print('playing', now)
    if seen['jump/JumpAnim'] then print('jumped') end
end)"
    )))
    .expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(1.0);
    key(&mut session, "W", true);
    session.run_for(0.6);
    let walking = playing_now(&mut session);
    assert!(walking.contains("run/RunAnim"), "{walking}");
    session.clients[0].sim.take_output();
    key(&mut session, "Space", true);
    session.run_for(0.2);
    let output = session.clients[0].sim.take_output();
    assert!(output.lines().iter().any(|l| l == "jumped"), "{output:?}");
}

/// `/e dance` in the chat bar plays the dance and is not a message.
#[test]
fn the_emote_command_dances() {
    let mut session = Session::new(place(&format!(
        "{PLAYING}game:GetService('RunService').Heartbeat:Connect(function()
    print('playing', playing(a))
end)"
    )))
    .expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(1.0);
    session.clients[0].sim.take_chat();
    session.clients[0].sim.chat_say("/e dance");
    session.run_for(0.3);
    let dancing = playing_now(&mut session);
    assert!(dancing.contains("dance/"), "{dancing}");
    assert!(session.clients[0].sim.take_chat().is_empty());
}

/// The conformance harness's plain-part R15 as `StarterCharacter`, with
/// `extra` run on it (`rig`) before it's parented.
fn r15_starter(dom: &mut WeakDom, extra: &str) {
    let sss = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "ServerScriptService")
        })
        .expect("ServerScriptService");
    let harness = dom.new_instance("ModuleScript", "Harness", Some(sss));
    let source = include_str!("../conformance/tests/Harness.luau");
    let _ = dom.set_property(harness, "Source", Variant::String(source.into()));
    let script = dom.new_instance("Script", "R15", Some(sss));
    let source = format!(
        "local rig = require(script.Parent.Harness).character(Vector3.zero, 'R15', nil, true)
{extra}
rig.Name = 'StarterCharacter'
rig.Parent = game:GetService('StarterPlayer')"
    );
    let _ = dom.set_property(script, "Source", Variant::String(source));
    dom.take_changes();
}

/// What the main pose does from Space on, one Heartbeat at a time: `start
/// <pose>` when a track comes in, `solo <pose>` when it plays alone at full
/// weight. A tap on Space, then 1.5 s for the landing to settle. `r15`
/// plays a block R15 instead of the noob.
fn poses_through_a_jump(walking: bool, r15: bool) -> Vec<String> {
    let mut dom = place(&format!(
        "{PLAYING}local was = {{}}
local solo = ''
game:GetService('RunService').Heartbeat:Connect(function()
    local now = {{}}
    for _, t in a:GetPlayingAnimationTracks() do
        local pose = t.Animation.Parent.Name
        if pose ~= 'mood' then
            if not was[pose] and pose == 'jump' then print('pose rig', h.RigType.Name) end
            now[pose] = t
            if not was[pose] then print('pose start', pose) end
        end
    end
    was = now
    local only = next(now)
    if only and next(now, only) == nil and now[only].WeightCurrent > 0.99 and solo ~= only then
        solo = only
        print('pose solo', only)
    end
end)"
    ));
    if r15 {
        r15_starter(&mut dom, "");
    }
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(1.0);
    if walking {
        key(&mut session, "W", true);
        session.run_for(0.6);
    }
    session.clients[0].sim.take_output();
    key(&mut session, "Space", true);
    session.run_for(0.1);
    key(&mut session, "Space", false);
    session.run_for(1.5);
    session.clients[0]
        .sim
        .take_output()
        .lines()
        .iter()
        .filter_map(|l| l.strip_prefix("pose ").map(str::to_owned))
        .collect()
}

fn rig(r15: bool) -> &'static str {
    if r15 {
        "rig R15"
    } else {
        "rig R6"
    }
}

/// One jump, not cut short by the airborne speed: the jump plays alone,
/// the fall crossfades in before the landing (a flat jump lasts about
/// 0.53 s; the fall comes 0.31 s in), then the ground pose takes over.
#[test]
fn a_standing_jump_plays_jump_then_fall_then_idles() {
    for r15 in [false, true] {
        let poses = poses_through_a_jump(false, r15);
        assert_eq!(
            poses,
            [
                rig(r15),
                "start jump",
                "solo jump",
                "start fall",
                "start idle",
                "solo idle"
            ],
            "{poses:#?}"
        );
    }
}

#[test]
fn a_running_jump_plays_jump_then_fall_then_runs_again() {
    for r15 in [false, true] {
        let poses = poses_through_a_jump(true, r15);
        assert_eq!(
            poses,
            [
                rig(r15),
                "start jump",
                "solo jump",
                "start fall",
                "start run",
                "solo run"
            ],
            "{poses:#?}"
        );
    }
}

/// A dynamic head's face lives: `Animate` plays the stock mood (a smile)
/// on the owner's client, which writes it into the head's `FaceControls`.
/// A script's write to a channel the mood keys is gone the next frame; one
/// to a channel it leaves alone stays, as on a Roblox client.
#[test]
fn the_mood_poses_a_dynamic_heads_face() {
    // The stock mood clip comes from the asset cache: a machine that never
    // fetched it (CI) has no smile to check.
    let mood = 121132383996019;
    if rbx_assets::AssetCache::new(None)
        .ok()
        .and_then(|c| c.get_id(mood))
        .is_none()
    {
        eprintln!("skipped: mood clip {mood} is not in the asset cache");
        return;
    }
    let mut dom = place(&format!(
        "{PLAYING}local face = c:WaitForChild('Head'):WaitForChild('FaceControls')
task.wait(1)
face.Pucker = 0.4
face.RightLipCornerPuller = 0.1
task.wait(0.2)
print('face', face.LeftLipCornerPuller, face.RightLipCornerPuller, face.Pucker)
print('playing', playing(a))"
    ));
    r15_starter(&mut dom, "Instance.new('FaceControls').Parent = rig.Head");
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(2.0);
    let output: Vec<String> = session.clients[0]
        .sim
        .take_output()
        .lines()
        .iter()
        .map(|l| l.to_string())
        .collect();
    let face = output
        .iter()
        .find_map(|l| l.strip_prefix("face "))
        .unwrap_or_else(|| panic!("{output:#?}"));
    let values: Vec<f32> = face.split(' ').map(|v| v.parse().unwrap()).collect();
    assert!(values[0] > 0.9 && values[1] > 0.9, "{face}");
    assert_eq!(values[2], 0.4, "{face}");
    assert!(
        output
            .iter()
            .any(|l| l.starts_with("playing") && l.contains("mood/")),
        "{output:#?}"
    );
}

/// The `Animator` rests the joints no track poses, over what a script wrote:
/// while a track plays, and on the played character even with none playing.
/// A rig inside the character and a copy of the character keep theirs.
#[test]
fn joints_no_track_poses_rest() {
    let script = r#"
local RS = game:GetService("RunService")
local wrote = CFrame.Angles(math.rad(40), 0, 0)
local function limb(name, from, parent)
    local p = Instance.new("Part")
    p.Name, p.CanCollide, p.CFrame, p.Parent = name, false, from.CFrame, parent
    local m = Instance.new("Motor6D")
    m.Part0, m.Part1, m.Parent = from, p, p
    return m
end
local muscle = Instance.new("AnimationConstraint")
muscle.IsKinematic, muscle.Enabled = false, false
muscle.Attachment0 = Instance.new("Attachment", c.PrimaryPart)
muscle.Attachment1 = Instance.new("Attachment", limb("Muscled", c.Head, c).Parent)
muscle.Parent = c
local rig = Instance.new("Model", c)
local own = limb("Own", c.Head, rig)
Instance.new("AnimationController", rig)
c.Archivable = true
local copy = c:Clone()
for _, d in copy:GetDescendants() do
    if d:IsA("LuaSourceContainer") then d:Destroy() end
end
copy.Parent = workspace
local joints = {
    extra = limb("Extra", c.Head, c), muscle = muscle, nested = own,
    copied = copy:FindFirstChildWhichIsA("Motor6D", true),
}
local function check(when)
    for _, j in joints do j.Transform = wrote end
    local read
    RS.PreSimulation:Once(function()
        read = {}
        for name, j in joints do
            local _, angle = j.Transform:ToAxisAngle()
            table.insert(read, name .. "=" .. math.round(math.deg(angle)))
        end
    end)
    repeat RS.Heartbeat:Wait() until read
    table.sort(read)
    print(when, #a:GetPlayingAnimationTracks() > 0, table.concat(read, " "))
end
task.wait(1)
check("idle")
c.Animate.Enabled = false
for _, t in a:GetPlayingAnimationTracks() do t:Stop(0) end
task.wait(0.3)
check("stopped")
"#;
    let output = client_output(&format!("{PLAYING}{script}"), 3.0);
    let kept = "copied=40 extra=0 muscle=0 nested=40";
    assert_eq!(
        output,
        [format!("idle true {kept}"), format!("stopped false {kept}")],
        "{output:#?}"
    );
}
