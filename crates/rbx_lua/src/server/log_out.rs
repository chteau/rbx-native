//! `LogService.MessageOut`, in a run and in Edit.

use std::cell::Cell;

use mlua::Lua;

use crate::engine::events::instance_key;
use crate::engine::signal;
use crate::engine::{self, engine};
use crate::plugin::api::Arg;
use crate::{LogHistory, MessageType};

/// Fires `LogService.MessageOut` (message, `Enum.MessageType`, context)
/// for each line output since the last call; nothing when no script
/// asked for `LogService`. What the handlers print is not fired again.
pub(crate) fn fire(lua: &Lua, history: &LogHistory, seen: &Cell<u64>) -> mlua::Result<()> {
    let lines = history.since(seen.get());
    if lines.is_empty() {
        return Ok(());
    }
    let log = {
        let ctx = engine(lua).ctx.clone();
        let dom = ctx.dom();
        dom.root_refs()
            .iter()
            .copied()
            .find(|r| dom.get(*r).is_some_and(|i| i.class() == "LogService"))
    };
    let mut fired = Ok(());
    if let Some(log) = log {
        let key = instance_key(log, "MessageOut");
        // A script error's stack comes as lines of its own, each a
        // `MessageInfo`, after the message alone (Studio 0.751). An
        // engine error keeps its stack in the message (the
        // ScriptLimits golden's `defer_logs`).
        let split = lines.into_iter().flat_map(|line| {
            if line.kind != MessageType::Error || line.message.contains("\n    Stack Begin") {
                return vec![(line.message, line.kind)];
            }
            let (message, frames) = engine::thread_error::split(&line.message);
            if frames.is_empty() {
                return vec![(line.message, line.kind)];
            }
            let info = |text: String| (text, MessageType::Info);
            let mut out = vec![(message.to_owned(), line.kind), info("Stack Begin".into())];
            out.extend(frames.iter().map(|(script, at, name)| {
                info(match name {
                    Some(name) => format!("Script '{script}', Line {at} - function {name}"),
                    None => format!("Script '{script}', Line {at}"),
                })
            }));
            out.push(info("Stack End".into()));
            out
        });
        for (message, kind) in split {
            // Studio passes a third argument, the line's structured-log
            // context: an empty table for a plain line.
            let args = [Arg::String(message), kind.arg(), Arg::Table(Vec::new())];
            fired = signal::fire(lua, &key, &args);
            if fired.is_err() {
                break;
            }
        }
    }
    seen.set(history.pushed());
    fired
}
