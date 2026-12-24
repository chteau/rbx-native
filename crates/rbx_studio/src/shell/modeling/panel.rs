//! The side of the tab: the steps in order, and what the picked one is set
//! to, spelled the way the recipe spells it so an assistant's work and a
//! person's read alike.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex, Icon, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_modeler::{Select, Step};
use serde_json::Value;

use super::{Shell, ToastKind};
use crate::shell::chrome;
use crate::tokens;

const WIDTH: f32 = 280.0;
const LABEL: f32 = 84.0;

/// Colours to start from, Roblox-bright and earthy alike; any other goes in
/// the step's own `color` field.
const SWATCHES: [[u8; 3]; 14] = [
    [245, 245, 245],
    [163, 162, 165],
    [70, 72, 78],
    [27, 28, 32],
    [196, 40, 28],
    [226, 125, 45],
    [245, 205, 48],
    [75, 151, 75],
    [40, 90, 60],
    [62, 140, 200],
    [38, 60, 140],
    [122, 72, 160],
    [124, 82, 48],
    [214, 180, 130],
];

pub(super) fn word_name(word: &'static str) -> &'static str {
    match word {
        "box" => t!("modeling-box"),
        "cylinder" => t!("modeling-cylinder"),
        "ball" => t!("modeling-ball"),
        "lathe" => t!("modeling-lathe"),
        "outline" => t!("modeling-outline"),
        "tube" => t!("modeling-tube"),
        "push" => t!("modeling-push"),
        "inset" => t!("modeling-inset"),
        "move" => t!("modeling-move"),
        "turn" => t!("modeling-turn"),
        "scale" => t!("modeling-scale"),
        "bevel" => t!("modeling-bevel"),
        "slice" => t!("modeling-slice"),
        "smooth" => t!("modeling-smooth"),
        "mirror" => t!("modeling-mirror"),
        "repeat" => t!("modeling-repeat"),
        "carve" => t!("modeling-carve"),
        "join" => t!("modeling-join"),
        "bend" => t!("modeling-bend"),
        "twist" => t!("modeling-twist"),
        "taper" => t!("modeling-taper"),
        "rough" => t!("modeling-rough"),
        "paint" => t!("modeling-paint"),
        "remove" => t!("modeling-remove"),
        other => other,
    }
}

/// A field's value as typed text: JSON, but a list without its brackets and
/// a word without its quotes.
pub(super) fn shown(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(of)) if of.iter().all(Value::is_number) => {
            let of: Vec<_> = of.iter().map(shown_number).collect();
            of.join(", ")
        }
        Some(value @ Value::Number(_)) => shown_number(value),
        Some(value) => value.to_string(),
    }
}

fn shown_number(value: &Value) -> String {
    let n = value.as_f64().unwrap_or_default();
    format!("{}", (n * 10_000.0).round() / 10_000.0)
}

/// [`shown`] backwards. Nothing typed is `null`, the usual value again.
pub(super) fn typed(text: &str) -> Value {
    let text = text.trim();
    if text.is_empty() {
        return Value::Null;
    }
    serde_json::from_str(text)
        .or_else(|_| serde_json::from_str(&format!("[{text}]")))
        .unwrap_or_else(|_| Value::String(text.to_owned()))
}

/// What a step does, in a few words beside its name.
fn gist(step: &Step) -> String {
    let json = serde_json::to_value(step).unwrap_or_default();
    ["name", "part", "tool", "by", "width", "at", "degrees"]
        .iter()
        .find_map(|key| json.get(key))
        .map_or(String::new(), |value| shown(Some(value)))
}

impl Shell {
    pub(super) fn modeling_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let steps = self.modeling_steps(cx);
        let settings = self.modeling_settings(window, cx);
        v_flex()
            .id("modeling-panel")
            .flex_none()
            .w(px(WIDTH))
            .h_full()
            .bg(tokens::dock())
            .border_l(px(1.))
            .border_color(tokens::border())
            .child(self.modeling_swatches(cx))
            .child(
                v_flex()
                    .id("modeling-steps")
                    .flex_1()
                    .min_h(px(60.))
                    .overflow_y_scroll()
                    .p(px(6.))
                    .gap(px(2.))
                    .children(steps),
            )
            .children(settings)
            .into_any_element()
    }

    fn modeling_swatches(&self, cx: &mut Context<Self>) -> AnyElement {
        let now = self.modeling.color;
        let swatch = |(n, color): (usize, [u8; 3])| {
            let [r, g, b] = color.map(u32::from);
            div()
                .id(("modeling-color", n))
                .size(px(16.))
                .rounded(px(3.))
                .bg(rgb(r << 16 | g << 8 | b))
                .border(px(if color == now { 2. } else { 1. }))
                .border_color(match color == now {
                    true => tokens::check_on(),
                    false => tokens::border(),
                })
                .cursor_pointer()
                .on_click(cx.listener(move |shell, _, _, cx| shell.modeling_color(color, cx)))
        };
        h_flex()
            .flex_none()
            .flex_wrap()
            .p(px(8.))
            .gap(px(4.))
            .border_b(px(1.))
            .border_color(tokens::border())
            .children(SWATCHES.into_iter().enumerate().map(swatch))
            .into_any_element()
    }

    /// A colour picked paints the picked faces; with none, it is what the
    /// next shape comes in.
    fn modeling_color(&mut self, color: [u8; 3], cx: &mut Context<Self>) {
        self.modeling.color = color;
        if !self.modeling.faces.is_empty() {
            let faces = Select::ids(self.modeling.faces.iter().copied().collect());
            self.add_step(Step::Paint { faces, color }, cx);
        }
        cx.notify();
    }

    fn modeling_steps(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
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

    fn modeling_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let at = self.modeling.step?;
        let step = self.modeling.model.recipe.steps.get(at)?.clone();
        let json = serde_json::to_value(&step).ok()?;
        if self.modeling.fields_of != Some(at) {
            self.modeling.fields_of = Some(at);
            self.modeling.fields = step
                .fields()
                .into_iter()
                .map(|name| self.modeling_field(at, name, shown(json.get(name)), window, cx))
                .collect();
        }
        let takes_faces = json.get("faces").is_some() || step.fields().contains(&"faces");
        let rows = self.modeling.fields.iter().map(|(name, input, _)| {
            h_flex()
                .gap(tokens::label_gap())
                .items_center()
                .child(
                    small((*name).to_owned(), tokens::text_label())
                        .w(px(LABEL))
                        .flex_none(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(tokens::input_height())
                        .px(tokens::input_padding())
                        .bg(tokens::field_select())
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .child(
                            Input::new(input)
                                .appearance(false)
                                .with_size(tokens::field_size())
                                .h_full(),
                        ),
                )
        });
        let panel = v_flex()
            .id("modeling-settings")
            .flex_none()
            .max_h(relative(0.6))
            .overflow_y_scroll()
            .p(px(8.))
            .gap(px(5.))
            .border_t(px(1.))
            .border_color(tokens::border())
            .child(small(
                word_name(step.word()).to_owned(),
                tokens::text_strong(),
            ))
            .children(rows)
            .when(takes_faces && !self.modeling.faces.is_empty(), |this| {
                this.child(
                    chrome::button("modeling-use-faces", t!("modeling-use-faces"), false).on_click(
                        cx.listener(move |shell, _, _, cx| {
                            let ids: Vec<_> = shell.modeling.faces.iter().copied().collect();
                            let value = serde_json::json!({ "ids": ids });
                            shell.modeling_set(at, "faces", value, cx);
                        }),
                    ),
                )
            });
        Some(panel.into_any_element())
    }

    fn modeling_field(
        &self,
        at: usize,
        name: &'static str,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> super::Field {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
        let commit = cx.subscribe(&input, move |shell, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                let value = typed(&input.read(cx).value());
                shell.modeling_set(at, name, value, cx);
            }
        });
        (name, input, commit)
    }

    /// Sets one field of a step, and only when that changes it: a field
    /// left as it was is no edit to undo.
    fn modeling_set(
        &mut self,
        at: usize,
        name: &'static str,
        value: Value,
        cx: &mut Context<Self>,
    ) {
        let Some(step) = self.modeling.model.recipe.steps.get(at) else {
            return;
        };
        match step.with(name, value) {
            Ok(new) if new == *step => {}
            Ok(new) => {
                let mut recipe = self.modeling.model.recipe.clone();
                recipe.steps[at] = new;
                self.remodel(recipe, Some(at), cx);
            }
            Err(err) => {
                self.modeling.say(ToastKind::Warning, err);
                self.modeling.fields_of = None;
                cx.notify();
            }
        }
    }
}

fn small(text: String, color: Rgba) -> Div {
    div()
        .text_size(tokens::text_sm())
        .text_color(color)
        .child(text)
}
