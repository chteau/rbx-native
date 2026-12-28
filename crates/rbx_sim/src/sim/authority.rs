//! A simulation's part in Server Authority (see [`crate::authority`]): the
//! server running each player's character from their inputs, a client
//! predicting what is near its character and rolling back to the server's
//! state when it got it wrong.

use rbx_dom::{Ref, Variant};
use rustc_hash::FxHashSet as HashSet;

use super::{Role, Simulation};
use crate::authority::{self, Inputs, Snapshot, Steer, OFF, ON};
use crate::sim::Placed;

mod stats;
mod stitch;

/// Where an instance keeps its attributes.
const ATTRIBUTES: &str = "AttributesSerialize";

impl Simulation {
    /// `Workspace.AuthorityMode` is `Server` in this place.
    pub(crate) fn authority_mode_server(&self) -> bool {
        let dom = self.dom.borrow();
        let workspace = dom
            .root_refs()
            .iter()
            .filter_map(|r| dom.get(*r))
            .find(|i| i.class() == "Workspace");
        matches!(
            workspace.and_then(|w| w.properties().get("AuthorityMode")),
            Some(Variant::Enum(0))
        )
    }

    pub(crate) fn set_server_authority(&mut self, on: bool) {
        let mut shared = self.shared.borrow_mut();
        shared.prediction.on = on;
        shared.prediction.client = self.role == Role::Client;
        shared.ownership.server_authority = on;
        drop(shared);
        self.vm.set_server_authority(on);
        if on && self.role == Role::Server {
            authority::trim_all(&mut self.dom.borrow_mut());
        }
    }

    pub(crate) fn server_authority(&self) -> bool {
        self.shared.borrow().prediction.on
    }

    /// The frame's simulation phase: the `BindToSimulation` functions due,
    /// reading the time the step started at (the golden's
    /// `sim_time_behind_heartbeat`: a frame behind what Heartbeat then
    /// reads). A Server Authority client's controls are its inputs once
    /// they ran.
    pub(super) fn simulation_phase(&mut self, started: f64, dt: f64) {
        self.vm.set_time(started);
        let changes = self.vm.simulate(self.frame, dt);
        self.vm.set_time(self.time());
        self.apply(changes);
        let (on, client) = {
            let shared = self.shared.borrow();
            (shared.prediction.on, shared.prediction.client)
        };
        if !on {
            return;
        }
        // Both sides walk this frame with what was asked for by now: the
        // server is sent the same (the golden's `walk_server_after_client`).
        self.shared.borrow_mut().humanoids.read_moves();
        self.note_made(client);
        if client {
            self.ran = self.inputs();
        }
    }

    /// The inputs this frame ran with (see [`Self::simulation_phase`]).
    pub(crate) fn take_ran(&mut self) -> Inputs {
        std::mem::take(&mut self.ran)
    }

    /// Moves a client's clock to `frame` without simulating: a Server
    /// Authority client runs on the server's frames, ahead by its lead.
    pub(crate) fn jump_to_frame(&mut self, frame: u64) {
        self.frame = frame;
        self.vm.set_time(self.time());
    }

    /// The server's side of a player's frame: their character steered and
    /// their `InputAction`s set as their client had them.
    pub(crate) fn apply_inputs(&mut self, player: Ref, inputs: &Inputs) {
        if let Some(steer) = inputs.steer {
            let own = {
                let dom = self.dom.borrow();
                let character = crate::humanoid::reference(&dom, player, "Character");
                character.is_some() && dom.parent(steer.humanoid) == character
            };
            if own {
                self.steer(&steer);
            }
        }
        let actions: Vec<_> = {
            let dom = self.dom.borrow();
            inputs
                .actions
                .iter()
                .filter(|(action, _)| descends(&dom, *action, player))
                .cloned()
                .collect()
        };
        if !actions.is_empty() {
            let changes = self.vm.set_input_action_states(&actions, false);
            self.apply(changes);
        }
    }

    fn steer(&mut self, steer: &Steer) {
        let mut dom = self.dom.borrow_mut();
        let mut shared = self.shared.borrow_mut();
        shared
            .humanoids
            .steer_input(&mut dom, self.db, steer.humanoid, steer.direction);
        if steer.jump {
            let _ = dom.set_property(steer.humanoid, "Jump", Variant::Bool(true));
        }
        drop(shared);
        if let Some(yaw) = steer.facing {
            self.facing.push((steer.humanoid, yaw));
        }
    }

    /// The server's state of `instances` (what a client said it predicts).
    pub(crate) fn authoritative(&self, instances: &[Ref]) -> Snapshot {
        self.snapshot(instances)
    }

    fn snapshot(&self, instances: &[Ref]) -> Snapshot {
        let mut snapshot = Snapshot::default();
        let parts: Vec<Ref> = instances
            .iter()
            .copied()
            .filter(|r| self.world.is_part(*r))
            .collect();
        let dom = self.dom.borrow();
        for part in parts {
            let Some(Variant::CFrame(cframe)) =
                dom.get(part).and_then(|i| i.properties().get("CFrame"))
            else {
                continue;
            };
            let v = |name| {
                let [x, y, z] =
                    crate::humanoid::vector(&dom, self.db, part, name).map(|c| c as f32);
                rbx_dom::Vector3Data { x, y, z }
            };
            snapshot.poses.insert(
                part,
                Placed {
                    part,
                    cframe: *cframe,
                    linear: v("AssemblyLinearVelocity"),
                    angular: v("AssemblyAngularVelocity"),
                },
            );
        }
        for r in instances {
            if let Some(instance) = dom.get(*r) {
                let blob = instance.properties().get(ATTRIBUTES).cloned();
                snapshot.attributes.insert(*r, blob);
            }
        }
        drop(dom);
        let shared = self.shared.borrow();
        snapshot.characters = instances
            .iter()
            .filter_map(|r| shared.humanoids.characters.get(r).cloned())
            .collect();
        snapshot
    }

    /// A client's predicted set for this frame: its character and the
    /// unanchored assemblies within its radius (see
    /// [`authority::Radius`]), plus those set `On`, less those set `Off`. Returns the instances, for the server.
    pub(crate) fn predict(&mut self) -> Vec<Ref> {
        let character = self.local_player().and_then(|(_, c)| c);
        let assemblies = self.world.unanchored();
        let radius = self.radius.studs();
        let dom = self.dom.borrow();
        let mut shared = self.shared.borrow_mut();
        let shared = &mut *shared;
        let root = character.and_then(|model| {
            let c = shared
                .humanoids
                .characters
                .values()
                .find(|c| c.model == model)?;
            Some((c.humanoid, part_position(&dom, c.root)?))
        });
        let mode = |part: Ref| {
            let mut at = Some(part);
            while let Some(r) = at {
                if let Some(mode) = shared.prediction.modes.get(&r) {
                    return Some(*mode);
                }
                at = dom.parent(r);
            }
            None
        };
        let mut parts: HashSet<Ref> = HashSet::default();
        let mut roots: HashSet<Ref> = HashSet::default();
        for assembly in &assemblies {
            let modes: Vec<u32> = assembly.iter().filter_map(|p| mode(*p)).collect();
            let on = if modes.contains(&OFF) {
                false
            } else if modes.contains(&ON) {
                true
            } else {
                let own = character.is_some_and(|c| assembly.iter().any(|p| descends(&dom, *p, c)));
                own || root.is_some_and(|(_, at)| {
                    part_position(&dom, assembly[0]).is_some_and(|p| {
                        let d: f64 = (0..3).map(|i| (p[i] - at[i]).powi(2)).sum();
                        d.sqrt() <= radius
                    })
                })
            };
            if on {
                parts.extend(assembly.iter().copied());
                let root = assembly
                    .iter()
                    .copied()
                    .find(|p| dom.get(*p).is_some_and(|i| i.name() == "HumanoidRootPart"))
                    .unwrap_or(assembly[0]);
                roots.insert(root);
            }
        }
        // What scripts see predicted: each assembly's root, its model and
        // humanoid, and what was set `On` (a folder too); the other parts
        // follow their root (the golden: the root `Predicted`, the head
        // `None`).
        let mut instances: HashSet<Ref> = roots.clone();
        instances.extend(
            shared
                .prediction
                .modes
                .iter()
                .filter(|(r, m)| **m == ON && dom.get(**r).is_some())
                .map(|(r, _)| *r),
        );
        for part in &parts {
            if let Some(model) = dom
                .parent(*part)
                .filter(|m| dom.get(*m).is_some_and(|i| i.class() == "Model"))
            {
                instances.insert(model);
                for child in dom.get(model).map(|i| i.children()).unwrap_or_default() {
                    if dom.get(*child).is_some_and(|i| i.class() == "Humanoid") {
                        instances.insert(*child);
                    }
                }
            }
        }
        let mut list: Vec<Ref> = instances.union(&parts).copied().collect();
        list.sort();
        shared.ownership.owned = parts;
        shared.prediction.predicted = instances;
        shared.prediction.roots = roots;
        list
    }

    /// Every instance a client predicts: its parts too.
    fn predicted_instances(&self) -> Vec<Ref> {
        let shared = self.shared.borrow();
        let mut list: Vec<Ref> = shared
            .prediction
            .predicted
            .union(&shared.ownership.owned)
            .copied()
            .collect();
        list.sort();
        list
    }

    /// A client's controls as they stand, for its next frame.
    pub(crate) fn inputs(&mut self) -> Inputs {
        let Some((player, character)) = self.local_player() else {
            return Inputs::default();
        };
        let steer = character.and_then(|model| {
            let dom = self.dom.borrow();
            let shared = self.shared.borrow();
            let c = shared
                .humanoids
                .characters
                .values()
                .find(|c| c.model == model)?;
            let facing = shared
                .humanoids
                .rotation_camera_relative
                .then(|| crate::input::camera_facing(&dom, player))
                .flatten()
                .map(|(_, yaw)| yaw);
            Some(Steer {
                humanoid: c.humanoid,
                direction: c.move_dir(),
                jump: matches!(
                    dom.get(c.humanoid).and_then(|i| i.properties().get("Jump")),
                    Some(Variant::Bool(true))
                ),
                facing,
            })
        });
        Inputs {
            steer,
            actions: self.vm.input_action_states(player),
        }
    }

    /// Keeps the frame a client just predicted, run with `inputs`.
    pub(crate) fn keep_frame(&mut self, inputs: Inputs) {
        let instances = self.predicted_instances();
        let snapshot = self.snapshot(&instances);
        self.predictor.keep(self.frame, inputs, snapshot);
    }

    /// The server's state for frame `frame` reaches a client: if it
    /// predicted otherwise, it goes back to the server's state there and
    /// replays the frames since with the inputs each ran with, physics
    /// only. Scripts don't see it: the real client fired no `Rollback` or
    /// `Misprediction` and ran no bound function again, for a server
    /// script's teleport, a server-only binding's launch or a client-only
    /// binding's push, which it did put back (the golden's `teleport.*`,
    /// `impulse.*`, `push.*` and `push_client_dz_later`). What its bound
    /// functions made by that frame goes, the server's copy standing in for
    /// it if the server made it too (instance stitching).
    pub(crate) fn reconcile(&mut self, frame: u64, server: &Snapshot) {
        for own in self.predictor.settle_made(frame, &server.created) {
            self.drop_made(own);
        }
        self.stitch_arrived();
        let Some(mine) = self.predictor.predicted(frame).cloned() else {
            return;
        };
        let roots = self.shared.borrow().prediction.roots.clone();
        let (checked, wrong) = authority::compare(&mine, server, &roots);
        self.predictor.tally.checked(frame, checked, wrong.len());
        if !wrong.is_empty() {
            let misprediction = self.misprediction(frame, &wrong, &mine, server);
            self.predictor.tally.mispredicted(misprediction);
            self.restore(&mine, server);
            self.resimulate(frame);
        }
        self.predictor.checked(frame);
    }

    /// Replays the frames predicted after `frame` from the state put back
    /// there, with the inputs each ran with.
    fn resimulate(&mut self, frame: u64) {
        let started = rbx_lua::profiler::thread_cpu();
        let current = self.frame;
        self.resimulating = true;
        let mut steps = 0;
        for (f, inputs) in self.predictor.after(frame) {
            if f > current {
                break;
            }
            self.frame = f;
            self.replay(&inputs);
            self.physics_step();
            self.keep_frame(inputs);
            steps += 1;
        }
        self.resimulating = false;
        self.frame = current;
        self.predictor.tally.resimulated(current, steps);
        let spent = (rbx_lua::profiler::thread_cpu() - started)
            .saturating_sub(self.world.take_solver_cpu());
        self.radius.spend(spent.as_secs_f64());
    }

    /// A frame's inputs put back on the client for a replayed frame: no
    /// events.
    fn replay(&mut self, inputs: &Inputs) {
        if let Some(steer) = &inputs.steer {
            self.steer(steer);
        }
        let changes = self.vm.set_input_action_states(&inputs.actions, true);
        self.apply(changes);
    }

    /// The predicted state goes back to the server's at a frame: its
    /// poses and controllers, and for what it said nothing of, what this
    /// client had then.
    fn restore(&mut self, mine: &Snapshot, server: &Snapshot) {
        let mut poses: Vec<Placed> = server.poses.values().copied().collect();
        poses.extend(
            mine.poses
                .values()
                .filter(|p| !server.poses.contains_key(&p.part))
                .copied(),
        );
        // Each part's pose moves its whole assembly: the roots go last, so
        // theirs is where each assembly ends up.
        let roots = self.shared.borrow().prediction.roots.clone();
        poses.sort_by_key(|p| roots.contains(&p.part));
        for placed in &poses {
            self.put_part(placed);
            if roots.contains(&placed.part) {
                self.world.set_velocity(placed.part, placed.linear, false);
                self.world.set_velocity(placed.part, placed.angular, true);
            }
        }
        {
            let mut dom = self.dom.borrow_mut();
            for (r, blob) in &server.attributes {
                let differs = mine
                    .attributes
                    .get(r)
                    .is_some_and(|m| !authority::same_attributes(m, blob));
                if differs && dom.get(*r).is_some() {
                    let blob = blob.clone().unwrap_or(Variant::String(String::new()));
                    let _ = dom.set_property(*r, ATTRIBUTES, blob);
                }
            }
        }
        let mut shared = self.shared.borrow_mut();
        let theirs = server.characters.iter();
        let mine_only = mine
            .characters
            .iter()
            .filter(|c| !server.characters.iter().any(|s| s.humanoid == c.humanoid));
        for c in theirs.chain(mine_only) {
            shared.humanoids.characters.insert(c.humanoid, c.clone());
        }
    }
}

fn descends(dom: &rbx_dom::WeakDom, r: Ref, ancestor: Ref) -> bool {
    let mut at = dom.parent(r);
    while let Some(parent) = at {
        if parent == ancestor {
            return true;
        }
        at = dom.parent(parent);
    }
    false
}

fn part_position(dom: &rbx_dom::WeakDom, part: Ref) -> Option<[f64; 3]> {
    match dom.get(part)?.properties().get("CFrame") {
        Some(Variant::CFrame(cf)) => {
            Some([cf.position.x, cf.position.y, cf.position.z].map(f64::from))
        }
        _ => None,
    }
}
