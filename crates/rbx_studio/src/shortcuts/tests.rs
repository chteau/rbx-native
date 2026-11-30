use std::collections::HashSet;

use gpui_kit::{Action, Keystroke, Modifiers};

use super::{
    bindable, command_for_action, display, label_only, parse, same_key, Category, Command, Scope,
    Store, ALL,
};

fn key(name: &str, modifiers: Modifiers) -> Keystroke {
    Keystroke {
        key: name.into(),
        modifiers,
        key_char: None,
    }
}

fn parsed(spelling: &str) -> Keystroke {
    parse(spelling).unwrap_or_else(|| panic!("`{spelling}` should parse"))
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::default()
    }
}

#[test]
fn every_id_is_unique() {
    let mut seen = HashSet::new();
    for spec in ALL {
        assert!(seen.insert(spec.id), "duplicate id `{}`", spec.id);
    }
}

#[test]
fn every_command_appears_once_in_all() {
    let commands: HashSet<Command> = ALL.iter().map(|spec| spec.command).collect();
    assert_eq!(commands.len(), ALL.len());
}

#[test]
fn every_default_parses() {
    for spec in ALL {
        for spelling in spec.defaults {
            assert!(
                parse(spelling).is_some(),
                "default `{spelling}` of `{}` does not parse",
                spec.id
            );
        }
    }
}

#[test]
fn from_id_round_trips_every_spec() {
    for spec in ALL {
        assert_eq!(Command::from_id(spec.id), Some(spec.command));
        assert_eq!(spec.command.spec().id, spec.id);
    }
    assert_eq!(Command::from_id("no_such_command"), None);
}

#[test]
fn category_scopes() {
    assert_eq!(Category::Edit.scope(), Scope::Global);
    assert_eq!(Category::Script.scope(), Scope::Script);
    assert_eq!(Category::UiEditor.scope(), Scope::UiEditor);
}

#[test]
fn default_store_bindings_match_parsed_defaults() {
    let store = Store::default();
    for spec in ALL {
        let expected: Vec<Keystroke> = spec.defaults.iter().map(|s| parsed(s)).collect();
        assert_eq!(store.bindings(spec.command), expected, "`{}`", spec.id);
        assert!(store.is_default(spec.command));
    }
}

#[test]
fn set_then_is_default_is_false() {
    let mut store = Store::default();
    store.set(Command::Save, vec![parsed("ctrl-q")]);
    assert!(!store.is_default(Command::Save));
    assert_eq!(store.bindings(Command::Save), vec![parsed("ctrl-q")]);
}

#[test]
fn setting_exactly_the_defaults_clears_the_override() {
    let mut store = Store::default();
    store.set(Command::Save, vec![parsed("ctrl-q")]);
    store.set(Command::Save, vec![parsed("secondary-s")]);
    assert!(store.is_default(Command::Save));
    assert_eq!(store, Store::default());
}

#[test]
fn empty_set_unbinds() {
    let mut store = Store::default();
    store.set(Command::Save, Vec::new());
    assert!(store.bindings(Command::Save).is_empty());
    assert!(!store.is_default(Command::Save));
}

#[test]
fn reset_restores_defaults_for_one_command() {
    let mut store = Store::default();
    store.set(Command::Save, vec![parsed("ctrl-q")]);
    store.set(Command::Undo, vec![parsed("ctrl-u")]);
    store.reset(Command::Save);
    assert!(store.is_default(Command::Save));
    assert!(!store.is_default(Command::Undo));
}

#[test]
fn reset_all_restores_every_default() {
    let mut store = Store::default();
    store.set(Command::Save, vec![parsed("ctrl-q")]);
    store.set(Command::Undo, Vec::new());
    store.reset_all();
    assert_eq!(store, Store::default());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn ctrl_s_presses_save_on_linux() {
    let store = Store::default();
    assert!(store.pressed(Command::Save, &parsed("ctrl-s")));
    assert!(!store.pressed(Command::Save, &parsed("ctrl-q")));
}

#[test]
fn same_key_ignores_key_name_case() {
    let upper = key("S", Modifiers::default());
    let lower = key("s", Modifiers::default());
    assert!(same_key(&upper, &lower));
    assert!(same_key(&lower, &upper));
}

#[test]
fn same_key_requires_each_modifier_to_match() {
    let base = parsed("s");
    let variants = ["ctrl-s", "alt-s", "shift-s", "cmd-s", "fn-s"];
    for spelling in variants {
        assert!(
            !same_key(&base, &parsed(spelling)),
            "`s` should not match `{spelling}`"
        );
    }
    let all_five = Modifiers {
        control: true,
        alt: true,
        shift: true,
        platform: true,
        function: true,
    };
    assert!(same_key(&key("s", all_five), &key("s", all_five)));
    assert!(!same_key(
        &key("s", all_five),
        &key(
            "s",
            Modifiers {
                control: true,
                alt: true,
                shift: true,
                platform: true,
                function: false,
            }
        )
    ));
}

#[test]
fn shifted_bracket_matches_its_base_key_with_shift() {
    assert!(same_key(&key("}", shift()), &parsed("shift-]")));
    assert!(same_key(&parsed("shift-]"), &key("}", shift())));
}

#[test]
fn shifted_digit_symbol_matches_its_base_key_with_shift() {
    assert!(same_key(&key("@", shift()), &parsed("shift-2")));
    assert!(same_key(&parsed("shift-2"), &key("@", shift())));
}

#[test]
fn json_round_trip_keeps_overrides() {
    let mut store = Store::default();
    store.set(Command::Save, vec![parsed("ctrl-q"), parsed("alt-q")]);
    store.set(Command::Undo, Vec::new());
    store.set(Command::Redo, vec![parsed("ctrl-y")]);
    let restored = Store::from_json(&store.to_json());
    assert_eq!(restored, store);
    assert!(restored.bindings(Command::Undo).is_empty());
}

#[test]
fn json_round_trip_of_defaults_is_empty() {
    assert_eq!(
        Store::from_json(&Store::default().to_json()),
        Store::default()
    );
}

#[test]
fn from_json_drops_unknown_ids() {
    let text = r#"{"overrides":{"no_such_command":["ctrl-s"],"save":["ctrl-q"]}}"#;
    let mut expected = Store::default();
    expected.set(Command::Save, vec![parsed("ctrl-q")]);
    assert_eq!(Store::from_json(text), expected);
}

#[test]
fn from_json_drops_bad_keys_and_keeps_good_ones() {
    let text = r#"{"overrides":{"save":["ctrl-q","frobnicate-s"]}}"#;
    let mut expected = Store::default();
    expected.set(Command::Save, vec![parsed("ctrl-q")]);
    assert_eq!(Store::from_json(text), expected);
}

#[test]
fn from_json_malformed_text_is_empty() {
    assert_eq!(Store::from_json("not json at all"), Store::default());
    assert_eq!(Store::from_json(""), Store::default());
}

#[test]
fn duplicate_conflicts_with_select_next_match() {
    let store = Store::default();
    let conflicts = store.conflicts(Command::Duplicate, &parsed("secondary-d"));
    assert!(conflicts.contains(&Command::SelectNextMatch));
}

#[test]
fn viewport_and_ui_editor_keys_do_not_conflict() {
    let store = Store::default();
    let conflicts = store.conflicts(Command::ToolSelect, &parsed("1"));
    assert!(!conflicts.contains(&Command::UiZoomFit));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn display_uses_plus_separated_title_case_on_linux() {
    assert_eq!(display(&parsed("ctrl-shift-g")), "Ctrl+Shift+G");
    assert_eq!(display(&parsed("f10")), "F10");
    assert_eq!(display(&parsed("up")), "Up");
}

#[cfg(target_os = "macos")]
#[test]
fn display_uses_modifier_glyphs_on_macos() {
    assert_eq!(display(&parsed("cmd-shift-g")), "⇧⌘G");
    assert_eq!(display(&parsed("f10")), "F10");
    assert_eq!(display(&parsed("up")), "Up");
}

#[test]
fn bindable_rejects_bare_modifier_keys() {
    assert!(!bindable(Command::GraphPan, &key("shift", shift())));
    assert!(!bindable(
        Command::GraphPan,
        &key("shift", Modifiers::default())
    ));
    assert!(!bindable(
        Command::GraphPan,
        &key("control", Modifiers::default())
    ));
}

#[test]
fn bindable_rejects_bare_escape_enter_and_tab() {
    assert!(!bindable(Command::GraphPan, &parsed("escape")));
    assert!(!bindable(Command::GraphPan, &parsed("enter")));
    assert!(!bindable(Command::GraphPan, &parsed("tab")));
}

#[test]
fn bindable_accepts_ordinary_keys() {
    assert!(bindable(Command::GraphPan, &parsed("ctrl-s")));
    assert!(bindable(Command::GraphPan, &parsed("f5")));
    assert!(bindable(Command::GraphPan, &parsed("ctrl-tab")));
}

#[test]
fn release_follows_the_current_binding_ignoring_modifiers() {
    let mut store = Store::default();
    assert!(store.released(Command::GraphPan, &parsed("space")));
    assert!(store.released(Command::GraphPan, &key("space", shift())));
    store.set(Command::GraphPan, vec![parsed("q")]);
    assert!(store.released(Command::GraphPan, &parsed("q")));
    assert!(!store.released(Command::GraphPan, &parsed("space")));
}

#[test]
fn tab_is_recordable_only_for_a_command_that_defaults_to_it() {
    assert!(bindable(Command::SummonHandles, &parsed("tab")));
    assert!(!bindable(Command::GraphPan, &parsed("tab")));
    assert!(!bindable(Command::SummonHandles, &parsed("enter")));
}

// Find in Place runs from anywhere, so no Explorer, viewport or global key
// may share its defaults: Ctrl+Shift+F used to insert a Folder as well.
#[test]
fn find_in_place_shares_no_default_key() {
    let store = Store::default();
    for key in store.bindings(Command::FindAll) {
        assert_eq!(store.conflicts(Command::FindAll, &key), vec![], "{key:?}");
    }
    assert_eq!(Command::FindAll.scope(), Scope::Global);
}

#[test]
fn quit_and_settings_defaults_follow_the_os() {
    let store = Store::default();
    let quit = store.bindings(Command::Quit);
    let settings = store.bindings(Command::StudioSettings);
    if cfg!(target_os = "macos") {
        assert_eq!(quit, vec![parsed("cmd-q")]);
        assert_eq!(settings, vec![parsed("cmd-,"), parsed("alt-s")]);
    } else {
        assert!(quit.is_empty());
        assert_eq!(settings, vec![parsed("alt-s")]);
    }
}

/// Save to File As… has its own key, Cmd+Shift+S on macOS (GPUI's
/// `secondary`), shown beside it in the File menu.
#[test]
fn save_as_has_its_own_key_in_the_file_menu() {
    use crate::menu_bar::MenuSaveToFile;
    assert_eq!(command_for_action(&MenuSaveToFile), Some(Command::SaveAs));
    let defaults = ALL
        .iter()
        .find(|spec| spec.command == Command::SaveAs)
        .unwrap()
        .defaults;
    assert_eq!(defaults, &["secondary-shift-s"]);
}

/// Every menu item with a key shows it in macOS's menu bar: the ones whose
/// key a key handler runs through a label-only binding, the rest through
/// their own binding.
#[test]
fn every_menu_item_with_a_key_has_a_binding_to_show_it_by() {
    use crate::menu_bar::{
        MenuCommandPalette, MenuCopyInstance, MenuCutInstance, MenuDeleteInstance,
        MenuDuplicateInstance, MenuFullbright, MenuGroup, MenuInsertFolder, MenuInsertObject,
        MenuInsertPart, MenuNewPlace, MenuOpenPlace, MenuPasteInstance, MenuPasteIntoInstance,
        MenuQuickOpen, MenuRedo, MenuSave, MenuSaveToFile, MenuStudioSettings,
        MenuToggleMicroProfiler, MenuUndo, MenuUngroup, MenuZoomIn, MenuZoomOut,
    };
    let labelled: [&dyn Action; 21] = [
        &MenuNewPlace,
        &MenuOpenPlace,
        &MenuInsertObject,
        &MenuSave,
        &MenuSaveToFile,
        &MenuToggleMicroProfiler,
        &MenuUndo,
        &MenuRedo,
        &MenuCutInstance,
        &MenuCopyInstance,
        &MenuPasteInstance,
        &MenuPasteIntoInstance,
        &MenuDuplicateInstance,
        &MenuDeleteInstance,
        &MenuGroup,
        &MenuUngroup,
        &MenuInsertPart,
        &MenuInsertFolder,
        &MenuZoomIn,
        &MenuZoomOut,
        &MenuFullbright,
    ];
    for action in labelled {
        assert!(label_only(action).is_some(), "{}", action.name());
        assert_eq!(
            label_only(action),
            command_for_action(action),
            "{}",
            action.name()
        );
    }
    // Bound directly: the key dispatches the menu's own action.
    for action in [
        &MenuStudioSettings as &dyn Action,
        &MenuCommandPalette,
        &MenuQuickOpen,
    ] {
        assert!(command_for_action(action).is_some(), "{}", action.name());
        assert_eq!(label_only(action), None, "{}", action.name());
    }
}
