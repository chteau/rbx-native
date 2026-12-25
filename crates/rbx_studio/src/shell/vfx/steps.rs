//! The parts of a row that are more than a text field: a value's steps over
//! the layer, the button that makes them, and a colour's picker.

use gpui_kit::assets::IconName;
use gpui_kit::component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_kit::component::{h_flex, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::panel::chip;
use super::{labels, Shell};
use crate::shell::chrome;
use crate::shell::edit::{hsla_to_rgb, rgb_to_hsla};
use crate::tokens;

/// A step's time, "100%".
const WHEN: f32 = 66.0;

/// A colour's picker, the colour it was made with and what listens to it.
pub(super) struct Picker {
    state: Entity<ColorPickerState>,
    shows: String,
    _changes: Subscription,
}

impl Shell {
    /// Turns one value into steps over the layer, and back.
    pub(super) fn vfx_animate_button(
        &self,
        at: usize,
        n: usize,
        path: &[String],
        on: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let path = path.to_vec();
        let label = if on {
            t!("vfx-hold")
        } else {
            t!("vfx-animate")
        };
        chrome::icon_button(("vfx-animate", n), IconName::Spline, label)
            .when(on, |this| this.bg(tokens::accent_soft()))
            .on_click(cx.listener(move |shell, _, _, cx| {
                let outcome = shell.vfx.editor.animate(at, &path);
                shell.vfx.forget_fields();
                shell.vfx_told(outcome, true, cx);
            }))
            .into_any_element()
    }

    /// One step of a value that changes: when, what, and how it gets there.
    pub(super) fn vfx_key(
        &mut self,
        at: usize,
        n: usize,
        path: &[String],
        (step, color, timed, eased): (usize, bool, bool, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let of = |keys: &[&str]| -> Vec<String> {
            let step = step.to_string();
            let mut path = path.to_vec();
            path.push(step);
            path.extend(keys.iter().map(|&k| k.to_owned()));
            path
        };
        let mut row = h_flex()
            .id(("vfx-key", n))
            .pl(px(14.))
            .gap(px(3.))
            .items_center();
        if timed {
            let when = of(&["0"]);
            let now = self.vfx.editor.text(at, &when);
            let field = self.vfx_field(at, when, false, now, window, cx);
            row = row.child(h_flex().flex_none().w(px(WHEN)).child(field));
        }
        let value = if timed { of(&["1"]) } else { of(&[]) };
        let now = self.vfx.editor.text(at, &value);
        row = row.child(match color {
            true => self.vfx_color(at, value, now, window, cx),
            false => self.vfx_field(at, value, false, now, window, cx),
        });
        // Nothing comes before the first step to ease from.
        if eased && timed {
            let path = of(&["2"]);
            let eases = rbx_vfx::schema::EASES;
            let now = self.vfx.editor.text(at, &path);
            let which = eases.iter().position(|e| *e == now).unwrap_or(0);
            let next = eases[(which + 1) % eases.len()];
            let chip = chip(("vfx-ease", n), labels::choice(eases[which]), false)
                .w(px(76.))
                .when(step == 0, |this| this.invisible())
                .tooltip(|window, cx| crate::shell::tooltip::text(t!("vfx-key-ease"), window, cx))
                .on_click(
                    cx.listener(move |shell, _, _, cx| {
                        shell.vfx_commit(at, &path, false, next, cx)
                    }),
                );
            row = row.child(chip);
        }
        let (add, drop) = (path.to_vec(), path.to_vec());
        row.child(
            chrome::icon_button(("vfx-key-add", n), IconName::Plus, t!("vfx-key-add")).on_click(
                cx.listener(move |shell, _, _, cx| {
                    let outcome = shell.vfx.editor.add_key(at, &add, step);
                    shell.vfx.forget_fields();
                    shell.vfx_told(outcome, true, cx);
                }),
            ),
        )
        .child(
            chrome::icon_button(("vfx-key-remove", n), IconName::X, t!("vfx-key-remove")).on_click(
                cx.listener(move |shell, _, _, cx| {
                    let outcome = shell.vfx.editor.drop_key(at, &drop, step);
                    shell.vfx.forget_fields();
                    shell.vfx_told(outcome, true, cx);
                }),
            ),
        )
        .into_any_element()
    }

    /// A swatch that opens the colour picker, and the colour as text.
    pub(super) fn vfx_color(
        &mut self,
        at: usize,
        path: Vec<String>,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = (at, path.clone());
        let held = self.vfx.pickers.get(&key);
        if held.is_none_or(|picker| picker.shows != text) {
            let bytes = |at: usize| u8::from_str_radix(text.get(at..at + 2)?, 16).ok();
            let color = match (bytes(1), bytes(3), bytes(5)) {
                (Some(r), Some(g), Some(b)) => rgb_to_hsla(r, g, b),
                _ => rgb_to_hsla(255, 255, 255),
            };
            let state = cx.new(|cx| ColorPickerState::new(window, cx).default_value(color));
            let (of, slid) = (key.clone(), path.clone());
            let changes = cx.subscribe(&state, move |shell, _, event: &ColorPickerEvent, cx| {
                let ColorPickerEvent::Change(Some(color)) = event else {
                    return;
                };
                let (r, g, b) = hsla_to_rgb(*color);
                let text = format!("#{r:02x}{g:02x}{b:02x}");
                // It shows this already; another is only made for a colour
                // that came from elsewhere.
                if let Some(picker) = shell.vfx.pickers.get_mut(&of) {
                    picker.shows = text.clone();
                }
                let outcome = shell.vfx.editor.slide(at, &slid, &text);
                shell.vfx_told(outcome, true, cx);
            });
            let picker = Picker {
                state,
                shows: text.clone(),
                _changes: changes,
            };
            self.vfx.pickers.insert(key.clone(), picker);
        }
        let state = self.vfx.pickers[&key].state.clone();
        h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(4.))
            .child(
                div().flex_none().child(
                    ColorPicker::new(&state)
                        .featured_colors(Vec::new())
                        .with_size(tokens::field_size()),
                ),
            )
            .child(self.vfx_field(at, path, false, text, window, cx))
            .into_any_element()
    }
}
