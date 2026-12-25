//! The 3D Modeling tab, a beta: one model alone on a floor grid, the steps
//! it is made of beside it. A face is picked by a click and pushed by a
//! drag, every tool adds a step, and any step can be changed or taken out
//! later.
//!
//! There is nothing to save: the model is a union in the place from its
//! first step (`crate::modeling`), so Ctrl+Z, Team Create and Studio all
//! see it like any other edit, and what an assistant does with `edit_model`
//! shows here as it lands.

use std::collections::BTreeSet;

use gpui_kit::component::input::InputState;
use gpui_kit::*;
use rbx_dom::Ref;
use rbx_modeler::{Recipe, Step};

use super::animation::toast::{self, Toast, ToastKind};
use super::chrome::Document;
use super::Shell;
use crate::modeling::{self as keep, Model};

mod bones;
mod debug;
mod drag;
mod edit;
mod finish;
mod gallery;
mod handles;
mod held;
mod palette;
mod panel;
mod parts;
mod settle;
mod stage;
mod steps;
mod tools;
mod trace;
mod view;

pub(crate) const BETA_ID: &str = "3d-modeling";

/// A text field of the picked step, by the name of what it sets.
type Field = (&'static str, Entity<InputState>, Subscription);

/// What a click in the 3D view picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Pick {
    #[default]
    Shapes,
    Faces,
    Points,
}

pub(super) struct Modeling {
    /// The union in the place.
    target: Option<Ref>,
    /// What it was before its first bone or after its last, for Ctrl+Z.
    was: Option<Ref>,
    /// Its recipe as last read or written, to tell when somebody else
    /// (Ctrl+Z, an assistant) changed it.
    text: String,
    model: Model,
    /// Faces picked, and the one under the cursor.
    faces: BTreeSet<usize>,
    hover: Option<usize>,
    /// The step whose settings show.
    step: Option<usize>,
    held: Option<drag::Held>,
    pick: Pick,
    grip: handles::Grip,
    /// The handle and the point under the cursor, and the point picked.
    over: Option<handles::Way>,
    dot: Option<usize>,
    point: Option<usize>,
    /// Edits done to the side across too.
    symmetry: bool,
    /// The rest of the place shown with the model.
    around: bool,
    /// Where the camera is, for handles the same size from anywhere.
    eye: glam::DVec3,
    trace: Option<trace::Trace>,
    /// The colour field, made when it is first shown.
    hex: Option<(Entity<InputState>, Subscription)>,
    /// The colour written in it.
    hex_of: [u8; 3],
    /// Whether what goes for the whole model is unfolded, once it was
    /// clicked.
    finish: Option<bool>,
    color: [u8; 3],
    /// Collisions being worked out, see `settle`.
    settling: std::collections::HashMap<Ref, Task<()>>,
    fields: Vec<Field>,
    /// The step the fields are of.
    fields_of: Option<usize>,
    /// What the 3D view was last told to show.
    staged: Option<Ref>,
    lit: Option<stage::Lit>,
    pub(super) focus: FocusHandle,
    pub(super) toast: Option<Toast>,
}

impl Modeling {
    pub(super) fn new(focus: FocusHandle) -> Modeling {
        Modeling {
            target: None,
            was: None,
            text: String::new(),
            model: Model::default(),
            faces: BTreeSet::new(),
            hover: None,
            step: None,
            held: None,
            pick: Pick::default(),
            grip: Default::default(),
            over: None,
            dot: None,
            point: None,
            symmetry: false,
            around: false,
            eye: glam::DVec3::ZERO,
            trace: None,
            hex: None,
            hex_of: [0; 3],
            finish: None,
            color: [163, 162, 165],
            settling: Default::default(),
            fields: Vec::new(),
            fields_of: None,
            staged: None,
            lit: None,
            focus,
            toast: None,
        }
    }

    fn say(&mut self, kind: ToastKind, text: impl Into<SharedString>) {
        toast::show(&mut self.toast, kind, text.into());
    }

    /// Shows `model` in place of what was there.
    fn hold(&mut self, target: Option<Ref>, text: String, model: Model) {
        self.target = target;
        self.text = text;
        self.model = model;
        self.faces.clear();
        self.hover = None;
        self.over = None;
        self.dot = None;
        self.lit = None;
        self.fields_of = None;
        let steps = self.model.recipe.steps.len();
        self.step = self.step.filter(|&at| at < steps);
    }

    /// What the model is called in the place.
    pub(super) fn name(&self, dom: &rbx_dom::WeakDom) -> String {
        let model = self.target.and_then(|r| dom.get(r));
        model.map_or(String::new(), |model| model.name().to_string())
    }

    fn clear(&mut self) {
        self.hold(None, String::new(), Model::default());
        self.step = None;
        self.held = None;
        self.point = None;
    }
}

impl Shell {
    /// The tab comes up: a selected model opens, else the last one stays.
    pub(super) fn enter_modeling(&mut self, cx: &mut Context<Self>) {
        self.viewport.update(cx, |view, cx| {
            view.set_screen(None, cx);
            view.set_modeling(true);
        });
        if let Some(r) = self.selected_model() {
            if self.modeling.target != Some(r) {
                self.open_model(r);
            }
        }
    }

    /// Another document comes up: the 3D view shows the whole place again.
    pub(super) fn leave_modeling(&mut self, cx: &mut Context<Self>) {
        self.end_drag(cx);
        self.unstage_model(cx);
        self.modeling.lit = None;
        self.viewport.update(cx, |view, _| view.set_modeling(false));
    }

    fn selected_model(&self) -> Option<Ref> {
        let r = *self.selected_all().first()?;
        keep::owner(&self.dom, r)
    }

    /// The model `edit_model` is about when it names none.
    pub(super) fn shown_model(&self) -> Option<Ref> {
        let up = self.document == Document::Modeling;
        self.modeling.target.filter(|_| up)
    }

    fn open_model(&mut self, r: Ref) {
        let Some(text) = keep::text_of(&self.dom, r) else {
            self.modeling
                .say(ToastKind::Warning, t!("modeling-open-none"));
            return;
        };
        match Recipe::parse(&text).and_then(Model::make) {
            Ok(model) => {
                self.modeling.step = None;
                self.modeling.hold(Some(r), text, model);
            }
            Err(err) => self.modeling.say(ToastKind::Error, err),
        }
    }

    /// A new model of the parts selected, beside them. The parts stay.
    fn model_from_parts(&mut self, cx: &mut Context<Self>) {
        let roots = self.selected_all().to_vec();
        let Some((recipe, at)) = parts::recipe_of(&self.dom, &self.database, &roots) else {
            self.ask_explorer();
            self.modeling
                .say(ToastKind::Warning, t!("modeling-open-none"));
            return;
        };
        let name = roots.first().and_then(|r| self.dom.get(*r));
        let name = name.map_or("Model".to_owned(), |i| i.name().to_owned());
        self.modeling.clear();
        self.remodel_at(&name, recipe, Some(at), None, cx);
    }

    /// Catches up with the place: the model may be gone, or have been
    /// changed by Ctrl+Z or an assistant since the last frame.
    fn sync_model(&mut self) {
        let Some(r) = self.modeling.target else {
            return;
        };
        if self.modeling.held.is_some() {
            return;
        }
        match keep::text_of(&self.dom, r) {
            // Undone back to one piece, or done again to several.
            None => match self.modeling.was {
                Some(was) if keep::text_of(&self.dom, was).is_some() => {
                    self.open_model(was);
                    self.modeling.was = Some(r);
                }
                _ => self.modeling.clear(),
            },
            Some(text) if text != self.modeling.text => {
                let step = self.modeling.step;
                self.open_model(r);
                let steps = self.modeling.model.recipe.steps.len();
                self.modeling.step = step.filter(|&at| at < steps);
            }
            Some(_) => {}
        }
    }

    /// Writes `model` into the place as one undo step, over `target` or as
    /// a new union, and answers which. Refused while the tree shown is a
    /// running game's, which the place never gets back.
    pub(in crate::shell) fn save_model(
        &mut self,
        target: Option<Ref>,
        name: &str,
        model: &Model,
        at: Option<[f32; 3]>,
        select: bool,
        cx: &mut Context<Self>,
    ) -> Result<Ref, String> {
        if self.live_shown() || self.local_run_shown() {
            return Err(t!("modeling-running").to_owned());
        }
        let before = self.history_snapshot();
        let (r, new) = match target.filter(|r| self.dom.get(*r).is_some()) {
            Some(r) => {
                let middle = self.middle_of(r);
                let now = keep::write(&mut self.dom, &self.database, r, model, middle);
                if now != r {
                    self.modeling.was = Some(r);
                }
                (now, now != r)
            }
            None => {
                let workspace = keep::workspace(&mut self.dom);
                let r = keep::create(&mut self.dom, &self.database, workspace, name, model, at);
                (r, true)
            }
        };
        self.push_history_snapshot(before);
        let changes = self.dom.take_changes();
        self.sync_explorer(&changes, cx);
        if new && select {
            self.reselect(vec![r], cx);
        }
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        self.settle_model(r, model, cx);
        cx.notify();
        Ok(r)
    }

    /// The middle of what the union `r` holds now, in its recipe's numbers.
    fn middle_of(&self, r: Ref) -> [f64; 3] {
        let Some(text) = keep::text_of(&self.dom, r) else {
            return [0.0; 3];
        };
        if self.modeling.target == Some(r) && self.modeling.text == text {
            return self.modeling.model.corners.middle;
        }
        Recipe::parse(&text)
            .and_then(Model::make)
            .map_or([0.0; 3], |model| model.corners.middle)
    }

    /// Makes the shown model what `recipe` says, or says why that can't be.
    /// The faces the last step made stay picked, ready for the next.
    fn remodel(&mut self, recipe: Recipe, step: Option<usize>, cx: &mut Context<Self>) -> bool {
        self.remodel_as("Model", recipe, step, cx)
    }

    /// [`Shell::remodel`], a new model getting `name`.
    fn remodel_as(
        &mut self,
        name: &str,
        recipe: Recipe,
        step: Option<usize>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.remodel_at(name, recipe, None, step, cx)
    }

    /// [`Shell::remodel_as`], a new model standing `at`.
    fn remodel_at(
        &mut self,
        name: &str,
        recipe: Recipe,
        at: Option<[f32; 3]>,
        step: Option<usize>,
        cx: &mut Context<Self>,
    ) -> bool {
        cx.notify();
        let made = Model::make(recipe).and_then(|model| {
            let r = self.save_model(self.modeling.target, name, &model, at, true, cx)?;
            Ok((r, model))
        });
        match made {
            Ok((r, model)) => {
                if let Some(note) = model.notes.last() {
                    self.modeling.say(ToastKind::Warning, note.clone());
                }
                let text = keep::text_of(&self.dom, r).unwrap_or_default();
                self.modeling.hold(Some(r), text, model);
                self.modeling.step = step;
                if self.modeling.pick != Pick::Faces {
                    self.modeling.light_shape();
                }
                true
            }
            Err(err) => {
                self.modeling.say(ToastKind::Warning, err);
                // A field that was refused goes back to what stands.
                self.modeling.fields_of = None;
                false
            }
        }
    }

    /// Adds a step at the end and shows its settings.
    fn add_step(&mut self, step: Step, cx: &mut Context<Self>) {
        let mut recipe = self.modeling.model.recipe.clone();
        if recipe.steps.is_empty() {
            recipe = Recipe::new(Vec::new());
            // Soft shadows are what makes a first box look like something.
            recipe.shade = finish::SHADE;
        }
        // What a shape or a cut makes is a whole shape, not a pick.
        let keeps = matches!(
            step,
            Step::Push { .. }
                | Step::Inset { .. }
                | Step::Move { .. }
                | Step::Turn { .. }
                | Step::Scale { .. }
                | Step::Paint { .. }
        );
        recipe.steps.push(step);
        let at = recipe.steps.len() - 1;
        if self.remodel(recipe, Some(at), cx) && keeps && self.modeling.pick == Pick::Faces {
            self.pick_last();
        }
    }

    fn pick_last(&mut self) {
        let faces = self.modeling.model.mesh.faces.iter().enumerate();
        self.modeling.faces = faces.filter(|(_, f)| f.last).map(|(at, _)| at).collect();
    }

    fn remove_step(&mut self, at: usize, cx: &mut Context<Self>) {
        let mut recipe = self.modeling.model.recipe.clone();
        if at >= recipe.steps.len() {
            return;
        }
        recipe.steps.remove(at);
        if recipe.steps.is_empty() {
            self.modeling
                .say(ToastKind::Warning, t!("modeling-last-step"));
            cx.notify();
            return;
        }
        let step = self.modeling.step.map(|s| s.min(recipe.steps.len() - 1));
        self.remodel(recipe, step, cx);
    }
}

#[cfg(test)]
mod tests;
