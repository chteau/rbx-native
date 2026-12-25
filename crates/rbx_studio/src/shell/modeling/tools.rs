//! What each button adds, sized to the model there is: a bevel on a sword
//! and one on a house are not the same width.

use glam::DVec3;
use rbx_modeler::{Axis, Look, Mesh, Radius, Select, Step};

use super::edit::with_twins;
use super::{Modeling, Pick};

/// The buttons, in the order they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Box,
    Cylinder,
    Ball,
    Cone,
    Ring,
    Pipe,
    Vase,
    Rock,
    Body,
    Spike,
    Wing,
    Push,
    Inset,
    Bevel,
    Slice,
    Paint,
    Smooth,
    Mirror,
    Repeat,
    Carve,
    Join,
    Cover,
    Bend,
    Twist,
    Taper,
    Rough,
    Bone,
}

pub(super) const SHAPES: [Tool; 11] = [
    Tool::Box,
    Tool::Cylinder,
    Tool::Ball,
    Tool::Cone,
    Tool::Ring,
    Tool::Pipe,
    Tool::Vase,
    Tool::Rock,
    Tool::Body,
    Tool::Spike,
    Tool::Wing,
];
pub(super) const FACES: [Tool; 5] = [
    Tool::Push,
    Tool::Inset,
    Tool::Bevel,
    Tool::Slice,
    Tool::Paint,
];
pub(super) const WHOLE: [Tool; 10] = [
    Tool::Smooth,
    Tool::Mirror,
    Tool::Repeat,
    Tool::Carve,
    Tool::Join,
    Tool::Cover,
    Tool::Bend,
    Tool::Twist,
    Tool::Taper,
    Tool::Rough,
];

pub(super) const RIG: [Tool; 1] = [Tool::Bone];

const ROCK: [[f64; 3]; 10] = [
    [-0.45, -0.4, -0.3],
    [0.4, -0.4, -0.4],
    [0.5, -0.4, 0.3],
    [-0.3, -0.4, 0.45],
    [-0.5, 0.05, 0.1],
    [0.1, 0.1, -0.5],
    [0.5, 0.0, 0.0],
    [0.05, 0.05, 0.5],
    [-0.15, 0.5, -0.1],
    [0.25, 0.4, 0.15],
];
/// A plain animal's body, nose to rump.
const BODY: [[f64; 5]; 5] = [
    [0.0, 0.1, -1.0, 0.3, 0.3],
    [0.0, 0.1, -0.6, 0.6, 0.65],
    [0.0, 0.0, 0.0, 0.7, 0.7],
    [0.0, 0.0, 0.6, 0.55, 0.6],
    [0.0, 0.05, 1.0, 0.2, 0.25],
];
const WING: [[f64; 3]; 6] = [
    [0.0, 0.0, 0.0],
    [0.5, 0.15, 0.0],
    [0.7, -0.05, 0.0],
    [1.5, 0.5, 0.0],
    [0.9, 1.1, 0.0],
    [0.0, 0.6, 0.0],
];

/// To a hundredth of a stud, so a field reads as something a person typed.
fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// A name no shape has yet, so a later step can say which it means.
pub(super) fn free_name(mesh: &Mesh, word: &str) -> String {
    std::iter::once(word.to_owned())
        .chain((2..).map(|n| format!("{word} {n}")))
        .find(|name| !mesh.parts.contains(name))
        .unwrap_or_default()
}

impl Modeling {
    /// The shape the picked faces are of, if they are all of one.
    pub(super) fn picked_part(&self) -> Option<String> {
        let mesh = &self.model.mesh;
        let mut parts = self.faces.iter().filter_map(|&f| mesh.faces.get(f));
        let part = parts.next()?.part;
        let one = parts.all(|f| f.part == part);
        let name = mesh.parts.get(part as usize).filter(|_| one)?;
        (!name.is_empty()).then(|| name.clone())
    }

    /// The names of every shape a picked face is of.
    pub(super) fn picked_parts(&self) -> Vec<String> {
        let mesh = &self.model.mesh;
        let faces = self.faces.iter().filter_map(|&f| mesh.faces.get(f));
        let of: std::collections::BTreeSet<u32> = faces.map(|f| f.part).collect();
        let names = of.iter().filter_map(|&p| mesh.parts.get(p as usize));
        names.cloned().collect()
    }

    /// Whether `tool` has what it needs picked, else why not.
    pub(super) fn ready(&self, tool: Tool) -> Result<(), &'static str> {
        if SHAPES.contains(&tool) {
            return Ok(());
        }
        if self.model.mesh.faces.is_empty() {
            return Err(t!("modeling-need-shape"));
        }
        match tool {
            Tool::Push | Tool::Inset if self.faces.is_empty() || self.pick != Pick::Faces => {
                Err(t!("modeling-need-face"))
            }
            // The first one takes everything, the others from it.
            Tool::Bone if self.faces.is_empty() && !self.model.mesh.bones.is_empty() => {
                Err(t!("modeling-need-bone"))
            }
            Tool::Carve | Tool::Cover
                if self.picked_part().is_none() || self.model.mesh.parts.len() < 2 =>
            {
                Err(t!("modeling-need-tool"))
            }
            _ => Ok(()),
        }
    }

    /// Where a new shape goes: on the picked face, else beside the model.
    fn spot(&self, size: f64) -> [f64; 3] {
        let mesh = &self.model.mesh;
        let Some((low, high)) = mesh.bounds() else {
            return [0.0, round(size / 2.0), 0.0];
        };
        let faces = match self.pick {
            Pick::Faces => &self.faces,
            _ => &Default::default(),
        };
        let at = match faces.iter().next().filter(|&&f| f < mesh.faces.len()) {
            Some(&face) => mesh.center(face) + mesh.normal(face) * size / 2.0,
            None => DVec3::new(
                high.x + size * 0.75,
                low.y + size / 2.0,
                (low.z + high.z) / 2.0,
            ),
        };
        at.to_array().map(round)
    }

    /// The step `tool` adds to the model as it stands.
    pub(super) fn step_for(&self, tool: Tool) -> Step {
        let mesh = &self.model.mesh;
        let size = mesh.bounds().map_or(DVec3::ZERO, |(low, high)| high - low);
        let middle = mesh
            .bounds()
            .map_or(DVec3::ZERO, |(low, high)| (low + high) / 2.0);
        // A first shape is about as large as a part; the next ones fit it.
        let unit = match size.max_element() {
            most if most > 0.0 => (most / 2.0).max(0.05),
            _ => 2.0,
        };
        let some = round((unit * 0.1).max(0.01));
        let u = round(unit);
        let at = self.spot(unit);
        let look = |word: &str| Look {
            name: free_name(mesh, word),
            at,
            turn: [0.0; 3],
            color: Some(self.color),
            // One on the middle line is its own other side.
            mirror: (self.symmetry && at[0].abs() > unit * 0.3).then_some(Axis::X),
        };
        // Drawn from its foot or its corners, so it stands on its spot.
        let foot = |word: &str| {
            let mut look = look(word);
            look.at[1] = round(look.at[1] - unit / 2.0);
            look
        };
        let picked: Vec<usize> = self.faces.iter().copied().collect();
        let part = self.picked_part();
        // A whole shape by its name: that holds when a step before changes
        // how many faces there are.
        let faces = match part.clone().filter(|_| self.pick != Pick::Faces) {
            Some(part) => Select {
                part: Some(part),
                ..Select::default()
            },
            None => Select::ids(with_twins(mesh, &picked, self.symmetry)),
        };
        match tool {
            Tool::Box => Step::Box {
                size: [u; 3],
                look: look("box"),
            },
            Tool::Cylinder => Step::Cylinder {
                radius: round(unit / 2.0),
                height: u,
                top: None,
                sides: 16,
                look: look("cylinder"),
            },
            Tool::Cone => Step::Cylinder {
                radius: round(unit / 2.0),
                height: u,
                top: Some(0.0),
                sides: 16,
                look: look("cone"),
            },
            Tool::Ball => Step::Ball {
                size: [u; 3],
                detail: 4,
                look: look("ball"),
            },
            // A ring is a profile spun: a square one, to push into a rim,
            // a wheel or a bowl.
            Tool::Ring => {
                let (r, w, h) = (round(unit / 2.0), round(unit / 6.0), round(unit / 8.0));
                Step::Lathe {
                    profile: vec![[r - w, -h], [r, -h], [r, h], [r - w, h], [r - w, -h]],
                    sides: 24,
                    look: look("ring"),
                }
            }
            Tool::Push => Step::Push {
                faces,
                by: round(unit * 0.5),
                scale: 1.0,
            },
            Tool::Inset => Step::Inset {
                faces,
                by: some,
                each: false,
            },
            Tool::Bevel => Step::Bevel {
                faces,
                width: some,
                rounds: 2,
                sharper_than: 30.0,
            },
            Tool::Slice => Step::Slice {
                faces,
                axis: Axis::Y,
                at: vec![round(middle.y)],
            },
            Tool::Paint => Step::paint(faces, self.color),
            Tool::Smooth => Step::Smooth { part, times: 1 },
            Tool::Mirror => Step::Mirror {
                axis: Axis::X,
                at: 0.0,
                part,
            },
            Tool::Repeat => Step::Repeat {
                count: 3,
                by: [round(size.x * 1.2), 0.0, 0.0],
                turn: [0.0; 3],
                about: [0.0; 3],
                part,
            },
            Tool::Carve => Step::Carve {
                tool: part.unwrap_or_default(),
                from: None,
            },
            Tool::Join => Step::Join {},
            Tool::Pipe => Step::Tube {
                path: vec![[0.0; 3], [0.0, u, 0.0], [u, round(unit * 1.5), 0.0]],
                radius: Radius::One(round(unit * 0.15)),
                sides: 10,
                look: foot("pipe"),
            },
            Tool::Vase => Step::Lathe {
                profile: [[0.3, 0.0], [0.5, 0.35], [0.4, 0.7], [0.2, 0.85], [0.3, 1.0]]
                    .map(|p| p.map(|v| round(v * unit)))
                    .to_vec(),
                sides: 16,
                look: foot("vase"),
            },
            // A lump with corners to pull about.
            Tool::Rock => Step::Hull {
                points: ROCK.map(|p| p.map(|v| round(v * unit))).to_vec(),
                look: look("rock"),
            },
            Tool::Body => Step::Loft {
                sections: BODY.map(|s| s.map(|v| round(v * unit)).to_vec()).to_vec(),
                sides: 8,
                look: look("body"),
            },
            Tool::Spike => Step::Spike {
                length: u,
                width: round(unit * 0.4),
                thick: round(unit * 0.25),
                base: 0.8,
                belly: 0.35,
                bend: 25.0,
                cuts: 3,
                tip: None,
                look: foot("spike"),
            },
            Tool::Wing => Step::Sheet {
                points: WING.map(|p| p.map(|v| round(v * unit))).to_vec(),
                thick: round((unit * 0.05).max(0.02)),
                look: foot("wing"),
            },
            Tool::Cover => Step::Cover {
                // On everything else: `Select` has no "not", so on the
                // shape the copies are for, the first that isn't this one.
                faces: Select {
                    part: mesh
                        .parts
                        .iter()
                        .find(|p| Some(*p) != part.as_ref())
                        .cloned(),
                    ..Select::default()
                },
                with: part.unwrap_or_default(),
                spacing: round((unit * 0.25).max(0.05)),
                rows: None,
                along: [0.0, -1.0, 0.0],
                lift: 10.0,
                vary: 0.15,
                seed: 1,
            },
            Tool::Bend => Step::Bend {
                degrees: 30.0,
                axis: Axis::Z,
                part,
            },
            Tool::Twist => Step::Twist {
                degrees: 45.0,
                part,
            },
            Tool::Taper => Step::Taper { top: 0.6, part },
            Tool::Bone => self.bone_step(),
            Tool::Rough => Step::Rough {
                by: some,
                size: round(unit * 0.5),
                seed: 1,
                part,
            },
        }
    }
}
