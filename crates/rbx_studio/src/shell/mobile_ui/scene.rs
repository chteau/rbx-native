//! The 3D view on touch: a ribbon group floating over the selection
//! (Duplicate, Delete, Anchor, Color, More) and the transform tools' group
//! along the bottom (Select, Move, Rotate, Scale, then Part). Holding the
//! tools opens their options: snapping and local or world axes.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::tokens;
use crate::transform::{Action, Tool};

use super::super::ribbon::{tool_accent, tool_icon};
use super::super::Shell;
use super::kit;
use super::sheets::Sheet;
use super::walkthrough::{self, Spot};
use super::SLIDE;

/// Air between the selection's top and the bar over it.
const BAR_GAP: f32 = 12.;

/// The tools in the group, Part after them.
const TOOLS: [Tool; 4] = [Tool::Select, Tool::Move, Tool::Rotate, Tool::Scale];

/// A floating group's height: a tile and the group's padding round it.
fn bar_height() -> f32 {
    f32::from(kit::target()) + 20.
}

impl Shell {
    pub(super) fn mobile_scene(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let spots = self.mobile.walk.spots();
        // A running game owns the view: no editing tools over it.
        let playing = self.mobile_playing();
        let bar = (!playing).then(|| self.m_context_bar(window, cx)).flatten();
        div()
            .relative()
            .size_full()
            .child(self.viewport(window, cx))
            .child(walkthrough::measure(&spots, Spot::Scene))
            .children(bar)
            .when(!playing, |this| this.child(self.m_tools(cx)))
            .into_any_element()
    }

    /// The group over the selection, where the view says the selection's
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
        let tiles = 4 + usize::from(anchored.is_some());
        let width = tiles as f32 * (f32::from(kit::target()) + 20.) + 10.;
        let height = f32::from(view.size.height);
        // Wide layouts float Undo, Redo and Play over the view's top: the
        // bar keeps under them.
        let floor = if self.mobile_upright() {
            8.
        } else {
            bar_height() + 16.
        };
        let (x, y) = match top {
            // A gizmo's handles stand above the selection: the bar waits
            // over the tools instead, where the thumb already is.
            Some(at) if self.transform.tool != Tool::Select => (
                f32::from(at.x),
                height - 12. - bar_height() - BAR_GAP - bar_height(),
            ),
            Some(at) => (f32::from(at.x), f32::from(at.y) - bar_height() - BAR_GAP),
            // Off screen, behind the camera or nothing in space (a
            // script, a folder): along the top.
            None => (f32::from(view.size.width) / 2., floor),
        };
        let view_width = f32::from(view.size.width);
        let left = (x - width / 2.).clamp(8., (view_width - width - 8.).max(8.));
        let top = y.clamp(floor, (height - bar_height() * 2. - 24.).max(floor));
        let tile = |id: &'static str, name: IconName, label: &'static str| {
            kit::tile(id, name, label).min_w(kit::target() + px(12.))
        };
        Some(
            kit::bar()
                .id("m-context-bar")
                .occlude()
                .absolute()
                .left(px(left))
                .top(px(top))
                .child(
                    tile("m-dup", IconName::CopyPlus, t!("menubar-duplicate"))
                        .on_click(cx.listener(|shell, _, _, cx| shell.duplicate_selected(cx))),
                )
                .child(
                    tile("m-del", IconName::Trash, t!("menubar-delete"))
                        .on_click(cx.listener(|shell, _, _, cx| shell.delete_selected(cx))),
                )
                .children(anchored.map(|on| {
                    super::super::Shell::lit(
                        tile("m-anchor", IconName::Anchor, t!("ribbon3-anchor")),
                        on,
                    )
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.commit_row("Anchored", if on { "false" } else { "true" }, cx);
                        cx.notify();
                    }))
                }))
                .child(
                    tile("m-color", IconName::Palette, t!("ribbon3-color")).on_click(cx.listener(
                        |shell, _, _, cx| shell.m_open_sheet(Sheet::Color("Color".into()), cx),
                    )),
                )
                .child(
                    tile("m-more", IconName::Ellipsis, t!("ribbon3-more")).on_click(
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

    /// Select, Move, Rotate, Scale and Part, centred along the bottom of the
    /// view, the active tool in its own accent as on the ribbon. Holding the
    /// group opens the tool options.
    fn m_tools(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.transform.tool;
        let spots = self.mobile.walk.spots();
        let shell = cx.entity().downgrade();
        let group = Rc::new(Cell::new(None::<Bounds<Pixels>>));
        let measured = group.clone();
        let hold = canvas(
            move |bounds, _, _| measured.set(Some(bounds)),
            move |_, _, window, _| {
                let shell = shell.clone();
                let group = group.clone();
                window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                    let inside = group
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
            .bottom(px(12.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                kit::bar()
                    .id("m-tools")
                    .occlude()
                    .relative()
                    .children(TOOLS.into_iter().map(|tool| {
                        let accent = (current == tool).then(|| tool_accent(tool));
                        kit::tool_tile(
                            ("m-tool", tool as usize),
                            tool_icon(tool),
                            tool.label(),
                            accent,
                        )
                        .min_w(kit::target() + px(12.))
                        .child(walkthrough::measure(&spots, Spot::Tool(tool as usize)))
                        .on_click(cx.listener(move |shell, _, _, cx| {
                            shell.transform_action(Action::Use(tool), cx);
                        }))
                    }))
                    .child(kit::bar_divider())
                    .child(
                        kit::tile("m-insert", IconName::Box, t!("ribbon3-part"))
                            .min_w(kit::target() + px(12.))
                            .on_click(cx.listener(|shell, _, _, cx| {
                                shell.insert_part_in_view("Part", None, cx);
                            })),
                    )
                    .child(hold),
            )
    }
}
