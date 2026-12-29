//! A place running on a thread of its own, for one local player: input goes
//! in, and what changed comes out sixty times a second. Knows nothing of
//! windows or drawing.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rbx_dom::{CFrameData, Change, Ref, Snapshot, Variant, WeakDom};
use rbx_lua::server::{Device, Services, UserSettings};
use rbx_sim::audio::Voice;
use rbx_sim::own::{HostRequest, Own};
use rbx_sim::replay::Action;
use rbx_sim::{shown, Burst, Input, MouseBehavior, Peer, Session, FRAME_HZ};

use crate::store::Shut;

/// The one player: the name everyone gets, and an id no account has.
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
const US: Peer = Peer::Client(0);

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
    /// What the player asked for in the menu that is not the game's to do.
    pub asked: Vec<HostRequest>,
    /// What scripts printed.
    pub output: Vec<String>,
    /// The game is over, and why (a kick, a place that couldn't start).
    pub ended: Option<String>,
}

enum Job {
    Act(Action),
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
                let ended = match open(&place, start) {
                    Ok(session) => {
                        drop(place);
                        run(session, &orders, &send)
                    }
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

fn open(place: &[u8], start: Start) -> Result<Session, String> {
    let dom = rbx_sim::load::parse_place(place)
        .map_err(|why| format!("the game's place can't be read: {why}"))?;
    let character = rbx_own::character(plays_r15(&dom));
    let mut session = Session::new(dom)?;
    session.set_wall_clock(true);
    session.set_fetcher(Arc::new(Shut));
    session.set_services(Services {
        device: start.device,
        data_file: start.saves,
        // One store for the server and the client, not one each.
        universe: Some("game".into()),
        ..Services::default()
    });
    session.set_own(start.own);
    session.act(US, Action::UserSettings(start.settings));
    session.outside_studio();
    session.warm_storages();
    session.start();
    session.join_later(PLAYER_NAME, PLAYER_ID, Some(character));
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

/// Steps `session` until it is told to stop, or ends by itself with a reason.
fn run(mut session: Session, orders: &Receiver<Job>, frames: &SyncSender<Frame>) -> Option<String> {
    let step = Duration::from_secs_f64(1. / FRAME_HZ);
    let mut due = Instant::now();
    let mut paused = false;
    let mut joined = false;
    // What the host said before the player was there to hear it.
    let mut early = Vec::new();
    loop {
        loop {
            let job = match paused {
                true => orders.recv().map_err(|_| RecvTimeoutError::Disconnected),
                false => orders.recv_timeout(due.saturating_duration_since(Instant::now())),
            };
            match job {
                Ok(Job::Act(action)) if joined => session.act(US, action),
                // Keys pressed while loading aren't meant for the game.
                Ok(Job::Act(Action::Input(_))) => {}
                Ok(Job::Act(action)) => early.push(action),
                Ok(Job::Pause(now)) => {
                    paused = now;
                    due = Instant::now();
                }
                Ok(Job::Stop) | Err(RecvTimeoutError::Disconnected) => {
                    session.shutdown();
                    return None;
                }
                Err(RecvTimeoutError::Timeout) => break,
            }
        }
        session.step();
        due += step;
        if due.elapsed() > step * MOST_OWED {
            due = Instant::now();
        }

        let mut frame = Frame::default();
        if !joined && !session.joining() {
            if let Some(why) = session.take_join_failures().into_iter().next() {
                return Some(why);
            }
            joined = true;
            for action in early.drain(..) {
                session.act(US, action);
            }
            if let Some(sim) = session.sim_mut(US) {
                sim.watch_view_changes();
                frame.world = Some(sim.dom().clone());
            }
        }
        // Nothing can be bought here, and a script waits for the answer.
        for prompt in session.take_prompts() {
            session.purchase_finished(&prompt, false);
        }
        for (_, output) in session.take_output() {
            frame.output.extend(output.lines().iter().cloned());
        }
        if joined {
            match session.sim_mut(US) {
                Some(sim) => read(sim, &mut frame),
                None => {
                    let why = session.kicked.pop().map(|(_, message)| message);
                    let _ = frames.send(frame);
                    session.shutdown();
                    return Some(why.unwrap_or_else(|| "the game ended".to_owned()));
                }
            }
        }
        if frames.send(frame).is_err() {
            session.shutdown();
            return None;
        }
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
mod tests {
    use rbx_dom::Variant;

    use super::*;

    /// Frames until `done` says so, or a minute passed.
    fn wait(game: &Game, mut done: impl FnMut(Frame) -> bool) -> bool {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(60) {
            while let Some(frame) = game.frame() {
                if done(frame) {
                    return true;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn a_place_starts_and_its_player_joins() {
        let mut dom = rbx_sim::conformance::bare_place();
        let mut services = dom.root_refs().iter().copied();
        let scripts = services
            .find(|&s| dom.get(s).unwrap().class() == "ServerScriptService")
            .unwrap();
        let script = dom.new_instance("Script", "Hello", Some(scripts));
        let source = "game.Players.PlayerAdded:Connect(function(p) print('hello', p.Name) end)";
        dom.set_property(script, "Source", Variant::String(source.into()))
            .unwrap();
        let place = rbx_binary::serialize(&dom).unwrap();

        let game = Game::start(place, Start::default()).unwrap();
        let (mut joined, mut greeted) = (false, false);
        assert!(wait(&game, |frame| {
            assert_eq!(frame.ended, None);
            joined |= frame.world.is_some();
            greeted |= frame.output.iter().any(|l| l.contains("hello Player"));
            joined && greeted
        }));
    }

    // A window that is slow, or hidden, takes nothing for a while. The game
    // waits for it, and closing it then doesn't leave both waiting.
    #[test]
    fn a_game_nobody_shows_waits_and_still_stops() {
        let place = rbx_binary::serialize(&rbx_sim::conformance::bare_place()).unwrap();
        let game = Game::start(place, Start::default()).unwrap();
        assert!(wait(&game, |frame| frame.world.is_some()));
        std::thread::sleep(Duration::from_secs(1));
        let mut ahead = 0;
        while game.frame().is_some() {
            ahead += 1;
        }
        // One more comes in for the first that is taken.
        assert!((1..=MOST_AHEAD + 2).contains(&ahead), "{ahead} steps ahead");

        std::thread::sleep(Duration::from_millis(500));
        let (done, stopped) = mpsc::channel();
        std::thread::spawn(move || {
            drop(game);
            let _ = done.send(());
        });
        assert!(stopped.recv_timeout(Duration::from_secs(20)).is_ok());
    }

    #[test]
    fn a_place_that_cant_be_read_ends_with_the_reason() {
        let game = Game::start(b"<roblox!nonsense".to_vec(), Start::default()).unwrap();
        assert!(wait(&game, |frame| frame
            .ended
            .is_some_and(|why| why.contains("can't be read"))));
    }
}
