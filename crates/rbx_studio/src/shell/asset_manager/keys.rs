//! The browser's keyboard. The tiles take the arrows, Home, End and the
//! page keys, with Shift to extend; Ctrl+A and Ctrl+C; Enter for what uses
//! it (or to insert it from an inventory); Space to hear a sound. Typing
//! anything else goes to the search field.

use gpui_kit::*;

use super::collect::Kind;
use super::filter::uses;
use super::grid::Step;
use super::Shell;
use crate::shell::tree_keys::typeahead_char;

/// What a key does to the cursor, with `rows` on screen.
fn step(key: &str, rows: usize) -> Option<Step> {
    Some(match key {
        "left" => Step::Left,
        "right" => Step::Right,
        "up" => Step::Up,
        "down" => Step::Down,
        "home" => Step::First,
        "end" => Step::Last,
        "pageup" => Step::PageUp(rows),
        "pagedown" => Step::PageDown(rows),
        _ => return None,
    })
}

impl Shell {
    /// A key pressed in the dock; whether it was used.
    pub(super) fn asset_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let command = modifiers.secondary();
        if command && key == "f" {
            self.focus_asset_search(window, cx);
            return true;
        }
        let here = self.asset_manager.focus.as_ref();
        if !here.is_some_and(|focus| focus.is_focused(window)) {
            let searching = self
                .asset_manager
                .query
                .as_ref()
                .is_some_and(|query| query.read(cx).focus_handle(cx).is_focused(window));
            // Enter comes as the field's own event.
            let leave = searching && key == "down";
            if leave {
                self.leave_asset_search(window, cx);
            }
            return leave;
        }
        match key {
            "a" if command => {
                let shown = self.shown_assets(cx);
                self.asset_manager.selection.all(shown.keys());
            }
            "c" if command => self.copy_asset_ids(cx),
            _ if command || modifiers.alt => return false,
            "escape" if self.asset_manager.selection.len() > 0 => {
                self.asset_manager.selection.clear()
            }
            "enter" => self.act_on_assets(cx),
            "space" => {
                let picked = self.picked_assets(cx);
                if let [(key, Kind::Sound)] = picked.as_slice() {
                    self.play_asset_sound(key, cx);
                }
            }
            // The Explorer's selection must not go while the keyboard is
            // here.
            "delete" | "backspace" => {}
            _ => {
                let rows = self.asset_rows_on_screen();
                if let Some(step) = step(key, rows) {
                    self.move_asset_cursor(step, modifiers.shift, cx);
                } else if let Some(typed) = typeahead_char(&event.keystroke) {
                    self.focus_asset_search(window, cx);
                    if let Some(query) = &self.asset_manager.query {
                        query.update(cx, |query, cx| {
                            query.set_value("", window, cx);
                            query.insert(typed.to_string(), window, cx);
                        });
                    }
                } else {
                    return false;
                }
            }
        }
        cx.notify();
        true
    }

    pub(in crate::shell) fn focus_asset_search(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ensure_asset_query(window, cx);
        if let Some(query) = &self.asset_manager.query {
            query.update(cx, |query, cx| query.focus(window, cx));
        }
    }

    /// Out of the search field and onto what it found.
    pub(super) fn leave_asset_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = &self.asset_manager.focus {
            focus.focus(window, cx);
        }
        self.move_asset_cursor(Step::First, false, cx);
    }

    /// Enter and a double-click: what uses the selection, or, when nothing
    /// in the place does, the selection inserted.
    pub(super) fn act_on_assets(&mut self, cx: &mut Context<Self>) {
        let picked = self.picked_assets(cx);
        let manager = &self.asset_manager;
        let used = picked
            .iter()
            .filter_map(|(key, _)| manager.in_place(key))
            .any(|asset| uses(asset) > 0 || !asset.texts.is_empty());
        match used {
            true => self.select_asset_users(cx),
            false => self.insert_picked_assets(cx),
        }
    }

    fn move_asset_cursor(&mut self, step: Step, extend: bool, cx: &mut Context<Self>) {
        let shown = self.shown_assets(cx);
        let grid = self.asset_grid(shown.len()).grid;
        let manager = &mut self.asset_manager;
        let at = manager
            .selection
            .cursor()
            .and_then(|cursor| shown.position(cursor));
        let Some(to) = grid.moved(at, step) else {
            return;
        };
        let Some(asset) = shown.get(to) else {
            return;
        };
        match extend {
            true => manager.selection.range(shown.keys(), &asset.key),
            false => manager.selection.only(asset.key.clone()),
        }
        manager
            .scroll
            .scroll_to_item(grid.row_of(to), ScrollStrategy::Nearest);
        cx.notify();
    }
}
