use super::super::rows::rows;
use super::*;

fn fire() -> Editor {
    Editor::new(rbx_vfx::starters::get("fire").unwrap())
}

fn path(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|&k| k.to_owned()).collect()
}

#[test]
fn a_field_reads_and_writes_the_recipe() {
    let mut editor = fire();
    let speed = path(&["props", "Speed"]);
    assert_eq!(editor.text(0, &speed), "6 to 10");
    editor.set(0, &speed, "1 to 2").unwrap();
    assert_eq!(editor.text(0, &speed), "1 to 2");
    editor.set(0, &speed, "").unwrap();
    assert_eq!(editor.text(0, &speed), "");
    editor.set(0, &path(&["texture"]), "1234").unwrap();
    assert_eq!(editor.text(0, &path(&["texture"])), "rbxassetid://1234");
    assert!(editor.dirty);
}

#[test]
fn a_wrong_value_changes_nothing_and_says_why() {
    let mut editor = fire();
    let before = editor.effect.clone();
    let error = editor.set(0, &path(&["rate"]), "lots").unwrap_err();
    assert!(error.contains("rate"), "{error}");
    let error = editor.add_property(0, &path(&["props"]), "Sped = 3");
    assert!(error.unwrap_err().contains("Sped"));
    assert_eq!(editor.effect, before);
    assert!(!editor.can_undo());
}

#[test]
fn a_property_and_a_path_come_and_go() {
    let mut editor = fire();
    let props = path(&["props"]);
    editor.add_property(1, &props, "Color = #ff0000").unwrap();
    assert_eq!(editor.text(1, &path(&["props", "Color"])), "#ff0000");
    let kind = path(&["path", "type"]);
    editor.set(1, &kind, "orbit").unwrap();
    editor.set(1, &path(&["path", "radius"]), "4").unwrap();
    let radius = |e: &Editor| {
        rows(&e.effect.layers[1])
            .iter()
            .any(|r| r.path == ["path", "radius"])
    };
    assert!(radius(&editor));
    editor.set(1, &kind, "").unwrap();
    assert!(!radius(&editor));
}

#[test]
fn a_dragged_bar_snaps_and_takes_the_effect_with_it() {
    let mut editor = fire();
    editor.mark();
    editor.drag(0, Grab::Move, (0.0, 2.0), 0.523, false);
    assert!((editor.effect.layers[0].start - 0.5).abs() < 1e-4);
    assert!((editor.effect.length - 2.5).abs() < 1e-4);
    editor.drag(0, Grab::End, (0.5, 2.0), -9.0, false);
    assert_eq!(editor.effect.layers[0].length, SHORTEST);
    editor.drag(0, Grab::Move, (0.5, 0.02), -9.0, false);
    assert_eq!(editor.effect.layers[0].start, 0.0);
    // However long the drag, it is one step back.
    assert!(editor.undo());
    assert_eq!(editor.effect, fire().effect);
    assert!(editor.redo());
    assert!(!editor.redo());
}

#[test]
fn layers_are_added_copied_and_deleted_with_names_of_their_own() {
    let mut editor = Editor::new(Effect::new("New"));
    assert!(!editor.delete() && !editor.duplicate());
    for kind in Kind::ALL {
        assert!(editor.add(kind), "{kind:?}");
        assert!(!rows(editor.layer().unwrap()).is_empty());
    }
    assert!(editor.add(Kind::Part));
    assert_eq!(editor.layer().unwrap().name, "Part 2");
    assert!(editor.duplicate());
    assert_eq!(editor.layer().unwrap().name, "Part 3");
    assert!(editor.delete());
    assert_eq!(editor.effect.layers.len(), Kind::ALL.len() + 1);
    while editor.delete() {}
    assert_eq!(editor.selected, None);
}

#[test]
fn a_value_is_made_to_change_and_held_still_again() {
    let mut editor = Editor::new(Effect::new("New"));
    assert!(editor.add(Kind::Light));
    let range = path(&["range"]);
    editor.animate(0, &range).unwrap();
    editor.set(0, &path(&["range", "1", "1"]), "40").unwrap();
    editor.add_key(0, &range, 0).unwrap();
    assert_eq!(editor.text(0, &path(&["range", "1", "0"])), "50%");
    editor.set(0, &path(&["range", "1", "0"]), "30%").unwrap();
    editor.set(0, &path(&["range", "1", "2"]), "out").unwrap();
    assert_eq!(editor.text(0, &range), r#"[[0,24],[0.3,24,"out"],[1,40]]"#);
    assert!(editor.set(0, &path(&["range", "1", "0"]), "300%").is_err());
    editor.drop_key(0, &range, 0).unwrap();
    editor.drop_key(0, &range, 0).unwrap();
    assert_eq!(editor.text(0, &range), "40");
}

#[test]
fn a_colour_dragged_through_many_is_one_step_back() {
    let mut editor = fire();
    let color = path(&["color"]);
    let glow = editor
        .effect
        .layers
        .iter()
        .position(|l| l.name == "Glow")
        .unwrap();
    for shade in ["#ff0000", "#ee0000", "#dd0000"] {
        editor.slide(glow, &color, shade).unwrap();
    }
    assert_eq!(editor.text(glow, &color), "#dd0000");
    assert!(editor.undo());
    assert_eq!(editor.effect, fire().effect);
}
