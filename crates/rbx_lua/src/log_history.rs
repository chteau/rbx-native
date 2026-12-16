//! `LogService:GetLogHistory()`: the Output lines one DataModel has shown.
//!
//! Measured in Studio 0.751: each entry is `{ message, messageType,
//! timestamp }`, the timestamp in Unix seconds with millisecond precision;
//! the history keeps the newest 512 lines and `ClearOutput` empties it. The
//! edit DataModel, a Play server and each Play client keep one each: a
//! client's history starts empty, without the edit session's lines.
//!
//! A [`LogHistory`] is a shared handle: the editor's Output dock, the plugin
//! host and the Command Bar hold the same one for the edit DataModel, and a
//! Local Run VM holds its own.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use mlua::{Lua, Result, Table};

use crate::ctx::Ctx;
use crate::plugin::api::Arg;
use crate::plugin::arg;

/// How many lines Studio keeps.
pub const LOG_HISTORY_CAP: usize = 512;

/// `Enum.MessageType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageType {
    Output,
    Info,
    Warning,
    Error,
}

impl MessageType {
    /// The `Enum.MessageType` item, as a signal argument.
    pub(crate) fn arg(self) -> Arg {
        let item = match self {
            MessageType::Output => "MessageOutput",
            MessageType::Info => "MessageInfo",
            MessageType::Warning => "MessageWarning",
            MessageType::Error => "MessageError",
        };
        Arg::Enum {
            enum_name: "MessageType".into(),
            item: item.into(),
        }
    }
}

impl From<crate::LineKind> for MessageType {
    fn from(kind: crate::LineKind) -> Self {
        match kind {
            crate::LineKind::Print => MessageType::Output,
            crate::LineKind::Warn => MessageType::Warning,
            crate::LineKind::Error => MessageType::Error,
        }
    }
}

impl From<crate::plugin::OutputKind> for MessageType {
    fn from(kind: crate::plugin::OutputKind) -> Self {
        use crate::plugin::OutputKind;
        match kind {
            OutputKind::Print => MessageType::Output,
            OutputKind::Info => MessageType::Info,
            OutputKind::Warn => MessageType::Warning,
            OutputKind::Error => MessageType::Error,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    pub message: String,
    pub kind: MessageType,
    /// Unix seconds.
    pub timestamp: f64,
}

#[derive(Default)]
struct Inner {
    entries: VecDeque<LogEntry>,
    /// Lines ever pushed, so a reader can ask for what came after its last
    /// look even once older lines have dropped off.
    pushed: u64,
}

#[derive(Clone, Default)]
pub struct LogHistory(Rc<RefCell<Inner>>);

impl LogHistory {
    pub fn push(&self, kind: MessageType, message: impl Into<String>) {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |d| (d.as_millis() as f64) / 1000.0);
        let mut inner = self.0.borrow_mut();
        if inner.entries.len() >= LOG_HISTORY_CAP {
            inner.entries.pop_front();
        }
        inner.entries.push_back(LogEntry {
            message: message.into(),
            kind,
            timestamp,
        });
        inner.pushed += 1;
    }

    pub fn clear(&self) {
        self.0.borrow_mut().entries.clear();
    }

    /// Every kept line, oldest first.
    pub fn entries(&self) -> Vec<LogEntry> {
        self.0.borrow().entries.iter().cloned().collect()
    }

    /// How many lines were ever pushed.
    pub(crate) fn pushed(&self) -> u64 {
        self.0.borrow().pushed
    }

    /// The kept lines pushed after the first `seen`.
    pub(crate) fn since(&self, seen: u64) -> Vec<LogEntry> {
        let inner = self.0.borrow();
        let new = inner.pushed.saturating_sub(seen) as usize;
        let skip = inner.entries.len().saturating_sub(new);
        inner.entries.iter().skip(skip).cloned().collect()
    }

    /// `GetLogHistory()`'s array.
    pub(crate) fn to_lua(&self, lua: &Lua, ctx: &Ctx) -> Result<Table> {
        let list = lua.create_table()?;
        for entry in self.0.borrow().entries.iter() {
            let row = lua.create_table()?;
            row.set("message", entry.message.as_str())?;
            row.set("messageType", arg::to_lua(lua, ctx, &entry.kind.arg())?)?;
            row.set("timestamp", entry.timestamp)?;
            list.push(row)?;
        }
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_history_keeps_the_newest_512_lines() {
        let history = LogHistory::default();
        for i in 0..600 {
            history.push(MessageType::Output, format!("line {i}"));
        }
        let entries = history.entries();
        assert_eq!(entries.len(), LOG_HISTORY_CAP);
        assert_eq!(entries[0].message, "line 88");
        assert_eq!(entries[511].message, "line 599");
        assert_eq!(history.pushed(), 600);
    }

    #[test]
    fn since_gives_only_what_came_after_and_survives_the_cap() {
        let history = LogHistory::default();
        history.push(MessageType::Output, "a");
        let seen = history.pushed();
        history.push(MessageType::Warning, "b");
        let after: Vec<_> = history.since(seen).into_iter().map(|e| e.message).collect();
        assert_eq!(after, ["b"]);
        for _ in 0..1000 {
            history.push(MessageType::Output, "x");
        }
        assert_eq!(history.since(seen).len(), LOG_HISTORY_CAP);
        history.clear();
        assert!(history.since(seen).is_empty());
    }

    #[test]
    fn timestamps_are_unix_seconds() {
        let history = LogHistory::default();
        history.push(MessageType::Info, "now");
        let stamp = history.entries()[0].timestamp;
        // 2020-01-01 onwards, and not milliseconds.
        assert!((1_577_836_800.0..10_000_000_000.0).contains(&stamp));
    }
}
