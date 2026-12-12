use gpui_kit::assets::IconName;

use super::commands::{find, for_tile, icon};
use crate::menu_bar::menus;
use crate::shell::palette::{registry, Command, Run};
use crate::shell::Panel;
use crate::transform::Tool;

fn all() -> Vec<Command> {
    registry(&menus(&[], &[]), Panel::ALL)
}

/// A toolbar stores palette labels, so every row the palette lists has to
/// come back from its own label.
#[test]
fn every_palette_row_is_found_again_by_its_label() {
    let commands = all();
    for command in &commands {
        let found = find(&commands, &command.label).expect("found");
        assert_eq!(found.label, command.label);
    }
    assert!(find(&commands, "Edit: No Such Thing").is_none());
}

/// Right-click › Add to Toolbar names the command a tile runs: a menu
/// command where the menus have one, a tool, a dock.
#[test]
fn a_ribbon_tile_names_the_command_it_runs() {
    let commands = all();
    let label = |tile| for_tile(&commands, tile).map(|c| c.label.to_string());
    assert_eq!(label("Group").as_deref(), Some("Edit: Group"));
    assert_eq!(label("Ungroup").as_deref(), Some("Edit: Ungroup"));
    assert_eq!(label("Move").as_deref(), Some("Tool: Move"));
    assert_eq!(label("Select").as_deref(), Some("Tool: Select"));
    assert_eq!(label("Data Stores").as_deref(), Some("File: Data Stores"));
    // A tile that opens a menu of kinds runs no single command.
    assert_eq!(label("Geometric"), None);
}

/// The View menu's own entries are palette rows too, so the ribbon can be
/// moved from the palette and a toolbar can hold "Dock on Left".
#[test]
fn the_ribbon_and_toolbar_entries_are_palette_rows() {
    let commands = all();
    for label in [
        "View: Dock at Top",
        "View: Dock at Bottom",
        "View: Dock on Left",
        "View: Dock on Right",
        "View: Float",
        "View: New Toolbar",
        "View: Customize Toolbars",
    ] {
        assert!(find(&commands, label).is_some(), "{label}");
    }
}

/// Buttons draw the glyph their ribbon tile or dock tile already wears.
#[test]
fn a_button_wears_its_tiles_icon_or_its_name() {
    let commands = all();
    let glyph = |label| icon(&find(&commands, label).expect(label).run);
    assert_eq!(glyph("Tool: Move"), Some(IconName::Move3d));
    assert_eq!(glyph("Edit: Undo"), Some(IconName::Undo2));
    assert_eq!(glyph("File: Save to File"), Some(IconName::Save));
    assert_eq!(glyph("File: Save to File As"), Some(IconName::Download));
    assert_eq!(icon(&Run::Focus(Panel::Explorer)), Some(IconName::ListTree));
    assert_eq!(icon(&Run::Tool(Tool::Rotate)), Some(IconName::Rotate3d));
    // No made-up glyph for a command without an obvious one: its name.
    assert_eq!(glyph("File: Merge Place"), None);
}
