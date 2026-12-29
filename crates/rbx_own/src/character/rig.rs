//! Where the parts and joints of our characters are, at rest: feet on the
//! origin, facing -Z. The part sizes and places are a standard R15's (and
//! R6's), so a game's reach, height and hit boxes don't change; the joints
//! sit in the middle of our own limbs, inside those boxes. The generator in
//! `examples/make_character` builds the meshes around these same numbers.

pub type V3 = [f32; 3];

pub struct Part {
    pub name: &'static str,
    pub at: V3,
    pub size: V3,
}

pub struct Joint {
    pub name: &'static str,
    pub attachment: &'static str,
    pub part0: &'static str,
    pub part1: &'static str,
    pub at: V3,
}

const fn part(name: &'static str, at: V3, size: V3) -> Part {
    Part { name, at, size }
}

macro_rules! joint {
    ($name:literal, $part0:literal, $part1:literal, $at:expr) => {
        Joint {
            name: $name,
            attachment: concat!($name, "RigAttachment"),
            part0: $part0,
            part1: $part1,
            at: $at,
        }
    };
}

pub const SHOULDER: V3 = [0.92, 3.68, 0.];
pub const ELBOW: V3 = [1.16, 2.98, 0.03];
pub const WRIST: V3 = [1.27, 2.36, -0.02];
/// The middle of the palm, where a tool is held.
pub const GRIP: V3 = [1.3, 2.08, -0.05];
pub const HIP: V3 = [0.42, 2., 0.];
pub const KNEE: V3 = [0.45, 1.16, -0.02];
pub const ANKLE: V3 = [0.47, 0.34, 0.06];
pub const NECK: V3 = [0., 4., 0.03];
pub const WAIST: V3 = [0., 2.4, 0.];
pub const ROOT: V3 = [0., 2., 0.];

const fn left(at: V3) -> V3 {
    [-at[0], at[1], at[2]]
}

pub const R15: [Part; 16] = [
    part("HumanoidRootPart", [0., 3., 0.], [2., 2., 1.]),
    part("LowerTorso", [0., 2.2, 0.], [2., 0.4, 1.]),
    part("UpperTorso", [0., 3.2, 0.], [2., 1.6, 1.]),
    part("Head", [0., 4.6, 0.], [1.2, 1.2, 1.2]),
    part("LeftUpperArm", [-1.5, 3.369, 0.], [1., 1.169, 1.]),
    part("LeftLowerArm", [-1.5, 2.776, 0.], [1., 1.052, 1.]),
    part("LeftHand", [-1.5, 2.15, 0.], [1., 0.3, 1.]),
    part("RightUpperArm", [1.5, 3.369, 0.], [1., 1.169, 1.]),
    part("RightLowerArm", [1.5, 2.776, 0.], [1., 1.052, 1.]),
    part("RightHand", [1.5, 2.15, 0.], [1., 0.3, 1.]),
    part("LeftUpperLeg", [-0.5, 1.579, 0.], [1., 1.217, 1.]),
    part("LeftLowerLeg", [-0.5, 0.799, 0.], [1., 1.193, 1.]),
    part("LeftFoot", [-0.5, 0.15, 0.], [1., 0.3, 1.]),
    part("RightUpperLeg", [0.5, 1.579, 0.], [1., 1.217, 1.]),
    part("RightLowerLeg", [0.5, 0.799, 0.], [1., 1.193, 1.]),
    part("RightFoot", [0.5, 0.15, 0.], [1., 0.3, 1.]),
];

/// Root first, so every joint's `part0` is placed before it.
pub const R15_JOINTS: [Joint; 15] = [
    joint!("Root", "HumanoidRootPart", "LowerTorso", ROOT),
    joint!("Waist", "LowerTorso", "UpperTorso", WAIST),
    joint!("Neck", "UpperTorso", "Head", NECK),
    joint!("LeftShoulder", "UpperTorso", "LeftUpperArm", left(SHOULDER)),
    joint!("LeftElbow", "LeftUpperArm", "LeftLowerArm", left(ELBOW)),
    joint!("LeftWrist", "LeftLowerArm", "LeftHand", left(WRIST)),
    joint!("RightShoulder", "UpperTorso", "RightUpperArm", SHOULDER),
    joint!("RightElbow", "RightUpperArm", "RightLowerArm", ELBOW),
    joint!("RightWrist", "RightLowerArm", "RightHand", WRIST),
    joint!("LeftHip", "LowerTorso", "LeftUpperLeg", left(HIP)),
    joint!("LeftKnee", "LeftUpperLeg", "LeftLowerLeg", left(KNEE)),
    joint!("LeftAnkle", "LeftLowerLeg", "LeftFoot", left(ANKLE)),
    joint!("RightHip", "LowerTorso", "RightUpperLeg", HIP),
    joint!("RightKnee", "RightUpperLeg", "RightLowerLeg", KNEE),
    joint!("RightAnkle", "RightLowerLeg", "RightFoot", ANKLE),
];

pub const R6: [Part; 7] = [
    part("HumanoidRootPart", [0., 3., 0.], [2., 2., 1.]),
    part("Torso", [0., 3., 0.], [2., 2., 1.]),
    part("Head", [0., 4.5, 0.], [2., 1., 1.]),
    part("Left Arm", [-1.5, 3., 0.], [1., 2., 1.]),
    part("Right Arm", [1.5, 3., 0.], [1., 2., 1.]),
    part("Left Leg", [-0.5, 1., 0.], [1., 2., 1.]),
    part("Right Leg", [0.5, 1., 0.], [1., 2., 1.]),
];

pub struct R6Joint {
    pub name: &'static str,
    pub part0: &'static str,
    pub part1: &'static str,
    pub c0: V3,
    pub c1: V3,
    pub turn: [f32; 9],
}

const fn r6(
    name: &'static str,
    part0: &'static str,
    part1: &'static str,
    c0: V3,
    c1: V3,
    turn: [f32; 9],
) -> R6Joint {
    R6Joint {
        name,
        part0,
        part1,
        c0,
        c1,
        turn,
    }
}

const UPRIGHT: [f32; 9] = [-1., 0., 0., 0., 0., 1., 0., 1., 0.];
const RIGHT: [f32; 9] = [0., 0., 1., 0., 1., 0., -1., 0., 0.];
const LEFT: [f32; 9] = [0., 0., -1., 0., 1., 0., 1., 0., 0.];

/// An R6 rig's joints are turned, which its animations count on.
pub const R6_JOINTS: [R6Joint; 6] = [
    r6(
        "RootJoint",
        "HumanoidRootPart",
        "Torso",
        [0.; 3],
        [0.; 3],
        UPRIGHT,
    ),
    r6(
        "Neck",
        "Torso",
        "Head",
        [0., 1., 0.],
        [0., -0.5, 0.],
        UPRIGHT,
    ),
    r6(
        "Right Shoulder",
        "Torso",
        "Right Arm",
        [1., 0.5, 0.],
        [-0.5, 0.5, 0.],
        RIGHT,
    ),
    r6(
        "Left Shoulder",
        "Torso",
        "Left Arm",
        [-1., 0.5, 0.],
        [0.5, 0.5, 0.],
        LEFT,
    ),
    r6(
        "Right Hip",
        "Torso",
        "Right Leg",
        [1., -1., 0.],
        [0.5, 1., 0.],
        RIGHT,
    ),
    r6(
        "Left Hip",
        "Torso",
        "Left Leg",
        [-1., -1., 0.],
        [-0.5, 1., 0.],
        LEFT,
    ),
];

/// Where accessories and tools go: the attachment, the part it is on in R15
/// and in R6, and the place in the body.
pub const ATTACHMENTS: [(&str, &str, &str, V3); 19] = [
    ("HairAttachment", "Head", "Head", [0., 5.2, 0.]),
    ("HatAttachment", "Head", "Head", [0., 5.2, 0.]),
    ("FaceFrontAttachment", "Head", "Head", [0., 4.6, -0.6]),
    ("FaceCenterAttachment", "Head", "Head", [0., 4.6, 0.]),
    ("NeckAttachment", "UpperTorso", "Torso", [0., 4., 0.]),
    ("LeftCollarAttachment", "UpperTorso", "Torso", [-1., 4., 0.]),
    ("RightCollarAttachment", "UpperTorso", "Torso", [1., 4., 0.]),
    ("BodyFrontAttachment", "UpperTorso", "Torso", [0., 3., -0.5]),
    ("BodyBackAttachment", "UpperTorso", "Torso", [0., 3., 0.5]),
    ("WaistCenterAttachment", "LowerTorso", "Torso", [0., 2., 0.]),
    (
        "WaistFrontAttachment",
        "LowerTorso",
        "Torso",
        [0., 2., -0.5],
    ),
    ("WaistBackAttachment", "LowerTorso", "Torso", [0., 2., 0.5]),
    (
        "LeftShoulderAttachment",
        "LeftUpperArm",
        "Left Arm",
        [-1.5, 3.95, 0.],
    ),
    (
        "RightShoulderAttachment",
        "RightUpperArm",
        "Right Arm",
        [1.5, 3.95, 0.],
    ),
    ("LeftGripAttachment", "LeftHand", "Left Arm", left(GRIP)),
    ("RightGripAttachment", "RightHand", "Right Arm", GRIP),
    ("LeftFootAttachment", "LeftFoot", "Left Leg", [-0.5, 0., 0.]),
    (
        "RightFootAttachment",
        "RightFoot",
        "Right Leg",
        [0.5, 0., 0.],
    ),
    (
        "RootAttachment",
        "HumanoidRootPart",
        "HumanoidRootPart",
        [0., 3., 0.],
    ),
];

/// The hair, an accessory's handle.
pub const HAIR: Part = part("Hair", [0., 4.85, 0.05], [1.4, 1.1, 1.4]);
