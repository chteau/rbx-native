//! Bones in the tab: made of what is picked, drawn over the model, and
//! handed to the Animation Editor.

use glam::{DMat4, DVec3};
use gpui_kit::Context;
use rbx_modeler::{Axis, Recipe, Select, Step};
use rbx_viewer::Segment;

use super::{Modeling, Pick, Shell, ToastKind};
use crate::shell::animation::skeleton;
use crate::shell::chrome::Document;

/// `front paw 2` as `FrontPaw2`: scripts and animations call a bone by it.
fn bone_name(part: &str) -> String {
    let words = part.split(|c: char| !c.is_alphanumeric());
    let word = |word: &str| {
        let mut letters = word.chars();
        let first = letters.next().map(|c| c.to_uppercase().to_string());
        first.unwrap_or_default() + letters.as_str()
    };
    words.map(word).collect()
}

impl Modeling {
    /// The picked step, if it is a bone's.
    pub(super) fn bone_step_shown(&self) -> Option<usize> {
        let step = |&at: &usize| self.model.recipe.steps.get(at);
        self.step
            .filter(|at| matches!(step(at), Some(Step::Bone { .. })))
    }

    /// That bone, among the model's.
    pub(super) fn shown_bone(&self) -> Option<usize> {
        match self.model.recipe.steps.get(self.step?)? {
            Step::Bone { name, .. } => self.model.mesh.bone(name.trim()),
            _ => None,
        }
    }

    /// A bone for what is picked. The first one moves everything.
    pub(super) fn bone_step(&self) -> Step {
        let mesh = &self.model.mesh;
        let first = mesh.bones.is_empty();
        let names = self.picked_parts();
        let by_face = self.pick == Pick::Faces;
        let faces = match (first, by_face) {
            (true, _) => Select::default(),
            (_, true) => Select::ids(self.faces.iter().copied().collect()),
            (_, false) => Select::shapes(names.clone()),
        };
        let picked = self.faces.iter().filter(|&&f| f < mesh.faces.len());
        let sum: DVec3 = picked.clone().map(|&f| mesh.center(f)).sum();
        let across = mesh.bounds().map_or(0.0, |(low, high)| high.x - low.x);
        let off = sum.x / (picked.count().max(1)) as f64;
        let sided = !first && self.symmetry && off.abs() > across * 0.02;
        let mut word = match (first, names.first()) {
            (true, _) => "Body".to_owned(),
            (_, Some(name)) => bone_name(name),
            _ => String::new(),
        };
        if word.is_empty() {
            word = "Bone".to_owned();
        }
        if sided {
            // The front looks to -Z, so what's left of it is on -X.
            let side = if off < 0.0 { "Left" } else { "Right" };
            word = format!("{side}{word}");
        }
        let free = |name: &String| mesh.bone(name).is_none();
        let numbered = (2..).map(|n| format!("{word}{n}"));
        let name = std::iter::once(word.clone()).chain(numbered).find(free);
        let step = |at: Option<[f64; 3]>| Step::Bone {
            name: name.clone().unwrap_or_default(),
            at,
            parent: None,
            faces: faces.clone(),
            cut: by_face && !first,
            mirror: sided.then_some(Axis::X),
        };
        // Written down where it was worked out to be, to be dragged from.
        let mut recipe = self.model.recipe.clone();
        recipe.steps.push(step(None));
        let made = rbx_modeler::build(&recipe).ok().and_then(|built| {
            let bone = built.mesh.bone(name.as_deref()?)?;
            let round = |v: f64| (v * 100.0).round() / 100.0;
            Some(built.mesh.bones[bone].at.to_array().map(round))
        });
        step(made)
    }

    /// Every bone from its joint towards the next, as in the Animation
    /// Editor.
    pub(super) fn skeleton(&self, frame: DMat4) -> Vec<Segment> {
        let (bones, shown) = (&self.model.mesh.bones, self.shown_bone());
        let at = |p: DVec3| frame.transform_point3(p).as_vec3();
        let bone = |(i, bone): (usize, &rbx_modeler::Bone)| {
            let below: Vec<DVec3> = bones
                .iter()
                .filter(|b| b.parent == Some(i))
                .map(|b| b.at)
                .collect();
            let tail = match (below.len(), self.model.pieces.get(i)) {
                (0, Some(piece)) => DVec3::from(piece.corners.middle) * 2.0 - bone.at,
                (0, None) => bone.at,
                (n, _) => below.iter().sum::<DVec3>() / n as f64,
            };
            skeleton::Bone {
                head: at(bone.at),
                tail: at(tail),
                selected: shown == Some(i),
            }
        };
        let bones: Vec<_> = bones.iter().enumerate().map(bone).collect();
        skeleton::segments(&bones)
    }
}

/// The recipe with the shape `name` put on the bone of step `at`, or taken
/// off it.
fn toggled(recipe: &Recipe, at: usize, name: &str) -> Option<Recipe> {
    let mut recipe = recipe.clone();
    let Step::Bone { faces, .. } = recipe.steps.get_mut(at)? else {
        return None;
    };
    let mut names: Vec<String> = faces.part.take().into_iter().collect();
    names.append(&mut faces.parts);
    match names.iter().position(|held| held == name) {
        // The last one stays: a bone of nothing would pick everything.
        Some(_) if names.len() == 1 => return None,
        Some(held) => drop(names.remove(held)),
        None => names.push(name.to_owned()),
    }
    *faces = Select {
        min: faces.min,
        max: faces.max,
        ..Select::shapes(names)
    };
    Some(recipe)
}

impl Shell {
    /// Shift-click on the shape of `step`: on or off the bone whose
    /// settings show, else picked along with the others.
    pub(super) fn shift_shape(&mut self, step: usize, cx: &mut Context<Self>) {
        let mesh = &self.modeling.model.mesh;
        let own = mesh.faces.iter().enumerate();
        let own = own.filter(|(_, f)| f.step as usize == step);
        let own: Vec<usize> = own.map(|(at, _)| at).collect();
        let part = own.first().map(|&f| mesh.faces[f].part as usize);
        let Some(name) = part.and_then(|p| mesh.parts.get(p)).cloned() else {
            return;
        };
        if let Some(at) = self.modeling.bone_step_shown() {
            if let Some(recipe) = toggled(&self.modeling.model.recipe, at, &name) {
                self.remodel(recipe, Some(at), cx);
            }
            return;
        }
        let faces = &mut self.modeling.faces;
        if own.iter().all(|f| faces.contains(f)) {
            faces.retain(|f| !own.contains(f));
        } else {
            faces.extend(own);
        }
        cx.notify();
    }

    /// Opens the shown model in the Animation Editor, as its rig.
    pub(super) fn animate_model(&mut self, cx: &mut Context<Self>) {
        let bones = !self.modeling.model.mesh.bones.is_empty();
        let Some(r) = self.modeling.target.filter(|_| bones) else {
            self.modeling
                .say(ToastKind::Info, t!("modeling-need-bones"));
            cx.notify();
            return;
        };
        self.reselect(vec![r], cx);
        self.set_document(Document::Animation, cx);
        self.bind_rig(r, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_makes_a_name_a_script_can_use() {
        for (part, name) in [("front paw 2", "FrontPaw2"), ("ear", "Ear"), ("", "")] {
            assert_eq!(bone_name(part), name);
        }
    }

    #[test]
    fn a_shape_goes_on_a_bone_and_off_again() {
        let recipe = Recipe::parse(
            r#"[{"do":"box","name":"a","size":[1,1,1]},
            {"do":"bone","name":"Head","faces":{"part":"skull"}}]"#,
        )
        .unwrap();
        let faces = |recipe: &Recipe| match &recipe.steps[1] {
            Step::Bone { faces, .. } => faces.clone(),
            _ => panic!(),
        };
        let more = toggled(&recipe, 1, "ear").unwrap();
        assert_eq!(faces(&more).parts, ["skull", "ear"]);
        let less = toggled(&more, 1, "skull").unwrap();
        assert_eq!(faces(&less).part.as_deref(), Some("ear"));
        assert!(toggled(&less, 1, "ear").is_none());
        assert!(toggled(&recipe, 0, "ear").is_none());
    }
}
