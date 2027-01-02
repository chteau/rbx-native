//! The server's end of its guests: what each was sent and what it may send.

mod send;

use std::time::Instant;

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_lua::server::{Arg, CollisionGroups, Packet, StreamRequest};
use rustc_hash::{FxHashMap, FxHashSet};

use super::checks;
use super::message::{read_word, write_news, write_welcome, News, Said, Welcome, Word};
use super::poses::Outbox;
use super::shelf::Shelf;
use super::{GuestDropped, GuestId, Limits, Parcel};
use crate::animation::TrackOp;
use crate::humanoid::State;
use crate::link::Meter;
use crate::session::view::View;
use crate::session::{first_view, fresh, note_in, Node, Op, Session, SERVER, UP_DATA, UP_PHYSICS};
use crate::sim::Placed;
use crate::streaming::{Integrity, Settings};

/// Calls to a `RemoteFunction` a guest may have waiting for an answer.
const WAITING: usize = 256;
/// Animations a guest may load a second: each stays loaded.
const LOADS: f64 = 60.0;
/// Seconds' worth of a budget that may come at once.
const BURST: f64 = 4.0;
/// Instances a guest may say it predicts, and poses it may ask back.
const ASKS: usize = 4096;
/// What a guest may say about its purchases before anybody looks: a receipt
/// is a few KB, and there are few of them.
const SHOP: usize = 64;
const SHOP_TEXT: usize = 64 << 10;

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
    /// The server frame its place went with.
    placed: Option<u64>,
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
    shop: Vec<String>,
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
    dropped: Vec<(GuestId, GuestDropped)>,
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

    pub(in crate::session) fn take_shop(&mut self) -> Vec<(GuestId, String)> {
        let mut said = Vec::new();
        for guest in &mut self.all {
            said.extend(guest.shop.drain(..).map(|text| (guest.id, text)));
        }
        said
    }

    pub(in crate::session) fn tell_shop(&mut self, id: GuestId, text: String) {
        if let Some(at) = self.all.iter().position(|guest| guest.id == id) {
            let bytes = write_news(&News::Shop(text), &self.shelf);
            self.all[at].out.push(Parcel {
                reliable: true,
                bytes,
            });
        }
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
        let template = template.or_else(|| self.character.clone());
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
        let arrival = services.and_then(|s| s.arrivals.get(&user_id));
        let welcome = Welcome {
            player,
            name: name.to_owned(),
            frame: self.server.frame(),
            authority,
            place: services.map_or((0, 0), |s| (s.place_id, s.game_id)),
            shelf: self.guests.shelf.digest(),
            arrival: arrival.map(|a| (a.source_place, a.data.clone())),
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
            placed: None,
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
            shop: Vec::new(),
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
            self.drop_guest(id, GuestDropped::TooMuch);
            return;
        }
        match read_word(bytes, limits.message) {
            Ok(word) => {
                let physics = matches!(word, Word::Poses { .. });
                let meter = if physics { UP_PHYSICS } else { UP_DATA };
                guest.meters[meter].add(now, bytes.len());
                guest.inbox.push(word);
            }
            Err(_) => self.drop_guest(id, GuestDropped::BadMessage),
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
    pub fn take_dropped(&mut self) -> Vec<(GuestId, GuestDropped)> {
        std::mem::take(&mut self.guests.dropped)
    }

    fn drop_guest(&mut self, id: GuestId, why: GuestDropped) {
        self.guest_left(id);
        self.guests.dropped.push((id, why));
    }

    pub(in crate::session) fn kick_guest(&mut self, player: Ref, message: String) {
        let guest = self.guests.all.iter().find(|g| g.player == player);
        if let Some((id, name)) = guest.map(|g| (g.id, g.name.clone())) {
            self.kicked.push((name, message.clone()));
            self.drop_guest(id, GuestDropped::Kicked(message));
        }
    }

    /// The host lets guest `id` go itself, as a script's `Kick` would.
    pub fn turn_out(&mut self, id: GuestId, message: &str) {
        if self.guests.get(id).is_some() {
            self.drop_guest(id, GuestDropped::Kicked(message.to_owned()));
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
            Word::Shop(text) => {
                if guest.shop.len() < SHOP && text.len() <= SHOP_TEXT {
                    guest.shop.push(text);
                }
            }
        }
    }

    fn guest_frame(&mut self, guest: &mut Remote, said: Said, now: u64, limits: &Limits) {
        if guest.placed.is_some_and(|frame| said.seen >= frame) {
            self.server.heard_loaded(guest.player);
        }
        for packet in said.packets {
            self.guest_packet(guest, packet, limits);
        }
        self.guest_poses(guest, said.frame, said.seen, said.settled);
        if let Some((seat, controls)) = said.drive {
            // Only for who sits in it, which the server knows.
            self.server.drive_seat(guest.player, seat, controls);
        }
        // Its own character too on an anchored seat, which nobody simulates.
        let own = self.server.humanoid_of(guest.player);
        for (humanoid, state) in said.states {
            if own == Some(humanoid) || checks::drives(&self.server, &guest.owned, humanoid) {
                (self.server).set_humanoid_state(humanoid, state, Some(guest.player));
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
