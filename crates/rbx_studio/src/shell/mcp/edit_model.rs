//! edit_model: a model as a recipe of steps, built, pictured from every
//! side and saved as a union, with or without the 3D Modeling tab up.

use gpui_kit::Context;
use rbx_dom::{Ref, WeakDom};
use rbx_modeler::Recipe;

use crate::mcp::{text_content, JobOutcome, ModelEdit};
use crate::modeling::{self, Model};
use crate::shell::Shell;

use super::render_sheet;

/// The words answered with the pictures, once they're taken.
pub(super) struct Step {
    said: String,
    sheet: render_sheet::Step,
}

impl Shell {
    pub(super) fn edit_model(
        &mut self,
        edit: ModelEdit,
        cx: &mut Context<Self>,
    ) -> Result<Step, String> {
        let target = self.model_to_edit(&edit)?;
        let held = target
            .and_then(|r| modeling::text_of(self.edit_dom(), r))
            .map(|text| Recipe::parse(&text))
            .transpose()?;
        let recipe = changed(held.clone(), &edit)?;
        // Every step so far still stands; only this call is refused.
        let model =
            Model::make(recipe).map_err(|err| format!("Nothing changed, because of {err}"))?;
        let name = match (target, &edit.model) {
            (Some(r), _) => self
                .edit_dom()
                .get(r)
                .map_or(String::new(), |i| i.name().to_string()),
            (None, Some(path)) => path.rsplit('.').next().unwrap_or(path).to_owned(),
            (None, None) => "Model".to_owned(),
        };
        let looked_only = held.as_ref() == Some(&model.recipe);
        let (dom, target) = if edit.save && !looked_only {
            let r = self.save_model(target, &name, &model, edit.position, true, cx)?;
            (None, r)
        } else {
            let (dom, r) = pictured(self.edit_dom(), &self.database, target, &name, &model);
            (Some(dom), r)
        };
        let dom = dom.as_ref().unwrap_or(&self.dom);
        let mut said = match (looked_only, edit.save) {
            (true, _) => format!("{name}, as it is in the place.\n"),
            (_, true) if model.pieces.is_empty() => {
                format!("Saved in the place as the union {name}, one undo step.\n")
            }
            (_, true) => format!(
                "Saved in the place as the rig {name}, a Model with a union for each bone, one \
                 undo step. edit_animation moves it.\n"
            ),
            (_, false) => {
                "Not saved: call again with save true to write it into the place.\n".to_owned()
            }
        };
        said.push_str(&told(&model, edit.show_recipe));
        let sheet = render_sheet::begin_at(dom, target, &name)?;
        Ok(Step { said, sheet })
    }

    /// The union a call is about: the one it names, or the one the tab
    /// shows. `None` makes a new one.
    fn model_to_edit(&self, edit: &ModelEdit) -> Result<Option<Ref>, String> {
        let dom = self.edit_dom();
        let Some(name) = &edit.model else {
            return match (edit.recipe.is_some(), self.shown_model()) {
                (true, _) => Ok(None),
                (_, Some(shown)) => Ok(Some(shown)),
                (_, None) => Err("say which model: give model, or a recipe to make one".to_owned()),
            };
        };
        let found = render_sheet::find(dom, name)
            .or_else(|| render_sheet::find(dom, &format!("Workspace.{name}")));
        // A piece of a rig means the rig.
        let own = found.and_then(|r| modeling::owner(dom, r));
        match found {
            Some(_) if own.is_some() => Ok(own),
            // A new model may share a name with something else.
            _ if edit.recipe.is_some() => Ok(None),
            Some(_) => Err(format!(
                "{name} was not made here, so it has no steps to change; give a recipe to make a \
                 model"
            )),
            None => Err(format!(
                "there is no model at {name}; give a recipe to make one"
            )),
        }
    }
}

/// The recipe a call asks for, from the one there is.
fn changed(held: Option<Recipe>, edit: &ModelEdit) -> Result<Recipe, String> {
    let mut recipe = match &edit.recipe {
        Some(value) => Recipe::from_value(value.clone())?,
        None => held.ok_or("give a recipe to make a model")?,
    };
    if !edit.step_changes.is_empty() {
        recipe = recipe.changed(&edit.step_changes)?;
    }
    for (at, step) in edit.add_steps.iter().enumerate() {
        let step = rbx_modeler::Step::read(step.clone())
            .map_err(|err| format!("add_steps, step {}: {err}", at + 1))?;
        recipe.steps.push(step);
    }
    recipe.finished(edit.smooth, edit.shade)
}

/// A copy of the place with the model in it, which the place never sees.
fn pictured(
    dom: &WeakDom,
    db: &rbx_reflection::ReflectionDatabase,
    target: Option<Ref>,
    name: &str,
    model: &Model,
) -> (WeakDom, Ref) {
    let mut dom = dom.clone();
    if let Some(r) = target {
        let before = modeling::text_of(&dom, r)
            .and_then(|text| Recipe::parse(&text).ok())
            .and_then(|recipe| Model::make(recipe).ok())
            .map_or([0.0; 3], |model| model.corners.middle);
        let r = modeling::write(&mut dom, db, r, model, before);
        return (dom, r);
    }
    let workspace = modeling::workspace(&mut dom);
    let r = modeling::create(&mut dom, db, workspace, name, model, None);
    (dom, r)
}

fn told(model: &Model, whole: bool) -> String {
    let [x, y, z] = model.corners.size;
    let mut said = format!(
        "{} step(s), {} triangles of the {} Roblox takes, {x:.2} x {y:.2} x {z:.2} studs.\n",
        model.recipe.steps.len(),
        model.corners.triangles.len(),
        rbx_modeler::MAX_TRIANGLES,
    );
    if !model.mesh.parts.is_empty() {
        said.push_str(&format!("Shapes in it: {}.\n", model.mesh.parts.join(", ")));
    }
    for piece in &model.pieces {
        let [x, y, z] = piece.at;
        let on = piece.parent.map_or("the root", |p| &model.pieces[p].name);
        said.push_str(&format!(
            "Bone {}, on {on}, turns about [{x:.2}, {y:.2}, {z:.2}], {} triangles.\n",
            piece.name,
            piece.corners.triangles.len()
        ));
    }
    for note in &model.notes {
        said.push_str(&format!("- {note}\n"));
    }
    if whole {
        said.push_str(&format!(
            "Steps, smooth {}, shade {}:\n",
            model.recipe.smooth, model.recipe.shade
        ));
        for (at, step) in model.recipe.steps.iter().enumerate() {
            let step = serde_json::to_string(step).unwrap_or_default();
            said.push_str(&format!("{}. {step}\n", at + 1));
        }
    }
    said
}

pub(super) fn progress(step: &Step) -> Option<JobOutcome> {
    let outcome = render_sheet::progress(&step.sheet)?;
    Some(match outcome {
        Ok(mut content) => {
            let mut all = vec![text_content(&step.said)];
            all.append(&mut content);
            Ok(all)
        }
        // The model itself was fine, and may be saved already.
        Err(err) => Ok(vec![text_content(&format!(
            "{}The pictures failed: {err}\n",
            step.said
        ))]),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn changes_come_before_what_is_added() {
        let held = Recipe::parse(r#"[{"do":"box","size":[1,1,1]},{"do":"smooth"}]"#).unwrap();
        let edit = ModelEdit {
            step_changes: vec![json!({"step": 2, "remove": true})],
            add_steps: vec![json!({"do": "twist", "degrees": 90})],
            ..ModelEdit::default()
        };
        let recipe = changed(Some(held), &edit).unwrap();
        let words: Vec<_> = recipe.steps.iter().map(|s| s.word()).collect();
        assert_eq!(words, ["box", "twist"]);
        let wrong = ModelEdit {
            add_steps: vec![json!({"do": "twirl"})],
            ..ModelEdit::default()
        };
        let err = changed(Some(recipe), &wrong).unwrap_err();
        assert!(err.contains("twirl") && err.contains("step 1"), "{err}");
    }

    #[test]
    fn a_rig_is_told_bone_by_bone() {
        let recipe = r#"[{"do":"box","name":"body","size":[2,2,4]},
            {"do":"box","name":"head","size":[1,1,1],"at":[0,1.4,-2]},
            {"do":"bone","name":"Body"},
            {"do":"bone","name":"Head","at":[0,1,-1.8],"faces":{"part":"head"}}]"#;
        let model = Model::make(Recipe::parse(recipe).unwrap()).unwrap();
        let said = told(&model, false);
        assert!(said.contains("Bone Body, on the root"), "{said}");
        assert!(
            said.contains("Bone Head, on Body, turns about [0.00, 1.00, -1.80], 12 triangles"),
            "{said}"
        );
    }

    #[test]
    fn a_look_leaves_the_place_alone() {
        let mut dom = WeakDom::new();
        dom.new_instance("Workspace", "Workspace", None);
        let db = rbx_reflection::ReflectionDatabase::embedded();
        let recipe = Recipe::parse(r#"[{"do":"box","size":[1,1,1]}]"#).unwrap();
        let model = Model::make(recipe).unwrap();
        let (copy, r) = pictured(&dom, &db, None, "Cube", &model);
        assert_eq!(copy.get(r).unwrap().name(), "Cube");
        assert!(dom.get(dom.root_refs()[0]).unwrap().children().is_empty());
        assert!(told(&model, true).contains("1. {\"do\":\"box\""));
    }
}
