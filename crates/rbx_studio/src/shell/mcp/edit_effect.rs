//! edit_effect: an effect as a recipe, checked, changed layer by layer,
//! filmed at chosen moments and saved, with or without the VFX tab up.

use gpui_kit::Context;
use rbx_dom::Ref;
use rbx_vfx::Effect;
use serde_json::json;

use crate::mcp::{text_content, EffectEdit, EffectShot, JobOutcome};
use crate::shell::vfx::{save, stage};
use crate::shell::Shell;

use super::render_effect;

/// The moments pictured unless some are asked for, as parts of its length.
const MOMENTS: [f32; 6] = [0.02, 0.1, 0.25, 0.45, 0.7, 0.95];

/// The words answered with the pictures, once they're taken.
pub(super) struct Step {
    said: String,
    film: render_effect::Step,
}

impl Shell {
    pub(super) fn edit_effect(
        &mut self,
        edit: EffectEdit,
        cx: &mut Context<Self>,
    ) -> Result<Step, String> {
        let (before, folder) = self.effect_to_edit(&edit)?;
        let recipe = match (&edit.recipe, &before) {
            (Some(recipe), _) => {
                let mut recipe = recipe.clone();
                // A path's last name goes for a recipe that brings none.
                if let (Some(held), Some(name)) = (recipe.as_object_mut(), &edit.effect) {
                    let name = name.rsplit('.').next().unwrap_or(name);
                    held.entry("name").or_insert_with(|| json!(name));
                }
                recipe
            }
            (None, Some(effect)) => effect.to_json(),
            (None, None) => unreachable!("effect_to_edit asks for one of them"),
        };
        let mut read = Effect::read(&recipe).map_err(refusal)?;
        if let Some(changes) = &edit.changes {
            let changed = read.effect.changed(changes)?;
            let mut notes = std::mem::take(&mut read.notes);
            read = Effect::read(&changed).map_err(refusal)?;
            notes.append(&mut read.notes);
            read.notes = notes;
        }
        let effect = read.effect;
        // A recipe on its own is saved over the effect that has its name.
        let folder = folder.or_else(|| save::named(self.edit_dom(), &effect.name));
        let mut said = match edit.save {
            true => {
                let saved = self.save_effect(&effect, folder, cx)?;
                self.show_effect(&effect, Some(saved), true, cx);
                let path = path(&self.dom, saved);
                format!(
                    "Saved to game.{path} (one undo step). A LocalScript plays it with require(game.{path}.Play).play(CFrame.new(0, 5, 0)).\n"
                )
            }
            false => {
                self.show_effect(&effect, folder, false, cx);
                "Not saved: call again with save true to write it into the place.\n".to_owned()
            }
        };
        said.push_str(&format!(
            "{} layer(s), {:.2} s, at most {} particles and {} parts at once.\n",
            effect.layers.len(),
            effect.total(),
            effect.particles(),
            effect.pieces()
        ));
        for note in &read.notes {
            said.push_str(&format!("- {note}\n"));
        }
        if edit.show_recipe {
            said.push_str(&format!("Recipe:\n{}\n", effect.to_json()));
        }
        let times = match edit.times.is_empty() {
            true => MOMENTS.map(|part| part * effect.length).to_vec(),
            false => edit.times,
        };
        let own = effect.has_camera();
        let shot = EffectShot {
            code: stage::code(stage::ORIGIN, stage::aside(&effect)),
            times,
            camera: edit
                .camera
                .or_else(|| (!own).then(|| stage::eye(&effect, stage::ORIGIN, 0.9, 0.18, 1.0))),
            empty: true,
        };
        let film = render_effect::begin(&stage::bare(self.edit_dom(), &effect), shot)?;
        Ok(Step { said, film })
    }

    /// The effect a call starts from and the folder it is saved in: the one
    /// it names, a starter's, or the one the tab shows.
    fn effect_to_edit(&self, edit: &EffectEdit) -> Result<(Option<Effect>, Option<Ref>), String> {
        if let Some(name) = &edit.starter {
            let effect = rbx_vfx::starters::get(name).ok_or_else(|| {
                let names: Vec<_> = rbx_vfx::starters::names().collect();
                format!("there is no starter {name}; there are {}", names.join(", "))
            })?;
            let effect = Effect {
                name: edit
                    .effect
                    .as_ref()
                    .and_then(|name| name.rsplit('.').next())
                    .map_or(effect.name.clone(), str::to_owned),
                ..effect
            };
            return Ok((Some(effect), None));
        }
        let dom = self.edit_dom();
        if let Some(name) = &edit.effect {
            let found = save::named(dom, name).or_else(|| {
                let names: Vec<_> = name.trim_start_matches("game.").split('.').collect();
                let names: Vec<_> = names.into_iter().map(str::to_owned).collect();
                crate::shell::play::live::find_path(dom, &names)
            });
            if let Some((folder, effect)) = found.and_then(|r| save::effect_at(dom, r)) {
                return Ok((Some(effect), Some(folder)));
            }
            if edit.recipe.is_none() {
                return Err(format!(
                    "there is no effect at {name}; give a recipe or a starter to make one"
                ));
            }
            return Ok((None, None));
        }
        if edit.recipe.is_some() {
            return Ok((None, None));
        }
        self.shown_effect()
            .map(|(effect, folder)| (Some(effect.clone()), folder))
            .ok_or_else(|| "say which effect: give effect, recipe or starter".to_owned())
    }
}

fn refusal(errors: Vec<String>) -> String {
    format!(
        "The recipe was refused and nothing changed. Fix all of these:\n- {}",
        errors.join("\n- ")
    )
}

pub(super) fn path(dom: &rbx_dom::WeakDom, target: Ref) -> String {
    let mut names = Vec::new();
    let mut at = Some(target);
    while let Some((r, instance)) = at.and_then(|r| Some((r, dom.get(r)?))) {
        names.push(instance.name().to_string());
        at = dom.parent(r);
    }
    names.reverse();
    // A name with a space can't be written after a dot.
    names
        .iter()
        .enumerate()
        .map(
            |(n, name)| match (n, name.contains(|c: char| !c.is_alphanumeric() && c != '_')) {
                (0, _) => name.clone(),
                (_, true) => format!("[\"{name}\"]"),
                (_, false) => format!(".{name}"),
            },
        )
        .collect()
}

pub(super) fn progress(step: &Step) -> Option<JobOutcome> {
    let outcome = render_effect::progress(&step.film)?;
    Some(match outcome {
        Ok(mut content) => {
            let mut all = vec![text_content(&step.said)];
            all.append(&mut content);
            Ok(all)
        }
        // The effect itself was fine, and may be saved already.
        Err(err) => Ok(vec![text_content(&format!(
            "{}The pictures failed: {err}\n",
            step.said
        ))]),
    })
}

#[cfg(test)]
mod tests {
    use rbx_dom::WeakDom;

    use super::*;

    #[test]
    fn a_path_a_script_can_paste() {
        let mut dom = WeakDom::new();
        let storage = dom.new_instance("ReplicatedStorage", "ReplicatedStorage", None);
        let home = dom.new_instance("Folder", "Effects", Some(storage));
        let effect = dom.new_instance("Folder", "Muzzle flash", Some(home));
        assert_eq!(path(&dom, home), "ReplicatedStorage.Effects");
        assert_eq!(
            path(&dom, effect),
            "ReplicatedStorage.Effects[\"Muzzle flash\"]"
        );
    }

    #[test]
    fn every_mistake_is_on_its_own_line() {
        let text = refusal(vec!["one".into(), "two".into()]);
        assert!(text.ends_with("\n- one\n- two"));
    }
}
