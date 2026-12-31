//! What of the server's world one player is sent: the services that
//! replicate, their own `PlayerGui`, and with `StreamingEnabled` the units
//! around their focus.

use rbx_dom::{Ref, Variant, WeakDom};
use rustc_hash::{FxHashSet, FxHashSet as HashSet};

use super::{
    face_channel, in_scope, in_scope_under, keep_area, replicates_not, Down, Node, Op, Snap,
    SERVER_ONLY, STREAM_EVERY, STREAM_FIRST, STREAM_KEEP,
};
use crate::sim::Simulation;
use crate::streaming::{self, Integrity, Kind, Settings};
use rbx_lua::server::To;

/// Whether the player has an instance already.
pub(super) type Has<'a> = &'a dyn Fn(Ref) -> bool;

pub(super) struct View {
    player: Ref,
    /// The player is on another machine: the source of scripts only the
    /// server runs stays here.
    away: bool,
    /// Their own character, held out of the join's snapshot for a frame: on
    /// Roblox it lands after ReplicatedFirst has started, so a loader there
    /// waiting on `CharacterAdded` sees it fire.
    pub(super) deferred: Option<Ref>,
    /// The place's snapshot has left the server (it may still be on the
    /// way).
    pub(super) sent_place: bool,
    /// With `StreamingEnabled`: what of Workspace they have.
    pub(super) stream: Option<Stream>,
}

/// Whether `instance` is a `Script` only servers run.
pub(super) fn servers_own(instance: &rbx_dom::Instance) -> bool {
    const CLIENT: u32 = 2;
    instance.class() == "Script"
        && instance.properties().get("RunContext") != Some(&Variant::Enum(CLIENT))
}

/// A client's side of instance streaming. The server decides (`have` is
/// what it sent); the link delivers ([`Down::Stream`]).
pub(super) struct Stream {
    pub(super) settings: Settings,
    /// The units (`streaming::unit_of`) it has.
    pub(super) have: HashSet<Ref>,
    /// `RequestStreamAroundAsync` calls for the next look.
    pub(super) requests: Vec<rbx_lua::server::StreamRequest>,
    /// The frame of the next full look at what to stream.
    pub(super) due: u64,
    /// Past the join's first look.
    pub(super) started: bool,
    /// Where the focus was lately and the areas asked for, each kept like
    /// the minimum radius until its frame (Opportunistic streams those
    /// out 5 s after the focus left, the rest beyond the target radius at
    /// once).
    pub(super) recent: Vec<([f32; 3], u64)>,
    pub(super) paused: bool,
    /// `Workspace.PersistentLoaded` fired on the client.
    pub(super) persistent_loaded: bool,
    pub(super) units: streaming::Units,
}

impl View {
    pub(super) fn new(player: Ref, streaming: Option<Settings>) -> View {
        View {
            player,
            away: false,
            deferred: None,
            sent_place: false,
            stream: streaming.map(|settings| Stream {
                settings,
                have: HashSet::default(),
                requests: Vec::new(),
                due: 0,
                started: false,
                recent: Vec::new(),
                paused: false,
                persistent_loaded: false,
                units: streaming::Units::default(),
            }),
        }
    }

    /// The view of a player on another machine.
    pub(super) fn away(player: Ref, streaming: Option<Settings>) -> View {
        View {
            away: true,
            ..View::new(player, streaming)
        }
    }

    /// The place as it reaches a new client: every replicated service's
    /// contents (its own character a frame later).
    pub(super) fn snap_place(&mut self, server: &Simulation, has: Has) -> Vec<Snap> {
        let roots: Vec<Ref> = {
            let dom = server.dom();
            dom.root_refs()
                .iter()
                .copied()
                .filter(|r| {
                    dom.get(*r).is_some_and(|i| {
                        !SERVER_ONLY.contains(&i.class()) && i.class() != "ReplicatedFirst"
                    })
                })
                .flat_map(|r| {
                    dom.get(r)
                        .map(|i| i.children().to_vec())
                        .unwrap_or_default()
                })
                .collect()
        };
        let own = match server
            .dom()
            .get(self.player)
            .map(|p| p.properties().get("Character"))
        {
            Some(Some(Variant::Ref(c))) if server.dom().in_tree(*c) => Some(*c),
            _ => None,
        };
        self.deferred = own;
        roots
            .into_iter()
            .filter(|r| Some(*r) != own)
            .filter_map(|root| self.snap(server, &Op::Tree(root, None), has))
            .collect()
    }

    /// `op` as it leaves the server for this client; `None` when it has
    /// nothing for it.
    pub(super) fn snap(&self, server: &Simulation, op: &Op, has: Has) -> Option<Snap> {
        match op {
            Op::Property(r, name) => self.snap_property(server, *r, name),
            Op::Tree(r, given) => self.snap_tree(server, *r, *given, has),
            Op::Removed(r) => Some(Snap::Removed(*r)),
            Op::Packet(out) => {
                let mine = match out.to {
                    To::Player(p) => p == self.player,
                    To::AllPlayers => true,
                    To::Server => false,
                };
                mine.then(|| Snap::Packet(out.packet.clone()))
            }
        }
    }

    fn snap_property(&self, server: &Simulation, r: Ref, name: &str) -> Option<Snap> {
        let sdom = server.dom();
        if !in_scope(&sdom, r, self.player) {
            return None;
        }
        let source = sdom.get(r)?;
        if face_channel(source.class(), name) {
            return None;
        }
        // Its driver set these, and would hear them again a trip later.
        if source.class() == "VehicleSeat"
            && matches!(name, "Throttle" | "ThrottleFloat" | "Steer" | "SteerFloat")
            && server.drives(self.player, r)
        {
            return None;
        }
        // Each peer reads a humanoid's floor off its own world.
        if source.class() == "Humanoid" && name == "FloorMaterial" {
            return None;
        }
        if self.away && name == "Source" && servers_own(source) {
            return None;
        }
        let value = if name == "Name" {
            Some(Variant::String(source.name().to_owned()))
        } else {
            source.properties().get(name).cloned()
        };
        let character = (source.class() == "Player" && name == "Character").then(|| {
            match source.properties().get("Character") {
                Some(Variant::Ref(c)) if sdom.get(*c).is_some() => Some(*c),
                _ => None,
            }
        });
        Some(Snap::Property {
            r,
            name: name.to_owned(),
            value,
            character,
        })
    }

    /// An instance added or moved on the server, with its subtree copied
    /// out when the client doesn't have it yet.
    fn snap_tree(&self, server: &Simulation, r: Ref, given: Option<Ref>, has: Has) -> Option<Snap> {
        let sdom = server.dom();
        if sdom.get(r).is_none() {
            let ((class, name), parent) = server
                .tombstone(r)
                .zip(given)
                .filter(|(_, p)| in_scope(&sdom, *p, self.player))?;
            return Some(Snap::Fleeting {
                r,
                class,
                name,
                parent,
            });
        }
        if !in_scope(&sdom, r, self.player) {
            return Some(Snap::Leave(r));
        }
        // The client's own Player was there from the start (`first_view`):
        // its contents still arrive with the place.
        let nodes = (r == self.player || !has(r)).then(|| self.nodes(server, &sdom, r));
        Some(Snap::Place {
            r,
            parent: sdom.parent(r),
            nodes,
        })
    }

    /// `r`'s subtree as this client gets it, one instance at a time, depth
    /// first: what is out of scope or streamed out left out.
    fn nodes(&self, server: &Simulation, sdom: &WeakDom, r: Ref) -> Vec<Node> {
        let characters = if self.stream.is_some() {
            streaming::characters(sdom)
        } else {
            HashSet::default()
        };
        let mut order = Vec::new();
        if !in_scope(sdom, r, self.player) {
            return order;
        }
        let mut stack = vec![r];
        while let Some(at) = stack.pop() {
            let Some(source) = sdom.get(at) else {
                continue;
            };
            // What holds it is in scope, or it wouldn't be here: only the
            // instance itself is left to ask about, not the way up from
            // each of a whole place's.
            if !in_scope_under(source, sdom.parent(at), self.player)
                || replicates_not(sdom, at)
                || self.streamed_out(sdom, server.db(), at, &characters)
            {
                continue;
            }
            let mut properties = source.properties().clone();
            if source.class() == "FaceControls" {
                properties.retain(|name, _| !face_channel(source.class(), name));
            }
            if self.away && servers_own(source) {
                properties.retain(|name, _| name != "Source");
            }
            order.push((
                at,
                source.class().to_owned(),
                source.name().to_owned(),
                sdom.parent(at),
                properties,
            ));
            stack.extend(source.children().iter().rev().copied());
        }
        order
    }

    /// Whether streaming keeps `r` from this client for now.
    fn streamed_out(
        &self,
        sdom: &WeakDom,
        db: &rbx_reflection::ReflectionDatabase,
        r: Ref,
        characters: &HashSet<Ref>,
    ) -> bool {
        self.stream.as_ref().is_some_and(|s| {
            streaming::unit_of(sdom, db, r, characters).is_some_and(|u| !s.have.contains(&u))
        })
    }

    /// Works out what of Workspace the client should have now: what to
    /// stream in (parents before children, persistent models first, then
    /// nearest first; `true` for a persistent one) and out. Answers the
    /// `RequestStreamAroundAsync` calls that came in.
    fn plan_stream(&mut self, server: &Simulation) -> (Vec<(Ref, bool)>, Vec<Ref>) {
        let Some(stream) = self.stream.as_mut() else {
            return Default::default();
        };
        let frame = server.frame();
        let requests = std::mem::take(&mut stream.requests);
        let full = frame >= stream.due;
        if !full && requests.is_empty() {
            return Default::default();
        }
        let first = !stream.started;
        let sdom = server.dom();
        let characters = streaming::characters(&sdom);
        let own = match sdom
            .get(self.player)
            .map(|p| p.properties().get("Character"))
        {
            Some(Some(Variant::Ref(c))) => Some(*c),
            _ => None,
        };
        let mut kept = std::mem::take(&mut stream.units);
        let streaming::Look {
            units,
            index: unit_set,
            grid,
            persistent,
        } = kept.get(&sdom, server.db(), self.player, &characters, &|model| {
            server.persistent_players(model)
        });
        let settings = stream.settings;
        let foci = streaming::foci(&sdom, self.player, &server.replication_foci(self.player));
        if full {
            // Right after the join only the minimum radius comes; the rest
            // of the target radius a moment later.
            stream.due = frame + if first { STREAM_FIRST } else { STREAM_EVERY };
            stream.started = true;
            // The integrity pause: the minimum radius around the character
            // isn't all here (what this look streams in lands for the next
            // one).
            stream.paused = !first
                && settings.integrity != Integrity::Disabled
                && streaming::character_root(&sdom, self.player).is_some_and(|f| {
                    let missing = grid.near(&[(f, settings.min)], |at| {
                        let u = &units[at];
                        u.kind == Kind::Spatial
                            && !stream.have.contains(&u.root)
                            && u.reach(f) <= settings.min
                    });
                    !missing.is_empty()
                });
            stream.recent.retain(|(_, until)| *until > frame);
            for focus in &foci {
                keep_area(&mut stream.recent, *focus, frame + STREAM_KEEP);
            }
        }
        // An area asked for comes in at once and is kept like the focus's
        // minimum radius for a while.
        for request in &requests {
            keep_area(&mut stream.recent, request.position, frame + STREAM_KEEP);
        }
        let mut areas: Vec<([f32; 3], f32)> = stream
            .recent
            .iter()
            .map(|(p, _)| (*p, settings.min))
            .collect();
        if full {
            let radius = if first { settings.min } else { settings.target };
            areas.extend(foci.iter().map(|f| (*f, radius)));
        }
        // A unit's ancestors that are units themselves (parts holding
        // parts): they come before it and stay while it does.
        let chain = |r: Ref| {
            let mut up = Vec::new();
            let mut at = sdom.parent(r);
            while let Some(p) = at {
                if unit_set.contains_key(&p) {
                    up.push(p);
                }
                at = sdom.parent(p);
            }
            up.reverse();
            up
        };
        // What the client has only goes when a look finds it beyond the
        // target radius with Opportunistic stream-out: otherwise it all
        // stays, and only what it hasn't got is measured.
        let keep_all = !full || !settings.opportunistic || foci.is_empty();
        // Only the units near an area, the persistent ones, its own
        // character and (unless it keeps them all) the ones it has at the
        // edge of the target radius can come out of the walk below as wanted
        // or going: the rest are left alone, in the same order (a city's
        // 100k units were measured on every look).
        let mut measured = grid.near(&areas, |at| !stream.have.contains(&units[at].root));
        if !keep_all {
            let has = |at: usize| stream.have.contains(&units[at].root);
            measured.extend(grid.beyond(&foci, settings.target, has));
        }
        measured.extend(own.and_then(|r| unit_set.get(&r)));
        if full {
            measured.extend(persistent);
        }
        measured.sort_unstable();
        measured.dedup();
        let mut wanted: Vec<(f32, Ref, bool)> = Vec::new();
        let mut going = FxHashSet::default();
        for unit in measured.into_iter().map(|at| &units[at]) {
            let has = stream.have.contains(&unit.root);
            if has && keep_all {
                continue;
            }
            let persistent = unit.kind == Kind::Persistent;
            if has {
                let stays = Some(unit.root) == own
                    || persistent
                    || foci.iter().any(|f| unit.reach(*f) <= settings.target)
                    || areas.iter().any(|(c, radius)| unit.reach(*c) <= *radius);
                if !stays {
                    going.insert(unit.root);
                }
                continue;
            }
            let reach = areas
                .iter()
                .map(|(c, radius)| (unit.reach(*c), *radius))
                .filter(|(d, radius)| d <= radius)
                .map(|(d, _)| d)
                .fold(f32::INFINITY, f32::min);
            if Some(unit.root) == own {
                // Its own character always; on the join it lands by itself.
                if first {
                    stream.have.insert(unit.root);
                } else {
                    wanted.push((-1.0, unit.root, false));
                }
            } else if (persistent && full) || reach.is_finite() {
                wanted.push((if persistent { -2.0 } else { reach }, unit.root, persistent));
            }
        }
        // What the server took away goes by the server's own changes.
        stream.have.retain(|r| unit_set.contains_key(r));
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut order = Vec::new();
        for (_, root, persistent) in wanted {
            for r in chain(root) {
                if stream.have.insert(r) {
                    order.push((r, persistent));
                }
            }
            if stream.have.insert(root) {
                order.push((root, persistent));
            }
        }
        // Only a look streams anything out: between looks all it has stays,
        // and so does a part holding one that does.
        let holds_one_staying = |root: Ref| {
            let mut inner = vec![root];
            while let Some(children) = inner.pop().and_then(|r| Some(sdom.get(r)?.children())) {
                let stays = |r| stream.have.contains(r) && !going.contains(r);
                if children.iter().any(stays) {
                    return true;
                }
                inner.extend(children);
            }
            false
        };
        let out: Vec<Ref> = going
            .iter()
            .copied()
            .filter(|r| !holds_one_staying(*r))
            .collect();
        for r in &out {
            stream.have.remove(r);
        }
        for request in requests {
            server.stream_request_done(request.id);
        }
        stream.units = kept;
        (order, out)
    }

    /// One look at what to stream after the server's frame, as it leaves
    /// for this client; `None` without streaming.
    pub(super) fn snap_stream(&mut self, server: &Simulation) -> Option<Down> {
        self.stream.as_ref()?;
        let (order, out) = self.plan_stream(server);
        let paused = self.stream.as_ref()?.paused;
        let sdom = server.dom();
        let wanted = order
            .into_iter()
            .map(|(r, persistent)| {
                let snap = Snap::StreamIn {
                    r,
                    parent: sdom.parent(r),
                    nodes: self.nodes(server, &sdom, r),
                };
                (snap, persistent)
            })
            .collect();
        Some(Down::Stream {
            paused,
            wanted,
            out,
        })
    }
}
