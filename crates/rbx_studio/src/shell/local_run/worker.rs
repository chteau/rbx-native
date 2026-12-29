//! The session on a thread of its own: the editor's thread never waits on a
//! step, a world build or a join. The session, and every Luau VM in it, is
//! made on that thread and stays there; the editor posts it jobs and gets
//! replies (`ask`). Between jobs the thread steps the session on its own
//! clock (see [`super::pace`]), and each step sends the editor a
//! [`super::frame::Frame`] of what it shows. Jobs run in the order they
//! were posted, and every job waiting runs before the next step, so an act
//! posted before a step is due lands in that step.

use std::collections::VecDeque;
use std::sync::mpsc::{self, RecvTimeoutError, TryRecvError};
use std::sync::Arc;
use std::time::Instant;

use futures::channel::oneshot;
use rbx_dom::Ref;
use rbx_sim::Peer;

use super::playtest::Sampler;

type Job = Box<dyn FnOnce(&mut Side) + Send>;

/// The editor's end of the session thread. Dropping it ends the thread once
/// its jobs ran; the session is dropped there, never here.
pub(in crate::shell) struct Worker {
    jobs: mpsc::Sender<Job>,
}

impl Worker {
    /// Starts the thread; `build` makes the session there, and what else
    /// it returns comes back once it has (or why it couldn't).
    pub(super) fn spawn<R: Send + 'static>(
        build: impl FnOnce() -> Result<(Side, R), String> + Send + 'static,
    ) -> (Worker, oneshot::Receiver<Result<R, String>>) {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (reply, started) = oneshot::channel();
        // Failing to spawn drops `reply`: the start reads as cancelled.
        let _ = std::thread::Builder::new()
            .name("local-run".to_owned())
            .spawn(move || {
                let mut side = match build() {
                    Ok((side, made)) => {
                        let _ = reply.send(Ok(made));
                        side
                    }
                    Err(why) => {
                        let _ = reply.send(Err(why));
                        return;
                    }
                };
                loop {
                    let job = match side.wait(Instant::now()) {
                        None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
                        Some(wait) if wait.is_zero() => {
                            inbox.try_recv().map_err(|gone| match gone {
                                TryRecvError::Empty => RecvTimeoutError::Timeout,
                                TryRecvError::Disconnected => RecvTimeoutError::Disconnected,
                            })
                        }
                        Some(wait) => inbox.recv_timeout(wait),
                    };
                    match job {
                        Ok(job) => {
                            job(&mut side);
                            while let Ok(job) = inbox.try_recv() {
                                job(&mut side);
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    side.tick(Instant::now());
                }
                // The session goes here, after Stop's reply went out (its
                // BindToClose and all), often well after the editor's own
                // trim: give what it held back to the system now.
                drop(side);
                rbx_sim::heap::trim();
            });
        (Worker { jobs }, started)
    }

    /// Another end to post jobs from: the thread lasts until every end
    /// is dropped.
    pub(super) fn another(&self) -> Worker {
        Worker {
            jobs: self.jobs.clone(),
        }
    }

    pub(super) fn post(&self, job: impl FnOnce(&mut Side) + Send + 'static) {
        let _ = self.jobs.send(Box::new(job));
    }

    /// `job`'s result, once the thread got to it.
    pub(in crate::shell) fn ask<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Side) -> R + Send + 'static,
    ) -> oneshot::Receiver<R> {
        let (reply, answer) = oneshot::channel();
        self.post(move |side| {
            let _ = reply.send(job(side));
        });
        answer
    }
}

/// Where a shown copy of a peer's DataModel lives in the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    /// The window that started the run (Play, Run, a replay).
    Main,
    /// A Server & Clients tab, by the peer it was opened for.
    Tab(super::windows::Home),
}

/// The session thread's state: the session and what reads it each step.
pub(in crate::shell) struct Side {
    pub(in crate::shell) session: rbx_sim::Session,
    /// A replay's playback.
    pub(super) playback: Option<rbx_sim::replay::Playback>,
    /// A replay already paused on a divergence: later ones don't pause.
    pub(super) diverged: bool,
    pub(super) sampler: Option<Sampler>,
    /// Server & Clients: players from collaborators' editors.
    pub(super) remote: rbx_sim::remote::Host,
    /// Collaborators a teleport brought, to join once the local players
    /// have.
    pub(super) carried: Vec<rbx_sim::remote::Offer>,
    /// Purchase prompts waiting for the test purchase dialog, the shown
    /// one first.
    pub(super) prompts: VecDeque<rbx_lua::server::PurchasePrompt>,
    /// Play's players are queued to join and the editor waits to hear.
    pub(super) joining: bool,
    /// The editor's copies: each slot and the peer it shows.
    pub(super) slots: Vec<(Slot, Peer)>,
    /// MCP's `execute_luau` and probe questions still running.
    pub(super) asks: Vec<(u64, rbx_lua::Reported)>,
    /// MCP's snapshots of this run, oldest first.
    pub(super) snapshots: Vec<super::snapshots::Kept>,
    /// The peers whose tree the editor's MCP copy holds in step: a frame
    /// hands over only their changes (see `McpTree`).
    pub(super) mcp_synced: Vec<rbx_sim::Peer>,
    /// The session's clock, what the editor orders of each step (none
    /// is made before it has), and where their frames go (see `pace`).
    pub(super) clock: super::pace::Clock,
    pub(super) order: Option<super::pace::Order>,
    pub(super) frames: Option<super::pace::Frames>,
    /// Steps the editor hasn't been handed yet, folded into one frame
    /// while it is behind (see `pace`).
    pub(super) behind: Option<super::frame::Frame>,
    /// The viewport's direct line: each step's poses (the main view's).
    pub(super) feed: Option<Arc<crate::workspace_view::PlayFeed>>,
    /// Keyboard and mouse that came before a player was there to take it.
    pub(super) early: Vec<rbx_sim::Input>,
}

impl Side {
    pub(super) fn new(session: rbx_sim::Session) -> Side {
        Side {
            playback: None,
            diverged: false,
            sampler: None,
            remote: rbx_sim::remote::Host::default(),
            carried: Vec::new(),
            prompts: VecDeque::new(),
            joining: false,
            slots: Vec::new(),
            asks: Vec::new(),
            snapshots: Vec::new(),
            mcp_synced: Vec::new(),
            clock: super::pace::Clock::new(session.server.frame(), Instant::now()),
            order: None,
            frames: None,
            behind: None,
            feed: None,
            early: Vec::new(),
            session,
        }
    }

    pub(super) fn index_of(&self, player: Ref) -> Option<usize> {
        self.session.clients.iter().position(|c| c.player == player)
    }

    /// Every peer, the server first.
    pub(super) fn peers(&self) -> impl Iterator<Item = Peer> {
        std::iter::once(Peer::Server).chain((0..self.session.clients.len()).map(Peer::Client))
    }

    /// The shown copy of `peer`'s DataModel, with no changes pending.
    pub(super) fn shown(&self, peer: Peer) -> rbx_dom::WeakDom {
        let mut dom = self
            .session
            .sim(peer)
            .map(|s| s.dom().clone())
            .unwrap_or_default();
        dom.take_changes();
        dom
    }

    /// Starts `code` in `peer`; its answer now if it has one, else it's
    /// kept for a later frame to hand back.
    pub(super) fn start_reported(
        &mut self,
        id: u64,
        peer: Peer,
        code: &str,
        serialize: &str,
    ) -> Option<Result<String, String>> {
        let Some(sim) = self.session.sim(peer) else {
            return Some(Err("the game is not running".to_owned()));
        };
        let reported = sim.vm().start_reported(code, serialize);
        let done = reported.borrow_mut().take();
        if done.is_none() {
            self.asks.push((id, reported));
        }
        done
    }

    /// The kept questions that have answered since.
    pub(super) fn answers(&mut self) -> Vec<(u64, Result<String, String>)> {
        let mut out = Vec::new();
        self.asks
            .retain(|(id, reported)| match reported.borrow_mut().take() {
                Some(result) => {
                    out.push((*id, result));
                    false
                }
                None => true,
            });
        out
    }

    /// What the editor reads between frames.
    pub(super) fn status(&self) -> Status {
        Status {
            time: self.session.time(),
            frame: self.session.server.frame(),
            clients: (self.session.clients.iter())
                .map(|c| (c.player, c.name.clone()))
                .collect(),
            offers: (self.remote.offers.iter())
                .map(|o| (o.from, o.name.clone()))
                .collect(),
            afar: self.remote.guests.iter().map(|g| g.player).collect(),
            ..Status::default()
        }
    }
}

/// What the editor knows of the session as of the last frame.
#[derive(Clone, Default)]
pub(crate) struct Status {
    pub(crate) time: f64,
    pub(crate) frame: u64,
    /// Each client's player and name, in the session's order.
    pub(crate) clients: Vec<(Ref, String)>,
    /// Collaborators asking to join, and the players who play from afar.
    pub(crate) offers: Vec<(u64, String)>,
    pub(crate) afar: Vec<Ref>,
    /// While the MicroProfiler or Leak Finder shows: the newest frame
    /// profiles and each peer's figures.
    pub(crate) frames: Vec<rbx_sim::profile::FrameProfile>,
    pub(crate) peers: Vec<PeerStatus>,
}

impl Status {
    pub(crate) fn index_of(&self, player: Ref) -> Option<usize> {
        self.clients.iter().position(|(p, _)| *p == player)
    }

    /// Every peer, the server first.
    pub(crate) fn peers_list(&self) -> Vec<Peer> {
        std::iter::once(Peer::Server)
            .chain((0..self.clients.len()).map(Peer::Client))
            .collect()
    }

    pub(crate) fn peer(&self, peer: Peer) -> Option<&PeerStatus> {
        self.peers.iter().find(|p| p.peer == peer)
    }
}

/// A peer's figures for the MicroProfiler and Leak Finder docks.
#[derive(Clone)]
pub(crate) struct PeerStatus {
    pub(crate) peer: Peer,
    pub(crate) heap: usize,
    pub(crate) profiling: bool,
    pub(crate) category: Option<String>,
    /// The Leak Finder's recent samples.
    pub(crate) leaks: Vec<rbx_lua::leaks::Sample>,
}
