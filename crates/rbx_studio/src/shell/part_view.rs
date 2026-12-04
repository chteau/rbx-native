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

use super::layout::Edge;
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

#[cfg(test)]
mod tests;
