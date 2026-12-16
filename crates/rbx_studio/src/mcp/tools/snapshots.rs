//! `snapshot`, `restore`, `list_snapshots` and `delete_snapshot`, ours:
//! Studio's MCP can't branch a session. Each leaves a [`Job`] for the
//! shell, which keeps the snapshots (see `shell::mcp::snapshots`).

#[cfg(test)]
mod tests;

use serde_json::Value;

use super::{required_text, text_argument, Outcome};
use crate::mcp::{Job, Session, SnapshotJob};

pub(super) const SNAPSHOT: &str = "snapshot";
pub(super) const RESTORE: &str = "restore";
pub(super) const LIST: &str = "list_snapshots";
pub(super) const DELETE: &str = "delete_snapshot";

/// The argument naming a snapshot, by its id or its name.
const WHICH: &str = "snapshot";

pub(super) fn run(name: &str, arguments: &Value, session: &mut Session) -> Outcome {
    let job = match name {
        SNAPSHOT => SnapshotJob::Take {
            name: text_argument(arguments, "name")
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned),
        },
        RESTORE => SnapshotJob::Restore(required_text(arguments, WHICH)?.trim().to_owned()),
        DELETE => SnapshotJob::Delete(required_text(arguments, WHICH)?.trim().to_owned()),
        _ => SnapshotJob::List,
    };
    session.job = Some(Job::Snapshot(job));
    Ok(Value::Null)
}
