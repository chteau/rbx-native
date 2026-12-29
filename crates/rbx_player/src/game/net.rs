//! What goes on between the player's game and others: opening it to friends,
//! going to someone else's, and coming back. One [`Net::step`] is one step of
//! the world, whoever's it is; connecting happens beside it.

mod look;

use std::path::Path;
use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use rbx_multiplayer::{join, Host, HostSetup, Identity, Joining, Pass, Reason, Room, Seat, Ticket};
use rbx_sim::own::Together as Ask;
use rbx_sim::Shelf;
use serde_json::{json, Value};

use super::world::{Home, World};
use crate::profile::Profile;
use crate::together::{Mode, Together};
use look::Look;

/// Steps between two looks at how things stand.
const TELL: u32 = 15;
/// For a goodbye to get out before the program is gone.
const GOODBYE: Duration = Duration::from_millis(200);

/// This machine's own game, open to others or not.
enum Door {
    Shut,
    Opening(mpsc::Receiver<Result<Host, Reason>>),
    Open(Box<(Host, Room)>),
}

/// Someone else's game.
#[derive(Clone)]
struct There {
    ticket: Ticket,
    /// What it is called, when that is known.
    name: Option<String>,
}

/// On the way to one. The player stays where they are until its world is
/// there to stand in.
struct Going {
    to: There,
    moved: bool,
    way: Way,
}

enum Way {
    Asking(Joining),
    Loading(Box<Seat>),
}

pub(super) struct Net {
    together: Together,
    shelf: Shelf,
    identity: Identity,
    profile: Profile,
    door: Door,
    going: Option<Going>,
    /// Whose game the player is in.
    at: Option<There>,
    /// That game is over for them, and what comes next isn't there yet.
    over: bool,
    /// The player wants out of what they're in.
    leaving: bool,
    /// Players to send away.
    out: Vec<(i64, Reason)>,
    look: Look,
    /// Something to tell the player, once, and how many there were.
    notice: Option<String>,
    notices: u32,
    told: Value,
    steps: u32,
}

impl Net {
    /// `folder` is where the player's key and name are kept, `shelf` from
    /// the game's place. Puts who the player is in `home`.
    pub fn new(together: Together, folder: Option<&Path>, shelf: Shelf, home: &mut Home) -> Net {
        let kept = folder.map(Identity::kept);
        let identity = match kept {
            Some(Ok(identity)) => identity,
            Some(Err(why)) => {
                eprintln!("your player key can't be read, so you're somebody new: {why}");
                Identity::fleeting()
            }
            None => Identity::fleeting(),
        };
        let profile = Profile::read(folder, identity.user_id());
        home.name.clone_from(&profile.name);
        home.user_id = identity.user_id();
        Net {
            together,
            shelf,
            identity,
            profile,
            door: Door::Shut,
            going: None,
            at: None,
            over: false,
            leaving: false,
            out: Vec::new(),
            look: Look::default(),
            notice: None,
            notices: 0,
            told: Value::Null,
            steps: 0,
        }
    }

    pub fn mode(&self) -> Mode {
        self.together.mode
    }

    /// Where a player who said nothing goes.
    pub fn first(&self) -> Option<Ask> {
        let server = self.together.servers.first();
        let server = server.filter(|_| self.together.mode == Mode::Server)?;
        Some(Ask::Join(server.ticket.to_string()))
    }

    /// Does what the player, or a script of the game, asked for.
    pub fn asked(&mut self, ask: Ask, home: &mut Home) {
        match ask {
            Ask::Host => self.open(),
            Ask::Join(code) => match code.parse::<Ticket>() {
                Ok(ticket) if ticket.host() == self.identity.key() => {
                    self.say("That\u{2019}s the invite to your own game. Send it to a friend");
                }
                Ok(ticket) => {
                    let name = self.look.name_of(&self.together, &ticket);
                    self.go(There { ticket, name }, None);
                }
                Err(reason) => self.say(&reason.to_string()),
            },
            Ask::Leave => {
                if self.going.take().is_none() {
                    self.leaving = true;
                }
            }
            Ask::Look => self.look.on(),
            Ask::Name(name) => {
                self.profile.rename(&name);
                home.name.clone_from(&self.profile.name);
            }
            Ask::Block { user, name, on } => {
                self.profile.block(user, &name, on);
                if on {
                    self.out.push((user, Reason::Banned));
                }
            }
            Ask::Remove(user) => {
                let why = "The host sent you away".to_owned();
                self.out.push((user, Reason::Kicked(why)));
            }
        }
    }

    fn say(&mut self, text: &str) {
        self.notices += 1;
        self.notice = Some(text.to_owned());
    }

    fn open(&mut self) {
        let shut = matches!(self.door, Door::Shut);
        if self.together.mode != Mode::Friends || !shut || self.at.is_some() {
            return;
        }
        let setup = HostSetup {
            identity: self.identity.clone(),
            relay: self.together.relay(),
            port: 0,
            game: self.together.game(),
            lan: true,
            // Friends may well all be in one house.
            per_address: self.together.seats.into(),
            names: Vec::new(),
        };
        let (tell, opened) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("opening".into())
            .spawn(move || {
                // Nobody waits for it any more: it closes again.
                let _ = tell.send(Host::open(setup));
            });
        match spawned {
            Ok(_) => self.door = Door::Opening(opened),
            Err(_) => self.say(&Reason::NoNetwork.to_string()),
        }
    }

    /// Sets off for `to`; `room` when the server itself sent the player on.
    fn go(&mut self, to: There, room: Option<String>) {
        let moved = room.is_some();
        let pass = Pass {
            game: self.together.game(),
            name: self.profile.name.clone(),
            room: room.unwrap_or_default(),
        };
        let relay = self.together.relay();
        let joining = join(self.identity.clone(), relay, to.ticket.clone(), pass);
        self.going = Some(Going {
            to,
            moved,
            way: Way::Asking(joining),
        });
    }

    /// One step of `world`, and the world that replaces it, if one does.
    /// The old one is shut down by then.
    pub fn step(&mut self, world: &mut World, home: &mut Home) -> Result<Option<World>, String> {
        self.steps = self.steps.wrapping_add(1);
        if let Some(there) = self.arrived(home) {
            self.shut(world);
            world.shutdown();
            self.at = Some(there.0);
            (self.over, self.leaving) = (false, false);
            return Ok(Some(World::There(there.1)));
        }
        match world {
            World::Here(_) => {
                if std::mem::take(&mut self.leaving) {
                    self.shut(world);
                }
                self.host(world);
            }
            World::There(seat) if self.over => seat.idle(),
            World::There(seat) => {
                if self.leaving {
                    seat.leave();
                }
                if let Err(reason) = seat.step() {
                    self.over = true;
                    match (reason, self.at.clone()) {
                        (Reason::Left, _) => {}
                        (Reason::Moved(room), Some(at)) => self.go(at, Some(room)),
                        (reason, _) => self.say(&reason.to_string()),
                    }
                }
            }
        }
        if self.over && self.going.is_none() {
            (self.over, self.leaving, self.at) = (false, false, None);
            world.shutdown();
            return home.again().map(Some);
        }
        Ok(None)
    }

    /// Goes on with the way to another game: its world, once it can be
    /// stood in.
    fn arrived(&mut self, home: &Home) -> Option<(There, Box<Seat>)> {
        let going = self.going.as_mut()?;
        let problem = match &mut going.way {
            Way::Asking(joining) => {
                let joined = joining.poll()?;
                let entered =
                    joined.and_then(|joined| Seat::enter(joined, self.shelf.clone(), home.guest()));
                match entered {
                    Ok(mut seat) => {
                        home.stay.apply(|action| seat.guest_mut().act(action));
                        going.way = Way::Loading(Box::new(seat));
                        return None;
                    }
                    Err(reason) => reason,
                }
            }
            Way::Loading(seat) => match seat.step() {
                Ok(()) if !seat.guest().loaded() => {
                    // Not to be heard all at once when the player is there.
                    seat.guest_mut().sim_mut().take_audio();
                    return None;
                }
                Ok(()) => {
                    let going = self.going.take()?;
                    let Way::Loading(seat) = going.way else {
                        return None;
                    };
                    return Some((going.to, seat));
                }
                Err(Reason::Moved(room)) => {
                    let to = going.to.clone();
                    self.go(to, Some(room));
                    return None;
                }
                Err(reason) => reason,
            },
        };
        self.going = None;
        self.say(&problem.to_string());
        None
    }

    /// One step of our own world, with whoever else is in it.
    fn host(&mut self, world: &mut World) {
        let World::Here(session) = world else {
            return;
        };
        let mut problem = None;
        if let Door::Opening(opened) = &self.door {
            match opened.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(Ok(host)) => {
                    let seats = self.together.seats.into();
                    // One of them is the player's here.
                    let room = Room::open(session, self.shelf.clone(), seats, 1);
                    self.door = Door::Open(Box::new((host, room)));
                }
                Ok(Err(reason)) => problem = Some(reason),
                Err(TryRecvError::Disconnected) => problem = Some(Reason::NoNetwork),
            }
        }
        if let Some(reason) = problem {
            self.door = Door::Shut;
            self.say(&reason.to_string());
        }
        let Door::Open(open) = &mut self.door else {
            self.out.clear();
            session.step();
            return;
        };
        let (host, room) = open.as_mut();
        for (user, reason) in self.out.drain(..) {
            let found = room.players().iter().find(|p| p.user_id == user);
            if let Some(id) = found.map(|player| player.id) {
                room.send_off(session, id, reason);
            }
        }
        while let Some(arrival) = host.arrival() {
            match self.profile.blocks(arrival.user_id) {
                true => arrival.refuse(Reason::Banned),
                false => room.arrive(session, arrival),
            }
        }
        room.before(session);
        session.step();
        room.after(session);
        if self.steps.is_multiple_of(TELL) {
            host.list(room.listing(&self.profile.name));
        }
    }

    /// Closes our own game to others.
    fn shut(&mut self, world: &mut World) {
        let door = std::mem::replace(&mut self.door, Door::Shut);
        if let (Door::Open(open), World::Here(session)) = (door, world) {
            let (host, mut room) = *open;
            let players: Vec<_> = room.players().iter().map(|player| player.id).collect();
            for id in players {
                room.send_off(session, id, Reason::HostLeft);
            }
            // It waits until everybody was told.
            std::thread::spawn(move || host.close());
        }
    }

    /// The end of the program: everybody is told before it is gone. `world`
    /// was shut down.
    pub fn end(self, world: &World) {
        match self.door {
            Door::Open(open) => {
                let (host, room) = *open;
                room.close(Reason::HostLeft);
                host.close();
            }
            _ if matches!(world, World::There(_)) && !self.over => std::thread::sleep(GOODBYE),
            _ => {}
        }
    }

    /// A new world's interface knows nothing yet.
    pub fn tell_again(&mut self) {
        self.told = Value::Null;
        self.steps = 0;
    }

    /// Tells `world`'s interface how things stand, when that changed.
    pub fn tell(&mut self, world: &mut World) -> Option<Value> {
        if !self.steps.is_multiple_of(TELL) {
            return None;
        }
        let free = self.at.is_none() && matches!(self.door, Door::Shut) && self.going.is_none();
        self.look.turn(&self.together, free);
        let now = self.status(world, free);
        if now == self.told {
            return None;
        }
        world.sim_mut()?.set_together(now.clone());
        self.told = now.clone();
        self.notice = None;
        Some(now)
    }

    fn status(&self, world: &World, free: bool) -> Value {
        let state = match (&self.going, &self.door, &self.at) {
            (Some(_), ..) => "Joining",
            (_, Door::Opening(_), _) => "Opening",
            (_, Door::Open(_), _) => "Hosting",
            (.., Some(_)) => "Playing",
            _ if self.together.mode == Mode::Server => "Lobby",
            _ => "Alone",
        };
        let place = match &self.going {
            Some(going) if going.moved => Some("Moving to another room"),
            Some(going) => going.to.name.as_deref(),
            None => self.at.as_ref().and_then(|at| at.name.as_deref()),
        };
        let invite = match (&self.door, &self.at) {
            (Door::Open(open), _) => open.0.ticket(),
            (_, Some(at)) => Some(at.ticket.clone()),
            _ => None,
        };
        let ping = match world {
            // It moves all the time, for a page that may not be there.
            World::There(seat) if self.look.is_on() => Some((seat.ping() * 1000.).round()),
            _ => None,
        };
        let (nearby, servers) = match free {
            true => (
                self.look.nearby(&self.together),
                self.look.servers(&self.together),
            ),
            false => Default::default(),
        };
        json!({
            "state": state,
            "seats": self.together.seats,
            "where": place,
            "invite": invite.map(|ticket| ticket.to_string()),
            "ping": ping,
            "name": self.profile.name,
            "userId": self.identity.user_id(),
            "nearby": nearby,
            "servers": servers,
            "blocked": self.profile.blocked_json(),
            "notice": self.notice.as_ref().map(|text| json!({ "id": self.notices, "text": text })),
        })
    }
}
