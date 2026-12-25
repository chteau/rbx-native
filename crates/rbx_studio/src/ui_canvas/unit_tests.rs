//! The Offset/Scale switch, Alt's centred resize, zoom to selection, and
//! placing a box in a new parent.

use super::arrange::{place, Member};
use super::*;

#[test]
fn offset_moves_pixels_and_scale_moves_a_share_of_the_span() {
    let udim = [(0.25, 10), (0.0, 4)];
    assert_eq!(
        shifted_in(udim, [5.4, -2.0], Unit::Offset, [200.0, 100.0]),
        [(0.25, 15), (0.0, 2)]
    );
    assert_eq!(
        shifted_in(udim, [50.0, -25.0], Unit::Scale, [200.0, 100.0]),
        [(0.5, 10), (-0.25, 4)]
    );
    // No span to measure a share of: pixels, whatever the switch says.
    assert_eq!(
        shifted_in(udim, [5.0, 0.0], Unit::Scale, [0.0, 100.0]),
        [(0.25, 15), (0.0, 4)]
    );
}

#[test]
fn a_scale_keeps_four_places() {
    assert_eq!(round_scale(1.0 / 3.0), 0.3333);
    assert_eq!(round_scale(0.00004), 0.0);
}

#[test]
fn a_centred_resize_moves_both_sides_and_never_turns_the_box_inside_out() {
    let step = resize(Handle(1, 0), [100.0, 50.0], [10.0, 0.0], false);
    assert_eq!(
        centred(step, [100.0, 50.0]),
        Resize {
            grow: [20.0, 0.0],
            centre: [0.0, 0.0]
        }
    );
    let shrink = resize(Handle(1, 0), [100.0, 50.0], [-80.0, 0.0], false);
    assert_eq!(centred(shrink, [100.0, 50.0]).grow, [-100.0, 0.0]);
}

#[test]
fn framing_centres_a_box_and_may_zoom_past_one_to_one() {
    let rect = Rect {
        x: 100.0,
        y: 100.0,
        w: 50.0,
        h: 20.0,
    };
    let view = View::framing([400.0, 300.0], &rect, 50.0);
    assert_eq!(view.zoom, 6.0);
    assert_eq!(view.to_view(rect.centre()), [200.0, 150.0]);
}

#[test]
fn placing_a_box_keeps_it_where_it_is_in_the_mode_asked_for() {
    let member = Member {
        rect: Rect {
            x: 60.0,
            y: 30.0,
            w: 40.0,
            h: 20.0,
        },
        anchor: [0.5, 0.5],
        position: [(0.0, 0); 2],
        size: [(0.0, 0); 2],
        size_scale: 1.0,
        parent_scale: 1.0,
        size_axes: [0, 1],
    };
    let pixels = place(&member, [10.0, 10.0], [200.0, 100.0], [[false; 2]; 2]);
    assert_eq!(pixels, ([(0.0, 70), (0.0, 30)], [(0.0, 40), (0.0, 20)]));
    let scaled = place(&member, [10.0, 10.0], [200.0, 100.0], [[true; 2]; 2]);
    assert_eq!(scaled, ([(0.35, 0), (0.3, 0)], [(0.2, 0), (0.2, 0)]));
}

// Under a `UIScale` of 0.5 every offset is drawn at half size, so a box
// 40x20 on screen, 60 and 30 past the corner, is written twice as big.
// A scale is a share of the span either way.
#[test]
fn a_ui_scale_above_is_divided_back_out_of_the_pixels_written() {
    let member = Member {
        rect: Rect {
            x: 60.0,
            y: 30.0,
            w: 40.0,
            h: 20.0,
        },
        anchor: [0.0, 0.0],
        position: [(0.0, 0); 2],
        size: [(0.0, 0); 2],
        size_scale: 1.0,
        parent_scale: 0.5,
        size_axes: [0, 1],
    };
    let pixels = place(&member, [0.0, 0.0], [200.0, 100.0], [[false; 2]; 2]);
    assert_eq!(pixels, ([(0.0, 120), (0.0, 60)], [(0.0, 80), (0.0, 40)]));
    let scaled = place(&member, [0.0, 0.0], [200.0, 100.0], [[true; 2]; 2]);
    assert_eq!(scaled, ([(0.3, 0), (0.3, 0)], [(0.2, 0), (0.2, 0)]));
}

#[test]
fn a_fitted_canvas_is_drawn_whole_at_the_zoom_it_shows_at() {
    let view = View::fit([1000.0, 600.0], [1920.0, 1080.0], 24.0);
    let raster = view.raster([1000.0, 600.0], [1920.0, 1080.0], 2.0).unwrap();
    assert_eq!(raster.region, [0, 0, 1920, 1080]);
    assert_eq!(raster.scale, view.zoom * 2.0);
}

#[test]
fn a_zoomed_canvas_draws_only_what_the_panel_shows() {
    let panel = [800.0, 600.0];
    let view = View {
        zoom: 8.0,
        pan: [-4000.0, -2000.0],
    };
    let raster = view.raster(panel, [1920.0, 1080.0], 1.0).unwrap();
    // (4000 - 64) / 8 .. (4000 + 800 + 64) / 8 across, likewise down.
    assert_eq!(raster.region, [492, 242, 116, 91]);
    assert_eq!(raster.scale, 8.0);
    // About the panel and its margin in pixels, never the screen at 8x.
    let (width, height) = raster.target();
    assert!(width <= 800 + 2 * 64 + 8 && height <= 600 + 2 * 64 + 8);
}

#[test]
fn a_canvas_panned_out_of_the_panel_draws_nothing() {
    let view = View {
        zoom: 1.0,
        pan: [5000.0, 0.0],
    };
    assert_eq!(view.raster([800.0, 600.0], [1920.0, 1080.0], 1.0), None);
}
