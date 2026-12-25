//! Settings › AI assistants › MCP server: the shell's end of `crate::mcp`. A timer
//! drains what clients sent and answers it against the shell's own DOM, on
//! the UI thread, so a tool always sees the place as the Explorer does, and
//! applies a `multi_edit` as one undo step. An `insert_asset` downloads in
//! the background and lands the same way, once its asset has arrived.

use std::time::Duration;

use gpui_kit::{AppContext, Context};

use crate::command_bar::Feedback;
use rbx_dom::Ref;
use serde_json::Value;

use crate::mcp::endpoint::{Request, Server};
use crate::mcp::protocol::{self, Reply};
use crate::mcp::{self, Inserting, Insertion, PlayState, ScriptEdit, Session, Studio};

use super::play::live::View;
use super::play::Phase;
use super::{clipboard, Shell};

mod capture;
mod edit_animation;
mod edit_effect;
mod edit_model;
mod jobs;
pub(super) mod render_effect;
mod render_poses;
mod render_sheet;
mod sheet;
mod snapshots;
#[cfg(test)]
mod tests;
mod ui_check;

pub(super) use jobs::Jobs;
#[cfg(test)]
pub(crate) use render_poses::VIEWS;

/// Whether `err` is this machine having nothing to draw on, software
/// included: a test about a picture has nothing to look at there.
#[cfg(test)]
fn no_gpu(err: &str) -> bool {
    let none = err.contains("no GPU adapter");
    if none {
        eprintln!("skipped: {err}");
    }
    none
}

/// How long a client waits at most for the next drain: short enough that a
/// chain of tool calls does not crawl, long enough to cost nothing idle.
const POLL_INTERVAL: Duration = Duration::from_millis(30);

impl Shell {
    /// Starts listening when the setting is on and it isn't already.
    pub(super) fn mcp_start(&mut self, cx: &mut Context<Self>) {
        if !self.mcp_enabled || self.mcp.is_some() {
            return;
        }
        let Some(dir) = mcp::endpoint_dir() else {
            self.output.push_warning(t!("mcp-no-config-dir"));
            return;
        };
        match Server::start(&dir) {
            Ok(server) => {
                self.output.push(
                    t!("mcp-source"),
                    Feedback::Info(t!(
                        "mcp-listening",
                        studio = server.endpoint().studio_id,
                        port = server.endpoint().port
                    )),
                );
                self.mcp = Some(server);
            }
            Err(err) => {
                self.output
                    .push_warning(&t!("mcp-start-failed", error = err));
                return;
            }
        }
        let studio_id = self
            .mcp
            .as_ref()
            .map(|server| server.endpoint().studio_id.clone());
        cx.spawn(async move |shell, cx| loop {
            cx.background_executor().timer(POLL_INTERVAL).await;
            // Ends with the server it was started for: switched off, or
            // replaced by a new one after an off and on.
            let current = shell.update(cx, |shell, cx| {
                let same = shell
                    .mcp
                    .as_ref()
                    .map(|server| server.endpoint().studio_id.clone())
                    == studio_id;
                if same {
                    shell.mcp_answer(cx);
                }
                same
            });
            if !matches!(current, Ok(true)) {
                break;
            }
        })
        .detach();
    }

    /// Settings › AI assistants' switch: applies at once and is saved.
    pub(crate) fn set_mcp_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        self.mcp_enabled = on;
        self.save_settings();
        if on {
            self.mcp_start(cx);
        } else if self.mcp.take().is_some() {
            self.output.push(
                t!("mcp-source"),
                Feedback::Info(t!("mcp-stopped").to_owned()),
            );
        }
        cx.notify();
    }

    pub(crate) fn mcp_enabled(&self) -> bool {
        self.mcp_enabled
    }

    fn mcp_answer(&mut self, cx: &mut Context<Self>) {
        let Some(server) = &self.mcp else {
            return;
        };
        let requests = server.drain();
        self.local_run_mcp_poll(cx);
        self.mcp_poll(cx);
        if requests.is_empty() {
            return;
        }
        // Typing still waiting on its debounce is part of the script as the
        // user sees it, so a tool reads it and an edit lands on top of it.
        if !self.live_shown() {
            self.flush_script_edits(cx);
        }
        let studio = self.mcp_studio();
        let play = self.play_input().or_else(|| self.local_run_mcp_input());
        // A copy, so nothing a tool sets off can find the store borrowed.
        let policy = self.permissions.borrow().policy().clone();
        for request in requests {
            let (reply, planned) = {
                let local_client = self.local_run_mcp_dom(true);
                let local_server = self.local_run_mcp_dom(false);
                let mut session = Session::new(self.edit_dom(), &self.properties, &studio);
                session.permissions = Some(&policy);
                session.client = local_client.or(self.live_dom(View::Client));
                session.server = local_server.or(self.live_dom(View::Server));
                session.play = play.clone();
                session.selection = self.selected_all().to_vec();
                let reply = mcp::protocol::handle(request.line(), &mut session);
                (reply, session.planned.take())
            };
            if let Some(edit) = planned {
                self.mcp_apply(&edit, cx);
            }
            match reply {
                Some(Reply::Later(work)) => {
                    // The connection waits for this answer before reading
                    // its next line, so its calls still answer in order.
                    let spawned = std::thread::Builder::new()
                        .name("mcp-tool".to_owned())
                        .spawn(move || {
                            let busy = request.busy();
                            let answer = work();
                            drop(busy);
                            request.answer(Some(answer));
                        });
                    if let Err(err) = spawned {
                        self.output
                            .push_warning(&t!("mcp-tool-failed", error = err));
                    }
                }
                Some(Reply::Job { id, job }) => self.mcp_job(request, id, job, cx),
                Some(Reply::Insert { id, fetch }) => self.mcp_insert(request, id, fetch, cx),
                reply => request.answer(reply.map(Reply::wait)),
            }
        }
    }

    /// Downloads in the background, then inserts on the UI thread; the
    /// connection waits for this answer before reading its next line.
    fn mcp_insert(
        &mut self,
        request: Request,
        id: Value,
        fetch: Inserting,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |shell, cx| {
            let busy = request.busy();
            let fetched = cx.background_spawn(async move { fetch() }).await;
            drop(busy);
            let outcome = shell
                .update(cx, |shell, cx| shell.mcp_place(fetched, cx))
                .unwrap_or_else(|_| Err("the editor closed before the asset arrived".to_owned()));
            request.answer(Some(protocol::answer(id, outcome)));
        })
        .detach();
    }

    /// Grafts a downloaded asset under the parent the call named, as one
    /// undo step, and selects it, as Studio's own insert does.
    fn mcp_place(
        &mut self,
        fetched: Result<Insertion, String>,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        let insertion = fetched?;
        if self.live_shown() || self.local_run_shown() {
            return Err(
                "the editor is showing a running playtest; switch back to the edited place first"
                    .to_owned(),
            );
        }
        if self.dom.get(insertion.parent).is_none() {
            return Err(format!(
                "asset {} arrived after its parent was deleted; nothing was inserted",
                insertion.asset_id
            ));
        }
        self.dom.take_changes();
        let before = self.dom.clone();
        let content = &insertion.content;
        let roots: Vec<Ref> = content
            .root_refs()
            .iter()
            .filter_map(|&root| clipboard::graft(&mut self.dom, content, root, insertion.parent))
            .collect();
        if roots.is_empty() {
            return Err(format!(
                "asset {} holds nothing to insert",
                insertion.asset_id
            ));
        }
        self.push_history_snapshot(before);
        let changes = self.dom.take_changes();
        self.sync_explorer(&changes, cx);
        self.reselect(roots.clone(), cx);
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        cx.notify();
        Ok(mcp::inserted(&self.dom, &roots, &insertion))
    }

    fn mcp_studio(&self) -> Studio {
        let play = if let Some(local) = self.local_run_mcp_state() {
            local
        } else if self.live_shown() {
            PlayState::ShowingLive
        } else {
            match self.play.phase {
                Phase::Idle => PlayState::Edit,
                Phase::Starting(_) => PlayState::Starting,
                Phase::Running => PlayState::Playing,
            }
        };
        Studio {
            id: self
                .mcp
                .as_ref()
                .map(|server| server.endpoint().studio_id.clone())
                .unwrap_or_default(),
            name: self
                .path
                .file_name()
                .map(|file| file.to_string_lossy().into_owned())
                .unwrap_or_default(),
            place_id: crate::home::link_of(&self.path).map(|link| link.place_id),
            play,
        }
    }

    /// Writes a planned edit the way `shell::scripts` writes a tab's text,
    /// and an insert the way `shell::keys` does: snapshot, write, log.
    fn mcp_apply(&mut self, edit: &ScriptEdit, cx: &mut Context<Self>) {
        self.dom.take_changes();
        let before = self.dom.clone();
        if mcp::apply_edit(&mut self.dom, edit).is_none() {
            return;
        }
        self.push_history_snapshot(before);
        let changes = self.dom.take_changes();
        // An open tab on the script re-seeds from the DOM on its next render
        // (`resync_scripts`).
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        cx.notify();
    }
}
