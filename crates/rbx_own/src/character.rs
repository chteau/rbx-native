//! Our character: a friendly figure in a hooded vest, trousers and
//! trainers, on the standard R15 or R6 rig. Its meshes and the picture they
//! share come from `examples/make_character`, which describes them in code;
//! part names, sizes, joints and attachments are the standard ones, so
//! scripts, tools, accessories and other people's animations work on it.

use rbx_dom::{CFrameData, Color3Data, Content, Ref, Variant, Vector3Data, WeakDom};
use rbx_sim::character::animate;

use crate::Look;

mod files;
pub(crate) mod rig;

pub(crate) use files::file;

use rig::{Joint, Part, V3};

/// Colours of what shows the part's own: vest, skin, trousers, hair.
const VEST: [u8; 3] = [226, 92, 74];
const SKIN: [u8; 3] = [232, 184, 150];
const TROUSERS: [u8; 3] = [58, 70, 98];
const HAIR: [u8; 3] = [78, 52, 40];

const STRAIGHT: [f32; 9] = [1., 0., 0., 0., 1., 0., 0., 0., 1.];
/// A quarter turn forward: which way a hand's grip points.
const GRIP: [f32; 9] = [1., 0., 0., 0., 0., 1., 0., -1., 0.];

/// What makes a rig R6 or R15 besides its parts.
struct Kind {
    r15: bool,
    parts: &'static [Part],
    hip_height: f32,
}

const R15: Kind = Kind {
    r15: true,
    parts: &rig::R15,
    hip_height: 2.,
};
const R6: Kind = Kind {
    r15: false,
    parts: &rig::R6,
    hip_height: 0.,
};

/// A character of `look`, its feet on the origin and facing -Z, alone in a
/// tree: what a player spawns as, `Animate` and `Health` included.
pub fn character(look: Look, r15: bool) -> WeakDom {
    let mut dom = WeakDom::new();
    let kind = if r15 { &R15 } else { &R6 };
    match (look, r15) {
        (Look::Classic, false) => {
            rbx_sim::character::noob(&mut dom, "Player", None);
        }
        (_, _) => {
            let meshes = look == Look::RbxNative;
            let model = body(&mut dom, kind, meshes);
            if meshes {
                animate::add_playing(&mut dom, model, r15, |state, variant, _| {
                    motion_file(state, variant, r15)
                });
                if !r15 {
                    mood(&mut dom, model);
                }
            }
            rbx_sim::character::finish(&mut dom, model, r15);
        }
    }
    dom
}

fn motion_file(state: &str, variant: usize, r15: bool) -> String {
    format!("rbxasset://{}", crate::motion::path(state, variant, r15))
}

/// The face that blinks, which the stock R6 `Animate` has no folder for: an
/// R6 head has no face to move, ours does.
fn mood(dom: &mut WeakDom, model: Ref) {
    let children = dom.get(model).map(|i| i.children().to_vec());
    let mut children = children.unwrap_or_default().into_iter();
    let script = children.find(|c| dom.get(*c).is_some_and(|i| i.name() == "Animate"));
    let folder = dom.new_instance("StringValue", "mood", script);
    let animation = dom.new_instance("Animation", "Animation1", Some(folder));
    let file = Content::Uri(motion_file("mood", 0, false));
    set(dom, animation, "AnimationId", Variant::Content(file));
}

fn set(dom: &mut WeakDom, of: Ref, property: &str, value: Variant) {
    let _ = dom.set_property(of, property, value);
}

fn v3([x, y, z]: V3) -> Vector3Data {
    Vector3Data { x, y, z }
}

fn frame(at: V3, rotation: [f32; 9]) -> Variant {
    Variant::CFrame(CFrameData {
        position: v3(at),
        rotation,
    })
}

fn less(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn part<'a>(kind: &'a Kind, name: &str) -> &'a Part {
    let found = kind.parts.iter().find(|p| p.name == name);
    found.expect("a part of the rig")
}

fn colour(part: &str) -> [u8; 3] {
    match part {
        "Head" => SKIN,
        name if name.contains("Arm") || name.contains("Hand") => SKIN,
        name if name.contains("Leg") || name.contains("Foot") => TROUSERS,
        _ => VEST,
    }
}

fn body(dom: &mut WeakDom, kind: &Kind, meshes: bool) -> Ref {
    let model = dom.new_instance("Model", "Player", None);
    let mut made = Vec::new();
    for part in kind.parts {
        let root = part.name == "HumanoidRootPart";
        let mesh = (meshes && !root).then(|| match (kind.r15, part.name) {
            (true, name) => format!("{name}.mesh"),
            (false, name) => format!("R6{}.mesh", name.replace(' ', "")),
        });
        let node = limb(dom, model, part, colour(part.name), mesh);
        let solid = !kind.r15 || root || part.name == "Head" || part.name.contains("Torso");
        set(dom, node, "CanCollide", Variant::Bool(solid));
        if root {
            set(dom, node, "Transparency", Variant::Float32(1.));
        }
        for (name, at, rotation) in attachments(kind, part) {
            let node = dom.new_instance("Attachment", name, Some(node));
            set(dom, node, "CFrame", frame(at, rotation));
        }
        made.push((part, node));
    }
    let node = |name: &str| made.iter().find(|(p, _)| p.name == name).unwrap().1;
    if kind.r15 {
        for joint in &rig::R15_JOINTS {
            let holder = node(joint.part1);
            let motor = motor(dom, holder, joint.name, node(joint.part0), holder);
            for (name, key) in [(joint.part0, "C0"), (joint.part1, "C1")] {
                let at = less(joint.at, part(kind, name).at);
                set(dom, motor, key, frame(at, STRAIGHT));
            }
        }
    } else {
        for joint in &rig::R6_JOINTS {
            let holder = node(joint.part0);
            let motor = motor(dom, holder, joint.name, holder, node(joint.part1));
            set(dom, motor, "C0", frame(joint.c0, joint.turn));
            set(dom, motor, "C1", frame(joint.c1, joint.turn));
        }
    }
    let head = node("Head");
    match meshes {
        // The mesh has a face of its own that moves.
        true => {
            dom.new_instance("FaceControls", "FaceControls", Some(head));
        }
        false => rbx_sim::character::add_face(dom, head),
    }
    let main = node(if kind.r15 { "HumanoidRootPart" } else { "Head" });
    set(dom, model, "PrimaryPart", Variant::Ref(main));
    humanoid(dom, model, kind);
    if meshes {
        hair(dom, model, kind, head);
    }
    model
}

fn limb(
    dom: &mut WeakDom,
    parent: Ref,
    part: &Part,
    [r, g, b]: [u8; 3],
    mesh: Option<String>,
) -> Ref {
    let class = if mesh.is_some() { "MeshPart" } else { "Part" };
    let node = dom.new_instance(class, part.name, Some(parent));
    set(dom, node, "size", Variant::Vector3(v3(part.size)));
    set(dom, node, "CFrame", frame(part.at, STRAIGHT));
    set(dom, node, "Color3uint8", Variant::Color3uint8 { r, g, b });
    set(dom, node, "Anchored", Variant::Bool(false));
    if let Some(mesh) = mesh {
        let file = |name: &str| Variant::Content(Content::Uri(files::uri(name)));
        set(dom, node, "MeshId", file(&mesh));
        // Drawn at the size it was made: the part is the hit box, the mesh
        // sits inside it.
        set(dom, node, "InitialSize", Variant::Vector3(v3(part.size)));
        set(dom, node, "CollisionFidelity", Variant::Enum(BOX));
        set(dom, node, "Material", Variant::Enum(SMOOTH_PLASTIC));
        let paint = dom.new_instance("SurfaceAppearance", "SurfaceAppearance", Some(node));
        set(dom, paint, "ColorMap", file(files::PICTURE));
        set(dom, paint, "AlphaMode", Variant::Enum(OVERLAY));
    }
    node
}

/// `CollisionFidelity.Box`, `Material.SmoothPlastic`, `AlphaMode.Overlay`.
const BOX: u32 = 2;
const SMOOTH_PLASTIC: u32 = 272;
const OVERLAY: u32 = 0;

fn motor(dom: &mut WeakDom, parent: Ref, name: &str, part0: Ref, part1: Ref) -> Ref {
    let motor = dom.new_instance("Motor6D", name, Some(parent));
    set(dom, motor, "Part0", Variant::Ref(part0));
    set(dom, motor, "Part1", Variant::Ref(part1));
    motor
}

/// The attachments of a part: where its joints meet, then where accessories
/// and tools go.
fn attachments(kind: &Kind, part: &Part) -> Vec<(&'static str, V3, [f32; 9])> {
    let mut all = Vec::new();
    if kind.r15 {
        let touching = |j: &&Joint| j.part0 == part.name || j.part1 == part.name;
        for joint in rig::R15_JOINTS.iter().filter(touching) {
            all.push((joint.attachment, less(joint.at, part.at), STRAIGHT));
        }
    }
    for (name, r15, r6, at) in rig::ATTACHMENTS {
        if part.name == if kind.r15 { r15 } else { r6 } {
            let turn = if name.contains("Grip") {
                GRIP
            } else {
                STRAIGHT
            };
            all.push((name, less(at, part.at), turn));
        }
    }
    all
}

fn humanoid(dom: &mut WeakDom, model: Ref, kind: &Kind) {
    let humanoid = dom.new_instance("Humanoid", "Humanoid", Some(model));
    set(dom, humanoid, "RigType", Variant::Enum(u32::from(kind.r15)));
    set(
        dom,
        humanoid,
        "HipHeight",
        Variant::Float32(kind.hip_height),
    );
    if kind.r15 {
        for name in [
            "BodyDepthScale",
            "BodyHeightScale",
            "BodyWidthScale",
            "HeadScale",
        ] {
            let scale = dom.new_instance("NumberValue", name, Some(humanoid));
            set(dom, scale, "Value", Variant::Float64(1.));
        }
    }
    let colors = dom.new_instance("BodyColors", "Body Colors", Some(model));
    for (key, color) in [
        ("HeadColor3", SKIN),
        ("LeftArmColor3", SKIN),
        ("RightArmColor3", SKIN),
        ("TorsoColor3", VEST),
        ("LeftLegColor3", TROUSERS),
        ("RightLegColor3", TROUSERS),
    ] {
        let [r, g, b] = color.map(|c| f32::from(c) / 255.);
        set(dom, colors, key, Variant::Color3(Color3Data { r, g, b }));
    }
}

/// The hair, an accessory like any other: a game may take it off.
fn hair(dom: &mut WeakDom, model: Ref, kind: &Kind, head: Ref) {
    let accessory = dom.new_instance("Accessory", "Hair", Some(model));
    set(dom, accessory, "AccessoryType", Variant::Enum(HAIR_TYPE));
    let shape = Part {
        name: "Handle",
        ..rig::HAIR
    };
    let mesh = Some("Hair.mesh".to_owned());
    let handle = limb(dom, accessory, &shape, HAIR, mesh);
    set(dom, handle, "CanCollide", Variant::Bool(false));
    set(dom, handle, "Massless", Variant::Bool(true));
    let (name, .., at) = rig::ATTACHMENTS[0];
    let here = less(at, shape.at);
    let point = dom.new_instance("Attachment", name, Some(handle));
    set(dom, point, "CFrame", frame(here, STRAIGHT));
    let weld = dom.new_instance("Weld", "AccessoryWeld", Some(handle));
    set(dom, weld, "Part0", Variant::Ref(handle));
    set(dom, weld, "Part1", Variant::Ref(head));
    set(dom, weld, "C0", frame(here, STRAIGHT));
    let there = less(at, part(kind, "Head").at);
    set(dom, weld, "C1", frame(there, STRAIGHT));
}

/// `AccessoryType.Hair`.
const HAIR_TYPE: u32 = 2;

#[cfg(test)]
mod tests;
