//! edit_animation: an animation as a few poses, made for a rig, pictured
//! at chosen moments and saved, with or without the Animation Editor up.

use gpui_kit::Context;
use rbx_animation::motion::{Body, Motion};
use rbx_animation::{Clip, Rig};
use rbx_dom::{Ref, WeakDom};

use super::edit_effect::path;
use super::{render_poses, render_sheet};
use crate::anim_editor::{motion, place};
use crate::mcp::{text_content, AnimationEdit, JobOutcome};
use crate::shell::Shell;

/// The moments pictured unless some are asked for, as parts of its length:
/// a loop's end is its beginning.
const MOMENTS: usize = 6;

/// The words answered with the pictures, once they're taken.
pub(super) struct Step {
    said: String,
    film: render_poses::Step,
}

impl Shell {
    pub(super) fn edit_animation(
        &mut self,
        edit: AnimationEdit,
        cx: &mut Context<Self>,
    ) -> Result<Step, String> {
        let views = render_poses::views(edit.view.as_deref())?;
        let (model, shown) = self.rig_to_animate(edit.rig.as_deref())?;
        let dom = self.edit_dom();
        let rig = Rig::read(dom, model);
        let body = Body::new(&rig, motion::sizes(dom, &rig));
        let rig_name = dom
            .get(model)
            .map_or(String::new(), |i| i.name().to_owned());
        let held = |name: &str| motion::saved(dom, model, name);
        let changes = edit.motion.is_some() || edit.settings.is_some();
        let changes = changes || !edit.pose_changes.is_empty();
        let name = edit
            .name
            .clone()
            .or(shown.filter(|name| held(name).is_some()));
        let Some(name) = name.or(changes.then(|| "Animation".to_owned())) else {
            let said = format!("{rig_name}\n{}{}", body.told(), saves(dom, model));
            let film = render_poses::begin(dom, model, &rig, None, &[0.0], views)?;
            return Ok(Step { said, film });
        };
        let before = held(&name).map(|r| motion::poses(dom, r, &body));
        let mut said = String::new();
        let from = match (edit.motion, before) {
            (Some(value), _) => Motion::from_value(value).map_err(refusal)?,
            (None, Some((motion, own))) => {
                if !own {
                    said.push_str("It was made by hand: its poses are read from its keys.\n");
                }
                motion
            }
            (None, None) => {
                return Err(format!(
                    "{rig_name} has no animation \"{name}\"; give `motion` to make it. {}",
                    saves(dom, model)
                ))
            }
        };
        let from = from
            .changed(edit.settings.as_ref(), &edit.pose_changes)
            .map_err(refusal)?;
        let made = from.make(&name, &body).map_err(refusal)?;
        let clip = made.clip;
        let times = match edit.times.is_empty() {
            true => moments(&clip),
            false => edit.times,
        };
        let film = render_poses::begin(dom, model, &rig, Some(&clip), &times, views)?;
        if edit.save {
            let (r, copy) = self.save_motion(model, &rig, &clip, &from, edit.playable, cx)?;
            said.push_str(&format!(
                "Saved to game.{} (one undo step).\n",
                path(&self.dom, r)
            ));
            if let Some(copy) = copy {
                let at = path(&self.dom, copy);
                said.push_str(&format!(
                    "A LocalScript plays it with require(game.ReplicatedStorage.Animations.Player)\
                     .play(rig, game.{at}).\n"
                ));
            }
        } else if changes {
            said.push_str("Not saved: call again with save true to write it into the place.\n");
        }
        said.push_str(&told(&clip, &from, &made.notes, edit.show_motion));
        Ok(Step { said, film })
    }

    /// The rig a call is about and, when it is the one the Animation Editor
    /// shows, the animation open there.
    fn rig_to_animate(&self, name: Option<&str>) -> Result<(Ref, Option<String>), String> {
        let shown = self.shown_rig();
        let Some(name) = name else {
            let shown = shown.map(|(model, clip)| (model, Some(clip)));
            return shown.ok_or_else(|| "say which rig: give `rig`".to_owned());
        };
        let dom = self.edit_dom();
        let found = render_sheet::find(dom, name)
            .or_else(|| render_sheet::find(dom, &format!("Workspace.{name}")))
            .ok_or_else(|| format!("there is nothing at {name}"))?;
        let model = place::rig_of(dom, found).ok_or_else(|| {
            format!(
                "{name} has no joints to move. A model made with edit_model gets some from its \
                 `bone` steps; insert_rig makes a blocky person"
            )
        })?;
        let open = shown.filter(|(r, _)| *r == model).map(|(_, clip)| clip);
        Ok((model, open))
    }
}

fn refusal(why: String) -> String {
    format!("Refused and nothing changed: {why}")
}

fn moments(clip: &Clip) -> Vec<f32> {
    let steps = if clip.looped { MOMENTS } else { MOMENTS - 1 };
    let at = |i| clip.length() * i as f32 / steps as f32;
    (0..MOMENTS).map(at).collect()
}

fn saves(dom: &WeakDom, model: Ref) -> String {
    let all = place::saved_animations(dom, Some(model)).into_iter();
    let own = all.filter(|(r, name, class)| {
        *class == "KeyframeSequence" && motion::saved(dom, model, name) == Some(*r)
    });
    let names: Vec<String> = own.map(|(_, name, _)| name).collect();
    match names.is_empty() {
        true => "No animation is saved for it yet.\n".to_owned(),
        false => format!("Saved for it: {}.\n", names.join(", ")),
    }
}

fn told(clip: &Clip, from: &Motion, notes: &[String], whole: bool) -> String {
    let mut said = format!(
        "{}: {:.2} s{}, {} pose(s) made into {} keyframes on {} bones.\n",
        clip.name,
        clip.length(),
        if clip.looped { ", looped" } else { "" },
        from.poses.len(),
        clip.keyframes.len(),
        clip.joints().len(),
    );
    for note in notes {
        said.push_str(&format!("- {note}\n"));
    }
    if whole {
        said.push_str(&format!("Motion:\n{}\n", from.to_json()));
    }
    said
}

pub(super) fn progress(step: &Step) -> Option<JobOutcome> {
    let outcome = render_poses::progress(&step.film)?;
    Some(match outcome {
        Ok(mut content) => {
            let mut all = vec![text_content(&step.said)];
            all.append(&mut content);
            Ok(all)
        }
        // The animation itself was fine, and may be saved already.
        Err(err) => Ok(vec![text_content(&format!(
            "{}The pictures failed: {err}\n",
            step.said
        ))]),
    })
}
