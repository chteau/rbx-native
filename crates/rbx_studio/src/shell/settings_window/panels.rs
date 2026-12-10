//! The Explorer & Output, Layout and Accessibility pages.

use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::tokens;

use super::kit::{
    destructive_button, ghost_icon, icon, secondary_button, segmented, text, toggle, Row, Section,
};
use super::nav::Page;
use super::SettingsWindow;

/// Default services' grid: the services a place usually holds, each ticked
/// when the Explorer's default view lists it (`explorer::is_listed`) and
/// flipped by a click.
const SERVICES: [&str; 12] = [
    "Workspace",
    "Players",
    "Lighting",
    "ReplicatedStorage",
    "ServerScriptService",
    "ServerStorage",
    "StarterGui",
    "StarterPlayer",
    "SoundService",
    "Teams",
    "Chat",
    "TextChatService",
];

impl SettingsWindow {
    pub(super) fn explorer_output_page(&mut self, cx: &mut Context<Self>) -> Vec<Section> {
        let (all, increment, expand, anchored, timestamps, rich, overrides) = {
            let shell = self.shell.read(cx);
            (
                shell.show_all_services(),
                shell.increment_names(),
                shell.expand_on_select,
                shell.insert_anchored,
                shell.output_show_timestamps,
                shell.output_rich_text,
                shell.service_overrides().clone(),
            )
        };
        let services = div()
            .grid()
            .grid_cols(4)
            .gap_y(px(6.))
            .gap_x(px(12.))
            .children(SERVICES.map(|name| {
                let shown = crate::explorer::is_listed(name, &overrides);
                h_flex()
                    .id(SharedString::from(format!("service-{name}")))
                    .cursor_pointer()
                    .on_click(self.set(move |shell, cx| shell.toggle_default_service(name, cx)))
                    .h(px(22.))
                    .gap(px(8.))
                    .min_w_0()
                    .items_center()
                    .text_size(px(11.5))
                    .text_color(tokens::text2())
                    .child(
                        h_flex()
                            .flex_none()
                            .size(px(14.))
                            .rounded(px(3.))
                            .items_center()
                            .justify_center()
                            .map(|this| {
                                if shown {
                                    this.bg(tokens::check_on())
                                        .text_color(tokens::black())
                                        .child(icon("check", 10.))
                                } else {
                                    this.border_1().border_color(tokens::border2())
                                }
                            }),
                    )
                    .child(div().truncate().child(name))
            }));
        let explorer = Section::new(
            t!("settingswindow5-explorer-section"),
            vec![
                Row::new(
                    t!("core-setting-show-all-services"),
                    toggle(
                        "all-services",
                        all,
                        self.set(move |shell, cx| shell.set_show_all_services(!all, cx)),
                    ),
                )
                .describe(t!("settingswindow5-all-services-describe"))
                .changed(all, |shell, cx| shell.set_show_all_services(false, cx)),
                Row::new(
                    t!("core-setting-increment-names"),
                    toggle(
                        "increment-names",
                        increment,
                        self.set(move |shell, cx| shell.set_increment_names(!increment, cx)),
                    ),
                )
                .describe(t!("settingswindow5-increment-names-describe"))
                .changed(!increment, |shell, cx| shell.set_increment_names(true, cx)),
                Row::new(
                    t!("core-setting-expand-to-selection"),
                    toggle(
                        "expand-selection",
                        expand,
                        self.set(move |shell, cx| shell.set_expand_on_select(!expand, cx)),
                    ),
                )
                .describe(t!("settingswindow5-expand-selection-describe"))
                .changed(!expand, |shell, cx| shell.set_expand_on_select(true, cx)),
                Row::new(
                    t!("core-setting-insert-anchored"),
                    toggle(
                        "insert-anchored",
                        anchored,
                        self.set(move |shell, cx| shell.set_insert_anchored(!anchored, cx)),
                    ),
                )
                .describe(t!("settingswindow5-insert-anchored-describe"))
                .changed(anchored, |shell, cx| shell.set_insert_anchored(false, cx)),
                Row::new(t!("core-setting-default-services"), div())
                    .describe(t!("settingswindow5-default-services-describe"))
                    .changed(!overrides.is_empty(), |shell, cx| {
                        shell.reset_service_overrides(cx)
                    })
                    .below(services),
                Row::new(
                    t!("settingswindow5-folder-colours"),
                    text(11.5, 16.)
                        .text_color(tokens::text3())
                        .child(t!("settingswindow5-folder-colours-value")),
                )
                .describe(t!("settingswindow5-folder-colours-describe")),
            ],
        );
        let output = Section::new(
            t!("settingswindow5-output-section"),
            vec![
                Row::new(
                    t!("core-setting-timestamps"),
                    toggle(
                        "timestamps",
                        timestamps,
                        self.set(move |shell, cx| shell.set_output_timestamps(!timestamps, cx)),
                    ),
                )
                .describe(t!("settingswindow5-timestamps-describe"))
                .changed(timestamps, |shell, cx| {
                    shell.set_output_timestamps(false, cx)
                }),
                Row::new(
                    t!("core-setting-rich-text-colours"),
                    toggle(
                        "output-rich-text",
                        rich,
                        self.set(move |shell, cx| shell.set_output_rich_text(!rich, cx)),
                    ),
                )
                .describe(t!("settingswindow5-rich-text-describe"))
                .changed(rich, |shell, cx| shell.set_output_rich_text(false, cx)),
            ],
        );
        vec![explorer, output]
    }

    pub(super) fn layout_page(&mut self, cx: &mut Context<Self>) -> Vec<Section> {
        // The touch editor has no docks to arrange, only a screen to turn.
        if crate::mobile::layout::enabled() {
            return vec![self.orientation_section(cx)];
        }
        let (collapsed, saved) = {
            let shell = self.shell.read(cx);
            let active = shell.active_named_layout();
            let saved: Vec<(String, bool, bool)> = shell
                .named_layouts()
                .iter()
                .map(|named| {
                    let name = &named.name;
                    (
                        name.clone(),
                        Some(name.as_str()) == active,
                        shell.layout_delete_armed(name),
                    )
                })
                .collect();
            (shell.output_collapsed, saved)
        };
        let renaming = self.renaming_layout.clone();
        let rename_field = self.layout_rename.clone();
        let list = v_flex()
            .gap(px(6.))
            .when(saved.is_empty(), |this| {
                this.child(
                    text(11.5, 16.)
                        .text_color(tokens::text3())
                        .child(t!("settingswindow5-layouts-empty")),
                )
            })
            .children(saved.into_iter().map(|(name, active, armed)| {
                let apply = name.clone();
                let delete = name.clone();
                h_flex()
                    .id(SharedString::from(format!("layout-{name}")))
                    .h(px(40.))
                    .px(px(12.))
                    .gap(px(10.))
                    .items_center()
                    .border_1()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .map(|this| {
                        if active {
                            this.border_color(tokens::accent_line())
                                .bg(tokens::accent_soft())
                        } else {
                            this.border_color(tokens::border())
                                .bg(tokens::dock())
                                .hover(|this| this.bg(tokens::hover()))
                        }
                    })
                    .on_click(self.set(move |shell, cx| shell.apply_named_layout(&apply, cx)))
                    .child(
                        div()
                            .text_color(tokens::text2())
                            .child(icon("panels-top-left", 14.)),
                    )
                    .map(|this| {
                        if renaming.as_deref() == Some(name.as_str()) {
                            this.child(
                                div()
                                    .id("layout-rename-field")
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(12.))
                                    .on_click(|_, _, cx| cx.stop_propagation())
                                    .child(Input::new(&rename_field).appearance(false)),
                            )
                        } else {
                            this.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name.clone()),
                            )
                        }
                    })
                    .when(active, |this| {
                        this.child(
                            text(10.5, 14.)
                                .px(px(6.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(tokens::check_on())
                                .child(t!("settingswindow5-layout-active")),
                        )
                    })
                    .child(
                        ghost_icon(
                            SharedString::from(format!("rename-layout-{name}")),
                            "pencil",
                            t!("settingswindow5-layout-rename"),
                        )
                        .on_click({
                            let name = name.clone();
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.start_layout_rename(&name, window, cx);
                            })
                        }),
                    )
                    .child(
                        crate::shell::layout_switcher::delete_layout_button(
                            SharedString::from(format!("delete-layout-{name}")),
                            &name,
                            armed,
                            px(12.),
                        )
                        .debug_selector({
                            let probe = format!("delete-layout-{name}");
                            move || probe
                        })
                        .h(tokens::primary_target())
                        .min_w(tokens::primary_target())
                        .justify_center()
                        .on_click({
                            let shell = self.shell.clone();
                            move |_, _, cx| {
                                cx.stop_propagation();
                                shell
                                    .update(cx, |shell, cx| shell.press_layout_delete(&delete, cx));
                            }
                        }),
                    )
            }));
        let docks = Section::new(
            t!("settingswindow5-docks-section"),
            vec![
                Row::new(
                    t!("core-setting-dock-layout"),
                    destructive_button(
                        "reset-layout",
                        "rotate-ccw",
                        t!("settingswindow5-reset-layout"),
                    )
                    .on_click(self.set(|shell, cx| shell.reset_layout(cx))),
                )
                .describe(t!("settingswindow5-dock-layout-describe")),
                Row::new(
                    t!("core-setting-output-panel"),
                    toggle(
                        "output-collapsed",
                        collapsed,
                        self.set(move |shell, cx| shell.set_output_collapsed(!collapsed, cx)),
                    ),
                )
                .describe(t!("settingswindow5-output-panel-describe"))
                .changed(collapsed, |shell, cx| shell.set_output_collapsed(false, cx)),
            ],
        );
        let field = self.layout_name.clone();
        let save = h_flex()
            .gap(px(8.))
            .items_center()
            .child(
                h_flex()
                    .w(px(180.))
                    .h(px(30.))
                    .px(px(10.))
                    .items_center()
                    .border_1()
                    .border_color(tokens::border2())
                    .rounded(px(6.))
                    .bg(tokens::dock())
                    .child(Input::new(&field).appearance(false)),
            )
            .child(
                secondary_button("save-layout", "plus", t!("settingswindow5-save-current"))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.save_named_layout(window, cx)),
                    ),
            );
        let named = Section::new(
            t!("settingswindow5-named-layouts-section"),
            vec![Row::new(t!("settingswindow5-saved-layouts"), save)
                .describe(t!("settingswindow5-saved-layouts-describe"))
                .below(list)],
        );
        vec![docks, named]
    }

    /// Saves the arrangement under the typed name and empties the field.
    pub(super) fn save_named_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.layout_name.read(cx).value().to_string();
        if name.trim().is_empty() {
            return;
        }
        self.shell
            .update(cx, |shell, cx| shell.save_named_layout(&name, cx));
        self.layout_name
            .update(cx, |state, cx| state.set_value("", window, cx));
    }

    /// Turns a saved layout's name into a field holding it, focused.
    fn start_layout_rename(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.renaming_layout = Some(name.to_owned());
        self.layout_rename.update(cx, |state, cx| {
            state.set_value(name.to_owned(), window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    /// Renames the layout to what the field holds, from Enter or a click
    /// elsewhere.
    pub(super) fn commit_layout_rename(&mut self, cx: &mut Context<Self>) {
        let Some(from) = self.renaming_layout.take() else {
            return;
        };
        let to = self.layout_rename.read(cx).value().to_string();
        self.shell
            .update(cx, |shell, cx| shell.rename_named_layout(&from, &to, cx));
        cx.notify();
    }

    pub(super) fn accessibility_page(&mut self, cx: &mut Context<Self>) -> Vec<Section> {
        let choice = self.shell.read(cx).reduce_motion;
        let large = tokens::large_targets();
        let motion = segmented(
            "reduce-motion",
            26.,
            [
                (t!("settingswindow5-motion-follow"), None),
                (t!("settingswindow5-motion-on"), Some(true)),
                (t!("settingswindow5-motion-off"), Some(false)),
            ]
            .into_iter()
            .map(|(label, value)| {
                (
                    label,
                    choice == value,
                    self.shell_fn(move |shell, cx| shell.set_reduce_motion(value, cx)),
                )
            })
            .collect(),
        );
        let appearance = h_flex()
            .id("to-appearance")
            .gap(px(4.))
            .items_center()
            .cursor_pointer()
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(tokens::check_on())
            .child(t!("settingswindow5-appearance-link"))
            .child(icon("chevron-right", 11.))
            .on_click(cx.listener(|this, _, _, cx| {
                this.page = Page::Appearance;
                cx.notify();
            }));
        vec![
            Section::new(
                t!("settingswindow5-motion-section"),
                vec![Row::new(t!("core-setting-reduce-motion"), motion)
                    .describe(t!("settingswindow5-reduce-motion-describe"))
                    .changed(choice.is_some(), |shell, cx| {
                        shell.set_reduce_motion(None, cx)
                    })],
            ),
            Section::new(
                t!("settingswindow5-targets-section"),
                vec![Row::new(
                    t!("core-setting-large-targets"),
                    toggle(
                        "large-targets",
                        large,
                        self.set(|shell, cx| shell.toggle_large_targets(cx)),
                    ),
                )
                .describe(t!("settingswindow5-large-targets-describe"))
                .changed(large, |shell, cx| shell.toggle_large_targets(cx))],
            ),
            Section::new(
                t!("settingswindow5-also-here-section"),
                vec![Row::new(t!("core-setting-ui-scale"), appearance)
                    .describe(t!("settingswindow5-ui-scale-describe"))],
            ),
        ]
    }
}
