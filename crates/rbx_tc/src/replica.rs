//! The editor-facing half of Team Create: a background connection plus the
//! bookkeeping that keeps the editor's DOM and the server's in step. Call
//! [`Replica::poll`] and [`Replica::push`] from the UI thread on a timer; all
//! network work happens on the connection's own thread.

use crate::{
    builds::Build,
    diff,
    encode::{self, SharedSent},
    items::Item,
    model::Model,
    schema::Schema,
    session::{Close, Event, Session},
};
use rbx_dom::{Change, Ref, WeakDom};
use std::sync::{mpsc, Arc};

#[derive(Default)]
pub struct Poll {
    /// The initial place arrived and replaced the editor's DOM.
    pub loaded: bool,
    /// Remote edits were applied to the editor's DOM.
    pub changed: bool,
    /// Why the connection ended, once it has.
    pub closed: Option<Close>,
    /// Messages for the output panel.
    pub notes: Vec<String>,
    /// What changed in the editor's DOM, for the viewport and Explorer.
    pub changes: Vec<Change>,
    /// The editor's DOM as it was before remote edits landed (for undo).
    pub before: Option<WeakDom>,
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
    seeded: bool,
}

impl Replica {
    /// Starts joining `place_id`'s Team Create session on a background thread
    /// with the first of `attempts` (see [`crate::builds::Builds::attempts`]);
    /// if the server refuses its handshake values, once more with the next.
    pub fn connect(
        cookie: rbx_cloud::heartbeats::SessionCookie,
        place_id: u64,
        attempts: Vec<Build>,
    ) -> Replica {
        let (tx, events) = mpsc::channel();
        let (outbox, mut out_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
        std::thread::Builder::new()
            .name("team-create".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
                rt.block_on(async move {
                    let mut attempts = attempts.into_iter().peekable();
                    let (mut s, first) = loop {
                        let Some(build) = attempts.next() else { return };
                        let mut s = match Session::join(&cookie, place_id, &build).await {
                            Ok(s) => s,
                            Err(e) => {
                                let _ = tx.send(Event::Closed(e));
                                return;
                            }
                        };
                        // The handshake went through once the schema arrives.
                        match s.events.recv().await {
                            Some(Event::Closed(e)) if e.refused_handshake() && attempts.peek().is_some() => {
                                eprintln!("team create: {} values refused ({e}), retrying with the next", build.version);
                                s.close();
                            }
                            first => break (s, first),
                        }
                    };
                    match first {
                        Some(ev) => {
                            let end = matches!(ev, Event::Closed(_));
                            if tx.send(ev).is_err() || end {
                                s.close();
                                return;
                            }
                        }
                        None => return,
                    }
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
                                Some(m) => if s.send(&m).await.is_err() { let _ = tx.send(Event::Closed(Close { code: None, during_handshake: false, why: "send failed".into() })); break },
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
            seeded: false,
        }
    }

    /// What `user` has selected, per their client's announcements.
    pub fn selection_of(&self, user: u64) -> &[rbx_dom::Ref] {
        self.model.selection_of(user)
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// Applies what arrived. Until the initial place is complete it builds a
    /// private copy; when that is done it replaces `editor`.
    pub fn poll(&mut self, editor: &mut WeakDom) -> Poll {
        let mut p = Poll::default();
        if !self.seeded {
            // New instances must not reuse a referent the editor already holds.
            self.seeded = true;
            self.loading.raise_next_ref(editor.next_ref());
        }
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
                                p.before = Some(editor.clone());
                                editor.take_changes();
                                for r in editor.root_refs().to_vec() {
                                    editor.remove(r);
                                }
                                p.changes = editor.take_changes();
                                let roots = self.loading.root_refs().to_vec();
                                let moved: Vec<Ref> = roots
                                    .iter()
                                    .flat_map(|r| subtree(&self.loading, *r))
                                    .collect();
                                self.loading.move_subtrees(&roots, editor);
                                p.changes.extend(moved.into_iter().map(Change::Added));
                                p.loaded = true;
                                self.model.start_terrain(editor);
                                continue;
                            }
                            _ => {}
                        }
                        if self.ready {
                            if p.before.is_none() {
                                p.before = Some(self.shadow.clone());
                            }
                            self.model.apply(editor, it);
                            p.changed |= matches!(
                                it,
                                Item::New { .. }
                                    | Item::Delete { .. }
                                    | Item::Change { .. }
                                    | Item::Reparent { .. }
                                    | Item::Shared { .. }
                                    | Item::Terrain(_)
                            );
                        } else {
                            self.model.apply(&mut self.loading, it);
                        }
                    }
                }
            }
        }
        if p.changed || p.loaded {
            p.changes.extend(editor.take_changes());
            self.shadow = editor.clone();
            self.synced_at = editor.mutations();
        }
        p
    }

    /// Sends what changed in `editor` since the last sync.
    pub fn push(&mut self, editor: &WeakDom) -> Vec<String> {
        let (Some(schema), Some(next_id), true) =
            (self.schema.clone(), self.next_id.as_mut(), self.ready)
        else {
            return vec![];
        };
        if editor.mutations() == self.synced_at {
            return vec![];
        }
        self.synced_at = editor.mutations();
        let local = diff::local_items(
            &schema,
            &mut self.model,
            &self.shadow,
            editor,
            next_id,
            &mut self.sent,
        );
        if !local.items.is_empty() {
            for chunk in local.items.chunks(64) {
                let _ = self.outbox.send(encode::frame(chunk));
            }
            self.shadow = editor.clone();
        }
        if let Some((id, chunks)) = self.model.local_terrain(editor) {
            for packet in crate::terrain::encode_packets(id, &chunks) {
                let _ = self.outbox.send(packet);
            }
        }
        local.notes
    }

    /// Tells the others what this client has selected: `Player.CloudEditSelectionChanged`
    /// on its own `Player` instance.
    pub fn announce_selection(&mut self, player: rbx_dom::Ref, selected: &[rbx_dom::Ref]) {
        let (Some(schema), true) = (self.schema.clone(), self.ready) else {
            return;
        };
        let Some(id) = self.model.server_id(player) else {
            return;
        };
        let list = selected
            .iter()
            .filter_map(|r| self.model.server_id(*r))
            .map(|i| crate::value::Value::Ref(Some(i)))
            .collect();
        if let Ok(item) = encode::event(
            &schema,
            id,
            "Player",
            "CloudEditSelectionChanged",
            &[crate::value::Value::Array(list)],
        ) {
            let _ = self.outbox.send(encode::frame(&[item]));
        }
    }

    /// Tells the others this client's `Collaborator` status changed (2 with a
    /// script open, 1 without): the signal Studio's own client raises.
    pub fn announce_status(&mut self, service: Ref, user: u64, status: u32) {
        let (Some(schema), true) = (self.schema.clone(), self.ready) else {
            return;
        };
        let Some(id) = self.model.server_id(service) else {
            return;
        };
        if let Ok(item) = encode::event(
            &schema,
            id,
            "CollaboratorsService",
            "CollaboratorStatusUpdatedSignal",
            &[
                crate::value::Value::Int(user as i64),
                crate::value::Value::Enum(status),
            ],
        ) {
            let _ = self.outbox.send(encode::frame(&[item]));
        }
    }

    /// Points this client's `Player.ReplicationFocus` at `focus`. The server
    /// streams terrain around the focus and sends none until one is set, so
    /// this is what delivers the terrain the place already had.
    pub fn set_focus(&mut self, player: Ref, focus: Ref) {
        let (Some(schema), true) = (self.schema.clone(), self.ready) else {
            return;
        };
        let (Some(id), Some(target)) = (self.model.server_id(player), self.model.server_id(focus))
        else {
            return;
        };
        if let Ok(item) = encode::change(
            &schema,
            id,
            "Player",
            "ReplicationFocus",
            &crate::value::Value::Ref(Some(target)),
            &mut self.sent,
        ) {
            let _ = self.outbox.send(encode::frame(&[item]));
        }
    }

    /// Puts the saved place's terrain (`raw` is its `SmoothGrid`) under the
    /// session's own terrain edits; returns what changed in `editor`.
    pub fn seed_terrain(&mut self, editor: &mut WeakDom, raw: &[u8]) -> Vec<Change> {
        if !self.ready {
            return vec![];
        }
        self.model.seed_terrain(editor, raw);
        let changes = editor.take_changes();
        self.shadow = editor.clone();
        self.synced_at = editor.mutations();
        changes
    }

    /// Sends a raw message (for tests and tools).
    pub fn send_raw(&self, msg: Vec<u8>) {
        let _ = self.outbox.send(msg);
    }
}

fn subtree(dom: &WeakDom, root: Ref) -> Vec<Ref> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(r) = stack.pop() {
        out.push(r);
        if let Some(i) = dom.get(r) {
            stack.extend(i.children());
        }
    }
    out
}
