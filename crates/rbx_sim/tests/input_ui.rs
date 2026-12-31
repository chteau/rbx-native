//! A client's touch gestures, gamepads, motion sensors and virtual input,
//! and the GUI, media and VR members that go with them.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Input, Phase, Sensor, Session};

mod common;

/// A bare place with a ScreenGui in StarterGui (ignoring the inset)
/// holding a 200x80 TextButton at (100, 100), and `source` as a
/// LocalScript in it.
fn place(source: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let starter = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterGui"))
        .unwrap_or_else(|| dom.new_instance("StarterGui", "StarterGui", None));
    let screen = dom.new_instance("ScreenGui", "Screen", Some(starter));
    let _ = dom.set_property(screen, "IgnoreGuiInset", Variant::Bool(true));
    let udim2 = |x: i32, y: i32| {
        Variant::UDim2(rbx_dom::UDim2 {
            x: rbx_dom::UDim {
                scale: 0.0,
                offset: x,
            },
            y: rbx_dom::UDim {
                scale: 0.0,
                offset: y,
            },
        })
    };
    let button = dom.new_instance("TextButton", "Button", Some(screen));
    let _ = dom.set_property(button, "Position", udim2(100, 100));
    let _ = dom.set_property(button, "Size", udim2(200, 80));
    let script = dom.new_instance("LocalScript", "Probe", Some(screen));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    dom.take_changes();
    dom
}

fn playing(source: &str) -> Session {
    let mut session = Session::new(place(source)).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(1.0);
    session
}

fn send(session: &mut Session, inputs: Vec<Input>) {
    for input in inputs {
        session.input(0, input);
        session.step();
    }
}

fn touch(id: u32, x: f32, y: f32, phase: Phase) -> Input {
    Input::Touch {
        id,
        position: [x, y],
        phase,
    }
}

fn output(session: &mut Session) -> Vec<String> {
    let output = session.clients[0].sim.take_output();
    output
        .lines()
        .iter()
        .filter(|l| !common::animation_warning(l))
        .cloned()
        .collect()
}

#[test]
fn touches_fire_their_events_and_gestures() {
    let mut session = playing(
        r#"
local UIS = game:GetService("UserInputService")
local button = script.Parent.Button
UIS.TouchStarted:Connect(function(t, gp) print("started", t.UserInputType.Name, t.Position.X, t.Position.Y, gp) end)
UIS.TouchEnded:Connect(function(t, gp) print("ended", gp) end)
UIS.TouchTap:Connect(function(ps, gp) print("tap", #ps, ps[1].X, gp) end)
UIS.TouchTapInWorld:Connect(function(p, ui) print("world", p.X, ui) end)
UIS.TouchPan:Connect(function(ps, total, v, state) print("pan", state.Name, total.X) end)
UIS.TouchSwipe:Connect(function(dir, n) print("swipe", dir.Name, n) end)
UIS.TouchLongPress:Connect(function(ps, state) print("long", state.Name) end)
button.TouchTap:Connect(function(ps) print("button tap", #ps) end)
button.Activated:Connect(function(input) print("activated", input.UserInputType.Name) end)
"#,
    );
    output(&mut session);
    // A tap in the world, then on the button.
    send(
        &mut session,
        vec![
            touch(0, 500.0, 400.0, Phase::Began),
            touch(0, 500.0, 400.0, Phase::Ended),
        ],
    );
    assert_eq!(
        output(&mut session),
        [
            "started Touch 500 342 false",
            "ended false",
            "tap 1 500 false",
            "world 500 false"
        ]
    );
    send(
        &mut session,
        vec![
            touch(1, 150.0, 120.0, Phase::Began),
            touch(1, 150.0, 120.0, Phase::Ended),
        ],
    );
    let lines = output(&mut session);
    assert!(lines.contains(&"activated Touch".to_owned()), "{lines:?}");
    assert!(lines.contains(&"button tap 1".to_owned()), "{lines:?}");
    assert!(lines.contains(&"world 150 true".to_owned()), "{lines:?}");
    // A fast drag pans and swipes.
    send(
        &mut session,
        vec![
            touch(2, 400.0, 400.0, Phase::Began),
            touch(2, 460.0, 400.0, Phase::Moved),
            touch(2, 520.0, 400.0, Phase::Moved),
            touch(2, 520.0, 400.0, Phase::Ended),
        ],
    );
    let lines = output(&mut session);
    let gestures: Vec<&str> = lines
        .iter()
        .map(String::as_str)
        .filter(|l| l.starts_with("pan") || l.starts_with("swipe"))
        .collect();
    assert_eq!(
        gestures,
        [
            "pan Begin 60",
            "pan Change 120",
            "pan End 120",
            "swipe Right 1"
        ]
    );
    // A held finger long-presses.
    session.input(0, touch(3, 400.0, 400.0, Phase::Began));
    session.run_for(0.7);
    send(&mut session, vec![touch(3, 400.0, 400.0, Phase::Ended)]);
    let lines = output(&mut session);
    assert!(lines.contains(&"long Begin".to_owned()), "{lines:?}");
    assert!(lines.contains(&"long End".to_owned()), "{lines:?}");
    assert!(!lines.iter().any(|l| l.starts_with("tap")), "{lines:?}");
}

#[test]
fn gamepads_connect_and_report_their_state() {
    let mut session = playing(
        r#"
local UIS = game:GetService("UserInputService")
UIS.GamepadConnected:Connect(function(pad) print("connected", pad.Name) end)
UIS.InputBegan:Connect(function(input)
    print("began", input.UserInputType.Name, input.KeyCode.Name)
    print("down", UIS:IsGamepadButtonDown(Enum.UserInputType.Gamepad1, Enum.KeyCode.ButtonA))
end)
UIS.InputChanged:Connect(function(input)
    if input.KeyCode == Enum.KeyCode.Thumbstick1 then
        print("stick", input.Position.X, input.Position.Y)
    end
end)
task.spawn(function()
UIS.GamepadConnected:Wait()
task.wait(0.1)
print("pads", #UIS:GetConnectedGamepads(), UIS:GetGamepadConnected(Enum.UserInputType.Gamepad1))
print("state", #UIS:GetGamepadState(Enum.UserInputType.Gamepad1), UIS:GamepadSupports(Enum.UserInputType.Gamepad1, Enum.KeyCode.ButtonX))
print("nav", UIS:IsNavigationGamepad(Enum.UserInputType.Gamepad1), #UIS:GetNavigationGamepads())
print("image", UIS:GetImageForKeyCode(Enum.KeyCode.ButtonA) ~= "", UIS:GetImageForKeyCode(Enum.KeyCode.Q))
end)
"#,
    );
    output(&mut session);
    send(
        &mut session,
        vec![
            Input::Gamepad {
                pad: 1,
                connected: true,
            },
            Input::GamepadButton {
                pad: 1,
                code: "ButtonA".into(),
                down: true,
            },
            Input::GamepadAxis {
                pad: 1,
                code: "Thumbstick1".into(),
                position: [0.5, -0.25, 0.0],
            },
        ],
    );
    session.run_for(0.3);
    assert_eq!(
        output(&mut session),
        [
            "connected Gamepad1",
            "began Gamepad1 ButtonA",
            "down true",
            "stick 0.5 -0.25",
            "pads 1 true",
            "state 18 true",
            "nav true 0",
            "image true "
        ]
    );
}

#[test]
fn sensors_virtual_input_and_modifiers() {
    let mut session = playing(
        r#"
local UIS = game:GetService("UserInputService")
print("gravity", UIS:GetDeviceGravity().Position, UIS:GetDeviceGravity().UserInputType.Name)
UIS.DeviceGravityChanged:Connect(function(g) print("gravity changed", g.Position.Y) end)
UIS.LastInputTypeChanged:Connect(function(t) print("last", t.Name) end)
UIS.PointerAction:Connect(function(wheel, pan, pinch, gp) print("pointer", wheel, pinch, gp) end)
UIS.InputBegan:Connect(function(input)
    if input.UserInputType == Enum.UserInputType.Keyboard then
        print("key", input.KeyCode.Name, input:IsModifierKeyDown(Enum.ModifierKey.Shift))
    end
end)
local virtual = UIS:CreateVirtualInput(game)
task.wait(0.2)
virtual:SendKey(true, Enum.KeyCode.E, false)
virtual:SendKey(false, Enum.KeyCode.E, false)
"#,
    );
    let first = output(&mut session);
    assert_eq!(
        first,
        [
            "gravity 0, 0, 0 Accelerometer",
            "last Keyboard",
            "key E false"
        ]
    );
    session.run_for(0.3);
    send(
        &mut session,
        vec![
            Input::Motion {
                sensor: Sensor::Gravity,
                vector: [0.0, -1.0, 0.0],
            },
            Input::Key {
                code: "LeftShift".into(),
                down: true,
            },
            Input::Key {
                code: "F".into(),
                down: true,
            },
            Input::Wheel { notches: 1.0 },
        ],
    );
    let lines = output(&mut session);
    assert_eq!(
        lines,
        [
            "last Accelerometer",
            "gravity changed -1",
            "last Keyboard",
            "key LeftShift true",
            "key F true",
            "last MouseWheel",
            "pointer 1 0 false"
        ]
    );
}

#[test]
fn buttons_selection_pages_and_hit_tests() {
    let mut session = playing(
        r#"
local screen = script.Parent
local button = screen.Button
button.SecondaryActivated:Connect(function(input) print("secondary", input.UserInputType.Name) end)
screen.SelectionChanged:Connect(function(me, old, new) print("screen selection", me, old, new and new.Name) end)
button.SelectionChanged:Connect(function(me) print("button selection", me) end)

local holder = Instance.new("Frame")
holder.Parent = screen
local layout = Instance.new("UIPageLayout")
for i = 1, 3 do
    local page = Instance.new("Frame")
    page.Name = "Page" .. i
    page.LayoutOrder = 4 - i
    page.Parent = holder
end
layout.Animated = false
layout.SortOrder = Enum.SortOrder.LayoutOrder
layout.Parent = holder
layout.PageEnter:Connect(function(p) print("enter", p.Name) end)
layout.PageLeave:Connect(function(p) print("leave", p.Name) end)
layout.Stopped:Connect(function(p) print("stopped", p.Name) end)
task.wait(0.1)
print("current", layout.CurrentPage.Name)
layout:Next()
task.wait()
layout:JumpToIndex(0)
task.wait()
layout:Previous()
print("still", layout.CurrentPage.Name)
layout.Circular = true
layout:Previous()
task.wait()
print("hits", #screen:GetGuiObjectsAtPosition(150, 120), screen:GetGuiObjectsAtPosition(150, 120)[1] == button)
print("player gui", #game:GetService("Players").LocalPlayer.PlayerGui:GetGuiObjectsAtPosition(5, 5))
game:GetService("GuiService").SelectedObject = button
"#,
    );
    session.run_for(0.5);
    send(
        &mut session,
        vec![
            Input::Move {
                position: [150.0, 120.0],
                delta: [0.0, 0.0],
            },
            Input::Button {
                button: 2,
                down: true,
            },
            Input::Button {
                button: 2,
                down: false,
            },
        ],
    );
    assert_eq!(
        output(&mut session),
        [
            "current Page3",
            "leave Page3",
            "enter Page2",
            "stopped Page2",
            "leave Page2",
            "enter Page3",
            "stopped Page3",
            "still Page3",
            "leave Page3",
            "enter Page1",
            "stopped Page1",
            "hits 1 true",
            "player gui 0",
            "button selection true",
            "screen selection false nil Button",
            "secondary MouseButton2"
        ]
    );
}

#[test]
fn tools_tell_context_action_service() {
    let mut session = playing(
        r#"
local CAS = game:GetService("ContextActionService")
CAS.LocalToolEquipped:Connect(function(tool) print("equipped", tool.Name, CAS:GetCurrentLocalToolIcon()) end)
CAS.LocalToolUnequipped:Connect(function(tool) print("unequipped", tool.Name) end)
local player = game:GetService("Players").LocalPlayer
local character = player.Character or player.CharacterAdded:Wait()
local tool = Instance.new("Tool")
tool.Name = "Sword"
tool.RequiresHandle = false
tool.TextureId = "rbxassetid://5"
tool.Parent = player.Backpack
task.wait(0.1)
character.Humanoid:EquipTool(tool)
task.wait(0.1)
character.Humanoid:UnequipTools()
"#,
    );
    session.run_for(0.5);
    assert_eq!(
        output(&mut session),
        ["equipped Sword rbxassetid://5", "unequipped Sword"]
    );
}

#[test]
fn media_vr_and_haptics_answer_as_a_desktop() {
    let mut session = playing(
        r#"
local VR = game:GetService("VRService")
local Haptic = game:GetService("HapticService")
local Sound = game:GetService("SoundService")
print("vr", VR:GetUserCFrame(Enum.UserCFrame.Head) == CFrame.identity, VR:GetUserCFrameEnabled(Enum.UserCFrame.Head))
print("pad", VR:GetTouchpadMode(Enum.VRTouchpad.Left).Name)
VR.TouchpadModeChanged:Connect(function(pad, mode) print("mode", pad.Name, mode.Name) end)
VR.NavigationRequested:Connect(function(cf, kind) print("navigate", cf.Position.X, kind.Name) end)
VR:SetTouchpadMode(Enum.VRTouchpad.Left, Enum.VRTouchpadMode.Touch)
VR:RequestNavigation(CFrame.new(3, 0, 0), Enum.UserCFrame.Head)
print("haptic", Haptic:IsVibrationSupported(Enum.UserInputType.Gamepad1), select('#', Haptic:GetMotor(Enum.UserInputType.Gamepad1, Enum.VibrationMotor.Large)))
print("listener", Sound:GetListener())
Sound:SetListener(Enum.ListenerType.CFrame, CFrame.new(1, 2, 3))
local kind, cf = Sound:GetListener()
print("listener", kind.Name, cf.Position)
local t0 = Sound:GetMixerTime()
task.wait(0.5)
print("mixer", Sound:GetMixerTime() - t0 > 0.4)
local camera = workspace.CurrentCamera
camera:ZoomToExtents(CFrame.new(0, 0, 0), Vector3.new(4, 4, 4))
print("zoom", math.round((camera.CFrame.Position - camera.Focus.Position).Magnitude * 10) / 10 > 0, camera.Focus.Position)
"#,
    );
    session.run_for(1.0);
    let lines = output(&mut session);
    assert_eq!(
        &lines[..7],
        [
            "vr true false",
            "pad VirtualThumbstick",
            "mode Left Touch",
            "navigate 3 Head",
            "haptic false 0",
            "listener Enum.ListenerType.Camera nil",
            "listener CFrame 1, 2, 3"
        ]
    );
    assert_eq!(lines[7..], ["mixer true", "zoom true 0, 0, 0"]);
}

#[test]
fn audio_and_video_players_keep_time() {
    let mut session = playing(
        r#"
local player = Instance.new("AudioPlayer")
player.Parent = workspace
local Sound = game:GetService("SoundService")
local id = player:Play(Sound:GetMixerTime() + 10)
print("scheduled", type(id), player:Cancel(id), player:Cancel(id))
player:Play(Sound:GetMixerTime() + 0.2)
task.wait(0.4)
print("playing", player.IsPlaying)

local tts = Instance.new("AudioTextToSpeech")
tts.Parent = workspace
print("tts pins", #tts:GetInputPins(), tts:GetOutputPins()[1], tts:LoadAsync().Name)
tts.Ended:Connect(function() print("tts ended") end)
tts:Play()
task.wait(0.1)

local recorder = Instance.new("AudioRecorder")
recorder.Parent = workspace
print("recorder", recorder:GetInputPins()[1], recorder:CanRecordAsync(), recorder:GetTemporaryContent().Uri ~= nil)
local gate = Instance.new("AudioGate")
print("gate", gate:GetInputPins()[1], gate:GetOutputPins()[1])
local input = Instance.new("AudioDeviceInput")
input:SetUserIdAccessList({ 1, 2 })
print("access", #input:GetUserIdAccessList())

local frame = Instance.new("VideoFrame")
frame.Parent = script.Parent
frame.Played:Connect(function(v) print("played", v) end)
frame.Paused:Connect(function(v) print("paused", v) end)
frame.Video = "rbxassetid://1"
frame:Play()
frame:Pause()
print("video", frame.IsLoaded, frame.TimeLength, frame.Playing)
local video = Instance.new("VideoPlayer")
print("video player", video:GetOutputPins()[1], video.IsPlaying)
"#,
    );
    session.run_for(1.0);
    assert_eq!(
        output(&mut session),
        [
            "scheduled number true false",
            "playing true",
            "tts pins 0 Output Failure",
            "tts ended",
            "recorder Input true true",
            "gate Input Output",
            "access 2",
            "played rbxassetid://1",
            "paused rbxassetid://1",
            "video false 0 false",
            "video player Output false"
        ]
    );
}

#[test]
fn a_touch_device_turns_the_mouse_into_a_finger() {
    let mut session = Session::new(place(
        r#"
local UIS = game:GetService("UserInputService")
UIS.TouchStarted:Connect(function(t) print("finger", t.Position.X) end)
UIS.TouchTap:Connect(function() print("tap") end)
UIS.InputBegan:Connect(function(i) print("began", i.UserInputType.Name) end)
"#,
    ))
    .expect("the place runs");
    let services = rbx_lua::server::Services {
        device: rbx_lua::server::Device {
            touch: true,
            keyboard: false,
            mouse: false,
            gamepad: false,
        },
        ..Default::default()
    };
    session.set_services(services);
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(1.0);
    output(&mut session);
    send(
        &mut session,
        vec![
            Input::Move {
                position: [400.0, 300.0],
                delta: [0.0, 0.0],
            },
            Input::Button {
                button: 1,
                down: true,
            },
            Input::Button {
                button: 1,
                down: false,
            },
        ],
    );
    assert_eq!(output(&mut session), ["began Touch", "finger 400", "tap"]);
}

#[test]
fn chat_commands_bubbles_prompt_indicators_and_style_transitions() {
    let mut session = playing(
        r#"
local TextChatService = game:GetService("TextChatService")
local command = Instance.new("TextChatCommand")
command.PrimaryAlias = "/hi"
command.Parent = TextChatService
command.Triggered:Connect(function(source, text) print("triggered", text) end)
TextChatService.BubbleDisplayed:Connect(function(adornee, m) print("bubble", adornee.Name, m.Text) end)
local general = TextChatService:WaitForChild("TextChannels"):WaitForChild("RBXGeneral")
general:SendAsync("/HI there")
TextChatService:DisplayBubble(workspace, "hello")
local player = game:GetService("Players").LocalPlayer
print("groups", (pcall(TextChatService.GetChatGroupsAsync, TextChatService, { player })))
local props = TextChatService:FindFirstChildOfClass("ChatWindowConfiguration"):DeriveNewMessageProperties()
print("derived", props.ClassName)

local character = player.Character or player.CharacterAdded:Wait()
local root = character:WaitForChild("HumanoidRootPart")
local part = Instance.new("Part")
part.Anchored = true
part.Position = root.Position + Vector3.new(0, 0, 20)
local prompt = Instance.new("ProximityPrompt")
prompt.MaxActivationDistance = 5
prompt.MaxIndicatorDistance = 50
prompt.IndicatorShown:Connect(function() print("indicator shown") end)
prompt.Parent = part
part.Parent = workspace

local rule = Instance.new("StyleRule")
rule:SetPropertyTransition("Size", TweenInfo.new(0.5))
rule:SetDefaultPropertyTransition(TweenInfo.new(1))
print("transition", typeof(rule:GetPropertyTransitions().Size), rule:GetDefaultPropertyTransition().Time)
print("bad", pcall(rule.SetPropertyTransition, rule, "Size", 5))
local query = Instance.new("StyleQuery")
query:SetCondition("MinSize", Vector2.new(100, 0))
print("condition", query:GetCondition("MinSize").X, query:GetConditions().MinSize ~= nil)
"#,
    );
    session.run_for(1.0);
    let lines = output(&mut session);
    for line in [
        "triggered /HI there",
        "bubble Workspace hello",
        "groups false",
        "derived ChatWindowMessageProperties",
        "indicator shown",
        "transition TweenInfo 1",
        "condition 100 true",
    ] {
        assert!(lines.contains(&line.to_owned()), "{line}: {lines:?}");
    }
    assert!(
        lines.iter().any(|l| l.starts_with("bad false")),
        "{lines:?}"
    );
}

#[test]
fn a_displayed_bubble_stands_over_the_head_until_its_time_is_up() {
    let mut session = playing(
        r#"
local TextChatService = game:GetService("TextChatService")
local config = TextChatService:FindFirstChildOfClass("BubbleChatConfiguration")
config.BubbleDuration = 2
config.MaxBubbles = 2
local character = Instance.new("Model")
local head = Instance.new("Part")
head.Name = "Head"
head.Anchored = true
head.Parent = character
character.Parent = workspace
TextChatService.OnBubbleAdded = function(message)
	local style = Instance.new("BubbleChatMessageProperties")
	style.TextColor3 = message.Text == "three" and Color3.new(1, 0, 0) or Color3.new()
	return style
end
for _, text in { "one", "two", "three" } do
	TextChatService:DisplayBubble(character, text)
end
print("in PlayerGui", game.Players.LocalPlayer.PlayerGui:FindFirstChild("BubbleChat", true) ~= nil)
"#,
    );
    session.run_for(1.0);
    assert_eq!(output(&mut session), ["in PlayerGui false"]);
    // What each bubble says, off the client's own tree.
    let words = |session: &Session| -> Vec<String> {
        let dom = session.sim(rbx_sim::Peer::Client(0)).unwrap().dom();
        let mut said = Vec::new();
        let mut open: Vec<_> = dom.root_refs().iter().map(|&r| (r, false)).collect();
        while let Some((r, inside)) = open.pop() {
            let instance = dom.get(r).unwrap();
            let inside = inside || instance.name() == "BubbleChat";
            if let (true, Some(Variant::String(text))) = (
                inside && instance.class() == "TextLabel",
                instance.properties().get("Text"),
            ) {
                said.push(text.to_string());
            }
            open.extend(instance.children().iter().rev().map(|&c| (c, inside)));
        }
        said
    };
    assert_eq!(words(&session), ["two", "three"]);
    session.run_for(2.0);
    assert!(words(&session).is_empty());
}

#[test]
fn chat_commands_follow_match_mode_and_deliver_message() {
    let mut session = playing(
        r#"
local TextChatService = game:GetService("TextChatService")
local general = TextChatService:WaitForChild("TextChannels"):WaitForChild("RBXGeneral")
local function command(alias, mode, deliver, parent)
	local c = Instance.new("TextChatCommand")
	c.Name = alias
	c.PrimaryAlias = alias
	c.MatchMode = mode
	c.DeliverMessage = deliver
	c.Parent = parent or TextChatService
	c.Triggered:Connect(function(_, text) print("fired", alias, text) end)
end
command("/exact", Enum.TextChatCommandMatchMode.Exact, false)
command("boom", Enum.TextChatCommandMatchMode.WholeWord, true)
command("/start", Enum.TextChatCommandMatchMode.StartsWith, true)
command("/elsewhere", Enum.TextChatCommandMatchMode.StartsWith, false, Instance.new("TextChannel"))
TextChatService.SendingMessage:Connect(function(m) print("said", m.Text) end)
general:SendAsync("/EXACT")
general:SendAsync("/exact please")
general:SendAsync("a big BOOM!")
general:SendAsync("kaboom")
general:SendAsync("/start now")
general:SendAsync("/started")
general:SendAsync("/elsewhere")
"#,
    );
    session.run_for(1.0);
    let lines = output(&mut session);
    for line in [
        "fired /exact /EXACT",
        "said /exact please",
        "fired boom boom",
        "said a big BOOM!",
        "said kaboom",
        "fired /start /start",
        "said /start now",
        "said /started",
        "said /elsewhere",
    ] {
        assert!(lines.contains(&line.to_owned()), "{line}: {lines:?}");
    }
    for line in [
        "said /EXACT",
        "fired /exact /exact please",
        "fired boom kaboom",
    ] {
        assert!(!lines.contains(&line.to_owned()), "{line}: {lines:?}");
    }
    assert!(
        !lines
            .iter()
            .any(|l| l.contains("/started") && l.starts_with("fired")
                || l.starts_with("fired /elsewhere")),
        "{lines:?}"
    );
}

// A prompt's sight line collides as its own CollisionGroup does: a wall in
// a group that one doesn't collide with hides only the other prompt.
#[test]
fn a_prompts_sight_line_uses_its_collision_group() {
    let mut dom = place(
        r#"
game:GetService("ProximityPromptService").PromptShown:Connect(function(p) print("shown", p.Name) end)
local player = game:GetService("Players").LocalPlayer
local root = (player.Character or player.CharacterAdded:Wait()):WaitForChild("HumanoidRootPart")
local camera = workspace.CurrentCamera
for _, name in { "See", "Default" } do
	local at = root.Position + camera.CFrame.LookVector * 10 + camera.CFrame.RightVector * (name == "See" and 3 or -3)
	local part = Instance.new("Part")
	part.Anchored, part.CanCollide, part.Size, part.Position = true, false, Vector3.one, at
	local prompt = Instance.new("ProximityPrompt")
	prompt.Name, prompt.CollisionGroup, prompt.MaxActivationDistance = name, name, 50
	prompt.Exclusivity = Enum.ProximityPromptExclusivity.AlwaysShow
	prompt.Parent = part
	part.Parent = workspace
	local wall = Instance.new("Part")
	wall.Anchored, wall.Size, wall.Position, wall.CollisionGroup = true, Vector3.one * 3, at, "Glass"
	wall.Parent = workspace
end
"#,
    );
    // Groups are the server's to register; clients get them from it.
    let service = dom.new_instance("ServerScriptService", "ServerScriptService", None);
    let script = dom.new_instance("Script", "Groups", Some(service));
    let _ = dom.set_property(
        script,
        "Source",
        Variant::String(
            r#"
local PhysicsService = game:GetService("PhysicsService")
PhysicsService:RegisterCollisionGroup("Glass")
PhysicsService:RegisterCollisionGroup("See")
PhysicsService:CollisionGroupSetCollidable("Glass", "See", false)
"#
            .into(),
        ),
    );
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(2.0);
    let lines = output(&mut session);
    assert!(lines.contains(&"shown See".to_owned()), "{lines:?}");
    assert!(!lines.contains(&"shown Default".to_owned()), "{lines:?}");
}

/// The per-frame search only measures prompts that may be in reach, read
/// off the DOM first: a prompt far off stays hidden, but every way of
/// being in reach still shows (a wide MaxActivationDistance, an attachment
/// offset from a far part, a model's pivot), and thousands of far prompts
/// change nothing.
#[test]
fn prompts_in_reach_show_however_far_their_holder_is() {
    let mut session = playing(
        r#"
game:GetService("ProximityPromptService").PromptShown:Connect(function(p) print("shown", p.Name) end)
local player = game:GetService("Players").LocalPlayer
local root = (player.Character or player.CharacterAdded:Wait()):WaitForChild("HumanoidRootPart")
local camera = workspace.CurrentCamera
local ahead = camera.CFrame.LookVector
local function prompt(name, parent, reach)
	local p = Instance.new("ProximityPrompt")
	p.Name, p.RequiresLineOfSight = name, false
	p.Exclusivity = Enum.ProximityPromptExclusivity.AlwaysShow
	if reach then
		p.MaxActivationDistance = reach
	end
	p.Parent = parent
	return p
end
local function part(at)
	local p = Instance.new("Part")
	p.Anchored, p.CanCollide, p.Size, p.Position = true, false, Vector3.one, at
	p.Parent = workspace
	return p
end
prompt("Near", part(root.Position + ahead * 8))
prompt("Far", part(root.Position + ahead * 200))
prompt("Wide", part(root.Position + ahead * 150), 300)
local holder = part(root.Position + ahead * 8 + Vector3.new(0, 200, 0))
local attachment = Instance.new("Attachment")
attachment.Position = Vector3.new(0, -200, 0)
attachment.Parent = holder
prompt("Held", attachment)
local model = Instance.new("Model")
local inside = part(root.Position + ahead * 8)
inside.Parent = model
model.PrimaryPart = inside
model.Parent = workspace
prompt("Modeled", model)
prompt("Stored", game:GetService("ReplicatedStorage"))
for i = 1, 3000 do
	prompt("Crowd", part(root.Position + Vector3.new(500 + i % 50, 0, i // 50)))
end
"#,
    );
    session.run_for(1.0);
    let mut shown: Vec<String> = output(&mut session)
        .into_iter()
        .filter_map(|l| l.strip_prefix("shown ").map(str::to_owned))
        .collect();
    shown.sort();
    assert_eq!(shown, ["Held", "Modeled", "Near", "Wide"]);
}

/// Fingers on a phone: the lower left walks, the button jumps, the rest of
/// the screen turns the camera and zooms.
#[test]
fn a_phone_walks_jumps_and_looks_with_fingers() {
    let source = r#"
local player = game:GetService("Players").LocalPlayer
local character = player.Character or player.CharacterAdded:Wait()
local root = character:WaitForChild("HumanoidRootPart")
script.Parent.Button.Visible = false
local controls = player.PlayerGui:WaitForChild("TouchGui"):WaitForChild("TouchControlFrame")
print("up", controls.Parent.Enabled)
local jump = controls.JumpButton
local reached = 0
game:GetService("RunService").Heartbeat:Connect(function()
	local camera = workspace.CurrentCamera
	local at, size = jump.AbsolutePosition, jump.AbsoluteSize
	reached = math.max(reached, root.Position.Y)
	local look = camera.CFrame.LookVector
	local stick = controls.DynamicThumbstickFrame
	for _, ring in { stick.ThumbstickStart, stick.ThumbstickEnd } do
		local middle = ring.AbsolutePosition + ring.AbsoluteSize / 2
		print("ring", ring.Visible, ring.AbsoluteSize.X, middle.X, middle.Y)
	end
	print(string.format("s %.3f %.3f %.3f %.3f %.3f %.3f %.3f %.1f %.1f", root.Position.X, root.Position.Z, reached,
		look.X, look.Z, (camera.CFrame.Position - camera.Focus.Position).Magnitude,
		player.Character.Humanoid.MoveDirection.Magnitude, at.X + size.X / 2, at.Y + size.Y / 2))
end)
"#;
    let mut session = Session::new(place(source)).expect("the place runs");
    session.set_services(rbx_lua::server::Services {
        device: rbx_lua::server::Device {
            touch: true,
            keyboard: false,
            mouse: false,
            gamepad: false,
        },
        ..Default::default()
    });
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(2.0);
    let first = output(&mut session);
    assert!(first.contains(&"up true".to_owned()), "{first:?}");
    let now = |session: &mut Session, seconds: f64| -> Vec<f32> {
        session.run_for(seconds);
        let lines = output(session);
        let last = lines.iter().rev().find_map(|l| l.strip_prefix("s "));
        last.unwrap_or_else(|| panic!("{lines:?}"))
            .split(' ')
            .map(|n| n.parse().unwrap())
            .collect()
    };
    let start = now(&mut session, 0.1);
    assert_eq!(start[6], 0.0, "still: {start:?}");

    // Half way up the stick walks, half speed, away from the camera.
    session.input(0, touch(0, 120.0, 500.0, Phase::Began));
    session.input(0, touch(0, 120.0, 480.0, Phase::Moved));
    session.run_for(0.1);
    let rings = output(&mut session);
    // Where the finger landed and where it is, under the top bar's 58.
    for ring in ["ring true 80 120 441", "ring true 40 120 421"] {
        assert!(rings.iter().any(|line| line.starts_with(ring)), "{rings:?}");
    }
    let walked = now(&mut session, 1.0);
    assert!((walked[6] - 0.5).abs() < 0.05, "half tilt: {walked:?}");
    let gone = [walked[0] - start[0], walked[1] - start[1]];
    assert!(gone[0] * start[3] + gone[1] * start[4] > 3.0, "{gone:?}");

    // A second finger turns the camera without stopping the walk.
    session.input(0, touch(1, 500.0, 200.0, Phase::Began));
    session.input(0, touch(1, 600.0, 200.0, Phase::Moved));
    let turned = now(&mut session, 0.1);
    let along = turned[3] * walked[3] + turned[4] * walked[4];
    assert!(along < 0.9, "{walked:?} {turned:?}");
    assert!(turned[6] > 0.4, "{turned:?}");
    session.input(0, touch(0, 120.0, 480.0, Phase::Ended));
    assert_eq!(now(&mut session, 0.2)[6], 0.0);

    // Two fingers closing in take the camera away by as much.
    let far = now(&mut session, 0.1)[5];
    session.input(0, touch(2, 500.0, 200.0, Phase::Began));
    session.input(0, touch(2, 550.0, 200.0, Phase::Moved));
    let zoomed = now(&mut session, 0.1)[5];
    assert!((zoomed / far - 2.0).abs() < 0.1, "{far} {zoomed}");
    session.input(0, touch(1, 600.0, 200.0, Phase::Ended));
    session.input(0, touch(2, 550.0, 200.0, Phase::Ended));

    // And the button jumps, once.
    let before = now(&mut session, 0.1);
    let at = [before[7], before[8] + 58.0];
    session.input(0, touch(3, at[0], at[1], Phase::Began));
    let risen = now(&mut session, 0.4);
    assert!(risen[2] > before[2] + 3.0, "{before:?} {risen:?}");
    session.input(0, touch(3, at[0], at[1], Phase::Ended));
}

/// A gamepad on a phone takes the touch controls off the screen for as long
/// as it's played with.
#[test]
fn a_phones_gamepad_takes_over_from_the_fingers() {
    let source = r#"
local UIS = game:GetService("UserInputService")
local player = game:GetService("Players").LocalPlayer
local character = player.Character or player.CharacterAdded:Wait()
local humanoid = character:WaitForChild("Humanoid")
script.Parent.Button.Visible = false
local sticks = player.PlayerGui:WaitForChild("TouchGui")
game:GetService("ContextActionService"):BindAction("Go", function() end, true, Enum.KeyCode.E)
local buttons = player.PlayerGui:WaitForChild("ContextActionGui")
game:GetService("RunService").Heartbeat:Connect(function()
	print("s", sticks.Enabled, buttons.Enabled, UIS.GamepadEnabled, humanoid.MoveDirection.Magnitude > 0.9)
end)
"#;
    let mut session = Session::new(place(source)).expect("the place runs");
    session.set_services(rbx_lua::server::Services {
        device: rbx_lua::server::Device {
            touch: true,
            keyboard: false,
            mouse: false,
            gamepad: false,
        },
        ..Default::default()
    });
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(2.0);
    let mut now = |inputs: Vec<Input>| -> String {
        for input in inputs {
            session.input(0, input);
        }
        session.run_for(0.3);
        let lines = output(&mut session);
        let last = lines.iter().rev().find_map(|l| l.strip_prefix("s "));
        last.unwrap_or_else(|| panic!("{lines:?}")).to_owned()
    };
    let pad = |connected| Input::Gamepad { pad: 1, connected };
    let stick = |y| Input::GamepadAxis {
        pad: 1,
        code: "Thumbstick1".into(),
        position: [0.0, y, 0.0],
    };
    let finger = |phase| touch(0, 500.0, 200.0, phase);

    assert_eq!(now(vec![]), "true true false false");
    // Only plugged in, it isn't played with yet.
    assert_eq!(now(vec![pad(true)]), "true true true false");
    assert_eq!(now(vec![stick(1.0)]), "false false true true");
    assert_eq!(now(vec![stick(0.0)]), "false false true false");
    assert_eq!(now(vec![finger(Phase::Began)]), "true true true false");
    assert_eq!(now(vec![finger(Phase::Ended)]), "true true true false");
    assert_eq!(now(vec![stick(1.0)]), "false false true true");
    // One that goes away in the middle leaves the fingers something to
    // play with.
    assert_eq!(now(vec![stick(0.0), pad(false)]), "true true false false");
}
