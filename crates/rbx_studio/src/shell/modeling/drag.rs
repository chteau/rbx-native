//! Picking and dragging in the 3D view, told by it as rays (see
//! `workspace_view::modeling`): a face pushed, a shape carried, a handle or
//! a point pulled. Every drag starts from the recipe as it was when it was
//! grabbed and is one undo step.

use std::time::{Duration, Instant};

use glam::{DMat4, DVec3};
use gpui_kit::Context;
use rbx_modeler::{Mesh, Recipe};
use rbx_viewer::pick::Ray;

use super::edit::On;
use super::held::{grain, What};
use super::{Pick, Shell, ToastKind};
use crate::modeling::{self as keep, Model};
use crate::shell::chrome::Document;
use crate::workspace_view::{ModelInput, ModelPhase};

/// Less than this many studs is a hand that shook during a click.
const DEAD_ZONE: f64 = 0.03;

/// Something held by the mouse. Nothing in the place changes until it moves.
pub(super) struct Held {
    /// Where the model stands: its origin never moves while its parts do.
    frame: DMat4,
    recipe: Recipe,
    /// What the recipe made, for a drag of its faces; else empty.
    base: Mesh,
    what: What,
    /// What it was last pulled to, so a mouse at rest builds nothing.
    by: DVec3,
    moved: bool,
    /// The last rebuild and how long it took: a heavy model is rebuilt less
    /// often rather than falling ever further behind the mouse.
    built: Instant,
    took: Duration,
}

impl Held {
    /// Ready for the next pull at once, however long the last one took.
    pub(super) fn rested(&mut self) {
        self.took = Duration::ZERO;
    }
}

impl Shell {
    /// The hover while the tab has the view.
    pub(in crate::shell) fn model_hover(&mut self, ray: Option<Ray>, cx: &mut Context<Self>) {
        // The handles keep their size on screen as the camera moves.
        if let Some(pose) = self.viewport.read(cx).pose() {
            self.modeling.eye = pose.position.as_dvec3();
        }
        self.model_over(ray, cx);
    }

    pub(super) fn model_over(&mut self, ray: Option<Ray>, cx: &mut Context<Self>) {
        let own = ray.and_then(|ray| self.own_ray(ray));
        let over = own.and_then(|(from, way)| self.model_handles()?.grab(from, way));
        let dot = own.filter(|_| over.is_none());
        let dot = dot.and_then(|(from, way)| self.point_at(from, way));
        let free = over.is_none() && dot.is_none();
        let hover = ray
            .filter(|_| free)
            .and_then(|ray| self.model_face(ray))
            .map(|(face, _)| face);
        let now = (hover, over, dot);
        let modeling = &mut self.modeling;
        if (modeling.hover, modeling.over, modeling.dot) != now {
            (modeling.hover, modeling.over, modeling.dot) = now;
            cx.notify();
        }
        self.stage_model(cx);
    }

    fn model_face(&self, ray: Ray) -> Option<(usize, DVec3)> {
        let model = &self.modeling.model;
        super::stage::face_at(&model.mesh, &model.corners, self.model_frame()?, ray)
    }

    /// The ray in the recipe's own numbers.
    fn own_ray(&self, ray: Ray) -> Option<(DVec3, DVec3)> {
        let back = self.model_frame()?.inverse();
        let from = back.transform_point3(ray.origin.as_dvec3());
        let way = back.transform_vector3(ray.direction.as_dvec3());
        Some((from, way.normalize_or_zero()))
    }

    /// The point of the picked step the ray is on, nearest first.
    fn point_at(&self, from: DVec3, way: DVec3) -> Option<usize> {
        let (_, points) = self.modeling.shown_points()?;
        let near = self.model_reach(from) * 0.12;
        points
            .iter()
            .enumerate()
            .map(|(i, p)| (i, DVec3::from(*p) - from))
            .filter(|(_, to)| (*to - way * to.dot(way)).length() < near)
            .min_by(|(_, a), (_, b)| a.length().total_cmp(&b.length()))
            .map(|(i, _)| i)
    }

    pub(in crate::shell) fn model_input(&mut self, input: ModelInput, cx: &mut Context<Self>) {
        if self.document != Document::Modeling {
            return;
        }
        match (input.phase, input.ray) {
            (ModelPhase::Press, Some(ray)) => self.model_press(ray, input.shift, cx),
            (ModelPhase::Drag, Some(ray)) => self.model_drag(ray, input.shift, cx),
            (ModelPhase::Release, _) => self.end_drag(cx),
            _ => {}
        }
    }

    fn model_press(&mut self, ray: Ray, shift: bool, cx: &mut Context<Self>) {
        self.end_drag(cx);
        cx.notify();
        let (Some(frame), Some((from, way))) = (self.model_frame(), self.own_ray(ray)) else {
            return;
        };
        let what = self
            .press_handle(from, way)
            .or_else(|| self.press_point(from, way))
            .or_else(|| self.press_face(ray, way, shift, cx));
        self.modeling.held = what.map(|what| Held {
            frame,
            base: match &what {
                What::Faces { .. }
                | What::Handle {
                    on: On::Faces(_), ..
                } => self.modeling.model.mesh.clone(),
                _ => Mesh::default(),
            },
            recipe: self.modeling.model.recipe.clone(),
            by: what.idle(),
            what,
            moved: false,
            built: Instant::now(),
            took: Duration::ZERO,
        });
    }

    fn press_handle(&self, from: DVec3, way: DVec3) -> Option<What> {
        let handles = self.model_handles()?;
        let on = handles.grab(from, way)?;
        Some(What::Handle {
            on: self.modeling.aim()?,
            handles,
            way: on,
            from: handles.read(on, from, way)?,
        })
    }

    fn press_point(&mut self, from: DVec3, way: DVec3) -> Option<What> {
        let index = self.point_at(from, way)?;
        let (step, points) = self.modeling.shown_points()?;
        self.modeling.point = Some(index);
        Some(What::Point {
            step,
            index,
            from: DVec3::from(*points.get(index)?),
            out: way,
        })
    }

    fn press_face(
        &mut self,
        ray: Ray,
        way: DVec3,
        shift: bool,
        cx: &mut Context<Self>,
    ) -> Option<What> {
        let Some((face, at)) = self.model_face(ray) else {
            if !shift {
                self.modeling.faces.clear();
                self.modeling.point = None;
                if self.modeling.pick != Pick::Faces {
                    self.modeling.step = None;
                }
            }
            return None;
        };
        let mesh = &self.modeling.model.mesh;
        if self.modeling.pick != Pick::Faces {
            let step = mesh.faces.get(face)?.step as usize;
            if shift {
                self.shift_shape(step, cx);
                return None;
            }
            self.modeling.pick_shape(step);
            // Over the ground, or seen from low down, over the view.
            let out = if way.y.abs() > 0.3 { DVec3::Y } else { way };
            return Some(What::Shape {
                step,
                from: at,
                out,
            });
        }
        let along = mesh.normal(face);
        let faces = &mut self.modeling.faces;
        if shift {
            if !faces.remove(&face) {
                faces.insert(face);
            }
            return None;
        }
        if !faces.contains(&face) {
            faces.clear();
            faces.insert(face);
        }
        Some(What::Faces {
            ids: faces.iter().copied().collect(),
            from: at,
            along,
        })
    }

    fn model_drag(&mut self, ray: Ray, shift: bool, cx: &mut Context<Self>) {
        let across = DVec3::from(self.modeling.model.corners.size).length();
        let grid = grain(f64::from(self.transform.translate.grid(shift)), across);
        let angle = f64::from(self.transform.rotate.grid(shift));
        let running = self.live_shown() || self.local_run_shown();
        let Some(held) = &mut self.modeling.held else {
            return;
        };
        let back = held.frame.inverse();
        let from = back.transform_point3(ray.origin.as_dvec3());
        let way = back
            .transform_vector3(ray.direction.as_dvec3())
            .normalize_or_zero();
        let Some(by) = held.what.pull(from, way, grid, angle) else {
            return;
        };
        let still = !held.moved && (by - held.what.idle()).length() < DEAD_ZONE;
        if still || by == held.by || held.moved && held.built.elapsed() < held.took {
            return;
        }
        if running {
            self.modeling.held = None;
            self.modeling
                .say(ToastKind::Warning, t!("modeling-running"));
            cx.notify();
            return;
        }
        held.by = by;
        // Its baked shadows wait until it is let go.
        self.pull_to(Model::draft, cx);
    }

    /// Rebuilds the model with what is held where the mouse has it.
    fn pull_to(&mut self, make: fn(Recipe) -> Result<Model, String>, cx: &mut Context<Self>) {
        let (Some(mut held), Some(r)) = (self.modeling.held.take(), self.modeling.target) else {
            return;
        };
        let started = Instant::now();
        // Let go where it was grabbed: no change at all.
        let made = match held.by == held.what.idle() {
            true => Some((held.recipe.clone(), self.modeling.step.unwrap_or(0))),
            false => {
                let both = self.modeling.symmetry;
                held.what.done(&held.recipe, held.by, &held.base, both)
            }
        };
        // A wall pushed through another makes nothing; the last good shape
        // stays under the mouse.
        let made = made.and_then(|(recipe, at)| Some((make(recipe).ok()?, at)));
        if let Some((model, at)) = made {
            if !held.moved {
                self.push_history();
                held.moved = true;
            }
            let before = self.modeling.model.corners.middle;
            let r = keep::write(&mut self.dom, &self.database, r, &model, before);
            let changes = self.dom.take_changes();
            self.reflect_changes(&changes, cx);
            self.record_history_change(changes);
            let text = keep::text_of(&self.dom, r).unwrap_or_default();
            let picked = std::mem::take(&mut self.modeling.faces);
            self.modeling.hold(Some(r), text, model);
            self.modeling.faces = picked;
            self.modeling.step = Some(at);
        }
        held.built = Instant::now();
        held.took = started.elapsed();
        self.modeling.held = Some(held);
        cx.notify();
    }

    /// Lets go.
    pub(super) fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.modeling.held.as_ref().is_some_and(|held| held.moved) {
            self.pull_to(Model::make, cx);
            self.settle_shown(cx);
        }
        self.modeling.held = None;
    }
}
