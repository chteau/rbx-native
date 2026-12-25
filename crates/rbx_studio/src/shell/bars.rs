//! The ribbon wherever it is put, and the user's own toolbars.
//!
//! Both are bars: they sit on an edge of the window (above the docks, below
//! them, or down either side) or float over it, and both move the same
//! ways: dragged by their grip onto one of the drop targets that show
//! while a bar is held (let go anywhere else and it floats there), from a
//! right-click on the bar, or from View › Ribbon and the toolbar editor.
//! Where each one is belongs to the dock layout (`layout::Bars`), so a
//! named layout keeps its own ribbon place and toolbars.
//!
//! A toolbar button is a palette command (`palette::Command`) named by its
//! label, run through the same `Shell::run_registry_command` a palette row is, so a
//! toolbar can hold anything the palette lists, greyed for the same reason
//! the palette greys it.

mod commands;
mod context;
mod editor;
mod frame;
mod strip;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::layout::{clamp_float, BarPlace};
use super::Shell;
use crate::tokens;

pub(super) use editor::ToolbarEditor;

thread_local! {
    /// The label of the ribbon tile a right-click went down on, set by the
    /// tile and taken by the ribbon's own listener a moment later in the
    /// same event (children see it first), which is how the ribbon's menu
    /// knows which command to offer for a toolbar.
    static TILE: RefCell<Option<SharedString>> = const { RefCell::new(None) };
}

pub(super) fn note_tile(label: SharedString) {
    TILE.with(|tile| *tile.borrow_mut() = Some(label));
}

/// Which bar a gesture is about.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum BarId {
    Ribbon,
    Toolbar(String),
}

impl BarId {
    fn name(&self) -> SharedString {
        match self {
            BarId::Ribbon => "Ribbon".into(),
            BarId::Toolbar(name) => name.clone().into(),
        }
    }
}

/// The bar a drag is carrying, and its ghost under the pointer.
#[derive(Clone)]
pub(super) struct DraggedBar(BarId);

impl Render for DraggedBar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap(px(6.))
            .px(px(10.))
            .h(px(28.))
            .items_center()
            .rounded(tokens::radius())
            .bg(tokens::chrome())
            .border_1()
            .border_color(tokens::accent_line())
            .shadow(tokens::elevation())
            .text_size(tokens::text_sm())
            .text_color(tokens::text_full())
            .child(Icon::new(IconName::GripVertical).size(px(12.)))
            .child(match &self.0 {
                BarId::Ribbon => SharedString::from(t!("bars-ribbon")),
                toolbar => toolbar.name(),
            })
            .opacity(0.9)
    }
}

/// What the right-click menu was opened on.
#[derive(Debug, Clone, PartialEq)]
enum MenuTarget {
    /// The ribbon, and the tile under the pointer if there was one.
    Ribbon(Option<SharedString>),
    /// A toolbar, and the button under the pointer if there was one.
    Toolbar(String, Option<usize>),
}

/// The bars' own transient state: the open right-click menu, the bar
/// being dragged, and the toolbar editor.
#[derive(Default)]
pub(super) struct BarsUi {
    menu: Option<(Point<Pixels>, MenuTarget)>,
    dragging: Option<BarId>,
    /// Where in its grip the dragged bar was picked up, so a floating bar
    /// lands under the pointer the way it was held.
    grab: Point<Pixels>,
    pub(super) editor: Option<ToolbarEditor>,
    /// The editor asked for, on this toolbar (or the first), opened by the
    /// next render.
    requested: Option<Option<String>>,
    /// The frame's registry in English, row for row: toolbars save commands
    /// by their English label, whatever the UI language.
    saved: RefCell<Vec<super::palette::Command>>,
    /// Each floating bar's size when it was last laid out, by name.
    sizes: Rc<RefCell<HashMap<SharedString, Size<Pixels>>>>,
}

/// The grip a bar is dragged by: dots across a side bar's top, down a
/// docked bar's left end.
pub(super) fn grip(bar: BarId, side: bool, cx: &mut Context<Shell>) -> Stateful<Div> {
    let shell = cx.entity().downgrade();
    let size = tokens::hit_target();
    div()
        .id(SharedString::from(format!("bar-grip-{}", bar.name())))
        .flex_none()
        .map(|this| match side {
            true => this.w_full().h(px(14.)),
            false => this.w(px(14.)).h(size),
        })
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::radius())
        .cursor(CursorStyle::OpenHand)
        .text_color(tokens::text_muted())
        .hover(|this| {
            tokens::hover_fx(this)
                .text_color(tokens::text_full())
                .bg(tokens::hover())
        })
        .child(
            Icon::new(match side {
                true => IconName::GripHorizontal,
                false => IconName::GripVertical,
            })
            .size(px(12.)),
        )
        .tooltip(move |window, cx| super::tooltip::text(t!("bars-grip-tooltip"), window, cx))
        .on_drag(DraggedBar(bar), move |dragged, offset, _, cx| {
            let carried = dragged.0.clone();
            if let Some(shell) = shell.upgrade() {
                shell.update(cx, |shell, cx| {
                    shell.bars_ui.dragging = Some(carried);
                    shell.bars_ui.grab = offset;
                    cx.notify();
                });
            }
            cx.new(|_| dragged.clone())
        })
}

impl Shell {
    /// Puts a bar on `place`, from a drop target, its menu or View › Ribbon.
    pub(super) fn place_bar(&mut self, bar: &BarId, place: BarPlace, cx: &mut Context<Self>) {
        let bars = self.layout.bars_mut();
        match bar {
            BarId::Ribbon => bars.ribbon = place,
            BarId::Toolbar(name) => bars.place(name, place),
        }
        self.bars_ui.dragging = None;
        self.save_settings();
        cx.notify();
    }

    /// View › Ribbon's entries, which have no `Window` to hand.
    pub(crate) fn place_ribbon(&mut self, place: BarPlace, cx: &mut Context<Self>) {
        self.place_bar(&BarId::Ribbon, place, cx);
    }

    /// A bar let go over no drop target: it floats with its grip under the
    /// pointer, the way it was held.
    fn float_bar(&mut self, bar: &BarId, window: &Window, cx: &mut Context<Self>) {
        let corner = window.mouse_position() - self.bars_ui.grab - point(px(4.), px(4.));
        let at = (f32::from(corner.x), f32::from(corner.y));
        let bars = self.layout.bars_mut();
        match bar {
            BarId::Ribbon => {
                bars.ribbon = BarPlace::Floating;
                bars.ribbon_at = at;
            }
            BarId::Toolbar(name) => bars.float_at(name, at),
        }
        self.bars_ui.dragging = None;
        self.save_settings();
        cx.notify();
    }

    /// Mouse-up anywhere ends a bar drag nothing claimed (released outside
    /// the window, where no drop is reported).
    pub(super) fn end_bar_drag(&mut self, cx: &mut Context<Self>) {
        if self.bars_ui.dragging.take().is_some() {
            cx.notify();
        }
    }

    /// Takes a dropped bar anywhere a drop target isn't: the window root's
    /// drop handler.
    pub(super) fn drop_bar_anywhere(
        &mut self,
        dragged: &DraggedBar,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.float_bar(&dragged.0, window, cx);
    }

    /// The four drop targets a held bar can be let go on, one per edge,
    /// each lit while the bar is over it. Only while a bar is held.
    pub(super) fn bar_drop_zones(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.bars_ui.dragging.as_ref()?;
        let size = window.viewport_size();
        let band = px(64.);
        let zone = |place: BarPlace| {
            let (long_w, long_h) = (size.width * 0.5, size.height * 0.5);
            div()
                .id(SharedString::from(format!("bar-drop-{}", place.key())))
                .absolute()
                .map(|this| match place {
                    BarPlace::Top => this
                        .top(tokens::topbar_height() + px(8.))
                        .left(size.width * 0.25)
                        .w(long_w)
                        .h(band),
                    BarPlace::Bottom => this
                        .bottom(px(8.))
                        .left(size.width * 0.25)
                        .w(long_w)
                        .h(band),
                    BarPlace::Left => this.left(px(8.)).top(size.height * 0.25).h(long_h).w(band),
                    _ => this.right(px(8.)).top(size.height * 0.25).h(long_h).w(band),
                })
                .flex()
                .items_center()
                .justify_center()
                .rounded(tokens::radius())
                .border_1()
                .border_color(tokens::accent_line())
                .bg(tokens::accent_soft())
                .text_size(tokens::text_sm())
                .text_color(tokens::text_full())
                .child(place.label())
                .drag_over::<DraggedBar>(|style, _, _, _| style.bg(tokens::selection()))
                .on_drop(cx.listener(move |shell, dragged: &DraggedBar, _, cx| {
                    shell.place_bar(&dragged.0, place, cx);
                }))
                .with_animation(
                    SharedString::from(format!("bar-drop-in-{}", place.key())),
                    Animation::new(tokens::DURATION_MENU).with_easing(tokens::easing_soft),
                    |this, delta| this.opacity(delta),
                )
        };
        Some(
            div()
                .absolute()
                .size_full()
                .children(
                    [
                        BarPlace::Top,
                        BarPlace::Bottom,
                        BarPlace::Left,
                        BarPlace::Right,
                    ]
                    .map(zone),
                )
                .into_any_element(),
        )
    }

    /// Makes a toolbar (holding `first`, if given) under the ribbon.
    pub(crate) fn new_toolbar(&mut self, first: Option<String>, cx: &mut Context<Self>) {
        let bars = self.layout.bars_mut();
        let name = bars.create();
        if let Some(command) = first {
            bars.add(&name, &command);
        }
        self.save_settings();
        cx.notify();
    }

    /// What sits on the top or bottom edge, outside in: on top the ribbon
    /// then the toolbars under it, at the bottom the toolbars then the
    /// ribbon, so the ribbon is always the outermost.
    pub(super) fn bars_across(
        &mut self,
        place: BarPlace,
        registry: &[super::palette::Command],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        // On top, its tabs are in the play bar above it (`play_bar`).
        let ribbon = (self.layout.bars().ribbon == place).then(|| match place {
            BarPlace::Top => vec![self.ribbon(place, cx)],
            _ => vec![self.ribbon_tabs(false, cx), self.ribbon(place, cx)],
        });
        let toolbars = self.toolbar_row(place, registry, cx);
        match place {
            BarPlace::Bottom => toolbars
                .into_iter()
                .chain(ribbon.into_iter().flatten())
                .collect(),
            _ => ribbon.into_iter().flatten().chain(toolbars).collect(),
        }
    }

    /// What sits down one side, outside in: the ribbon, then the toolbars.
    pub(super) fn bars_down(
        &mut self,
        place: BarPlace,
        registry: &[super::palette::Command],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let ribbon = (self.layout.bars().ribbon == place).then(|| self.side_ribbon(place, cx));
        let toolbars = self.toolbar_column(place, registry, cx);
        match place {
            BarPlace::Right => toolbars.into_iter().chain(ribbon).collect(),
            _ => ribbon.into_iter().chain(toolbars).collect(),
        }
    }

    /// The registry, built only when some toolbar has a button to resolve.
    pub(super) fn toolbar_registry(&self) -> Vec<super::palette::Command> {
        let any = self
            .layout
            .bars()
            .toolbars
            .iter()
            .any(|toolbar| !toolbar.commands.is_empty());
        match any || self.bars_ui.editor.is_some() {
            true => {
                *self.bars_ui.saved.borrow_mut() =
                    crate::i18n::in_source(|| self.command_registry());
                self.command_registry()
            }
            false => Vec::new(),
        }
    }

    /// The row of `registry`, in the UI's language, that a toolbar saved as
    /// `label`.
    fn saved_command<'a>(
        &self,
        registry: &'a [super::palette::Command],
        label: &str,
    ) -> Option<&'a super::palette::Command> {
        let saved = self.bars_ui.saved.borrow();
        let found = commands::find(&saved, label)?;
        let index = saved.iter().position(|row| std::ptr::eq(row, found))?;
        registry.get(index)
    }

    /// Where a floating bar's corner is drawn: its saved place pulled back
    /// so the whole bar, as big as it last measured, is inside a window
    /// that may have shrunk since.
    fn float_corner(&self, bar: &BarId, at: (f32, f32), window: &Window) -> Point<Pixels> {
        let size = window.viewport_size();
        let measured = self.bars_ui.sizes.borrow().get(&bar.name()).copied();
        let (w, h) = measured.map_or((120., 48.), |m| (f32::from(m.width), f32::from(m.height)));
        let (x, y) = clamp_float(at, (w, h), (f32::from(size.width), f32::from(size.height)));
        point(px(x), px(y))
    }

    /// Measures a floating bar as it is laid out, for [`Self::float_corner`]
    /// on the next frame; a new size draws once more so the bar moves back
    /// inside straight away.
    fn measure_float(&self, bar: &BarId, cx: &mut Context<Self>) -> impl IntoElement {
        let (sizes, key, shell) = (self.bars_ui.sizes.clone(), bar.name(), cx.entity_id());
        canvas(
            move |bounds, window, cx| {
                let old = sizes.borrow_mut().insert(key.clone(), bounds.size);
                if old != Some(bounds.size) {
                    window.defer(cx, move |window, cx| {
                        cx.notify(shell);
                        window.refresh();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

#[cfg(test)]
mod tests;
