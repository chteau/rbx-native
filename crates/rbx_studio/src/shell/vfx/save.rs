//! An effect in the place: found from what is selected, written as one
//! undo step, by the tab's button and the `edit_effect` tool alike.

use gpui_kit::Context;
use rbx_dom::{Ref, WeakDom};
use rbx_vfx::{compile, Effect};

use crate::shell::Shell;

/// Where effects are kept unless they already have a place.
const STORAGE: &str = "ReplicatedStorage";
const FOLDER: &str = "Effects";

fn child(dom: &WeakDom, parent: Ref, name: &str) -> Option<Ref> {
    let children = dom.get(parent)?.children().iter().copied();
    children
        .into_iter()
        .find(|c| dom.get(*c).is_some_and(|i| i.name() == name))
}

fn storage(dom: &WeakDom) -> Option<Ref> {
    let mut roots = dom.root_refs().iter().copied();
    roots.find(|r| dom.get(*r).is_some_and(|i| i.class() == STORAGE))
}

/// The effect `r` is, or is inside of: a click on its script or on a
/// template means the effect.
pub(in crate::shell) fn effect_at(dom: &WeakDom, r: Ref) -> Option<(Ref, Effect)> {
    let mut at = Some(r);
    for _ in 0..4 {
        let folder = at?;
        if let Some(recipe) = compile::recipe_of(dom, folder) {
            return Some((folder, Effect::read(&recipe).ok()?.effect));
        }
        at = dom.parent(folder);
    }
    None
}

/// The saved effect called `name` where effects are kept.
pub(in crate::shell) fn named(dom: &WeakDom, name: &str) -> Option<Ref> {
    let folder = child(dom, child(dom, storage(dom)?, FOLDER)?, name)?;
    compile::recipe_of(dom, folder).map(|_| folder)
}

/// Writes `effect` over `target`, or as a new one beside the others under a
/// name nothing has.
fn write(dom: &mut WeakDom, effect: &Effect, target: Option<Ref>) -> Ref {
    if let Some(folder) = target.filter(|r| dom.get(*r).is_some()) {
        compile::rewrite(effect, dom, folder);
        return folder;
    }
    let storage = storage(dom).unwrap_or_else(|| dom.new_instance(STORAGE, STORAGE, None));
    let home = child(dom, storage, FOLDER)
        .unwrap_or_else(|| dom.new_instance("Folder", FOLDER, Some(storage)));
    let name = std::iter::once(effect.name.clone())
        .chain((2..).map(|n| format!("{} {n}", effect.name)))
        .find(|name| child(dom, home, name).is_none())
        .unwrap_or_default();
    let effect = Effect {
        name,
        ..effect.clone()
    };
    compile::write(&effect, dom, Some(home))
}

impl Shell {
    /// Saves `effect` as one undo step and selects it. Refused while the
    /// tree shown is a running game's, which the place never gets back.
    pub(in crate::shell) fn save_effect(
        &mut self,
        effect: &Effect,
        target: Option<Ref>,
        cx: &mut Context<Self>,
    ) -> Result<Ref, String> {
        if self.live_shown() || self.local_run_shown() {
            return Err(t!("vfx-save-running").to_owned());
        }
        let before = self.history_snapshot();
        let folder = write(&mut self.dom, effect, target);
        self.push_history_snapshot(before);
        let changes = self.dom.take_changes();
        self.sync_explorer(&changes, cx);
        self.reselect(vec![folder], cx);
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        cx.notify();
        Ok(folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn effect(name: &str) -> Effect {
        rbx_vfx::starters::get(name).unwrap()
    }

    #[test]
    fn a_new_effect_never_takes_the_place_of_another() {
        let mut dom = WeakDom::new();
        let first = write(&mut dom, &effect("fire"), None);
        let second = write(&mut dom, &effect("fire"), None);
        assert_eq!(dom.get(second).unwrap().name(), "Fire 2");
        assert_eq!(named(&dom, "Fire"), Some(first));
        // The name it was saved under is the one it opens with.
        assert_eq!(effect_at(&dom, second).unwrap().1.name, "Fire 2");
        assert_eq!(write(&mut dom, &effect("impact"), Some(first)), first);
        assert_eq!(named(&dom, "Fire"), None);
        assert_eq!(named(&dom, "Impact"), Some(first));
    }

    #[test]
    fn anything_inside_an_effect_opens_it_and_nothing_else_does() {
        let mut dom = WeakDom::new();
        let folder = write(&mut dom, &effect("impact"), None);
        let templates = child(&dom, folder, "Templates").unwrap();
        let ring = child(&dom, templates, "Ring").unwrap();
        assert_eq!(effect_at(&dom, ring).unwrap().0, folder);
        let home = dom.parent(folder).unwrap();
        assert!(effect_at(&dom, home).is_none());
    }
}
