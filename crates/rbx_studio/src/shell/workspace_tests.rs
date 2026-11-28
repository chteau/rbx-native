use gpui_kit::{div, px, IntoElement as _, ParentElement as _, Styled as _, TestAppContext};

use super::super::docks::edge_column;
use super::super::layout::Edge;
use super::{frame, MIN_DOCUMENT_HEIGHT, MIN_DOCUMENT_WIDTH};
use crate::probe::bounds_of;

/// The document's laid-out size in a workspace `width` by `height` with
/// both side docks `side` wide and the bottom one `bottom` tall.
fn document(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    side: f32,
    bottom: f32,
) -> (f32, f32) {
    let column = |edge, size| {
        vec![edge_column(edge, size, false)
            .child(div().size_full())
            .into_any_element()]
    };
    let found = bounds_of(cx, &["workspace-document"], height, move |_, _| {
        div()
            .flex()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .child(frame(
                column(Edge::Left, side),
                div().size_full().into_any_element(),
                column(Edge::Right, side),
                column(Edge::Bottom, bottom),
            ))
    });
    let size = found.first().expect("the document was laid out").1;
    (f32::from(size.width), f32::from(size.height))
}

/// A 750x470 window leaves the workspace about 240 tall under the ribbon:
/// the docks used to take all of it and the 3D view vanished.
#[gpui_kit::test]
fn a_small_window_keeps_the_document_at_its_minimum(cx: &mut TestAppContext) {
    let (width, height) = document(cx, 750., 240., 300., 180.);
    assert!(width >= MIN_DOCUMENT_WIDTH, "{width} wide");
    assert!(height >= MIN_DOCUMENT_HEIGHT, "{height} tall");
}

#[gpui_kit::test]
fn a_narrow_window_squeezes_the_side_docks_first(cx: &mut TestAppContext) {
    let (width, _) = document(cx, 640., 600., 300., 180.);
    assert!((width - MIN_DOCUMENT_WIDTH).abs() < 1., "{width} wide");
}

#[gpui_kit::test]
fn a_roomy_window_leaves_the_docks_their_own_size(cx: &mut TestAppContext) {
    let (width, height) = document(cx, 1600., 900., 300., 180.);
    // Each column's 1px border sits inside its own width.
    assert!((width - 1000.).abs() < 1., "{width} wide");
    assert!((height - 720.).abs() < 1., "{height} tall");
}
