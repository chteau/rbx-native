//! The picked layer's settings, one row each from the kind's own table, or
//! the effect's when no layer is picked, in everyday words ("Per second" for
//! `rate`): what each does and its name in the recipe is in its tooltip. A
//! value that changes over the layer is a list of steps under its name.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex, Icon, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::labels;
use super::rows::{rows, Control, Group, Row};
use super::timeline::kind_icon;
use super::{kind_name, Shell, ToastKind};
use crate::shell::chrome;
use crate::tokens;

const WIDTH: f32 = 340.0;
const LABEL: f32 = 118.0;
/// Fields of the effect itself hang under no layer.
const EFFECT: usize = usize::MAX;

impl Shell {
    pub(super) fn vfx_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.vfx.editor.selected;
        if self.vfx.fields_of != selected {
            self.vfx.fields_of = selected;
            self.vfx.forget_fields();
        }
        let layer = self.vfx.editor.layer();
        let picked = layer.map(|l| (l.kind, l.name.clone(), rows(l)));
        let (title, body) = match (selected, picked) {
            (Some(at), Some((kind, name, rows))) => {
                let title = h_flex()
                    .gap(px(6.))
                    .items_center()
                    .child(
                        Icon::new(kind_icon(kind))
                            .size(px(14.))
                            .text_color(tokens::text_muted()),
                    )
                    .child(div().truncate().child(name))
                    .child(
                        div()
                            .flex_none()
                            .text_size(tokens::text_sm())
                            .text_color(tokens::text_muted())
                            .child(kind_name(kind)),
                    );
                (title, self.vfx_layer_rows(at, rows, window, cx))
            }
            _ => (
                h_flex().child(t!("vfx-effect")),
                self.vfx_effect_rows(window, cx),
            ),
        };
        v_flex()
            .id("vfx-panel")
            .flex_none()
            .w(px(WIDTH))
            .h_full()
            .overflow_y_scroll()
            .p(px(10.))
            .gap(px(5.))
            .bg(tokens::dock())
            .border_l(px(1.))
            .border_color(tokens::border())
            .child(
                title
                    .text_size(tokens::text_md())
                    .text_color(tokens::text_strong()),
            )
            .children(body)
            .into_any_element()
    }

    /// The rows under their three titles, those nobody needs at first only
    /// once asked for.
    fn vfx_layer_rows(
        &mut self,
        at: usize,
        rows: Vec<Row>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let more = self.vfx.more;
        let mut body = Vec::new();
        let mut n = 0;
        for (group, title) in [
            (Group::Timing, t!("vfx-group-timing")),
            (Group::Look, t!("vfx-group-look")),
            (Group::Movement, t!("vfx-group-movement")),
        ] {
            let mut shown = rows
                .iter()
                .filter(|row| row.group == group && (more || !row.extra))
                .peekable();
            if shown.peek().is_none() {
                continue;
            }
            body.push(heading(title));
            for row in shown {
                n += 1;
                body.push(self.vfx_row(at, n, row.clone(), window, cx));
            }
        }
        let label = if more { t!("vfx-less") } else { t!("vfx-more") };
        body.push(
            div()
                .pt(px(8.))
                .child(
                    chrome::button("vfx-more", label, false).on_click(cx.listener(
                        |shell, _, _, cx| {
                            shell.vfx.more = !shell.vfx.more;
                            cx.notify();
                        },
                    )),
                )
                .into_any_element(),
        );
        body
    }

    fn vfx_effect_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let effect = &self.vfx.editor.effect;
        let looped = effect.looped;
        let texts = [
            ("name", effect.name.clone()),
            (
                "length",
                format!("{}", (effect.length * 1000.0).round() / 1000.0),
            ),
        ];
        let mut rows: Vec<AnyElement> = texts
            .into_iter()
            .enumerate()
            .map(|(n, (key, text))| {
                let field = self.vfx_field(EFFECT, vec![key.to_owned()], false, text, window, cx);
                line(n, labels::field(key), String::new(), field)
            })
            .collect();
        let toggle = chips(vec![chip("vfx-looped", t!("vfx-on"), looped).on_click(
            cx.listener(|shell, _, _, cx| {
                shell.vfx_edit(cx, |editor| {
                    editor.mark();
                    editor.effect.looped = !editor.effect.looped;
                    true
                });
            }),
        )]);
        rows.push(line(2, labels::field("looped"), String::new(), toggle));
        rows.push(
            div()
                .pt(px(8.))
                .text_size(tokens::text_sm())
                .text_color(tokens::text_muted())
                .child(t!("vfx-effect-hint"))
                .into_any_element(),
        );
        rows
    }

    fn vfx_row(
        &mut self,
        at: usize,
        n: usize,
        row: Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Row {
            path,
            key,
            help,
            control,
            changes,
            ..
        } = row;
        if let Control::Key {
            n: step,
            color,
            timed,
            eased,
        } = control
        {
            let key = (step, color, timed, eased);
            return self.vfx_key(at, n, &path, key, window, cx);
        }
        let now = self.vfx.editor.text(at, &path);
        let label = match (control, path.as_slice()) {
            (Control::Add, _) => t!("vfx-other").to_owned(),
            (Control::Choice(_), [first, last]) if first == "path" && last == "type" => {
                labels::field("path")
            }
            _ => labels::field(&key),
        };
        let help = match help.is_empty() {
            true => String::new(),
            false => format!("{}: {help}", path.join(".")),
        };
        let toggle = changes.map(|on| self.vfx_animate_button(at, n, &path, on, cx));
        let field = match control {
            Control::Text => self.vfx_field(at, path, false, now, window, cx),
            Control::Color => self.vfx_color(at, path, now, window, cx),
            Control::Add => self.vfx_field(at, path, true, String::new(), window, cx),
            Control::Keys | Control::Key { .. } => div().flex_1().into_any_element(),
            Control::Flag => {
                let on = now == "true";
                let text = if on { "" } else { "true" };
                chips(vec![chip(("vfx-flag", n), t!("vfx-on"), on).on_click(
                    cx.listener(move |shell, _, _, cx| {
                        shell.vfx_commit(at, &path, false, text, cx)
                    }),
                )])
            }
            Control::Choice(of) => chips(
                of.iter()
                    .enumerate()
                    .map(|(i, &choice)| {
                        let on = now == choice;
                        let path = path.clone();
                        // A second click takes the choice back.
                        let text = if on { "" } else { choice };
                        chip(("vfx-choice", n * 100 + i), labels::choice(choice), on).on_click(
                            cx.listener(move |shell, _, _, cx| {
                                shell.vfx_commit(at, &path, false, text, cx)
                            }),
                        )
                    })
                    .collect(),
            ),
        };
        let field = h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(2.))
            .child(field)
            .children(toggle)
            .into_any_element();
        line(n, label, help, field)
    }

    /// The text field for `path`, made the first time its row shows, holding
    /// `text` unless somebody is typing in it.
    pub(super) fn vfx_field(
        &mut self,
        at: usize,
        path: Vec<String>,
        add: bool,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = (at, path.clone());
        if !self.vfx.fields.contains_key(&key) {
            let input = cx.new(|cx| {
                let state = InputState::new(window, cx);
                match add {
                    true => state.placeholder(t!("vfx-add-property-form")),
                    false => state.placeholder(t!("vfx-usual")),
                }
            });
            let commit = cx.subscribe(&input, move |shell, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    let text = input.read(cx).value().to_string();
                    shell.vfx_commit(at, &path, add, &text, cx);
                }
            });
            self.vfx.fields.insert(key.clone(), (input, commit));
        }
        let input = self.vfx.fields[&key].0.clone();
        let typing = input.focus_handle(cx).is_focused(window);
        if !typing && input.read(cx).value().as_ref() != text {
            input.update(cx, |state, cx| state.set_value(text, window, cx));
        }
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
                Input::new(&input)
                    .appearance(false)
                    .with_size(tokens::field_size())
                    .h_full(),
            )
            .into_any_element()
    }

    pub(super) fn vfx_commit(
        &mut self,
        at: usize,
        path: &[String],
        add: bool,
        text: &str,
        cx: &mut Context<Self>,
    ) {
        let editor = &mut self.vfx.editor;
        let before = editor.effect.clone();
        let outcome = match (at, add) {
            (EFFECT, _) => {
                let mut recipe = editor.effect.to_json();
                let key = path.first().map_or("", String::as_str);
                recipe[key] = match key {
                    "length" => text
                        .trim()
                        .parse::<f64>()
                        .map_or_else(|_| text.into(), Into::into),
                    _ => text.trim().into(),
                };
                rbx_vfx::Effect::read(&recipe)
                    .map(|read| {
                        editor.replace(read.effect);
                        read.notes
                    })
                    .map_err(|errors| errors.join("\n"))
            }
            // Leaving the empty "add" field adds nothing.
            (_, true) if text.trim().is_empty() => return,
            (_, true) => editor.add_property(at, path, text),
            (_, false) => editor.set(at, path, text),
        };
        let changed = editor.effect != before;
        self.vfx_told(outcome, changed, cx);
    }

    /// What an edit had to say, and the preview filmed again if it did
    /// something.
    pub(super) fn vfx_told(
        &mut self,
        outcome: Result<Vec<String>, String>,
        changed: bool,
        cx: &mut Context<Self>,
    ) {
        if changed {
            self.vfx.touched();
        }
        match outcome {
            Ok(notes) if notes.is_empty() => {}
            Ok(notes) => self.vfx.say(ToastKind::Warning, notes.join("\n")),
            Err(err) => self.vfx.say(ToastKind::Warning, err),
        }
        cx.notify();
    }
}

fn heading(title: &'static str) -> AnyElement {
    div()
        .pt(px(8.))
        .pb(px(1.))
        .text_size(tokens::text_sm())
        .text_color(tokens::text_muted())
        .child(title)
        .into_any_element()
}

fn line(n: usize, label: String, help: String, field: AnyElement) -> AnyElement {
    h_flex()
        .id(("vfx-row", n))
        .gap(tokens::label_gap())
        .items_start()
        .child(
            div()
                .id(("vfx-label", n))
                .w(px(LABEL))
                .flex_none()
                .pt(px(4.))
                .truncate()
                .text_size(tokens::text_sm())
                .text_color(tokens::text_label())
                .child(label)
                .when(!help.is_empty(), |this| {
                    let help = SharedString::from(help);
                    this.tooltip(move |window, cx| {
                        crate::shell::tooltip::text(help.clone(), window, cx)
                    })
                }),
        )
        .child(field)
        .into_any_element()
}

pub(super) fn chip(id: impl Into<ElementId>, text: &'static str, on: bool) -> Stateful<Div> {
    chrome::button(id, text, on)
}

fn chips(of: Vec<Stateful<Div>>) -> AnyElement {
    h_flex()
        .flex_1()
        .min_w_0()
        .flex_wrap()
        .gap(px(3.))
        .children(of)
        .into_any_element()
}
