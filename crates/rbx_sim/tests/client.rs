//! Play (local)'s client half: input through `ContextActionService` and
//! `UserInputService`, our default controls and camera.

mod common;

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Input, MouseBehavior, Session, Simulation};

fn key(code: &str, down: bool) -> Input {
    Input::Key {
        code: code.into(),
        down,
    }
}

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
    if !source.is_empty() {
        let script = dom.new_instance("LocalScript", "Probe", Some(starter));
        let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    }
    dom.take_changes();
    dom
}

/// A session with one local player, seen from their client: steps run
/// the whole session, everything else is the client's.
struct Play(Session);

impl Play {
    fn new(dom: WeakDom) -> Play {
        let mut session = Session::new(dom).expect("the place runs");
        session.start();
        session.join("Player1", 1, None).expect("joins");
        Play(session)
    }

    fn step(&mut self) {
        self.0.step();
    }

    fn run_for(&mut self, seconds: f64) {
        self.0.run_for(seconds);
    }
}

impl std::ops::Deref for Play {
    type Target = Simulation;
    fn deref(&self) -> &Simulation {
        &self.0.clients[0].sim
    }
}

impl std::ops::DerefMut for Play {
    fn deref_mut(&mut self) -> &mut Simulation {
        &mut self.0.clients[0].sim
    }
}

fn playing(source: &str) -> Play {
    let mut sim = Play::new(place(source));
    // The character spawns and settles.
    sim.run_for(1.0);
    sim
}

fn root(sim: &Play) -> [f32; 3] {
    let (_, character) = sim.local_player().expect("joined");
    let dom = sim.dom();
    let model = dom.get(character.expect("a character")).unwrap();
    let root = model
        .children()
        .iter()
        .find(|c| dom.get(**c).is_some_and(|i| i.name() == "HumanoidRootPart"))
        .copied()
        .unwrap();
    match dom.get(root).unwrap().properties().get("CFrame") {
        Some(Variant::CFrame(c)) => [c.position.x, c.position.y, c.position.z],
        _ => panic!("no root CFrame"),
    }
}

fn lines(sim: &mut Play) -> Vec<String> {
    sim.take_output().lines().to_vec()
}

/// `StarterPlayer.LoadCharacterAppearance` off (Studio 0.751): a grey body
/// with no colours or clothes of its own, and no `CharacterAppearanceLoaded`.
#[test]
fn a_character_without_its_appearance_is_grey() {
    let mut place = place(
        r#"
        local player = game:GetService("Players").LocalPlayer
        local character = player.Character or player.CharacterAdded:Wait()
        player.CharacterAppearanceLoaded:Connect(function() print("loaded") end)
        task.wait(0.5)
        local head = character:WaitForChild("Head").Color
        print(math.round(head.R * 255), math.round(head.G * 255), math.round(head.B * 255))
        print(character:FindFirstChildOfClass("BodyColors"))
        print(player:HasAppearanceLoaded())
        "#,
    );
    let starter = *place
        .root_refs()
        .iter()
        .find(|r| place.get(**r).is_some_and(|i| i.class() == "StarterPlayer"))
        .expect("StarterPlayer");
    let _ = place.set_property(starter, "LoadCharacterAppearance", Variant::Bool(false));
    let mut sim = Play::new(place);
    sim.run_for(1.5);
    let mut printed = lines(&mut sim);
    printed.retain(|l| !common::animation_warning(l));
    assert_eq!(printed, ["163 162 165", "nil", "true"]);
}

#[test]
fn w_walks_away_from_the_camera() {
    let mut sim = playing("");
    let start = root(&sim);
    let (camera, fov) = sim.camera().expect("a camera");
    assert_eq!(fov, 70.0);
    // Behind the character (it faces -Z) and above it.
    assert!(camera.position.z > start[2] + 8.0, "{camera:?} {start:?}");
    assert!(camera.position.y > start[1], "{camera:?} {start:?}");
    sim.input(key("W", true));
    sim.run_for(1.0);
    sim.input(key("W", false));
    sim.step();
    let moved = root(&sim);
    assert!(moved[2] < start[2] - 10.0, "{start:?} -> {moved:?}");
    let output = lines(&mut sim);
    assert!(!output.iter().any(|l| l.contains("rror")), "{output:#?}");
}

#[test]
fn a_higher_binding_sinks_movement() {
    let mut sim = playing(
        r#"
local CAS = game:GetService("ContextActionService")
local UIS = game:GetService("UserInputService")
CAS:BindActionAtPriority("block", function(name, state, input)
    print("action", name, state.Name, input.KeyCode.Name)
    return Enum.ContextActionResult.Sink
end, false, Enum.ContextActionPriority.High.Value, Enum.KeyCode.W)
UIS.InputBegan:Connect(function(input, processed)
    print("began", input.KeyCode.Name, processed, UIS:IsKeyDown(Enum.KeyCode.W))
end)
print("bound", CAS:GetBoundActionInfo("block").priorityLevel)
"#,
    );
    let start = root(&sim);
    sim.input(key("W", true));
    sim.run_for(0.5);
    let moved = root(&sim);
    assert!((moved[2] - start[2]).abs() < 0.5, "{start:?} -> {moved:?}");
    let output = lines(&mut sim);
    let has = |want: &str| output.iter().any(|l| l == want);
    assert!(has("bound 3000"), "{output:#?}");
    assert!(has("action block Begin W"), "{output:#?}");
    assert!(has("began W true true"), "{output:#?}");
}

#[test]
fn passing_lets_movement_through() {
    let mut sim = playing(
        r#"
local CAS = game:GetService("ContextActionService")
CAS:BindActionAtPriority("look", function()
    return Enum.ContextActionResult.Pass
end, false, Enum.ContextActionPriority.High.Value, Enum.KeyCode.W)
"#,
    );
    let start = root(&sim);
    sim.input(key("W", true));
    sim.run_for(0.5);
    assert!(root(&sim)[2] < start[2] - 3.0);
}

#[test]
fn shift_locks_the_mouse_and_first_person_hides_the_body() {
    let mut sim = playing(
        r#"
local UIS = game:GetService("UserInputService")
UIS.InputBegan:Connect(function(input, processed)
    print("began", input.KeyCode.Name, processed, game.Players.LocalPlayer.DevEnableMouseLock)
end)
"#,
    );
    assert_eq!(sim.mouse_behavior(), MouseBehavior::Default);
    sim.input(key("LeftShift", true));
    sim.input(key("LeftShift", false));
    sim.step();
    let output = lines(&mut sim);
    assert_eq!(
        sim.mouse_behavior(),
        MouseBehavior::LockCenter,
        "{output:#?}"
    );
    sim.input(key("LeftShift", true));
    sim.input(key("LeftShift", false));
    sim.step();
    assert_eq!(sim.mouse_behavior(), MouseBehavior::Default);
    // Right-drag turns the camera, holding the cursor where it is.
    let (before, _) = sim.camera().unwrap();
    sim.input(Input::Button {
        button: 2,
        down: true,
    });
    sim.step();
    sim.input(Input::Move {
        position: [400.0, 300.0],
        delta: [50.0, 0.0],
    });
    sim.step();
    assert_eq!(sim.mouse_behavior(), MouseBehavior::LockCurrentPosition);
    let (after, _) = sim.camera().unwrap();
    assert_ne!(before.rotation, after.rotation);
    sim.input(Input::Button {
        button: 2,
        down: false,
    });
    // Zoomed all the way in: first person, the mouse locked and the
    // character see-through.
    for _ in 0..40 {
        sim.input(Input::Wheel { notches: 1.0 });
    }
    sim.step();
    sim.step();
    assert_eq!(sim.mouse_behavior(), MouseBehavior::LockCenter);
    let (camera, _) = sim.camera().unwrap();
    let at = root(&sim);
    let height = camera.position.y - at[1];
    assert!((height - 1.5).abs() < 0.2, "{camera:?} {at:?}");
    let (_, character) = sim.local_player().unwrap();
    let dom = sim.dom();
    let head = dom
        .get(character.unwrap())
        .unwrap()
        .children()
        .iter()
        .find(|c| dom.get(**c).is_some_and(|i| i.name() == "Head"))
        .copied()
        .unwrap();
    assert_eq!(
        dom.get(head)
            .unwrap()
            .properties()
            .get("LocalTransparencyModifier"),
        Some(&Variant::Float32(1.0))
    );
}

/// The turn about +Y a CFrame faces (0 faces -Z).
fn yaw(c: &rbx_dom::CFrameData) -> f32 {
    (c.rotation[2]).atan2(c.rotation[8])
}

fn root_cframe(sim: &Play) -> rbx_dom::CFrameData {
    let (_, character) = sim.local_player().expect("joined");
    let dom = sim.dom();
    let model = dom.get(character.expect("a character")).unwrap();
    let root = model
        .children()
        .iter()
        .find(|c| dom.get(**c).is_some_and(|i| i.name() == "HumanoidRootPart"))
        .copied()
        .unwrap();
    match dom.get(root).unwrap().properties().get("CFrame") {
        Some(Variant::CFrame(c)) => *c,
        _ => panic!("no root CFrame"),
    }
}

fn angle(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(std::f32::consts::TAU);
    d.min(std::f32::consts::TAU - d)
}

#[test]
fn shift_lock_turns_the_character_with_the_camera() {
    let mut sim = playing("");
    let start = yaw(&root_cframe(&sim));
    sim.input(key("LeftShift", true));
    sim.input(key("LeftShift", false));
    sim.step();
    // A quarter turn of the mouse, standing still.
    let pixels = 90.0 / 0.5562;
    sim.input(Input::Move {
        position: [400.0, 300.0],
        delta: [pixels, 0.0],
    });
    sim.step();
    let (camera, _) = sim.camera().unwrap();
    let want = yaw(&camera);
    assert!(angle(want, start) > 1.4, "{start} {want}");
    // Standing still, it is on the camera's facing a frame later, as in
    // Roblox, not over the half second walking's turn takes.
    sim.step();
    let turned = yaw(&root_cframe(&sim));
    let output = lines(&mut sim);
    assert!(angle(turned, want) < 0.05, "{turned} {want} {output:#?}");
    sim.run_for(0.5);
    let held = yaw(&root_cframe(&sim));
    assert!(angle(held, want) < 0.01, "{held} {want}");
    // Walking forward keeps it facing the camera; walking right strafes.
    sim.input(key("D", true));
    sim.run_for(0.5);
    sim.input(key("D", false));
    let strafing = yaw(&root_cframe(&sim));
    assert!(angle(strafing, want) < 0.02, "{strafing} {want}");
    // Shift lock off: back to facing where it walks.
    sim.input(key("LeftShift", true));
    sim.input(key("LeftShift", false));
    sim.input(key("D", true));
    sim.run_for(0.5);
    sim.input(key("D", false));
    let free = yaw(&root_cframe(&sim));
    assert!(angle(free, want) > 1.0, "{free} {want}");
}

#[test]
fn a_script_turning_the_root_keeps_the_facing() {
    let mut sim = playing(
        r#"
local player = game.Players.LocalPlayer
local root = (player.Character or player.CharacterAdded:Wait()):WaitForChild("HumanoidRootPart")
root.Parent.Humanoid.AutoRotate = false
game:GetService("RunService").RenderStepped:Connect(function()
    root.CFrame = CFrame.new(root.Position) * CFrame.Angles(0, math.rad(90), 0)
end)
"#,
    );
    sim.run_for(0.5);
    let facing = yaw(&root_cframe(&sim));
    let output = lines(&mut sim);
    assert!(!output.iter().any(|l| l.contains("rror")), "{output:#?}");
    assert!(
        angle(facing, std::f32::consts::FRAC_PI_2) < 0.01,
        "{facing}"
    );
}

// The default camera goes on from wherever a script turned it, and keeps
// its distance: a chase camera swings a bit every frame, a cutscene hands
// the view back.
#[test]
fn a_script_turns_the_default_camera() {
    let mut sim = Play::new(place(
        r#"
local cam = workspace.CurrentCamera
local function say(when)
	local pitch, yaw = cam.CFrame:ToEulerAnglesYXZ()
	local far = (cam.CFrame.Position - cam.Focus.Position).Magnitude
	print(string.format("%s: %.0f %.0f, %.1f away", when, math.deg(pitch), math.deg(yaw), far))
end
task.wait(1)
say("start")
cam.CFrame = CFrame.lookAt(cam.Focus.Position + Vector3.new(5, 5, 0), cam.Focus.Position)
task.wait(0.5)
say("set once")
local RunService = game:GetService("RunService")
RunService:BindToRenderStep("Turn", Enum.RenderPriority.Camera.Value - 1, function()
	cam.CFrame = CFrame.Angles(0, math.rad(0.1), 0) * cam.CFrame.Rotation + cam.CFrame.Position
end)
local before = select(2, cam.CFrame:ToEulerAnglesYXZ())
task.wait(1)
RunService:UnbindFromRenderStep("Turn")
print("a little every frame:", select(2, cam.CFrame:ToEulerAnglesYXZ()) - before > math.rad(3))
cam.CameraType = Enum.CameraType.Scriptable
cam.CFrame = CFrame.lookAt(Vector3.new(0, 50, 0), Vector3.new(50, 0, 0))
task.wait(0.2)
cam.CameraType = Enum.CameraType.Custom
task.wait(0.5)
say("after a cutscene")
"#,
    ));
    sim.run_for(3.5);
    let mut out = lines(&mut sim);
    out.retain(|l| !common::animation_warning(l));
    assert_eq!(
        out,
        [
            "start: -15 0, 12.5 away",
            "set once: -45 90, 12.5 away",
            "a little every frame: true",
            "after a cutscene: -45 -90, 12.5 away",
        ]
    );
}

#[test]
fn a_wall_behind_pulls_the_camera_in() {
    let mut dom = place("");
    let workspace = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
        .unwrap();
    let wall = dom.new_instance("Part", "Wall", Some(workspace));
    let _ = dom.set_property(wall, "Anchored", Variant::Bool(true));
    let _ = dom.set_property(
        wall,
        "Size",
        Variant::Vector3(rbx_dom::Vector3Data {
            x: 40.0,
            y: 40.0,
            z: 1.0,
        }),
    );
    let _ = dom.set_property(
        wall,
        "CFrame",
        Variant::CFrame(rbx_dom::CFrameData {
            position: rbx_dom::Vector3Data {
                x: 0.0,
                y: 10.0,
                z: 5.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
    );
    dom.take_changes();
    let mut sim = Play::new(dom);
    sim.run_for(1.0);

    let (camera, _) = sim.camera().unwrap();
    assert!(camera.position.z < 4.6, "{camera:?}");
}

// The M7 bug: Escape, reach for "Reset character" with the mouse (in first
// person, or holding the right button), and the camera swung with the
// pointer, into the ground and the popper into the head, then stayed there.
// With the menu up the mouse is the menu's; after the reset the camera is
// back behind the new character, upright, at the distance it was.
#[test]
fn the_menu_holds_the_camera_still_and_a_reset_from_it_lands_behind_the_new_character() {
    let mut sim = playing("");
    let (before, _) = sim.camera().unwrap();
    let start = distance(&before, root(&sim));

    sim.set_menu_open(true);
    sim.input(Input::Button {
        button: 2,
        down: true,
    });
    for _ in 0..10 {
        sim.input(Input::Move {
            position: [400.0, 300.0],
            delta: [30.0, 40.0],
        });
        sim.input(Input::Wheel { notches: 1.0 });
        sim.step();
    }
    assert_eq!(sim.mouse_behavior(), MouseBehavior::Default);
    let (held, _) = sim.camera().unwrap();
    assert_eq!(held.rotation, before.rotation, "turned under the menu");
    assert!(
        (distance(&held, root(&sim)) - start).abs() < 0.5,
        "zoomed under the menu"
    );

    // Reset from the menu, which closes it; the button is still down.
    sim.reset_character();
    sim.set_menu_open(false);
    sim.input(Input::Button {
        button: 2,
        down: false,
    });
    sim.run_for(8.0);
    let respawned = root(&sim);
    let (after, _) = sim.camera().unwrap();
    assert!(after.rotation[3].abs() < 1e-3, "rolled: {after:?}");
    assert!(
        (distance(&after, respawned) - start).abs() < 1.0,
        "{after:?} {respawned:?}"
    );
    assert!(
        after.position.y > respawned[1] + 1.0,
        "{after:?} {respawned:?}"
    );
}

fn distance(camera: &rbx_dom::CFrameData, at: [f32; 3]) -> f32 {
    let d = [
        camera.position.x - at[0],
        camera.position.y - at[1],
        camera.position.z - at[2],
    ];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

#[test]
fn after_a_respawn_the_camera_follows_the_new_character_upright() {
    let mut dom = place("");
    let sss = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "ServerScriptService")
        })
        .expect("ServerScriptService");
    let reset = dom.new_instance("Script", "Reset", Some(sss));
    let _ = dom.set_property(
        reset,
        "Source",
        Variant::String(
            "local player = game:GetService('Players').PlayerAdded:Wait()\n\
             local character = player.Character or player.CharacterAdded:Wait()\n\
             task.wait(0.5)\n\
             character:PivotTo(CFrame.new(40, 5, 0))\n\
             task.wait(0.5)\n\
             character:FindFirstChildOfClass('Humanoid').Health = 0\n"
                .into(),
        ),
    );
    dom.take_changes();
    let mut sim = Play::new(dom);
    sim.run_for(1.0);
    let (before, _) = sim.camera().unwrap();
    let start = distance(&before, root(&sim));
    // Dead at 1 s, a new character RespawnTime (5 s) later, settled after.
    sim.run_for(8.0);
    let respawned = root(&sim);
    let (after, _) = sim.camera().unwrap();
    assert!(after.rotation[3].abs() < 1e-3, "rolled: {after:?}");
    let now = distance(&after, respawned);
    assert!(
        (now - start).abs() < 1.0,
        "{now} studs from the new character, {start} before: {after:?} {respawned:?}"
    );
    // Looking at the new character.
    let look = [-after.rotation[2], -after.rotation[5], -after.rotation[8]];
    let along: f32 = (0..3)
        .map(|i| {
            look[i] * (respawned[i] - [after.position.x, after.position.y, after.position.z][i])
        })
        .sum();
    assert!(along > 0.9 * now, "{after:?} {respawned:?}");
    let output = lines(&mut sim);
    assert!(!output.iter().any(|l| l.contains("rror")), "{output:#?}");
}

/// A torso, an arm on a `Motor6D` and an `AnimationController` playing a
/// looped swing of the arm (asset 1). `script` runs with `shoulder`; the
/// arm is where its joint puts it, whose `Transform` comes back.
fn swung_arm(script: &str) -> rbx_animation::Frame {
    use rbx_animation::{Clip, Frame, Keyframe, PoseKey};
    use rbx_dom::{CFrameData, Ref, Vector3Data};
    let at = |y: f32| CFrameData {
        position: Vector3Data { x: 0.0, y, z: 0.0 },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };

    let mut clip = Clip {
        looped: true,
        ..Clip::default()
    };
    for (time, angle) in [(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)] {
        let mut key = Keyframe::at(time);
        key.poses
            .insert("Arm".into(), PoseKey::new(Frame::angles(angle, 0.0, 0.0)));
        clip.keyframes.push(key);
    }
    let mut asset = WeakDom::new();
    rbx_animation::sequence::write(&mut asset, None, &clip, None);
    let fetcher = rbx_assets::MemoryFetcher::new();
    fetcher.insert(1, rbx_binary::serialize(&asset).unwrap());

    let mut dom = place(&format!(
        r#"
local rig = workspace:WaitForChild("Rig")
local shoulder = rig:WaitForChild("Arm"):WaitForChild("Shoulder")
local animation = Instance.new("Animation")
animation.AnimationId = "rbxassetid://1"
rig.AnimationController.Animator:LoadAnimation(animation):Play()
{script}"#
    ));
    let workspace = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
        .unwrap();
    let rig = dom.new_instance("Model", "Rig", Some(workspace));
    let part = |dom: &mut WeakDom, name: &str, anchored: bool| {
        let p = dom.new_instance("Part", name, Some(rig));
        let _ = dom.set_property(p, "Anchored", Variant::Bool(anchored));
        let _ = dom.set_property(p, "CFrame", Variant::CFrame(at(10.0)));
        p
    };
    let torso = part(&mut dom, "Torso", true);
    let arm = part(&mut dom, "Arm", false);
    let shoulder = dom.new_instance("Motor6D", "Shoulder", Some(arm));
    let _ = dom.set_property(shoulder, "Part0", Variant::Ref(torso));
    let _ = dom.set_property(shoulder, "Part1", Variant::Ref(arm));
    let _ = dom.set_property(shoulder, "C1", Variant::CFrame(at(0.5)));
    let controller = dom.new_instance("AnimationController", "AnimationController", Some(rig));
    dom.new_instance("Animator", "Animator", Some(controller));
    dom.take_changes();

    let mut session = Session::new(dom).expect("the place runs");
    session.set_fetcher(std::sync::Arc::new(fetcher));
    session.start();
    session.join("Player1", 1, None).expect("joins");
    let mut sim = Play(session);
    sim.run_for(1.3);
    let output = lines(&mut sim);
    assert!(!output.iter().any(|l| l.contains("rror")), "{output:#?}");

    let dom = sim.dom();
    // Under the rig: the character has a `Torso` of its own.
    let child = |of: Ref, name: &str| {
        dom.get(of)?
            .children()
            .iter()
            .copied()
            .find(|c| dom.get(*c).is_some_and(|i| i.name() == name))
    };
    let rig = dom
        .root_refs()
        .iter()
        .find_map(|r| child(*r, "Rig"))
        .expect("the rig");
    let find = |name: &str| -> Ref {
        let mut stack = vec![rig];
        while let Some(r) = stack.pop() {
            let i = dom.get(r).unwrap();
            if i.name() == name {
                return r;
            }
            stack.extend(i.children());
        }
        panic!("no {name}")
    };
    let frame = |r: Ref, key: &str| -> Frame {
        match dom.get(r).unwrap().properties().get(key) {
            Some(Variant::CFrame(c)) => Frame::from_data(c),
            None => Frame::IDENTITY,
            other => panic!("{key}: {other:?}"),
        }
    };
    let (torso, arm, shoulder) = (find("Torso"), find("Arm"), find("Shoulder"));
    let transform = frame(shoulder, "Transform");
    let want = frame(torso, "CFrame")
        .mul(&frame(shoulder, "C0"))
        .mul(&transform)
        .mul(&frame(shoulder, "C1").inverse());
    let got = frame(arm, "CFrame");
    assert!(got.approx_eq(&want, 1e-3), "arm {got:?}, want {want:?}");
    transform
}

/// A `C0` moved every render step holds, the `Transform` written with it (as
/// an IK solver would) gives way to the animator's.
#[test]
fn a_c0_set_in_the_render_step_holds_under_a_playing_animation() {
    let transform = swung_arm(
        r#"local n = 0
game:GetService("RunService").RenderStepped:Connect(function()
    n += 1
    shoulder.C0 = CFrame.new(1.5, 0.5, 0) * CFrame.Angles(0, 0, n * 0.1)
    shoulder.Transform = CFrame.new()
end)
"#,
    );
    // The animator's swing, not the script's identity.
    assert!(
        !transform.approx_eq(&rbx_animation::Frame::IDENTITY, 1e-3),
        "{transform:?}"
    );
}

/// `PreSimulation` comes after the animator: a pose written there is drawn.
#[test]
fn a_transform_written_in_pre_simulation_shows_over_a_playing_animation() {
    let transform = swung_arm(
        r#"
game:GetService("RunService").PreSimulation:Connect(function()
    shoulder.Transform = CFrame.Angles(0, 0, 0.7)
end)
"#,
    );
    let want = rbx_animation::Frame::angles(0.0, 0.0, 0.7);
    assert!(transform.approx_eq(&want, 1e-3), "{transform:?}");
}
