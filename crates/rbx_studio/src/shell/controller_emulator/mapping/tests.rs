use super::*;

fn held(keys: &[&str]) -> HashSet<String> {
    keys.iter().map(|key| key.to_string()).collect()
}

#[test]
fn key_labels_read_as_printed_on_the_keyboard() {
    assert_eq!(key_label("w"), "W");
    assert_eq!(key_label("space"), "Space");
    assert_eq!(key_label("up"), "↑");
}

#[test]
fn defaults_bind_every_control_but_home_to_its_own_key() {
    let bindings = defaults();
    assert_eq!(bindings.len(), Control::all().len() - 1);
    assert!(!bindings.contains_key(&Control::Button(Button::Home)));
    let keys: HashSet<&String> = bindings.values().collect();
    assert_eq!(keys.len(), bindings.len());
}

#[test]
fn wasd_drives_the_left_stick_and_opposites_cancel() {
    let bindings = defaults();
    let state = state_for(&held(&["w", "d"]), &bindings);
    assert_eq!(state.stick(Side::Left), (1., 1.));
    assert_eq!(state.stick(Side::Right), (0., 0.));
    let state = state_for(&held(&["a", "d", "s"]), &bindings);
    assert_eq!(state.stick(Side::Left), (0., -1.));
}

#[test]
fn keys_press_buttons_and_pull_triggers() {
    let state = state_for(&held(&["9", "1", "p"]), &defaults());
    assert!(state.pressed(Button::South));
    assert!(state.pressed(Button::DpadUp));
    assert!(!state.pressed(Button::East));
    assert_eq!(state.trigger(Side::Right), 1.);
}

#[test]
fn binding_a_taken_key_moves_it_and_names_the_loser() {
    let mut bindings = defaults();
    let south = Control::Button(Button::South);
    let east = Control::Button(Button::East);
    assert_eq!(bind(&mut bindings, east, "9"), Some(south));
    assert_eq!(bindings.get(&east).map(String::as_str), Some("9"));
    assert!(!bindings.contains_key(&south));
    assert_eq!(bind(&mut bindings, east, "9"), None);
}

#[test]
fn the_keyboard_overrides_a_dragged_stick_only_while_held() {
    let mut pointer = PadState::default();
    pointer.set_stick(Side::Left, 0.3, 0.2);
    pointer.set_trigger(Side::Left, 0.4);
    let idle = merge(&pointer, &PadState::default());
    assert_eq!(idle.stick(Side::Left), (0.3, 0.2));
    assert_eq!(idle.trigger(Side::Left), 0.4);
    let keys = state_for(&held(&["a", "e"]), &defaults());
    let both = merge(&pointer, &keys);
    assert_eq!(both.stick(Side::Left), (-1., 0.));
    assert_eq!(both.trigger(Side::Left), 1.);
}

#[test]
fn saved_choices_round_trip_and_garbage_falls_back() {
    let mut saved = Saved {
        enabled: true,
        device: Device::Ps5,
        ..Saved::default()
    };
    let mut bindings = defaults();
    bind(&mut bindings, Control::Trigger(Side::Left), "v");
    saved.set_bindings(Device::Ps5, bindings);
    assert_eq!(Saved::from_json(&saved.to_json()), saved);
    assert_eq!(Saved::from_json("not json"), Saved::default());
    assert_eq!(
        Saved::from_json(r#"{"device":"nope","mappings":{"xbox":{"bogus":"k"}}}"#)
            .bindings(Device::Xbox),
        Bindings::new()
    );
}

#[test]
fn defaults_are_studios_key_map() {
    let bindings = defaults();
    let key = |control| bindings.get(&control).map(String::as_str);
    use Button::*;
    for (button, expected) in [
        (South, "9"),
        (East, "0"),
        (West, "8"),
        (North, "7"),
        (LeftBumper, "r"),
        (RightBumper, "o"),
        (Select, "q"),
        (Start, "u"),
        (LeftStick, "f"),
        (RightStick, "h"),
        (DpadUp, "1"),
        (DpadDown, "3"),
        (DpadLeft, "2"),
        (DpadRight, "4"),
    ] {
        assert_eq!(key(Control::Button(button)), Some(expected), "{button:?}");
    }
    assert_eq!(key(Control::Trigger(Side::Left)), Some("e"));
    assert_eq!(key(Control::Trigger(Side::Right)), Some("p"));
    assert_eq!(key(Control::Stick(Side::Right, Direction::Up)), Some("i"));
}

#[test]
fn a_saved_custom_map_outlives_new_defaults() {
    let mut custom = defaults();
    bind(&mut custom, Control::Button(Button::South), "space");
    let mut saved = Saved::default();
    saved.set_bindings(Device::Xbox, custom.clone());
    let loaded = Saved::from_json(&saved.to_json());
    assert_eq!(loaded.bindings(Device::Xbox), custom);
    assert_eq!(loaded.bindings(Device::Ps5), defaults());
}

#[test]
fn save_writes_the_file_load_reads() {
    let dir = std::env::temp_dir().join(format!("rbx-ctrl-emu-{}", std::process::id()));
    let path = dir.join("controller_emulator.json");
    let saved = Saved {
        enabled: true,
        ..Saved::default()
    };
    save_to(&saved, &path);
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(Saved::from_json(&text), saved);
    let _ = std::fs::remove_dir_all(dir);
}
