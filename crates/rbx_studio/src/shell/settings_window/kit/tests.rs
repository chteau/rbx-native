use gpui_kit::prelude::*;
use gpui_kit::{App, ClickEvent, Window};

use super::row::{render_row, LABEL_MIN_WIDTH};
use super::{destructive_button, destructive_header, destructive_icon, Row};
use crate::probe::{assert_primary, rects_of};

/// WCAG 2.5.5 on Settings' destructive buttons: Delete layout and Uninstall
/// theme (icon), Reset layout, and Reset all.
#[gpui_kit::test]
fn the_destructive_settings_buttons_lay_out_at_least_44_by_44(cx: &mut gpui_kit::TestAppContext) {
    assert_primary(cx, "delete-layout-x", 200., |_, _| {
        destructive_icon("delete-layout-x", "trash", "Delete")
    });
    assert_primary(cx, "uninstall-theme", 200., |_, _| {
        destructive_icon("uninstall-theme", "trash", "Uninstall")
    });
    assert_primary(cx, "reset-layout", 200., |_, _| {
        destructive_button("reset-layout", "rotate-ccw", "Reset layout")
    });
    assert_primary(cx, "reset-tools", 200., |_, _| {
        destructive_header(
            "reset-tools",
            "Reset all",
            Some(|_: &ClickEvent, _: &mut Window, _: &mut App| {}),
        )
    });
}

/// Appearance › Installed themes at the narrowest Settings window: its
/// control (dropdown, uninstall, Open folder) no longer squeezes the label
/// and description to a word per line; it moves under them instead, and
/// sits beside them again once the row is wide enough.
#[gpui_kit::test]
fn a_wide_control_moves_under_its_label_rather_than_squeezing_it(
    cx: &mut gpui_kit::TestAppContext,
) {
    for (width, wraps) in [(430., true), (720., false)] {
        let rects = rects_of(cx, &["row-label", "row-control"], 300., move |_, _| {
            let control = gpui_kit::div().w(gpui_kit::px(365.)).h(gpui_kit::px(30.));
            let row = Row::new("Installed themes", control)
                .describe("Every theme in the themes folder, built in or installed.");
            gpui_kit::div()
                .w(gpui_kit::px(width))
                .child(render_row((0, 0), row, None, None))
        });
        let [(_, label), (_, control)] = rects[..] else {
            panic!("both laid out: {rects:?}");
        };
        assert!(
            f32::from(label.size.width) >= LABEL_MIN_WIDTH,
            "{width}: {label:?}"
        );
        assert_eq!(
            control.top() >= label.bottom(),
            wraps,
            "{width}: {label:?} {control:?}"
        );
    }
}

struct Blank;

impl gpui_kit::Render for Blank {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        gpui_kit::div()
    }
}

/// A reset arrow changes the setting, not the dropdown: `follow` puts the
/// dropdown back on what the setting holds (Language: Deutsch, reset, the
/// dropdown shows the OS's row again).
#[gpui_kit::test]
fn a_dropdown_follows_its_setting(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::component::select::{SearchableVec, SelectState};
    use gpui_kit::component::IndexPath;
    use gpui_kit::AppContext as _;

    cx.update(gpui_kit::init);
    let (_view, cx) = cx.add_window_view(|_, _| Blank);
    cx.update(|window, cx| {
        let labels = vec!["System (English)".into(), "Deutsch".into()];
        let state = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(labels),
                Some(IndexPath::new(1)),
                window,
                cx,
            )
        });
        let shown = |cx: &gpui_kit::App| state.read(cx).selected_index(cx).map(|ix| ix.row);
        super::follow(&state, Some(0), window, cx);
        assert_eq!(shown(cx), Some(0));
        super::follow(&state, None, window, cx);
        assert_eq!(shown(cx), None);
    });
}
