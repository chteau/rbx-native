use gpui_kit::component::h_flex;
use gpui_kit::{px, ParentElement as _, Styled as _};

use gpui_kit::assets::IconName;

use super::{base_tile, show_ui_tooltip, test_tiles, tokens};
use crate::probe::{assert_primary, rects_of};

/// WCAG 2.5.5 on the tiles for the controls a person reaches for in a hurry,
/// measured in the ribbon's own tile area (its height less the padding) with
/// Large Click Targets off.
#[gpui_kit::test]
fn the_play_and_stop_tiles_lay_out_at_least_44_by_44(cx: &mut gpui_kit::TestAppContext) {
    let area = f32::from(tokens::ribbon_height() - tokens::ribbon_strip_padding());
    for id in ["ribbon-play", "ribbon-stop"] {
        assert_primary(cx, id, area, move |_, _| {
            h_flex().h(px(area)).items_stretch().children(test_tiles())
        });
    }
}

/// A tile's icon and label read as one unit: centred in the plate with the
/// same room above the icon as under the label, and only the token gap
/// between them.
#[gpui_kit::test]
fn a_tiles_icon_and_label_sit_together_in_the_middle(cx: &mut gpui_kit::TestAppContext) {
    let _scale = crate::tokens::tests::SCALE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let area = f32::from(tokens::ribbon_height() - tokens::ribbon_strip_padding());
    let found = rects_of(cx, &["tile-icon", "tile-label"], area, move |_, _| {
        h_flex()
            .h(px(area))
            .items_stretch()
            .child(base_tile("t", IconName::Move3d, "Move", true))
    });
    let [(_, icon), (_, label)] = found[..] else {
        panic!("the tile's icon and label weren't laid out: {found:?}");
    };
    let above = f32::from(icon.top());
    let below = area - f32::from(label.bottom());
    assert!((above - below).abs() <= 0.5, "{above} above, {below} below");
    assert!(
        above >= f32::from(tokens::ribbon_tile_pad()),
        "{above}px above the icon"
    );
    let gap = f32::from(label.top() - icon.bottom());
    assert!(
        (gap - f32::from(tokens::ribbon_tile_gap())).abs() < 0.01,
        "{gap}px gap"
    );
}

/// The Show UI tile says what the next click does, not what is showing now.
#[test]
fn the_show_ui_tooltip_names_the_next_state() {
    assert!(show_ui_tooltip(true).contains("hide"));
    assert!(show_ui_tooltip(false).contains("again"));
}
