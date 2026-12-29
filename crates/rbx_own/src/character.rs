//! Our character: plain blocks with a round head and a smile, on the
//! standard R15 or R6 rig. Part names, sizes, joints and attachments are the
//! standard ones, so scripts, tools, clothes, accessories and other people's
//! animations work on it and a game can dress it as it likes.

use rbx_dom::{CFrameData, Color3Data, Content, Ref, Variant, Vector3Data, WeakDom};
use rbx_sim::character::animate;

mod avatars;
pub(crate) mod rig;
mod shape;

pub use avatars::Blocks;
pub(crate) use shape::file;
pub(crate) use shape::head as head_mesh;

use rig::{Joint, Part, V3};

const SKIN: [u8; 3] = [240, 200, 158];
const TORSO: [u8; 3] = [104, 116, 232];
const LEGS: [u8; 3] = [52, 56, 84];

const STRAIGHT: [f32; 9] = [1., 0., 0., 0., 1., 0., 0., 0., 1.];
/// A quarter turn forward: which way a hand's grip points.
const GRIP: [f32; 9] = [1., 0., 0., 0., 0., 1., 0., -1., 0.];

/// The bodies our character comes in, as Roblox has them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Body {
    /// Fifteen parts, their joints to be seen.
    #[default]
    R15,
    /// R15 that looks like R6: the same parts, joints and motions, in the
    /// plain body of six blocks.
    Classic,
    R6,
}

impl Body {
    pub const ALL: [Body; 3] = [Body::R15, Body::Classic, Body::R6];

    /// What a place, a command and the export window call it.
    pub fn name(self) -> &'static str {
        match self {
            Body::R15 => "R15",
            Body::Classic => "R15Classic",
            Body::R6 => "R6",
        }
    }

    /// Case-blind, for people write `r15classic` in a terminal.
    pub fn parse(name: &str) -> Option<Body> {
        let mut all = Body::ALL.into_iter();
        all.find(|body| body.name().eq_ignore_ascii_case(name))
    }
}

/// What makes a rig R6 or R15 besides its parts.
#[derive(Clone, Copy)]
struct Kind {
    r15: bool,
    /// Whether its limbs show where they bend.
    jointed: bool,
    parts: &'static [Part],
    hip_height: f32,
}

const R15: Kind = Kind {
    r15: true,
    jointed: true,
    parts: &rig::R15,
    hip_height: 2.,
};
const CLASSIC: Kind = Kind {
    jointed: false,
    ..R15
};
const R6: Kind = Kind {
    r15: false,
    jointed: false,
    parts: &rig::R6,
    hip_height: 0.,
};

/// A character, its feet on the origin and facing -Z, alone in a tree: what
/// a player spawns as, `Animate` and `Health` included.
pub fn character(of: Body) -> WeakDom {
    let kind = match of {
        Body::R15 => R15,
        Body::Classic => CLASSIC,
        Body::R6 => R6,
    };
    let r15 = kind.r15;
    let mut dom = WeakDom::new();
    let model = body(&mut dom, &kind);
    animate::add_playing(&mut dom, model, r15, |state, variant, _| {
        motion_file(state, variant, r15)
    });
    rbx_sim::character::finish(&mut dom, model, r15);
    dom
}

fn motion_file(state: &str, variant: usize, r15: bool) -> String {
    format!("rbxasset://{}", crate::motion::path(state, variant, r15))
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
        name if name.contains("Leg") || name.contains("Foot") => LEGS,
        _ => TORSO,
    }
}

fn body(dom: &mut WeakDom, kind: &Kind) -> Ref {
    let model = dom.new_instance("Model", "Player", None);
    let mut made = Vec::new();
    for part in kind.parts {
        let root = part.name == "HumanoidRootPart";
        // R15's limbs are meshes, which clothes are cut for.
        let mesh = kind.r15 && !root && part.name != "Head";
        let mesh = mesh.then(|| shape::uri(part.name, kind.jointed));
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
    rbx_sim::character::round_head(dom, head, if kind.r15 { 1.04 } else { 1.25 });
    rbx_sim::character::add_face(dom, head);
    let main = node(if kind.r15 { "HumanoidRootPart" } else { "Head" });
    set(dom, model, "PrimaryPart", Variant::Ref(main));
    humanoid(dom, model, kind);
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
        set(dom, node, "MeshId", Variant::Content(Content::Uri(mesh)));
        set(dom, node, "InitialSize", Variant::Vector3(v3(part.size)));
        set(dom, node, "CollisionFidelity", Variant::Enum(BOX));
    }
    node
}

/// `CollisionFidelity.Box`.
const BOX: u32 = 2;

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
        ("TorsoColor3", TORSO),
        ("LeftLegColor3", LEGS),
        ("RightLegColor3", LEGS),
    ] {
        let [r, g, b] = color.map(|c| f32::from(c) / 255.);
        set(dom, colors, key, Variant::Color3(Color3Data { r, g, b }));
    }
}

#[cfg(test)]
mod tests;
