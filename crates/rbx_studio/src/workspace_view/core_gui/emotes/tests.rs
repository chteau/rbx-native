use rbx_sim::emotes::{EmoteSlot, EmotesMenu};
use rbx_sim::gui::CoreGui;

use super::{middle_text, slot_at};
use crate::workspace_view::core_gui::{CoreAction, CoreGuiView};

#[test]
fn the_ring_maps_to_slots_clockwise_from_the_top() {
    assert_eq!(slot_at(0., -150.), Some(1));
    assert_eq!(slot_at(150., 0.), Some(3));
    assert_eq!(slot_at(0., 150.), Some(5));
    assert_eq!(slot_at(-150., 0.), Some(7));
    assert_eq!(slot_at(-100., -110.), Some(8));
    // A hair left of the top is still slot 1, past 22.5 degrees slot 8.
    assert_eq!(slot_at(-10., -150.), Some(1));
    assert_eq!(slot_at(-70., -150.), Some(8));
}

#[test]
fn the_centre_and_outside_are_no_slot() {
    assert_eq!(slot_at(0., -50.), None);
    assert_eq!(slot_at(0., -93.), None);
    assert_eq!(slot_at(0., -205.), None);
}

/// A game view with the wheel up, slots 1, 2, 3 and 6 filled.
fn wheel_up() -> CoreGuiView {
    let slots = [1, 2, 3, 6]
        .map(|slot| EmoteSlot {
            slot,
            name: format!("Emote {slot}"),
            asset_id: u64::from(slot),
        })
        .to_vec();
    let mut view = CoreGuiView {
        state: Some(CoreGui {
            topbar: true,
            emotes: Some(EmotesMenu { open: true, slots }),
            ..CoreGui::default()
        }),
        ..CoreGuiView::default()
    };
    assert!(view.wheel_open());
    view.actions.clear();
    view
}

fn played(view: &CoreGuiView) -> Vec<u8> {
    view.actions
        .iter()
        .filter_map(|a| match a {
            CoreAction::PlayEmote(slot) => Some(*slot),
            _ => None,
        })
        .collect()
}

#[test]
fn the_left_stick_points_past_80_percent_and_keeps_its_slot() {
    let mut view = wheel_up();
    assert!(view.left_stick(0.8, 0.));
    assert_eq!(view.wheel.hover, None);
    assert!(view.left_stick(0.82, 0.));
    assert_eq!(view.wheel.hover, Some(3));
    // Back in the middle the slot stays, as on the real client.
    assert!(view.left_stick(0., 0.));
    assert_eq!(view.wheel.hover, Some(3));
    view.left_stick(0.7, 0.7);
    assert_eq!(view.wheel.hover, Some(2));
    view.left_stick(-0.7, -0.7);
    assert_eq!(view.wheel.hover, Some(6));
    // An empty slot points at nothing.
    view.left_stick(0., -1.);
    assert_eq!(view.wheel.hover, None);
}

#[test]
fn a_plays_the_pointed_slot_and_b_closes() {
    let mut view = wheel_up();
    // With nothing pointed at, A does nothing and the wheel stays.
    assert!(view.gamepad("ButtonA"));
    assert!(view.wheel_open());
    assert!(played(&view).is_empty());
    view.left_stick(0., 1.);
    assert!(view.gamepad("ButtonA"));
    assert_eq!(played(&view), [1]);
    assert!(!view.wheel_open());

    let mut view = wheel_up();
    assert!(view.gamepad("ButtonB"));
    assert!(!view.wheel_open());
    assert!(played(&view).is_empty());
}

#[test]
fn the_dpad_and_right_stick_are_left_to_the_game() {
    let mut view = wheel_up();
    assert!(!view.gamepad("DPadRight"));
    assert!(view.wheel_open());
    assert_eq!(view.wheel.hover, None);
}

#[test]
fn opening_over_a_walking_character_lets_its_stick_go_once() {
    let mut view = wheel_up();
    view.set_wheel(false);
    view.update_wheel();
    assert!(!view.left_stick(0., 1.));
    assert!(!view.take_stick_release());
    view.set_wheel(true);
    assert!(view.take_stick_release());
    assert!(!view.take_stick_release());
}

#[test]
fn nothing_equipped_says_so_in_the_middle() {
    let empty = EmotesMenu {
        open: true,
        slots: Vec::new(),
    };
    assert_eq!(middle_text(&empty, None), "No Emotes equipped");
    let view = wheel_up();
    let menu = view.emotes_menu().unwrap();
    assert_eq!(middle_text(menu, None), "Select an Emote");
    assert_eq!(middle_text(menu, Some(2)), "Emote 2");
}
