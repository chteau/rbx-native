//! The world the player is in: this machine's own session, or a seat in
//! someone else's. And what a new one of our own is made from.

use std::sync::Arc;
use std::time::Duration;

use rbx_dom::{Variant, WeakDom};
use rbx_lua::server::{Services, Teleports, UserSettings};
use rbx_multiplayer::Seat;
use rbx_sim::own::Own;
use rbx_sim::replay::Action;
use rbx_sim::{GuestSetup, Peer, Session, Simulation};

use super::{read_place, session};
use crate::store::Shut;
use crate::together::Mode;

const US: Peer = Peer::Client(0);

pub(super) enum World {
    Here(Box<Session>),
    There(Box<Seat>),
}

impl World {
    pub fn act(&mut self, action: Action) {
        match self {
            World::Here(session) => session.act(US, action),
            World::There(seat) => seat.guest_mut().act(action),
        }
    }

    /// One step of a world nobody else is in.
    pub fn step(&mut self) {
        match self {
            World::Here(session) => session.step(),
            World::There(seat) => seat.idle(),
        }
    }

    /// Whether the player is in it.
    pub fn ready(&self) -> bool {
        match self {
            World::Here(session) => !session.joining(),
            World::There(seat) => seat.guest().loaded(),
        }
    }

    /// Why the player couldn't come in.
    pub fn take_failure(&mut self) -> Option<String> {
        match self {
            World::Here(session) => session.take_join_failures().into_iter().next(),
            World::There(_) => None,
        }
    }

    pub fn take_kicked(&mut self) -> Option<String> {
        match self {
            World::Here(session) => session.kicked.pop().map(|(_, message)| message),
            World::There(_) => None,
        }
    }

    pub fn sim_mut(&mut self) -> Option<&mut Simulation> {
        match self {
            World::Here(session) => session.sim_mut(US),
            World::There(seat) => Some(seat.guest_mut().sim_mut()),
        }
    }

    pub fn take_output(&mut self) -> Vec<String> {
        match self {
            World::Here(session) => (session.take_output().into_iter())
                .flat_map(|(_, output)| output.lines().to_vec())
                .collect(),
            World::There(seat) => seat.guest_mut().take_output().lines().to_vec(),
        }
    }

    /// Lets scripts save and go. Whoever else is there still is.
    pub fn shutdown(&mut self) {
        match self {
            World::Here(session) => session.shutdown(),
            World::There(seat) => seat.leave(),
        }
    }
}

/// What the screen and the player's settings are, for every world to come.
#[derive(Default)]
pub(super) struct Stay {
    viewport: Option<[f32; 2]>,
    insets: Option<[f32; 4]>,
    pub settings: UserSettings,
}

impl Stay {
    pub fn new(settings: UserSettings) -> Stay {
        Stay {
            settings,
            ..Stay::default()
        }
    }

    pub fn note(&mut self, action: &Action) {
        match action {
            Action::Viewport(size) => self.viewport = Some(*size),
            Action::SafeInsets(insets) => self.insets = Some(*insets),
            Action::UserSettings(settings) => self.settings = settings.clone(),
            _ => {}
        }
    }

    pub fn apply(&self, mut act: impl FnMut(Action)) {
        if let Some(size) = self.viewport {
            act(Action::Viewport(size));
        }
        if let Some(insets) = self.insets {
            act(Action::SafeInsets(insets));
        }
        act(Action::UserSettings(self.settings.clone()));
    }
}

/// Where the player starts, and comes back to from someone else's game.
pub(super) struct Home {
    pub services: Services,
    pub own: Own,
    pub stay: Stay,
    pub name: String,
    pub user_id: i64,
    pub place: Option<Place>,
}

/// What to start over from.
pub(super) enum Place {
    /// The game's file.
    Game(Vec<u8>),
    /// What is behind the menu while no server has the player.
    Lobby(Box<WeakDom>),
}

/// When a place that has just started is likely done being read in: a small
/// one, a big one, and one on a slow machine.
const LOADED: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(30),
];

impl Home {
    /// Runs `dom` here, with the player on the way in.
    pub fn play(&self, dom: WeakDom) -> Result<World, String> {
        let mut session = session(dom, self.services.clone())?;
        session.set_own(self.own.clone());
        session.act(US, Action::UserSettings(self.stay.settings.clone()));
        session.start();
        session.join_later(&self.name, self.user_id, None);
        rbx_sim::heap::trim_after(&LOADED);
        Ok(World::Here(Box::new(session)))
    }

    /// The first world of a game played with others. `dom` is what is in
    /// the file `bytes`.
    pub fn open(&mut self, mut dom: WeakDom, bytes: Vec<u8>, mode: Mode) -> Result<World, String> {
        if mode == Mode::Server {
            to_lobby(&mut dom);
            // Nothing of the game's runs in it.
            self.services.data_file = None;
            self.place = Some(Place::Lobby(Box::new(dom.clone())));
        } else {
            self.place = Some(Place::Game(bytes));
        }
        self.play(dom)
    }

    /// Our own world again, from the start.
    pub fn again(&self) -> Result<World, String> {
        self.play(match &self.place {
            Some(Place::Game(bytes)) => read_place(bytes)?,
            Some(Place::Lobby(dom)) => WeakDom::clone(dom),
            None => return Err("there is no game to go back to".into()),
        })
    }

    /// What a seat in someone else's game starts with.
    pub fn guest(&self) -> GuestSetup {
        GuestSetup {
            own: Some(self.own.clone()),
            services: Some(Services {
                device: self.services.device,
                teleports: Teleports::Nowhere,
                shop: self.services.shop.clone(),
                ..Services::default()
            }),
            fetcher: Some(Arc::new(Shut)),
            user: Some(self.stay.settings.clone()),
            ..GuestSetup::default()
        }
    }
}

/// Leaves the game's sky and light, and nothing that runs or that a server
/// would have the say over.
fn to_lobby(place: &mut WeakDom) {
    for service in place.root_refs().to_vec() {
        let Some(instance) = place.get(service) else {
            continue;
        };
        let class = instance.class().to_owned();
        let children = instance.children().to_vec();
        match class.as_str() {
            "Lighting" => continue,
            "Players" => {
                let _ = place.set_property(service, "CharacterAutoLoads", Variant::Bool(false));
            }
            // The folders themselves are part of the service.
            "StarterPlayer" => {
                for folder in children {
                    let inside = place.get(folder).map(|i| i.children().to_vec());
                    for child in inside.unwrap_or_default() {
                        place.remove(child);
                    }
                }
                continue;
            }
            _ => {}
        }
        for child in children {
            place.remove(child);
        }
        if class == "Workspace" {
            place.new_instance("Terrain", "Terrain", Some(service));
        }
    }
    place.take_changes();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lobby_keeps_the_sky_and_runs_nothing() {
        let mut place = rbx_sim::conformance::bare_place();
        let service = |place: &WeakDom, class: &str| {
            let mut roots = place.root_refs().iter().copied();
            roots.find(|r| place.get(*r).unwrap().class() == class)
        };
        let lighting = service(&place, "Lighting").unwrap();
        place.new_instance("Sky", "Sky", Some(lighting));
        let first = service(&place, "ReplicatedFirst").unwrap();
        place.new_instance("LocalScript", "Loader", Some(first));
        to_lobby(&mut place);

        assert_eq!(place.get(lighting).unwrap().children().len(), 1);
        assert!(place.get(first).unwrap().children().is_empty());
        let players = service(&place, "Players").unwrap();
        let loads = place.get(players).unwrap().properties();
        assert_eq!(loads.get("CharacterAutoLoads"), Some(&Variant::Bool(false)));
        let workspace = service(&place, "Workspace").unwrap();
        assert_eq!(place.get(workspace).unwrap().children().len(), 1);
    }
}
