//! Work a script waits on, off the simulation's thread: a download and
//! whatever reading it takes run on a thread of their own while the game
//! goes on, and the script asking polls once a frame until its answer is in.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use rbx_dom::WeakDom;

/// How many run at once; the rest wait their turn, so a crowd spawning
/// doesn't take every core and connection from the run.
const AT_ONCE: usize = 4;

/// The jobs under way that come to a tree, by what they're for.
#[derive(Default)]
pub(crate) struct Jobs {
    running: HashMap<String, Job>,
    started: u64,
    /// Recording or replaying: the frame each one lands on.
    pub(crate) gate: Option<crate::replay::Gate>,
}

type Answer<T> = Result<T, String>;

struct Job {
    number: u64,
    receiver: Receiver<Answer<WeakDom>>,
    /// What came back, and the frame it did.
    landed: Option<(u64, Answer<Arc<WeakDom>>)>,
}

impl Jobs {
    /// What `work` comes to, `None` until it's done. Everyone asking for
    /// `key` meanwhile shares the answer, and whoever asks after the next
    /// frame starts another. `kind` names this table's jobs in a recording.
    pub(crate) fn poll(
        &mut self,
        kind: &str,
        frame: u64,
        key: String,
        work: impl FnOnce() -> Answer<WeakDom> + Send + 'static,
    ) -> Answer<Option<Arc<WeakDom>>> {
        self.running
            .retain(|_, job| !matches!(job.landed, Some((at, _)) if at + 1 < frame));
        if !self.running.contains_key(&key) {
            let busy = self.running.values().filter(|j| j.landed.is_none());
            if busy.count() >= AT_ONCE {
                return Ok(None);
            }
            let (send, receiver) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = send.send(work());
            });
            self.started += 1;
            let job = Job {
                number: self.started,
                receiver,
                landed: None,
            };
            self.running.insert(key.clone(), job);
        }
        let Some(job) = self.running.get_mut(&key) else {
            return Ok(None);
        };
        if job.landed.is_none() {
            let name = || format!("{kind}:{}", job.number);
            let done = crate::replay::Gate::take(&self.gate, name, &job.receiver);
            job.landed = done.map(|got| (frame, got.map(Arc::new)));
        }
        match &job.landed {
            Some((_, got)) => got.clone().map(Some),
            None => Ok(None),
        }
    }
}
