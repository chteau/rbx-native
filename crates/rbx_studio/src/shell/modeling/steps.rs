//! The steps in order, and what can be done to the picked one as a whole.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_modeler::Step;

use super::panel::{shown, small, word_name};
use super::{Pick, Shell};
use crate::shell::chrome;
use crate::tokens;

/// What a step does, in a few words beside its name.
fn gist(step: &Step) -> String {
    let json = serde_json::to_value(step).unwrap_or_default();
    [
        "name", "part", "parts", "tool", "by", "width", "at", "degrees",
    ]
    .iter()
    .find_map(|key| json.get(key))
    .map_or(String::new(), |value| shown(Some(value)))
}

impl Shell {
    pub(super) fn modeling_steps(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let picked = self.modeling.step;
        let steps = self.modeling.model.recipe.steps.iter().enumerate();
        steps
            .map(|(at, step)| {
                h_flex()
                    .id(("modeling-step", at))
                    .flex_none()
                    .h(tokens::hit_target())
                    .px(px(6.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when(picked == Some(at), |row| row.bg(tokens::field_select()))
                    .on_click(cx.listener(move |shell, _, window, cx| {
                        window.focus(&shell.modeling.focus, cx);
                        shell.modeling.step = Some(at);
                        shell.modeling.point = None;
                        if shell.modeling.pick != Pick::Faces {
                            shell.modeling.light_shape();
                        }
                        cx.notify();
                    }))
                    .child(small(format!("{}", at + 1), tokens::text_muted()).w(px(18.)))
                    .child(small(word_name(step.word()).into(), tokens::text_strong()))
                    .child(
                        small(gist(step), tokens::text_muted())
                            .flex_1()
                            .min_w_0()
                            .truncate(),
                    )
                    .child(
                        div()
                            .id(("modeling-step-remove", at))
                            .p(px(3.))
                            .rounded(px(3.))
                            .hover(|this| this.bg(tokens::chrome()))
                            .child(Icon::new(IconName::X).size(px(11.)))
                            .tooltip(|window, cx| {
                                crate::shell::tooltip::text(t!("modeling-step-remove"), window, cx)
                            })
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                cx.stop_propagation();
                                shell.remove_step(at, cx);
                            })),
                    )
                    .into_any_element()
            })
            .collect()
    }

    /// The picked step's name, and buttons for the step itself.
    pub(super) fn modeling_step_bar(
        &self,
        at: usize,
        step: &Step,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = self.modeling.model.recipe.steps.len();
        let points = step.points().len();
        let point = self.modeling.point.filter(|&p| p < points);
        h_flex()
            .gap(px(2.))
            .items_center()
            .child(small(word_name(step.word()).to_owned(), tokens::text_strong()).flex_1())
            .when(points > 0 && self.modeling.pick == Pick::Points, |this| {
                this.child(
                    chrome::icon_button(
                        "modeling-point-add",
                        IconName::Plus,
                        t!("modeling-point-add"),
                    )
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        let index = point.unwrap_or(0);
                        shell.restep(at, |step| step.with_more(index), cx);
                    })),
                )
                .child(
                    chrome::icon_button(
                        "modeling-point-remove",
                        IconName::Minus,
                        t!("modeling-point-remove"),
                    )
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        if let Some(point) = point {
                            shell.restep(at, |step| step.without_point(point), cx);
                            shell.modeling.point = None;
                        }
                    })),
                )
            })
            .when(step.look().is_some(), |this| {
                this.child(
                    chrome::icon_button(
                        "modeling-step-copy",
                        IconName::CopyPlus,
                        t!("modeling-step-copy"),
                    )
                    .on_click(cx.listener(move |shell, _, _, cx| shell.copy_step(at, cx))),
                )
            })
            .child(
                chrome::icon_button(
                    "modeling-step-up",
                    IconName::ArrowUp,
                    t!("modeling-step-up"),
                )
                .when(at == 0, |this| this.opacity(0.4))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    if at > 0 {
                        shell.swap_steps(at - 1, at - 1, cx);
                    }
                })),
            )
            .child(
                chrome::icon_button(
                    "modeling-step-down",
                    IconName::ArrowDown,
                    t!("modeling-step-down"),
                )
                .when(at + 1 >= count, |this| this.opacity(0.4))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    if at + 1 < count {
                        shell.swap_steps(at, at + 1, cx);
                    }
                })),
            )
            .into_any_element()
    }

    /// Puts another step in place of step `at`, if `change` has one.
    pub(super) fn restep(
        &mut self,
        at: usize,
        change: impl FnOnce(&Step) -> Option<Step>,
        cx: &mut Context<Self>,
    ) {
        let mut recipe = self.modeling.model.recipe.clone();
        if let Some(new) = recipe.steps.get(at).and_then(change) {
            recipe.steps[at] = new;
            self.remodel(recipe, Some(at), cx);
        }
    }

    /// Swaps `first` with the one after it, and shows `then`.
    fn swap_steps(&mut self, first: usize, then: usize, cx: &mut Context<Self>) {
        let mut recipe = self.modeling.model.recipe.clone();
        recipe.steps.swap(first, first + 1);
        self.remodel(recipe, Some(then), cx);
    }

    /// The same shape once more, beside the first and picked.
    pub(super) fn copy_step(&mut self, at: usize, cx: &mut Context<Self>) {
        let mut recipe = self.modeling.model.recipe.clone();
        let Some(step) = recipe.steps.get(at) else {
            return;
        };
        let aside = rbx_modeler::build(&rbx_modeler::Recipe::new(vec![step.clone()]))
            .ok()
            .and_then(|built| built.mesh.bounds())
            .map_or(1.0, |(low, high)| (high.x - low.x) * 1.1);
        let Some(mut copy) = step.moved([aside, 0.0, 0.0]) else {
            return;
        };
        let mesh = &self.modeling.model.mesh;
        if let Some(look) = copy.look_mut() {
            let word = match look.name.is_empty() {
                true => step.word(),
                false => look
                    .name
                    .trim_end_matches(|c: char| c.is_ascii_digit() || c == ' '),
            };
            look.name = super::tools::free_name(mesh, word);
        }
        // After the last step: numbers of faces picked by hand still hold.
        recipe.steps.push(copy);
        let last = recipe.steps.len() - 1;
        self.remodel(recipe, Some(last), cx);
    }
}
