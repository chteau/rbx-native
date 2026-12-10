//! The choices a dropdown would make on the desktop, made with a finger:
//! enum values, colours, the tool options, the selection's More actions and
//! the script snippets. Each opens in a panel (`panel::Panel`), the dock's own
//! surface, down the right edge or, on an upright phone, along the bottom.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::mobile::layout::Pane;
use crate::tokens;
use crate::transform::{Action, SnapKind};

use super::super::Shell;
use super::kit;
use super::panel::{self, Panel};
use super::script;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::shell) enum Sheet {
    /// A colour for this property.
    Color(String),
    /// One of `items` for the enum property `name`, in property group
    /// `group`.
    Enum {
        name: String,
        group: String,
        items: Vec<String>,
        current: String,
    },
    ToolOptions,
    More,
    Snippets,
}

/// Studio's own palette row, the colours a part is most often given.
const SWATCHES: [(u8, u8, u8); 24] = [
    (248, 248, 248),
    (163, 162, 165),
    (99, 95, 98),
    (27, 42, 53),
    (17, 17, 17),
    (196, 40, 28),
    (255, 0, 0),
    (218, 133, 65),
    (226, 155, 64),
    (245, 205, 48),
    (255, 255, 0),
    (164, 189, 71),
    (75, 151, 75),
    (0, 255, 0),
    (40, 127, 71),
    (18, 238, 212),
    (13, 105, 172),
    (0, 0, 255),
    (180, 210, 228),
    (107, 50, 124),
    (170, 0, 170),
    (255, 102, 204),
    (124, 92, 70),
    (86, 66, 54),
];

fn sheet_title(sheet: &Sheet) -> SharedString {
    match sheet {
        Sheet::Color(name) | Sheet::Enum { name, .. } => name.clone().into(),
        Sheet::ToolOptions => t!("mobileui-tool-options").into(),
        Sheet::More => t!("ribbon3-more").into(),
        Sheet::Snippets => t!("mobileui-snippets").into(),
    }
}

/// An sRGB swatch's fill.
pub(super) fn swatch((r, g, b): (u8, u8, u8)) -> Rgba {
    rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
}

impl Shell {
    pub(in crate::shell) fn m_open_sheet(&mut self, sheet: Sheet, cx: &mut Context<Self>) {
        self.mobile.sheet = Some(sheet);
        cx.notify();
    }

    fn m_close_sheet(&mut self, cx: &mut Context<Self>) {
        self.mobile.sheet = None;
        cx.notify();
    }

    pub(super) fn sheet_overlay(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let sheet = self.mobile.sheet.clone()?;
        let body = match &sheet {
            Sheet::Color(name) => self.m_color_sheet(name.clone(), cx),
            Sheet::Enum {
                name,
                group,
                items,
                current,
            } => self.m_enum_sheet(name.clone(), group.clone(), items, current, cx),
            Sheet::ToolOptions => self.m_tool_sheet(cx),
            Sheet::More => self.m_more_sheet(cx),
            Sheet::Snippets => self.m_snippet_sheet(cx),
        };
        let shell = cx.entity().downgrade();
        Some(
            Panel {
                id: "m-sheet",
                title: sheet_title(&sheet),
                bottom: self.mobile_upright(),
                max_height: window.viewport_size().height * 0.7,
            }
            .render(body, move |_, _, cx| {
                let _ = shell.update(cx, |shell, cx| shell.m_close_sheet(cx));
            }),
        )
    }

    /// Writes a colour to `name` on the selection.
    pub(super) fn m_set_color(
        &mut self,
        name: &str,
        (r, g, b): (u8, u8, u8),
        cx: &mut Context<Self>,
    ) {
        self.commit_row(name, &format!("{r}, {g}, {b}"), cx);
        if name == "Color" {
            self.mobile_walk_event(super::walkthrough::Event::ColorChanged, cx);
        }
        cx.notify();
    }

    fn m_color_sheet(&mut self, name: String, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .flex_wrap()
            .gap(px(6.))
            .p(px(6.))
            .children(SWATCHES.into_iter().enumerate().map(|(index, color)| {
                let name = name.clone();
                div()
                    .id(("m-swatch", index))
                    .size(kit::target())
                    .rounded(tokens::radius())
                    .border_1()
                    .border_color(tokens::border2())
                    .bg(swatch(color))
                    .active(|this| this.border_2().border_color(tokens::check_on()))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.m_set_color(&name, color, cx);
                        shell.m_close_sheet(cx);
                    }))
            }))
            .into_any_element()
    }

    fn m_enum_sheet(
        &mut self,
        name: String,
        group: String,
        items: &[String],
        current: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        v_flex()
            .gap(px(2.))
            .children(items.iter().enumerate().map(|(index, item)| {
                let on = item == current;
                let (name, group, item) = (name.clone(), group.clone(), item.clone());
                h_flex()
                    .id(("m-enum", index))
                    .h(kit::target())
                    .px(px(12.))
                    .items_center()
                    .rounded(tokens::radius())
                    .text_color(tokens::text())
                    .when(on, |this| {
                        this.bg(tokens::accent_soft())
                            .text_color(tokens::check_on())
                            .font_weight(tokens::WEIGHT_SEMIBOLD)
                    })
                    .active(|this| this.bg(tokens::hover()))
                    .child(div().flex_1().truncate().child(item.clone()))
                    .when(on, |this| {
                        this.child(kit::icon(IconName::Check, kit::glyph()))
                    })
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.commit_row(&name, &item, cx);
                        shell.mobile_note_group(&group);
                        shell.m_close_sheet(cx);
                    }))
            }))
            .into_any_element()
    }

    fn m_tool_sheet(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let snap = |kind: SnapKind, on: bool, label: &'static str, cx: &mut Context<Self>| {
            panel::row(("m-snap", kind as usize), IconName::Magnet, label)
                .child(kit::switch(on))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.transform_action(Action::ToggleSnap(kind), cx);
                    cx.notify();
                }))
        };
        let local = self.transform.local;
        let space = |id: &'static str, label: &'static str, on: bool, cx: &mut Context<Self>| {
            kit::segment(id, label, on).on_click(cx.listener(move |shell, _, _, cx| {
                if shell.transform.local != (id == "m-local") {
                    shell.transform_action(Action::ToggleLocal, cx);
                    cx.notify();
                }
            }))
        };
        v_flex()
            .gap(px(2.))
            .child(snap(
                SnapKind::Translate,
                self.transform.translate.enabled,
                t!("mobileui-snap-move"),
                cx,
            ))
            .child(snap(
                SnapKind::Rotate,
                self.transform.rotate.enabled,
                t!("mobileui-snap-rotate"),
                cx,
            ))
            .child(
                kit::segmented()
                    .m(px(8.))
                    .child(space("m-world", t!("mobileui-world"), !local, cx))
                    .child(space("m-local", t!("mobileui-local"), local, cx)),
            )
            .into_any_element()
    }

    fn m_more_sheet(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let parent = self
            .selected()
            .and_then(|part| self.dom.parent(part))
            .filter(|parent| {
                self.dom
                    .get(*parent)
                    .is_some_and(|i| i.class() != "Workspace" && i.class() != "DataModel")
            });
        let row = panel::row;
        v_flex()
            .gap(px(2.))
            .child(
                row(
                    "m-more-insert",
                    IconName::Plus,
                    t!("mobileui-insert-object"),
                )
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.m_close_sheet(cx);
                    shell.insert_object_from_menu(cx);
                })),
            )
            .child(
                row("m-more-focus", IconName::Focus, t!("mobileui-focus")).on_click(cx.listener(
                    |shell, _, _, cx| {
                        shell.focus_selection(cx);
                        shell.m_close_sheet(cx);
                    },
                )),
            )
            .child(
                row("m-more-group", IconName::Group, t!("mobileui-group")).on_click(cx.listener(
                    |shell, _, _, cx| {
                        shell.group_selected(cx);
                        shell.m_close_sheet(cx);
                    },
                )),
            )
            .child(
                row("m-more-copy", IconName::Copy, t!("mobileui-copy")).on_click(cx.listener(
                    |shell, _, _, cx| {
                        shell.copy_selected(cx);
                        shell.m_close_sheet(cx);
                    },
                )),
            )
            .child(
                row(
                    "m-more-paste",
                    IconName::ClipboardPaste,
                    t!("mobileui-paste-into"),
                )
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.paste_into_selected(cx);
                    shell.m_close_sheet(cx);
                })),
            )
            .children(parent.map(|parent| {
                row(
                    "m-more-parent",
                    IconName::ArrowUp,
                    t!("mobileui-select-parent"),
                )
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.select(parent, cx);
                    shell.m_close_sheet(cx);
                }))
            }))
            .child(
                row(
                    "m-more-props",
                    IconName::SlidersHorizontal,
                    t!("mobileui-tab-properties"),
                )
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.mobile_show_pane(Pane::Properties, cx);
                    shell.m_close_sheet(cx);
                })),
            )
            .into_any_element()
    }

    fn m_snippet_sheet(&mut self, cx: &mut Context<Self>) -> AnyElement {
        v_flex()
            .gap(px(2.))
            .children(script::SNIPPETS.iter().enumerate().map(|(index, snippet)| {
                h_flex()
                    .id(("m-snippet", index))
                    .h(kit::target())
                    .px(px(12.))
                    .items_center()
                    .rounded(tokens::radius())
                    .active(|this| this.bg(tokens::hover()))
                    .child(
                        div()
                            .font_family(tokens::font_mono())
                            .text_size(kit::text_small())
                            .child(snippet.label),
                    )
                    .on_click(cx.listener(move |shell, _, window, cx| {
                        shell.m_close_sheet(cx);
                        shell.insert_snippet(index, window, cx);
                    }))
            }))
            .into_any_element()
    }
}
