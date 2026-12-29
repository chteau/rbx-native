//! A guest's session and its connection to the host.

use rbx_sim::{Guest, GuestSetup, Shelf};

use crate::{Joined, Peer, Reason, Traffic};

pub struct Seat {
    guest: Guest,
    peer: Peer,
    over: Option<Reason>,
}

impl Seat {
    /// Sits down with what [`crate::Joining`] brought. `shelf` is from this
    /// machine's own copy of the place, before it ran.
    pub fn enter(joined: Joined, shelf: Shelf, setup: GuestSetup) -> Result<Seat, Reason> {
        match Guest::enter(&joined.welcome, shelf, setup) {
            Ok(guest) => Ok(Seat {
                guest,
                peer: joined.peer,
                over: None,
            }),
            Err(_) => {
                joined.peer.close(Reason::BadMessage);
                Err(Reason::BadMessage)
            }
        }
    }

    /// One step of the simulation, and of the connection. `Err` once it's
    /// over; the world stays as it was then.
    pub fn step(&mut self) -> Result<(), Reason> {
        if let Some(over) = &self.over {
            return Err(over.clone());
        }
        while let Some(message) = self.peer.receive() {
            if self.guest.hear(&message).is_err() {
                return self.end(Reason::BadMessage);
            }
        }
        // Everything that came before the goodbye was heard first.
        if let Some(reason) = self.peer.over() {
            return self.end(reason);
        }
        self.guest.set_ping(self.peer.ping());
        self.guest.step();
        for parcel in self.guest.take_parcels() {
            self.peer.send(parcel);
        }
        match self.guest.take_kicked() {
            Some(message) => self.end(Reason::Kicked(message)),
            None => Ok(()),
        }
    }

    /// One step of the game by itself, once the connection is over and until
    /// there is something else to play: its menu still works.
    pub fn idle(&mut self) {
        self.guest.step();
        self.guest.take_parcels();
    }

    fn end(&mut self, reason: Reason) -> Result<(), Reason> {
        self.peer.close(match &reason {
            // Its own script's `Kick`: to the host, a player who left.
            Reason::Kicked(_) => Reason::Left,
            reason => reason.clone(),
        });
        self.over = Some(reason.clone());
        Err(reason)
    }

    pub fn leave(&mut self) {
        let _ = self.end(Reason::Left);
    }

    pub fn guest(&self) -> &Guest {
        &self.guest
    }

    pub fn guest_mut(&mut self) -> &mut Guest {
        &mut self.guest
    }

    /// The round trip to the host, in seconds.
    pub fn ping(&self) -> f64 {
        self.peer.ping()
    }

    pub fn traffic(&self) -> Traffic {
        self.peer.traffic()
    }
}
