//! What the command bar shares with a Local Run: the services and methods
//! that answer in Edit through the run's own code (`rbx_sim::edit_world`).

use rbx_lua::Runtime;
use rbx_reflection::ReflectionDatabase;

const PLACE: &[u8] = include_bytes!("../../../assets/tests/TestPlace.rbxl");

fn runtime() -> Runtime {
    rbx_sim::edit_world::serve();
    let dom = rbx_binary::deserialize(PLACE).expect("the fixture opens");
    Runtime::new(dom, ReflectionDatabase::embedded()).expect("a VM")
}

fn printed(source: &str) -> String {
    match runtime().run(source) {
        Ok(output) => output.lines().join("\n"),
        Err(error) => format!("ERROR {error}"),
    }
}

#[test]
fn a_ray_hits_a_ball_where_the_ball_is() {
    let hit = printed(
        "local p = Instance.new('Part') p.Shape = 'Ball' p.Size = Vector3.one * 4 \
         p.Position = Vector3.new(0, 500, 0) p.Anchored = true p.Parent = workspace \
         print(workspace:Raycast(Vector3.new(1.9, 510, 1.9), Vector3.new(0, -20, 0))) \
         print(workspace:Raycast(Vector3.new(0, 510, 0), Vector3.new(0, -20, 0)).Instance == p)",
    );
    assert_eq!(hit, "nil\ntrue");
}

#[test]
fn a_ray_sees_terrain_filled_since_the_last_one() {
    let hits = printed(
        "local t = workspace.Terrain local at, down = Vector3.new(900, 60, 900), Vector3.new(0, -80, 0) \
         print(workspace:Raycast(at, down).Instance) \
         t:FillBlock(CFrame.new(900, 0, 900), Vector3.one * 32, Enum.Material.Grass) \
         print(workspace:Raycast(at, down).Instance) t:Clear() print(workspace:Raycast(at, down).Instance)",
    );
    assert_eq!(hits, "Baseplate\nTerrain\nBaseplate");
}

#[test]
fn a_tween_plays_over_its_time() {
    let got = printed(
        "local p = Instance.new('Part', workspace) \
         local t = game:GetService('TweenService'):Create(p, TweenInfo.new(0.2), {Transparency = 1}) \
         t:Play() print(p.Transparency) print(t.Completed:Wait(), p.Transparency)",
    );
    assert_eq!(got, "0\nEnum.PlaybackState.Completed 1");
}

#[test]
fn the_places_own_data_is_read_and_written() {
    for (source, answer) in [
        (
            "game:GetService('EncodingService'):Base64Encode(buffer.fromstring('hi'))",
            "buffer",
        ),
        ("workspace.CurrentCamera:ViewportPointToRay(0, 0)", "Ray"),
        ("Instance.new('Humanoid'):GetAccessories()", "table"),
        (
            "game:GetService('Players'):GetPlayerFromCharacter(workspace)",
            "nil",
        ),
        (
            "game:GetService('StarterGui'):GetCoreGuiEnabled(Enum.CoreGuiType.Chat)",
            "boolean",
        ),
        ("Instance.new('AudioFader'):GetInputPins()", "table"),
    ] {
        assert_eq!(
            printed(&format!("print(typeof(({source})))")),
            answer,
            "{source}"
        );
    }
    let text = printed(
        "local E = game:GetService('EncodingService') \
         for _, s in {'', 'a', 'ab', 'abc', 'Hello, world', '\\0\\255\\254\\1'} do \
             local coded = E:Base64Encode(buffer.fromstring(s)) \
             print(buffer.tostring(coded), buffer.tostring(E:Base64Decode(coded)) == s) end",
    );
    assert_eq!(
        text,
        " true\nYQ== true\nYWI= true\nYWJj true\nSGVsbG8sIHdvcmxk true\nAP/+AQ== true"
    );
    let curve = printed(
        "local linear = Enum.KeyInterpolationMode.Linear local c = Instance.new('FloatCurve') \
         c:InsertKey(FloatCurveKey.new(0, 1, linear)) c:InsertKey(FloatCurveKey.new(1, 3, linear)) \
         print(c:GetValueAtTime(0.5), #c:GetKeys())",
    );
    assert_eq!(curve, "2 2");
    let sequence = printed(
        "local k, f = Instance.new('KeyframeSequence'), Instance.new('Keyframe') \
         k:AddKeyframe(f) print(#k:GetKeyframes(), f.Parent == k)",
    );
    assert_eq!(sequence, "1 true");
    let rule = printed(
        "local s = Instance.new('StyleRule') s:SetProperty('BorderSizePixel', 5) \
         print(s:GetProperty('BorderSizePixel'))",
    );
    assert_eq!(rule, "5");
    let emotes = printed(
        "local d = Instance.new('HumanoidDescription') d:AddEmote('Wave', 1) \
         print(d:GetEmotes().Wave[1])",
    );
    assert_eq!(emotes, "1");
}

/// Calls Studio's edit mode takes and does nothing with: ours has to do
/// nothing as quietly, not warn that they are missing.
#[test]
fn what_does_nothing_in_studio_says_nothing_here() {
    let said = printed(
        "local new = Instance.new local get = function(name) return game:GetService(name) end \
         new('Tool'):Activate() new('Tool'):Deactivate() \
         new('TextBox'):CaptureFocus() new('TextBox'):ReleaseFocus() \
         new('Humanoid'):ChangeState(Enum.HumanoidStateType.Jumping) \
         new('Animator'):StepAnimations(0.1) new('Animator'):ApplyJointVelocities({}) \
         new('ProximityPrompt'):InputHoldBegin() new('ProximityPrompt'):InputHoldEnd() \
         new('AudioAnalyzer'):GetSpectrum() get('ReplicatedFirst'):RemoveDefaultLoadingScreen() \
         get('GamepadService'):EnableGamepadCursor() get('GamepadService'):DisableGamepadCursor() \
         get('JointsService'):ShowPermissibleJoints() \
         get('RunService'):SetPredictionMode(new('Part'), Enum.PredictionMode.Off) \
         get('TeleportService'):SetTeleportGui(new('ScreenGui')) \
         print(get('TeleportService'):GetArrivingTeleportGui(), \
         get('TeleportService'):GetLocalPlayerTeleportData(), \
         get('UserInputService'):GetFocusedTextBox())",
    );
    assert_eq!(said, "nil nil nil");
}

#[test]
fn a_script_is_read_and_edited_through_the_editor_service() {
    let said = printed(
        "local E, s = game:GetService('ScriptEditorService'), Instance.new('Script') \
         s.Source = 'a' E:UpdateSourceAsync(s, function(old) return old .. 'b' end) \
         E:UpdateSourceAsync(s, function() return nil end) \
         print(E:GetEditorSource(s), s.Source, (pcall(E.GetEditorSource, E, workspace)))",
    );
    assert_eq!(said, "ab ab false");
}

#[test]
fn a_motor_keeps_the_angle_it_is_asked_for() {
    let said =
        printed("local m = Instance.new('Motor') m:SetDesiredAngle(1.5) print(m.DesiredAngle)");
    assert_eq!(said, "1.5");
}

/// The methods of the API that still do nothing in Edit, one warning each:
/// `cargo test -p rbx_sim --test edit_world -- --ignored --nocapture`.
#[test]
#[ignore = "a listing, not a check"]
fn what_edit_still_lacks() {
    let mut runtime = runtime();
    let db = ReflectionDatabase::embedded();
    let mut names: Vec<&str> = db.class_names().collect();
    names.sort_unstable();
    for name in names {
        let class = db.class(name).expect("it was just listed");
        let made = match name {
            "BasePart" => "Part",
            "GuiObject" => "Frame",
            _ if db.is_creatable(name) || db.is_service(name) => name,
            _ => continue,
        };
        let functions = class.functions.iter().filter(|f| !f.deprecated);
        let keys: Vec<String> = functions.map(|f| format!("{:?}", f.name)).collect();
        let make = match db.is_service(made) {
            true => format!("game:GetService('{made}')"),
            false => format!("Instance.new('{made}')"),
        };
        let output = runtime.run(&format!(
            "local ok, i = pcall(function() return {make} end) \
             if ok and i then for _, k in {{{}}} do pcall(function() return i[k] end) end end",
            keys.join(",")
        ));
        for line in output.iter().flat_map(|output| output.lines()) {
            if let Some((member, _)) = line.split_once(" isn't implemented") {
                println!("{member}");
            }
        }
    }
}
