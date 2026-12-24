//! What each button adds, sized to the model there is: a bevel on a sword
//! and one on a house are not the same width.

use glam::DVec3;
use rbx_modeler::{Axis, Look, Mesh, Select, Step};

use super::Modeling;

/// The buttons, in the order they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Box,
    Cylinder,
    Ball,
    Cone,
    Ring,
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
}

pub(super) const SHAPES: [Tool; 5] = [
    Tool::Box,
    Tool::Cylinder,
    Tool::Ball,
    Tool::Cone,
    Tool::Ring,
];
pub(super) const FACES: [Tool; 5] = [
    Tool::Push,
    Tool::Inset,
    Tool::Bevel,
    Tool::Slice,
    Tool::Paint,
];
pub(super) const WHOLE: [Tool; 5] = [
    Tool::Smooth,
    Tool::Mirror,
    Tool::Repeat,
    Tool::Carve,
    Tool::Join,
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
    fn picked_part(&self) -> Option<String> {
        let mesh = &self.model.mesh;
        let mut parts = self.faces.iter().filter_map(|&f| mesh.faces.get(f));
        let part = parts.next()?.part;
        let one = parts.all(|f| f.part == part);
        let name = mesh.parts.get(part as usize).filter(|_| one)?;
        (!name.is_empty()).then(|| name.clone())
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
            Tool::Push | Tool::Inset if self.faces.is_empty() => Err(t!("modeling-need-face")),
            Tool::Carve if self.picked_part().is_none() || self.model.mesh.parts.len() < 2 => {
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
        let at = match self.faces.iter().next().filter(|&&f| f < mesh.faces.len()) {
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
        let look = |word: &str| Look {
            name: free_name(mesh, word),
            at: self.spot(unit),
            turn: [0.0; 3],
            color: Some(self.color),
        };
        let faces = Select::ids(self.faces.iter().copied().collect());
        let part = self.picked_part();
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
            Tool::Paint => Step::Paint {
                faces,
                color: self.color,
            },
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
        }
    }
}
