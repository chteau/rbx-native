//! What the ribbon shows when a tab's buttons don't fit the window. First
//! this editor's own extras fold into a More dropdown (`layout::compacted`);
//! Studio's own buttons stay full tiles, as Studio 0.748's ribbon keeps
//! them at any width. Past that, the strip scrolls like Studio's: the wheel
//! moves it sideways, and a chevron at each end that has more past it
//! scrolls it by most of its width.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::Shell;
use crate::tokens;

/// The strip's scroll position, and the tab it belongs to: another tab
/// starts at its beginning.
#[derive(Default)]
pub(in crate::shell) struct RibbonScroll {
    handle: ScrollHandle,
    tab: super::Tab,
    /// Keyed by tab and by whether the ribbon is a side column, which
    /// measures its height rather than its width.
    fits: Rc<RefCell<HashMap<(super::Tab, bool), Fit>>>,
}

/// How tight a tab is drawn, and how wide each looser step measured: the
/// step back is taken once the window has room for it again, so a window
/// on the edge doesn't flip between two steps every frame. The widths hold
/// for one UI scale, the tile width they were measured at.
#[derive(Default, Clone, Copy)]
struct Fit {
    level: u8,
    widths: [Option<Pixels>; 4],
    unit: Pixels,
}

impl RibbonScroll {
    /// The compaction step `tab` is drawn at.
    pub(in crate::shell) fn level(&self, tab: super::Tab, side: bool) -> u8 {
        self.fits
            .borrow()
            .get(&(tab, side))
            .map_or(0, |fit| fit.level)
    }
}

/// One step tighter or looser, from the strip's last layout (`room` wide,
/// its content `past` beyond that, at tile width `unit`), or none.
fn refit(fit: &mut Fit, room: Pixels, past: Pixels, unit: Pixels, levels: u8) -> bool {
    let mut changed = false;
    if fit.unit != unit {
        changed = fit.level > 0;
        *fit = Fit {
            unit,
            ..Fit::default()
        };
    }
    if room <= px(0.) {
        return changed;
    }
    let level = usize::from(fit.level);
    if past > px(0.5) && fit.level < levels {
        fit.widths[level] = Some(room + past);
        fit.level += 1;
        true
    } else if level > 0 && fit.widths[level - 1].is_some_and(|width| width <= room) {
        fit.level -= 1;
        true
    } else {
        changed
    }
}

/// Along the strip: its width, or a side column's height.
fn along(point: Point<Pixels>, side: bool) -> Pixels {
    match side {
        true => point.y,
        false => point.x,
    }
}

fn length(size: Size<Pixels>, side: bool) -> Pixels {
    match side {
        true => size.height,
        false => size.width,
    }
}

/// Which ends have buttons past them, from the strip's last layout.
fn hidden(handle: &ScrollHandle, side: bool) -> (bool, bool) {
    let scrolled = -along(handle.offset(), side);
    let max = along(handle.max_offset(), side);
    (scrolled > px(0.5), scrolled < max - px(0.5))
}

impl Shell {
    /// `strip` (the scrolling row of groups, or a side ribbon's column)
    /// with its chevrons.
    pub(super) fn ribbon_with_overflow(
        &mut self,
        strip: Stateful<Div>,
        side: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.ribbon_scroll.tab != self.ribbon_tab {
            self.ribbon_scroll.tab = self.ribbon_tab;
            self.ribbon_scroll.handle.set_offset(Point::default());
        }
        let handle = self.ribbon_scroll.handle.clone();
        let shown = hidden(&handle, side);
        let (left, right) = shown;
        let watch = handle.clone();
        let fits = self.ribbon_scroll.fits.clone();
        let tab = self.ribbon_tab;
        let levels = super::layout::compact_levels(tab);
        let shell = cx.entity_id();
        div()
            .relative()
            .w_full()
            .map(|this| match side {
                true => this.flex_1().min_h_0(),
                false => this.flex_none(),
            })
            .child(strip.track_scroll(&handle))
            .when(left, |this| this.child(chevron(&handle, false, side)))
            .when(right, |this| this.child(chevron(&handle, true, side)))
            // The overflow is only known once the strip is laid out, and
            // changes with the window's width: draw again whenever it no
            // longer matches the chevrons drawn.
            .child(
                canvas(
                    move |_, window, cx| {
                        let refitted = refit(
                            fits.borrow_mut().entry((tab, side)).or_default(),
                            length(watch.bounds().size, side),
                            along(watch.max_offset(), side),
                            tokens::tile_width(),
                            levels,
                        );
                        if refitted {
                            watch.set_offset(Point::default());
                        }
                        // Another page to build (or other chevrons), not
                        // only to paint: the shell's view is cached. After
                        // this frame, as GPUI drops a refresh asked for
                        // mid-draw, which left the last step's chevron up
                        // until something else redrew.
                        if refitted || hidden(&watch, side) != shown {
                            window.defer(cx, move |window, cx| {
                                cx.notify(shell);
                                window.refresh();
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_0(),
            )
            .into_any_element()
    }
}

fn chevron(handle: &ScrollHandle, forward: bool, side: bool) -> Stateful<Div> {
    let handle = handle.clone();
    let icon = match (side, forward) {
        (false, false) => IconName::ChevronLeft,
        (false, true) => IconName::ChevronRight,
        (true, false) => IconName::ChevronUp,
        (true, true) => IconName::ChevronDown,
    };
    div()
        .id(if forward {
            "ribbon-more-right"
        } else {
            "ribbon-more-left"
        })
        .absolute()
        .map(|this| match (side, forward) {
            (false, _) => this.top_0().bottom(px(1.)).w(px(22.)),
            (true, _) => this.left_0().right_0().h(px(22.)),
        })
        .map(|this| match (side, forward) {
            (false, true) => this.right_0().border_l_1(),
            (false, false) => this.left_0().border_r_1(),
            (true, true) => this.bottom_0().border_t_1(),
            (true, false) => this.top_0().border_b_1(),
        })
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        // Over the strip's edge buttons: a click is the chevron's alone.
        .occlude()
        .bg(tokens::chrome())
        .border_color(tokens::border())
        .text_color(tokens::text_label())
        .hover(|this| this.bg(tokens::hover()).text_color(tokens::text_full()))
        .tooltip(move |window, cx| {
            super::super::tooltip::text(t!("ribbon3-more-buttons"), window, cx)
        })
        .child(Icon::new(icon).size(px(14.)))
        .on_click(move |_, window, _| {
            let step = length(handle.bounds().size, side) * 0.6;
            let max = along(handle.max_offset(), side);
            let mut offset = handle.offset();
            let now = -along(offset, side);
            let scrolled = if forward {
                (now + step).min(max)
            } else {
                (now - step).max(px(0.))
            };
            match side {
                true => offset.y = -scrolled,
                false => offset.x = -scrolled,
            }
            handle.set_offset(offset);
            window.refresh();
        })
}

#[cfg(test)]
mod tests {
    use super::{refit, Fit};
    use gpui_kit::px;

    #[test]
    fn a_page_tightens_until_it_fits_and_loosens_once_there_is_room() {
        let unit = px(60.);
        let mut fit = Fit {
            unit,
            ..Fit::default()
        };
        // 1900 wide in a 1500 window: one step, then another.
        assert!(refit(&mut fit, px(1500.), px(400.), unit, 2));
        assert!(refit(&mut fit, px(1500.), px(100.), unit, 2));
        assert_eq!(fit.level, 2);
        // Fits now, and the step back (1600) still doesn't.
        assert!(!refit(&mut fit, px(1500.), px(0.), unit, 2));
        // No step past the last: the chevrons take it from there.
        assert!(!refit(&mut fit, px(1200.), px(200.), unit, 2));
        // A wider window has room for each looser step in turn.
        assert!(refit(&mut fit, px(1700.), px(0.), unit, 2));
        assert_eq!(fit.level, 1);
        assert!(refit(&mut fit, px(1950.), px(0.), unit, 2));
        assert_eq!(fit.level, 0);
    }

    #[test]
    fn another_ui_scale_measures_again_from_the_full_page() {
        let mut fit = Fit {
            unit: px(60.),
            ..Fit::default()
        };
        refit(&mut fit, px(1500.), px(400.), px(60.), 2);
        assert!(refit(&mut fit, px(1500.), px(0.), px(48.), 2));
        assert_eq!(fit.level, 0);
        assert_eq!(fit.widths, [None; 4]);
        // And tightens on the same frame when the full page doesn't fit.
        assert!(refit(&mut fit, px(1500.), px(300.), px(60.), 2));
        assert_eq!(fit.level, 1);
    }
}
