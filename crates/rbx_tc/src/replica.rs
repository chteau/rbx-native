//! The editor-facing half of Team Create: a background connection plus the
//! bookkeeping that keeps the editor's DOM and the server's in step. Call
//! [`Replica::poll`] and [`Replica::push`] from the UI thread on a timer; all
//! network work happens on the connection's own thread.

use crate::{diff, encode::{self, SharedSent}, items::Item, model::Model, schema::Schema, session::{Build, Event, Session}};
use rbx_dom::WeakDom;
use std::sync::{mpsc, Arc};

#[derive(Default)]
pub struct Poll {
    /// The initial place arrived and replaced the editor's DOM.
    pub loaded: bool,
    /// Remote edits were applied to the editor's DOM.
    pub changed: bool,
    /// Why the connection ended, once it has.
    pub closed: Option<String>,
    /// Messages for the output panel.
    pub notes: Vec<String>,
}

pub struct Replica {
    events: mpsc::Receiver<Event>,
    outbox: tokio::sync::mpsc::UnboundedSender<Vec<u8>>,
    schema: Option<Arc<Schema>>,
    model: Model,
    /// The place as it is being received, until the initial data is complete.
    loading: WeakDom,
    ready: bool,
    shadow: WeakDom,
    next_id: Option<u64>,
    sent: SharedSent,
    told_undecoded: bool,
    synced_at: u64,
}

impl Replica {
    /// Starts joining `place_id`'s Team Create session on a background thread.
    pub fn connect(cookie: String, place_id: u64, build: &'static Build) -> Replica {
        let (tx, events) = mpsc::channel();
        let (outbox, mut out_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
        std::thread::Builder::new()
            .name("team-create".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
                rt.block_on(async move {
                    let mut s = match Session::join(&cookie, place_id, build).await {
                        Ok(s) => s,
                        Err(e) => {
                            let _ = tx.send(Event::Closed(e));
                            return;
                        }
                    };
                    loop {
                        tokio::select! {
                            ev = s.events.recv() => match ev {
                                Some(ev) => {
                                    let end = matches!(ev, Event::Closed(_));
                                    if tx.send(ev).is_err() || end { break }
                                }
                                None => break,
                            },
                            msg = out_rx.recv() => match msg {
                                Some(m) => if s.send(&m).await.is_err() { let _ = tx.send(Event::Closed("send failed".into())); break },
                                None => break,
                            },
                        }
                    }
                    s.close();
                });
            })
            .expect("spawn");
        Replica {
            events,
            outbox,
            schema: None,
            model: Model::new(),
            loading: WeakDom::new(),
            ready: false,
            shadow: WeakDom::new(),
            next_id: None,
            sent: SharedSent::new(),
            told_undecoded: false,
            synced_at: 0,
        }
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// Applies what arrived. Until the initial place is complete it builds a
    /// private copy; when that is done it replaces `editor`.
    pub fn poll(&mut self, editor: &mut WeakDom) -> Poll {
        let mut p = Poll::default();
        while let Ok(ev) = self.events.try_recv() {
            match ev {
                Event::Schema(s) => self.schema = Some(s),
                Event::Closed(why) => p.closed = Some(why),
                Event::Undecoded(e) => {
                    if !self.told_undecoded {
                        self.told_undecoded = true;
                        p.notes.push(format!("Team Create: a message from the server was not understood ({e}); carrying on."));
                    }
                }
                Event::Items(items) => {
                    for it in &items {
                        match it {
                            Item::Scope(s) => self.next_id = Some(u64::from(*s) << 32 | 1),
                            Item::Tag(13) if !self.ready => {
                                self.ready = true;
                                *editor = std::mem::take(&mut self.loading);
                                self.shadow = editor.clone();
                                self.synced_at = editor.mutations();
                                p.loaded = true;
                                continue;
                            }
                            _ => {}
                        }
                        if self.ready {
                            self.model.apply(editor, it);
                            p.changed |= matches!(it, Item::New { .. } | Item::Delete { .. } | Item::Change { .. } | Item::Reparent { .. } | Item::Shared { .. });
                        } else {
                            self.model.apply(&mut self.loading, it);
                        }
                    }
                }
            }
        }
        if p.changed {
            editor.take_changes();
            self.shadow = editor.clone();
            self.synced_at = editor.mutations();
        }
        p
    }

    /// Sends what changed in `editor` since the last sync.
    pub fn push(&mut self, editor: &WeakDom) -> Vec<String> {
        let (Some(schema), Some(next_id), true) = (self.schema.clone(), self.next_id.as_mut(), self.ready) else {
            return vec![];
        };
        if editor.mutations() == self.synced_at {
            return vec![];
        }
        self.synced_at = editor.mutations();
        let local = diff::local_items(&schema, &mut self.model, &self.shadow, editor, next_id, &mut self.sent);
        if !local.items.is_empty() {
            for chunk in local.items.chunks(64) {
                let _ = self.outbox.send(encode::frame(chunk));
            }
            self.shadow = editor.clone();
        }
        local.notes
    }

    /// Sends a raw message (for tests and tools).
    pub fn send_raw(&self, msg: Vec<u8>) {
        let _ = self.outbox.send(msg);
    }
}
