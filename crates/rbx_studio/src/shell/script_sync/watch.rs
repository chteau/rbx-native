//! A recursive directory watcher over the `notify` crate. Studio's sync
//! reacts to any change under the synced directory; this coalesces the raw
//! events into a single "something changed" tick the shell's poll loop
//! drains, and the loop then re-reads the tree (see [`super`]). Full re-read
//! on a tick keeps the reconcile one code path whatever the event was —
//! create, write, rename or delete — which is what a correct two-way sync
//! needs anyway.

use std::path::Path;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

pub(super) struct DirWatcher {
    _watcher: RecommendedWatcher,
    events: Receiver<()>,
}

impl DirWatcher {
    pub(super) fn new(dir: &Path) -> notify::Result<Self> {
        let (tx, rx) = channel();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(event) = res {
                // A pure access (a read, our own re-scan) is not a change.
                if event.kind.is_access() {
                    return;
                }
                let _ = tx.send(());
            }
        })?;
        watcher.watch(dir, RecursiveMode::Recursive)?;
        Ok(Self {
            _watcher: watcher,
            events: rx,
        })
    }

    /// Drains every pending event; `true` when at least one arrived since the
    /// last drain.
    pub(super) fn drain(&self) -> bool {
        let mut changed = false;
        loop {
            match self.events.try_recv() {
                Ok(()) => changed = true,
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        changed
    }
}
