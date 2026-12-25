//! The Output panel: Studio's own scrollback of every Command Bar run, kept
//! around after the Command Bar's own one-line label (see
//! `command_bar::Feedback`) is overwritten by the next run.
//!
//! `shell::command::run_command` appends one [`OutputEntry`] per run, success
//! or failure, to the [`OutputLog`] `Shell` owns; this module renders that
//! log as the Output panel's body plus its strip controls (search, filter,
//! Clear). `shell::workspace` wires the panel into its dock, overflow menu
//! and "Show Timestamp" toggle included. Each row's colour comes from its
//! `row_kind::RowKind`, so `print`/success, `warn` and `error` each read
//! distinctly, as in Studio's own Output window.
//!
//! Clicking a logged entry recalls its source back into the Command Bar
//! (see [`Shell::recall_command`]) instead of Studio's own Up/Down-through-history:
//! the vendored `InputState` (see `gpui-base`) binds `up`/`down` to cursor
//! movement in its own key context already, so intercepting them from outside
//! without breaking ordinary editing would mean fighting that binding rather
//! than working with it. A clickable list gets the same "browse and recall"
//! behaviour without the fight.

use std::collections::HashSet;

use rbx_lua::PrintPart;

use crate::shell::chrome::ScrollbarY as _;
use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::tokens;

use crate::command_bar::Feedback;

use super::Shell;

mod controls;
mod entry;
mod filter;
pub(crate) mod game;
mod rich;
mod row_kind;
mod rows;
mod tables;

pub(crate) use entry::OutputEntry;
use entry::{truncate, LABEL_MAX_LEN};
pub(crate) use filter::{ContextFilter, OutputFilter};
#[cfg(test)]
use {entry::SOURCE_MAX_LEN, row_kind::RowKind};

/// How many runs the log keeps before dropping the oldest. Unlike
/// `History`'s 50 (whole-DOM snapshots, genuinely expensive to keep many of),
/// an entry here is two short strings, a much higher cap costs nothing, so
/// this is an order of magnitude up rather than matched exactly.
pub(crate) const CAP: usize = 200;

/// The `source` every [`OutputLog::push_warning`] entry carries, there is no
/// command behind a warning the way there is behind a Command Bar run, so
/// this is what shows in the row's source column instead.
const WARNING_SOURCE: &str = "warning";

/// The Output Filter box's width at the strip's far end, as Studio's sits;
/// it gives way first when the dock gets narrow.
const SEARCH_WIDTH: f32 = 200.0;

/// A bounded, append-only log of Command Bar runs, oldest first, newest at
/// the bottom, the order Studio's own Output window scrolls in.
#[derive(Default)]
pub(crate) struct OutputLog {
    entries: Vec<OutputEntry>,
    /// The edit DataModel's `LogService:GetLogHistory()`, shared with the
    /// plugin host and the Command Bar, which record their own lines in it;
    /// [`OutputLog::push`] records the editor's.
    history: rbx_lua::LogHistory,
    next_id: u64,
    /// Printed tables whose open state is the opposite of the default (see
    /// `OutputDisplay::tables_expanded`), as (entry id, path of entry
    /// indices from the printed table down). Flipping the default then
    /// flips every untouched table and keeps what was clicked clicked.
    flipped: HashSet<(u64, Vec<u32>)>,
    /// The Command Bar run [`OutputLog::push_run`] files lines under.
    run: u64,
}

impl OutputLog {
    /// Every entry, oldest first.
    pub(crate) fn entries(&self) -> &[OutputEntry] {
        &self.entries
    }

    pub(crate) fn log_history(&self) -> rbx_lua::LogHistory {
        self.history.clone()
    }

    /// [`OutputLog::append`] for a line of the editor's own, which the
    /// edit DataModel's history takes too.
    pub(crate) fn push(&mut self, source: &str, feedback: Feedback) {
        let line = match &feedback {
            Feedback::Output(text) => Some((rbx_lua::MessageType::Output, text)),
            Feedback::Info(text) => Some((rbx_lua::MessageType::Info, text)),
            Feedback::Warning(text) => Some((rbx_lua::MessageType::Warning, text)),
            Feedback::Error(text) => Some((rbx_lua::MessageType::Error, text)),
            Feedback::Idle | Feedback::Silent => None,
        };
        if let Some((kind, text)) = line {
            self.history.push(kind, text.clone());
        }
        self.append(source, feedback);
    }

    /// Appends one run, dropping the oldest entry first if the log is
    /// already at [`CAP`], same drop-oldest shape as `History::push`.
    fn append(&mut self, source: &str, feedback: Feedback) {
        if self.entries.len() >= CAP {
            let dropped = self.entries.remove(0).id;
            self.flipped.retain(|(id, _)| *id != dropped);
        }
        self.entries
            .push(OutputEntry::new(self.next_id, source, feedback));
        self.next_id += 1;
    }

    /// [`OutputLog::append`] for a line a plugin printed, `source` being
    /// the plugin's name: the plugin host has recorded it already.
    pub(crate) fn push_plugin(&mut self, source: &str, feedback: Feedback) {
        self.append(source, feedback);
        if let Some(entry) = self.entries.last_mut() {
            entry.plugin = true;
        }
    }

    /// [`OutputLog::append`] for a Command Bar run, keeping its `print`
    /// calls' structure when one of them printed a table. The Command Bar
    /// recorded its lines already.
    pub(crate) fn push_run(
        &mut self,
        source: &str,
        feedback: Feedback,
        printed: Vec<Vec<PrintPart>>,
    ) {
        self.append(source, feedback);
        if let Some(entry) = self.entries.last_mut() {
            entry.code = true;
            entry.run = self.run;
        }
        let has_table = printed
            .iter()
            .flatten()
            .any(|part| matches!(part, PrintPart::Table(_)));
        if let (true, Some(entry)) = (has_table, self.entries.last_mut()) {
            entry.printed = printed;
        }
    }

    /// Starts a new Command Bar run: what [`OutputLog::push_run`] files
    /// from here on is that run's.
    pub(crate) fn begin_run(&mut self) {
        self.run += 1;
    }

    /// Whether the printed table at `path` in entry `id` is open, given
    /// whether tables open by default.
    pub(crate) fn table_open(&self, id: u64, path: &[u32], by_default: bool) -> bool {
        by_default != self.flipped.contains(&(id, path.to_vec()))
    }

    pub(crate) fn toggle_table(&mut self, id: u64, path: Vec<u32>) {
        let key = (id, path);
        if !self.flipped.remove(&key) {
            self.flipped.insert(key);
        }
    }

    /// [`OutputLog::push`], unless the newest entry is already this very one
    /// from the same source, pushed within the last half second: one key
    /// press that two handlers both act on is still one row.
    pub(crate) fn push_once(&mut self, source: &str, feedback: Feedback) {
        let repeat = self.entries.last().is_some_and(|last| {
            last.source == source
                && last.feedback == feedback
                && last
                    .timestamp
                    .elapsed()
                    .is_ok_and(|age| age < std::time::Duration::from_millis(500))
        });
        if !repeat {
            self.push(source, feedback);
        }
    }

    /// Appends a message from the running game (`print`/`warn`/an error):
    /// `feedback` carries its level and Roblox's whole message, stack
    /// included; `game::parse` splits it for the row. `printed` is a print's
    /// structured arguments (kept only when one is a table) and `origin` the
    /// script line that printed it, used when the message names no location.
    pub(crate) fn push_game(
        &mut self,
        context: game::Context,
        feedback: Feedback,
        printed: Vec<PrintPart>,
        origin: Option<game::Location>,
    ) {
        let text = match &feedback {
            Feedback::Output(text)
            | Feedback::Info(text)
            | Feedback::Error(text)
            | Feedback::Warning(text) => text,
            Feedback::Idle | Feedback::Silent => return,
        };
        let mut message = game::parse(context, text);
        if message.location.is_none() {
            message.location = origin;
        }
        let has_table = printed
            .iter()
            .any(|part| matches!(part, PrintPart::Table(_)));
        // A Play peer's lines are its own DataModel's history, not the
        // edit session's.
        self.append(context.label(), feedback);
        if let Some(entry) = self.entries.last_mut() {
            entry.game = Some(message);
            if has_table {
                entry.printed = vec![printed];
            }
        }
    }

    /// Appends one warning from somewhere other than a Command Bar run (an
    /// asset-fetch/decode failure, a texture that fell back to a default),
    /// same drop-oldest-at-[`CAP`] shape as [`OutputLog::push`], which this
    /// is not: it is neither a run's output nor an error, and
    /// [`OutputFilter::Warnings`] is the bucket that owns it.
    pub(crate) fn push_warning(&mut self, message: &str) {
        self.push(WARNING_SOURCE, Feedback::Warning(message.to_string()));
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.flipped.clear();
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// The entries the panel draws: the level and context filters, then the
    /// search box's text narrowing what survives them. `query` is taken already trimmed,
    /// the caller reads it off an `InputState`, where a trailing space is a
    /// keystroke in progress rather than part of what is being looked for.
    pub(crate) fn filtered<'a>(
        &'a self,
        filter: OutputFilter,
        context: ContextFilter,
        query: &'a str,
    ) -> impl Iterator<Item = &'a OutputEntry> {
        self.entries.iter().filter(move |entry| {
            filter.matches(entry) && context.matches(entry) && entry.matches_query(query)
        })
    }
}

impl Shell {
    /// Recalls a past run's source back into the Command Bar's input, focused
    /// and ready to edit or re-run, the click-to-recall alternative to
    /// Studio's own Up/Down-through-history (see this module's doc comment
    /// for why the Output panel takes that approach instead).
    pub(super) fn recall_command(
        &mut self,
        source: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.command_bar.input().update(cx, |input, cx| {
            input.set_value(source, window, cx);
        });
        let handle = self.command_bar.input().read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    }

    pub(super) fn output_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let filter = self.output_filter;
        let show = rows::Show {
            timestamp: self.output_show_timestamps,
            display: self.output_display,
            rich: self.output_rich_text,
        };
        let query = self.output_search.read(cx).value().trim().to_lowercase();
        // Like Studio, the log follows new lines while it sits at its
        // bottom, and stays put once scrolled up to read.
        let scroll = &self.output_scroll;
        if follows_tail(scroll.offset().y, scroll.max_offset().y) {
            scroll.scroll_to_bottom();
        }
        let entries: Vec<&OutputEntry> = self
            .output
            .filtered(filter, self.output_context, &query)
            .collect();

        let list = if entries.is_empty() {
            v_flex()
                .flex_1()
                .px(px(8.))
                .py(px(6.))
                .text_size(tokens::text_xs())
                .line_height(tokens::line_sm())
                .text_color(tokens::text_placeholder())
                .child(if self.output.is_empty() {
                    t!("output-empty")
                } else {
                    t!("output-no-match")
                })
        } else {
            let mut rows = v_flex().flex_1().py(px(4.));
            let mut previous: Option<&OutputEntry> = None;
            for (index, (entry, count)) in collapse_repeats(&entries).into_iter().enumerate() {
                // A run's source is echoed once, above its first line.
                let echo =
                    entry.code && previous.is_none_or(|last| !last.code || last.run != entry.run);
                rows = rows.child(rows::output_row(
                    entry,
                    count,
                    echo,
                    index,
                    show,
                    &self.output,
                    cx,
                ));
                previous = Some(entry);
            }
            rows
        };

        v_flex().size_full().child(
            div()
                .id("output-log")
                .flex_1()
                .overflow_y_scroll()
                .track_scroll(&self.output_scroll)
                .pr(super::chrome::SCROLLBAR_GUTTER)
                .child(list)
                .scrollbar_y(&self.output_scroll),
        )
    }
}

/// Runs of the very same line back to back folded into one row and how
/// many times it came in, Studio's `(x2)`. The row shows the newest.
fn collapse_repeats<'a>(entries: &[&'a OutputEntry]) -> Vec<(&'a OutputEntry, usize)> {
    let mut rows: Vec<(&OutputEntry, usize)> = Vec::new();
    for &entry in entries {
        match rows.last_mut() {
            Some((last, count)) if last.repeats(entry) => {
                *last = entry;
                *count += 1;
            }
            _ => rows.push((entry, 1)),
        }
    }
    rows
}

/// Whether the log sat at its bottom when it was last laid out (`offset`
/// runs from 0 down to `-max`). One that fits has no room to scroll and
/// counts as at its bottom, so it follows from the first line that spills.
fn follows_tail(offset: Pixels, max: Pixels) -> bool {
    -offset >= max - px(1.)
}

#[cfg(test)]
mod tests;
