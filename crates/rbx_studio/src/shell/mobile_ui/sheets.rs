//! Bottom sheets: a choice made with a thumb instead of a dropdown. Enum
//! values, colours, the tool options, the selection's More actions and the
//! script snippets.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::mobile::layout::Pane;
use crate::tokens;
use crate::transform::{Action, SnapKind};

use super::super::Shell;
use super::{icon, script, SLIDE, TARGET};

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
        Sheet::More => t!("mobileui-more").into(),
        Sheet::Snippets => t!("mobileui-snippets").into(),
    }
}

/// A full-width row in a sheet.
fn sheet_row(
    id: impl Into<ElementId>,
    name: IconName,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    h_flex()
        .id(id.into())
        .h(px(52.))
        .px(px(16.))
        .gap(px(14.))
        .items_center()
        .rounded(tokens::radius_container())
        .active(|this| this.bg(tokens::hover()))
        .child(icon(name, 20., tokens::text2()))
        .child(div().flex_1().text_size(px(15.)).child(label.into()))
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
        let wide = window.viewport_size().width > px(600.);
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
        Some(
            div()
                .absolute()
                .inset_0()
                .child(
                    div()
                        .id("m-scrim")
                        .absolute()
                        .inset_0()
                        .bg(tokens::veil())
                        .on_click(cx.listener(|shell, _, _, cx| shell.m_close_sheet(cx)))
                        .with_animation("m-scrim-in", Animation::new(SLIDE), |this, delta| {
                            this.opacity(delta)
                        }),
                )
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            v_flex()
                                .id("m-sheet")
                                .occlude()
                                .w_full()
                                .when(wide, |this| this.max_w(px(560.)))
                                .max_h(window.viewport_size().height * 0.75)
                                .pt(px(8.))
                                .pb(px(16.))
                                .px(px(8.))
                                .rounded_t(tokens::radius_container())
                                .bg(tokens::field_select())
                                .shadow(tokens::elevation())
                                .child(
                                    div()
                                        .mx_auto()
                                        .w(px(36.))
                                        .h(px(4.))
                                        .mb(px(8.))
                                        .rounded_full()
                                        .bg(tokens::border2()),
                                )
                                .child(
                                    div()
                                        .px(px(16.))
                                        .pb(px(8.))
                                        .text_size(px(16.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(tokens::text_strong())
                                        .child(sheet_title(&sheet)),
                                )
                                .child(
                                    div()
                                        .id("m-sheet-body")
                                        .flex_1()
                                        .min_h_0()
                                        .overflow_y_scroll()
                                        .child(body),
                                ),
                        )
                        .with_animation(
                            "m-sheet-in",
                            Animation::new(SLIDE).with_easing(tokens::easing_soft),
                            |this, delta| this.mb(px(-48. * (1. - delta))).opacity(delta),
                        ),
                )
                .into_any_element(),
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
            .gap(px(8.))
            .px(px(12.))
            .pb(px(8.))
            .children(SWATCHES.into_iter().enumerate().map(|(index, (r, g, b))| {
                let name = name.clone();
                div()
                    .id(("m-swatch", index))
                    .size(px(TARGET))
                    .rounded(tokens::radius_container())
                    .border_1()
                    .border_color(tokens::border2())
                    .bg(rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)))
                    .active(|this| this.opacity(0.7))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.m_set_color(&name, (r, g, b), cx);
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
            .children(items.iter().enumerate().map(|(index, item)| {
                let on = item == current;
                let (name, group, item) = (name.clone(), group.clone(), item.clone());
                h_flex()
                    .id(("m-enum", index))
                    .h(px(52.))
                    .px(px(16.))
                    .items_center()
                    .rounded(tokens::radius_container())
                    .when(on, |this| {
                        this.bg(tokens::accent_soft())
                            .text_color(tokens::check_on())
                    })
                    .active(|this| this.bg(tokens::hover()))
                    .child(div().flex_1().text_size(px(15.)).child(item.clone()))
                    .when(on, |this| {
                        this.child(icon(IconName::Check, 18., tokens::check_on()))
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
            h_flex()
                .id(("m-snap", kind as usize))
                .h(px(56.))
                .px(px(16.))
                .items_center()
                .rounded(tokens::radius_container())
                .active(|this| this.bg(tokens::hover()))
                .child(icon(IconName::Magnet, 20., tokens::text2()))
                .child(div().ml(px(14.)).flex_1().text_size(px(15.)).child(label))
                .child(switch(on))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.transform_action(Action::ToggleSnap(kind), cx);
                    cx.notify();
                }))
        };
        let local = self.transform.local;
        let space = |id: &'static str, label: &'static str, on: bool, cx: &mut Context<Self>| {
            div()
                .id(id)
                .flex_1()
                .h(px(TARGET))
                .flex()
                .items_center()
                .justify_center()
                .rounded(tokens::radius_container())
                .when(on, |this| {
                    this.bg(tokens::check_on()).text_color(rgb(0xffffff))
                })
                .active(|this| this.opacity(0.8))
                .child(label)
                .on_click(cx.listener(move |shell, _, _, cx| {
                    if shell.transform.local != (id == "m-local") {
                        shell.transform_action(Action::ToggleLocal, cx);
                        cx.notify();
                    }
                }))
        };
        v_flex()
            .gap(px(4.))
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
                h_flex()
                    .m(px(12.))
                    .p(px(4.))
                    .gap(px(4.))
                    .rounded(tokens::radius_container())
                    .bg(tokens::dock())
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
        v_flex()
            .child(
                sheet_row(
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
                sheet_row("m-more-focus", IconName::Focus, t!("mobileui-focus")).on_click(
                    cx.listener(|shell, _, _, cx| {
                        shell.focus_selection(cx);
                        shell.m_close_sheet(cx);
                    }),
                ),
            )
            .child(
                sheet_row("m-more-group", IconName::Group, t!("mobileui-group")).on_click(
                    cx.listener(|shell, _, _, cx| {
                        shell.group_selected(cx);
                        shell.m_close_sheet(cx);
                    }),
                ),
            )
            .child(
                sheet_row("m-more-copy", IconName::Copy, t!("mobileui-copy")).on_click(
                    cx.listener(|shell, _, _, cx| {
                        shell.copy_selected(cx);
                        shell.m_close_sheet(cx);
                    }),
                ),
            )
            .child(
                sheet_row(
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
                sheet_row(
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
                sheet_row(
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
            .children(script::SNIPPETS.iter().enumerate().map(|(index, snippet)| {
                h_flex()
                    .id(("m-snippet", index))
                    .h(px(52.))
                    .px(px(16.))
                    .items_center()
                    .rounded(tokens::radius_container())
                    .active(|this| this.bg(tokens::hover()))
                    .child(
                        div()
                            .font_family(tokens::font_mono())
                            .text_size(px(14.))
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

/// An on/off switch, drawn: the sheet row is what takes the tap.
pub(super) fn switch(on: bool) -> impl IntoElement {
    div()
        .w(px(44.))
        .h(px(26.))
        .p(px(3.))
        .rounded_full()
        .bg(if on {
            tokens::check_on()
        } else {
            tokens::track()
        })
        .flex()
        .when(on, |this| this.justify_end())
        .child(div().size(px(20.)).rounded_full().bg(tokens::knob()))
}
