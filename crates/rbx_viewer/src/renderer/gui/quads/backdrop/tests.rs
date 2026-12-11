//! Which `UIBlur`s Studio's budget keeps, and the quad one leaves.

use super::*;
use crate::scene::{GuiBlur, GuiElement, GuiRect};

fn blurred(x: f32, width: f32, height: f32) -> GuiElement {
    GuiElement {
        referent: rbx_dom::Ref::new(0),
        editable: Default::default(),
        rect: GuiRect {
            x,
            y: 0.0,
            width,
            height,
        },
        clip: None,
        rotation: 0.0,
        background: [1.0; 3],
        background_alpha: 0.0,
        border: None,
        image: None,
        border_inset: 0.0,
        z_index: 1,
        corner_radii: [0.0; 4],
        strokes: Vec::new(),
        shadows: Vec::new(),
        blur: Some(GuiBlur {
            strength: 2,
            color: [1.0; 3],
            alpha: 1.0,
            gradient: None,
        }),
        gradient: None,
        text: None,
        viewport: None,
        group: None,
        scroll: None,
        particles: Vec::new(),
    }
}

// Twelve small blurs: the two painted first (lowest) draw sharp, as the
// two lowest-ZIndex frames of twelve did in Studio.
#[test]
fn only_the_top_ten_blurs_draw() {
    let elements: Vec<_> = (0..12)
        .map(|i| blurred(i as f32 * 10.0, 8.0, 8.0))
        .collect();
    let keep = chosen(&elements, (200, 100));
    assert_eq!(keep[..2], [false, false]);
    assert!(keep[2..].iter().all(|&kept| kept));
}

// A full-screen blur under one covering half the screen and another small
// one goes past 1.5 screens and is dropped, as in Studio; alone, a frame
// far larger than the screen still blurs, only its on-screen part counts.
#[test]
fn blurs_past_one_and_a_half_screens_are_dropped_from_the_bottom() {
    let screen = (100, 100);
    let elements = [
        blurred(0.0, 1000.0, 1000.0),
        blurred(20.0, 30.0, 20.0),
        blurred(0.0, 50.0, 100.0),
    ];
    assert_eq!(chosen(&elements, screen), [false, true, true]);
    assert_eq!(chosen(&elements[..1], screen), [true]);
}

#[test]
fn a_transparent_or_offscreen_blur_takes_no_share() {
    let mut faded = blurred(0.0, 100.0, 100.0);
    faded.blur.as_mut().unwrap().alpha = 0.0;
    let gone = blurred(500.0, 100.0, 100.0);
    assert_eq!(chosen(&[faded, gone], (100, 100)), [false, false]);
}

// The quad reads the blur texel by texel at the preset's reduction, and
// its run carries the region the blur has to fill, turned with the frame.
#[test]
fn the_quad_is_marked_as_a_backdrop_with_its_reduction() {
    let mut element = blurred(10.0, 20.0, 10.0);
    element.rotation = 90.0;
    let (mut rows, mut vertices, mut runs) = (Rows::default(), Vec::new(), Vec::new());
    let shape = Shape::fill_of(&element);
    let spin = Spin::new(element.rotation, super::super::center(&element.rect));
    emit(
        &element,
        (&shape, &spin),
        (100, 100),
        &mut rows,
        &mut vertices,
        &mut runs,
    );
    assert!(vertices
        .iter()
        .all(|v| v.mode & BACKDROP != 0 && v.uv[0] == 4.0));
    let backdrop = runs[0].backdrop.expect("a backdrop run");
    assert_eq!(backdrop.strength, 2);
    // Turned a quarter, the 20 x 10 box stands 10 x 20 about its centre
    // (20, 5): x 15..25, y -5..15, cut at the screen's top.
    let Scissor {
        x,
        y,
        width,
        height,
    } = backdrop.region;
    assert!((14..=15).contains(&x) && y == 0, "{x}, {y}");
    assert!(
        (10..=12).contains(&width) && (15..=16).contains(&height),
        "{width} x {height}"
    );
}
