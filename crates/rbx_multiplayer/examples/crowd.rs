//! How many players a place takes on this machine: a server and a crowd of
//! guests who walk, jump and turn, over real connections on loopback that
//! are made slow and lossy.
//!
//! ```sh
//! cargo run --release -p rbx_multiplayer --example crowd -- \
//!     --players 16 --seconds 60 --ping 80 --jitter 10 --loss 2 [place.rbxl]
//! ```
//!
//! The delay is put on both ways, half of `--ping` each. Loss is on what
//! guests send as datagrams; what comes to them only gets later, as one
//! can't tell there any more how it was sent.

use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rbx_dom::WeakDom;
use rbx_multiplayer::{join, GameId, Host, HostSetup, Identity, Pass, Peer, Relay, Room, Ticket};
use rbx_sim::replay::Action;
use rbx_sim::{conformance, load, Guest, GuestSetup, Input, Parcel, Session, Shelf, FRAME_HZ};

/// Guests one thread steps: each is a whole simulation.
const PER_THREAD: usize = 4;

#[derive(Clone)]
struct Options {
    players: usize,
    seconds: u64,
    way: Way,
    place: Option<String>,
}

/// One way of a connection.
#[derive(Clone, Copy, Default)]
struct Way {
    delay: Duration,
    jitter: Duration,
    loss: f64,
}

fn options() -> Result<Options, String> {
    let mut options = Options {
        players: 8,
        seconds: 30,
        way: Way::default(),
        place: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if !arg.starts_with("--") {
            options.place = Some(arg);
            continue;
        }
        let value = args.next().and_then(|value| value.parse::<f64>().ok());
        let value = value.filter(|value| (0.0..=1e6).contains(value));
        let value = value.ok_or_else(|| format!("{arg} takes a number"))?;
        let ms = |ms: f64| Duration::from_secs_f64(ms / 1000.);
        match arg.as_str() {
            "--players" => options.players = value as usize,
            "--seconds" => options.seconds = value as u64,
            "--ping" => options.way.delay = ms(value / 2.),
            "--jitter" => options.way.jitter = ms(value),
            "--loss" => options.way.loss = value / 100.,
            _ => return Err(format!("no such option: {arg}")),
        }
    }
    // A host takes no more than sixty tries a minute from one address.
    if !(1..=60).contains(&options.players) {
        return Err("--players goes from 1 to 60".into());
    }
    Ok(options)
}

/// Chance with a seed, so two runs are the same crowd.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Messages on the way, in the order they were sent.
struct Late<T>(VecDeque<(Instant, T)>);

impl<T> Late<T> {
    fn put(&mut self, way: &Way, dice: &mut Dice, what: T) {
        let due = Instant::now() + way.delay + way.jitter.mul_f64(dice.roll());
        // Nothing overtakes: the connection under this keeps its order too.
        let due = self.0.back().map_or(due, |(last, _)| due.max(*last));
        self.0.push_back((due, what));
    }

    fn take(&mut self) -> Option<T> {
        let ready = self
            .0
            .front()
            .is_some_and(|(due, _)| *due <= Instant::now());
        ready.then(|| self.0.pop_front())?.map(|(_, what)| what)
    }
}

struct Player {
    guest: Guest,
    peer: Peer,
    down: Late<Vec<u8>>,
    up: Late<Parcel>,
    dice: Dice,
    walking: Option<&'static str>,
}

impl Player {
    fn come(number: usize, ticket: &Ticket, shelf: Shelf) -> Result<Player, String> {
        let pass = Pass {
            game: game(),
            name: format!("Bot {number}"),
            room: String::new(),
        };
        let mut joining = join(Identity::fleeting(), Relay::None, ticket.clone(), pass);
        let joined = loop {
            match joining.poll() {
                Some(joined) => break joined.map_err(|why| why.to_string())?,
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        };
        let mut guest = Guest::enter(&joined.welcome, shelf, GuestSetup::default())?;
        guest.act(Action::Viewport([1280., 720.]));
        Ok(Player {
            guest,
            peer: joined.peer,
            down: Late(VecDeque::new()),
            up: Late(VecDeque::new()),
            dice: Dice(0x9E37_79B9 + number as u64),
            walking: None,
        })
    }

    fn key(&mut self, code: &str, down: bool) {
        let code = code.to_owned();
        self.guest.act(Action::Input(Input::Key { code, down }));
    }

    /// Changes its mind about once a second.
    fn play(&mut self) {
        if self.dice.roll() > 1. / FRAME_HZ {
            return;
        }
        if let Some(code) = self.walking.take() {
            self.key(code, false);
        }
        let ways = ["W", "A", "S", "D"];
        let at = (self.dice.roll() * 5.) as usize;
        if let Some(code) = ways.get(at) {
            self.key(code, true);
            self.walking = Some(code);
        }
        let jump = self.dice.roll() < 0.3;
        self.key("Space", jump);
    }

    fn step(&mut self, way: &Way) -> Result<(), String> {
        while let Some(message) = self.peer.receive() {
            self.down.put(way, &mut self.dice, message);
        }
        while let Some(message) = self.down.take() {
            self.guest.hear(&message)?;
        }
        if let Some(reason) = self.peer.over() {
            return Err(reason.to_string());
        }
        self.play();
        self.guest.step();
        for parcel in self.guest.take_parcels() {
            if parcel.reliable || self.dice.roll() >= way.loss {
                self.up.put(way, &mut self.dice, parcel);
            }
        }
        while let Some(parcel) = self.up.take() {
            self.peer.send(parcel);
        }
        match self.guest.take_kicked() {
            Some(message) => Err(message),
            None => Ok(()),
        }
    }
}

fn game() -> GameId {
    GameId {
        id: "crowd".into(),
        checksum: [0; 32],
    }
}

/// Calls `step` sixty times a second until it says to stop.
fn paced(mut step: impl FnMut() -> bool) {
    let frame = Duration::from_secs_f64(1. / FRAME_HZ);
    let mut due = Instant::now();
    while step() {
        due = (due + frame).max(Instant::now() - frame);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
    }
}

/// A few of the guests, until `stop`.
fn crowd(
    numbers: std::ops::Range<usize>,
    ticket: &Ticket,
    shelf: &Shelf,
    way: Way,
    stop: &AtomicBool,
) {
    let mut players = Vec::new();
    for number in numbers {
        match Player::come(number, ticket, shelf.clone()) {
            Ok(player) => players.push((number, player)),
            Err(why) => println!("Bot {number} couldn't join: {why}"),
        }
    }
    paced(|| {
        players.retain_mut(|(number, player)| match player.step(&way) {
            Ok(()) => true,
            Err(why) => {
                if !stop.load(Ordering::Relaxed) {
                    println!("Bot {number} is out: {why}");
                }
                false
            }
        });
        !stop.load(Ordering::Relaxed)
    });
}

fn main() -> Result<(), String> {
    let options = options()?;
    let place: WeakDom = match &options.place {
        Some(path) => load::read_place(Path::new(path))?,
        None => conformance::bare_place(),
    };
    let identity = Identity::fleeting();
    let host = Host::open(HostSetup {
        identity: identity.clone(),
        relay: Relay::None,
        port: 0,
        game: game(),
        lan: false,
        per_address: options.players,
        names: Vec::new(),
    })
    .map_err(|why| why.to_string())?;
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, host.port()));
    let ticket = format!("{}@{at}", identity.key());
    let ticket: Ticket = ticket.parse().map_err(|_| "no ticket")?;

    let shelf = Shelf::of(&place);
    let mut session = Session::new(place)?;
    let mut room = Room::open(&mut session, shelf.clone(), options.players, 0);
    session.start();

    let stop = Arc::new(AtomicBool::new(false));
    let threads: Vec<_> = (0..options.players)
        .step_by(PER_THREAD)
        .map(|first| {
            let numbers = first..(first + PER_THREAD).min(options.players);
            let (ticket, shelf, stop) = (ticket.clone(), shelf.clone(), Arc::clone(&stop));
            let way = options.way;
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn(move || crowd(numbers, &ticket, &shelf, way, &stop))
                .map_err(|why| why.to_string())
        })
        .collect::<Result<_, _>>()?;

    let began = Instant::now();
    let mut steps: Vec<f64> = Vec::new();
    let mut told = Instant::now();
    paced(|| {
        let started = Instant::now();
        while let Some(arrival) = host.arrival() {
            room.arrive(&mut session, arrival);
        }
        room.before(&mut session);
        session.step();
        for (player, why) in room.after(&mut session) {
            println!("{} was sent off: {why}", player.name);
        }
        session.take_output();
        steps.push(started.elapsed().as_secs_f64() * 1000.);
        if told.elapsed() >= Duration::from_secs(5) {
            told = Instant::now();
            report(&room, &mut steps, began);
        }
        began.elapsed() < Duration::from_secs(options.seconds)
    });
    stop.store(true, Ordering::Relaxed);
    for thread in threads {
        let _ = thread.join();
    }
    Ok(())
}

/// How the last few seconds went at the server.
fn report(room: &Room, steps: &mut Vec<f64>, began: Instant) {
    steps.sort_by(f64::total_cmp);
    let at = |share: f64| {
        let last = steps.len().saturating_sub(1);
        steps.get((last as f64 * share) as usize).copied()
    };
    let players = room.players();
    let count = players.len().max(1) as f64;
    let sent: u64 = players.iter().map(|p| p.traffic().sent).sum();
    let got: u64 = players.iter().map(|p| p.traffic().received).sum();
    let ping: f64 = players.iter().map(|p| p.ping()).sum::<f64>() / count;
    // Since each came in, which for most is about when this began.
    let per = |bytes: u64| bytes as f64 / 1024. / count / began.elapsed().as_secs_f64();
    println!(
        "{:>4.0} s  {:>3} players  step {:.2} ms, 99% under {:.2}, worst {:.2}  \
         {:.1} KB/s to each, {:.1} from  socket's round trip {:.1} ms",
        began.elapsed().as_secs_f64(),
        players.len(),
        at(0.5).unwrap_or_default(),
        at(0.99).unwrap_or_default(),
        at(1.).unwrap_or_default(),
        per(sent),
        per(got),
        ping * 1000.,
    );
    steps.clear();
}
