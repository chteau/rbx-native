//! What the mouse can hold in the 3D view, how far a ray pulls it, and what
//! that makes of the recipe.

use glam::DVec3;
use rbx_modeler::{Mesh, Recipe};

use super::edit::{self, On};
use super::handles::{cross, slide, Grip, Handles, Way};

/// What the mouse holds.
pub(super) enum What {
    /// Faces, sliding along the way the grabbed one looks.
    Faces {
        ids: Vec<usize>,
        from: DVec3,
        along: DVec3,
    },
    /// A shape, sliding over the plane it was grabbed on.
    Shape {
        step: usize,
        from: DVec3,
        out: DVec3,
    },
    Handle {
        on: On,
        handles: Handles,
        way: Way,
        from: f64,
    },
    Point {
        step: usize,
        index: usize,
        from: DVec3,
        out: DVec3,
    },
}

/// The place's snap, brought down to a model it would be too coarse for.
pub(super) fn grain(grid: f64, across: f64) -> f64 {
    let mut grid = grid;
    while grid > 0.01 && grid > across / 24.0 {
        grid /= 2.0;
    }
    grid
}

fn snapped(v: f64, grid: f64) -> f64 {
    let v = if grid > 0.0 {
        (v / grid).round() * grid
    } else {
        v
    };
    (v * 1000.0).round() / 1000.0
}

impl What {
    /// How far the ray has pulled it, and whether that's far enough to
    /// count. The three numbers mean something only to [`What::done`].
    pub(super) fn pull(&self, from: DVec3, way: DVec3, grid: f64, angle: f64) -> Option<DVec3> {
        Some(match self {
            What::Faces {
                from: at, along, ..
            } => DVec3::X * snapped(slide(*at, *along, from, way)?, grid),
            What::Shape { from: at, out, .. } | What::Point { from: at, out, .. } => {
                (cross(*at, *out, from, way)? - *at).map(|v| snapped(v, grid))
            }
            What::Handle {
                handles,
                way: on,
                from: at,
                ..
            } => {
                let now = handles.read(*on, from, way)?;
                let by = match (handles.grip, on) {
                    (Grip::Move, _) => snapped(now - at, grid),
                    (Grip::Turn, _) => {
                        // The short way round, past the half turn too.
                        snapped((now - at + 540.0).rem_euclid(360.0) - 180.0, angle)
                    }
                    (_, Way::All) => snapped((now - at).exp2(), 0.02),
                    (_, _) => snapped((now / at).max(0.02), 0.02),
                };
                DVec3::X * by
            }
        })
    }

    pub(super) fn idle(&self) -> DVec3 {
        match self {
            What::Handle { handles, .. } if handles.grip == Grip::Size => DVec3::X,
            _ => DVec3::ZERO,
        }
    }

    /// The recipe with it pulled `by`, and the step that shows it.
    pub(super) fn done(
        &self,
        recipe: &Recipe,
        by: DVec3,
        mesh: &Mesh,
        both: bool,
    ) -> Option<(Recipe, usize)> {
        let mut recipe = recipe.clone();
        let steps = &mut recipe.steps;
        match self {
            What::Faces { ids, .. } => {
                steps.push(edit::pushed(mesh, ids, by.x, both));
                let last = steps.len() - 1;
                Some((recipe, last))
            }
            What::Shape { step, .. } => {
                steps[*step] = steps.get(*step)?.moved(by.to_array())?;
                Some((recipe, *step))
            }
            What::Point {
                step, index, from, ..
            } => {
                steps[*step] = steps
                    .get(*step)?
                    .with_point(*index, (*from + by).to_array())?;
                Some((recipe, *step))
            }
            What::Handle {
                on, handles, way, ..
            } => edit::handled(recipe, on, handles, *way, by.x, mesh, both),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_snap_is_never_coarser_than_the_model_can_take() {
        assert_eq!(grain(1.0, 40.0), 1.0);
        assert_eq!(grain(1.0, 3.0), 0.125);
        assert_eq!(grain(0.0, 3.0), 0.0);
        assert_eq!(snapped(0.37, 0.25), 0.25);
        assert_eq!(snapped(0.37121, 0.0), 0.371);
    }

    #[test]
    fn a_shape_is_carried_over_the_ground() {
        let recipe = Recipe::parse(r#"[{"do":"box","size":[1,1,1]}]"#).unwrap();
        let what = What::Shape {
            step: 0,
            from: DVec3::new(0.0, 0.5, 0.0),
            out: DVec3::Y,
        };
        let from = DVec3::new(2.1, 10.0, -1.0);
        let by = what.pull(from, -DVec3::Y, 0.5, 0.0).unwrap();
        assert_eq!(by, DVec3::new(2.0, 0.0, -1.0));
        let (recipe, at) = what.done(&recipe, by, &Default::default(), false).unwrap();
        assert_eq!(at, 0);
        assert_eq!(recipe.steps[0].look().unwrap().at, [2.0, 0.0, -1.0]);
    }
}
