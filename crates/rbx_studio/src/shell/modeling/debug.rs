//! The tab driven by a scripted run (see `shell::animation::debug`).

use glam::DVec3;
use gpui_kit::Context;
use rbx_modeler::Recipe;
use rbx_viewer::pick::Ray;

use super::handles::{Grip, Way};
use super::{Pick, Shell};
use crate::shell::chrome::Document;
use crate::workspace_view::{ModelInput, ModelPhase};

fn numbers(text: &str) -> Vec<f64> {
    text.split('/').filter_map(|n| n.parse().ok()).collect()
}

impl Shell {
    /// `modeling=<recipe file>`
    pub(in crate::shell) fn debug_modeling(&mut self, path: &str, cx: &mut Context<Self>) {
        self.set_document(Document::Modeling, cx);
        let read = std::fs::read_to_string(path).map_err(|err| err.to_string());
        match read.and_then(|text| Recipe::parse(&text)) {
            Ok(recipe) => {
                self.modeling.clear();
                self.remodel(recipe, None, cx);
            }
            Err(err) => eprintln!("modeling: {err}"),
        }
    }

    /// `modeling-do=<word>:<numbers>`: a mode or a handle by name,
    /// `step:<n>`, `pick:<face>/<face>`, `drag:<from>/<to>` between two
    /// points of the recipe, `pull:<axis>/<reaches>` a handle,
    /// `picture:<file>` in the corner and `trace:<file>` over the view.
    pub(in crate::shell) fn debug_modeling_do(&mut self, what: &str, cx: &mut Context<Self>) {
        let (word, rest) = what.split_once(':').unwrap_or((what, ""));
        let n = numbers(rest);
        match (word, n.as_slice()) {
            ("shapes", _) => self.modeling_pick(Pick::Shapes),
            ("faces", _) => self.modeling_pick(Pick::Faces),
            ("points", _) => self.modeling_pick(Pick::Points),
            ("move", _) => self.modeling.grip = Grip::Move,
            ("turn", _) => self.modeling.grip = Grip::Turn,
            ("size", _) => self.modeling.grip = Grip::Size,
            ("symmetry", _) => self.modeling.symmetry = true,
            ("animate", _) => self.animate_model(cx),
            ("bone", _) => self.modeling_tool(super::tools::Tool::Bone, cx),
            ("shift", [step]) => self.shift_shape(*step as usize, cx),
            ("parts", _) => {
                let r = first_named(&self.dom, rest);
                self.reselect(r.into_iter().collect(), cx);
                self.model_from_parts(cx);
            }
            ("around", _) => {
                self.modeling.around = true;
                self.modeling.staged = None;
            }
            ("picture", _) => self.show_trace(rest.into(), cx),
            ("trace", _) => {
                self.show_trace(rest.into(), cx);
                self.modeling.trace = self.modeling.trace.take().map(super::trace::Trace::over);
            }
            ("step", [step]) => {
                self.modeling.step = Some(*step as usize);
                self.modeling.light_shape();
            }
            ("pick", faces) => self.modeling.faces = faces.iter().map(|&f| f as usize).collect(),
            ("drag", &[a, b, c, d, e, f]) => {
                self.debug_drag(DVec3::new(a, b, c), DVec3::new(d, e, f), cx);
            }
            ("pull", &[axis, by]) => {
                let Some(handles) = self.model_handles() else {
                    return eprintln!("modeling-do: nothing to pull");
                };
                let i = (axis as usize).min(2);
                let at = |along: f64| handles.pivot + handles.axes.col(i) * handles.reach * along;
                let (from, to) = match handles.grip {
                    Grip::Turn => {
                        let ring = |turn: f64| {
                            let (sin, cos) = turn.to_radians().sin_cos();
                            let axes = handles.axes;
                            let out = axes.col((i + 1) % 3) * cos + axes.col((i + 2) % 3) * sin;
                            handles.pivot + out * handles.reach
                        };
                        (ring(10.0), ring(10.0 + by))
                    }
                    _ => (at(0.7), at(0.7 + by)),
                };
                self.debug_drag(from, to, cx);
            }
            _ => eprintln!("modeling-do: no {what:?}"),
        }
        let over = self.modeling.over.map(|over| match over {
            Way::Along(i) => i,
            Way::All => 3,
        });
        let steps = &self.modeling.model.recipe.steps;
        let step = self.modeling.step.and_then(|at| steps.get(at));
        eprintln!(
            "modeling-do: {what}: {} steps, {} faces picked, over {over:?}, {step:?}",
            steps.len(),
            self.modeling.faces.len(),
        );
        cx.notify();
    }

    /// The mouse over one point, pressed there, and let go over another.
    fn debug_drag(&mut self, from: DVec3, to: DVec3, cx: &mut Context<Self>) {
        self.stage_model(cx);
        let Some(frame) = self.model_frame() else {
            return;
        };
        let eye = self.modeling.eye.as_vec3();
        let ray = |at: DVec3| Ray::new(eye, frame.transform_point3(at).as_vec3() - eye);
        self.model_over(Some(ray(from)), cx);
        for (phase, at) in [
            (ModelPhase::Press, Some(from)),
            (ModelPhase::Drag, Some(from.lerp(to, 0.5))),
            (ModelPhase::Drag, Some(to)),
            (ModelPhase::Release, None),
        ] {
            let ray = at.map(ray);
            let shift = false;
            self.model_input(ModelInput { ray, phase, shift }, cx);
            // Past the rest a slow build takes.
            if let Some(held) = &mut self.modeling.held {
                held.rested();
            }
        }
    }
}

/// The first instance of that name, wherever it is.
fn first_named(dom: &rbx_dom::WeakDom, name: &str) -> Option<rbx_dom::Ref> {
    let mut next = dom.root_refs().to_vec();
    while let Some(r) = next.pop() {
        let instance = dom.get(r)?;
        if instance.name() == name {
            return Some(r);
        }
        next.extend(instance.children());
    }
    None
}
