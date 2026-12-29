//! Who goes to which room, and which rooms there are.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rbx_lua::server as lua;
use rbx_multiplayer::{Arrival, Identity, Listing, Reason};

use crate::room::{self, Event, Handle, Order, Setup, What};

/// How long a room stays open with nobody in it.
const EMPTY: Duration = Duration::from_secs(60);
/// How long a teleported player has to come back through the door.
const MOVING: Duration = Duration::from_secs(60);

pub struct Hall {
    setup: Arc<Setup>,
    most: usize,
    banned: HashSet<i64>,
    rooms: Vec<Open>,
    moving: HashMap<i64, Moving>,
    events: Receiver<Event>,
    tell: Sender<Event>,
    next: u32,
}

struct Open {
    number: u32,
    /// A reserved room's name; nobody is sent there who wasn't teleported.
    private: Option<String>,
    handle: Handle,
    players: HashSet<i64>,
    empty: Instant,
    /// Told to stop: its scripts are saving, nobody else goes in.
    closing: bool,
}

struct Moving {
    from: u32,
    to: Option<String>,
    arrival: lua::Arrival,
    since: Instant,
}

/// The room a player is meant for.
#[derive(Debug, PartialEq, Eq)]
enum Pick {
    Room(u32),
    New(Option<String>),
    Refuse(Reason),
}

impl Hall {
    pub fn new(setup: Arc<Setup>, most: usize, banned: &[i64]) -> Hall {
        let (tell, events) = mpsc::channel();
        Hall {
            setup,
            most,
            banned: banned.iter().copied().collect(),
            rooms: Vec::new(),
            moving: HashMap::new(),
            events,
            tell,
            next: 1,
        }
    }

    /// Opens a room, and gives its number.
    pub fn open(&mut self, private: Option<String>) -> Result<u32, String> {
        let number = self.next;
        self.next += 1;
        let job = job();
        let handle = room::open(
            Arc::clone(&self.setup),
            number,
            job,
            private.clone(),
            self.tell.clone(),
        )
        .map_err(|why| format!("no thread for another room: {why}"))?;
        self.rooms.push(Open {
            number,
            private,
            handle,
            players: HashSet::new(),
            empty: Instant::now(),
            closing: false,
        });
        Ok(number)
    }

    pub fn arrive(&mut self, mut player: Arrival) {
        // Their account decides who they are. A ban is of the player and of
        // the device alike: logging in or out is no way around it.
        match self.setup.people.who(&player.key(), player.device()) {
            Ok(user) => player.user_id = user,
            Err(_) => return player.refuse(Reason::NoRoom),
        }
        let user = player.user_id;
        if [user, player.device()]
            .iter()
            .any(|id| self.banned.contains(id))
        {
            return player.refuse(Reason::Banned);
        }
        // A teleport's own way out is behind them by now, or right here.
        self.listen();
        let moved = self.moving.remove(&user);
        let number = match self.pick(user, &player.room, moved.as_ref()) {
            Pick::Room(number) => number,
            Pick::New(private) => match self.open(private) {
                Ok(number) => number,
                Err(why) => {
                    self.setup.log.say("server", &why);
                    return player.refuse(Reason::NoRoom);
                }
            },
            Pick::Refuse(why) => return player.refuse(why),
        };
        for room in &mut self.rooms {
            // In another room from another window: out of there first.
            if room.number != number && room.players.remove(&user) {
                let _ = room.handle.orders.send(Order::Out(user));
            }
        }
        if let Some(room) = self.rooms.iter_mut().find(|r| r.number == number) {
            room.players.insert(user);
            let arrival = moved.map(|moved| moved.arrival);
            let _ = room.handle.orders.send(Order::Arrive(player, arrival));
        }
    }

    fn pick(&self, user: i64, asked: &str, moved: Option<&Moving>) -> Pick {
        let seats = self.setup.seats;
        let fits = |room: &&Open| {
            let there = room.players.contains(&user);
            !room.closing && (there || room.players.len() < seats)
        };
        let new = |private: Option<String>| match self.rooms.len() < self.most {
            true => Pick::New(private),
            false => Pick::Refuse(Reason::Full),
        };
        if let Some(name) = moved.and_then(|moved| moved.to.as_ref()) {
            let reserved = |r: &&Open| !r.closing && r.private.as_ref() == Some(name);
            return match self.rooms.iter().find(reserved) {
                Some(room) if fits(&room) => Pick::Room(room.number),
                Some(_) => Pick::Refuse(Reason::Full),
                None => new(Some(name.clone())),
            };
        }
        let public = || {
            self.rooms
                .iter()
                .filter(|r| r.private.is_none())
                .filter(fits)
        };
        let asked = asked.parse::<u32>().ok();
        if let Some(room) = public().find(|r| asked == Some(r.number)) {
            return Pick::Room(room.number);
        }
        // The fullest, so friends of friends end up together, but not the
        // one a script just sent them out of.
        let from = moved.map(|moved| moved.from);
        let others = public().filter(|r| Some(r.number) != from);
        if let Some(room) = others.max_by_key(|r| (r.players.len(), std::cmp::Reverse(r.number))) {
            return Pick::Room(room.number);
        }
        match (new(None), public().next()) {
            (Pick::Refuse(_), Some(back)) => Pick::Room(back.number),
            (pick, _) => pick,
        }
    }

    /// Takes in what the rooms said, and closes the ones nobody needs.
    pub fn tend(&mut self) {
        self.listen();
        self.moving
            .retain(|_, moved| moved.since.elapsed() < MOVING);
        // One stays open, for whoever comes next not to wait.
        let first = self.rooms.iter().find(|r| r.private.is_none());
        let first = first.map(|r| r.number);
        for room in &mut self.rooms {
            let idle = room.players.is_empty() && room.empty.elapsed() > EMPTY;
            if idle && !room.closing && Some(room.number) != first {
                room.closing = true;
                let _ = room.handle.orders.send(Order::Stop);
            }
        }
    }

    fn listen(&mut self) {
        while let Ok(Event { room, what }) = self.events.try_recv() {
            let Some(at) = self.rooms.iter().position(|r| r.number == room) else {
                continue;
            };
            match what {
                What::Left(user) => {
                    let room = &mut self.rooms[at];
                    room.players.remove(&user);
                    room.empty = Instant::now();
                }
                What::Moving { user, to, arrival } => {
                    let moving = Moving {
                        from: room,
                        to,
                        arrival,
                        since: Instant::now(),
                    };
                    self.moving.insert(user, moving);
                }
                What::Closed => {
                    let mut room = self.rooms.swap_remove(at);
                    if let Some(thread) = room.handle.thread.take() {
                        let _ = thread.join();
                    }
                }
            }
        }
    }

    pub fn rooms(&self) -> usize {
        self.rooms.len()
    }

    pub fn listing(&self, name: &str) -> Listing {
        let players = self.rooms.iter().map(|r| r.players.len()).sum::<usize>();
        let count = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
        Listing {
            name: name.to_owned(),
            players: count(players),
            seats: count(self.setup.seats * self.most),
        }
    }

    /// Closes every room, once their scripts have saved.
    pub fn close(&mut self) {
        for room in &self.rooms {
            let _ = room.handle.orders.send(Order::Stop);
        }
        for mut room in self.rooms.drain(..) {
            if let Some(thread) = room.handle.thread.take() {
                let _ = thread.join();
            }
        }
    }
}

/// A `game.JobId`: random, in the shape scripts expect.
fn job() -> String {
    // Part of a key made for nothing else is as random as it gets.
    let random: Vec<char> = Identity::fleeting().key().chars().take(32).collect();
    let part = |from: usize, to: usize| random[from..to].iter().collect::<String>();
    let parts = [(0, 8), (8, 12), (12, 16), (16, 20), (20, 32)];
    parts.map(|(from, to)| part(from, to)).join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hall(most: usize, rooms: &[(u32, Option<&str>, usize)]) -> Hall {
        let dir = tempfile::tempdir().unwrap();
        let setup = Setup {
            place: Vec::new(),
            seats: 3,
            services: Default::default(),
            own: Default::default(),
            people: Default::default(),
            shop: None,
            log: Arc::new(crate::log::Log::open(dir.path()).unwrap()),
        };
        let mut hall = Hall::new(Arc::new(setup), most, &[]);
        for &(number, private, players) in rooms {
            let (orders, _) = mpsc::channel();
            hall.rooms.push(Open {
                number,
                private: private.map(str::to_owned),
                handle: Handle {
                    orders,
                    thread: None,
                },
                players: (0..players as i64)
                    .map(|n| i64::from(number) * 100 + n)
                    .collect(),
                empty: Instant::now(),
                closing: false,
            });
        }
        hall
    }

    fn moved(from: u32, to: Option<&str>) -> Moving {
        Moving {
            from,
            to: to.map(str::to_owned),
            arrival: Default::default(),
            since: Instant::now(),
        }
    }

    #[test]
    fn players_gather_in_the_fullest_room_there_is_space_in() {
        let two = hall(3, &[(1, None, 1), (2, None, 2), (3, None, 3)]);
        assert_eq!(two.pick(7, "", None), Pick::Room(2));
        assert_eq!(two.pick(7, "1", None), Pick::Room(1), "a friend's room");
        assert_eq!(two.pick(7, "3", None), Pick::Room(2), "that one's full");
        let full = [(1, None, 3)];
        assert_eq!(hall(2, &full).pick(7, "", None), Pick::New(None));
        assert_eq!(hall(1, &full).pick(7, "", None), Pick::Refuse(Reason::Full));
        // Back from another window: their own seat doesn't count.
        assert_eq!(hall(1, &full).pick(100, "", None), Pick::Room(1));
    }

    #[test]
    fn teleports_go_to_another_room_and_reserved_ones_are_by_teleport_only() {
        let four = hall(4, &[(1, None, 2), (2, Some("vault"), 1)]);
        assert_eq!(four.pick(7, "", Some(&moved(1, None))), Pick::New(None));
        assert_eq!(
            four.pick(7, "", Some(&moved(1, Some("vault")))),
            Pick::Room(2)
        );
        assert_eq!(
            four.pick(7, "", Some(&moved(1, Some("cave")))),
            Pick::New(Some("cave".into()))
        );
        assert_eq!(four.pick(7, "2", None), Pick::Room(1), "not by asking");
        // Nowhere else to go: back where they were beats being left outside.
        let one = hall(1, &[(1, None, 2)]);
        assert_eq!(one.pick(7, "", Some(&moved(1, None))), Pick::Room(1));
    }

    #[test]
    fn a_job_id_looks_like_one() {
        let id = job();
        let parts: Vec<usize> = id.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12]);
        assert_ne!(id, job());
    }
}
