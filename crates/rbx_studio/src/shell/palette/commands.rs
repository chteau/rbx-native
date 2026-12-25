//! What the palette lists and in what order: every enabled menu-bar item,
//! the transform tools, the ribbon's live commands, and a "focus" command
//! per dock and per document, read from the definitions those already
//! live in, never a second list of names. Quick Open's instance rows are
//! built by `instances`.

use gpui_kit::{Action, OwnedMenu, OwnedMenuItem, SharedString};
use rbx_dom::Ref;

use crate::change_class::{letters, rank_split, words, Tier};
use crate::menu_bar::*;
use crate::shell::chrome::Document;
use crate::shell::ribbon::{self, RibbonCommand};
use crate::shell::Panel;
use crate::transform::Tool;

/// What running a row does.
pub(in crate::shell) enum Run {
    /// A menu-bar item: dispatched exactly as clicking it would be.
    Action(Box<dyn Action>),
    Tool(Tool),
    Ribbon(RibbonCommand),
    /// Opens the dock (or brings its tab forward) and, where the dock has
    /// a keyboard entry point, moves focus into it.
    Focus(Panel),
    /// Brings a document tab to the front and focuses its surface.
    Document(Document),
    /// Quick Open's own row: a script opens in the Script Editor, anything
    /// else is selected in the Explorer, as Studio's does.
    Instance(Ref),
}

pub(in crate::shell) struct Command {
    /// `Category: Name`, VS Code's shape, the category is what tells the
    /// View menu's Explorer toggle apart from focusing the Explorer. For an
    /// instance, its full path. Also the key recency is remembered by.
    pub(in crate::shell) label: SharedString,
    /// The name without its category, which a prefix match is tried on
    /// first: "save" should rank Save above Edit: Paste's scattered letters.
    pub(in crate::shell) name: SharedString,
    /// An instance's path, shown dimmed beside its name.
    pub(in crate::shell) detail: Option<SharedString>,
    /// Display text from `shortcuts::hint`, e.g. `Ctrl+S`.
    pub(in crate::shell) hint: Option<String>,
    pub(in crate::shell) run: Run,
    /// Whether running it needs Roblox's servers: greyed out offline.
    pub(in crate::shell) needs_roblox: bool,
    /// `name` and `label` lower-cased and split into words once, here,
    /// rather than on every keystroke for every row: Quick Open ranks every
    /// instance in the place (see `change_class::rank_split`).
    name_key: Key,
    label_key: Key,
}

struct Key {
    lower: String,
    words: Vec<Vec<char>>,
}

impl Key {
    fn new(text: &str) -> Self {
        Self {
            lower: text.to_lowercase(),
            words: words(text),
        }
    }
}

impl Command {
    pub(in crate::shell) fn new(
        label: SharedString,
        name: SharedString,
        detail: Option<SharedString>,
        hint: Option<String>,
        run: Run,
    ) -> Self {
        let needs_roblox = match &run {
            Run::Action(action) => crate::offline::needs_roblox(action.as_ref()),
            Run::Ribbon(command) => command.needs_roblox(),
            _ => false,
        };
        Self {
            needs_roblox,
            name_key: Key::new(&name),
            label_key: Key::new(&label),
            label,
            name,
            detail,
            hint,
            run,
        }
    }

    /// Whether the row is greyed out right now.
    pub(in crate::shell) fn cut_off(&self) -> bool {
        self.needs_roblox && crate::offline::blocked()
    }

    /// What the row reads: an instance by its name (its path is the
    /// detail), a command by its whole label.
    pub(in crate::shell) fn text(&self) -> SharedString {
        match self.detail {
            Some(_) => self.name.clone(),
            None => self.label.clone(),
        }
    }
}

/// Every command, in menu-bar order, then the tools, the ribbon, the docks
/// and the documents. `panels` is what the current document can show (see
/// `Shell::document_hides`).
pub(in crate::shell) fn registry(
    menus: &[OwnedMenu],
    panels: impl IntoIterator<Item = Panel>,
) -> Vec<Command> {
    let command = |category: &str, name: &str, hint, run| {
        Command::new(
            t!("misc6-palette-entry", category = category, name = name).into(),
            name.to_owned().into(),
            None,
            hint,
            run,
        )
    };
    let mut commands = Vec::new();
    // Walks a menu and its submenus: a command in a submenu is still a
    // palette row, filed under the top-level menu's name.
    fn walk(
        items: &[OwnedMenuItem],
        category: &str,
        commands: &mut Vec<Command>,
        command: &impl Fn(&str, &str, Option<String>, Run) -> Command,
    ) {
        for item in items {
            let (name, action) = match item {
                OwnedMenuItem::Action {
                    name,
                    action,
                    disabled: false,
                    ..
                } => (name, action),
                OwnedMenuItem::Submenu(sub) => {
                    walk(&sub.items, category, commands, command);
                    continue;
                }
                _ => continue,
            };
            // The palette does not list its own openers: from inside it,
            // either would only do what typing or deleting `>` does.
            let any = action.as_any();
            if any.is::<MenuCommandPalette>() || any.is::<MenuQuickOpen>() {
                continue;
            }
            // A command two menus hold (View's and Window's debugging
            // tools) is one row, under the first.
            let listed = commands.iter().any(|command: &Command| {
                matches!(&command.run, Run::Action(listed) if listed.partial_eq(action.as_ref()))
            });
            if listed {
                continue;
            }
            commands.push(command(
                category,
                name.trim_end_matches('…'),
                hint(action.as_ref()),
                Run::Action(action.boxed_clone()),
            ));
        }
    }
    for menu in menus {
        walk(&menu.items, &menu.name, &mut commands, &command);
    }
    commands.extend(Tool::TRANSFORM.into_iter().map(|tool| {
        let hint = tool_command(tool).and_then(crate::shortcuts::hint);
        command(
            t!("misc6-palette-tool"),
            tool.label(),
            hint,
            Run::Tool(tool),
        )
    }));
    commands.extend(
        ribbon::palette_entries()
            .into_iter()
            .map(|(category, name, hint, run)| command(category, &name, hint, Run::Ribbon(run))),
    );
    commands.extend(panels.into_iter().map(|panel| {
        command(
            t!("misc6-palette-view"),
            &t!("misc6-palette-focus", name = panel.title()),
            None,
            Run::Focus(panel),
        )
    }));
    let documents = Document::ALL.into_iter().filter(|d| d.offered());
    commands.extend(documents.map(|document| {
        command(
            t!("misc6-palette-view"),
            &t!("misc6-palette-focus", name = document.name()),
            None,
            Run::Document(document),
        )
    }));
    commands
}

/// The display text of the shortcut bound to a menu action, as the
/// shortcuts store currently has it.
fn hint(action: &dyn Action) -> Option<String> {
    crate::shortcuts::command_for_action(action).and_then(crate::shortcuts::hint)
}

fn tool_command(tool: Tool) -> Option<crate::shortcuts::Command> {
    use crate::shortcuts::Command;
    match tool {
        Tool::Select => Some(Command::ToolSelect),
        Tool::Move => Some(Command::ToolMove),
        Tool::Scale => Some(Command::ToolScale),
        Tool::Rotate => Some(Command::ToolRotate),
        Tool::Transform => Some(Command::ToolTransform),
        Tool::Sun | Tool::Pivot | Tool::Terrain | Tool::Constraint => None,
    }
}

/// Whether `query` asks for commands rather than instances: Studio's Quick
/// Open switches to its actions on a leading `>`, and so does this.
pub(super) fn wants_actions(query: &str) -> bool {
    query.trim_start().starts_with('>')
}

/// The rows `query` keeps, best first, as indices into `commands`.
///
/// Studio's Quick Open floats recent items to the top, so `recent` (labels,
/// most recent first) leads an empty query and breaks ties within a match
/// tier; registry order breaks the rest. Action mode's leading `>` is not
/// part of what is searched for. The label (category or path) counts only
/// as a prefix or by word starts: scattered across a long dotted path,
/// almost any letters match.
pub(in crate::shell) fn filter(
    commands: &[Command],
    query: &str,
    recent: &[SharedString],
) -> Vec<usize> {
    let query = query.trim().trim_start_matches('>').trim().to_lowercase();
    let letters = letters(&query);
    let rank_one = |key: &Key, scattered: bool| {
        rank_split(&query, &letters, &key.lower, &key.words, scattered)
    };
    let recency = |command: &Command| {
        recent
            .iter()
            .position(|label| *label == command.label)
            .unwrap_or(usize::MAX)
    };
    // `false` sorts first: within a tier, a match on the name beats one
    // that needed the category's (or the path's) letters too.
    let mut kept: Vec<(Tier, bool, usize, usize)> = commands
        .iter()
        .enumerate()
        .filter_map(|(index, command)| {
            let (tier, by_label) = match query.is_empty() {
                true => (Tier::Prefix, false),
                false => [
                    rank_one(&command.name_key, true).map(|tier| (tier, false)),
                    rank_one(&command.label_key, false).map(|tier| (tier, true)),
                ]
                .into_iter()
                .flatten()
                .min()?,
            };
            Some((tier, by_label, recency(command), index))
        })
        .collect();
    kept.sort_unstable();
    kept.into_iter().map(|(.., index)| index).collect()
}
