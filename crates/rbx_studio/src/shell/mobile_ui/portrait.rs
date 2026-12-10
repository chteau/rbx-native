//! An upright phone: the title bar (logo, place, Undo, Redo, Play,
//! Settings), the tab's pane, and the tiles along the bottom. Undo, Redo
//! and Play are the same buttons the wider layouts float over the view.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::mobile::layout::{Form, Tab};
use crate::tokens;

use super::super::Shell;
use super::walkthrough::{self, Spot};
use super::{kit, tab_face, SLIDE};

impl Shell {
    /// A phone upright: the title bar, the tab's pane, the tiles.
    pub(super) fn m_portrait(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.mobile.prefs().tab;
        let content = match tab.pane() {
            None => self.mobile_scene(window, cx),
            Some(pane) => self.m_pane_body(pane, window, cx),
        };
        v_flex()
            .size_full()
            .child(self.m_topbar(cx))
            .child(
                div()
                    .id(("phone-pane", tab as usize))
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .bg(tokens::dock())
                    .child(content)
                    .with_animation(
                        ("pane-in", tab as usize),
                        Animation::new(SLIDE).with_easing(tokens::easing_soft),
                        |this, delta| this.opacity(0.4 + 0.6 * delta),
                    ),
            )
            .child(self.m_tab_strip(tab, cx))
            .into_any_element()
    }

    /// The desktop's title bar, finger-tall: the logo, the place's name,
    /// then Undo, Redo, Play and Settings.
    pub(super) fn m_topbar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .w_full()
            .h(kit::target())
            .flex_none()
            .items_center()
            .pl(px(12.))
            .gap(px(8.))
            .when_some(tokens::on_ground(tokens::black()), |this, bg| this.bg(bg))
            .border_b_1()
            .border_color(tokens::border())
            .child(
                super::super::chrome::logo(f32::from(kit::text()))
                    .flex_none()
                    .text_color(tokens::text_full()),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(8.))
                    .items_center()
                    .text_size(kit::text_small())
                    .text_color(tokens::text2())
                    .child(div().flex_none().w(px(1.)).h(px(14.)).bg(tokens::border2()))
                    .child(div().truncate().child(self.title.clone())),
            )
            .child(self.m_undo_redo(cx))
            .child(self.m_play_button(cx))
            .child(
                kit::icon_button("m-settings", IconName::Settings)
                    .on_click(cx.listener(|shell, _, _, cx| shell.open_settings(cx))),
            )
    }

    pub(super) fn m_undo_redo(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .child(
                kit::icon_button("m-undo", IconName::Undo2)
                    .on_click(cx.listener(|shell, _, _, cx| shell.undo(cx))),
            )
            .child(
                kit::icon_button("m-redo", IconName::Redo2)
                    .on_click(cx.listener(|shell, _, _, cx| shell.redo(cx))),
            )
    }

    /// The ribbon's Play tile laid on its side, or Stop while a game runs.
    pub(super) fn m_play_button(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let playing = self.mobile_playing();
        let spots = self.mobile.walk.spots();
        let (glyph, label) = if playing {
            (IconName::Square, t!("ribbon-stop"))
        } else {
            (IconName::Play, t!("ribbon-play"))
        };
        h_flex()
            .id("m-play")
            .relative()
            .flex_none()
            .h(kit::target())
            .px(px(10.))
            .gap(px(6.))
            .items_center()
            .rounded(tokens::radius())
            .text_size(kit::text_small())
            .font_weight(tokens::WEIGHT_SEMIBOLD)
            .text_color(tokens::text_label())
            .when(playing, |this| {
                this.bg(tokens::accent_soft())
                    .text_color(tokens::check_on())
            })
            .active(|this| {
                this.bg(tokens::ribbon_tab_active())
                    .text_color(tokens::text_full())
            })
            .child(kit::icon(glyph, kit::glyph()))
            .child(label)
            .child(walkthrough::measure(&spots, Spot::PlayButton))
            .on_click(cx.listener(move |shell, _, _, cx| {
                if playing {
                    shell.menu_stop(cx);
                    return;
                }
                shell.menu_play(cx);
                // The game runs in the 3D view: an upright phone shows it.
                if shell.mobile.form == Some(Form::Portrait) {
                    shell.mobile_show_tab(Tab::Scene, cx);
                }
                shell.mobile_walk_event(walkthrough::Event::Played, cx);
            }))
    }

    /// An upright phone's tiles: Scene and the four panes, lit for the one
    /// showing, as the desktop's dock toggles light.
    pub(super) fn m_tab_strip(&mut self, current: Tab, cx: &mut Context<Self>) -> impl IntoElement {
        let spots = self.mobile.walk.spots();
        h_flex()
            .w_full()
            .flex_none()
            .p(px(4.))
            .gap(px(4.))
            .bg(tokens::chrome())
            .border_t_1()
            .border_color(tokens::border())
            .children(Tab::ALL.into_iter().map(|tab| {
                let (glyph, label) = tab_face(tab);
                kit::toggle_tile(("m-tab", tab as usize), glyph, label, tab == current)
                    .flex_1()
                    .flex_basis(px(0.))
                    .child(walkthrough::measure(&spots, Spot::Tab(tab)))
                    .on_click(cx.listener(move |shell, _, _, cx| shell.mobile_show_tab(tab, cx)))
            }))
    }
}
