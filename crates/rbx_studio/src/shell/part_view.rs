//! The shell's big regions (each dock, the bars above the document, the
//! bars and Command Bar below it) as views of their own, drawn cached.
//!
//! The shell is the window's root view, and GPUI renders the root again for
//! every frame the window draws, a viewport frame included. Inline, every
//! region was rebuilt, laid out and painted with it, for regions nothing had
//! changed in. As a cached view a region is rebuilt only when something it
//! read while it rendered has changed: the shell itself, or any other entity
//! (see the `notified_entities` addition in the vendored `gpui-pre`), so it
//! renders the shell's own state through the very functions it always did,
//! and nothing about it has to be kept in step by hand.

use gpui_kit::*;

use super::layout::{Edge, Layout, Panel};
use super::Shell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Part {
    /// Dock `index` on an edge.
    Dock(Edge, usize),
    /// The title bar down to the toolbars docked above the document.
    Top,
    /// The toolbars docked below the document, and the Command Bar.
    Bottom,
}

impl Part {
    /// Where this region's stops go in the window's Tab order, see
    /// `roving::TabOrder::splice`.
    fn segment(self) -> u64 {
        match self {
            Part::Dock(edge, index) => edge as u64 * 1_000 + index as u64,
            Part::Top => 9_000,
            Part::Bottom => 9_001,
        }
    }
}

pub(super) struct PartView {
    shell: WeakEntity<Shell>,
    part: Part,
}

impl Render for PartView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let part = self.part;
        crate::workspace_view::dock_built();
        let content = self.shell.update(cx, |shell, cx| {
            shell.tab_order.enter(part.segment());
            let content = shell.part_content(part, window, cx);
            shell.tab_order.leave();
            content
        });
        let region = div().w_full().flex().flex_col().children(content.ok());
        match part {
            // Sized by the column it sits in, as the dock itself was inline.
            Part::Dock(..) => region.h_full(),
            Part::Top | Part::Bottom => region,
        }
    }
}

impl Shell {
    fn part_content(
        &mut self,
        part: Part,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match part {
            Part::Dock(edge, index) => {
                self.dock_group(edge, index, self.edge_collapsed(edge), window, cx)
            }
            Part::Top => self.top_region(window, cx),
            Part::Bottom => self.bottom_region(cx),
        }
    }

    /// `part`: a cached [`PartView`] where caching is safe, otherwise the
    /// region itself, built inline.
    ///
    /// Not while a game is embedded in the window: its popups' outlines are
    /// recorded as they are laid out (`gpui_base::occlusion`), and a reused
    /// region is not laid out again, so a menu opened from one would be left
    /// under the game's window.
    pub(super) fn part(
        &mut self,
        part: Part,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.play_embedding() {
            return self.part_content(part, window, cx);
        }
        self.tab_order.splice(part.segment());
        let shell = cx.weak_entity();
        let view = self
            .part_views
            .entry(part)
            .or_insert_with(|| cx.new(|_| PartView { shell, part }))
            .clone();
        match part {
            Part::Dock(..) => view
                .cached(StyleRefinement::default().flex_1().overflow_hidden())
                .into_any_element(),
            Part::Top | Part::Bottom => view
                .cached_to_content(StyleRefinement::default().w_full().flex_none())
                .into_any_element(),
        }
    }
}

impl Shell {
    /// Rebuilds the docks showing any of `panels` for the next frame, and
    /// only those: every dock and bar renders from the shell, so notifying
    /// the shell itself rebuilds them all, whichever one the change is in.
    /// `false` when none of them is on screen and nothing was rebuilt.
    ///
    /// Falls back to exactly that where there is no dock view to single
    /// out: for a panel floating in a window of its own, and while a game
    /// is embedded and the regions are built inline (see [`Shell::part`]).
    pub(super) fn refresh_panels(&mut self, panels: &[Panel], cx: &mut Context<Self>) -> bool {
        if panels.is_empty() {
            return false;
        }
        let floating = (self.layout.floating().iter()).any(|panel| panels.contains(panel));
        if floating || self.play_embedding() {
            cx.notify();
            return true;
        }
        let parts = showing(&self.layout, panels);
        self.rebuild(&parts, cx);
        !parts.is_empty()
    }

    /// Rebuilds the docks for the next frame, but for those showing a panel
    /// that keeps its own time ([`keeps_own_time`]), and leaves the bars
    /// above and below the document as they are, with the same fallback as
    /// [`Shell::refresh_panels`].
    pub(super) fn refresh_docks(&mut self, cx: &mut Context<Self>) {
        if !self.layout.floating().is_empty() || self.play_embedding() {
            cx.notify();
            return;
        }
        self.rebuild(&due(&self.layout), cx);
    }

    fn rebuild(&self, parts: &[Part], cx: &mut Context<Self>) {
        for view in parts.iter().filter_map(|part| self.part_views.get(part)) {
            view.update(cx, |_, cx| cx.notify());
        }
    }
}

/// Whether a run already rebuilds `panel` when what it shows changes: the
/// Explorer (see `explorer_lag`), the Output when something prints and the
/// Properties when the selection is written to. They are what most layouts
/// have open, and they were laid out again ten times a second with nothing
/// new in them, which a slow machine feels.
fn keeps_own_time(panel: Panel) -> bool {
    matches!(panel, Panel::Explorer | Panel::Output | Panel::Properties)
}

/// The docks a run's regular refresh rebuilds.
fn due(layout: &Layout) -> Vec<Part> {
    showing_where(layout, |panel| !keeps_own_time(panel))
}

/// The docks whose open tab is one of `panels`. A panel behind another tab
/// is not on screen, and its dock has nothing to rebuild.
fn showing(layout: &Layout, panels: &[Panel]) -> Vec<Part> {
    showing_where(layout, |panel| panels.contains(&panel))
}

fn showing_where(layout: &Layout, wanted: impl Fn(Panel) -> bool) -> Vec<Part> {
    let mut parts = Vec::new();
    for edge in Edge::ALL {
        for (index, group) in layout.groups(edge).iter().enumerate() {
            if group.active().is_some_and(&wanted) {
                parts.push(Part::Dock(edge, index));
            }
        }
    }
    parts
}

#[cfg(test)]
mod tests;
