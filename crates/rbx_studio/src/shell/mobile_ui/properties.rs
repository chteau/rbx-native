//! Properties on touch: the selection's properties in groups, each with an
//! editor that needs no keyboard where it can. A switch for a bool, a
//! slider for a 0 to 1 value, a stepper for any other number (and a
//! sideways drag on the number for fine steps), a sheet for an enum or a
//! colour. Groups fold, and the last ones edited stay on top.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::properties::{group_by_category, EditKind, PropertyRow};
use crate::tokens;

use super::super::Shell;
use super::sheets::Sheet;
use super::walkthrough::{self, Spot};
use super::{icon, TARGET};

/// Properties that run from 0 to 1, which get a slider.
const UNIT: [&str; 4] = [
    "Transparency",
    "Reflectance",
    "LocalTransparencyModifier",
    "Friction",
];
/// Pixels of sideways drag per step of a number.
const DRAG_PER_STEP: f32 = 12.;

#[derive(Default)]
pub(super) struct PropertiesPane {
    folded: HashSet<String>,
    inputs: HashMap<String, Entity<InputState>>,
    subscriptions: Vec<Subscription>,
    /// A number being dragged sideways: its property and the drag so far.
    dragging: Option<(String, f32)>,
}

/// A 0 to 1 value's slider takes it; anything else that reads as a
/// number gets a stepper.
#[derive(Debug, PartialEq)]
pub(super) enum NumberEditor {
    Slider(f32),
    Stepper(f32),
}

pub(super) fn number_editor(name: &str, value: &str) -> Option<NumberEditor> {
    let number: f32 = value.trim().parse().ok()?;
    let unit = UNIT.contains(&name) || name.ends_with("Transparency");
    Some(if unit && (0. ..=1.).contains(&number) {
        NumberEditor::Slider(number)
    } else {
        NumberEditor::Stepper(number)
    })
}

/// One stepper tap: a whole unit, a tenth for small values.
pub(super) fn step_of(value: f32) -> f32 {
    if value.abs() < 1. && value.fract() != 0. {
        0.1
    } else {
        1.
    }
}

/// A number as Properties writes it back: no trailing zeros.
fn number_text(value: f32) -> String {
    let text = format!("{:.3}", value);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl Shell {
    pub(super) fn mobile_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.selected_all().is_empty() {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .p(px(24.))
                .child(icon(IconName::MousePointerClick, 32., tokens::text3()))
                .child(
                    div()
                        .text_size(px(14.))
                        .text_color(tokens::text3())
                        .child(t!("mobileui-properties-empty")),
                )
                .into_any_element();
        }
        let folder_color = self.selected().and_then(|r| self.folder_color(r));
        let rows = self
            .properties
            .rows_matching(&self.dom, self.selected_all(), "", folder_color);
        let groups = self.mobile.prefs().order_groups(group_by_category(rows));
        let pinned = self.mobile.prefs().pinned.clone();
        let spots = self.mobile.walk.spots();
        let mut list = Vec::new();
        for (group, rows) in groups {
            let folded = self.mobile.properties.folded.contains(&group);
            list.push(self.m_group_header(&group, folded, pinned.contains(&group), cx));
            if folded {
                continue;
            }
            for row in rows {
                let spot = (row.name == "Color").then_some(Spot::ColorRow);
                let element = self.m_property_row(&group, row, window, cx);
                list.push(
                    div()
                        .relative()
                        .child(element)
                        .children(spot.map(|spot| walkthrough::measure(&spots, spot)))
                        .into_any_element(),
                );
            }
        }
        v_flex()
            .id("m-properties")
            .size_full()
            .overflow_y_scroll()
            .pb(px(24.))
            .children(list)
            .into_any_element()
    }

    pub(super) fn mobile_note_group(&mut self, group: &str) {
        self.mobile.prefs().note_group(group);
        self.mobile.save();
    }

    fn m_group_header(
        &mut self,
        group: &str,
        folded: bool,
        pinned: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = group.to_owned();
        h_flex()
            .id(SharedString::from(format!("m-group-{group}")))
            .h(px(TARGET))
            .px(px(16.))
            .gap(px(8.))
            .items_center()
            .bg(tokens::chrome())
            .border_b_1()
            .border_color(tokens::border())
            .active(|this| this.bg(tokens::hover()))
            .child(icon(
                if folded {
                    IconName::ChevronRight
                } else {
                    IconName::ChevronDown
                },
                16.,
                tokens::text3(),
            ))
            .child(
                div()
                    .flex_1()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tokens::text2())
                    .child(group.to_owned()),
            )
            .when(pinned, |this| {
                this.child(icon(IconName::Clock, 14., tokens::text3()))
            })
            .on_click(cx.listener(move |shell, _, _, cx| {
                let folded = &mut shell.mobile.properties.folded;
                if !folded.remove(&name) {
                    folded.insert(name.clone());
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn m_property_row(
        &mut self,
        group: &str,
        row: PropertyRow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editor = if row.mixed {
            div()
                .text_color(tokens::text3())
                .child(t!("mobileui-mixed"))
                .into_any_element()
        } else {
            self.m_row_editor(group, &row, window, cx)
        };
        let wide = match &row.edit {
            Some(EditKind::Text(text)) => number_editor(&row.name, text).is_none(),
            None => number_editor(&row.name, &row.value).is_none(),
            _ => false,
        };
        h_flex()
            .min_h(px(TARGET + 4.))
            .px(px(16.))
            .py(px(4.))
            .gap(px(12.))
            .items_center()
            .border_b_1()
            .border_color(tokens::border())
            .child(
                div()
                    .w(if wide { px(110.) } else { px(130.) })
                    .flex_none()
                    .truncate()
                    .text_size(px(14.))
                    .text_color(tokens::text2())
                    .child(row.label().to_owned()),
            )
            .child(h_flex().flex_1().min_w_0().justify_end().child(editor))
            .into_any_element()
    }

    fn m_row_editor(
        &mut self,
        group: &str,
        row: &PropertyRow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = row.name.clone();
        let group = group.to_owned();
        match &row.edit {
            Some(EditKind::Bool(on)) => {
                let on = *on;
                div()
                    .id(SharedString::from(format!("m-bool-{name}")))
                    .h(px(TARGET))
                    .flex()
                    .items_center()
                    .child(super::sheets_switch(on))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.commit_row(&name, if on { "false" } else { "true" }, cx);
                        shell.mobile_note_group(&group);
                        cx.notify();
                    }))
                    .into_any_element()
            }
            Some(EditKind::Color { r, g, b }) => {
                let fill = rgb(u32::from(*r) << 16 | u32::from(*g) << 8 | u32::from(*b));
                h_flex()
                    .id(SharedString::from(format!("m-color-{name}")))
                    .h(px(TARGET))
                    .gap(px(10.))
                    .items_center()
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(tokens::text3())
                            .child(format!("{r}, {g}, {b}")),
                    )
                    .child(
                        div()
                            .size(px(32.))
                            .rounded(tokens::radius_container())
                            .border_1()
                            .border_color(tokens::border2())
                            .bg(fill),
                    )
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.mobile_note_group(&group);
                        shell.m_open_sheet(Sheet::Color(name.clone()), cx);
                    }))
                    .into_any_element()
            }
            Some(EditKind::Enum { current, items }) => {
                let (current, items) = (current.clone(), items.clone());
                h_flex()
                    .id(SharedString::from(format!("m-enum-{name}")))
                    .h(px(TARGET))
                    .px(px(12.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(tokens::radius_container())
                    .bg(tokens::field_select())
                    .active(|this| this.bg(tokens::hover()))
                    .child(div().truncate().text_size(px(14.)).child(current.clone()))
                    .child(icon(IconName::ChevronsUpDown, 14., tokens::text3()))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.m_open_sheet(
                            Sheet::Enum {
                                name: name.clone(),
                                group: group.clone(),
                                items: items.clone(),
                                current: current.clone(),
                            },
                            cx,
                        )
                    }))
                    .into_any_element()
            }
            Some(EditKind::Text(text)) => match number_editor(&row.name, text) {
                Some(NumberEditor::Slider(value)) => self.m_slider(name, group, value, cx),
                Some(NumberEditor::Stepper(value)) => self.m_stepper(name, group, value, cx),
                None => self.m_text_editor(name, group, text, window, cx),
            },
            None => match number_editor(&row.name, &row.value) {
                Some(NumberEditor::Slider(value)) => self.m_slider(name, group, value, cx),
                Some(NumberEditor::Stepper(value)) => self.m_stepper(name, group, value, cx),
                None => div()
                    .truncate()
                    .text_size(px(14.))
                    .text_color(tokens::text3())
                    .child(unquoted(&row.value).to_owned())
                    .into_any_element(),
            },
            Some(EditKind::Fields { fields, values }) => {
                let fields: Vec<_> = fields.iter().map(|field| field.label).collect();
                self.m_fields(name, group, &fields, values, cx)
            }
            // Everything else reads as its text; the desktop's editors cover
            // those (sequences, flags, references).
            Some(_) => div()
                .truncate()
                .text_size(px(14.))
                .text_color(tokens::text3())
                .child(row.value.clone())
                .into_any_element(),
        }
    }

    fn m_slider(
        &mut self,
        name: String,
        group: String,
        value: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bounds: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
        let measured = bounds.clone();
        let (pressed, scrolled) = (name.clone(), name.clone());
        let (group_pressed, group_scrolled) = (group.clone(), group);
        h_flex()
            .gap(px(10.))
            .items_center()
            .child(
                div()
                    .id(SharedString::from(format!("m-slider-{name}")))
                    .w(px(140.))
                    .h(px(TARGET))
                    .relative()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .h(px(6.))
                            .rounded_full()
                            .bg(tokens::track())
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(value))
                                    .rounded_full()
                                    .bg(tokens::check_on()),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(relative(value))
                            .ml(px(-12.))
                            .size(px(24.))
                            .rounded_full()
                            .bg(tokens::knob())
                            .shadow(tokens::elevation()),
                    )
                    .child(super::measure_into(measured))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                            let Some(track) = bounds.get() else {
                                return;
                            };
                            let at = f32::from(event.position.x - track.left())
                                / f32::from(track.size.width);
                            shell.commit_row(&pressed, &number_text(at.clamp(0., 1.)), cx);
                            shell.mobile_note_group(&group_pressed);
                        }),
                    )
                    .on_scroll_wheel(cx.listener(move |shell, event: &ScrollWheelEvent, _, cx| {
                        let dx = f32::from(event.delta.pixel_delta(px(1.)).x);
                        if dx.abs() < f32::EPSILON {
                            return;
                        }
                        cx.stop_propagation();
                        let next = (value + dx / 140.).clamp(0., 1.);
                        let first = event.touch_phase == TouchPhase::Started;
                        shell.commit_row_step(&scrolled, &number_text(next), first, cx);
                        shell.mobile_note_group(&group_scrolled);
                    })),
            )
            .child(
                div()
                    .w(px(40.))
                    .text_size(px(13.))
                    .text_color(tokens::text2())
                    .child(number_text(value)),
            )
            .into_any_element()
    }

    /// − value +, and a sideways drag on the value for fine changes.
    fn m_stepper(
        &mut self,
        name: String,
        group: String,
        value: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let step = step_of(value);
        let button = |id: String, glyph: IconName, delta: f32, cx: &mut Context<Self>| {
            let (name, group) = (name.clone(), group.clone());
            div()
                .id(SharedString::from(id))
                .size(px(TARGET))
                .flex()
                .items_center()
                .justify_center()
                .rounded(tokens::radius_container())
                .active(|this| this.bg(tokens::hover()))
                .child(icon(glyph, 18., tokens::text()))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.commit_row(&name, &number_text(value + delta), cx);
                    shell.mobile_note_group(&group);
                }))
        };
        let dragged = name.clone();
        h_flex()
            .items_center()
            .rounded(tokens::radius_container())
            .bg(tokens::field_select())
            .child(button(format!("m-dec-{name}"), IconName::Minus, -step, cx))
            .child(
                div()
                    .id(SharedString::from(format!("m-num-{name}")))
                    .min_w(px(56.))
                    .h(px(TARGET))
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(tokens::font_mono())
                    .text_size(px(14.))
                    .child(number_text(value))
                    .on_scroll_wheel(cx.listener(move |shell, event: &ScrollWheelEvent, _, cx| {
                        let dx = f32::from(event.delta.pixel_delta(px(1.)).x);
                        if dx.abs() < f32::EPSILON && event.touch_phase == TouchPhase::Moved {
                            return;
                        }
                        cx.stop_propagation();
                        let first = event.touch_phase == TouchPhase::Started;
                        let travelled = match &mut shell.mobile.properties.dragging {
                            Some((property, so_far)) if *property == dragged && !first => {
                                *so_far += dx;
                                *so_far
                            }
                            _ => {
                                shell.mobile.properties.dragging = Some((dragged.clone(), dx));
                                dx
                            }
                        };
                        if matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                            shell.mobile.properties.dragging = None;
                        }
                        let steps = (travelled / DRAG_PER_STEP).trunc();
                        if steps != 0. {
                            if let Some((_, so_far)) = &mut shell.mobile.properties.dragging {
                                *so_far -= steps * DRAG_PER_STEP;
                            }
                            shell.commit_row_step(
                                &dragged,
                                &number_text(value + steps * step / 10.),
                                first,
                                cx,
                            );
                        }
                    })),
            )
            .child(button(format!("m-inc-{name}"), IconName::Plus, step, cx))
            .into_any_element()
    }

    /// A Vector3 and the like: one stepper per field, stacked.
    fn m_fields(
        &mut self,
        name: String,
        group: String,
        labels: &[&'static str],
        values: &[String],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        v_flex()
            .gap(px(4.))
            .children(labels.iter().enumerate().map(|(index, label)| {
                let value: f32 = values
                    .get(index)
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0.);
                let step = step_of(value);
                let commit = {
                    let (name, group, values) = (name.clone(), group.clone(), values.to_vec());
                    move |delta: f32| {
                        let (name, group, values) = (name.clone(), group.clone(), values.clone());
                        move |shell: &mut Shell,
                              _: &ClickEvent,
                              _: &mut Window,
                              cx: &mut Context<Shell>| {
                            let mut values = values.clone();
                            if let Some(slot) = values.get_mut(index) {
                                *slot = number_text(value + delta);
                            }
                            shell.commit_row(&name, &values.join(", "), cx);
                            shell.mobile_note_group(&group);
                        }
                    }
                };
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .child(
                        div()
                            .w(px(16.))
                            .text_size(px(12.))
                            .text_color(tokens::text3())
                            .child(*label),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .rounded(tokens::radius_container())
                            .bg(tokens::field_select())
                            .child(
                                small_step(format!("m-f-{name}-{index}-dec"), IconName::Minus)
                                    .on_click(cx.listener(commit(-step))),
                            )
                            .child(
                                div()
                                    .min_w(px(52.))
                                    .text_center()
                                    .font_family(tokens::font_mono())
                                    .text_size(px(13.))
                                    .child(number_text(value)),
                            )
                            .child(
                                small_step(format!("m-f-{name}-{index}-inc"), IconName::Plus)
                                    .on_click(cx.listener(commit(step))),
                            ),
                    )
            }))
            .into_any_element()
    }

    /// Text that has to be typed (a name): a field, committed on Enter or
    /// when it loses focus.
    fn m_text_editor(
        &mut self,
        name: String,
        group: String,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let input = match self.mobile.properties.inputs.get(&name) {
            Some(input) => input.clone(),
            None => {
                let input =
                    cx.new(|cx| InputState::new(window, cx).default_value(value.to_owned()));
                let (property, group) = (name.clone(), group.clone());
                let subscription =
                    cx.subscribe(&input, move |shell, input, event: &InputEvent, cx| {
                        if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                            let text = input.read(cx).value().to_string();
                            shell.commit_row(&property, &text, cx);
                            shell.mobile_note_group(&group);
                        }
                    });
                self.mobile.properties.subscriptions.push(subscription);
                self.mobile
                    .properties
                    .inputs
                    .insert(name.clone(), input.clone());
                input
            }
        };
        if !input.read(cx).focus_handle(cx).is_focused(window) && input.read(cx).value() != value {
            let value = value.to_owned();
            input.update(cx, |state, cx| state.set_value(value, window, cx));
        }
        Input::new(&input).h(px(44.)).w(px(180.)).into_any_element()
    }
}

/// A string value as it reads, without the quotes Properties shows.
fn unquoted(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(value)
}

fn small_step(id: String, glyph: IconName) -> Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .size(px(40.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::radius_container())
        .active(|this| this.bg(tokens::hover()))
        .child(icon(glyph, 16., tokens::text()))
}

#[cfg(test)]
mod tests {
    use super::{number_editor, number_text, step_of, NumberEditor};

    #[test]
    fn unit_values_slide_and_other_numbers_step() {
        assert_eq!(
            number_editor("Transparency", "0.5"),
            Some(NumberEditor::Slider(0.5))
        );
        assert_eq!(
            number_editor("BackgroundTransparency", "1"),
            Some(NumberEditor::Slider(1.))
        );
        assert_eq!(
            number_editor("Reflectance", "3"),
            Some(NumberEditor::Stepper(3.))
        );
        assert_eq!(
            number_editor("Health", "100"),
            Some(NumberEditor::Stepper(100.))
        );
        assert_eq!(number_editor("Name", "Part"), None);
        assert_eq!(step_of(0.25), 0.1);
        assert_eq!(step_of(4.), 1.);
        assert_eq!(number_text(0.5), "0.5");
        assert_eq!(number_text(2.), "2");
    }
}
