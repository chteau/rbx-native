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
    // Negated zero components keep their sign, same as that test's -0 quirk.
    assert_eq!(
        output.lines(),
        [
            "-1.000 -0.000 0.000",
            "-0.000 90.000 0.000",
            "-0.000 90.000 0.000",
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
