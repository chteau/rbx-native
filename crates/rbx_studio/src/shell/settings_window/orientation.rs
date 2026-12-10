//! Settings › Layout › Screen, in the touch editor: which way the screen
//! turns. Landscape is the default; the choice applies at once and is kept
//! with the touch layout (`mobile::layout::Prefs`).

use std::rc::Rc;

use gpui_kit::*;

use crate::mobile::Orientation;

use super::kit::{segmented, OnPick, Row, Section};
use super::SettingsWindow;

impl SettingsWindow {
    pub(super) fn orientation_section(&self, cx: &mut Context<Self>) -> Section {
        let current = self.shell.read(cx).mobile_orientation();
        let items = Orientation::ALL
            .into_iter()
            .map(|each| {
                let shell = self.shell.clone();
                let pick: OnPick = Rc::new(move |_, cx| {
                    shell.update(cx, |shell, cx| shell.mobile_set_orientation(each, cx));
                });
                (each.label(), each == current, pick)
            })
            .collect();
        let height = f32::from(crate::tokens::primary_target()) - 6.;
        Section::new(
            t!("mobileui-orientation-section"),
            vec![Row::new(
                t!("mobileui-orientation"),
                segmented("orientation", height, items),
            )
            .describe(t!("mobileui-orientation-describe"))
            .changed(current != Orientation::default(), |shell, cx| {
                shell.mobile_set_orientation(Orientation::default(), cx)
            })],
        )
    }
}
