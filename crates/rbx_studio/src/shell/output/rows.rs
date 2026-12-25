//! Drawing one Output line the way Studio's Output prints it: monospace, a
//! dim timestamp, the message in its level's colour, a `(x3)` when the same
//! line came in several times in a row, and a dim `-  Studio` (or Server,
//! Client, the plugin's name) after it. A Command Bar run ([`output_row`])
//! echoes its source first; a message from the running game ([`game_row`])
//! carries its stack and its `Script:line`.

use gpui_kit::component::{h_flex, v_flex, ActiveTheme};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::settings::OutputDisplay;
use crate::tokens;

use super::row_kind::RowColor;
use super::{game, rich, tables, truncate, OutputEntry, OutputLog, Shell, LABEL_MAX_LEN};

/// What the panel's display toggles say every row shows.
#[derive(Debug, Clone, Copy)]
pub(super) struct Show {
    pub(super) timestamp: bool,
    pub(super) display: OutputDisplay,
    /// Rich text tags drawn rather than shown (see `rich`).
    pub(super) rich: bool,
}

/// The colour a row's level paints with, `None` for the default text.
fn level_color(color: RowColor, cx: &App) -> Option<Hsla> {
    match color {
        RowColor::Default => None,
        RowColor::Info => Some(tokens::output_info().into()),
        RowColor::Warning => Some(cx.theme().warning),
        RowColor::Danger => Some(cx.theme().danger),
    }
}

/// One log line's frame: monospace, tight, a faint wash under the pointer
/// so a long line is easy to follow across the dock.
fn line_frame(index: usize) -> Stateful<Div> {
    h_flex()
        .id(("output-entry", index))
        .w_full()
        .items_start()
        .gap(px(10.))
        .px(px(8.))
        .py(px(1.))
        .font_family(tokens::font_mono())
        .text_size(tokens::text_sm())
        .line_height(tokens::line_sm())
        .hover(|this| this.bg(tokens::hover_subtle()))
}

/// The dim timestamp column, when Show Timestamp is on.
fn timestamp(entry: &OutputEntry, show: Show) -> Option<Div> {
    show.timestamp.then(|| {
        div()
            .flex_none()
            .text_color(tokens::text_muted())
            .child(entry.timestamp_label())
    })
}

/// `(xN)` after a message that came in `count` times in a row.
fn repeats(count: usize) -> Option<Div> {
    (count > 1).then(|| {
        div()
            .flex_none()
            .text_color(tokens::text_muted())
            .child(format!("(x{count})"))
    })
}

/// The dim `-  Studio` that says where a line came from.
fn tag(label: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .whitespace_nowrap()
        .text_color(tokens::text_muted())
        .child(format!("-  {}", label.into()))
}

/// One row of the log. A run that printed a table draws its `print` lines
/// with each table as an expandable tree instead of the flat label, unless
/// Log Mode is on. `echo` is a run's first line, which shows the source
/// that was run above it. Clicking a Command Bar run recalls its source.
pub(super) fn output_row(
    entry: &OutputEntry,
    count: usize,
    echo: bool,
    index: usize,
    show: Show,
    log: &OutputLog,
    cx: &mut Context<Shell>,
) -> AnyElement {
    if let Some(message) = &entry.game {
        return game_row(entry, message, count, index, show, log, cx).into_any_element();
    }
    let color = level_color(entry.kind().color(), cx);
    let label = entry.label();
    let tables = !entry.printed.is_empty() && !show.display.log_mode;

    // `min_w_0` is what wraps a long message instead of cutting it at the
    // panel edge: gpui measures text's min-content width unwrapped, so
    // without it the label refuses to shrink and runs out of the row.
    let message = (tables || !label.is_empty()).then(|| {
        div()
            .min_w_0()
            .when_some(color, |this, color| this.text_color(color))
            .map(|this| {
                if tables {
                    this.child(tables::printed(entry, show, log, cx).into_any_element())
                } else {
                    this.child(rich::text(label, show.rich))
                }
            })
    });
    // What a row is tagged with: Studio for the editor's own lines, the
    // plugin's or the tool's name otherwise.
    let source = if entry.code || entry.is_bare_warning() {
        SharedString::from(t!("output-context-studio"))
    } else {
        SharedString::from(entry.source().to_string())
    };
    let first = h_flex()
        .flex_1()
        .min_w_0()
        .items_start()
        .gap(px(10.))
        .children(message)
        .children(repeats(count))
        .when(show.display.context, |this| this.child(tag(source)));

    let body = if echo {
        // Studio echoes what was run before what it said.
        v_flex()
            .flex_1()
            .min_w_0()
            .child(
                h_flex()
                    .min_w_0()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_none()
                            .text_color(tokens::text_muted())
                            .child(">"),
                    )
                    .child(div().min_w_0().truncate().child(source_text(entry, cx))),
            )
            .when(tables || !entry.label().is_empty(), |this| {
                this.child(first)
            })
    } else {
        v_flex().flex_1().min_w_0().child(first)
    };

    let recall = entry.code.then(|| entry.source().to_string());
    line_frame(index)
        .children(timestamp(entry, show))
        .child(body)
        .when_some(recall, |this, source| {
            this.cursor_pointer()
                .on_click(cx.listener(move |shell, _, window, cx| {
                    shell.recall_command(&source, window, cx);
                }))
        })
        .into_any_element()
}

/// A Command Bar run's source in the script editor's syntax colours, from
/// the active theme, so it reads the same as in the Command Bar.
fn source_text(entry: &OutputEntry, cx: &App) -> StyledText {
    let theme = &cx.theme().highlight_theme;
    let highlights = entry
        .source_runs()
        .into_iter()
        .filter_map(|(range, name)| Some((range, theme.style(name)?)))
        .collect::<Vec<_>>();
    StyledText::new(entry.truncated_source()).with_highlights(highlights)
}

/// A click that opens `location`'s script at its line (`Shell::play_reveal`).
fn reveal(
    context: game::Context,
    location: &game::Location,
    cx: &mut Context<Shell>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let location = location.clone();
    let shell = cx.weak_entity();
    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        cx.stop_propagation();
        let _ = shell.update(cx, |shell, cx| {
            shell.play_reveal(context, &location, window, cx);
        });
    }
}

/// A Play message (see `game`): the message in the level's colour with the
/// error's stack frames under it, then `-  Server` in its context colour
/// (Show Context) and `-  Script:line` (Show Source).
/// Clicking the row, its location or a frame opens that script at that line
/// (`Shell::play_reveal`); nothing is recalled into the Command Bar.
fn game_row(
    entry: &OutputEntry,
    message: &game::GameMessage,
    count: usize,
    index: usize,
    show: Show,
    log: &OutputLog,
    cx: &mut Context<Shell>,
) -> impl IntoElement {
    let color = level_color(entry.kind().color(), cx);
    let context = message.context;
    let tag_color = match context {
        game::Context::Server | game::Context::LocalRun => tokens::output_server(),
        game::Context::Client => tokens::output_client(),
    };

    let text = div()
        .min_w_0()
        .when_some(color, |this, color| this.text_color(color))
        .map(|this| {
            if entry.printed.is_empty() || show.display.log_mode {
                this.child(rich::text(
                    truncate(&message.text, LABEL_MAX_LEN),
                    show.rich,
                ))
            } else {
                this.child(tables::printed(entry, show, log, cx).into_any_element())
            }
        });
    let mut first = h_flex()
        .flex_1()
        .min_w_0()
        .items_start()
        .gap(px(10.))
        .child(text)
        .children(repeats(count));
    if show.display.context {
        first = first.child(
            tag(match context {
                game::Context::Server => t!("output-context-server"),
                game::Context::Client => t!("output-context-client"),
                game::Context::LocalRun => t!("output-context-local-run"),
            })
            .text_color(tag_color),
        );
    }
    if let Some(location) = message.location.as_ref().filter(|_| show.display.source) {
        first = first.child(
            div()
                .id(("output-entry-location", index))
                .flex_none()
                .text_color(tokens::text_muted())
                .cursor_pointer()
                .hover(|this| this.text_color(tag_color).underline())
                .on_click(reveal(context, location, cx))
                .child(format!("-  {}", location.short())),
        );
    }

    let mut body = v_flex().flex_1().min_w_0().child(first);
    // The stack as Studio's Output prints it, line for line between `Stack
    // Begin` and `Stack End` in the info colour; each frame opens its script.
    let stack_line = || div().min_w_0().text_color(tokens::output_info());
    if !message.frames.is_empty() {
        body = body.child(stack_line().child("Stack Begin"));
    }
    for (frame_index, frame) in message.frames.iter().enumerate() {
        let line = format!(
            "Script '{}', Line {}{}{}",
            frame.location.path,
            frame.location.line,
            if frame.detail.is_empty() { "" } else { " " },
            frame.detail
        );
        body = body.child(
            stack_line()
                .id(SharedString::from(format!(
                    "output-entry-{index}-frame-{frame_index}"
                )))
                .cursor_pointer()
                .hover(|this| this.underline())
                .on_click(reveal(context, &frame.location, cx))
                .child(line),
        );
    }
    if !message.frames.is_empty() {
        body = body.child(stack_line().child("Stack End"));
    }

    let mut row = line_frame(index)
        .children(timestamp(entry, show))
        .child(body);
    if let Some(location) = &message.location {
        row = row.cursor_pointer().on_click(reveal(context, location, cx));
    }
    row
}
