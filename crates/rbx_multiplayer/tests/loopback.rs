//! The whole way over real sockets on this machine: a host with a session,
//! guests with theirs.

use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use rbx_dom::{Variant, WeakDom};
use rbx_multiplayer::{
    join, lan, look, GameId, Host, HostSetup, Identity, Joined, Listing, Pass, Reason, Relay, Room,
    Seat, Ticket,
};
use rbx_sim::{conformance, GuestSetup, Parcel, Peer, Session, Shelf};

const PATIENCE: Duration = Duration::from_secs(30);

const SERVER: &str = "local rs = game:GetService('ReplicatedStorage') \
    rs.Event.OnServerEvent:Connect(function(p, what) \
        print('heard', p.Name, what) \
        if what == 'kick me' then p:Kick('as you like') end \
        rs.Event:FireClient(p, 'yes') end) \
    game:GetService('Players').PlayerRemoving:Connect(function(p) print('gone', p.Name) end)";

const CLIENT: &str = "local rs = game:GetService('ReplicatedStorage') \
    rs.Event.OnClientEvent:Connect(function(a) print('told', a) end) \
    rs.Event:FireServer('hello')";

fn place(client: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let find = |dom: &WeakDom, class: &str| {
        let is = |r: &rbx_dom::Ref| dom.get(*r).is_some_and(|i| i.class() == class);
        dom.root_refs().iter().copied().find(is).unwrap()
    };
    let storage = find(&dom, "ReplicatedStorage");
    dom.new_instance("RemoteEvent", "Event", Some(storage));
    let starter = find(&dom, "StarterPlayer");
    let scripts = dom.get(starter).unwrap().children()[0];
    let server = find(&dom, "ServerScriptService");
    for (class, parent, source) in [("Script", server, SERVER), ("LocalScript", scripts, client)] {
        let script = dom.new_instance(class, class, Some(parent));
        let _ = dom.set_property(script, "Source", Variant::String(source.into()));
    }
    dom.take_changes();
    dom
}

fn game() -> GameId {
    GameId {
        id: "com.example.loopback".into(),
        checksum: [9; 32],
    }
}

fn pass(name: &str) -> Pass {
    Pass {
        game: game(),
        name: name.into(),
        room: String::new(),
    }
}

struct Server {
    host: Host,
    session: Session,
    room: Room,
    place: WeakDom,
    left: Vec<(String, Reason)>,
    lines: Vec<String>,
}

impl Server {
    fn open(client: &str, seats: usize, lan: bool) -> Server {
        let host = Host::open(HostSetup {
            identity: Identity::fleeting(),
            relay: Relay::None,
            port: 0,
            game: game(),
            lan,
            per_address: 16,
            names: Vec::new(),
        })
        .unwrap();
        let place = place(client);
        let mut session = Session::new(place.clone()).unwrap();
        let room = Room::open(&mut session, Shelf::of(&place), seats, 0);
        session.start();
        Server {
            host,
            session,
            room,
            place,
            left: Vec::new(),
            lines: Vec::new(),
        }
    }

    fn ticket(&self) -> Ticket {
        let here = SocketAddr::from((Ipv4Addr::LOCALHOST, self.host.port()));
        self.host.ticket().unwrap().with_address(here)
    }

    fn step(&mut self) {
        while let Some(arrival) = self.host.arrival() {
            self.room.arrive(&mut self.session, arrival);
        }
        self.host.list(self.room.listing("Test room"));
        let left = self.room.before(&mut self.session);
        self.session.step();
        let gone = self.room.after(&mut self.session);
        let named = left.into_iter().chain(gone);
        self.left
            .extend(named.map(|(player, reason)| (player.name, reason)));
        for (peer, output) in self.session.take_output() {
            if peer == Peer::Server {
                self.lines.extend(output.lines().iter().cloned());
            }
        }
        std::thread::sleep(Duration::from_millis(4));
    }

    /// Steps until `done` gives something.
    fn until<T>(&mut self, mut done: impl FnMut(&mut Server) -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            self.step();
            if let Some(out) = done(self) {
                return out;
            }
            assert!(
                start.elapsed() < PATIENCE,
                "{:?} {:?}",
                self.lines,
                self.left
            );
        }
    }

    fn ask(&mut self, identity: &Identity, pass: Pass) -> Result<Joined, Reason> {
        let mut joining = join(identity.clone(), Relay::None, self.ticket(), pass);
        self.until(|_| joining.poll())
    }

    fn seat(&mut self, identity: &Identity, name: &str) -> Seat {
        let joined = self.ask(identity, pass(name)).unwrap();
        Seat::enter(joined, Shelf::of(&self.place), GuestSetup::default()).unwrap()
    }

    /// Runs both ends until the seat is over.
    fn until_over(&mut self, seat: &mut Seat) -> Reason {
        self.until(|_| seat.step().err())
    }
}

#[test]
fn a_player_comes_in_talks_and_leaves() {
    let mut server = Server::open(CLIENT, 4, false);
    let ana = Identity::fleeting();
    let mut seat = server.seat(&ana, "Ana\u{202E}");
    let mut lines = Vec::new();
    server.until(|server| {
        seat.step().unwrap();
        lines.extend(seat.guest_mut().take_output().lines().iter().cloned());
        let heard = server.lines.contains(&"heard Ana hello".to_owned());
        (heard && lines.contains(&"told yes".to_owned())).then_some(())
    });
    assert_eq!(server.room.players()[0].user_id, ana.user_id());
    server.until(|_| {
        seat.step().unwrap();
        (seat.traffic().received > 0 && seat.ping() > 0.0).then_some(())
    });
    seat.leave();
    server.until(|server| server.lines.contains(&"gone Ana".to_owned()).then_some(()));
    assert_eq!(server.left, [("Ana".to_owned(), Reason::Left)]);
    assert!(server.room.players().is_empty());
}

#[test]
fn a_kick_carries_its_message() {
    let client = "game:GetService('ReplicatedStorage').Event:FireServer('kick me')";
    let mut server = Server::open(client, 4, false);
    let mut seat = server.seat(&Identity::fleeting(), "Bo");
    let reason = server.until_over(&mut seat);
    assert_eq!(reason, Reason::Kicked("as you like".into()));
}

#[test]
fn no_seat_no_game_and_twice_the_same_player() {
    let mut server = Server::open(CLIENT, 1, false);
    let ana = Identity::fleeting();
    let mut first = server.seat(&ana, "Ana");
    let full = server.ask(&Identity::fleeting(), pass("Bo"));
    assert_eq!(full.err(), Some(Reason::Full));
    let mut other = pass("Cy");
    other.game.checksum[0] ^= 1;
    let wrong = server.ask(&Identity::fleeting(), other);
    assert_eq!(wrong.err(), Some(Reason::AnotherGame));
    // The same key takes over its own seat, even in a full game.
    let mut second = server.seat(&ana, "Ana");
    assert_eq!(server.until_over(&mut first), Reason::Elsewhere);
    second.step().unwrap();
    assert_eq!(server.room.players().len(), 1);
}

#[test]
fn closing_the_game_tells_everybody() {
    let mut server = Server::open(CLIENT, 4, false);
    let mut seat = server.seat(&Identity::fleeting(), "Ana");
    for _ in 0..20 {
        server.step();
        seat.step().unwrap();
    }
    let Server {
        host,
        mut session,
        room,
        ..
    } = server;
    session.shutdown();
    room.close(Reason::HostLeft);
    host.close();
    let start = Instant::now();
    let reason = loop {
        if let Err(reason) = seat.step() {
            break reason;
        }
        assert!(start.elapsed() < PATIENCE);
        std::thread::sleep(Duration::from_millis(4));
    };
    assert_eq!(reason, Reason::HostLeft);
}

#[test]
fn nonsense_costs_only_the_one_who_sent_it() {
    let mut server = Server::open(CLIENT, 4, false);
    let mut good = server.seat(&Identity::fleeting(), "Ana");
    let bad = server.ask(&Identity::fleeting(), pass("Mal")).unwrap();
    bad.peer.send(Parcel {
        reliable: true,
        bytes: vec![0xEE; 300],
    });
    let reason = server.until(|_| {
        good.step().unwrap();
        bad.peer.over()
    });
    assert_eq!(reason, Reason::BadMessage);
    let names: Vec<_> = server
        .room
        .players()
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, ["Ana"]);
}

#[test]
fn a_server_list_and_the_local_network_see_the_game() {
    let mut server = Server::open(CLIENT, 6, true);
    let _seat = server.seat(&Identity::fleeting(), "Ana");
    let wanted = Listing {
        name: "Test room".into(),
        players: 1,
        seats: 6,
    };
    let looking = look(Relay::None, server.ticket(), game());
    let (listing, _) = server.until(|_| looking.poll()).unwrap();
    assert_eq!(listing, wanted);
    let search = lan::Search::start(&game()).unwrap();
    let key = server.ticket().host();
    let found = server.until(|_| search.found().into_iter().find(|f| f.ticket.host() == key));
    assert_eq!(found.listing, wanted);
}

#[test]
fn nobody_there_is_said_plainly() {
    let mut server = Server::open(CLIENT, 1, false);
    // Somebody else's key at the right address.
    let port = server.host.port();
    let other = Host::open(HostSetup {
        identity: Identity::fleeting(),
        relay: Relay::None,
        port: 0,
        game: game(),
        lan: false,
        per_address: 1,
        names: Vec::new(),
    })
    .unwrap();
    let key = other.ticket().unwrap().host();
    drop(other);
    let ticket: Ticket = format!("{key}@127.0.0.1:{port}").parse().unwrap();
    let mut joining = join(Identity::fleeting(), Relay::None, ticket, pass("Ana"));
    let answer = server.until(|_| joining.poll());
    assert_eq!(answer.err(), Some(Reason::Unreachable));
}
