//! A place running on a thread of its own, for one local player: input goes
//! in, and what changed comes out sixty times a second. Knows nothing of
//! windows or drawing.

mod net;
mod selling;
mod world;

use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rbx_dom::{CFrameData, Change, Ref, Snapshot, Variant, WeakDom};
use rbx_lua::server::{Device, Services, Teleports, UserSettings};
use rbx_sim::audio::Voice;
use rbx_sim::own::{HostRequest, Own, Together as Ask};
use rbx_sim::replay::Action;
use rbx_sim::{shown, Burst, Input, MouseBehavior, Session, Shelf, FRAME_HZ};

use crate::stats::Steps;
use crate::store::Shut;
use crate::together::{Mode, Together};
use net::Net;
use selling::Selling;
pub use selling::Setup as SellingSetup;
use world::{Home, Stay, World};

/// The player of a game for one: the name everyone gets, and an id no
/// account has.
const PLAYER_NAME: &str = "Player";
const PLAYER_ID: i64 = -1;
/// Steps the game may owe its clock before it lets the time go, so a slow
/// one doesn't bring on more.
const MOST_OWED: u32 = 4;
/// Steps the game may be ahead of what is shown. Past them it waits: on a
/// machine too slow for both, the window only ever caught up, and never got
/// round to its keys and fingers.
pub(crate) const MOST_AHEAD: usize = 8;
/// A thread's default 2 MB is little for scripts that call deep.
const STACK: usize = 16 << 20;

/// How a game is started.
#[derive(Debug, Clone, Default)]
pub struct Start {
    /// What the machine has to play with.
    pub device: Device,
    /// Where the game's DataStores are kept between runs; nowhere without.
    pub saves: Option<std::path::PathBuf>,
    /// The menu and the rest over the game.
    pub own: Own,
    /// What the player set last time.
    pub settings: UserSettings,
    /// How the game is played with others: the bundle's own word.
    pub together: Together,
    /// What it sells, and its ads.
    pub selling: SellingSetup,
    /// What to do first in a game that is: open it to friends, or go to one
    /// ([`Ask::Join`]). Without, it starts where a player finds it, alone or
    /// on the way to the first of its servers.
    pub first: Option<Ask>,
}

/// What a step changed, for whoever shows it.
#[derive(Default)]
pub struct Frame {
    /// The player joined: their whole world, replacing any before it.
    pub world: Option<WeakDom>,
    pub changes: Vec<Change>,
    pub snapshots: Vec<Snapshot>,
    pub camera: Option<(CFrameData, f32)>,
    pub mouse: MouseBehavior,
    pub player_gui: Option<Ref>,
    pub bursts: Vec<(Ref, Option<u32>)>,
    pub gui_bursts: Vec<(Ref, Option<u32>)>,
    pub voices: Vec<Voice>,
    pub audio: Vec<[f32; 2]>,
    /// Where the game stands with others, whenever that changed: what the
    /// menu's page shows (`rbx_sim/src/own/Multiplayer.luau` has its parts).
    pub together: Option<serde_json::Value>,
    /// What the player asked for in the menu that is not the game's to do.
    pub asked: Vec<HostRequest>,
    /// What scripts printed.
    pub output: Vec<String>,
    /// The game is over, and why (a kick, a place that couldn't start).
    pub ended: Option<String>,
}

enum Job {
    Act(Action),
    Together(Ask),
    Pause(bool),
    Stop,
}

/// A running game. Dropping it stops it, letting scripts save first.
pub struct Game {
    jobs: Sender<Job>,
    /// Always there, until the game is being stopped.
    frames: Option<Receiver<Frame>>,
    thread: Option<JoinHandle<()>>,
}

impl Game {
    /// Starts `place` (a `.rbxl` or `.rbxlx` file's bytes). Problems with it
    /// come back as a frame that ended.
    pub fn start(place: Vec<u8>, start: Start) -> Result<Game, String> {
        let (jobs, orders) = mpsc::channel();
        let (send, frames) = mpsc::sync_channel(MOST_AHEAD);
        let thread = std::thread::Builder::new()
            .name("game".into())
            .stack_size(STACK)
            .spawn(move || {
                let ended = match open(place, start) {
                    Ok(running) => run(running, &orders, &send),
                    Err(why) => Some(why),
                };
                if ended.is_some() {
                    let _ = send.send(Frame {
                        ended,
                        ..Frame::default()
                    });
                }
            })
            .map_err(|err| format!("could not start the game: {err}"))?;
        Ok(Game {
            jobs,
            frames: Some(frames),
            thread: Some(thread),
        })
    }

    pub fn input(&self, input: Input) {
        self.act(Action::Input(input));
    }

    /// The size the game lays its screens out in, and the edges (left, top,
    /// right, bottom) a notch or a home bar covers.
    pub fn resize(&self, size: [f32; 2], insets: [f32; 4]) {
        self.act(Action::Viewport(size));
        self.act(Action::SafeInsets(insets));
    }

    /// Stops the clock, or lets it go on: a phone app sent to the background.
    pub fn pause(&self, paused: bool) {
        let _ = self.jobs.send(Job::Pause(paused));
    }

    /// Does what the menu's page to play together does. Nothing in a game
    /// for one player.
    pub fn together(&self, ask: Ask) {
        let _ = self.jobs.send(Job::Together(ask));
    }

    /// The next step's frame, if one is ready.
    pub fn frame(&self) -> Option<Frame> {
        self.frames.as_ref()?.try_recv().ok()
    }

    // A game that ended has nobody left to tell, which is fine.
    pub(crate) fn act(&self, action: Action) {
        let _ = self.jobs.send(Job::Act(action));
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        let _ = self.jobs.send(Job::Stop);
        // It may be waiting for room among these.
        self.frames = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A place's file as it runs.
pub fn read_place(place: &[u8]) -> Result<WeakDom, String> {
    rbx_sim::load::parse_place(place)
        .map_err(|why| format!("the game's place can't be read: {why}"))
}

/// A session of `place` as an app plays it, with what this process was
/// closed off with for assets, everybody in our own character. Nobody is in it, and it isn't started.
pub fn session(place: WeakDom, services: Services) -> Result<Session, String> {
    let character = rbx_own::character(plays_r15(&place));
    let mut session = Session::new(place)?;
    session.set_character(character);
    session.set_wall_clock(true);
    session.set_fetcher(Arc::new(Shut));
    session.set_services(services);
    session.outside_studio();
    session.warm_storages();
    Ok(session)
}

/// Whether the place wants R15 characters: any but one set to R6 does,
/// player's choice being everyone's R15 one here.
fn plays_r15(dom: &WeakDom) -> bool {
    const R6: u32 = 0;
    let mut roots = dom.root_refs().iter().filter_map(|r| dom.get(*r));
    let settings = roots.find(|i| i.class() == "StarterPlayer");
    let kind = settings.and_then(|i| i.properties().get("GameSettingsAvatar"));
    !matches!(kind, Some(Variant::Enum(R6)))
}

/// What a game runs on: the world its player is in, what makes a new one,
/// what goes on between it and others, and its shop.
struct Running {
    world: World,
    home: Home,
    net: Option<Net>,
    selling: Selling,
}

fn open(place: Vec<u8>, start: Start) -> Result<Running, String> {
    let together = start.together;
    let own = Own {
        mode: match together.mode {
            Mode::Solo => "",
            mode => mode.name(),
        },
        ..start.own
    };
    let folder = start.saves.as_deref().and_then(Path::parent);
    let selling = Selling::new(&start.selling, &own.title, folder, together.mode);
    let services = Services {
        shop: Some(selling.front()),
        device: start.device,
        data_file: start.saves.clone(),
        // One store for the server and the client, not one each.
        universe: Some("game".into()),
        teleports: Teleports::Nowhere,
        ..Services::default()
    };
    let mut home = Home {
        services,
        own,
        stay: Stay::new(start.settings),
        name: PLAYER_NAME.into(),
        user_id: PLAYER_ID,
        place: None,
    };
    let dom = read_place(&place)?;
    if together.mode == Mode::Solo {
        return Ok(Running {
            world: home.play(dom)?,
            home,
            net: None,
            selling,
        });
    }
    let mut net = Net::new(together, folder, Shelf::of(&dom), &mut home);
    let world = home.open(dom, place, net.mode())?;
    if let Some(first) = start.first.or_else(|| net.first()) {
        net.asked(first, &mut home);
    }
    Ok(Running {
        world,
        home,
        net: Some(net),
        selling,
    })
}

/// Steps the game until it is told to stop, or ends by itself with a reason.
fn run(running: Running, orders: &Receiver<Job>, frames: &SyncSender<Frame>) -> Option<String> {
    let Running {
        mut world,
        mut home,
        mut net,
        mut selling,
    } = running;
    let step = Duration::from_secs_f64(1. / FRAME_HZ);
    let mut due = Instant::now();
    let mut paused = false;
    let mut joined = false;
    let mut timed = Steps::asked();
    loop {
        loop {
            let job = match paused {
                true => orders.recv().map_err(|_| RecvTimeoutError::Disconnected),
                false => orders.recv_timeout(due.saturating_duration_since(Instant::now())),
            };
            match job {
                // Keys pressed while loading aren't meant for the game.
                Ok(Job::Act(Action::Input(_))) if !joined => {}
                Ok(Job::Act(action)) => {
                    home.stay.note(&action);
                    if joined {
                        world.act(action);
                    }
                }
                Ok(Job::Together(ask)) => {
                    if let Some(net) = &mut net {
                        net.asked(ask, &mut home);
                    }
                }
                Ok(Job::Pause(now)) => {
                    paused = now;
                    due = Instant::now();
                    if !now {
                        selling.back();
                    }
                }
                Ok(Job::Stop) | Err(RecvTimeoutError::Disconnected) => {
                    end(world, net);
                    return None;
                }
                Err(RecvTimeoutError::Timeout) => break,
            }
        }
        let mut step_on = || match &mut net {
            None => {
                world.step();
                Ok(None)
            }
            Some(net) => net.step(&mut world, &mut home),
        };
        let stepped = match &mut timed {
            None => step_on(),
            Some(timed) => timed.time(step_on),
        };
        match stepped {
            Ok(None) => {}
            Ok(Some(next)) => {
                world = next;
                joined = false;
            }
            Err(why) => return Some(why),
        }
        due += step;
        if due.elapsed() > step * MOST_OWED {
            due = Instant::now();
        }

        let mut frame = Frame::default();
        if !joined && world.ready() {
            if let Some(why) = world.take_failure() {
                end(world, net);
                return Some(why);
            }
            joined = true;
            selling.joined();
            home.stay.apply(|action| world.act(action));
            if let Some(sim) = world.sim_mut() {
                sim.watch_view_changes();
                frame.world = Some(sim.dom().clone());
            }
            if let Some(net) = &mut net {
                net.tell_again();
            }
        }
        frame.output = world.take_output();
        // In a lobby there is nobody to give anything yet.
        let lobby = matches!(home.place, Some(world::Place::Lobby(_)));
        let there = joined && !(lobby && matches!(world, World::Here(_)));
        selling.step(&mut world, home.user_id, there, &mut frame.output);
        if joined {
            if let Some(net) = &mut net {
                frame.together = net.tell(&mut world);
            }
            match world.sim_mut() {
                Some(sim) => read(sim, &mut frame),
                None => {
                    let why = world.take_kicked();
                    let _ = frames.send(frame);
                    end(world, net);
                    return Some(why.unwrap_or_else(|| "the game ended".to_owned()));
                }
            }
            for request in std::mem::take(&mut frame.asked) {
                match request {
                    HostRequest::Together(ask) => {
                        if let Some(net) = &mut net {
                            net.asked(ask, &mut home);
                        }
                        continue;
                    }
                    HostRequest::Selling(ask) => {
                        selling.asked(ask);
                        continue;
                    }
                    // The next world starts from them too.
                    HostRequest::Save(ref own) => home.own.kept = own.clone(),
                    HostRequest::Settings(ref settings) => home.stay.settings = settings.clone(),
                    _ => {}
                }
                frame.asked.push(request);
            }
        }
        if frames.send(frame).is_err() {
            end(world, net);
            return None;
        }
    }
}

/// Lets scripts save, then tells whoever else plays.
fn end(mut world: World, net: Option<Net>) {
    world.shutdown();
    if let Some(net) = net {
        net.end(&world);
    }
}

/// Reads off `sim` what this step changed.
fn read(sim: &mut rbx_sim::Simulation, frame: &mut Frame) {
    let changes = shown::dedupe(sim.take_view_changes());
    {
        let dom = sim.dom();
        frame.changes = shown::whole_moves(&dom, changes);
        frame.snapshots = shown::snapshots(&dom, &frame.changes);
        frame.player_gui = sim.local_player().and_then(|(player, _)| {
            let mut children = dom.get(player)?.children().iter().copied();
            children.find(|&child| dom.get(child).is_some_and(|i| i.class() == "PlayerGui"))
        });
    }
    frame.asked = sim.take_own_requests();
    frame.camera = sim.camera();
    frame.mouse = sim.mouse_behavior();
    frame.bursts = sim.take_bursts().into_iter().map(burst).collect();
    frame.gui_bursts = sim.take_gui_bursts().into_iter().map(burst).collect();
    frame.voices = sim.voices();
    frame.audio = sim.take_audio();
}

fn burst((emitter, burst): (Ref, Burst)) -> (Ref, Option<u32>) {
    let count = match burst {
        Burst::Emit(count) => Some(count),
        Burst::Clear => None,
    };
    (emitter, count)
}

#[cfg(test)]
mod tests;
