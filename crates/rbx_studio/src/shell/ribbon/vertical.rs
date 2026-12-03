//! The ribbon on a side of the window. The same groups and the same
//! buttons, not a second set: each group wraps its buttons into rows as
//! tall as the top ribbon's buttons, the groups stack down a column a tile
//! and a stack wide, a hairline between them, and the column scrolls with
//! a chevron at each end that has more, as the top ribbon does sideways.
//! The category tabs sit above it as a grid of equal cells.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::tokens;

/// The column's side padding.
const PAD: f32 = 8.;

/// How wide a side ribbon is, padding included, from the button sizes it
/// has to hold: a tile beside a stack (Home's Copy and its three rows, the
/// widest pair any tab puts side by side), so two plain tiles share a row
/// and a stack never has to be cut.
pub(in crate::shell) fn column_width(tile: f32, stack: f32) -> f32 {
    tile + stack + 2. * PAD
}

/// The category tabs as a grid in `inner` pixels: as many columns as
/// cells at least `cell` wide fit (one at the least), and the rows `count`
/// tabs then need.
pub(in crate::shell) fn tab_grid(count: usize, inner: f32, cell: f32) -> (usize, usize) {
    let columns = ((inner / cell).floor() as usize).max(1);
    (columns, count.div_ceil(columns))
}

/// The row height a wrapped button gets: the top ribbon's, less its padding.
fn row_height() -> Pixels {
    tokens::ribbon_height() - px(20.)
}

/// One group's buttons, wrapped. Each sits in a box of the strip's height
/// so a tile's `h_full` and a stack's three rows measure what they do on
/// the top ribbon.
pub(super) fn group(items: Vec<AnyElement>, gap: Pixels) -> AnyElement {
    h_flex()
        .w_full()
        .flex_none()
        .flex_wrap()
        .justify_center()
        .gap(gap)
        .children(items.into_iter().map(|item| {
            div()
                .flex_none()
                .h(row_height())
                .flex()
                .items_center()
                .child(item)
        }))
        .into_any_element()
}

/// Between two groups: the top ribbon's hairline, laid flat.
pub(super) fn separator() -> AnyElement {
    div()
        .flex_none()
        .self_center()
        .h(px(1.))
        .w(tokens::separator_height())
        .bg(tokens::border())
        .into_any_element()
}

/// The column the groups go down.
pub(super) fn strip() -> Stateful<Div> {
    v_flex()
        .id("ribbon")
        .size_full()
        .overflow_y_scroll()
        .px(px(PAD))
        .py(px(10.))
        .gap(px(10.))
        .bg(tokens::chrome())
}

#[cfg(test)]
mod tests {
    use super::{column_width, tab_grid};

    #[test]
    fn a_side_ribbon_holds_a_tile_beside_a_stack_at_every_scale() {
        // The default theme's 56px tile and 100px stack, at 1x and 1.25x.
        assert_eq!(column_width(56., 100.), 172.);
        assert_eq!(column_width(70., 125.), 211.);
        // Two plain tiles always fit one row: a stack is wider than a tile.
        let inner = column_width(56., 100.) - 16.;
        assert!(2. * 56. + 5. <= inner);
    }

    #[test]
    fn the_tabs_fill_whole_rows_and_never_vanish() {
        assert_eq!(tab_grid(7, 156., 72.), (2, 4));
        assert_eq!(tab_grid(7, 195., 72.), (2, 4));
        assert_eq!(tab_grid(7, 230., 72.), (3, 3));
        // A cell wider than the column still leaves one column.
        assert_eq!(tab_grid(7, 40., 72.), (1, 7));
        assert_eq!(tab_grid(0, 156., 72.), (2, 0));
    }
}
