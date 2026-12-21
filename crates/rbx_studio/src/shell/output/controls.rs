//! The Output dock's strip controls, laid out as Studio's own Output header:
//! the message-type and context selects at the left, then the Filter box and
//! the Clear button at the far end.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, Icon};
use gpui_kit::*;

use crate::tokens;

use super::super::chrome;
use super::super::menu::{self, MenuId};
use super::{ContextFilter, OutputFilter, Shell, SEARCH_WIDTH};

impl Shell {
    /// The Output dock's strip controls (see `shell::workspace`): the type
    /// and context selects, a gap, the Filter box and Clear.
    pub(in crate::shell) fn output_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .gap(px(6.))
            .pl(px(8.))
            .child(self.output_level_picker(cx))
            .child(self.output_context_picker(cx))
            .child(div().flex_1())
            // No subscription behind it: the value is read straight off the
            // `InputState` at render, the same way the Properties panel's
            // own filter box is (`shell::panels`).
            .child(
                div()
                    .flex_shrink(1.)
                    .min_w(px(80.))
                    .w(px(SEARCH_WIDTH))
                    .child(super::super::workspace::search_field_compact(
                        &self.tab_order,
                        &self.output_search,
                        cx,
                    )),
            )
            .child(
                chrome::icon_button("output-clear", IconName::BrushCleaning, t!("output-clear"))
                    .tab_index(self.tab_order.next())
                    .on_click(cx.listener(|shell, _, _, cx| {
                        shell.output.clear();
                        cx.notify();
                    })),
            )
    }

    /// Studio's "All Messages" select: one message type, or all of them.
    fn output_level_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.output_filter;
        let items = OutputFilter::ALL
            .into_iter()
            .map(|level| {
                menu::item(level.label())
                    .checked(level == current)
                    .on_click(move |shell, cx| {
                        shell.output_filter = level;
                        cx.notify();
                    })
            })
            .collect();
        let trigger = select_trigger(
            "output-level",
            self.tab_order.next(),
            current.label(),
            current != OutputFilter::All,
        );
        menu::dropdown(
            self,
            MenuId::OutputLevel,
            chrome::Trigger::new(trigger),
            items,
            cx,
        )
    }

    /// Studio's "All Contexts" select: Edit, Server, Client, User Plugin.
    fn output_context_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.output_context;
        let items = ContextFilter::ALL
            .into_iter()
            .map(|context| {
                menu::item(context.label())
                    .checked(context == current)
                    .on_click(move |shell, cx| {
                        shell.output_context = context;
                        cx.notify();
                    })
            })
            .collect();
        let trigger = select_trigger(
            "output-context",
            self.tab_order.next(),
            current.label(),
            current != ContextFilter::All,
        );
        menu::dropdown(
            self,
            MenuId::OutputContext,
            chrome::Trigger::new(trigger),
            items,
            cx,
        )
    }
}

/// How many past commands the history button lists.
const HISTORY_ITEMS: usize = 15;

impl Shell {
    /// The Command Bar's own buttons, as Studio's: the history menu, whose
    /// items put a past command back in the field, and Run.
    pub(in crate::shell) fn command_bar_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut items: Vec<_> = self
            .command_bar
            .history()
            .take(HISTORY_ITEMS)
            .map(|source| {
                let label = super::truncate(source, 60);
                let source = source.to_owned();
                menu::item(label).on_click(move |shell, cx| {
                    // A menu item has no window of its own to type into.
                    let (Some(window), source) = (shell.editor_window, source.clone()) else {
                        return;
                    };
                    let shell = cx.entity();
                    cx.defer(move |cx| {
                        let _ = window.update(cx, |_, window, cx| {
                            shell.update(cx, |shell, cx| shell.recall_command(&source, window, cx));
                        });
                    });
                })
            })
            .collect();
        if items.is_empty() {
            items.push(menu::item(t!("output-command-history-empty")).disabled());
        }
        h_flex()
            .gap(px(2.))
            .child(menu::dropdown_at(
                self,
                MenuId::CommandHistory,
                chrome::icon_trigger(
                    "command-history",
                    IconName::RotateCcwClock,
                    t!("output-command-history"),
                ),
                items,
                Anchor::BottomRight,
                cx,
            ))
            .child(
                chrome::icon_button("command-run", IconName::Play, t!("output-command-run"))
                    .tab_index(self.tab_order.next())
                    .on_click(cx.listener(|shell, _, _, cx| shell.run_typed_command(cx))),
            )
            .into_any_element()
    }
}

/// One of the header's compact selects: the field surface, the current
/// choice and a chevron. A narrowed filter wears the accent so a log that
/// looks short says why.
fn select_trigger(
    id: &'static str,
    tab_index: isize,
    label: &'static str,
    narrowed: bool,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .tab_index(tab_index)
        .flex_none()
        .h(tokens::strip_field_height())
        .items_center()
        .gap(px(6.))
        .px(px(8.))
        .rounded(tokens::radius())
        .bg(tokens::field_select())
        .border_1()
        .border_color(tokens::border())
        .text_size(tokens::text_xs())
        .line_height(tokens::line_xs())
        .text_color(if narrowed {
            tokens::check_on()
        } else {
            tokens::text_label()
        })
        .cursor_pointer()
        .hover(|this| tokens::hover_fx(this).border_color(tokens::border2()))
        .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::dock())))
        .child(label)
        .child(Icon::new(IconName::ChevronDown).size(px(10.)))
}
