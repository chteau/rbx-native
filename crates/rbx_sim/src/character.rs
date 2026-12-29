//! What a player's character is made of: our own `Animate`, `Health` and
//! `RbxCharacterSounds` scripts, and the noob, the character of a player
//! we have no avatar for (classic yellow, blue and green blocks, our own R6
//! rig, no Roblox assets).

use rbx_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};

pub mod animate;

/// Our own `Health` script: while the humanoid is hurt and alive it heals
/// 1% of `MaxHealth` a second, the rate the Humanoid docs give for the
/// default regeneration.
pub const HEALTH_SOURCE: &str = include_str!("character/Health.luau");

/// Our own `PlayerModule`: the default controls and camera of Play (local).
pub const PLAYER_MODULE_SOURCE: &str = include_str!("character/PlayerModule.luau");

/// The `LocalScript` that starts it.
pub const PLAYER_LOADER_SOURCE: &str = "require(script.Parent:WaitForChild(\"PlayerModule\"))\n";

/// Our own `RbxCharacterSounds`: footsteps, jump, landing, falling,
/// climbing, swimming, splash, getting up and death, made on each client.
pub const CHARACTER_SOUNDS_SOURCE: &str = include_str!("character/CharacterSounds.luau");

/// The client's own files those sounds play (`rbxasset://` paths), for an
/// offline pack to keep.
pub const CHARACTER_SOUND_FILES: [&str; 8] = [
    "sounds/action_falling.ogg",
    "sounds/action_footsteps_plastic.mp3",
    "sounds/action_get_up.mp3",
    "sounds/action_jump.mp3",
    "sounds/action_jump_land.mp3",
    "sounds/action_swim.mp3",
    "sounds/impact_water.mp3",
    "sounds/uuhhh.mp3",
];

/// `BrickColor`s of the noob: Bright yellow, Bright blue, Br. yellowish
/// green.
const YELLOW: u32 = 24;
const BLUE: u32 = 23;
const GREEN: u32 = 119;
/// Torso, skin and legs in a game sealed off from Roblox (an exported one):
/// the noob's own colours are Roblox's, not something to hand out.
const PLAIN: [u32; 3] = [107, 18, 199];

/// The default face, a built-in texture of every Roblox install.
const FACE: &str = "rbxasset://textures/face.png";
/// `NormalId.Front`.
const FRONT: u32 = 5;

/// Gives a block `head` the round shape of a classic one: a `SpecialMesh`
/// named `Mesh`, as Studio's R6 rigs carry at a `scale` of 1.25.
pub fn round_head(dom: &mut WeakDom, head: Ref, scale: f32) {
    let mesh = dom.new_instance("SpecialMesh", "Mesh", Some(head));
    let _ = dom.set_property(mesh, "MeshType", Variant::Enum(0));
    let _ = dom.set_property(mesh, "Scale", v3([scale; 3]));
}

/// Gives `head` the default face: a `Decal` named `face` on its front, as
/// every default character carries. A dynamic head (one with a
/// `FaceControls`) has its face in its mesh and gets none, as in Studio
/// 0.751, whose R15 characters carry no `Decal`.
pub fn add_face(dom: &mut WeakDom, head: Ref) {
    let dynamic = dom.get(head).is_some_and(|h| {
        h.children()
            .iter()
            .any(|c| dom.get(*c).is_some_and(|c| c.class() == "FaceControls"))
    });
    if dynamic {
        return;
    }
    let face = dom.new_instance("Decal", "face", Some(head));
    let _ = dom.set_property(
        face,
        "Texture",
        Variant::Content(rbx_dom::Content::Uri(FACE.into())),
    );
    let _ = dom.set_property(face, "Face", Variant::Enum(FRONT));
}

/// What a part's `Color` holds for a `BrickColor` number.
fn rgb(number: u32) -> [u8; 3] {
    rbx_dom::BrickColor::from_number(number).map_or([163, 162, 165], |c| c.rgb)
}

/// A noob joint: name, Part0, Part1, C0 and C1 positions, the rotation.
type Joint = (
    &'static str,
    &'static str,
    &'static str,
    [f32; 3],
    [f32; 3],
    [f32; 9],
);

const ROOT_ROT: [f32; 9] = [-1., 0., 0., 0., 0., 1., 0., 1., 0.];
const RIGHT_ROT: [f32; 9] = [0., 0., 1., 0., 1., 0., -1., 0., 0.];
const LEFT_ROT: [f32; 9] = [0., 0., -1., 0., 1., 0., 1., 0., 0.];
const IDENTITY: [f32; 9] = [1., 0., 0., 0., 1., 0., 0., 0., 1.];

fn cf(p: [f32; 3], rotation: [f32; 9]) -> Variant {
    Variant::CFrame(CFrameData {
        position: Vector3Data {
            x: p[0],
            y: p[1],
            z: p[2],
        },
        rotation,
    })
}

fn v3(v: [f32; 3]) -> Variant {
    Variant::Vector3(Vector3Data {
        x: v[0],
        y: v[1],
        z: v[2],
    })
}

/// Builds the noob, feet at the origin, facing -Z, as a root of `dom` (or
/// under `parent`). R6, so the R6 default animations drive it.
pub fn noob(dom: &mut WeakDom, name: &str, parent: Option<Ref>) -> Ref {
    let [torso, skin, legs] = match rbx_assets::sealed::is_sealed() {
        true => PLAIN,
        false => [BLUE, YELLOW, GREEN],
    };
    let model = dom.new_instance("Model", name, parent);
    let parts: [(&str, [f32; 3], [f32; 3], u32); 7] = [
        ("HumanoidRootPart", [2., 2., 1.], [0., 3., 0.], torso),
        ("Torso", [2., 2., 1.], [0., 3., 0.], torso),
        ("Head", [2., 1., 1.], [0., 4.5, 0.], skin),
        ("Left Arm", [1., 2., 1.], [-1.5, 3., 0.], skin),
        ("Right Arm", [1., 2., 1.], [1.5, 3., 0.], skin),
        ("Left Leg", [1., 2., 1.], [-0.5, 1., 0.], legs),
        ("Right Leg", [1., 2., 1.], [0.5, 1., 0.], legs),
    ];
    let mut refs = std::collections::HashMap::new();
    for (part_name, size, at, color) in parts {
        let part = dom.new_instance("Part", part_name, Some(model));
        let [r, g, b] = rgb(color);
        let props = [
            ("size", v3(size)),
            ("CFrame", cf(at, IDENTITY)),
            ("BrickColor", Variant::BrickColor(color)),
            ("Color3uint8", Variant::Color3uint8 { r, g, b }),
            ("Anchored", Variant::Bool(false)),
            ("CanCollide", Variant::Bool(true)),
        ];
        for (key, value) in props {
            let _ = dom.set_property(part, key, value);
        }
        match part_name {
            "HumanoidRootPart" => {
                let _ = dom.set_property(part, "Transparency", Variant::Float32(1.0));
            }
            "Head" => {
                round_head(dom, part, 1.25);
                add_face(dom, part);
            }
            _ => {}
        }
        refs.insert(part_name, part);
    }
    let joints: [Joint; 6] = [
        (
            "RootJoint",
            "HumanoidRootPart",
            "Torso",
            [0., 0., 0.],
            [0., 0., 0.],
            ROOT_ROT,
        ),
        (
            "Neck",
            "Torso",
            "Head",
            [0., 1., 0.],
            [0., -0.5, 0.],
            ROOT_ROT,
        ),
        (
            "Right Shoulder",
            "Torso",
            "Right Arm",
            [1., 0.5, 0.],
            [-0.5, 0.5, 0.],
            RIGHT_ROT,
        ),
        (
            "Left Shoulder",
            "Torso",
            "Left Arm",
            [-1., 0.5, 0.],
            [0.5, 0.5, 0.],
            LEFT_ROT,
        ),
        (
            "Right Hip",
            "Torso",
            "Right Leg",
            [1., -1., 0.],
            [0.5, 1., 0.],
            RIGHT_ROT,
        ),
        (
            "Left Hip",
            "Torso",
            "Left Leg",
            [-1., -1., 0.],
            [-0.5, 1., 0.],
            LEFT_ROT,
        ),
    ];
    for (joint_name, part0, part1, c0, c1, rotation) in joints {
        let joint = dom.new_instance("Motor6D", joint_name, Some(refs[part0]));
        let props = [
            ("Part0", Variant::Ref(refs[part0])),
            ("Part1", Variant::Ref(refs[part1])),
            ("C0", cf(c0, rotation)),
            ("C1", cf(c1, rotation)),
        ];
        for (key, value) in props {
            let _ = dom.set_property(joint, key, value);
        }
    }
    let _ = dom.set_property(model, "PrimaryPart", Variant::Ref(refs["Head"]));
    let humanoid = dom.new_instance("Humanoid", "Humanoid", Some(model));
    let _ = dom.set_property(humanoid, "RigType", Variant::Enum(0));
    dom.new_instance("Animator", "Animator", Some(humanoid));
    let colors = dom.new_instance("BodyColors", "Body Colors", Some(model));
    for (key, color) in [
        ("HeadColor", YELLOW),
        ("LeftArmColor", YELLOW),
        ("RightArmColor", YELLOW),
        ("TorsoColor", BLUE),
        ("LeftLegColor", GREEN),
        ("RightLegColor", GREEN),
    ] {
        let _ = dom.set_property(colors, key, Variant::BrickColor(color));
        let [r, g, b] = rgb(color).map(|c| f32::from(c) / 255.0);
        let _ = dom.set_property(
            colors,
            &format!("{key}3"),
            Variant::Color3(rbx_dom::Color3Data { r, g, b }),
        );
    }
    finish(dom, model, false);
    model
}

/// Gives a character what every character has: a Humanoid's `Animator`,
/// our `Animate` (for its rig) and `Health` scripts, unless it brought its
/// own.
pub fn finish(dom: &mut WeakDom, model: Ref, r15: bool) {
    let child = |dom: &WeakDom, parent: Ref, name: &str| {
        dom.get(parent)?
            .children()
            .iter()
            .copied()
            .find(|c| dom.get(*c).is_some_and(|i| i.name() == name))
    };
    if let Some(humanoid) = child(dom, model, "Humanoid") {
        let has_animator = dom.get(humanoid).is_some_and(|h| {
            h.children()
                .iter()
                .any(|c| dom.get(*c).is_some_and(|i| i.class() == "Animator"))
        });
        if !has_animator {
            dom.new_instance("Animator", "Animator", Some(humanoid));
        }
    }
    if child(dom, model, "Animate").is_none() {
        animate::add(dom, model, r15);
    }
    if child(dom, model, "Health").is_none() {
        let script = dom.new_instance("Script", "Health", Some(model));
        let _ = dom.set_property(script, "Source", Variant::String(HEALTH_SOURCE.into()));
    }
}

#[cfg(test)]
mod tests {
    use rbx_dom::{Content, Ref, Variant, WeakDom};

    /// The files listed for offline packs are the ones the script plays.
    #[test]
    fn the_sound_files_listed_are_the_ones_the_script_names() {
        let named: Vec<&str> = super::CHARACTER_SOUNDS_SOURCE
            .split("\"rbxasset://")
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
            .collect();
        let mut unique = named.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique, super::CHARACTER_SOUND_FILES);
    }

    fn child(dom: &WeakDom, parent: Ref, name: &str) -> Ref {
        dom.get(parent)
            .unwrap()
            .children()
            .iter()
            .copied()
            .find(|c| dom.get(*c).unwrap().name() == name)
            .unwrap()
    }

    #[test]
    fn the_noob_wears_the_classic_colours_and_the_default_face() {
        let mut dom = WeakDom::new();
        let model = super::noob(&mut dom, "Player1", None);
        let colour = |name: &str| {
            dom.get(child(&dom, model, name)).unwrap().properties()["BrickColor"].clone()
        };
        assert_eq!(colour("Head"), Variant::BrickColor(24));
        assert_eq!(colour("Torso"), Variant::BrickColor(23));
        assert_eq!(colour("Left Leg"), Variant::BrickColor(119));
        let face = dom
            .get(child(&dom, child(&dom, model, "Head"), "face"))
            .unwrap();
        assert_eq!(face.class(), "Decal");
        assert_eq!(
            face.properties()["Texture"],
            Variant::Content(Content::Uri("rbxasset://textures/face.png".into()))
        );
    }

    /// A dynamic head's face is its own: no decal goes over it.
    #[test]
    fn a_dynamic_head_gets_no_decal_face() {
        let mut dom = WeakDom::new();
        let head = dom.new_instance("MeshPart", "Head", None);
        dom.new_instance("FaceControls", "FaceControls", Some(head));
        super::add_face(&mut dom, head);
        assert_eq!(dom.get(head).unwrap().children().len(), 1);
    }
}
