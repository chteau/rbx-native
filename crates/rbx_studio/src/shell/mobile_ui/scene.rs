//! The 3D view on touch: a floating bar above the selection (Duplicate,
//! Delete, Anchor, Color, More) and a pill of tools at the bottom (Select,
//! Move, Rotate, Scale, Insert). Holding a tool opens its options: snapping
//! and local or world axes.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::tokens;
use crate::transform::{Action, Tool};

use super::super::Shell;
use super::sheets::Sheet;
use super::walkthrough::{self, Spot};
use super::{icon, touch_button, SLIDE, TARGET};

const BAR_GAP: f32 = 16.;
const BAR_WIDTH: f32 = 5. * TARGET + 16.;

fn tool_icon(tool: Tool) -> IconName {
    match tool {
        Tool::Move => IconName::Move3d,
        Tool::Rotate => IconName::Rotate3d,
        Tool::Scale => IconName::Scale3d,
        _ => IconName::MousePointer2,
    }
}

/// The tools on the pill, Insert after them.
const TOOLS: [Tool; 4] = [Tool::Select, Tool::Move, Tool::Rotate, Tool::Scale];

impl Shell {
    pub(super) fn mobile_scene(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let spots = self.mobile.walk.spots();
        // A running game owns the view: no editing tools over it.
        let playing = self.play.phase != super::super::play::Phase::Idle || self.local_run_active();
        let bar = (!playing).then(|| self.m_context_bar(window, cx)).flatten();
        div()
            .relative()
            .size_full()
            .child(self.viewport(window, cx))
            .child(walkthrough::measure(&spots, Spot::Scene))
            .children(bar)
            .when(!playing, |this| this.child(self.m_tool_pill(cx)))
            .into_any_element()
    }

    /// The bar above the selection, where the view says the selection's
    /// top is; kept on screen.
    fn m_context_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.selected_all().is_empty() || self.mobile.sheet.is_some() {
            return None;
        }
        let scale = window.scale_factor();
        let top = self.viewport.read(cx).selection_top(scale);
        let view = self.plugins.view_bounds.get()?;
        let anchored = self.selected().and_then(|part| {
            match self.dom.get(part)?.properties().get("Anchored")? {
                rbx_dom::Variant::Bool(on) => Some(*on),
                _ => None,
            }
        });
        let height = f32::from(view.size.height);
        let (x, y) = match top {
            // A gizmo's handles stand above the selection: the bar waits
            // over the tool pill instead, where the thumb already is.
            Some(at) if self.transform.tool != Tool::Select => (
                f32::from(at.x),
                height - 16. - (TARGET + 8.) - BAR_GAP - (TARGET + 8.),
            ),
            Some(at) => (f32::from(at.x), f32::from(at.y) - TARGET - BAR_GAP),
            // Off screen or behind the camera: along the top.
            None => (f32::from(view.size.width) / 2., 12.),
        };
        let width = f32::from(view.size.width);
        let left = (x - BAR_WIDTH / 2.).clamp(8., (width - BAR_WIDTH - 8.).max(8.));
        let top = y.clamp(8., (height - TARGET * 2. - 40.).max(8.));
        let button = |id: &'static str, name: IconName, on: bool| touch_button(id, name, on);
        Some(
            h_flex()
                .id("m-context-bar")
                .occlude()
                .absolute()
                .left(px(left))
                .top(px(top))
                .p(px(4.))
                .gap(px(2.))
                .rounded(tokens::radius_container())
                .bg(tokens::field_select())
                .shadow(tokens::elevation())
                .child(
                    button("m-dup", IconName::CopyPlus, false)
                        .on_click(cx.listener(|shell, _, _, cx| shell.duplicate_selected(cx))),
                )
                .child(
                    button("m-del", IconName::Trash, false)
                        .on_click(cx.listener(|shell, _, _, cx| shell.delete_selected(cx))),
                )
                .children(anchored.map(|on| {
                    button("m-anchor", IconName::Anchor, on).on_click(cx.listener(
                        move |shell, _, _, cx| {
                            shell.commit_row("Anchored", if on { "false" } else { "true" }, cx);
                            cx.notify();
                        },
                    ))
                }))
                .child(
                    button("m-color", IconName::Palette, false).on_click(cx.listener(
                        |shell, _, _, cx| shell.m_open_sheet(Sheet::Color("Color".into()), cx),
                    )),
                )
                .child(
                    button("m-more", IconName::Ellipsis, false).on_click(
                        cx.listener(|shell, _, _, cx| shell.m_open_sheet(Sheet::More, cx)),
                    ),
                )
                .with_animation(
                    "m-context-in",
                    Animation::new(SLIDE).with_easing(tokens::easing_soft),
                    |this, delta| this.opacity(delta),
                )
                .into_any_element(),
        )
    }

    /// Select, Move, Rotate, Scale and Insert, centred at the bottom of the
    /// view. Holding the pill opens the tool options.
    fn m_tool_pill(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.transform.tool;
        let spots = self.mobile.walk.spots();
        let shell = cx.entity().downgrade();
        let pill = Rc::new(Cell::new(None::<Bounds<Pixels>>));
        let measured = pill.clone();
        let hold = canvas(
            move |bounds, _, _| measured.set(Some(bounds)),
            move |_, _, window, _| {
                let shell = shell.clone();
                let pill = pill.clone();
                window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                    let inside = pill
                        .get()
                        .is_some_and(|b| b.contains(&event.start_position));
                    if phase != DispatchPhase::Bubble
                        || event.phase != TouchPhase::Started
                        || !inside
                    {
                        return;
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    let _ =
                        shell.update(cx, |shell, cx| shell.m_open_sheet(Sheet::ToolOptions, cx));
                });
            },
        )
        .absolute()
        .inset_0();
        div()
            .absolute()
            .bottom(px(16.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                h_flex()
                    .id("m-tools")
                    .occlude()
                    .relative()
                    .p(px(4.))
                    .gap(px(2.))
                    .rounded(px(TARGET / 2. + 4.))
                    .bg(tokens::field_select())
                    .shadow(tokens::elevation())
                    .children(TOOLS.into_iter().map(|tool| {
                        let on = current == tool;
                        div()
                            .id(("m-tool", tool as usize))
                            .relative()
                            .size(px(TARGET))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(TARGET / 2.))
                            .when(on, |this| this.bg(tokens::check_on()))
                            .active(|this| this.bg(tokens::hover()))
                            .child(icon(
                                tool_icon(tool),
                                20.,
                                if on { rgb(0xffffff) } else { tokens::text() },
                            ))
                            .child(walkthrough::measure(&spots, Spot::Tool(tool as usize)))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.transform_action(Action::Use(tool), cx);
                            }))
                    }))
                    .child(div().w(px(1.)).h(px(28.)).mx(px(2.)).bg(tokens::border()))
                    .child(
                        div()
                            .id("m-insert")
                            .size(px(TARGET))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(TARGET / 2.))
                            .active(|this| this.bg(tokens::hover()))
                            .child(icon(IconName::Plus, 20., tokens::text()))
                            .on_click(cx.listener(|shell, _, _, cx| {
                                shell.insert_part_in_view("Part", None, cx);
                            })),
                    )
                    .child(hold),
            )
    }
}
