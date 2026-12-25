//! Which faces a step is about. Every field given narrows the pick, and
//! none given is every face: rules rather than numbers survive a change to
//! an earlier step, numbers are what a click in the tab gives.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::mesh::Mesh;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Select {
    /// The shape named so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// Any of the shapes named so.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
    /// Faces that look this way.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facing: Option<[f64; 3]>,
    /// How far off `facing` still counts, in degrees (30 if not given).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<f64>,
    /// Only faces whose middle is inside this box.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<[f64; 3]>,
    /// What the step before made or moved.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub last: bool,
    /// Faces by number, as the tab picks them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<usize>,
}

impl Select {
    pub fn ids(ids: Vec<usize>) -> Select {
        Select {
            ids,
            ..Select::default()
        }
    }

    pub fn is_all(&self) -> bool {
        *self == Select::default()
    }

    /// The shapes of these names, whole.
    pub fn shapes(mut names: Vec<String>) -> Select {
        match names.len() {
            1 => Select {
                part: names.pop(),
                ..Select::default()
            },
            _ => Select {
                parts: names,
                ..Select::default()
            },
        }
    }

    /// The faces picked, and an error when that's none: a step that quietly
    /// does nothing is the hardest mistake to find.
    pub(crate) fn pick(&self, mesh: &Mesh) -> Result<Vec<usize>, String> {
        // Said even when the others are there: a bone short of one shape
        // looks right until it moves.
        for name in self.part.iter().chain(&self.parts) {
            if !mesh.parts.contains(name) {
                return Err(format!(
                    "no shape is named \"{name}\" (there is: {})",
                    mesh.parts.join(", ")
                ));
            }
        }
        let found: Vec<usize> = (0..mesh.faces.len())
            .filter(|&f| self.holds(mesh, f))
            .collect();
        if !found.is_empty() {
            return Ok(found);
        }
        Err(format!(
            "`faces` picks none of the {} faces",
            mesh.faces.len()
        ))
    }

    fn holds(&self, mesh: &Mesh, at: usize) -> bool {
        let face = &mesh.faces[at];
        if self.last && !face.last {
            return false;
        }
        if !self.ids.is_empty() && !self.ids.contains(&at) {
            return false;
        }
        if self.part.is_some() || !self.parts.is_empty() {
            let own = mesh.parts.get(face.part as usize);
            if !self.part.iter().chain(&self.parts).any(|n| Some(n) == own) {
                return false;
            }
        }
        if let Some(way) = self.facing {
            let limit = self.within.unwrap_or(30.0).to_radians().cos();
            let way = DVec3::from(way).normalize_or_zero();
            if mesh.normal(at).dot(way) < limit - 1e-9 {
                return false;
            }
        }
        if self.min.is_some() || self.max.is_some() {
            let middle = mesh.center(at);
            let low = self.min.map_or(DVec3::MIN, DVec3::from);
            let high = self.max.map_or(DVec3::MAX, DVec3::from);
            if middle.cmplt(low - 1e-6).any() || middle.cmpgt(high + 1e-6).any() {
                return false;
            }
        }
        true
    }
}
