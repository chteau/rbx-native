//! The Device menu's options for the picked device: the on-screen keyboard
//! and its layout, the Android back button and Display scaling.

use gpui_kit::*;

use super::super::menu;
use super::super::Shell;
use crate::device_sim::{DisplayScaling, KeyboardLayout};

impl Shell {
    pub(super) fn device_option_items(&self, cx: &App) -> Vec<menu::Item> {
        let device = self.simulated_device(cx);
        let orientation = self.device_sim.orientation;
        let has_keyboard = device.is_some_and(|d| d.keyboard_height(orientation) > 0);
        let keyboard = menu::item(t!("devicesim-keyboard"))
            .checked(has_keyboard && self.device_sim.keyboard)
            .hint(t!("devicesim-keyboard-hint"));
        let back_hint = if cfg!(target_os = "linux") {
            t!("devicesim-back-hint")
        } else {
            t!("devicesim-back-hint-linux-only")
        };
        let back = menu::item(t!("devicesim-back")).hint(back_hint);
        let layouts = KeyboardLayout::ALL.into_iter().map(|layout| {
            let item = menu::item(layout.label()).checked(self.device_sim.layout == layout);
            match has_keyboard {
                true => item.on_click(move |shell, cx| shell.set_keyboard_layout(layout, cx)),
                false => item.disabled(),
            }
        });
        let mut items = vec![
            match has_keyboard {
                true => keyboard.on_click(|shell, cx| {
                    shell.device_sim.keyboard = !shell.device_sim.keyboard;
                    shell.refresh_device_view(cx);
                }),
                false => keyboard.disabled(),
            },
            match self.back_button_ready(cx) {
                true => back.on_click(|shell, _| shell.press_back()),
                false => back.disabled(),
            },
            menu::separator(),
            menu::item(t!("devicesim-layout")).disabled(),
        ];
        items.extend(layouts);
        items.push(menu::separator());
        items.push(menu::item(t!("devicesim-scaling")).disabled());
        for scaling in DisplayScaling::ALL {
            items.push(
                menu::item(scaling.label())
                    .checked(self.device_sim.scaling == scaling)
                    .hint(scaling_hint(scaling))
                    .on_click(move |shell, cx| {
                        shell.device_sim.scaling = scaling;
                        shell.save_settings();
                        shell.refresh_device_view(cx);
                    }),
            );
        }
        items
    }
}

fn scaling_hint(scaling: DisplayScaling) -> &'static str {
    match scaling {
        DisplayScaling::Fit => t!("devicesim-scaling-fit-hint"),
        DisplayScaling::Actual => t!("devicesim-scaling-actual-hint"),
        DisplayScaling::Physical => t!("devicesim-scaling-physical-hint"),
    }
}
