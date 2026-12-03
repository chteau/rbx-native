use super::*;

/// Every file that builds a ribbon tile, stack row or toolbar button, read as
/// text: the icons they name are the ones the colour set has to draw.
const RIBBON_SOURCES: [&str; 21] = [
    include_str!("../shell/ribbon.rs"),
    include_str!("../shell/ribbon/commands.rs"),
    include_str!("../shell/ribbon/items.rs"),
    include_str!("../shell/ribbon/layout.rs"),
    include_str!("../shell/ribbon/model_tiles.rs"),
    include_str!("../shell/ribbon/overflow.rs"),
    include_str!("../shell/ribbon/toggles.rs"),
    include_str!("../shell/toolbar.rs"),
    include_str!("../shell/toolbar/snap.rs"),
    include_str!("../shell/pivot.rs"),
    include_str!("../shell/sun.rs"),
    include_str!("../shell/solid_modeling.rs"),
    include_str!("../shell/texture_tile.rs"),
    include_str!("../shell/dragger_modes.rs"),
    include_str!("../shell/constraint_tool/tiles.rs"),
    include_str!("../shell/device_sim.rs"),
    include_str!("../shell/play/network/popover.rs"),
    include_str!("../shell/local_run/offline.rs"),
    include_str!("../shell/rig/dialog.rs"),
    include_str!("../shell/terrain.rs"),
    include_str!("../shell/plugins/ribbon.rs"),
];

/// Interface marks, not commands: they stay glyphs in every style.
const MARKS: [&str; 9] = [
    "ChevronDown",
    "ChevronUp",
    "ChevronLeft",
    "ChevronRight",
    "Ellipsis",
    "X",
    "Check",
    "Plus",
    "Minus",
];

/// The editing commands a toolbar carries beside the ribbon's own.
const TOOLBAR_COMMANDS: [&str; 10] = [
    "Undo",
    "Undo2",
    "Redo",
    "Redo2",
    "Copy",
    "CopyPlus",
    "Scissors",
    "ClipboardPaste",
    "Trash",
    "Save",
];

fn ribbon_names() -> Vec<String> {
    let mut names: Vec<String> = RIBBON_SOURCES
        .iter()
        .flat_map(|source| source.split("IconName::").skip(1))
        .map(|rest| {
            rest.chars()
                .take_while(char::is_ascii_alphanumeric)
                .collect::<String>()
        })
        .filter(|name| !name.is_empty() && !MARKS.contains(&name.as_str()))
        .collect();
    names.sort();
    names.dedup();
    names
}

fn has_drawing(name: &str) -> bool {
    Drawings::get(&format!("{}.svg", slug_of(name))).is_some()
}

#[test]
fn every_ribbon_command_has_a_colour_drawing() {
    let names = ribbon_names();
    assert!(
        names.len() > 80,
        "the scan found only {} names",
        names.len()
    );
    let missing: Vec<&String> = names.iter().filter(|name| !has_drawing(name)).collect();
    assert!(missing.is_empty(), "no colour drawing for {missing:?}");
}

#[test]
fn the_common_toolbar_commands_have_drawings() {
    for name in TOOLBAR_COMMANDS {
        assert!(has_drawing(name), "{name}");
    }
}

#[test]
fn every_drawing_is_used() {
    let names = ribbon_names();
    for file in Drawings::iter() {
        let stem = file.trim_end_matches(".svg");
        let used = names
            .iter()
            .map(String::as_str)
            .chain(TOOLBAR_COMMANDS)
            .any(|name| slug_of(name) == stem);
        assert!(used, "{file} is drawn but nothing names it");
    }
}

#[test]
fn every_drawing_rasterizes_on_both_grounds() {
    for file in Drawings::iter() {
        let svg = String::from_utf8(Drawings::get(&file).unwrap().data.into_owned()).unwrap();
        for dark in [true, false] {
            let svg = recolour(&svg, dark);
            assert!(!svg.contains("#0A0A0"), "{file} keeps a placeholder");
            let image = crate::class_icons::rasterize_at(svg.as_bytes(), 48);
            assert!(image.is_some(), "{file} does not rasterize");
        }
    }
}

#[test]
fn drawings_sit_on_the_24px_grid() {
    for file in Drawings::iter() {
        let svg = String::from_utf8(Drawings::get(&file).unwrap().data.into_owned()).unwrap();
        assert!(svg.contains(r#"viewBox="0 0 24 24""#), "{file}");
    }
}

#[test]
fn slugs_follow_lucide_file_names() {
    assert_eq!(slug(IconName::MousePointer2), "mouse-pointer-2");
    assert_eq!(slug(IconName::Move3d), "move-3d");
    assert_eq!(slug(IconName::SquareTerminal), "square-terminal");
    assert_eq!(slug(IconName::LampWallUp), "lamp-wall-up");
    assert_eq!(slug(IconName::Undo), "undo-2");
    assert_eq!(slug(IconName::Box), "box");
}

#[test]
fn style_keys_round_trip() {
    for style in IconStyle::ALL {
        match style.key() {
            Some(key) => assert_eq!(IconStyle::from_key(key), Some(style)),
            None => assert_eq!(style, IconStyle::Theme),
        }
    }
    assert_eq!(IconStyle::from_key("color"), Some(IconStyle::Colour));
    assert_eq!(IconStyle::from_key("glossy"), None);
}
