//! One step job on the session thread: the frames due, then everything the
//! editor shows of them, read off the session in the order the editor used
//! to read it after stepping it itself. The editor's copies of a peer's
//! DataModel come up to date through `rbx_dom`'s snapshots (instances
//! shared copy-on-write), never by reading the session's tree.

use std::collections::HashSet;
use std::time::Duration;

use rbx_dom::{CFrameData, Change, Ref, WeakDom};
use rbx_sim::remote::Down;
use rbx_sim::{MouseBehavior, Peer, Session};

use super::worker::{PeerStatus, Side, Slot, Status};
use crate::workspace_view::core_gui::PerfSample;

/// What the editor asks of one step job.
#[derive(Clone, Default)]
pub(super) struct Step {
    /// Steps until the server is on this frame, at most `most` of them.
    pub(super) target: u64,
    pub(super) most: u64,
    /// A replay goes back to its first frame first (a scrub back).
    pub(super) restart: bool,
    pub(super) views: Vec<ViewAsk>,
    /// MCP's trees: these peers' whole DataModels, every frame.
    pub(super) mcp: Vec<Peer>,
    /// The Remote inspector shows: the session logs remotes.
    pub(super) capture: bool,
    /// The client heard (its sounds and audio graph come back).
    pub(super) audible: Option<Peer>,
    /// The MicroProfiler shows; its picked peer's report is due.
    pub(super) profiler: Option<(Peer, bool)>,
    /// The Leak Finder is open in the window owning the run.
    pub(super) leaks: bool,
    /// Collaborators' frames: their link is behind, and the run is paused.
    pub(super) slow: bool,
    pub(super) paused: bool,
}

/// One slot's view of a peer.
#[derive(Clone)]
pub(super) struct ViewAsk {
    pub(super) slot: Slot,
    pub(super) peer: Peer,
    /// Start the slot's copy over (a resync).
    pub(super) reset: bool,
    /// A player's own view: their core GUI, chat and purchase dialog.
    pub(super) input: bool,
    pub(super) perf: bool,
    /// The Server Authority visualizer: its Clear was pressed, it shows.
    pub(super) clear_authority: bool,
    pub(super) authority: bool,
    /// The slot's window has the Leak Finder open.
    pub(super) leaks: bool,
}

/// How a frame brings MCP's copy of a peer's tree up to date: the whole
/// tree when the editor holds none in step (the first frame asking for it,
/// after a join, a resync, a restart), else the frame's changes, so a big
/// place isn't copied whole every frame.
pub(super) enum McpTree {
    Whole(Box<WeakDom>),
    Changed(Vec<rbx_dom::Snapshot>),
}

impl McpTree {
    /// `trees` (the editor's copies) brought up to date with `frame`'s:
    /// a peer the frame doesn't list is dropped.
    pub(super) fn apply(
        trees: Vec<(Peer, WeakDom)>,
        frame: Vec<(Peer, McpTree)>,
    ) -> Vec<(Peer, WeakDom)> {
        let mut trees = trees;
        frame
            .into_iter()
            .map(|(peer, tree)| match tree {
                McpTree::Whole(dom) => (peer, *dom),
                McpTree::Changed(snapshots) => {
                    let at = trees.iter().position(|(p, _)| *p == peer);
                    let mut dom = at.map(|at| trees.swap_remove(at).1).unwrap_or_default();
                    dom.mirror(snapshots);
                    (peer, dom)
                }
            })
            .collect()
    }
}

impl McpTree {
    /// Two steps' trees as one, for [`Frame::absorb`]: the later lists
    /// every peer the editor keeps.
    fn fold(earlier: Vec<(Peer, McpTree)>, later: Vec<(Peer, McpTree)>) -> Vec<(Peer, McpTree)> {
        let mut earlier = earlier;
        later
            .into_iter()
            .map(|(peer, tree)| {
                let was = earlier.iter().position(|(p, _)| *p == peer);
                let was = was.map(|at| earlier.swap_remove(at).1);
                let tree = match (was, tree) {
                    (Some(McpTree::Whole(mut dom)), McpTree::Changed(snapshots)) => {
                        dom.mirror(snapshots);
                        McpTree::Whole(dom)
                    }
                    (Some(McpTree::Changed(mut before)), McpTree::Changed(snapshots)) => {
                        before.extend(snapshots);
                        McpTree::Changed(before)
                    }
                    (_, tree) => tree,
                };
                (peer, tree)
            })
            .collect()
    }
}

/// What one step job did, for the editor to show.
#[derive(Default)]
pub(super) struct Frame {
    pub(super) status: Status,
    /// A replay ran out of frames.
    pub(super) ended: bool,
    /// A replay's first divergence (it pauses there).
    pub(super) divergence: Option<rbx_sim::replay::Divergence>,
    /// A replay went back to its first frame, and its divergence there
    /// (or why it couldn't).
    pub(super) restarted: Option<Result<Option<rbx_sim::replay::Divergence>, String>>,
    /// Play's players joined: why any couldn't.
    pub(super) joined: Option<Vec<String>>,
    pub(super) kicked: Vec<(String, String)>,
    pub(super) output: Vec<(Peer, rbx_lua::Output)>,
    /// A script teleported players: the request and their user ids.
    pub(super) teleport: Option<(rbx_sim::Teleport, Vec<i64>)>,
    pub(super) notices: Vec<rbx_lua::server::Notice>,
    /// The test purchase dialog for the first prompt waiting: whose it
    /// is, its title and line.
    pub(super) dialog: Option<(Ref, (String, String))>,
    pub(super) uplinks: Vec<rbx_play::protocol::Uplink>,
    pub(super) remotes: Vec<rbx_sim::remote_log::Event>,
    pub(super) views: Vec<View>,
    /// MCP's trees: what brings the editor's copy of each up to date.
    pub(super) mcp: Vec<(Peer, McpTree)>,
    /// The heard client's sounds and audio graph.
    pub(super) sound: Option<(Vec<rbx_sim::audio::Voice>, Vec<[f32; 2]>)>,
    /// Messages for collaborators' editors.
    pub(super) outgoing: Vec<(u64, Down)>,
    /// Collaborators a teleport brought, welcomed (or not) into this run.
    pub(super) arrived: Vec<(u64, Down)>,
    /// MCP questions that answered.
    pub(super) answers: Vec<(u64, Result<String, String>)>,
    /// The MicroProfiler's picked peer's ScriptProfiler data.
    pub(super) report: Option<String>,
    /// The last replay scrub that is over (see `pace::Clock`).
    pub(super) sought: u64,
    /// What the main view's viewport gets directly, see [`Posed`].
    pub(super) pose: Option<Posed>,
}

impl Frame {
    /// Folds `later`, the next step's frame, into this one, for an editor
    /// that fell behind: what each says once (output, answers, events) is
    /// kept in order, what each says of now (status, the dialog, a view's
    /// camera) is the later's, and each slot's view shows both steps'
    /// changes. The session keeps its clock instead of waiting for it.
    pub(super) fn absorb(&mut self, mut later: Frame) {
        fn joined<T>(earlier: Option<Vec<T>>, later: Option<Vec<T>>) -> Option<Vec<T>> {
            match (earlier, later) {
                (Some(mut a), Some(b)) => {
                    a.extend(b);
                    Some(a)
                }
                (a, b) => b.or(a),
            }
        }
        self.status = later.status;
        self.ended |= later.ended;
        self.divergence = self.divergence.take().or(later.divergence);
        self.restarted = later.restarted.or(self.restarted.take());
        self.joined = joined(self.joined.take(), later.joined);
        self.kicked.append(&mut later.kicked);
        self.output.append(&mut later.output);
        self.teleport = self.teleport.take().or(later.teleport);
        self.notices.append(&mut later.notices);
        self.dialog = later.dialog;
        self.uplinks.append(&mut later.uplinks);
        self.remotes.append(&mut later.remotes);
        self.mcp = McpTree::fold(std::mem::take(&mut self.mcp), later.mcp);
        // A stalled editor drops the sound it missed rather than play it late.
        self.sound = later.sound.or(self.sound.take());
        self.outgoing.append(&mut later.outgoing);
        self.arrived.append(&mut later.arrived);
        self.answers.append(&mut later.answers);
        self.report = later.report.or(self.report.take());
        self.sought = later.sought;
        self.pose = later.pose.or(self.pose.take());
        let mut earlier = std::mem::take(&mut self.views);
        let mut views = Vec::with_capacity(later.views.len());
        for view in later.views {
            match earlier.iter().position(|v| v.slot == view.slot) {
                Some(at) => {
                    let mut merged = earlier.remove(at);
                    merged.absorb(view);
                    views.push(merged);
                }
                None => views.push(view),
            }
        }
        earlier.extend(views);
        self.views = earlier;
    }
}

impl View {
    /// [`Frame::absorb`] for one slot: the later step's changes land after
    /// this one's, on the copy this one started over on if it did.
    fn absorb(&mut self, mut later: View) {
        match later.reset.take() {
            Some(dom) => self.reset = Some(dom),
            None => {
                if let Some(dom) = &mut self.reset {
                    mirror_shown(dom, &mut later.snapshots.clone());
                }
            }
        }
        self.peer = later.peer;
        self.changes.append(&mut later.changes);
        self.snapshots.append(&mut later.snapshots);
        self.camera = later.camera;
        self.mouse = later.mouse;
        self.player_gui = later.player_gui;
        self.core = later.core;
        self.chat.append(&mut later.chat);
        self.bursts.append(&mut later.bursts);
        self.perf = later.perf.or(self.perf.take());
        self.authority = later.authority.or(self.authority.take());
        self.leaks = later.leaks.or(self.leaks.take());
    }
}

/// The main view's step for the viewport's feed: the parts that moved,
/// where they are now, and the player's camera.
pub(super) struct Posed {
    pub(super) moved: Vec<(Ref, CFrameData)>,
    pub(super) camera: Option<(CFrameData, f32)>,
    /// The view started over on another tree.
    pub(super) reset: bool,
}

/// The `CFrame` of everything `changes` moved in `dom`. The camera is
/// left out: it has its own place in a [`Posed`].
fn moved(dom: &WeakDom, changes: &[Change]) -> Vec<(Ref, CFrameData)> {
    changes
        .iter()
        .filter_map(|change| match change {
            Change::Property { referent, name } if name == "CFrame" => {
                let instance = dom.get(*referent).filter(|i| i.class() != "Camera")?;
                match instance.properties().get("CFrame") {
                    Some(rbx_dom::Variant::CFrame(cframe)) => Some((*referent, *cframe)),
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

/// One frame of a peer, for the slot showing it.
pub(super) struct View {
    pub(super) slot: Slot,
    pub(super) peer: Peer,
    /// The peer's whole DataModel, when the slot starts over; `changes`
    /// then turn what it showed into this.
    pub(super) reset: Option<WeakDom>,
    pub(super) changes: Vec<Change>,
    pub(super) snapshots: Vec<rbx_dom::Snapshot>,
    pub(super) camera: Option<(CFrameData, f32)>,
    pub(super) mouse: MouseBehavior,
    pub(super) player_gui: Option<Ref>,
    pub(super) core: Option<rbx_sim::gui::CoreGui>,
    pub(super) chat: Vec<rbx_lua::server::ChatLine>,
    pub(super) bursts: Vec<(Ref, Option<u32>)>,
    pub(super) perf: Option<PerfSample>,
    pub(super) authority: Option<Option<rbx_sim::AuthorityStats>>,
    pub(super) leaks: Option<Vec<rbx_lua::leaks::Sample>>,
}

/// What a copy of `dom` needs after `changes`, as `WeakDom::snapshot` has
/// it, with whatever left the game's tree (parented to nil, or under
/// something that is) taken out of the copy rather than hung at its root.
pub(super) fn snapshots(dom: &WeakDom, changes: &[Change]) -> Vec<rbx_dom::Snapshot> {
    dom.snapshot(changes)
        .into_iter()
        .map(|snapshot| {
            let at = snapshot.referent();
            let hidden = !dom.root_refs().contains(&at) && !dom.in_tree(at);
            if hidden {
                rbx_dom::Snapshot::absent(at)
            } else {
                snapshot
            }
        })
        .collect()
}

/// `changes` with everything under what left the game's tree (parented to
/// nil, or under something that is) named as removed, and everything under
/// what came back into it named as added. The log names only the top of
/// such a subtree, while the shown copy drops the whole of it (see
/// [`snapshots`]) and the picture takes out each instance it is told of: a
/// script keeping a folder of parts aside left them drawn, and got the
/// folder back empty.
pub(super) fn whole_moves(dom: &WeakDom, changes: Vec<Change>) -> Vec<Change> {
    let mut seen = HashSet::new();
    let mut out = changes;
    for at in 0..out.len() {
        let Change::Parent { referent, old, .. } = out[at] else {
            continue;
        };
        let gone = super::hidden(dom, referent);
        // Moved within the tree: the copy has what it carries. (A parent
        // destroyed since says nothing of where it was, so it counts as out.)
        if !gone && old.is_some_and(|old| dom.in_tree(old)) {
            continue;
        }
        let mut stack = vec![referent];
        while let Some(at) = stack.pop() {
            if !seen.insert(at) {
                continue;
            }
            for &child in dom.get(at).map(|i| i.children()).unwrap_or_default() {
                out.push(if gone {
                    Change::Removed(child)
                } else {
                    Change::Added(child)
                });
                stack.push(child);
            }
        }
    }
    out
}

/// `snapshots` as the copy `dom` takes them: what a script made at the
/// root level (an `InputObject`, a service it asked for) or parented to
/// nil stays out, as the old in-thread mirror kept it, unless the copy
/// already has it there. `CoreGui` comes in all the same: prompt cards and
/// chat bubbles are in it, and left out they were never drawn.
pub(in crate::shell) fn mirror_shown(dom: &mut WeakDom, snapshots: &mut [rbx_dom::Snapshot]) {
    for snapshot in snapshots.iter_mut() {
        let at = snapshot.referent();
        let rooted =
            dom.get(at).is_some() && dom.parent(at).is_none() && dom.root_refs().contains(&at);
        if snapshot.at_root() && !rooted && snapshot.class() != Some("CoreGui") {
            *snapshot = rbx_dom::Snapshot::absent(at);
        }
    }
    dom.mirror(snapshots.to_vec());
}

/// `Emit` (`Some`) and `Clear` (`None`) calls the simulation made.
fn bursts(sim: &mut rbx_sim::Simulation) -> Vec<(Ref, Option<u32>)> {
    sim.take_bursts()
        .into_iter()
        .map(|(emitter, burst)| {
            let burst = match burst {
                rbx_sim::Burst::Emit(n) => Some(n),
                rbx_sim::Burst::Clear => None,
            };
            (emitter, burst)
        })
        .collect()
}

/// Performance Stats' reading of `peer` in `session`: the process's
/// memory, the last quarter second's simulation and render time a frame,
/// the client's replication rates (`Stats`) and its ping.
pub(super) fn perf_sample(session: &Session, peer: Peer) -> PerfSample {
    let ms = |d: Duration| d.as_secs_f32() * 1000.;
    let recent: Vec<_> = session.frames().iter().rev().take(15).collect();
    let n = recent.len().max(1) as f32;
    let cpu = recent
        .iter()
        .map(|f| ms(f.script + f.physics + f.replication + f.other))
        .sum::<f32>()
        / n;
    let gpu = recent.iter().map(|f| ms(f.render)).sum::<f32>() / n;
    let (sent, recv, ping) = session.sim(peer).map_or((0., 0., 0.), |sim| {
        let dom = sim.dom();
        let stats = dom
            .root_refs()
            .iter()
            .filter_map(|r| dom.get(*r))
            .find(|i| i.class() == "Stats");
        let rate = |name: &str| match stats.and_then(|s| s.properties().get(name)) {
            Some(rbx_dom::Variant::Float32(v)) => *v,
            _ => 0.,
        };
        (
            rate("DataSendKbps"),
            rate("DataReceiveKbps"),
            sim.network_ping() as f32 * 1000.,
        )
    });
    PerfSample {
        mem: rbx_sim::loadtest::resident_mb() as f32,
        cpu,
        gpu,
        sent,
        recv,
        ping,
    }
}

/// `peer`'s Leak Finder samples, the newest `shown`.
fn leak_history(sim: &rbx_sim::Simulation, shown: usize) -> Vec<rbx_lua::leaks::Sample> {
    sim.leak_tracker()
        .map(|t| {
            let t = t.borrow();
            let skip = t.history().len().saturating_sub(shown);
            t.history().iter().skip(skip).cloned().collect()
        })
        .unwrap_or_default()
}

/// The `PlayerGui` of `sim`'s local player, if it has one.
fn player_gui(sim: &rbx_sim::Simulation) -> Option<Ref> {
    let (player, _) = sim.local_player()?;
    let dom = sim.dom();
    dom.get(player)?
        .children()
        .iter()
        .copied()
        .find(|c| dom.get(*c).is_some_and(|i| i.class() == "PlayerGui"))
}

impl Side {
    /// The frames due, and what the editor shows of them.
    pub(super) fn step(&mut self, mut step: Step) -> Frame {
        let mut frame = Frame::default();
        self.session.capture_remotes(step.capture);
        // A restart starts every slot over, from what it showed of the old
        // session.
        let before = step.restart.then(|| {
            (self.slots.iter())
                .map(|(slot, peer)| (*slot, self.shown(*peer)))
                .collect()
        });
        if step.restart {
            frame.restarted = Some(super::replay::restart(self));
        }
        if self.playback.is_some() {
            for ask in &mut step.views {
                ask.peer = super::replay::view_in(self, ask.peer);
            }
        }
        if step.restart || step.views.iter().any(|ask| ask.reset) {
            self.mcp_synced.clear();
        }
        let resets = self.resets(&step.views, before);
        let kicked_before = self.session.kicked.len();
        let due = step.target.saturating_sub(self.session.server.frame());
        let steps = due.min(step.most);
        let mut by_peer: Vec<(Peer, Vec<Change>)> = Vec::new();
        for _ in 0..steps {
            let mut stop = false;
            match self.playback.as_mut() {
                Some(playback) => {
                    if self.session.server.frame() >= playback.frame_count() {
                        frame.ended = true;
                        break;
                    }
                    // Pauses on the first divergence only; played on from
                    // there, the rest no longer compares.
                    if let Err(divergence) = playback.step(&mut self.session) {
                        if !self.diverged {
                            self.diverged = true;
                            frame.divergence = Some(divergence);
                            stop = true;
                        }
                    }
                    for client in &mut self.session.clients {
                        client.sim.watch_view_changes();
                    }
                    self.mcp_synced.clear();
                }
                None => self.session.step(),
            }
            let peers: Vec<Peer> = self.peers().collect();
            for peer in peers {
                if let Some(sim) = self.session.sim_mut(peer) {
                    let seen = sim.take_view_changes();
                    match by_peer.iter_mut().find(|(p, _)| *p == peer) {
                        Some((_, changes)) => changes.extend(seen),
                        None => by_peer.push((peer, seen)),
                    }
                }
            }
            if stop {
                break;
            }
        }
        if let Some(sampler) = self.sampler.as_mut() {
            frame.uplinks = sampler.take(&self.session);
        }
        if step.capture {
            frame.remotes = self.session.take_remote_events();
        }
        if self.joining && !self.session.joining() {
            self.joining = false;
            let failures = self.session.take_join_failures();
            if failures.is_empty() {
                for client in &mut self.session.clients {
                    client.sim.watch_view_changes();
                }
            }
            self.mcp_synced.clear();
            frame.joined = Some(failures);
        }
        if !self.carried.is_empty() && !self.session.joining() {
            let carried = std::mem::take(&mut self.carried);
            frame.arrived = self.remote.arrive(&mut self.session, carried);
            for client in &mut self.session.clients {
                client.sim.watch_view_changes();
            }
            self.mcp_synced.clear();
        }
        let prompts = self.session.take_prompts();
        self.prompts.extend(prompts);
        // A teleport ends the run: what else this frame had is the stop's.
        if let Some(teleport) = self.session.take_teleports().into_iter().next() {
            let dom = self.session.server.dom();
            let users = (teleport.request.players.iter())
                .filter_map(|p| match dom.get(*p)?.properties().get("UserId") {
                    Some(rbx_dom::Variant::Int64(user)) => Some(*user),
                    _ => None,
                })
                .collect();
            drop(dom);
            frame.teleport = Some((teleport, users));
            // No trees go with this frame, so the editor holds none.
            self.mcp_synced.clear();
            frame.status = self.status();
            return frame;
        }
        frame.kicked = self.session.kicked[kicked_before..].to_vec();
        frame.notices = self.session.take_notices();
        frame.dialog = (self.prompts.front())
            .map(|prompt| (prompt.player, super::purchase_text(&self.session, prompt)));
        frame.output = self.session.take_output();
        self.show(&step, resets, by_peer, &mut frame);
        frame.answers = self.answers();
        let (frames, peers) = self.figures(&step, &mut frame.report);
        frame.status = Status {
            frames,
            peers,
            ..self.status()
        };
        frame
    }

    /// The slots `asks` wants started over (new ones, ones showing another
    /// peer now, resyncs; every one after a restart, `before` holding what
    /// each showed), with what each showed until now. Slots no longer
    /// asked for are dropped.
    fn resets(
        &mut self,
        asks: &[ViewAsk],
        before: Option<Vec<(Slot, WeakDom)>>,
    ) -> Vec<(Slot, Option<WeakDom>)> {
        let mut out = Vec::new();
        for ask in asks {
            let was = self
                .slots
                .iter()
                .find(|(s, _)| *s == ask.slot)
                .map(|(_, p)| *p);
            let shown = match &before {
                Some(before) => Some(
                    before
                        .iter()
                        .find(|(s, _)| *s == ask.slot)
                        .map(|(_, d)| d.clone()),
                ),
                None if ask.reset || was != Some(ask.peer) => Some(was.map(|p| self.shown(p))),
                None => None,
            };
            if let Some(shown) = shown {
                out.push((ask.slot, shown));
            }
        }
        self.slots = asks.iter().map(|a| (a.slot, a.peer)).collect();
        out
    }

    /// Chat, bursts, sound and each slot's view of the frame.
    fn show(
        &mut self,
        step: &Step,
        resets: Vec<(Slot, Option<WeakDom>)>,
        by_peer: Vec<(Peer, Vec<Change>)>,
        frame: &mut Frame,
    ) {
        let time = self.session.time();
        let mut chat = Vec::new();
        let mut client_bursts = Vec::new();
        for i in 0..self.session.clients.len() {
            let sim = &mut self.session.clients[i].sim;
            let lines = sim.take_chat();
            client_bursts.push(bursts(sim));
            if let Some(sampler) = &self.sampler {
                frame.uplinks.extend(sampler.chat(&self.session, i, &lines));
            }
            chat.push(lines);
        }
        let server_bursts = bursts(&mut self.session.server);
        for (i, client) in self.session.clients.iter().enumerate() {
            let audio = client.sim.take_audio();
            if step.audible == Some(Peer::Client(i)) {
                frame.sound = Some((client.sim.voices(), audio));
            }
        }
        let changes_of = |peer: Peer| {
            super::dedupe(
                by_peer
                    .iter()
                    .find(|(p, _)| *p == peer)
                    .map(|(_, c)| c.clone())
                    .unwrap_or_default(),
            )
        };
        for ask in &step.views {
            let reset = resets.iter().find(|(s, _)| *s == ask.slot);
            let (reset, changes) = match reset {
                Some((_, before)) => {
                    let dom = self.shown(ask.peer);
                    let changes = match before {
                        Some(before) => super::changes_between(before, &dom),
                        None => Vec::new(),
                    };
                    (Some(dom), changes)
                }
                None => {
                    let changes = changes_of(ask.peer);
                    let left = (self.session.sim(ask.peer))
                        .map(|sim| whole_moves(&sim.dom(), changes.clone()));
                    (None, left.unwrap_or(changes))
                }
            };
            if let (true, Peer::Client(i)) = (ask.clear_authority, ask.peer) {
                self.session.clear_authority_stats(i);
            }
            let authority = match ask.peer {
                Peer::Client(i) if ask.authority => Some(self.session.authority_stats(i)),
                _ => None,
            };
            let perf = ask.perf.then(|| perf_sample(&self.session, ask.peer));
            let Some(sim) = self.session.sim_mut(ask.peer) else {
                continue;
            };
            let client = matches!(ask.peer, Peer::Client(_));
            if ask.slot == Slot::Main && self.feed.is_some() {
                frame.pose = Some(Posed {
                    moved: match &reset {
                        Some(_) => Vec::new(),
                        None => moved(&sim.dom(), &changes),
                    },
                    camera: sim.camera().filter(|_| client && ask.input),
                    reset: reset.is_some(),
                });
            }
            let snapshots = match &reset {
                Some(dom) => dom.snapshot(&changes),
                None => snapshots(&sim.dom(), &changes),
            };
            let leaks = ask.leaks.then(|| {
                sim.keep_leak_tracking();
                leak_history(sim, crate::shell::leak_finder::SHOWN)
            });
            let (chat, mut bursts) = match ask.peer {
                Peer::Client(i) => (chat[i].clone(), client_bursts[i].clone()),
                Peer::Server => (Vec::new(), Vec::new()),
            };
            bursts.extend(server_bursts.iter().copied());
            frame.views.push(View {
                slot: ask.slot,
                peer: ask.peer,
                reset,
                changes,
                snapshots,
                camera: if client { sim.camera() } else { None },
                mouse: sim.mouse_behavior(),
                player_gui: if client { player_gui(sim) } else { None },
                core: (ask.input && client).then(|| sim.core_gui()),
                chat,
                bursts,
                perf,
                authority,
                leaks,
            });
        }
        // Collaborators' editors get their player's frame.
        let guests: Vec<Ref> = self.remote.guests.iter().map(|g| g.player).collect();
        for player in guests {
            let Some(i) = self.index_of(player) else {
                continue;
            };
            let peer = Peer::Client(i);
            let changes = changes_of(peer);
            let rows = (frame.output.iter())
                .filter(|(p, _)| *p == peer)
                .flat_map(|(_, output)| {
                    let lines = output.lines().iter().cloned();
                    output.kinds().iter().copied().zip(lines)
                })
                .collect();
            let dialog = (frame.dialog.as_ref())
                .filter(|(p, _)| *p == player)
                .map(|(_, text)| text.clone());
            let core = Some(self.session.clients[i].sim.core_gui());
            let sim = &self.session.clients[i].sim;
            let notices = (frame.notices.iter())
                .filter(|n| n.player.is_none() || n.player == Some(player))
                .map(|n| (n.title.clone(), n.text.clone()))
                .collect();
            let mut bursts = client_bursts[i].clone();
            bursts.extend(server_bursts.iter().copied());
            let remote = rbx_sim::remote::Frame {
                camera: sim.camera(),
                mouse: sim.mouse_behavior(),
                player_gui: player_gui(sim),
                core,
                chat: chat[i].clone(),
                notices,
                dialog,
                bursts,
                rows,
                paused: step.paused,
                ..rbx_sim::remote::Frame::default()
            };
            let dom = sim.dom();
            let shot = rbx_sim::remote::Shot {
                dom: &dom,
                changes: &changes,
                sounds: sim.sound_clocks(),
                time,
            };
            if let Some(out) = self.remote.frame(player, shot, remote, step.slow) {
                frame.outgoing.push(out);
            }
        }
        frame.mcp = step
            .mcp
            .iter()
            .map(|&peer| {
                let synced = self.mcp_synced.contains(&peer);
                // A view's snapshots, where one shows the same peer:
                // the same changes on the same tree.
                let shown = (frame.views.iter())
                    .find(|view| view.peer == peer && view.reset.is_none())
                    .map(|view| view.snapshots.clone());
                let tree = match (self.session.sim(peer), shown) {
                    (Some(_), Some(shown)) if synced => McpTree::Changed(shown),
                    (Some(sim), _) if synced => {
                        let dom = sim.dom();
                        McpTree::Changed(snapshots(&dom, &whole_moves(&dom, changes_of(peer))))
                    }
                    _ => McpTree::Whole(Box::new(self.shown(peer))),
                };
                (peer, tree)
            })
            .collect();
        self.mcp_synced.clone_from(&step.mcp);
    }

    /// The MicroProfiler's and Leak Finder's figures, while they show: the
    /// newest frame profiles and each peer's; `report` gets the picked
    /// peer's ScriptProfiler data when due.
    fn figures(
        &self,
        step: &Step,
        report: &mut Option<String>,
    ) -> (Vec<rbx_sim::profile::FrameProfile>, Vec<PeerStatus>) {
        let mut peers = Vec::new();
        if step.profiler.is_none() && !step.leaks {
            return (Vec::new(), peers);
        }
        let frames = self.session.frames();
        let frames = frames
            .iter()
            .skip(
                frames
                    .len()
                    .saturating_sub(crate::shell::profiler_dock::SHOWN),
            )
            .cloned()
            .collect();
        for peer in self.peers() {
            let Some(sim) = self.session.sim(peer) else {
                continue;
            };
            if step.leaks {
                sim.keep_leak_tracking();
            }
            let profiler = sim.profiler();
            let profiler = profiler.borrow();
            if step.profiler == Some((peer, true)) && profiler.profiling() {
                *report = Some(profiler.data());
            }
            peers.push(PeerStatus {
                peer,
                heap: sim.heap_bytes(),
                profiling: profiler.profiling(),
                category: profiler.memory_category().map(str::to_owned),
                leaks: if step.leaks {
                    leak_history(sim, crate::shell::leak_finder::SHOWN)
                } else {
                    Vec::new()
                },
            });
        }
        (frames, peers)
    }
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
