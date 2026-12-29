//! One room: the game running on a thread of its own, with the players the
//! hall sends it.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rbx_lua::server::{self as lua, Services, Teleports};
use rbx_multiplayer::{Arrival, Reason, Room, RoomPlayer};
use rbx_player::game::{read_place, session};
use rbx_sim::own::Own;
use rbx_sim::{GuestId, Session, Shelf, Teleport, FRAME_HZ};
use serde_json::json;

use crate::log::Log;
use crate::people::People;
use crate::shop::{till::Till, Shop};

/// A thread's default 2 MB is little for scripts that call deep.
const STACK: usize = 16 << 20;
/// Steps it may owe its clock before it lets the time go, so a slow room
/// doesn't fall further behind.
const MOST_OWED: u32 = 4;
/// Between two lines on how the room is doing.
const REPORT: Duration = Duration::from_secs(600);

/// What all rooms have in common.
pub struct Setup {
    pub place: Vec<u8>,
    pub seats: usize,
    /// All but the room's own numbers.
    pub services: Services,
    /// What `rbxnative` is made with for the server's scripts.
    pub own: Own,
    pub people: People,
    /// What the game sells, if it sells anything.
    pub shop: Option<Arc<Shop>>,
    pub log: Arc<Log>,
}

pub enum Order {
    /// A player for this room, with what they bring from a teleport.
    Arrive(Arrival, Option<lua::Arrival>),
    /// The player with this id is wanted elsewhere.
    Out(i64),
    Stop,
}

/// What a room tells the hall.
pub struct Event {
    pub room: u32,
    pub what: What,
}

pub enum What {
    Left(i64),
    /// Teleported: to the reserved room named, or any other. They are sent
    /// off after this, and come back through the door.
    Moving {
        user: i64,
        to: Option<String>,
        arrival: lua::Arrival,
    },
    /// Its thread is over, however that came about.
    Closed,
}

pub struct Handle {
    pub orders: Sender<Order>,
    pub thread: Option<JoinHandle<()>>,
}

/// Opens room `number`; `private` is a reserved room's own name, and `job`
/// what `game.JobId` says.
pub fn open(
    setup: Arc<Setup>,
    number: u32,
    job: String,
    private: Option<String>,
    hall: Sender<Event>,
) -> std::io::Result<Handle> {
    let (orders, given) = mpsc::channel();
    let thread = std::thread::Builder::new()
        .name(format!("room {number}"))
        .stack_size(STACK)
        .spawn(move || {
            // Told to the hall even if the room falls over.
            let me = Me {
                number,
                name: format!("room {number}"),
                hall,
                setup,
            };
            if let Err(why) = run(&me, job, private, &given) {
                me.say(&format!("couldn't open: {why}"));
            }
        })?;
    Ok(Handle {
        orders,
        thread: Some(thread),
    })
}

struct Me {
    number: u32,
    name: String,
    hall: Sender<Event>,
    setup: Arc<Setup>,
}

impl Me {
    fn say(&self, text: &str) {
        self.setup.log.say(&self.name, text);
    }

    fn tell(&self, what: What) {
        let room = self.number;
        let _ = self.hall.send(Event { room, what });
    }

    fn gone(&self, player: &RoomPlayer, why: &Reason) {
        let name = &player.name;
        self.say(&match why {
            Reason::Kicked(message) => format!("{name} was kicked: {message}"),
            Reason::Moved(_) => format!("{name} goes to another room"),
            Reason::Elsewhere => format!("{name} joined again from somewhere else"),
            Reason::TimedOut => format!("{name} lost the connection"),
            Reason::BadMessage => format!("{name} was cut off: their game sent nonsense"),
            Reason::TooMuch => format!("{name} was cut off: their game sent too much"),
            Reason::TooSlow => format!("{name} was cut off: their connection can't keep up"),
            _ => format!("{name} left"),
        });
        self.setup.people.went(player.user_id, self.number);
        self.tell(What::Left(player.user_id));
    }
}

impl Drop for Me {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.say("fell over. This is a bug in the server, not in your game: please report it");
        }
        self.tell(What::Closed);
    }
}

fn run(
    me: &Me,
    job: String,
    private: Option<String>,
    orders: &Receiver<Order>,
) -> Result<(), String> {
    let place = read_place(&me.setup.place)?;
    let shelf = Shelf::of(&place);
    let mut session = session(
        place,
        Services {
            job: (job, private.unwrap_or_default()),
            teleports: Teleports::Rooms,
            text: me.setup.people.writer(me.number),
            ..me.setup.services.clone()
        },
    )?;
    let mut room = Room::open(&mut session, shelf, me.setup.seats, 0);
    session.set_own(me.setup.own.clone());
    session.start();
    me.say("open");
    let mut till = Till::new(me.setup.shop.clone(), me.number);

    let step = Duration::from_secs_f64(1. / FRAME_HZ);
    let mut due = Instant::now();
    let mut load = Load::default();
    loop {
        loop {
            match orders.recv_timeout(due.saturating_duration_since(Instant::now())) {
                Ok(Order::Arrive(player, arrival)) => {
                    arrive(me, &mut session, &mut room, player, arrival);
                }
                Ok(Order::Out(user)) => {
                    if let Some(id) = id_of(&room, user) {
                        send_off(me, &mut session, &mut room, id, Reason::Elsewhere);
                    }
                }
                Ok(Order::Stop) | Err(RecvTimeoutError::Disconnected) => {
                    // BindToClose and PlayerRemoving first, with everybody
                    // still there.
                    session.shutdown();
                    till.close();
                    print(me, &mut session);
                    for player in room.players() {
                        me.setup.people.went(player.user_id, me.number);
                    }
                    room.close(Reason::HostLeft);
                    me.say("closed");
                    return Ok(());
                }
                Err(RecvTimeoutError::Timeout) => break,
            }
        }
        let began = Instant::now();
        for (player, why) in room.before(&mut session) {
            me.gone(&player, &why);
        }
        people(me, &mut session, &mut room);
        session.step();
        for (player, why) in room.after(&mut session) {
            me.gone(&player, &why);
        }
        let here: Vec<(GuestId, i64)> = (room.players().iter())
            .map(|player| (player.id, player.user_id))
            .collect();
        for line in till.step(&mut session, &here) {
            me.say(&line);
        }
        for teleport in session.take_teleports() {
            teleported(me, &mut session, &mut room, teleport);
        }
        session.take_notices();
        print(me, &mut session);
        load.step(began.elapsed());
        if let Some(line) = load.line(&room) {
            me.say(&line);
        }
        due += step;
        if due.elapsed() > step * MOST_OWED {
            due = Instant::now();
        }
    }
}

/// Passes on what the players and their accounts have to say.
fn people(me: &Me, session: &mut Session, room: &mut Room) {
    let people = &me.setup.people;
    for request in session.take_server_requests() {
        people.asked(me.number, &request.name, &request.value);
    }
    let heard = people.heard(me.number);
    if !heard.said.is_empty() {
        session.tell_server(&json!({ "said": heard.said }));
    }
    for user in heard.again {
        if let Some(id) = id_of(room, user) {
            // Back through the door, which knows who they are now.
            send_off(me, session, room, id, Reason::Moved(String::new()));
        }
    }
}

fn arrive(
    me: &Me,
    session: &mut Session,
    room: &mut Room,
    player: Arrival,
    arrival: Option<lua::Arrival>,
) {
    let (name, user) = (player.name.clone(), player.user_id);
    session.set_arrival(user, arrival);
    // Before the player is there: scripts ask about them at once.
    let people = &me.setup.people;
    let said = people.came(user, &player.key(), player.device(), me.number);
    if !said.is_empty() {
        session.tell_server(&json!({ "said": said }));
    }
    room.arrive(session, player);
    if id_of(room, user).is_none() {
        people.went(user, me.number);
        return me.tell(What::Left(user));
    }
    let (players, seats) = (room.players().len(), me.setup.seats);
    me.say(&format!(
        "{name} joined (player {user}), {players} of {seats}"
    ));
}

fn id_of(room: &Room, user: i64) -> Option<GuestId> {
    let mut players = room.players().iter();
    players.find(|p| p.user_id == user).map(|p| p.id)
}

fn send_off(me: &Me, session: &mut Session, room: &mut Room, id: GuestId, why: Reason) {
    let Some(player) = room.players().iter().find(|p| p.id == id) else {
        return;
    };
    me.gone(player, &why);
    room.send_off(session, id, why);
}

fn teleported(me: &Me, session: &mut Session, room: &mut Room, teleport: Teleport) {
    let request = teleport.request;
    let guests: Vec<GuestId> = session
        .guests()
        .filter(|(_, player, _)| request.players.contains(player))
        .map(|(id, ..)| id)
        .collect();
    for id in guests {
        let Some(player) = room.players().iter().find(|p| p.id == id) else {
            continue;
        };
        me.tell(What::Moving {
            user: player.user_id,
            to: request.reserved.clone(),
            arrival: lua::Arrival {
                data: request.data.clone(),
                source_place: request.place,
                gui: None,
            },
        });
        // Any room: the hall knows which, whatever the player's copy says.
        send_off(me, session, room, id, Reason::Moved(String::new()));
    }
}

fn print(me: &Me, session: &mut Session) {
    for (_, output) in session.take_output() {
        for line in output.lines() {
            me.say(line);
        }
    }
}

/// How much of its time a room needs, for the log.
struct Load {
    since: Instant,
    busy: Duration,
    worst: Duration,
}

impl Default for Load {
    fn default() -> Load {
        Load {
            since: Instant::now(),
            busy: Duration::ZERO,
            worst: Duration::ZERO,
        }
    }
}

impl Load {
    fn step(&mut self, took: Duration) {
        self.busy += took;
        self.worst = self.worst.max(took);
    }

    fn line(&mut self, room: &Room) -> Option<String> {
        let past = self.since.elapsed();
        if past < REPORT || room.players().is_empty() {
            return None;
        }
        let sent: u64 = room.players().iter().map(|p| p.traffic().sent).sum();
        let line = format!(
            "{} players, {:.0}% of a core, slowest step {:.0} ms, {:.1} MB sent to who is here",
            room.players().len(),
            100. * self.busy.as_secs_f64() / past.as_secs_f64(),
            self.worst.as_secs_f64() * 1000.,
            sent as f64 / 1e6,
        );
        *self = Load::default();
        Some(line)
    }
}
