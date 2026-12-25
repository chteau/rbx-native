//! What a pull on a handle does to the recipe: a shape's own step gets
//! other numbers, picked faces get a step of their own, and with symmetry
//! on, so do the faces across.

use glam::{DMat3, DVec3};
use rbx_modeler::{Axis, Mesh, Recipe, Select, Step};

use super::handles::{Grip, Handles, Way, AXES};
use super::{Modeling, Pick, Shell};

/// What the handles hold.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum On {
    /// The step that makes a shape.
    Shape(usize),
    Faces(Vec<usize>),
}

fn mirrored(v: DVec3) -> DVec3 {
    DVec3::new(-v.x, v.y, v.z)
}

/// `ids` and, with `both`, the faces across from them: a push goes the way
/// each face looks, so one step does both sides.
pub(super) fn pushed(mesh: &Mesh, ids: &[usize], by: f64, both: bool) -> Step {
    Step::Push {
        faces: Select::ids(with_twins(mesh, ids, both)),
        by,
        scale: 1.0,
    }
}

pub(super) fn with_twins(mesh: &Mesh, ids: &[usize], both: bool) -> Vec<usize> {
    let mut ids = ids.to_vec();
    if both {
        ids.extend(mesh.twins(&ids, Axis::X));
        ids.sort_unstable();
    }
    ids
}

pub(super) fn handled(
    mut recipe: Recipe,
    on: &On,
    handles: &Handles,
    way: Way,
    by: f64,
    mesh: &Mesh,
    both: bool,
) -> Option<(Recipe, usize)> {
    let pivot = handles.pivot.to_array();
    let along = |v: f64, rest: f64| match way {
        Way::Along(i) => {
            let mut all = [rest; 3];
            all[i] = v;
            all
        }
        Way::All => [v; 3],
    };
    match on {
        On::Shape(at) => {
            let step = recipe.steps.get(*at)?;
            let new = match (handles.grip, way) {
                (Grip::Move, _) => step.moved(along(by, 0.0)),
                (Grip::Turn, Way::Along(i)) => step.spun(AXES[i], by, pivot),
                (Grip::Turn, Way::All) => None,
                (Grip::Size, _) => step.stretched(along(by, 1.0), pivot),
            };
            recipe.steps[*at] = new?;
            Some((recipe, *at))
        }
        On::Faces(ids) => {
            let v = DVec3::from(along(by, f64::from(u8::from(handles.grip == Grip::Size))));
            let step = |ids: Vec<usize>, v: DVec3| {
                let (faces, by) = (Select::ids(ids), v.to_array());
                match handles.grip {
                    Grip::Move => Step::Move { faces, by },
                    Grip::Turn => Step::Turn {
                        faces,
                        by,
                        about: None,
                    },
                    Grip::Size => Step::Scale {
                        faces,
                        by,
                        about: None,
                    },
                }
            };
            recipe.steps.push(step(ids.clone(), v));
            let twins = if both {
                mesh.twins(ids, Axis::X)
            } else {
                Vec::new()
            };
            if !twins.is_empty() {
                let v = match handles.grip {
                    Grip::Move => mirrored(v),
                    // Across a mirror, turns about X stay and others flip.
                    Grip::Turn => -mirrored(v),
                    Grip::Size => v,
                };
                recipe.steps.push(step(twins, v));
            }
            let last = recipe.steps.len() - 1;
            Some((recipe, last))
        }
    }
}

impl Modeling {
    /// What the handles are for just now.
    pub(super) fn aim(&self) -> Option<On> {
        match self.pick {
            Pick::Faces if self.faces.is_empty() => None,
            Pick::Faces => Some(On::Faces(self.faces.iter().copied().collect())),
            Pick::Shapes => self.shape_step().map(On::Shape),
            Pick::Points => None,
        }
    }

    /// The picked step, if it makes a shape.
    pub(super) fn shape_step(&self) -> Option<usize> {
        self.step.filter(|&at| {
            self.model
                .recipe
                .steps
                .get(at)
                .is_some_and(|s| s.look().is_some())
        })
    }

    /// The points of the picked step, in the mode that shows them.
    pub(super) fn shown_points(&self) -> Option<(usize, Vec<[f64; 3]>)> {
        // A joint is one point, there to be dragged whatever is picked.
        let at = self
            .bone_step_shown()
            .or_else(|| self.shape_step().filter(|_| self.pick == Pick::Points))?;
        let points = self.model.recipe.steps[at].points();
        (!points.is_empty()).then_some((at, points))
    }

    pub(super) fn pick_shape(&mut self, step: usize) {
        if self.step != Some(step) {
            self.point = None;
        }
        self.step = Some(step);
        self.light_shape();
    }

    /// Picks the faces of the shape whose step is picked.
    pub(super) fn light_shape(&mut self) {
        if let Some(bone) = self.shown_bone() {
            let moves = |f: &usize| self.model.mesh.bone_of(*f) == Some(bone);
            self.faces = (0..self.model.mesh.faces.len()).filter(moves).collect();
            return;
        }
        let step = self.shape_step();
        let faces = self.model.mesh.faces.iter().enumerate();
        self.faces = faces
            .filter(|(_, f)| Some(f.step as usize) == step)
            .map(|(at, _)| at)
            .collect();
    }
}

impl Shell {
    /// How long an arrow is, in the recipe's numbers, to look the same from
    /// anywhere.
    pub(super) fn model_reach(&self, eye: DVec3) -> f64 {
        let corners = &self.modeling.model.corners;
        let across = DVec3::from(corners.size).length().max(0.1);
        let far = eye.distance(DVec3::from(corners.middle));
        (far * 0.17).clamp(across * 0.02, across * 4.0)
    }

    pub(super) fn model_handles(&self) -> Option<Handles> {
        let modeling = &self.modeling;
        let on = modeling.aim()?;
        let (pivot, axes) = match &on {
            On::Shape(at) => {
                let step = &modeling.model.recipe.steps[*at];
                let axes = match modeling.grip {
                    Grip::Size => rbx_modeler::turned(step.look()?.turn),
                    _ => DMat3::IDENTITY,
                };
                (DVec3::from(step.middle()?), axes)
            }
            On::Faces(ids) => {
                let mesh = &modeling.model.mesh;
                let points = ids
                    .iter()
                    .filter_map(|&f| mesh.faces.get(f))
                    .flat_map(|f| &f.ring)
                    .map(|&p| mesh.points[p as usize]);
                let (low, high) = points.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
                    (lo.min(p), hi.max(p))
                });
                ((low + high) / 2.0, DMat3::IDENTITY)
            }
        };
        let back = self.model_frame()?.inverse();
        let reach = self.model_reach(back.transform_point3(modeling.eye));
        Some(Handles {
            grip: modeling.grip,
            pivot,
            axes,
            reach,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handles(grip: Grip) -> Handles {
        Handles {
            grip,
            pivot: DVec3::ZERO,
            axes: DMat3::IDENTITY,
            reach: 1.0,
        }
    }

    #[test]
    fn a_shape_keeps_its_one_step() {
        let recipe = Recipe::parse(r#"[{"do":"box","size":[1,2,3]}]"#).unwrap();
        let pull = |grip, way, by| {
            let mesh = Mesh::default();
            let on = On::Shape(0);
            let (new, at) =
                handled(recipe.clone(), &on, &handles(grip), way, by, &mesh, true).unwrap();
            assert_eq!((new.steps.len(), at), (1, 0));
            new.steps[0].clone()
        };
        let look = pull(Grip::Move, Way::Along(1), 2.0).look().cloned();
        assert_eq!(look.unwrap().at, [0.0, 2.0, 0.0]);
        let look = pull(Grip::Turn, Way::Along(1), 30.0).look().cloned();
        assert_eq!(look.unwrap().turn, [0.0, 30.0, 0.0]);
        match pull(Grip::Size, Way::Along(0), 1.5) {
            Step::Box { size, .. } => assert_eq!(size, [1.5, 2.0, 3.0]),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn symmetry_moves_the_face_across_the_other_way() {
        let recipe = Recipe::parse(r#"[{"do":"box","size":[2,2,2]}]"#).unwrap();
        let mesh = rbx_modeler::build(&recipe).unwrap().mesh;
        let right = (0..mesh.faces.len()).find(|&f| mesh.normal(f).x > 0.9);
        let on = On::Faces(vec![right.unwrap()]);
        let way = Way::Along(0);
        let done = handled(recipe, &on, &handles(Grip::Move), way, 1.0, &mesh, true);
        let (recipe, _) = done.unwrap();
        assert_eq!(recipe.steps.len(), 3);
        let mesh = rbx_modeler::build(&recipe).unwrap().mesh;
        let (low, high) = mesh.bounds().unwrap();
        assert_eq!((low.x, high.x), (-2.0, 2.0));
        assert_eq!(with_twins(&mesh, &[right.unwrap()], true).len(), 2);
    }
}
