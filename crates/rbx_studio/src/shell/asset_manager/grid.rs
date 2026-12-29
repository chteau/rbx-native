//! Where things are in the grid: how many tiles fit a row, which rows hold
//! what, and where an arrow key goes. Only the rows on screen are built, so
//! ten thousand assets cost what a screenful does.

use std::ops::Range;

/// The room between two tiles, and at the grid's sides.
pub(super) const GAP: f32 = 8.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Grid {
    pub(super) columns: usize,
    pub(super) count: usize,
}

/// A keyboard move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Left,
    Right,
    Up,
    Down,
    /// A screenful of this many rows.
    PageUp(usize),
    PageDown(usize),
    First,
    Last,
}

/// How many tiles `tile` wide fit in `width`, one at the least.
pub(super) fn columns(width: f32, tile: f32) -> usize {
    ((width - GAP) / (tile + GAP)).floor().max(1.) as usize
}

impl Grid {
    pub(super) fn rows(self) -> usize {
        self.count.div_ceil(self.columns)
    }

    /// The items in `row`.
    pub(super) fn items(self, row: usize) -> Range<usize> {
        let start = (row * self.columns).min(self.count);
        start..(start + self.columns).min(self.count)
    }

    pub(super) fn row_of(self, item: usize) -> usize {
        item / self.columns
    }

    /// Where the cursor goes from `at`; with none yet, to the first item.
    /// Nothing to be on is `None`.
    pub(super) fn moved(self, at: Option<usize>, step: Step) -> Option<usize> {
        let last = self.count.checked_sub(1)?;
        let Some(at) = at else {
            return Some(match step {
                Step::Last => last,
                _ => 0,
            });
        };
        let up = |rows: usize| match at.checked_sub(rows * self.columns) {
            Some(above) => above,
            // Less than that above: the top row, same column.
            None => at % self.columns,
        };
        let down = |rows: usize| {
            let below = at + rows * self.columns;
            match below <= last {
                true => below,
                // The last row may be short, or already this one.
                false if self.row_of(at) == self.row_of(last) => at,
                false => {
                    let same = (self.rows() - 1) * self.columns + at % self.columns;
                    same.min(last)
                }
            }
        };
        Some(match step {
            Step::Left => at.saturating_sub(1),
            Step::Right => (at + 1).min(last),
            Step::Up => up(1),
            Step::Down => down(1),
            Step::PageUp(rows) => up(rows.max(1)),
            Step::PageDown(rows) => down(rows.max(1)),
            Step::First => 0,
            Step::Last => last,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: Grid = Grid {
        columns: 4,
        count: 10,
    };

    #[test]
    fn a_row_holds_what_fits_and_the_last_one_what_is_left() {
        assert_eq!(columns(8. + 4. * 104., 96.), 4);
        assert_eq!(columns(8. + 4. * 104. - 1., 96.), 3);
        assert_eq!(columns(10., 96.), 1);
        assert_eq!(GRID.rows(), 3);
        assert_eq!(GRID.items(1), 4..8);
        assert_eq!(GRID.items(2), 8..10);
        assert!(GRID.items(3).is_empty());
        let none = Grid { count: 0, ..GRID };
        assert_eq!(none.rows(), 0);
        assert!(none.items(0).is_empty());
    }

    #[test]
    fn a_screenful_of_ten_thousand_is_only_that_screenful() {
        let grid = Grid {
            columns: 8,
            count: 10_000,
        };
        assert_eq!(grid.rows(), 1250);
        let seen: usize = (600..606).map(|row| grid.items(row).len()).sum();
        assert_eq!(seen, 48);
    }

    #[test]
    fn arrows_stay_in_the_column_and_inside_the_grid() {
        assert_eq!(GRID.moved(Some(5), Step::Up), Some(1));
        assert_eq!(GRID.moved(Some(1), Step::Up), Some(1));
        assert_eq!(GRID.moved(Some(5), Step::Down), Some(9));
        // Nothing under column 3 in the short last row.
        assert_eq!(GRID.moved(Some(7), Step::Down), Some(9));
        assert_eq!(GRID.moved(Some(8), Step::Down), Some(8));
        assert_eq!(GRID.moved(Some(9), Step::Right), Some(9));
        assert_eq!(GRID.moved(Some(0), Step::Left), Some(0));
        assert_eq!(GRID.moved(Some(1), Step::PageDown(9)), Some(9));
        assert_eq!(GRID.moved(Some(9), Step::PageUp(9)), Some(1));
        assert_eq!(GRID.moved(None, Step::Down), Some(0));
        assert_eq!(GRID.moved(None, Step::Last), Some(9));
        assert_eq!(Grid { count: 0, ..GRID }.moved(None, Step::Down), None);
    }
}
