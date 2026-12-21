//! Integration tests for `Instance.new`'s class defaults and the CFrame-backed
//! pseudo-properties (`Position`, `Orientation`, `Rotation`, `BrickColor`).

use rbx_dom::{Ref, Variant, Vector3Data, WeakDom};
use rbx_lua::Runtime;
use rbx_reflection::ReflectionDatabase;

const PLACE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/tests/TestPlace.rbxl"
));

fn runtime() -> Runtime {
    let dom = rbx_binary::deserialize(PLACE).expect("fixture must deserialize");
    Runtime::new(dom, ReflectionDatabase::embedded()).expect("runtime must start")
}

fn find_named(dom: &WeakDom, name: &str) -> Option<Ref> {
    let mut stack = dom.root_refs().to_vec();
    while let Some(current) = stack.pop() {
        let Some(instance) = dom.get(current) else {
            continue;
        };
        if instance.name() == name {
            return Some(current);
        }
        stack.extend_from_slice(instance.children());
    }
    None
}

#[test]
fn instance_new_gets_studio_like_part_defaults() {
    let mut runtime = runtime();
    runtime
        .run(r#"Instance.new("Part", workspace).Name = "FreshPart""#)
        .expect("script must run");

    let dom = runtime.dom();
    let referent = find_named(&dom, "FreshPart").expect("the new Part exists");
    let part = dom.get(referent).expect("instance is in the DOM");

    // Exact file-storage keys, per `assets/tests/TestPlace.rbxl`'s own Part.
    assert_eq!(
        part.properties().get("size"),
        Some(&Variant::Vector3(Vector3Data {
            x: 4.0,
            y: 1.2,
            z: 2.0
        }))
    );
    assert!(matches!(
        part.properties().get("CFrame"),
        Some(Variant::CFrame(frame))
            if frame.position == Vector3Data { x: 0.0, y: 0.0, z: 0.0 }
    ));
    assert_eq!(
        part.properties().get("Color3uint8"),
        Some(&Variant::Color3uint8 {
            r: 163,
            g: 162,
            b: 165
        })
    );
    assert_eq!(part.properties().get("Material"), Some(&Variant::Enum(256)));
    assert_eq!(part.properties().get("shape"), Some(&Variant::Enum(1)));
    assert_eq!(
        part.properties().get("Anchored"),
        Some(&Variant::Bool(false))
    );
    assert_eq!(
        part.properties().get("CanCollide"),
        Some(&Variant::Bool(true))
    );
}

#[test]
fn position_setter_keeps_the_existing_rotation() {
    let mut runtime = runtime();
    let output = runtime
        .run(
            r#"
            local p = Instance.new("Part")
            p.CFrame = CFrame.Angles(0, math.rad(90), 0)
            p.Position = Vector3.new(1, 2, 3)
            print(p.Position)
            local lv = p.CFrame.LookVector
            print(string.format("%.3f %.3f %.3f", lv.X, lv.Y, lv.Z))
        "#,
        )
        .expect("script must run");

    // A negated zero component keeps its sign, which Luau prints as "-0"
    // (same quirk the existing `cframe_composition_and_inverse` test notes).
    assert_eq!(output.lines(), ["1, 2, 3", "-1.000 -0.000 0.000"]);
}

#[test]
fn orientation_setter_matches_rotating_the_look_vector() {
    let mut runtime = runtime();
    let output = runtime
        .run(
            r#"
            local p = Instance.new("Part")
            p.Orientation = Vector3.new(0, 90, 0)
            local lv = p.CFrame.LookVector
            print(string.format("%.3f %.3f %.3f", lv.X, lv.Y, lv.Z))

            local o = p.Orientation
            print(string.format("%.3f %.3f %.3f", o.X, o.Y, o.Z))
            local r = p.Rotation
            print(string.format("%.3f %.3f %.3f", r.X, r.Y, r.Z))
        "#,
        )
        .expect("script must run");

    // Derived the same way the existing `cframe_composition_and_inverse` test
    // checks CFrame.Angles: rotating (0, 0, -1) 90 degrees around Y points -X.
    // Negated zero components keep their sign in the look vector, same as
    // that test's -0 quirk; `Orientation`/`Rotation` read a plain 0, as an
    // upright part's `Rotation` does in Studio (`0, 0, 0`, not `-0, 0, 0`).
    assert_eq!(
        output.lines(),
        [
            "-1.000 -0.000 0.000",
            "0.000 90.000 0.000",
            "0.000 90.000 0.000",
        ]
    );
}

#[test]
fn size_and_color_are_explicit_property_aliases() {
    let mut runtime = runtime();
    runtime
        .run(
            r#"
            local p = Instance.new("Part", workspace)
            p.Name = "Aliased"
            p.Size = Vector3.new(5, 6, 7)
            p.Color = Color3.new(1, 0, 0)
        "#,
        )
        .expect("script must run");

    let dom = runtime.dom();
    let referent = find_named(&dom, "Aliased").expect("the part exists");
    let part = dom.get(referent).expect("instance is in the DOM");

    // `Size`/`Color` are scripting names; the file stores `size`/`Color3uint8`.
    assert_eq!(
        part.properties().get("size"),
        Some(&Variant::Vector3(Vector3Data {
            x: 5.0,
            y: 6.0,
            z: 7.0
        }))
    );
    assert_eq!(
        part.properties().get("Color3uint8"),
        Some(&Variant::Color3uint8 { r: 255, g: 0, b: 0 })
    );
}

#[test]
fn brick_color_new_accepts_a_known_name_or_a_number() {
    let mut runtime = runtime();
    let output = runtime
        .run(r#"print(BrickColor.new("Bright red").Number, BrickColor.new(21).Number)"#)
        .expect("script must run");

    assert_eq!(output.lines(), ["21 21"]);
}

#[test]
fn brick_color_new_falls_back_to_medium_stone_grey() {
    // What `BrickColor.new` documents for a name or number the table lacks.
    let mut runtime = runtime();
    let output = runtime
        .run(r#"print(BrickColor.new("Not A Real Color").Name, BrickColor.new(9999).Number)"#)
        .expect("script must run");

    assert_eq!(output.lines(), ["Medium stone grey 194"]);
}

#[test]
fn brick_color_new_finds_the_closest_colour_and_the_palette() {
    let mut runtime = runtime();
    let output = runtime
        .run(r#"print(BrickColor.new(1, 0, 0).Name, BrickColor.palette(70).Name)"#)
        .expect("script must run");

    assert_eq!(output.lines(), ["Really red Gold"]);
}

#[test]
fn assigning_a_brick_color_writes_color3uint8() {
    let mut runtime = runtime();
    runtime
        .run(
            r#"
            local p = Instance.new("Part", workspace)
            p.Name = "Reddish"
            p.BrickColor = BrickColor.new("Bright red")
        "#,
        )
        .expect("script must run");

    let dom = runtime.dom();
    let referent = find_named(&dom, "Reddish").expect("the part exists");
    let part = dom.get(referent).expect("instance is in the DOM");

    assert_eq!(
        part.properties().get("Color3uint8"),
        Some(&Variant::Color3uint8 {
            r: 196,
            g: 40,
            b: 28
        })
    );
}

#[test]
fn instance_new_without_a_parent_can_be_reparented_later() {
    let mut runtime = runtime();
    let output = runtime
        .run(
            r#"
            local p = Instance.new("Part")
            p.Name = "Orphan"
            -- An unparented instance is a root of the DOM, but only a
            -- service's parent reads as `game`: this one has none, as in
            -- Roblox.
            local before = p.Parent
            p.Parent = workspace
            print(before, p.Parent == workspace, workspace.Orphan == p)
        "#,
        )
        .expect("a parentless instance must still exist and be reparentable");

    assert_eq!(output.lines(), ["nil true true"]);
}

#[test]
fn new_handles_show_every_face_and_axis() {
    let mut runtime = runtime();
    runtime
        .run(
            r#"
            Instance.new("Handles", workspace).Name = "H"
            Instance.new("ArcHandles", workspace).Name = "A"
        "#,
        )
        .expect("script must run");
    let dom = runtime.dom();
    let find = |name: &str| {
        let workspace = dom
            .root_refs()
            .iter()
            .copied()
            .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
            .expect("workspace");
        let child = dom.get(workspace).unwrap().children().iter().copied();
        child
            .filter_map(|r| dom.get(r))
            .find(|i| i.name() == name)
            .expect("created")
            .properties()
            .clone()
    };
    assert_eq!(
        find("H").get("Faces"),
        Some(&rbx_dom::Variant::Faces(rbx_dom::Faces::from_bits(
            0b11_1111
        )))
    );
    assert_eq!(
        find("A").get("Axes"),
        Some(&rbx_dom::Variant::Axes(rbx_dom::Axes {
            x: true,
            y: true,
            z: true
        }))
    );
}

/// Every property of a fresh `HumanoidDescription`, read in the Command Bar,
/// against what Studio 0.749's Command Bar read (`typeof`, then the value).
#[test]
fn humanoid_description_reads_like_studio() {
    let studio = "\
AccessoryBlob\tERR\tAccessoryBlob is not a valid member of HumanoidDescription \"HumanoidDescription\"
BackAccessory\tstring\t
BodyTypeScale\tnumber\t0.30000001192092896
ClimbAnimation\tnumber\t0
DepthScale\tnumber\t1
Face\tnumber\t0
FaceAccessory\tstring\t
FallAnimation\tnumber\t0
FrontAccessory\tstring\t
GraphicTShirt\tnumber\t0
HairAccessory\tstring\t
HatAccessory\tstring\t
Head\tnumber\t0
HeadColor\tColor3\t0, 0, 0
HeadScale\tnumber\t1
HeightScale\tnumber\t1
IdleAnimation\tnumber\t0
JumpAnimation\tnumber\t0
LeftArm\tnumber\t0
LeftArmColor\tColor3\t0, 0, 0
LeftLeg\tnumber\t0
LeftLegColor\tColor3\t0, 0, 0
MoodAnimation\tnumber\t0
NeckAccessory\tstring\t
NumberEmotesLoaded\tERR\tThe current thread cannot read 'NumberEmotesLoaded' (lacking capability RobloxScript)
Pants\tnumber\t0
ProportionScale\tnumber\t1
ResetIncludesBodyParts\tERR\tThe current thread cannot read 'ResetIncludesBodyParts' (lacking capability RobloxScript)
RightArm\tnumber\t0
RightArmColor\tColor3\t0, 0, 0
RightLeg\tnumber\t0
RightLegColor\tColor3\t0, 0, 0
RunAnimation\tnumber\t0
Shirt\tnumber\t0
ShouldersAccessory\tstring\t
StaticFacialAnimation\tboolean\tfalse
SwimAnimation\tnumber\t0
Torso\tnumber\t0
TorsoColor\tColor3\t0, 0, 0
UseAvatarSettings\tboolean\tfalse
WaistAccessory\tstring\t
WalkAnimation\tnumber\t0
WidthScale\tnumber\t1
Archivable\tboolean\ttrue
IsInSandbox\tERR\tIsInSandbox is not a valid member of HumanoidDescription \"HumanoidDescription\"
Name\tstring\tHumanoidDescription
Parent\tnil\tnil
PredictionMode\tERR\tPredictionMode is not a valid member of HumanoidDescription \"HumanoidDescription\"
SourceAssetId\tERR\tThe current thread cannot read 'SourceAssetId' (lacking capability RobloxScript)
ClassName\tstring\tHumanoidDescription
className\tstring\tHumanoidDescription
children\t0";
    let names: Vec<&str> = studio
        .lines()
        .map(|l| l.split('\t').next().unwrap())
        .collect();
    let probe = format!(
        r#"
        local hd = Instance.new("HumanoidDescription")
        for _, n in ipairs({{"{}"}}) do
            local ok, v = pcall(function() return hd[n] end)
            print(n .. "\t" .. (ok and (typeof(v) .. "\t" .. tostring(v)) or ("ERR\t" .. tostring(v))))
        end
        print("children\t" .. #hd:GetChildren())
        "#,
        names[..names.len() - 1].join(r#"",""#)
    );
    let out = runtime().run(&probe).expect("probe runs").lines().to_vec();
    assert_eq!(out, studio.lines().collect::<Vec<_>>());
}

/// Properties the engine fills in rather than the file, read on fresh
/// instances, as real Studio 0.749's Command Bar printed them: an enum's
/// item 0 when nothing says otherwise, the measured ones where it isn't,
/// `Content.none`, and `BodyColors`' BrickColor views.
#[test]
fn engine_filled_properties_read_like_studio() {
    let studio = "\
Player.CameraMode|true|Enum.CameraMode.Classic
Player.DevCameraOcclusionMode|true|Enum.DevCameraOcclusionMode.Zoom
Player.DevComputerCameraMode|true|Enum.DevComputerCameraMovementMode.UserChoice
Player.DevComputerMovementMode|true|Enum.DevComputerMovementMode.UserChoice
Player.DevTouchCameraMode|true|Enum.DevTouchCameraMovementMode.UserChoice
Player.DevTouchMovementMode|true|Enum.DevTouchMovementMode.UserChoice
Player.MembershipType|true|Enum.MembershipType.None
Player.AgeChecked|true|Enum.AgeCheckStatus.Unchecked
Player.DeviceTrustLevel|true|Enum.PlayerDeviceTrustLevel.Pending
Player.FrustumStreaming|true|Enum.FrustumStreamingMode.Default
Player.TeamColor|true|White
Decal.ResampleMode|true|Enum.ResamplerMode.Default
Decal.ColorMapContent|true|Content{SourceType=None}
Frame.GuiState|true|Enum.GuiState.Idle
Frame.InputSink|true|Enum.InputSink.None
ScreenGui.InputSinkEnabled|true|Enum.RolloutState.Default
SurfaceGui.Face|true|Enum.NormalId.Front
TrussPart.Style|true|Enum.Style.AlternatingSupports
MeshPart.CollisionFidelity|true|Enum.CollisionFidelity.Box
MeshPart.FluidFidelity|true|Enum.FluidFidelity.Automatic
Humanoid.FloorMaterial|true|Enum.Material.Air
Lighting.LightAttenuationMode|true|Enum.LightAttenuationMode.Legacy
RunService.RunState|true|Enum.RunState.Stopped
UIBlur.Strength|true|Enum.UIBlurStrength.Heavy
UIBlur.Color|true|1, 1, 1
UIBlur.Enabled|true|true
UIBlur.Transparency|true|0
UICorner.CornerRadius|true|0, 8
BodyColors.HeadColor|true|Cool yellow
BodyColors.TorsoColor|true|Dark green
Folder.ExplorerIconContent|true|Content{SourceType=None}
Model.ExplorerIconContent|true|Content{SourceType=None}
WrapLayer.UniformScaleContent|true|Content{SourceType=None}
ColorCorrectionEffect.ColorLutContent|true|Content{SourceType=None}
AvatarEffectDescription.EffectType|true|Enum.AvatarEffectType.None
AudioSearchParams.SortType|true|Enum.AudioSortType.Relevance
AudioSearchParams.AudioSubType|true|Enum.AudioSubType.Music
AvatarBodyRules.AvatarType|true|Enum.GameAvatarType.R15
AdGui.AdShape|true|Enum.AdShape.HorizontalRectangle
AdGui.Status|true|Enum.AdUnitStatus.Inactive
UIS.MouseBehavior|true|Enum.MouseBehavior.Default
UIS.PreferredInput|true|Enum.PreferredInput.KeyboardAndMouse
GuiService.PreferredTextSize|true|Enum.PreferredTextSize.Medium
GuiService.ViewportDisplaySize|true|Enum.DisplaySize.Small
VRService.GuiInputUserCFrame|true|Enum.UserCFrame.Head
Workspace.ReplicationFrequency|true|Enum.ReplicationMode.Automatic
DraggerService.DraggerMovementMode|true|Enum.DraggerMovementMode.Geometric
Part.CustomPhysicalProperties|true|nil";
    let probe = r#"
local out = {}
local function p(label, f)
	local ok, v = pcall(f)
	table.insert(out, "" .. label .. "|" .. tostring(ok) .. "|" .. tostring(v))
end
local players = game:GetService("Players")
local lp = players.LocalPlayer or players:CreateLocalPlayer()
for _, k in { "CameraMode", "DevCameraOcclusionMode", "DevComputerCameraMode", "DevComputerMovementMode", "DevTouchCameraMode", "DevTouchMovementMode", "MembershipType", "AgeChecked", "DeviceTrustLevel", "FrustumStreaming", "TeamColor" } do
	p("Player." .. k, function() return lp[k] end)
end
local function new(c) return Instance.new(c) end
p("Decal.ResampleMode", function() return new("Decal").ResampleMode end)
p("Decal.ColorMapContent", function() return new("Decal").ColorMapContent end)
p("Frame.GuiState", function() return new("Frame").GuiState end)
p("Frame.InputSink", function() return new("Frame").InputSink end)
p("ScreenGui.InputSinkEnabled", function() return new("ScreenGui").InputSinkEnabled end)
p("SurfaceGui.Face", function() return new("SurfaceGui").Face end)
p("TrussPart.Style", function() return new("TrussPart").Style end)
p("MeshPart.CollisionFidelity", function() return new("MeshPart").CollisionFidelity end)
p("MeshPart.FluidFidelity", function() return new("MeshPart").FluidFidelity end)
p("Humanoid.FloorMaterial", function() return new("Humanoid").FloorMaterial end)
p("Lighting.LightAttenuationMode", function() return game:GetService("Lighting").LightAttenuationMode end)
p("RunService.RunState", function() return game:GetService("RunService").RunState end)
p("UIBlur.Strength", function() return new("UIBlur").Strength end)
p("UIBlur.Color", function() return new("UIBlur").Color end)
p("UIBlur.Enabled", function() return new("UIBlur").Enabled end)
p("UIBlur.Transparency", function() return new("UIBlur").Transparency end)
p("UICorner.CornerRadius", function() return new("UICorner").CornerRadius end)
p("BodyColors.HeadColor", function() return new("BodyColors").HeadColor end)
p("BodyColors.TorsoColor", function() return new("BodyColors").TorsoColor end)
p("Folder.ExplorerIconContent", function() return new("Folder").ExplorerIconContent end)
p("Model.ExplorerIconContent", function() return new("Model").ExplorerIconContent end)
p("WrapLayer.UniformScaleContent", function() return new("WrapLayer").UniformScaleContent end)
p("ColorCorrectionEffect.ColorLutContent", function() return new("ColorCorrectionEffect").ColorLutContent end)
p("AvatarEffectDescription.EffectType", function() return new("AvatarEffectDescription").EffectType end)
p("AudioSearchParams.SortType", function() return new("AudioSearchParams").SortType end)
p("AudioSearchParams.AudioSubType", function() return new("AudioSearchParams").AudioSubType end)
p("AvatarBodyRules.AvatarType", function() return new("AvatarBodyRules").AvatarType end)
p("AdGui.AdShape", function() return new("AdGui").AdShape end)
p("AdGui.Status", function() return new("AdGui").Status end)
p("UIS.MouseBehavior", function() return game:GetService("UserInputService").MouseBehavior end)
p("UIS.PreferredInput", function() return game:GetService("UserInputService").PreferredInput end)
p("GuiService.PreferredTextSize", function() return game:GetService("GuiService").PreferredTextSize end)
p("GuiService.ViewportDisplaySize", function() return game:GetService("GuiService").ViewportDisplaySize end)
p("VRService.GuiInputUserCFrame", function() return game:GetService("VRService").GuiInputUserCFrame end)
p("Workspace.ReplicationFrequency", function() return workspace.ReplicationFrequency end)
p("DraggerService.DraggerMovementMode", function() return game:GetService("DraggerService").DraggerMovementMode end)
p("Part.CustomPhysicalProperties", function() return new("Part").CustomPhysicalProperties end)
for _, l in out do print(l) end
"#;
    let out = runtime().run(probe).expect("probe runs").lines().to_vec();
    assert_eq!(out, studio.lines().collect::<Vec<_>>());
}
