//! The server's end of its guests: what each was sent and what it may send.

use std::time::Instant;

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_lua::server::{Arg, CollisionGroups, Packet, StreamRequest};
use rustc_hash::{FxHashMap, FxHashSet};

use super::checks;
use super::message::{
    read_word, write_news, write_welcome, Frame, News, Said, StreamLook, Welcome, Word, POSES,
};
use super::poses::Outbox;
use super::shelf::Shelf;
use super::{Dropped, GuestId, Limits, Parcel};
use crate::animation::TrackOp;
use crate::humanoid::State;
use crate::link::Meter;
use crate::session::view::View;
use crate::session::{
    first_view, fresh, note_in, unreliable_event, Down, Node, Op, Session, Snap, DOWN_DATA,
    DOWN_PHYSICS, SERVER, UP_DATA, UP_PHYSICS,
};
use crate::sim::{Placed, Simulation};
use crate::streaming::{Integrity, Settings};
use crate::FRAME_HZ;

/// Frames between two beats of poses: 20 a second.
const BEAT: u64 = 3;
/// Frames between two full tellings of the humanoids' states, for one that
/// wasn't there to take the change.
const REFRESH: u64 = 60;
/// Calls to a `RemoteFunction` a guest may have waiting for an answer.
const WAITING: usize = 256;
/// Animations a guest may load a second: each stays loaded.
const LOADS: f64 = 60.0;
/// Seconds' worth of a budget that may come at once.
const BURST: f64 = 4.0;
/// Instances a guest may say it predicts, and poses it may ask back.
const ASKS: usize = 4096;
/// Studs between where a guest says a part is and where a script puts it
/// for the script to have moved it away.
const MOVED: f64 = 4.0;

/// So much a second.
struct Budget {
    left: f64,
    since: Option<Instant>,
}

impl Budget {
    fn new() -> Self {
        Budget {
            left: 0.0,
            since: None,
        }
    }

    /// Takes `cost` out of `rate` a second; `false` when it isn't there.
    fn spend(&mut self, cost: f64, rate: f64) -> bool {
        let now = Instant::now();
        self.left = match self.since {
            Some(since) => {
                (self.left + now.duration_since(since).as_secs_f64() * rate).min(rate * BURST)
            }
            None => rate * BURST,
        };
        self.since = Some(now);
        self.left -= cost;
        if self.left < 0.0 {
            self.left = 0.0;
            return false;
        }
        true
    }
}

struct Remote {
    id: GuestId,
    player: Ref,
    name: String,
    view: View,
    /// The instances it has.
    known: FxHashSet<Ref>,
    /// The parts it was told it simulates.
    owned: FxHashSet<Ref>,
    inbox: Vec<Word>,
    out: Vec<Parcel>,
    poses: Outbox,
    newest: FxHashMap<Ref, u64>,
    /// Where it last said its parts were, and the server frame it must have
    /// seen for its poses to count again: a script moved it since.
    last: FxHashMap<Ref, [f32; 3]>,
    hold: u64,
    inputs: crate::authority::InputBuffer,
    predicts: Vec<Ref>,
    groups: CollisionGroups,
    states: FxHashMap<Ref, State>,
    /// When they all last went, and when what is gone was last forgotten.
    refreshed: u64,
    tidied: u64,
    paused: Option<bool>,
    /// The server's calls waiting for its answer, and its own waiting for
    /// the server's.
    called: FxHashSet<u32>,
    calling: usize,
    /// Its calls turned away.
    refused: Vec<u32>,
    bytes: Budget,
    messages: Budget,
    calls: Budget,
    loads: Budget,
    meters: [Meter; 4],
}

/// A session's players on other machines.
#[derive(Default)]
pub(in crate::session) struct Guests {
    all: Vec<Remote>,
    next: u64,
    shelf: Shelf,
    limits: Limits,
    dropped: Vec<(GuestId, Dropped)>,
}

/// The server's frame, for its guests: what the local clients got too.
pub(in crate::session) struct Sent<'a> {
    pub frame: u64,
    pub ops: &'a [Op],
    pub states: &'a [(Ref, State)],
    pub tracks: &'a [(Option<Ref>, TrackOp)],
    pub forwarded: &'a [(Ref, String, Vec<Arg>)],
    pub moved: &'a [Placed],
    pub renamed: &'a [Ref],
    pub created: &'a [(u64, Ref)],
}

impl Guests {
    pub(in crate::session) fn len(&self) -> usize {
        self.all.len()
    }

    pub(in crate::session) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub(in crate::session) fn players(&self) -> impl Iterator<Item = Ref> + '_ {
        self.all.iter().map(|guest| guest.player)
    }

    pub(in crate::session) fn clear(&mut self) {
        self.all.clear();
    }

    pub(in crate::session) fn views(&mut self) -> impl Iterator<Item = &mut View> {
        self.all.iter_mut().map(|guest| &mut guest.view)
    }

    /// Whose track an operation is of, for the peers it goes to: guests all
    /// number their own from the same place, so theirs come with the
    /// player.
    pub(in crate::session) fn origin(&self, origin: Option<Ref>) -> Ref {
        origin
            .filter(|player| self.all.iter().any(|guest| guest.player == *player))
            .unwrap_or(SERVER)
    }

    /// Hands `request` to its player's stream; `false` when it's no
    /// guest's, or streaming is off.
    pub(in crate::session) fn stream_request(&mut self, request: &StreamRequest) -> bool {
        let guest = self.all.iter_mut().find(|g| g.player == request.player);
        match guest.and_then(|guest| guest.view.stream.as_mut()) {
            Some(stream) => {
                stream.requests.push(*request);
                true
            }
            None => false,
        }
    }

    pub(in crate::session) fn rates(&mut self, now: u64) -> [f64; 4] {
        let mut all = [0.0; 4];
        for guest in &mut self.all {
            for (total, meter) in all.iter_mut().zip(&mut guest.meters) {
                *total += meter.kbps(now);
            }
        }
        all
    }

    fn get(&mut self, id: GuestId) -> Option<&mut Remote> {
        self.all.iter_mut().find(|guest| guest.id == id)
    }
}

/// Every instance of `dom`, parents first.
fn nodes(dom: &WeakDom) -> Vec<Node> {
    let mut out = Vec::new();
    let mut stack: Vec<Ref> = dom.root_refs().iter().rev().copied().collect();
    while let Some(r) = stack.pop() {
        let Some(instance) = dom.get(r) else {
            continue;
        };
        let mut properties = instance.properties().clone();
        if crate::session::view::servers_own(instance) {
            properties.remove("Source");
        }
        out.push((
            r,
            instance.class().to_owned(),
            instance.name().to_owned(),
            dom.parent(r),
            properties,
        ));
        stack.extend(instance.children().iter().rev());
    }
    out
}

impl Session {
    /// The game's long texts (see [`Shelf`]), and what a guest may send.
    /// Call before the first [`Session::admit`].
    pub fn open_to_guests(&mut self, shelf: Shelf, limits: Limits) {
        self.guests.shelf = shelf;
        self.guests.limits = limits;
    }

    /// A player on another machine comes in: their number here, and the
    /// message their [`super::Guest`] starts from. The place follows with
    /// the next frame.
    pub fn admit(
        &mut self,
        name: &str,
        user_id: i64,
        template: Option<WeakDom>,
    ) -> Result<(GuestId, Vec<u8>), String> {
        if self.trace.is_some() {
            return Err("a run being recorded has no players from elsewhere".into());
        }
        let player = (self.server.join(name, user_id, template))
            .ok_or("the place has no Players service")?;
        let settings = Settings::read(&self.server.dom());
        let mut view = first_view(&self.server.dom(), player);
        if settings.is_some_and(|s| s.integrity != Integrity::Disabled) {
            let _ = view.set_property(player, "GameplayPaused", Variant::Bool(true));
        }
        let authority = self.server.authority_mode_server();
        self.server.set_server_authority(authority);
        let nodes = nodes(&view);
        let known = nodes.iter().map(|node| node.0).collect();
        let services = self.services.as_ref();
        let welcome = Welcome {
            player,
            name: name.to_owned(),
            frame: self.server.frame(),
            authority,
            place: services.map_or((0, 0), |s| (s.place_id, s.game_id)),
            shelf: self.guests.shelf.digest(),
            nodes,
        };
        let bytes = write_welcome(&welcome, &self.guests.shelf);
        let id = GuestId(self.guests.next);
        self.guests.next += 1;
        self.guests.all.push(Remote {
            id,
            player,
            name: name.to_owned(),
            view: View::away(player, settings),
            known,
            owned: FxHashSet::default(),
            inbox: Vec::new(),
            out: Vec::new(),
            poses: Outbox::default(),
            newest: FxHashMap::default(),
            last: FxHashMap::default(),
            hold: 0,
            inputs: Default::default(),
            predicts: Vec::new(),
            groups: CollisionGroups::default(),
            states: FxHashMap::default(),
            refreshed: 0,
            tidied: 0,
            paused: None,
            called: FxHashSet::default(),
            calling: 0,
            refused: Vec::new(),
            bytes: Budget::new(),
            messages: Budget::new(),
            calls: Budget::new(),
            loads: Budget::new(),
            meters: Default::default(),
        });
        Ok((id, bytes))
    }

    /// A message from guest `id`, for the next frame. One that breaks the
    /// rules drops the guest (see [`Session::take_dropped`]).
    pub fn hear(&mut self, id: GuestId, bytes: &[u8]) {
        let limits = self.guests.limits;
        let now = self.server.frame();
        let Some(guest) = self.guests.get(id) else {
            return;
        };
        // What it unpacks to, as it says itself: `read_word` holds it to it.
        let size = match bytes {
            [1, a, b, c, d, ..] => u32::from_le_bytes([*a, *b, *c, *d]) as usize,
            _ => bytes.len(),
        };
        let size = size.min(limits.message).max(bytes.len());
        if !guest.messages.spend(1.0, limits.messages)
            || !guest.bytes.spend(size as f64, limits.bytes)
        {
            self.drop_guest(id, Dropped::TooMuch);
            return;
        }
        match read_word(bytes, limits.message) {
            Ok(word) => {
                let physics = matches!(word, Word::Poses { .. });
                let meter = if physics { UP_PHYSICS } else { UP_DATA };
                guest.meters[meter].add(now, bytes.len());
                guest.inbox.push(word);
            }
            Err(_) => self.drop_guest(id, Dropped::BadMessage),
        }
    }

    /// What there is to send, in order for each guest.
    pub fn take_parcels(&mut self) -> Vec<(GuestId, Parcel)> {
        let mut out = Vec::new();
        for guest in &mut self.guests.all {
            out.extend(guest.out.drain(..).map(|parcel| (guest.id, parcel)));
        }
        out
    }

    /// Guest `id` is gone: `PlayerRemoving`, and the others see them go.
    pub fn guest_left(&mut self, id: GuestId) {
        let Some(at) = self.guests.all.iter().position(|g| g.id == id) else {
            return;
        };
        let guest = self.guests.all.remove(at);
        self.server.vm().set_player_ping(guest.player, None);
        self.server.remove_player(guest.player);
    }

    /// Guests the server let go since the last call, and why: they are out
    /// of the game, their connection is the caller's to close.
    pub fn take_dropped(&mut self) -> Vec<(GuestId, Dropped)> {
        std::mem::take(&mut self.guests.dropped)
    }

    fn drop_guest(&mut self, id: GuestId, why: Dropped) {
        self.guest_left(id);
        self.guests.dropped.push((id, why));
    }

    pub(in crate::session) fn kick_guest(&mut self, player: Ref, message: String) {
        let guest = self.guests.all.iter().find(|g| g.player == player);
        if let Some((id, name)) = guest.map(|g| (g.id, g.name.clone())) {
            self.kicked.push((name, message.clone()));
            self.drop_guest(id, Dropped::Kicked(message));
        }
    }

    /// The host lets guest `id` go itself, as a script's `Kick` would.
    pub fn turn_out(&mut self, id: GuestId, message: &str) {
        if self.guests.get(id).is_some() {
            self.drop_guest(id, Dropped::Kicked(message.to_owned()));
        }
    }

    /// Guest `id`'s round trip, in seconds, for `Player:GetNetworkPing()`.
    pub fn set_guest_ping(&mut self, id: GuestId, seconds: f64) {
        if let Some(player) = self.guests.get(id).map(|guest| guest.player) {
            self.server.vm().set_player_ping(player, Some(seconds));
        }
    }

    /// The guests in the game: number, `Player` and name.
    pub fn guests(&self) -> impl Iterator<Item = (GuestId, Ref, &str)> {
        (self.guests.all.iter()).map(|guest| (guest.id, guest.player, guest.name.as_str()))
    }

    /// What the guests sent reaches the server, before its frame.
    pub(in crate::session) fn guests_in(&mut self, now: u64) {
        let limits = self.guests.limits;
        let mut guests = std::mem::take(&mut self.guests.all);
        for guest in &mut guests {
            for word in std::mem::take(&mut guest.inbox) {
                self.guest_word(guest, word, now, &limits);
            }
            if self.server.server_authority() {
                let inputs = guest.inputs.take(now + 1).clone();
                self.server.apply_inputs(guest.player, &inputs);
            }
        }
        self.guests.all = guests;
    }

    fn guest_word(&mut self, guest: &mut Remote, word: Word, now: u64, limits: &Limits) {
        match word {
            Word::Packet(packet) => self.guest_packet(guest, packet, limits),
            Word::Poses { at, seen, poses } => self.guest_poses(guest, at, seen, poses),
            Word::Inputs(at, inputs, mut predicts) => {
                predicts.truncate(ASKS);
                predicts.retain(|r| guest.known.contains(r));
                guest.inputs.arrive(at, inputs, now);
                guest.predicts = predicts;
            }
            Word::Frame(said) => self.guest_frame(guest, *said, now, limits),
        }
    }

    fn guest_frame(&mut self, guest: &mut Remote, said: Said, now: u64, limits: &Limits) {
        for packet in said.packets {
            self.guest_packet(guest, packet, limits);
        }
        self.guest_poses(guest, said.frame, said.seen, said.settled);
        for (humanoid, state) in said.states {
            if checks::drives(&self.server, &guest.owned, humanoid) {
                self.server.set_humanoid_state(humanoid, state);
            }
        }
        for op in said.tracks {
            let load = matches!(op, TrackOp::Load { .. });
            let (known, owned) = (&guest.known, &guest.owned);
            if checks::track(&self.server, known, owned, guest.player, &op)
                && (!load || guest.loads.spend(1.0, LOADS))
            {
                self.server.mirror_track(Some(guest.player), op);
            }
        }
        for op in said.tools {
            // Checked one by one: the last may have moved the tool.
            let (known, owned) = (&guest.known, &guest.owned);
            if checks::tool(&self.server, known, owned, guest.player, &op) {
                self.server.apply_tool_ops(guest.player, vec![op]);
            }
        }
        let asked: Vec<Ref> = (said.overruled.into_iter().take(ASKS))
            .filter(|r| guest.known.contains(r) && !guest.owned.contains(r))
            .collect();
        guest.poses.note(now, self.server.poses(&asked));
    }

    fn guest_packet(&mut self, guest: &mut Remote, packet: Packet, limits: &Limits) {
        let Some(packet) = checks::packet(&self.server, &guest.known, packet) else {
            return;
        };
        match &packet {
            // Only an answer to what it was asked.
            Packet::Reply { id, .. } => {
                if !guest.called.remove(id) {
                    return;
                }
            }
            Packet::Invoke { id, .. } => {
                if guest.calling >= WAITING || !guest.calls.spend(1.0, limits.calls) {
                    guest.refused.push(*id);
                    return;
                }
                guest.calling += 1;
            }
            _ => {
                if !guest.calls.spend(1.0, limits.calls) {
                    return;
                }
            }
        }
        note_in(&mut self.traffic, &mut self.remote_args, &packet);
        self.server.receive(Some(guest.player), packet);
    }

    /// Where a guest's own parts are, by itself.
    fn guest_poses(&mut self, guest: &mut Remote, at: u64, seen: u64, poses: Vec<Placed>) {
        if poses.is_empty() || seen < guest.hold {
            return;
        }
        let owned = self.server.ownership_mut().owned_by(guest.player);
        let poses: Vec<Placed> = fresh(&mut guest.newest, at, poses)
            .into_iter()
            .filter(|placed| owned.contains(&placed.part))
            .collect();
        for placed in &poses {
            let p = placed.cframe.position;
            guest.last.insert(placed.part, [p.x, p.y, p.z]);
        }
        self.server.place_parts(&poses);
        self.relayed.extend(poses);
    }

    /// The server's frame goes out to every guest.
    pub(in crate::session) fn guests_out(&mut self, sent: &Sent) {
        let mut guests = std::mem::take(&mut self.guests.all);
        let players: Vec<Ref> = guests.iter().map(|guest| guest.player).collect();
        for guest in &mut guests {
            guest.send(&self.server, sent, &players, &self.guests.shelf);
        }
        self.guests.all = guests;
    }
}

impl Remote {
    fn send(&mut self, server: &Simulation, sent: &Sent, guests: &[Ref], shelf: &Shelf) {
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
