//! The side of the tab: the steps in order, and what the picked one is set
//! to, spelled the way the recipe spells it so an assistant's work and a
//! person's read alike.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;

use super::{Shell, ToastKind};
use crate::shell::chrome;
use crate::tokens;

const WIDTH: f32 = 300.0;
const LABEL: f32 = 92.0;

pub(super) fn word_name(word: &'static str) -> &'static str {
    match word {
        "box" => t!("modeling-box"),
        "cylinder" => t!("modeling-cylinder"),
        "ball" => t!("modeling-ball"),
        "lathe" => t!("modeling-lathe"),
        "outline" => t!("modeling-outline"),
        "tube" => t!("modeling-tube"),
        "hull" => t!("modeling-hull"),
        "loft" => t!("modeling-loft"),
        "spike" => t!("modeling-spike"),
        "sheet" => t!("modeling-sheet"),
        "cover" => t!("modeling-cover"),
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
        "bone" => t!("modeling-bone"),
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

/// Whether a field holds a list of points or rings: the view shapes those,
/// so they come after what is worth typing.
fn listing(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Array(of)) => !of.iter().all(Value::is_number),
        Some(Value::Object(_)) => true,
        _ => false,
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

/// Which faces a step works on, in as few words as say it: `1, 3` for
/// picked ones, `lid` for a named part's. Anything finer stays the recipe's.
fn shown_faces(value: Option<&Value>) -> String {
    let only = value.and_then(Value::as_object).filter(|of| of.len() == 1);
    match only.and_then(|of| of.iter().next()) {
        Some((key, of)) if key == "ids" || key == "part" => shown(Some(of)),
        Some((key, Value::Array(names))) if key == "parts" => {
            let names: Vec<_> = names.iter().map(|name| shown(Some(name))).collect();
            names.join(", ")
        }
        _ => shown(value),
    }
}

/// [`shown_faces`] backwards.
fn typed_faces(text: &str) -> Value {
    match typed(text) {
        Value::String(part) if part.contains(',') => {
            let names = part
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty());
            serde_json::json!({ "parts": names.collect::<Vec<_>>() })
        }
        Value::String(part) => serde_json::json!({ "part": part }),
        id @ Value::Number(_) => serde_json::json!({ "ids": [id] }),
        ids @ Value::Array(_) => serde_json::json!({ "ids": ids }),
        value => value,
    }
}

/// What a field is called on screen; the recipe's own word is its tooltip.
pub(super) fn field_name(name: &'static str) -> &'static str {
    match name {
        "size" => t!("modeling-field-size"),
        "radius" => t!("modeling-field-radius"),
        "height" => t!("modeling-field-height"),
        "top" => t!("modeling-field-top"),
        "sides" => t!("modeling-field-sides"),
        "detail" => t!("modeling-field-detail"),
        "profile" => t!("modeling-field-profile"),
        "points" => t!("modeling-field-points"),
        "sections" => t!("modeling-field-sections"),
        "path" => t!("modeling-field-path"),
        "depth" => t!("modeling-field-depth"),
        "length" => t!("modeling-field-length"),
        "width" => t!("modeling-field-width"),
        "thick" => t!("modeling-field-thick"),
        "base" => t!("modeling-field-base"),
        "belly" => t!("modeling-field-belly"),
        "bend" | "degrees" => t!("modeling-field-degrees"),
        "cuts" => t!("modeling-field-cuts"),
        "tip" => t!("modeling-field-tip"),
        "faces" => t!("modeling-field-faces"),
        "by" => t!("modeling-field-by"),
        "scale" => t!("modeling-field-scale"),
        "each" => t!("modeling-field-each"),
        "about" => t!("modeling-field-about"),
        "rounds" => t!("modeling-field-rounds"),
        "sharper_than" => t!("modeling-field-sharper"),
        "axis" => t!("modeling-field-axis"),
        "part" => t!("modeling-field-part"),
        "times" => t!("modeling-field-times"),
        "count" => t!("modeling-field-count"),
        "tool" => t!("modeling-field-tool"),
        "from" => t!("modeling-field-from"),
        "seed" => t!("modeling-field-seed"),
        "color" => t!("modeling-field-color"),
        "to" => t!("modeling-field-to"),
        "along" => t!("modeling-field-along"),
        "vary" => t!("modeling-field-vary"),
        "with" => t!("modeling-field-with"),
        "spacing" => t!("modeling-field-spacing"),
        "rows" => t!("modeling-field-rows"),
        "lift" => t!("modeling-field-lift"),
        "name" => t!("modeling-field-name"),
        "at" => t!("modeling-field-at"),
        "turn" => t!("modeling-field-turn"),
        "mirror" => t!("modeling-field-mirror"),
        "parent" => t!("modeling-field-parent"),
        "cut" => t!("modeling-field-cut"),
        other => other,
    }
}

/// One press of − or + on a number: one for a count, else about a tenth of
/// it, in round figures.
pub(super) fn nudged(value: &Value, up: bool) -> Option<Value> {
    let way = if up { 1.0 } else { -1.0 };
    if let Some(n) = value
        .as_i64()
        .filter(|n| *n >= 1 && value.is_i64() || value.is_u64())
    {
        return Some(serde_json::json!((n + way as i64).max(1)));
    }
    let n = value.as_f64()?;
    let tenth = (n.abs() * 0.1).max(0.01);
    let unit = 10f64.powf(tenth.log10().floor());
    let by = [1.0, 2.0, 5.0, 10.0]
        .map(|k| k * unit)
        .into_iter()
        .min_by(|a, b| (a - tenth).abs().total_cmp(&(b - tenth).abs()))?;
    let next = ((n / by).round() + way) * by;
    Some(serde_json::json!((next * 1000.0).round() / 1000.0))
}

impl Shell {
    pub(super) fn modeling_panel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let finish = self.modeling_finish(window, cx);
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
            .child(finish)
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
            let mut names = step.fields().to_vec();
            names.sort_by_key(|name| *name != "faces" && listing(json.get(*name)));
            self.modeling.fields = names
                .into_iter()
                .map(|name| {
                    let text = match name {
                        "faces" => shown_faces(json.get(name)),
                        _ => shown(json.get(name)),
                    };
                    self.modeling_field(at, name, text, window, cx)
                })
                .collect();
        }
        let takes_faces = json.get("faces").is_some() || step.fields().contains(&"faces");
        let bar = self.modeling_step_bar(at, &step, cx);
        let rows = self.modeling.fields.iter().map(|(name, input, _)| {
            let name = *name;
            let number = json.get(name).filter(|v| v.is_number()).cloned();
            let nudge = |id: &'static str, sign: &'static str, up: bool| {
                let next = number.as_ref().and_then(|v| nudged(v, up));
                next.map(|next| {
                    chrome::button((id, name.len()), sign, false)
                        .id(SharedString::from(format!("{id}-{name}")))
                        .on_click(cx.listener(move |shell, _, _, cx| {
                            shell.modeling_set(at, name, next.clone(), cx);
                        }))
                })
            };
            let (less, more) = (
                nudge("modeling-less", "−", false),
                nudge("modeling-more", "+", true),
            );
            h_flex()
                .gap(tokens::label_gap())
                .items_center()
                .child(
                    small(field_name(name).to_owned(), tokens::text_label())
                        .id(SharedString::from(format!("modeling-label-{name}")))
                        .w(px(LABEL))
                        .flex_none()
                        .truncate()
                        .tooltip(move |window, cx| crate::shell::tooltip::text(name, window, cx)),
                )
                .child(super::finish::boxed(input))
                .children(less)
                .children(more)
        });
        let rows: Vec<_> = rows.collect();
        let panel = v_flex()
            .id("modeling-settings")
            .flex_none()
            .max_h(relative(0.6))
            .overflow_y_scroll()
            .p(px(8.))
            .gap(px(5.))
            .border_t(px(1.))
            .border_color(tokens::border())
            .child(bar)
            .children(rows)
            .when(takes_faces && !self.modeling.faces.is_empty(), |this| {
                this.child(
                    chrome::button("modeling-use-faces", t!("modeling-use-faces"), false).on_click(
                        cx.listener(move |shell, _, _, cx| {
                            // Whole shapes by name, which outlives an edit
                            // that numbers the faces anew.
                            let value = match shell.modeling.pick {
                                super::Pick::Faces => {
                                    let ids = Vec::from_iter(&shell.modeling.faces);
                                    serde_json::json!({ "ids": ids })
                                }
                                _ => {
                                    let of =
                                        rbx_modeler::Select::shapes(shell.modeling.picked_parts());
                                    serde_json::to_value(of).unwrap_or_default()
                                }
                            };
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
                let text = input.read(cx).value();
                let value = match name {
                    "faces" => typed_faces(&text),
                    _ => typed(&text),
                };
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

pub(super) fn small(text: String, color: Rgba) -> Div {
    div()
        .text_size(tokens::text_sm())
        .text_color(color)
        .child(text)
}

#[cfg(test)]
mod tests {
    use super::{listing, shown_faces, typed_faces};
    use serde_json::json;

    #[test]
    fn faces_read_as_plain_words_and_back() {
        for (value, text) in [
            (json!({ "ids": [1, 3] }), "1, 3"),
            (json!({ "ids": [4] }), "4"),
            (json!({ "part": "lid" }), "lid"),
            (json!({ "parts": ["lid", "jaw"] }), "lid, jaw"),
            (json!({ "last": true }), r#"{"last":true}"#),
        ] {
            assert_eq!(shown_faces(Some(&value)), text);
            assert_eq!(typed_faces(text), value);
        }
        assert!(typed_faces(" ").is_null());
    }

    #[test]
    fn only_lists_of_points_go_below_the_plain_fields() {
        assert!(listing(Some(&json!([[0, 1, 2], [3, 4, 5]]))));
        for plain in [json!([1, 2, 3]), json!(8), json!("body")] {
            assert!(!listing(Some(&plain)));
        }
        assert!(!listing(None));
    }
}
