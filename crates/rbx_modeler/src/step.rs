//! The steps, as they are written in JSON: `{"do": "push", "faces":
//! {"facing": [0, 1, 0]}, "by": 2}`. Lengths are studs, turns are degrees,
//! Y is up and -Z is front, as everywhere in Roblox.

use serde::{Deserialize, Serialize};

use crate::select::Select;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub(crate) fn index(self) -> usize {
        self as usize
    }

    pub fn unit(self) -> glam::DVec3 {
        [glam::DVec3::X, glam::DVec3::Y, glam::DVec3::Z][self.index()]
    }
}

/// What every shape takes: a name later steps can call it by, where its
/// middle is, how it's turned and its colour.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub at: [f64; 3],
    #[serde(skip_serializing_if = "is_zero")]
    pub turn: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// A second one on the other side of the model's middle, across this
    /// axis: an ear, a leg, a wing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mirror: Option<Axis>,
}

fn is_zero(v: &[f64; 3]) -> bool {
    *v == [0.0; 3]
}

fn sides() -> u32 {
    16
}

fn one() -> u32 {
    1
}

fn unit() -> f64 {
    1.0
}

fn sharp() -> f64 {
    30.0
}

fn seed() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Step {
    /// A block.
    Box {
        size: [f64; 3],
        #[serde(flatten)]
        look: Look,
    },
    /// A standing cylinder, a cone with `top` 0.
    Cylinder {
        radius: f64,
        height: f64,
        /// The radius at the top, `radius` when not given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        top: Option<f64>,
        #[serde(default = "sides")]
        sides: u32,
        #[serde(flatten)]
        look: Look,
    },
    /// A ball or an egg, of even four-sided faces.
    Ball {
        size: [f64; 3],
        /// Faces along one side of the box it's blown up from.
        #[serde(default = "ball_detail")]
        detail: u32,
        #[serde(flatten)]
        look: Look,
    },
    /// A profile of `[radius, height]` points from bottom to top, spun
    /// round Y: bottles, wheels, columns.
    Lathe {
        profile: Vec<[f64; 2]>,
        #[serde(default = "sides")]
        sides: u32,
        #[serde(flatten)]
        look: Look,
    },
    /// A flat outline of `[x, y]` points, `depth` thick along Z.
    Outline {
        points: Vec<[f64; 2]>,
        depth: f64,
        #[serde(flatten)]
        look: Look,
    },
    /// A round tube along a path: pipes, handles, branches.
    Tube {
        path: Vec<[f64; 3]>,
        /// One radius, or one per path point.
        radius: Radius,
        #[serde(default = "tube_sides")]
        sides: u32,
        #[serde(flatten)]
        look: Look,
    },
    /// The smallest solid round these corners: a rock, a skull, a gem.
    Hull {
        points: Vec<[f64; 3]>,
        #[serde(flatten)]
        look: Look,
    },
    /// A skin over cross-sections, each `[x, y, z, wide, tall]` and maybe a
    /// roll: bodies, necks, tails, legs, boats.
    Loft {
        sections: Vec<Vec<f64>>,
        #[serde(default = "tube_sides")]
        sides: u32,
        #[serde(flatten)]
        look: Look,
    },
    /// A blade from 0, 0, 0 up, its ridge to the front: claws, horns,
    /// feathers, leaves, scales.
    Spike {
        length: f64,
        width: f64,
        thick: f64,
        /// How wide its foot is, of `width`.
        #[serde(default = "half")]
        base: f64,
        /// How far up it is widest.
        #[serde(default = "third")]
        belly: f64,
        /// Degrees it curls backwards on the way up.
        #[serde(default, skip_serializing_if = "none")]
        bend: f64,
        #[serde(default = "one")]
        cuts: u32,
        /// The colour it fades to at its end.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tip: Option<[u8; 3]>,
        #[serde(flatten)]
        look: Look,
    },
    /// A thin sheet through corners in space, in order: wings, sails.
    Sheet {
        points: Vec<[f64; 3]>,
        thick: f64,
        #[serde(flatten)]
        look: Look,
    },
    /// Pulls faces out along the way they look, or in with a negative
    /// `by`, walls growing behind them.
    Push {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        by: f64,
        /// How large the pushed face ends up.
        #[serde(default = "unit")]
        scale: f64,
    },
    /// A smaller copy of the faces inside themselves, with a rim of `by`.
    Inset {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        by: f64,
        /// Every face on its own instead of touching ones together.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        each: bool,
    },
    Move {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        by: [f64; 3],
    },
    /// Turns faces about their own middle, or about `about`.
    Turn {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        by: [f64; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        about: Option<[f64; 3]>,
    },
    Scale {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        by: [f64; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        about: Option<[f64; 3]>,
    },
    /// Cuts the sharp edges off the faces picked, rounder with more
    /// `rounds`.
    Bevel {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        width: f64,
        #[serde(default = "one")]
        rounds: u32,
        /// Edges bent less than this many degrees are left alone.
        #[serde(default = "sharp")]
        sharper_than: f64,
    },
    /// A line of new edges where a plane crosses, to push or move from.
    Slice {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        axis: Axis,
        at: Vec<f64>,
    },
    /// Rounds the whole shape over by splitting every face.
    Smooth {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
        #[serde(default = "one")]
        times: u32,
    },
    /// Adds the other half, flipped over a plane across `axis`.
    Mirror {
        axis: Axis,
        #[serde(default)]
        at: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    /// `count` in all, each one `by` further and `turn` more about `about`.
    Repeat {
        count: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        by: [f64; 3],
        #[serde(default, skip_serializing_if = "is_zero")]
        turn: [f64; 3],
        #[serde(default, skip_serializing_if = "is_zero")]
        about: [f64; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    /// Takes the shape named `tool` away from everything else, or from the
    /// shape named `from`.
    Carve {
        tool: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
    },
    /// Joins everything into one skin, with nothing left inside.
    Join {},
    /// Bends upright things sideways by `degrees` over their height.
    Bend {
        degrees: f64,
        /// The axis it bends about, `x` or `z`.
        #[serde(default = "bend_axis")]
        axis: Axis,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    /// Turns the top against the bottom.
    Twist {
        degrees: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    /// Scales the top to `top` and everything between evenly.
    Taper {
        top: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    /// Bumps for rocks, bark and ground: up to `by` studs, `size` across.
    Rough {
        by: f64,
        #[serde(default = "unit")]
        size: f64,
        #[serde(default = "seed")]
        seed: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
    },
    Paint {
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        /// Their own colour when left out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<[u8; 3]>,
        /// The colour it turns to at the far end of `along`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<[u8; 3]>,
        #[serde(default = "up", skip_serializing_if = "is_up")]
        along: Axis,
        /// How much lighter or darker each face may be, 0 to 1.
        #[serde(default, skip_serializing_if = "none")]
        vary: f64,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        seed: u32,
    },
    /// Copies of the shape `with` laid over the faces in rows, like roof
    /// tiles, and the first one taken away. Made at 0, 0, 0 it lies with
    /// its up going `along` and its front looking out.
    Cover {
        with: String,
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        spacing: f64,
        /// How far apart the rows are, `spacing` when not given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rows: Option<f64>,
        #[serde(default = "down")]
        along: [f64; 3],
        #[serde(default, skip_serializing_if = "none")]
        lift: f64,
        #[serde(default, skip_serializing_if = "none")]
        vary: f64,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        seed: u32,
    },
    /// Says which faces move together, as one piece of a rig that turns
    /// about `at`. Taken from an earlier bone, they hang off it.
    Bone {
        name: String,
        /// The joint. Where the piece meets its parent when not given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<[f64; 3]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent: Option<String>,
        #[serde(default, skip_serializing_if = "Select::is_all")]
        faces: Select,
        /// Cuts through a shape where the pick ends. Otherwise a shape goes
        /// whole, to the bone that picks most of it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        cut: bool,
        /// The same on the other side, `Left` and `Right` swapped.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mirror: Option<Axis>,
    },
    /// Takes a whole shape out again.
    Remove { part: String },
}

fn half() -> f64 {
    0.5
}

fn third() -> f64 {
    0.35
}

fn none(v: &f64) -> bool {
    *v == 0.0
}

fn is_one(v: &u32) -> bool {
    *v == 1
}

fn up() -> Axis {
    Axis::Y
}

fn is_up(axis: &Axis) -> bool {
    *axis == Axis::Y
}

fn down() -> [f64; 3] {
    [0.0, -1.0, 0.0]
}

fn ball_detail() -> u32 {
    4
}

fn tube_sides() -> u32 {
    8
}

fn bend_axis() -> Axis {
    Axis::Z
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Radius {
    One(f64),
    Each(Vec<f64>),
}
