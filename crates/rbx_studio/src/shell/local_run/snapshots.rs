//! MCP's snapshots of a Local Run. They live on the session's thread with
//! the session they were taken of, and go when the run stops: a restore
//! lays one back over the same running game (`rbx_sim::Session::restore`,
//! whose doc says what that covers).

use gpui_kit::Context;
use serde_json::{json, Value};

use super::super::Shell;
use super::worker::Side;
use crate::mcp::SnapshotJob;

/// One snapshot of the run.
pub(super) struct Kept {
    id: String,
    name: String,
    snapshot: rbx_sim::Snapshot,
}

impl Kept {
    fn describe(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "kind": "play",
            "time": seconds(self.snapshot.time()),
            "players": self.snapshot.players(),
        })
    }
}

/// Game time to a tenth of a second, as the answers give it.
fn seconds(time: f64) -> f64 {
    (time * 10.0).round() / 10.0
}

pub(in crate::shell) fn not_found(which: &str) -> String {
    format!("no snapshot has the id or name `{which}`; list_snapshots lists them")
}

/// What a restore of `restored` put back and what it couldn't.
fn restore_answer(kept: &Kept, restored: &rbx_sim::Restored) -> Value {
    let mut back = vec![
        format!("the server's DataModel ({} edits)", restored.server_edits),
        format!("every client's DataModel ({} edits)", restored.client_edits),
    ];
    let mut not = vec![
        "state kept only in Luau: running threads, their locals and upvalues, connections and \
         pending waits are as they were before the restore, nothing re-ran"
            .to_owned(),
        format!(
            "the game clock: it keeps counting from {} s (the snapshot was taken at {} s)",
            seconds(restored.now),
            seconds(restored.taken)
        ),
        "what was in flight between the server and the clients: it was dropped".to_owned(),
        "the Output, and this run's recording: a Replay of it doesn't include the restore"
            .to_owned(),
    ];
    let stores = restored.stores;
    if stores.data_stores {
        back.push("the DataStores and test purchases".to_owned());
    } else {
        not.push("the DataStores: this run uses the experience's live ones".to_owned());
    }
    match (stores.memory_stores, stores.live_memory) {
        (false, _) => back.push("the MemoryStores (none in use)".to_owned()),
        (true, false) => back.push(
            "the MemoryStores, each item with the time to live it had at the snapshot".to_owned(),
        ),
        (true, true) => {
            back.push("the MemoryStore hash maps".to_owned());
            not.push(
                "MemoryStore sorted maps and queues: this run uses the experience's live ones"
                    .to_owned(),
            );
        }
    }
    json!({
        "id": kept.id,
        "name": kept.name,
        "kind": "play",
        "restored": back,
        "not_restored": not,
    })
}

impl Side {
    fn find(&self, which: &str) -> Option<usize> {
        let by_id = self.snapshots.iter().position(|kept| kept.id == which);
        by_id.or_else(|| self.snapshots.iter().position(|kept| kept.name == which))
    }

    fn take(&mut self, id: String, name: String) -> Result<Value, String> {
        // The VM keeps its MemoryStore copy by id, which is never reused.
        let snapshot = self.session.snapshot(&id)?;
        let replaced = self
            .snapshots
            .iter()
            .position(|kept| kept.name == name)
            .map(|index| self.snapshots.remove(index));
        if let Some(old) = &replaced {
            self.session.forget_snapshot(&old.id)?;
        }
        let kept = Kept { id, name, snapshot };
        let mut answer = kept.describe();
        answer["replaced"] = json!(replaced.map(|old| old.id));
        self.snapshots.push(kept);
        Ok(answer)
    }

    fn restore(&mut self, which: &str) -> Result<Value, String> {
        let index = self.find(which).ok_or_else(|| not_found(which))?;
        let kept = &self.snapshots[index];
        let restored = self.session.restore(&kept.id, &kept.snapshot)?;
        Ok(restore_answer(kept, &restored))
    }

    fn delete(&mut self, which: &str) -> Result<Value, String> {
        let index = self.find(which).ok_or_else(|| not_found(which))?;
        let kept = self.snapshots.remove(index);
        self.session.forget_snapshot(&kept.id)?;
        Ok(json!({ "deleted": kept.id, "name": kept.name }))
    }

    /// `job` on this run; `listed` is what the editor lists itself (its
    /// edit snapshots), ahead of the run's.
    fn snapshot_job(
        &mut self,
        job: SnapshotJob,
        id: String,
        mut listed: Vec<Value>,
    ) -> Result<Value, String> {
        match job {
            SnapshotJob::Take { name } => {
                let name = name.unwrap_or_else(|| id.clone());
                self.take(id, name)
            }
            SnapshotJob::Restore(which) => self.restore(&which),
            SnapshotJob::Delete(which) => self.delete(&which),
            SnapshotJob::List => {
                listed.extend(self.snapshots.iter().map(Kept::describe));
                Ok(Value::Array(listed))
            }
        }
    }
}

impl Shell {
    /// Runs a snapshot tool on the Local Run's session thread; its answer
    /// lands in the slot returned. `None` without a running session (Play
    /// still starting, or a Server & Clients window showing another
    /// editor's run).
    pub(in crate::shell) fn local_run_snapshot(
        &mut self,
        job: SnapshotJob,
        id: String,
        listed: Vec<Value>,
        cx: &mut Context<Self>,
    ) -> Option<Result<rbx_lua::Reported, String>> {
        let run = self.play.live.local.running.as_ref()?;
        if run.replay.is_some() {
            return Some(Err(
                "a replay can't be snapshotted or restored: it plays a \
                             recording back frame by frame"
                    .to_owned(),
            ));
        }
        let answer = run
            .worker
            .ask(move |side| side.snapshot_job(job, id, listed));
        let reported = rbx_lua::Reported::default();
        let slot = reported.clone();
        cx.spawn(async move |_, _| {
            let answer = match answer.await {
                Ok(answer) => {
                    answer.map(|value| serde_json::to_string_pretty(&value).unwrap_or_default())
                }
                Err(_) => Err("the Local Run stopped".to_owned()),
            };
            *slot.borrow_mut() = Some(answer);
        })
        .detach();
        Some(Ok(reported))
    }
}
