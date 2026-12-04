//! Customize Toolbars: every toolbar down the left; the picked one's name,
//! place and buttons (in order, each movable and removable) on the right,
//! over a search of every palette command to add. Studio's Quick Access
//! Toolbar is customised from a list of its commands with a tick against
//! each one it holds, and a held command here reads the same way.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::layout::BarPlace;
use super::super::palette::{filter_commands, Command};
use super::super::{tooltip, Shell};
use super::{commands, strip};
use crate::launcher::ui::{self, Weight};
use crate::tokens;

/// How many search results are listed; the search narrows the rest.
const SHOWN: usize = 60;

pub(in crate::shell) struct ToolbarEditor {
    selected: Option<String>,
    search: Entity<InputState>,
    name: Entity<InputState>,
    delete_armed: bool,
    lang: usize,
}

impl Shell {
    /// Asks for the editor, on `toolbar` or the first one; the next render
    /// opens it, since the menu bar's handlers have no `Window`.
    pub(crate) fn open_toolbar_editor(&mut self, toolbar: Option<String>, cx: &mut Context<Self>) {
        self.bars_ui.requested = Some(toolbar);
        cx.notify();
    }

    pub(in crate::shell) fn realize_toolbar_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(editor) = self.bars_ui.editor.as_mut() {
            if crate::i18n::changed(&mut editor.lang) {
                editor.search.update(cx, |state, cx| {
                    state.set_placeholder(t!("bars-editor-search-placeholder"), window, cx)
                });
            }
        }
        let Some(toolbar) = self.bars_ui.requested.take() else {
            return;
        };
        let selected =
            toolbar.or_else(|| self.layout.bars().toolbars.first().map(|t| t.name.clone()));
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("bars-editor-search-placeholder"))
        });
        cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        })
        .detach();
        let name = cx.new(|cx| {
            InputState::new(window, cx).default_value(selected.clone().unwrap_or_default())
        });
        cx.subscribe(&name, |shell, _, event: &InputEvent, cx| {
            if let InputEvent::PressEnter { .. } | InputEvent::Blur = event {
                shell.commit_toolbar_name(cx);
            }
        })
        .detach();
        search.update(cx, |state, cx| state.focus(window, cx));
        self.bars_ui.editor = Some(ToolbarEditor {
            selected,
            search,
            name,
            delete_armed: false,
            lang: crate::i18n::generation(),
        });
        cx.notify();
    }

    /// Escape's half; returns whether it was open.
    pub(in crate::shell) fn close_toolbar_editor(&mut self, cx: &mut Context<Self>) -> bool {
        if self.bars_ui.editor.is_none() {
            return false;
        }
        self.commit_toolbar_name(cx);
        self.bars_ui.editor = None;
        true
    }

    fn select_toolbar(
        &mut self,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_toolbar_name(cx);
        let Some(editor) = self.bars_ui.editor.as_mut() else {
            return;
        };
        editor.delete_armed = false;
        editor.name.update(cx, |state, cx| {
            state.set_value(name.clone().unwrap_or_default(), window, cx)
        });
        editor.selected = name;
        cx.notify();
    }

    /// The name field's text, as the picked toolbar's name. A blank name or
    /// one another toolbar has is put back.
    fn commit_toolbar_name(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.bars_ui.editor.as_mut() else {
            return;
        };
        let Some(from) = editor.selected.clone() else {
            return;
        };
        let typed = editor.name.read(cx).value().trim().to_owned();
        if self.layout.bars_mut().rename(&from, &typed) {
            editor.selected = Some(typed);
            self.save_settings();
            cx.notify();
        }
    }

    /// Changes the picked toolbar and saves.
    fn edit_toolbar(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut super::super::layout::Bars, &str),
    ) {
        let Some(name) = self
            .bars_ui
            .editor
            .as_ref()
            .and_then(|e| e.selected.clone())
        else {
            return;
        };
        edit(self.layout.bars_mut(), &name);
        self.save_settings();
        cx.notify();
    }

    pub(in crate::shell) fn toolbar_editor_overlay(
        &self,
        registry: &[Command],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let editor = self.bars_ui.editor.as_ref()?;
        let list = v_flex()
            .w(px(190.))
            .flex_none()
            .gap(px(2.))
            .children(self.layout.bars().toolbars.iter().map(|toolbar| {
                let name = toolbar.name.clone();
                let picked = editor.selected.as_deref() == Some(name.as_str());
                h_flex()
                    .id(SharedString::from(format!("toolbar-pick-{name}")))
                    .h(px(28.))
                    .px(px(8.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(tokens::radius())
                    .cursor_pointer()
                    .text_size(tokens::text_sm())
                    .map(|this| match picked {
                        true => this.bg(tokens::selection()).text_color(tokens::text_full()),
                        false => this
                            .text_color(tokens::text_label())
                            .hover(|this| tokens::hover_fx(this).bg(tokens::hover())),
                    })
                    .child(Icon::new(IconName::PanelTop).size(px(12.)))
                    .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(tokens::text_muted())
                            .child(format!("{}", toolbar.commands.len())),
                    )
                    .on_click(cx.listener(move |shell, _, window, cx| {
                        shell.select_toolbar(Some(name.clone()), window, cx);
                    }))
            }))
            .child(
                ui::icon_button(
                    "toolbar-new",
                    "plus",
                    t!("bars-new-toolbar"),
                    Weight::Secondary,
                    true,
                )
                .mt(px(6.))
                .on_click(cx.listener(|shell, _, window, cx| {
                    let name = shell.layout.bars_mut().create();
                    shell.save_settings();
                    shell.select_toolbar(Some(name), window, cx);
                })),
            );
        let detail = match editor
            .selected
            .as_deref()
            .and_then(|name| self.layout.bars().toolbar(name))
        {
            Some(toolbar) => self.toolbar_detail(editor, toolbar, registry, cx),
            None => ui::text(12.5, 19.)
                .text_color(tokens::text2())
                .child(t!("bars-editor-empty"))
                .into_any_element(),
        };
        let body = h_flex()
            .items_start()
            .gap(px(16.))
            .px(px(20.))
            .pt(px(14.))
            .child(list)
            .child(div().w(px(1.)).h(px(420.)).bg(tokens::border()))
            .child(v_flex().flex_1().min_w_0().child(detail))
            .into_any_element();
        Some(
            ui::dialog(
                760.,
                ui::dialog_glyph("panel-top", ui::accent(), tokens::accent_soft()),
                t!("bars-editor-title"),
                t!("bars-editor-subtitle"),
                Some(body),
                vec![ui::button(
                    "toolbar-done",
                    t!("bars-editor-done"),
                    Weight::Primary,
                    false,
                )
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.close_toolbar_editor(cx);
                    cx.notify();
                }))
                .into_any_element()],
            )
            .into_any_element(),
        )
    }

    fn toolbar_detail(
        &self,
        editor: &ToolbarEditor,
        toolbar: &super::super::layout::Toolbar,
        registry: &[Command],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let armed = editor.delete_armed;
        let name_field = ui::field_frame(None, ui::panel2(), tokens::border(), "pencil")
            .flex_1()
            .child(
                div().flex_1().min_w_0().h_full().child(
                    Input::new(&editor.name)
                        .appearance(false)
                        .h_full()
                        .px(px(0.))
                        .text_size(px(12.))
                        .text_color(tokens::text()),
                ),
            );
        let delete = ui::icon_button(
            "toolbar-delete",
            "trash",
            if armed {
                t!("bars-editor-delete-confirm")
            } else {
                t!("bars-editor-delete")
            },
            if armed { Weight::Danger } else { Weight::Ghost },
            true,
        )
        .on_click(cx.listener(|shell, _, window, cx| {
            let armed = shell
                .bars_ui
                .editor
                .as_ref()
                .is_some_and(|e| e.delete_armed);
            if armed {
                shell.edit_toolbar(cx, |bars, name| bars.delete(name));
                let next = shell.layout.bars().toolbars.first().map(|t| t.name.clone());
                shell.select_toolbar(next, window, cx);
            } else if let Some(editor) = shell.bars_ui.editor.as_mut() {
                editor.delete_armed = true;
                cx.notify();
            }
        }));
        let places = h_flex().gap(px(4.)).children(BarPlace::ALL.map(|place| {
            let on = toolbar.place == place;
            ui::button(
                SharedString::from(format!("toolbar-place-{}", place.key())),
                place.label(),
                if on {
                    Weight::Primary
                } else {
                    Weight::Secondary
                },
                true,
            )
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.edit_toolbar(cx, |bars, name| bars.place(name, place));
            }))
        }));
        let count = toolbar.commands.len();
        let buttons = v_flex()
            .id("toolbar-buttons")
            .h(px(150.))
            .overflow_y_scroll()
            .gap(px(1.))
            .p(px(4.))
            .rounded(tokens::radius())
            .border_1()
            .border_color(tokens::border())
            .when(count == 0, |this| {
                this.child(
                    ui::text(12., 18.)
                        .p(px(6.))
                        .text_color(tokens::text_muted())
                        .child(t!("bars-editor-no-buttons")),
                )
            })
            .children(toolbar.commands.iter().enumerate().map(|(index, label)| {
                let command = self.saved_command(registry, label);
                let arrow = |id: &str, icon: IconName, live: bool, earlier: Option<bool>| {
                    div()
                        .id(SharedString::from(format!("toolbar-row-{id}-{index}")))
                        .size(px(22.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(tokens::radius())
                        .map(|this| match live {
                            true => this
                                .cursor_pointer()
                                .text_color(tokens::text_label())
                                .hover(|this| {
                                    this.bg(tokens::hover()).text_color(tokens::text_full())
                                }),
                            false => this.text_color(tokens::text_disabled()),
                        })
                        .child(Icon::new(icon).size(px(12.)))
                        .when(live, |this| {
                            this.on_click(cx.listener(move |shell, _, _, cx| {
                                shell.edit_toolbar(cx, |bars, name| match earlier {
                                    Some(earlier) => bars.shift(name, index, earlier),
                                    None => bars.remove(name, index),
                                });
                            }))
                        })
                };
                command_row(("toolbar-held", index), label, command)
                    .child(arrow("up", IconName::ChevronUp, index > 0, Some(true)))
                    .child(arrow(
                        "down",
                        IconName::ChevronDown,
                        index + 1 < count,
                        Some(false),
                    ))
                    .child(arrow("remove", IconName::X, true, None))
            }));
        let query = editor.search.read(cx).value().to_string();
        let found = filter_commands(registry, &query, &[]);
        let none = found.is_empty().then(|| {
            ui::text(12., 18.)
                .p(px(6.))
                .text_color(tokens::text_muted())
                .child(t!("bars-editor-no-match", query = query.trim()))
        });
        let results = v_flex()
            .id("toolbar-results")
            .h(px(150.))
            .overflow_y_scroll()
            .gap(px(1.))
            .p(px(4.))
            .rounded(tokens::radius())
            .border_1()
            .border_color(tokens::border())
            .children(none)
            .children(found.into_iter().take(SHOWN).map(|index| {
                let command = &registry[index];
                let label = self
                    .bars_ui
                    .saved
                    .borrow()
                    .get(index)
                    .map_or_else(|| command.label.to_string(), |row| row.label.to_string());
                let held = toolbar.commands.contains(&label);
                command_row(("toolbar-found", index), &label, Some(command))
                    .cursor_pointer()
                    .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                    .child(
                        Icon::new(if held {
                            IconName::Check
                        } else {
                            IconName::Plus
                        })
                        .size(px(12.))
                        .text_color(if held {
                            tokens::check_on()
                        } else {
                            tokens::text_label()
                        }),
                    )
                    .when(!command.cut_off(), |this| {
                        this.tooltip(move |window, cx| {
                            let text = if held {
                                t!("bars-editor-on-toolbar")
                            } else {
                                t!("bars-editor-add-to-this")
                            };
                            tooltip::text(text, window, cx)
                        })
                    })
                    .when(!held, |this| {
                        this.on_click(cx.listener(move |shell, _, _, cx| {
                            shell.edit_toolbar(cx, |bars, name| {
                                bars.add(name, &label);
                            });
                        }))
                    })
            }));
        let search = ui::field_frame(None, ui::panel2(), tokens::border(), "search").child(
            div().flex_1().min_w_0().h_full().child(
                Input::new(&editor.search)
                    .appearance(false)
                    .h_full()
                    .px(px(0.))
                    .text_size(px(12.))
                    .text_color(tokens::text()),
            ),
        );
        v_flex()
            .gap(px(8.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .child(name_field)
                    .child(delete),
            )
            .child(heading(t!("bars-editor-where")))
            .child(places)
            .child(heading(t!("bars-editor-buttons")))
            .child(buttons)
            .child(heading(t!("bars-editor-add-command")))
            .child(search)
            .child(results)
            .into_any_element()
    }
}

fn heading(text: &'static str) -> Div {
    ui::text(11., 16.)
        .mt(px(4.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tokens::text2())
        .child(text)
}

/// A command as both lists show it: icon (or a blank of its width), its
/// label, its shortcut, greyed with the reason when it can't run.
fn command_row(id: impl Into<ElementId>, label: &str, command: Option<&Command>) -> Stateful<Div> {
    let icon = command.and_then(|command| commands::icon(&command.run));
    let tip = strip::tip(label, command);
    let live = command.is_some_and(|command| !command.cut_off());
    h_flex()
        .id(id.into())
        .h(px(26.))
        .flex_none()
        .px(px(6.))
        .gap(px(8.))
        .items_center()
        .rounded(tokens::radius())
        .text_size(tokens::text_sm())
        .text_color(if live {
            tokens::text_strong()
        } else {
            tokens::text_disabled()
        })
        .child(
            div()
                .size(px(14.))
                .flex_none()
                .when_some(icon, |this, icon| this.child(Icon::new(icon).size(px(14.)))),
        )
        .child(
            div().flex_1().min_w_0().truncate().child(
                command.map_or_else(|| label.to_owned(), |command| command.label.to_string()),
            ),
        )
        .children(command.and_then(|c| c.hint.clone()).map(|keys| {
            div()
                .flex_none()
                .text_xs()
                .text_color(tokens::text_muted())
                .child(keys)
        }))
        .when(!live, |this| {
            this.tooltip(move |window, cx| tooltip::text(tip.clone(), window, cx))
        })
}
