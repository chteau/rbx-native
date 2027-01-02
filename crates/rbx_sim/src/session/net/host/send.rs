//! The server's frame as one guest gets it.

use rbx_dom::{Ref, Variant};
use rbx_lua::server::Packet;
use rustc_hash::FxHashSet;

use super::{Remote, Sent};
use crate::animation::TrackOp;
use crate::session::net::checks;
use crate::session::net::message::{write_news, Frame, News, StreamLook, POSES};
use crate::session::net::shelf::Shelf;
use crate::session::net::Parcel;
use crate::session::{unreliable_event, Down, Op, Snap, DOWN_DATA, DOWN_PHYSICS, SERVER};
use crate::sim::{Placed, Simulation};

/// Frames between two beats of poses: 20 a second.
const BEAT: u64 = 3;
/// Frames between two full tellings of the humanoids' states, for one that
/// wasn't there to take the change.
const REFRESH: u64 = 60;
/// Studs between where a guest says a part is and where a script puts it
/// for the script to have moved it away.
const MOVED: f64 = 4.0;

impl Remote {
    pub(super) fn send(&mut self, server: &Simulation, sent: &Sent, guests: &[Ref], shelf: &Shelf) {
        let authority = server.server_authority();
        let mut frame = Frame {
            frame: sent.frame,
            place: !self.view.sent_place,
            ..Frame::default()
        };
        let mut unreliable = Vec::new();
        self.ops(server, sent, &mut frame, &mut unreliable);
        self.stream(server, &mut frame);
        if !authority {
            self.ownership(server, &mut frame);
        }
        let groups = server.vm().collision_groups();
        if *groups.borrow() != self.groups {
            self.groups = groups.borrow().clone();
            frame.groups = Some(self.groups.clone());
        }
        frame.renamed = sent.renamed.to_vec();
        self.rest(server, sent, guests, &mut frame);
        for id in std::mem::take(&mut self.refused) {
            frame.snaps.push(Snap::Packet(Packet::Reply {
                id,
                result: Err("Too many calls are waiting for the server".to_owned()),
            }));
        }

        let theirs = (sent.moved.iter())
            .filter(|p| self.known.contains(&p.part) && !self.owned.contains(&p.part));
        self.poses.note(sent.frame, theirs.copied());
        let beat = self.poses.beat(sent.frame, BEAT);
        let mut poses = Vec::new();
        if let Some(beat) = beat {
            frame.settled = beat.settled;
            poses.extend(beat.moving.chunks(POSES).map(<[Placed]>::to_vec));
            if poses.is_empty() {
                // Still there: the guest's clock runs on these.
                poses.push(Vec::new());
            }
        }

        if !frame.is_empty() {
            let bytes = write_news(&News::Frame(Box::new(frame)), shelf);
            self.post(sent.frame, DOWN_DATA, true, bytes);
        }
        for packet in unreliable {
            let bytes = write_news(&News::Packet(packet), shelf);
            self.post(sent.frame, DOWN_DATA, false, bytes);
        }
        for chunk in poses {
            let bytes = write_news(&News::Poses(sent.frame, chunk), shelf);
            self.post(sent.frame, DOWN_PHYSICS, false, bytes);
        }
        if authority {
            let mut snapshot = server.authoritative(&self.predicts);
            snapshot.created = sent.created.to_vec();
            let bytes = write_news(&News::Authority(sent.frame, snapshot), shelf);
            self.post(sent.frame, DOWN_PHYSICS, false, bytes);
        }
        // Instances come and go: what the server no longer has isn't known.
        if sent.frame >= self.tidied + REFRESH * 10 {
            self.tidied = sent.frame;
            let dom = server.dom();
            self.known.retain(|r| dom.get(*r).is_some());
            self.newest.retain(|r, _| dom.get(*r).is_some());
            self.last.retain(|r, _| dom.get(*r).is_some());
            self.states.retain(|r, _| dom.get(*r).is_some());
        }
    }

    fn post(&mut self, frame: u64, meter: usize, reliable: bool, bytes: Vec<u8>) {
        self.meters[meter].add(frame, bytes.len());
        self.out.push(Parcel { reliable, bytes });
    }

    /// The frame's changes and packets, or the whole place on the first.
    fn ops(
        &mut self,
        server: &Simulation,
        sent: &Sent,
        frame: &mut Frame,
        unreliable: &mut Vec<Packet>,
    ) {
        let joined = frame.place;
        self.view.sent_place = true;
        if joined {
            self.placed = Some(sent.frame);
        }
        let mut first = Vec::new();
        {
            let known = &self.known;
            let has = |r: Ref| known.contains(&r);
            if joined {
                first = self.view.snap_place(server, &has);
            } else if let Some(character) = self.view.deferred.take() {
                let parent = server.dom().parent(character);
                if parent.is_some() {
                    let arrives = Op::Tree(character, parent);
                    first.extend(self.view.snap(server, &arrives, &has));
                }
            }
        }
        for snap in first {
            self.take_in(snap, frame);
        }
        for op in sent.ops {
            if joined && !matches!(op, Op::Packet(_)) {
                continue;
            }
            let known = &self.known;
            let snap = self.view.snap(server, op, &|r| known.contains(&r));
            match snap {
                Some(Snap::Packet(packet)) if unreliable_event(&packet) => {
                    unreliable.push(packet);
                }
                Some(snap) => self.take_in(snap, frame),
                None => {}
            }
        }
    }

    /// Adds `snap` to the frame if the guest can make something of it, and
    /// remembers what it has by then.
    fn take_in(&mut self, snap: Snap, frame: &mut Frame) {
        let there = |parent: &Option<Ref>, known: &FxHashSet<Ref>| {
            parent.is_none_or(|parent| known.contains(&parent))
        };
        let goes = match &snap {
            Snap::Property { r, name, value, .. } => {
                if let (true, "CFrame", Some(Variant::CFrame(cf))) =
                    (self.owned.contains(r), name.as_str(), value)
                {
                    self.moved_away(*r, cf.position, frame.frame);
                }
                self.known.contains(r)
            }
            Snap::Fleeting { r, parent, .. } => {
                let goes = self.known.contains(parent);
                if goes {
                    self.known.insert(*r);
                }
                goes
            }
            Snap::Leave(r) => self.known.contains(r),
            Snap::Place { parent, nodes, .. } => {
                let empty = nodes.as_ref().is_some_and(Vec::is_empty);
                let goes = there(parent, &self.known) && !empty;
                if let (true, Some(nodes)) = (goes, nodes) {
                    self.known.extend(nodes.iter().map(|node| node.0));
                }
                goes
            }
            Snap::StreamIn { parent, nodes, .. } => {
                let goes = there(parent, &self.known) && !nodes.is_empty();
                if goes {
                    self.known.extend(nodes.iter().map(|node| node.0));
                }
                goes
            }
            Snap::Removed(r) => {
                self.poses.forget(*r);
                self.known.remove(r)
            }
            Snap::Packet(Packet::Reply { .. }) => {
                self.calling = self.calling.saturating_sub(1);
                true
            }
            Snap::Packet(Packet::Invoke { id, .. }) => {
                self.called.insert(*id);
                true
            }
            Snap::Packet(_) => true,
        };
        if goes {
            frame.snaps.push(snap);
        }
    }

    /// A script put a part the guest simulates somewhere else: what it says
    /// from before it hears of that would put it back.
    fn moved_away(&mut self, part: Ref, to: rbx_dom::Vector3Data, frame: u64) {
        let Some(last) = self.last.get(&part) else {
            return;
        };
        let away = [to.x - last[0], to.y - last[1], to.z - last[2]].map(f64::from);
        if away.iter().map(|v| v * v).sum::<f64>().sqrt() > MOVED {
            self.hold = frame;
        }
    }

    fn stream(&mut self, server: &Simulation, frame: &mut Frame) {
        let Some(Down::Stream {
            paused,
            wanted,
            out,
        }) = self.view.snap_stream(server)
        else {
            return;
        };
        if self.paused == Some(paused) && wanted.is_empty() && out.is_empty() {
            return;
        }
        self.paused = Some(paused);
        // The same checks as the frame's own changes.
        let mut look = StreamLook {
            paused,
            wanted: Vec::new(),
            out,
        };
        for (snap, persistent) in wanted {
            let mut one = Frame::default();
            self.take_in(snap, &mut one);
            look.wanted
                .extend(one.snaps.into_iter().map(|snap| (snap, persistent)));
        }
        frame.stream = Some(look);
    }

    fn ownership(&mut self, server: &Simulation, frame: &mut Frame) {
        // Paused, it stops simulating its character.
        let paused = self.view.stream.as_ref().is_some_and(|s| s.paused);
        let owned = if paused {
            FxHashSet::default()
        } else {
            server.ownership_mut().owned_by(self.player)
        };
        frame.owns = owned.difference(&self.owned).copied().collect();
        frame.loses = self.owned.difference(&owned).copied().collect();
        for part in &frame.owns {
            self.poses.forget(*part);
        }
        for part in &frame.loses {
            self.last.remove(part);
        }
        self.owned = owned;
    }

    fn rest(&mut self, server: &Simulation, sent: &Sent, guests: &[Ref], frame: &mut Frame) {
        let all = sent.frame >= self.refreshed + REFRESH;
        if all {
            self.refreshed = sent.frame;
        }
        for (humanoid, state) in sent.states {
            if !self.known.contains(humanoid) {
                continue;
            }
            let before = self.states.insert(*humanoid, *state);
            if all || before != Some(*state) {
                frame.states.push((*humanoid, *state));
            }
        }
        for (origin, op) in sent.tracks {
            if *origin == Some(self.player) {
                continue;
            }
            if let TrackOp::Load { animator, .. } = op {
                if !self.known.contains(animator) {
                    continue;
                }
            }
            let from = origin.filter(|p| guests.contains(p)).unwrap_or(SERVER);
            frame.tracks.push((from, op.clone()));
        }
        for call in sent.forwarded {
            let theirs =
                self.owned.contains(&call.0) || checks::drives(server, &self.owned, call.0);
            if theirs {
                frame.forwarded.push(call.clone());
            }
        }
    }
}
