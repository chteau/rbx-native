//! Explorer on touch: the place's tree with rows a finger can hit, a search
//! box, a swipe left on a row for Duplicate and Delete, and a long press to
//! pick a row up and drop it into another.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::tree::TreeItem;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_dom::Ref;

use crate::explorer::item_ref;
use crate::tokens;

use super::super::reparent::DraggedInstances;
use super::super::rows::class_icon;
use super::super::Shell;
use super::{icon, TARGET};

/// Where each row was laid out last frame: its instance, label and box.
type RowBounds = Rc<RefCell<Vec<(Ref, SharedString, Bounds<Pixels>)>>>;

const INDENT: f32 = 16.;
/// How far a row slides left to show its actions, and how far a swipe
/// must travel to get there.
const ACTIONS: f32 = 2. * TARGET + 16.;
const SWIPE: f32 = 40.;

#[derive(Default)]
pub(super) struct ExplorerPane {
    search: Option<Entity<InputState>>,
    /// The row slid open, showing its actions.
    revealed: Option<Ref>,
    /// A sideways swipe on a row: the row and how far it has gone.
    swiping: Option<(Ref, f32)>,
    /// A row picked up with a long press, and where the finger is.
    carrying: Option<(Ref, SharedString, Point<Pixels>)>,
    /// Every row's bounds as last laid out, for the drop under a finger.
    rows: RowBounds,
}

/// One visible row.
struct Row {
    item: TreeItem,
    reference: Ref,
    depth: usize,
}

/// The rows the tree shows: every expanded branch, or with a query, every
/// item whose name has it, wherever it is.
fn flatten(items: &[TreeItem], query: &str, depth: usize, out: &mut Vec<Row>) {
    for item in items {
        let Some(reference) = item_ref(&item.id) else {
            continue;
        };
        let matches = query.is_empty() || item.label.to_lowercase().contains(query);
        if matches {
            out.push(Row {
                item: item.clone(),
                reference,
                depth: if query.is_empty() { depth } else { 0 },
            });
        }
        if !query.is_empty() || item.is_expanded() {
            flatten(&item.children, query, depth + 1, out);
        }
    }
}

impl Shell {
    pub(super) fn mobile_explorer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let search = self
            .mobile
            .explorer
            .search
            .get_or_insert_with(|| {
                cx.new(|cx| InputState::new(window, cx).placeholder(t!("mobileui-search-explorer")))
            })
            .clone();
        let query = search.read(cx).value().trim().to_lowercase();
        let mut rows = Vec::new();
        flatten(&self.explorer_items(), &query, 0, &mut rows);
        self.mobile.explorer.rows.borrow_mut().clear();
        let selected = self.selected_all().to_vec();
        let carrying = self.mobile.explorer.carrying.clone();
        let list = v_flex()
            .id("m-explorer")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pb(px(16.))
            .children(
                rows.into_iter()
                    .map(|row| self.m_explorer_row(row, &selected, cx)),
            );
        v_flex()
            .size_full()
            .relative()
            .child(div().p(px(12.)).child(
                Input::new(&search).h(px(44.)).cleanable(true).prefix(icon(
                    IconName::Search,
                    16.,
                    tokens::text3(),
                )),
            ))
            .child(list)
            .child(self.m_carry_listener(cx))
            .children(carrying.map(|(_, name, at)| {
                // The picked-up row, under the finger.
                div()
                    .absolute()
                    .left(px(16.))
                    .right(px(16.))
                    .top(at.y - px(TARGET))
                    .child(
                        h_flex()
                            .h(px(TARGET))
                            .px(px(16.))
                            .gap(px(10.))
                            .items_center()
                            .rounded(tokens::radius_container())
                            .bg(tokens::field_select())
                            .shadow(tokens::elevation())
                            .child(icon(IconName::GripVertical, 16., tokens::text3()))
                            .child(name),
                    )
            }))
            .into_any_element()
    }

    fn m_explorer_row(&mut self, row: Row, selected: &[Ref], cx: &mut Context<Self>) -> AnyElement {
        let Row {
            item,
            reference,
            depth,
        } = row;
        let on = selected.contains(&reference);
        let revealed = self.mobile.explorer.revealed == Some(reference);
        let swipe = match self.mobile.explorer.swiping {
            Some((r, dx)) if r == reference => dx,
            _ if revealed => -ACTIONS,
            _ => 0.,
        };
        let target = self
            .mobile
            .explorer
            .carrying
            .as_ref()
            .is_some_and(|(carried, _, at)| {
                *carried != reference
                    && self
                        .mobile
                        .explorer
                        .rows
                        .borrow()
                        .iter()
                        .any(|(r, _, b)| *r == reference && b.contains(at))
            });
        let rows = self.mobile.explorer.rows.clone();
        let label = item.label.clone();
        let measured = label.clone();
        let folder = !item.children.is_empty();
        let expanded = item.is_expanded();
        let class_icon = class_icon(self.explorer.icon(&item.id));
        let actions = h_flex()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(ACTIONS))
            .gap(px(4.))
            .pr(px(8.))
            .items_center()
            .justify_end()
            .child(
                div()
                    .id(row_id("m-row-dup", reference))
                    .size(px(TARGET - 4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(tokens::radius_container())
                    .bg(tokens::check_on())
                    .child(icon(IconName::CopyPlus, 18., rgb(0xffffff)))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.select(reference, cx);
                        shell.duplicate_selected(cx);
                        shell.mobile.explorer.revealed = None;
                    })),
            )
            .child(
                div()
                    .id(row_id("m-row-del", reference))
                    .size(px(TARGET - 4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(tokens::radius_container())
                    .bg(tokens::text_error())
                    .child(icon(IconName::Trash, 18., rgb(0xffffff)))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.select(reference, cx);
                        shell.delete_selected(cx);
                        shell.mobile.explorer.revealed = None;
                    })),
            );
        div()
            .relative()
            .h(px(TARGET))
            .flex_none()
            .overflow_hidden()
            .when(swipe < 0., |this| this.child(actions))
            .child(
                h_flex()
                    .id(row_id("m-row", reference))
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(swipe))
                    .w_full()
                    .pl(px(8. + INDENT * depth as f32))
                    .pr(px(12.))
                    .gap(px(8.))
                    .items_center()
                    .bg(tokens::dock())
                    .when(on, |this| this.bg(tokens::accent_soft()))
                    .when(target, |this| {
                        this.border_2().border_color(tokens::check_on())
                    })
                    .active(|this| this.bg(tokens::hover()))
                    .child(
                        div()
                            .id(row_id("m-row-fold", reference))
                            .size(px(32.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(tokens::radius_container())
                            .when(folder, |this| {
                                this.child(icon(
                                    if expanded {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    },
                                    16.,
                                    tokens::text3(),
                                ))
                                .on_click(cx.listener({
                                    let item = item.clone();
                                    move |_, _, _, cx| {
                                        let _ = item.clone().expanded(!expanded);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }
                                }))
                            }),
                    )
                    .child(class_icon)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(15.))
                            .when(on, |this| this.text_color(tokens::text_strong()))
                            .child(label),
                    )
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                rows.borrow_mut()
                                    .push((reference, measured.clone(), bounds))
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        if shell.mobile.explorer.revealed.take().is_some() {
                            cx.notify();
                            return;
                        }
                        shell.select(reference, cx);
                    }))
                    .on_scroll_wheel(cx.listener(move |shell, event: &ScrollWheelEvent, _, cx| {
                        if shell.m_explorer_swipe(reference, event, cx) {
                            cx.stop_propagation();
                        }
                    })),
            )
            .into_any_element()
    }

    /// A sideways finger pan on a row slides it; far enough left it stays
    /// open on its actions.
    fn m_explorer_swipe(
        &mut self,
        reference: Ref,
        event: &ScrollWheelEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let delta = event.delta.pixel_delta(px(1.));
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        let pane = &mut self.mobile.explorer;
        match event.touch_phase {
            TouchPhase::Started => {
                if dx.abs() > dy.abs() {
                    let from = if pane.revealed == Some(reference) {
                        -ACTIONS
                    } else {
                        0.
                    };
                    pane.swiping = Some((reference, (from + dx).min(0.)));
                    cx.notify();
                    return true;
                }
                false
            }
            TouchPhase::Moved => match &mut pane.swiping {
                Some((r, offset)) if *r == reference => {
                    *offset = (*offset + dx).clamp(-ACTIONS - 24., 0.);
                    cx.notify();
                    true
                }
                _ => false,
            },
            TouchPhase::Ended | TouchPhase::Cancelled => match pane.swiping.take() {
                Some((r, offset)) if r == reference => {
                    pane.revealed = (offset <= -SWIPE).then_some(reference);
                    cx.notify();
                    true
                }
                other => {
                    pane.swiping = other;
                    false
                }
            },
        }
    }

    /// Long press on a row picks it up; it follows the finger and lands in
    /// the row it is let go over.
    fn m_carry_listener(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = cx.entity().downgrade();
        let rows = self.mobile.explorer.rows.clone();
        canvas(
            |_, _, _| {},
            move |pane, _, window, _| {
                let shell = shell.clone();
                let rows = rows.clone();
                window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let _ = shell.update(cx, |shell, cx| {
                        let claimed = shell.m_carry_step(event, pane, &rows, cx);
                        if claimed {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    });
                });
            },
        )
        .absolute()
        .inset_0()
    }

    fn m_carry_step(
        &mut self,
        event: &LongPressEvent,
        pane: Bounds<Pixels>,
        rows: &RowBounds,
        cx: &mut Context<Self>,
    ) -> bool {
        let under = |at: &Point<Pixels>| {
            rows.borrow()
                .iter()
                .find(|(_, _, bounds)| bounds.contains(at))
                .map(|(r, name, _)| (*r, name.clone()))
        };
        // The overlay is laid out in the pane; the finger is in the window.
        let local = |at: Point<Pixels>| point(at.x - pane.left(), at.y - pane.top());
        match event.phase {
            TouchPhase::Started => {
                if !pane.contains(&event.start_position) {
                    return false;
                }
                let Some((reference, name)) = under(&event.start_position) else {
                    return false;
                };
                self.mobile.explorer.revealed = None;
                self.mobile.explorer.carrying = Some((reference, name, local(event.position)));
                cx.notify();
                true
            }
            TouchPhase::Moved => {
                let Some(carrying) = &mut self.mobile.explorer.carrying else {
                    return false;
                };
                carrying.2 = local(event.position);
                cx.notify();
                true
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let Some((reference, name, _)) = self.mobile.explorer.carrying.take() else {
                    return false;
                };
                if event.phase == TouchPhase::Ended {
                    if let Some((target, _)) =
                        under(&event.position).filter(|(t, _)| *t != reference)
                    {
                        let dragged = DraggedInstances::new(self.selected_all(), reference, &name);
                        if self.accepts_drop(&dragged, target) {
                            self.reparent_dropped(&dragged, target, cx);
                        }
                    }
                }
                cx.notify();
                true
            }
        }
    }
}

/// A row's element id, from its referent, which is unique and stable.
fn row_id(kind: &str, reference: Ref) -> ElementId {
    ElementId::Name(format!("{kind}-{reference:?}").into())
}
