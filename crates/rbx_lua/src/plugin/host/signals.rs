//! The signals the host fires for every plugin on its own account:
//! `LogService.MessageOut` and `ChangeHistoryService`'s.

use super::fire_all;
use crate::engine::signal::{Owner, SignalKey};
use crate::plugin::api::{Arg, HistorySignal};
use crate::plugin::PluginHost;

pub(super) fn fire_history(host: &PluginHost, signal: &HistorySignal) {
    let key = SignalKey::new(Owner::Service("ChangeHistoryService"), signal.event());
    fire_all(host, &key, &signal.args());
}

/// `LogService.MessageOut(message, messageType, context)` for each line the
/// history took since the last dispatch: the editor's, the Command Bar's
/// and the plugins' own. What the handlers print is not fired again.
pub(super) fn fire_log_lines(host: &PluginHost) {
    let history = host.shared.borrow().history.clone();
    let seen = host.shared.borrow().log_seen;
    let lines = history.since(seen);
    let log = {
        let dom = host.dom.borrow();
        dom.root_refs()
            .iter()
            .copied()
            .find(|r| dom.get(*r).is_some_and(|i| i.class() == "LogService"))
    };
    if let (Some(log), false) = (log, lines.is_empty()) {
        let key = SignalKey::new(Owner::Instance(log), "MessageOut");
        for line in lines {
            let args = [
                Arg::String(line.message),
                line.kind.arg(),
                Arg::Table(Vec::new()),
            ];
            fire_all(host, &key, &args);
        }
    }
    host.shared.borrow_mut().log_seen = history.pushed();
}
