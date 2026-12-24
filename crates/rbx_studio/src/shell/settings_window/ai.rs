//! The AI assistants page: whether the MCP server runs and a client is
//! attached, the exact setup each client takes (copied in one click, or
//! merged into Claude Desktop's config for you), and what the tools do.
//! Everything it says comes from `crate::mcp::connect` and the running
//! server; this page keeps only what was clicked.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::mcp::connect::desktop::{self, Change, Installed};
use crate::mcp::connect::probe::{self, Probe};
use crate::mcp::connect::{Client, Launch, Os, SERVER_NAME};
use crate::tokens;

use super::kit::{icon, mono, secondary_button, segmented, text, toggle, OnPick, Row, Section};
use super::nav::Page;
use super::SettingsWindow;

/// How long "Copied" shows on the copy button.
const COPIED_FOR: Duration = Duration::from_secs(2);

pub(super) struct AiControls {
    client: Client,
    launch: Launch,
    home: PathBuf,
    probe: Testing,
    installed: Option<Result<Installed, String>>,
    copied: Option<Instant>,
    /// Redraws the page once a second while it shows, for the client count
    /// and "last call" age.
    ticker: Option<Task<()>>,
}

enum Testing {
    Idle,
    Running,
    Done(Result<Probe, String>),
}

impl AiControls {
    pub(super) fn new() -> Self {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_default();
        AiControls {
            client: Client::ClaudeCode,
            launch: Launch::current(),
            home,
            probe: Testing::Idle,
            installed: None,
            copied: None,
            ticker: None,
        }
    }
}

impl SettingsWindow {
    pub(super) fn ai_page(&mut self, cx: &mut Context<Self>) -> Vec<Section> {
        self.keep_ticking(cx);
        vec![
            Section::new(
                t!("settingswindow-ai-server"),
                vec![self.server_row(cx), self.clients_row(cx)],
            ),
            Section::new(t!("settingswindow-ai-connect"), self.client_rows(cx)),
            Section::new(t!("settingswindow-ai-capabilities"), capabilities()),
        ]
    }

    fn keep_ticking(&mut self, cx: &mut Context<Self>) {
        if self.ai.ticker.is_some() {
            return;
        }
        self.ai.ticker = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let showing = this.update(cx, |this, cx| {
                let showing = this.page == Page::Ai;
                if showing {
                    cx.notify();
                } else {
                    this.ai.ticker = None;
                }
                showing
            });
            if !matches!(showing, Ok(true)) {
                break;
            }
        }));
    }

    fn server_row(&self, cx: &mut Context<Self>) -> Row {
        let shell = self.shell.read(cx);
        let running = shell.mcp.as_ref().map(|server| server.endpoint().clone());
        let enabled = shell.mcp_enabled();
        let (status, color, description): (&str, Rgba, SharedString) = match &running {
            Some(endpoint) => (
                t!("settingswindow-ai-status-running"),
                tokens::diff_add(),
                t!(
                    "settingswindow-ai-listening",
                    port = endpoint.port,
                    studio = endpoint.studio_id
                )
                .into(),
            ),
            None if enabled => (
                t!("settingswindow-ai-status-failed"),
                tokens::text_error(),
                t!("settingswindow-ai-failed-describe").into(),
            ),
            None => (
                t!("settingswindow-ai-status-off"),
                tokens::text3(),
                t!("settingswindow-ai-off-describe").into(),
            ),
        };
        let shell = self.shell.clone();
        let control = h_flex()
            .gap(px(12.))
            .items_center()
            .child(tag(status, color))
            .child(toggle("ai-mcp-toggle", enabled, move |_, _, cx| {
                shell.update(cx, |shell, cx| shell.set_mcp_enabled(!enabled, cx));
            }));
        Row::new(t!("settingswindow-ai-mcp-server"), control).describe(description)
    }

    fn clients_row(&self, cx: &mut Context<Self>) -> Row {
        let shell = self.shell.read(cx);
        let description: SharedString = match shell.mcp.as_ref() {
            None => t!("settingswindow-ai-clients-server-off").into(),
            Some(server) => {
                let ago = server.last_call().map(|at| age(at.elapsed()));
                match (server.clients(), ago) {
                    (0, None) => t!("settingswindow-ai-clients-none-yet").into(),
                    (0, Some(ago)) => t!("settingswindow-ai-clients-none-last", ago = ago).into(),
                    (n, Some(ago)) => tn!(n, "settingswindow-ai-attached-last", ago = ago).into(),
                    (n, None) => tn!(n, "settingswindow-ai-attached").into(),
                }
            }
        };
        let running = matches!(self.ai.probe, Testing::Running);
        let button = secondary_button(
            "ai-test",
            if running { "loader" } else { "plug-zap" },
            if running {
                t!("settingswindow-ai-testing")
            } else {
                t!("settingswindow-ai-test")
            },
        )
        .when(!running, |button| {
            button.on_click(cx.listener(|this, _, _, cx| this.test_connection(cx)))
        });
        let row = Row::new(t!("settingswindow-ai-clients"), button).describe(description);
        match &self.ai.probe {
            Testing::Done(outcome) => {
                let ours = shell.mcp.as_ref().map(|s| s.endpoint().studio_id.clone());
                row.below(probe_line(outcome, ours.as_deref()))
            }
            _ => row,
        }
    }

    fn test_connection(&mut self, cx: &mut Context<Self>) {
        self.ai.probe = Testing::Running;
        let exe = self.ai.launch.probe_target();
        let env = self.ai.launch.env.clone();
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_spawn(async move { probe::run(&exe, &env) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.ai.probe = Testing::Done(outcome);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn client_rows(&self, cx: &mut Context<Self>) -> Vec<Row> {
        let client = self.ai.client;
        let setup = client.setup(&self.ai.launch, Os::CURRENT, &self.ai.home);
        let picker = segmented(
            "ai-client",
            26.,
            Client::ALL
                .into_iter()
                .map(|each| {
                    let pick: OnPick = {
                        let this = cx.entity().downgrade();
                        std::rc::Rc::new(move |_, cx| {
                            let _ = this.update(cx, |this: &mut SettingsWindow, cx| {
                                this.ai.client = each;
                                this.ai.copied = None;
                                cx.notify();
                            });
                        })
                    };
                    (each.label(), each == client, pick)
                })
                .collect(),
        );
        let copied = self.ai.copied.is_some_and(|at| at.elapsed() < COPIED_FOR);
        let snippet = setup.snippet.clone();
        let copy = secondary_button(
            "ai-copy",
            if copied { "check" } else { "copy" },
            if copied {
                t!("settingswindow-ai-copied")
            } else {
                t!("settingswindow-ai-copy")
            },
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(snippet.clone()));
            this.ai.copied = Some(Instant::now());
            cx.notify();
        }));
        let mut rows = vec![Row::new(t!("settingswindow-ai-client"), picker)
            .describe(setup.how)
            .below(code_block(&setup.snippet, copy))];
        if let Some(file) = setup.file {
            let mut row = Row::new(t!("settingswindow-ai-config-file"), div())
                .describe_mono(super::tilde(&file));
            if client == Client::ClaudeDesktop {
                let path = file.clone();
                row.control =
                    secondary_button("ai-install", "plus", t!("settingswindow-ai-add-desktop"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let stamp = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map_or(0, |since| since.as_secs());
                            let entry = this.ai.launch.entry();
                            this.ai.installed = Some(desktop::install(&path, &entry, stamp));
                            cx.notify();
                        }))
                        .into_any_element();
                if let Some(installed) = &self.ai.installed {
                    row = row.below(install_line(installed));
                }
            }
            rows.push(row);
        }
        rows
    }
}

/// "4 s ago", "3 min ago".
fn age(elapsed: Duration) -> String {
    match elapsed.as_secs() {
        0..=59 => t!("settingswindow-ai-age-seconds", n = elapsed.as_secs()),
        60..=3599 => t!("settingswindow-ai-age-minutes", n = elapsed.as_secs() / 60),
        secs => t!("settingswindow-ai-age-hours", n = secs / 3600),
    }
}

/// The Account page's status tag: caps on a 12 % wash of its colour.
fn tag(label: &'static str, color: Rgba) -> Div {
    h_flex()
        .flex_none()
        .h(px(18.))
        .px(px(6.))
        .gap(px(5.))
        .items_center()
        .rounded(px(4.))
        .bg(Rgba { a: 0.12, ..color })
        .text_color(color)
        .text_size(px(10.5))
        .line_height(px(14.))
        .font_weight(FontWeight::BOLD)
        .child(div().size(px(6.)).rounded_full().bg(color))
        .child(label)
}

/// The snippet as it is copied, in mono on the dock colour, with its copy
/// button pinned top right.
fn code_block(snippet: &str, copy: Stateful<Div>) -> Div {
    h_flex()
        .items_start()
        .gap(px(12.))
        .p(px(12.))
        .border_1()
        .border_color(tokens::border())
        .rounded(px(6.))
        .bg(tokens::dock())
        .child(
            mono(11.5, 17.)
                .flex_1()
                .min_w_0()
                .text_color(tokens::text())
                .child(snippet.to_owned()),
        )
        .child(copy)
}

/// One status line under a row: a glyph and a sentence, in the outcome's
/// colour.
fn outcome_line(ok: bool, message: String) -> Div {
    let color = if ok {
        tokens::diff_add()
    } else {
        tokens::text_error()
    };
    h_flex()
        .gap(px(8.))
        .items_start()
        .child(
            div()
                .pt(px(1.))
                .text_color(color)
                .child(icon(if ok { "circle-check" } else { "circle-alert" }, 14.)),
        )
        .child(
            text(11.5, 16.)
                .flex_1()
                .min_w_0()
                .text_color(tokens::text2())
                .child(message),
        )
}

fn probe_line(outcome: &Result<Probe, String>, ours: Option<&str>) -> Div {
    match outcome {
        Err(error) => outcome_line(false, t!("settingswindow-ai-probe-error", error = error)),
        Ok(probe) => {
            let reached = ours.is_some_and(|id| probe.studios.iter().any(|s| s == id));
            let editors = tn!(probe.studios.len(), "settingswindow-ai-editors");
            if reached {
                outcome_line(
                    true,
                    tn!(probe.tools, "settingswindow-ai-probe-ok", editors = editors),
                )
            } else {
                outcome_line(
                    false,
                    tn!(
                        probe.tools,
                        "settingswindow-ai-probe-missed",
                        editors = editors
                    ),
                )
            }
        }
    }
}

fn install_line(installed: &Result<Installed, String>) -> Div {
    let installed = match installed {
        Err(error) => return outcome_line(false, error.clone()),
        Ok(installed) => installed,
    };
    let kept = match installed.others {
        0 => String::new(),
        n => format!(" {}", tn!(n, "settingswindow-ai-kept")),
    };
    let backup = installed
        .backup
        .as_ref()
        .map(|backup| {
            format!(
                " {}",
                t!("settingswindow-ai-backup", file = super::tilde(backup))
            )
        })
        .unwrap_or_default();
    let reload = t!("settingswindow-ai-reload");
    let message = match &installed.change {
        Change::Unchanged => t!("settingswindow-ai-unchanged", name = SERVER_NAME),
        Change::Added => {
            let added = t!("settingswindow-ai-added", name = SERVER_NAME);
            format!("{added}{kept}{backup} {reload}")
        }
        Change::Replaced(old) => {
            let command = old["command"]
                .as_str()
                .unwrap_or_else(|| t!("settingswindow-ai-something-else"));
            let updated = t!(
                "settingswindow-ai-updated",
                name = SERVER_NAME,
                command = command
            );
            format!("{updated}{kept}{backup} {reload}")
        }
    };
    outcome_line(true, message)
}

/// The tools, grouped by what a user would ask for, with how many each
/// group holds (37 in all, as `tools/list` answers).
const GROUPS: [(&str, &str, &str, usize); 10] = [
    (
        key!("settingswindow-ai-group-explore"),
        "search",
        key!("settingswindow-ai-group-explore-describe"),
        5,
    ),
    (
        key!("settingswindow-ai-group-scripts"),
        "file-code",
        key!("settingswindow-ai-group-scripts-describe"),
        4,
    ),
    (
        key!("settingswindow-ai-group-luau"),
        "terminal",
        key!("settingswindow-ai-group-luau-describe"),
        1,
    ),
    (
        key!("settingswindow-ai-group-playtest"),
        "play",
        key!("settingswindow-ai-group-playtest-describe"),
        6,
    ),
    (
        key!("settingswindow-ai-group-assets"),
        "image",
        key!("settingswindow-ai-group-assets-describe"),
        6,
    ),
    (
        key!("settingswindow-ai-group-making"),
        "shapes",
        key!("settingswindow-ai-group-making-describe"),
        3,
    ),
    (
        key!("settingswindow-ai-group-docs"),
        "book-open",
        key!("settingswindow-ai-group-docs-describe"),
        2,
    ),
    (
        key!("settingswindow-ai-group-snapshots"),
        "git-branch",
        key!("settingswindow-ai-group-snapshots-describe"),
        4,
    ),
    (
        key!("settingswindow-ai-group-helpers"),
        "bot",
        key!("settingswindow-ai-group-helpers-describe"),
        3,
    ),
    (
        key!("settingswindow-ai-group-generation"),
        "sparkles",
        key!("settingswindow-ai-group-generation-describe"),
        6,
    ),
];

fn capabilities() -> Vec<Row> {
    GROUPS
        .into_iter()
        .map(|(label, glyph, description, tools)| {
            let count = tn!(tools, "settingswindow-ai-tools");
            Row::new(
                crate::i18n::text(label),
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .text_color(tokens::text3())
                    .child(text(11.5, 16.).child(count))
                    .child(icon(glyph, 14.)),
            )
            .describe(crate::i18n::text(description))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{age, GROUPS};
    use std::time::Duration;

    #[test]
    fn the_groups_add_up_to_every_tool_listed() {
        let listed: usize = GROUPS.iter().map(|group| group.3).sum();
        assert_eq!(listed, crate::mcp::tool_count());
    }

    #[test]
    fn ages_read_in_the_largest_whole_unit() {
        assert_eq!(age(Duration::from_secs(4)), "4 s ago");
        assert_eq!(age(Duration::from_secs(185)), "3 min ago");
        assert_eq!(age(Duration::from_secs(7300)), "2 h ago");
    }
}
