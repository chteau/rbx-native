//! A session and the players connected to it: one place with people in it.

use rbx_sim::{GuestDropped, GuestId, Limits, Session, Shelf};

use crate::{Arrival, Listing, Peer, Reason, Traffic};

/// How often each player's round trip is looked at, in steps.
const PING: u32 = 30;

pub struct RoomPlayer {
    pub id: GuestId,
    pub name: String,
    pub user_id: i64,
    peer: Peer,
}

impl RoomPlayer {
    /// The round trip, in seconds.
    pub fn ping(&self) -> f64 {
        self.peer.ping()
    }

    pub fn traffic(&self) -> Traffic {
        self.peer.traffic()
    }
}

/// The players of one session. Call [`Room::before`] and [`Room::after`]
/// around every `Session::step`.
pub struct Room {
    players: Vec<RoomPlayer>,
    /// Of everybody, the ones on this machine too.
    seats: usize,
    /// Taken by players on this machine.
    here: usize,
    steps: u32,
}

impl Room {
    /// Opens `session` to players. `shelf` is from its place, before it
    /// ran; `here` counts the players already in it.
    pub fn open(session: &mut Session, shelf: Shelf, seats: usize, here: usize) -> Room {
        session.open_to_guests(shelf, Limits::default());
        Room {
            players: Vec::new(),
            seats,
            here,
            steps: 0,
        }
    }

    pub fn full(&self) -> bool {
        self.players.len() + self.here >= self.seats
    }

    pub fn players(&self) -> &[RoomPlayer] {
        &self.players
    }

    pub fn listing(&self, name: &str) -> Listing {
        let count = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
        Listing {
            name: name.to_owned(),
            players: count(self.players.len() + self.here),
            seats: count(self.seats),
        }
    }

    /// Lets `arrival` in, if there's a seat.
    pub fn arrive(&mut self, session: &mut Session, arrival: Arrival) {
        // The same player from another window: the old one goes first, so
        // what it saves is there for the new one.
        if let Some(at) = self
            .players
            .iter()
            .position(|p| p.user_id == arrival.user_id)
        {
            let before = self.players.remove(at);
            session.guest_left(before.id);
            before.peer.close(Reason::Elsewhere);
        }
        if self.full() {
            return arrival.refuse(Reason::Full);
        }
        match session.admit(&arrival.name, arrival.user_id, None) {
            Ok((id, welcome)) => {
                arrival.peer.send(rbx_sim::Parcel {
                    reliable: true,
                    bytes: welcome,
                });
                self.players.push(RoomPlayer {
                    id,
                    name: arrival.name,
                    user_id: arrival.user_id,
                    peer: arrival.peer,
                });
            }
            Err(_) => arrival.refuse(Reason::NoRoom),
        }
    }

    /// Hands the session what came since the last step. The players who
    /// left, and why.
    pub fn before(&mut self, session: &mut Session) -> Vec<(RoomPlayer, Reason)> {
        self.steps = self.steps.wrapping_add(1);
        let measure = self.steps.is_multiple_of(PING);
        let mut left = Vec::new();
        let mut at = 0;
        while let Some(player) = self.players.get_mut(at) {
            while let Some(message) = player.peer.receive() {
                session.hear(player.id, &message);
            }
            if measure {
                session.set_guest_ping(player.id, player.peer.ping());
            }
            match player.peer.over() {
                Some(reason) => {
                    let player = self.players.remove(at);
                    session.guest_left(player.id);
                    left.push((player, reason));
                }
                None => at += 1,
            }
        }
        left
    }

    /// Sends what the step made. The players the session let go, and why.
    pub fn after(&mut self, session: &mut Session) -> Vec<(RoomPlayer, Reason)> {
        // In the order they came: a guest's parcels are together.
        let mut at = 0;
        for (id, parcel) in session.take_parcels() {
            if self.players.get(at).is_none_or(|p| p.id != id) {
                let Some(found) = self.players.iter().position(|p| p.id == id) else {
                    continue;
                };
                at = found;
            }
            self.players[at].peer.send(parcel);
        }
        let mut gone = Vec::new();
        for (id, why) in session.take_dropped() {
            let Some(at) = self.players.iter().position(|p| p.id == id) else {
                continue;
            };
            let reason = match why {
                GuestDropped::Kicked(message) => Reason::Kicked(message),
                GuestDropped::BadMessage => Reason::BadMessage,
                GuestDropped::TooMuch => Reason::TooMuch,
            };
            let player = self.players.remove(at);
            player.peer.close(reason.clone());
            gone.push((player, reason));
        }
        gone
    }

    /// Sends player `id` off with `reason`: [`Reason::Moved`] to another
    /// room, [`Reason::Banned`].
    pub fn send_off(&mut self, session: &mut Session, id: GuestId, reason: Reason) {
        if let Some(at) = self.players.iter().position(|p| p.id == id) {
            let player = self.players.remove(at);
            session.guest_left(id);
            player.peer.close(reason);
        }
    }

    /// Everybody out. The session's own `shutdown` comes first, so
    /// `PlayerRemoving` and `BindToClose` still see them.
    pub fn close(self, reason: Reason) {
        for player in self.players {
            player.peer.close(reason.clone());
        }
    }
}
