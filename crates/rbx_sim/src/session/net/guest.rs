//! A game whose server is somewhere else: one player's client, its own
//! simulation and scripts, fed by what the server sends.

use std::sync::Arc;

use rbx_dom::{Instance, Ref, Variant, WeakDom};
use rbx_lua::server::{Packet, Services, UserSettings};
use rbx_lua::LineKind;
use rustc_hash::FxHashMap;

use super::message::{
    read_news, read_welcome, write_word, Frame, News, Said, StreamLook, Word, POSES,
};
use super::poses::{Beat, Outbox};
use super::shelf::Shelf;
use super::smooth::{Clock, Smooth};
use super::wire::Names;
use super::{Limits, Parcel, MOST_NEWS};
use crate::humanoid::State;
use crate::link::{Network, Way};
use crate::own::{HostRequest, Own};
use crate::replay::Action;
use crate::session::view::View;
use crate::session::{network_items, Client, Down, Snap, Teleport, Up};
use crate::sim::Simulation;
use crate::streaming::Settings;
use crate::{Output, Pacing, FRAME_HZ};

/// Frames between two beats of its own parts' poses: 30 a second.
const BEAT: u64 = 2;
/// See the server's.
const REFRESH: u64 = 60;
/// A reliable message is cut around here, so one frame of many calls isn't
/// one the server refuses.
const CUT: usize = 256 * 1024;

/// What this machine brings to the game.
#[derive(Default)]
pub struct GuestSetup {
    /// Our interface.
    pub own: Option<Own>,
    pub services: Option<Services>,
    pub fetcher: Option<Arc<dyn rbx_assets::AssetFetcher>>,
    pub avatars: Option<Arc<dyn crate::players::Avatars>>,
    pub user: Option<UserSettings>,
    pub pacing: Pacing,
    pub script_timeout: Option<std::time::Duration>,
}

/// One player's side of a game run elsewhere.
pub struct Guest {
    client: Client,
    shelf: Shelf,
    names: Names,
    clock: Clock,
    smooth: Smooth,
    poses: Outbox,
    inbox: Vec<News>,
    out: Vec<Parcel>,
    states: FxHashMap<Ref, State>,
    refreshed: u64,
    /// Its own frames so far.
    frames: u64,
    /// The server was told the place is here.
    told_loaded: bool,
    limits: Limits,
    ping: f64,
    kicked: Option<String>,
    /// What the server's shop said.
    shop: Vec<String>,
    /// What to tell the player that no script printed.
    notes: Vec<String>,
}

impl Guest {
    /// Comes in with the server's welcome ([`crate::Session::admit`]).
    /// `shelf` is this copy of the game's.
    pub fn enter(welcome: &[u8], shelf: Shelf, setup: GuestSetup) -> Result<Guest, String> {
        let mut names = Names::default();
        let welcome = read_welcome(welcome, &shelf, &mut names, MOST_NEWS)?;
        let mut view = WeakDom::new();
        for (r, class, name, parent, properties) in welcome.nodes {
            if view.get(r).is_some() || crate::ownership::client_made(r) {
                return Err("a welcome that makes no sense".into());
            }
            let mut instance = Instance::new(r, class, name);
            *instance.properties_mut() = properties;
            view.insert(instance);
            if let Some(parent) = parent.filter(|p| *p != r && view.get(*p).is_some()) {
                view.set_parent(r, Some(parent));
            }
        }
        if view.get(welcome.player).map(|i| i.class()) != Some("Player") {
            return Err("a welcome without its player".into());
        }
        view.take_changes();
        let settings = Settings::read(&view);
        let mut sim = Simulation::new(view)?;
        sim.make_client(0, welcome.player);
        network_items(&mut sim.dom_mut());
        sim.set_pacing(setup.pacing);
        if let Some(timeout) = setup.script_timeout {
            sim.set_script_timeout(timeout);
        }
        // What this client's own scripts register; the server's stay there.
        sim.set_registered_clips(Some(Arc::default()));
        if let Some(fetcher) = setup.fetcher {
            sim.set_fetcher(fetcher);
        }
        if let Some(avatars) = setup.avatars {
            sim.set_avatars(avatars);
        }
        if let Some(mut services) = setup.services {
            (services.place_id, services.game_id) = welcome.place;
            services.arrivals.clear();
            let user_id = match sim.dom().get(welcome.player) {
                Some(player) => player.properties().get("UserId").cloned(),
                None => None,
            };
            if let (Some((source_place, data)), Some(Variant::Int64(user_id))) =
                (welcome.arrival, user_id)
            {
                let arrival = rbx_lua::server::Arrival {
                    data,
                    source_place,
                    gui: None,
                };
                services.arrivals.insert(user_id, arrival);
            }
            sim.set_services(services);
        }
        if let Some(user) = setup.user {
            sim.set_user_settings(user);
        }
        if let Some(own) = &setup.own {
            sim.start_own(own);
        }
        sim.start();
        if welcome.authority {
            sim.set_server_authority(true);
            let lead = crate::authority::lead(&Way::default());
            sim.jump_to_frame(welcome.frame + lead);
        }
        let mut clock = Clock::default();
        clock.heard(welcome.frame);
        let player = welcome.player;
        let view = View::new(player, settings);
        Ok(Guest {
            client: Client::new(sim, &welcome.name, view, player, 0),
            shelf,
            names,
            clock,
            smooth: Smooth::default(),
            poses: Outbox::default(),
            inbox: Vec::new(),
            out: Vec::new(),
            states: FxHashMap::default(),
            refreshed: 0,
            frames: 0,
            told_loaded: false,
            limits: Limits::default(),
            ping: 0.0,
            kicked: None,
            shop: Vec::new(),
            notes: Vec::new(),
        })
    }

    /// A message from the server, for the next frame. An error means the
    /// other end isn't a server of this game: leave.
    pub fn hear(&mut self, bytes: &[u8]) -> Result<(), String> {
        let news = read_news(bytes, &self.shelf, &mut self.names, MOST_NEWS)?;
        self.inbox.push(news);
        Ok(())
    }

    /// One frame of this client.
    pub fn step(&mut self) {
        self.frames += 1;
        self.clock.tick();
        for news in std::mem::take(&mut self.inbox) {
            self.take(news);
        }
        let poses = self.smooth.play(&self.clock);
        self.client.sim.place_parts(&poses);

        let still = Network::default();
        if self.client.sim.server_authority() {
            // The clock is the server's frame as it left there, so an input
            // has the whole round trip to make.
            let link = Network {
                up: Way {
                    latency: self.ping,
                    ..Way::default()
                },
                ..still
            };
            self.client.predict_ahead(self.clock.frame(), &link);
        } else {
            self.client.sim.step();
        }
        let time = self.frames as f64 / FRAME_HZ;
        self.client.collect(self.frames, &still, None, None, time);
        self.say();
        if let Some((_, message)) = self.client.sim.take_kicked().pop() {
            self.kicked = Some(message);
        }
    }

    fn take(&mut self, news: News) {
        match news {
            News::Frame(frame) => self.frame(*frame),
            News::Poses(at, poses) => {
                self.clock.heard(at);
                for placed in poses {
                    self.smooth.add(at, placed);
                }
            }
            News::Packet(packet) => self.client.apply(Down::Unreliable(packet)),
            News::Authority(at, snapshot) => {
                self.clock.heard(at);
                self.client.apply(Down::Authority(at, snapshot));
            }
            News::Shop(text) => self.shop.push(text),
        }
    }

    fn frame(&mut self, frame: Frame) {
        self.clock.heard(frame.frame);
        let sim = &mut self.client.sim;
        sim.renamed_stats.extend(frame.renamed);
        if let Some(groups) = &frame.groups {
            sim.set_collision_groups(groups);
        }
        {
            let mut ownership = sim.ownership_mut();
            for part in &frame.loses {
                ownership.owned.remove(part);
            }
            ownership.owned.extend(&frame.owns);
        }
        for part in frame.owns.iter().chain(&frame.loses) {
            self.smooth.forget(*part);
            self.poses.forget(*part);
        }
        for snap in &frame.snaps {
            match snap {
                // Put there by a script: no gliding back to where it was.
                Snap::Property { r, name, .. } if name == "CFrame" => self.smooth.forget(*r),
                Snap::Removed(r) => self.smooth.forget(*r),
                _ => {}
            }
        }
        self.client.apply(match frame.place {
            true => Down::Place(frame.snaps),
            false => Down::Ops(frame.snaps),
        });
        if let Some(StreamLook {
            paused,
            wanted,
            out,
        }) = frame.stream
        {
            self.client.apply(Down::Stream {
                paused,
                wanted,
                out,
            });
        }
        for placed in frame.settled {
            self.smooth.add(frame.frame, placed);
        }
        self.client.apply(Down::Rest {
            states: frame.states,
            tracks: frame.tracks,
            forwarded: frame.forwarded,
        });
    }

    /// Sends what this frame's `collect` left for the server.
    fn say(&mut self) {
        let mut said = Said {
            frame: self.frames,
            seen: self.clock.newest(),
            ..Said::default()
        };
        let mut news = false;
        for up in self.client.up.due(u64::MAX) {
            match up {
                Up::Packets(packets) => {
                    said.packets.extend(packets);
                }
                Up::Unreliable(packet, _) => {
                    self.post(false, write_word(&Word::Packet(packet)));
                }
                Up::Physics(_, poses) => self.poses.note(self.frames, poses),
                Up::Inputs(at, inputs, predicts) => {
                    self.post(false, write_word(&Word::Inputs(at, inputs, predicts)));
                }
                Up::Rest {
                    states,
                    tracks,
                    tools,
                    drive,
                    loaded,
                } => {
                    news = loaded && !self.told_loaded;
                    self.told_loaded |= loaded;
                    said.states = self.changed(states);
                    said.tracks = tracks;
                    said.tools = tools;
                    said.drive = drive;
                }
            }
        }
        said.overruled = std::mem::take(&mut self.client.overruled);
        if let Some(Beat { moving, settled }) = self.poses.beat(self.frames, BEAT) {
            said.settled = settled;
            for chunk in moving.chunks(POSES) {
                let word = Word::Poses {
                    at: self.frames,
                    seen: said.seen,
                    poses: chunk.to_vec(),
                };
                self.post(false, write_word(&word));
            }
        }
        self.post_said(said, news);
    }

    fn changed(&mut self, states: Vec<(Ref, State)>) -> Vec<(Ref, State)> {
        let all = self.frames >= self.refreshed + REFRESH;
        if all {
            self.refreshed = self.frames;
            self.states.clear();
        }
        (states.into_iter())
            .filter(|(humanoid, state)| self.states.insert(*humanoid, *state) != Some(*state))
            .collect()
    }

    /// `said` in as many messages as it takes; a call too big for any is
    /// dropped here, with a word about it, rather than have the server drop
    /// the player. `news`: goes out with nothing to say too, which is how the
    /// server learns that the place got here.
    fn post_said(&mut self, mut said: Said, news: bool) {
        let packets = std::mem::take(&mut said.packets);
        let mut size = 0;
        for packet in packets {
            let bytes = weight(&packet);
            if bytes > self.limits.message / 2 {
                self.notes.push(format!(
                    "A remote call of {} KB is too big for the server and wasn't sent",
                    bytes / 1024
                ));
                continue;
            }
            if size + bytes > CUT && !said.packets.is_empty() {
                let part = Said {
                    frame: said.frame,
                    seen: said.seen,
                    packets: std::mem::take(&mut said.packets),
                    ..Said::default()
                };
                self.post(true, write_word(&Word::Frame(Box::new(part))));
                size = 0;
            }
            size += bytes;
            said.packets.push(packet);
        }
        if news || !said.is_empty() {
            self.post(true, write_word(&Word::Frame(Box::new(said))));
        }
    }

    fn post(&mut self, reliable: bool, bytes: Vec<u8>) {
        self.out.push(Parcel { reliable, bytes });
    }

    /// What there is to send, in order.
    pub fn take_parcels(&mut self) -> Vec<Parcel> {
        std::mem::take(&mut self.out)
    }

    /// The player here does `action`, as [`crate::Session::act`] takes them
    /// for a local one. What only a server does is left.
    pub fn act(&mut self, action: Action) {
        crate::session::do_to(&mut self.client.sim, action);
    }

    pub fn sim(&self) -> &Simulation {
        &self.client.sim
    }

    pub fn sim_mut(&mut self) -> &mut Simulation {
        &mut self.client.sim
    }

    pub fn player(&self) -> Ref {
        self.client.player
    }

    /// Whether the place has arrived.
    pub fn loaded(&self) -> bool {
        self.client.loaded
    }

    /// The round trip to the server, in seconds, as the transport has it.
    pub fn set_ping(&mut self, seconds: f64) {
        self.ping = seconds;
        self.client.sim.set_network_ping(seconds);
    }

    /// A script here kicked this player, with the message to show.
    pub fn take_kicked(&mut self) -> Option<String> {
        self.kicked.take()
    }

    /// What the server's shop said since the last call.
    pub fn take_shop(&mut self) -> Vec<String> {
        std::mem::take(&mut self.shop)
    }

    /// Tells the server's shop about a purchase.
    pub fn tell_shop(&mut self, text: String) {
        self.post(true, write_word(&Word::Shop(text)));
    }

    /// What the player asked of the host through our interface.
    pub fn take_own_requests(&mut self) -> Vec<HostRequest> {
        self.client.sim.take_own_requests()
    }

    pub fn take_teleports(&mut self) -> Vec<Teleport> {
        super::super::teleports_of(&self.client.sim)
    }

    pub fn take_output(&mut self) -> Output {
        let mut output = self.client.sim.take_output();
        for note in self.notes.drain(..) {
            output.push_text(LineKind::Warn, note);
        }
        output
    }
}

/// About what a packet takes on the wire; its strings are what counts.
fn weight(packet: &Packet) -> usize {
    crate::remote_log::packet_size(packet)
}
