//! Picking faces by a click and pushing them by a drag, both told by the
//! 3D view as rays (see `workspace_view::modeling`).

use std::time::{Duration, Instant};

use glam::{DMat4, DVec3};
use gpui_kit::Context;
use rbx_modeler::{Recipe, Select, Step};
use rbx_viewer::pick::Ray;

use super::{Shell, ToastKind};
use crate::modeling::{self as keep, Model};
use crate::shell::chrome::Document;
use crate::workspace_view::{ModelInput, ModelPhase};

/// Less than this many studs is a hand that shook during a click.
const DEAD_ZONE: f64 = 0.03;

/// Faces held by the mouse. Nothing in the place changes until they move.
pub(super) struct Push {
    /// Where the model stands: its origin never moves while they do.
    frame: DMat4,
    recipe: Recipe,
    ids: Vec<usize>,
    /// The line they slide along, in the recipe's numbers.
    from: DVec3,
    along: DVec3,
    by: f64,
    moved: bool,
    /// The last rebuild and how long it took: a heavy model is rebuilt less
    /// often rather than falling ever further behind the mouse.
    built: Instant,
    took: Duration,
}

/// How far along the line from `from` the point nearest to `ray` is.
fn slide(from: DVec3, along: DVec3, ray_from: DVec3, way: DVec3) -> Option<f64> {
    let way = way.normalize_or_zero();
    let off = from - ray_from;
    let lean = along.dot(way);
    let apart = 1.0 - lean * lean;
    // Looking straight down the line, no move of the mouse is along it.
    (apart > 1e-4).then(|| (lean * way.dot(off) - along.dot(off)) / apart)
}

impl Shell {
    /// The hover while the tab has the view.
    pub(in crate::shell) fn model_hover(&mut self, ray: Option<Ray>, cx: &mut Context<Self>) {
        let hover = ray
            .and_then(|ray| self.model_face(ray))
            .map(|(face, _)| face);
        if self.modeling.hover != hover {
            self.modeling.hover = hover;
            cx.notify();
        }
    }

    fn model_face(&self, ray: Ray) -> Option<(usize, DVec3)> {
        let model = &self.modeling.model;
        super::stage::face_at(&model.mesh, &model.corners, self.model_frame()?, ray)
    }

    pub(in crate::shell) fn model_input(&mut self, input: ModelInput, cx: &mut Context<Self>) {
        if self.document != Document::Modeling {
            return;
        }
        match (input.phase, input.ray) {
            (ModelPhase::Press, Some(ray)) => self.model_press(ray, input.shift, cx),
            (ModelPhase::Drag, Some(ray)) => self.model_drag(ray, input.shift, cx),
            (ModelPhase::Release, _) => self.end_push(cx),
            _ => {}
        }
    }

    fn model_press(&mut self, ray: Ray, shift: bool, cx: &mut Context<Self>) {
        self.end_push(cx);
        cx.notify();
        let Some((face, at)) = self.model_face(ray) else {
            if !shift {
                self.modeling.faces.clear();
            }
            return;
        };
        let faces = &mut self.modeling.faces;
        if shift {
            if !faces.remove(&face) {
                faces.insert(face);
            }
            return;
        }
        if !faces.contains(&face) {
            faces.clear();
            faces.insert(face);
        }
        let Some(frame) = self.model_frame() else {
            return;
        };
        let model = &self.modeling.model;
        self.modeling.drag = Some(Push {
            frame,
            recipe: model.recipe.clone(),
            ids: self.modeling.faces.iter().copied().collect(),
            from: at,
            along: model.mesh.normal(face),
            by: 0.0,
            moved: false,
            built: Instant::now(),
            took: Duration::ZERO,
        });
    }

    fn model_drag(&mut self, ray: Ray, shift: bool, cx: &mut Context<Self>) {
        let grid = f64::from(self.transform.translate.grid(shift));
        let running = self.live_shown() || self.local_run_shown();
        let Some(push) = &mut self.modeling.drag else {
            return;
        };
        let back = push.frame.inverse();
        let ray_from = back.transform_point3(ray.origin.as_dvec3());
        let way = back.transform_vector3(ray.direction.as_dvec3());
        let Some(mut by) = slide(push.from, push.along, ray_from, way) else {
            return;
        };
        if grid > 0.0 {
            by = (by / grid).round() * grid;
        }
        let by = (by * 1000.0).round() / 1000.0;
        let still = !push.moved && by.abs() < DEAD_ZONE;
        if still || by == push.by || push.moved && push.built.elapsed() < push.took {
            return;
        }
        if running {
            self.modeling.drag = None;
            self.modeling
                .say(ToastKind::Warning, t!("modeling-running"));
            cx.notify();
            return;
        }
        push.by = by;
        // Its baked shadows wait until it is let go.
        self.push_to(Model::draft, cx);
    }

    /// Rebuilds the model with the held faces where the mouse has them.
    fn push_to(&mut self, make: fn(Recipe) -> Result<Model, String>, cx: &mut Context<Self>) {
        let (Some(mut push), Some(r)) = (self.modeling.drag.take(), self.modeling.target) else {
            return;
        };
        let started = Instant::now();
        let mut recipe = push.recipe.clone();
        // Let go where they were grabbed: no step at all.
        if push.by != 0.0 {
            recipe.steps.push(Step::Push {
                faces: Select::ids(push.ids.clone()),
                by: push.by,
                scale: 1.0,
            });
        }
        let at = recipe.steps.len().checked_sub(1);
        // A wall pushed through another makes nothing; the last good shape
        // stays under the mouse.
        if let Ok(model) = make(recipe) {
            if !push.moved {
                self.push_history();
                push.moved = true;
            }
            let before = self.modeling.model.corners.middle;
            keep::write(&mut self.dom, &self.database, r, &model, before);
            let changes = self.dom.take_changes();
            self.reflect_changes(&changes, cx);
            self.record_history_change(changes);
            let text = keep::text_of(&self.dom, r).unwrap_or_default();
            let picked = std::mem::take(&mut self.modeling.faces);
            self.modeling.hold(Some(r), text, model);
            self.modeling.faces = picked;
            self.modeling.step = at;
        }
        push.built = Instant::now();
        push.took = started.elapsed();
        self.modeling.drag = Some(push);
        cx.notify();
    }

    /// Lets go.
    pub(super) fn end_push(&mut self, cx: &mut Context<Self>) {
        if self.modeling.drag.as_ref().is_some_and(|push| push.moved) {
            self.push_to(Model::make, cx);
            self.settle_shown(cx);
        }
        self.modeling.drag = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_follows_the_mouse_along_the_way_it_looks() {
        // From the front, the cursor two studs above where it was grabbed.
        let by = slide(
            DVec3::ZERO,
            DVec3::Y,
            DVec3::new(0.0, 2.0, -10.0),
            DVec3::Z * 3.0,
        );
        assert!((by.unwrap() - 2.0).abs() < 1e-9);
        // From an angle the same.
        let from = DVec3::new(0.0, 9.0, -7.0);
        let by = slide(
            DVec3::ZERO,
            DVec3::Y,
            from,
            DVec3::new(0.0, 2.0, 0.0) - from,
        );
        assert!((by.unwrap() - 2.0).abs() < 1e-9);
        assert!(slide(DVec3::ZERO, DVec3::Y, DVec3::Y * 9.0, -DVec3::Y).is_none());
    }
}
