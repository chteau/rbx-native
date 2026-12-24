//! Pictures side by side on one sheet, for the tools that answer several.

use image::{imageops, Rgba, RgbaImage};

/// One picture's size. Three across fit the 1568 px an assistant reads without
/// scaling down.
pub(super) const CELL: (u32, u32) = (512, 288);
const COLUMNS: u32 = 3;
const GAP: u32 = 8;

/// `cells` left to right, then down, in rows of [`COLUMNS`].
pub(super) fn join(cells: &[RgbaImage]) -> RgbaImage {
    let count = cells.len() as u32;
    let columns = count.clamp(1, COLUMNS);
    let rows = count.div_ceil(COLUMNS).max(1);
    let mut sheet = RgbaImage::from_pixel(
        columns * (CELL.0 + GAP) - GAP,
        rows * (CELL.1 + GAP) - GAP,
        Rgba([90, 90, 90, 255]),
    );
    for (cell, at) in cells.iter().zip(0..) {
        let (x, y) = (at % COLUMNS, at / COLUMNS);
        imageops::replace(
            &mut sheet,
            cell,
            i64::from(x * (CELL.0 + GAP)),
            i64::from(y * (CELL.1 + GAP)),
        );
    }
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_pictures_take_two_rows_in_reading_order() {
        let cell = |shade| RgbaImage::from_pixel(CELL.0, CELL.1, Rgba([shade, 0, 0, 255]));
        let sheet = join(&[cell(1), cell(2), cell(3), cell(4)]);
        assert_eq!(sheet.dimensions(), (3 * CELL.0 + 2 * GAP, 2 * CELL.1 + GAP));
        assert_eq!(sheet.get_pixel(CELL.0 + GAP, 0).0[0], 2);
        assert_eq!(sheet.get_pixel(0, CELL.1 + GAP).0[0], 4);
        assert_eq!(join(&[cell(1)]).dimensions(), CELL);
    }
}
