//! The snapshot tools on the shell's side. While editing, a snapshot is a
//! copy of the edited place kept here (a DOM clone shares every instance
//! until one is written), and a restore lays it back as one undo step.
//! During a Local Run, the run's own snapshots live on its session thread
//! (`local_run::snapshots`); this side only names them, so ids stay unique
//! across both.

use gpui_kit::Context;
use rbx_dom::{Change, WeakDom};
use serde_json::{json, Value};

use super::super::local_run::snapshots::not_found;
use super::super::play::Phase;
use super::super::Shell;
use crate::mcp::SnapshotJob;

/// A snapshot tool's answer: now, or once the Local Run's thread replied.
pub(super) enum Answer {
    Now(Result<String, String>),
    Later(rbx_lua::Reported),
}

struct Edit {
    id: String,
    name: String,
    place: WeakDom,
}

impl Edit {
    fn describe(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "kind": "edit" })
    }
}

/// The edit snapshots, oldest first.
#[derive(Default)]
pub(in crate::shell) struct Snapshots {
    edits: Vec<Edit>,
    taken: u64,
}

impl Snapshots {
    fn next_id(&mut self) -> String {
        self.taken += 1;
        format!("snap-{}", self.taken)
    }

    fn find(&self, which: &str) -> Option<usize> {
        let by_id = self.edits.iter().position(|edit| edit.id == which);
        by_id.or_else(|| self.edits.iter().position(|edit| edit.name == which))
    }

    fn listed(&self) -> Vec<Value> {
        self.edits.iter().map(Edit::describe).collect()
    }

    fn take(&mut self, id: String, name: String, mut place: WeakDom) -> Value {
        place.take_changes();
        let replaced = self
            .edits
            .iter()
            .position(|edit| edit.name == name)
            .map(|index| self.edits.remove(index).id);
        let edit = Edit { id, name, place };
        let mut answer = edit.describe();
        answer["replaced"] = json!(replaced);
        self.edits.push(edit);
        answer
    }
}

/// Lays `kept` over `dom` through tracked writes, keeping every instance's
/// id; the change log it leaves is the restore's undo step.
pub(super) fn lay(dom: &mut WeakDom, kept: &WeakDom) -> Vec<Change> {
    let now = dom.clone();
    rbx_dom::merge::apply(dom, &now, kept);
    dom.take_changes()
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

const IN_ROBLOX: &str = "a game running in the Roblox client can't be snapshotted; \
                         use Local Run, or stop Play to snapshot the edited place";

impl Shell {
    pub(super) fn mcp_snapshot(&mut self, job: SnapshotJob, cx: &mut Context<Self>) -> Answer {
        let local = self.local_run_active();
        let store = &mut self.mcp_jobs.snapshots;
        let (job, id) = match job {
            SnapshotJob::Take { name } => {
                let id = store.next_id();
                let name = name.unwrap_or_else(|| id.clone());
                if !local && !matches!(self.play.phase, Phase::Idle) {
                    return Answer::Now(Err(IN_ROBLOX.to_owned()));
                }
                if !local {
                    let place = self.edit_dom().clone();
                    let answer = self.mcp_jobs.snapshots.take(id, name, place);
                    return Answer::Now(Ok(pretty(&answer)));
                }
                if store.edits.iter().any(|edit| edit.name == name) {
                    return Answer::Now(Err(format!(
                        "an edit snapshot is already called `{name}`; pick another name \
                         or delete it first"
                    )));
                }
                (SnapshotJob::Take { name: Some(name) }, id)
            }
            SnapshotJob::Restore(which) => match store.find(&which) {
                Some(index) => return Answer::Now(self.mcp_restore_edit(index, cx)),
                None => (SnapshotJob::Restore(which), String::new()),
            },
            SnapshotJob::Delete(which) => match store.find(&which) {
                Some(index) => {
                    let edit = store.edits.remove(index);
                    let answer = json!({ "deleted": edit.id, "name": edit.name });
                    return Answer::Now(Ok(pretty(&answer)));
                }
                None => (SnapshotJob::Delete(which), String::new()),
            },
            SnapshotJob::List if !local => {
                return Answer::Now(Ok(pretty(&Value::Array(store.listed()))))
            }
            SnapshotJob::List => (SnapshotJob::List, String::new()),
        };
        if !local {
            let which = match &job {
                SnapshotJob::Restore(which) | SnapshotJob::Delete(which) => which.as_str(),
                _ => "",
            };
            return Answer::Now(Err(not_found(which)));
        }
        let listed = self.mcp_jobs.snapshots.listed();
        match self.local_run_snapshot(job, id, listed, cx) {
            Some(Ok(reported)) => Answer::Later(reported),
            Some(Err(err)) => Answer::Now(Err(err)),
            None => Answer::Now(Err("Play hasn't finished starting yet".to_owned())),
        }
    }

    /// Lays edit snapshot `index` back over the edited place as one undo
    /// step.
    fn mcp_restore_edit(&mut self, index: usize, cx: &mut Context<Self>) -> Result<String, String> {
        if self.mcp_studio().play.shows_live() {
            let why = "the editor shows the running game's tree; switch back to the edited \
                       place (or stop) to restore an edit snapshot";
            return Err(why.to_owned());
        }
        let kept = self.mcp_jobs.snapshots.edits[index].place.clone();
        let before = self.history_snapshot();
        let changes = lay(&mut self.dom, &kept);
        let count = changes.len();
        if count > 0 {
            self.sync_explorer(&changes, cx);
            self.reflect_changes(&changes, cx);
            self.commit_history_step(before, changes);
            cx.notify();
        }
        let edit = &self.mcp_jobs.snapshots.edits[index];
        let restored = match count {
            0 => "nothing: the edited place already matches it".to_owned(),
            _ => format!("the edited place, as one undo step ({count} changes)"),
        };
        Ok(pretty(&json!({
            "id": edit.id,
            "name": edit.name,
            "kind": "edit",
            "restored": [restored],
            "not_restored": [
                "the selection, the camera and open tabs",
                "the place file: save_place writes it",
            ],
        })))
    }
}
