//! A simulation's part in Server Authority (see [`crate::authority`]): the
//! server running each player's character from their inputs, a client
//! predicting what is near its character and rolling back to the server's
//! state when it got it wrong.

use std::collections::HashSet;

use rbx_dom::{Ref, Variant};
use rbx_lua::server::{Event, Mispredicted};

use super::{Role, Simulation};
use crate::authority::{self, Inputs, Snapshot, Steer, OFF, ON};
use crate::sim::Placed;
use crate::FRAME_HZ;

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
    }

    pub(crate) fn server_authority(&self) -> bool {
        self.shared.borrow().prediction.on
    }

    /// The frame's simulation phase: the `BindToSimulation` functions due,
    /// reading the time the step started at (the golden's
    /// `sim_time_behind_heartbeat`: a frame behind what Heartbeat then
    /// reads). A Server Authority client's controls are its inputs once
    /// they ran.
    pub(super) fn simulation_phase(&mut self, started: f64, dt: f64, resimulating: bool) {
        self.vm.set_time(started);
        self.simulating = true;
        let changes = self.vm.simulate(self.frame, dt, resimulating);
        self.vm.set_time(self.time());
        self.apply(changes);
        self.simulating = false;
        let client = {
            let shared = self.shared.borrow();
            shared.prediction.on && shared.prediction.client
        };
        if client && !resimulating {
            self.ran = self.inputs();
        }
    }

    /// A Server Authority server notes the parts its scripts move outside
    /// the simulation phase: those are put on the clients predicting them
    /// as they are (see [`Self::reconcile`]).
    pub(super) fn note_script_moves(&mut self, changes: &[rbx_dom::Change]) {
        if self.role != Role::Server || self.simulating || !self.server_authority() {
            return;
        }
        for change in changes {
            if let rbx_dom::Change::Property { referent, name } = change {
                if matches!(
                    name.as_str(),
                    "CFrame" | "Position" | "Orientation" | "AssemblyLinearVelocity" | "Velocity"
                ) {
                    self.script_moved.insert(*referent);
                }
            }
        }
    }

    /// Starts the server's next frame of script moves.
    pub(crate) fn clear_script_moves(&mut self) {
        self.script_moved.clear();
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
        let mut snapshot = self.snapshot(instances);
        snapshot.moved_by_script = instances.iter().any(|r| self.script_moved.contains(r));
        snapshot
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
                let [x, y, z] = crate::humanoid::vector(&dom, self.db, part, name).map(|c| c as f32);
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
        drop(dom);
        let shared = self.shared.borrow();
        snapshot.characters = instances
            .iter()
            .filter_map(|r| shared.humanoids.characters.get(r).cloned())
            .collect();
        snapshot
    }

    /// A client's predicted set for this frame: its character and the
    /// unanchored assemblies within reach of it, plus those set `On`, less
    /// those set `Off`. Returns the instances, for the server.
    pub(crate) fn predict(&mut self) -> Vec<Ref> {
        let character = self.local_player().and_then(|(_, c)| c);
        let assemblies = self.world.unanchored();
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
        let mut parts: HashSet<Ref> = HashSet::new();
        let mut roots: HashSet<Ref> = HashSet::new();
        for assembly in &assemblies {
            let modes: Vec<u32> = assembly.iter().filter_map(|p| mode(*p)).collect();
            let on = if modes.contains(&OFF) {
                false
            } else if modes.contains(&ON) {
                true
            } else {
                let own = character.is_some_and(|c| {
                    assembly.iter().any(|p| descends(&dom, *p, c))
                });
                own || root.is_some_and(|(_, at)| {
                    part_position(&dom, assembly[0]).is_some_and(|p| {
                        let d: f64 = (0..3).map(|i| (p[i] - at[i]).powi(2)).sum();
                        d.sqrt() <= authority::RADIUS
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
    /// predicted otherwise, it goes back to the server's state there
    /// (`Rollback`), replays the frames since with the inputs it had
    /// (`IsResimulating`) and reports what it got wrong (`Misprediction`).
    pub(crate) fn reconcile(&mut self, frame: u64, server: &Snapshot) {
        let Some(mine) = self.predictor.predicted(frame).cloned() else {
            return;
        };
        // A server script moved it: the client takes the server's state and
        // catches up to its own frame unseen, no Rollback, no binding run
        // again (the golden's `teleport.*`).
        if server.moved_by_script {
            self.restore(&mine, server);
            self.resimulate(frame, false);
            return;
        }
        let roots = self.shared.borrow().prediction.roots.clone();
        let found = authority::mismatches(&mine, server, &roots);
        if found.is_empty() {
            self.predictor.checked(frame);
            return;
        }
        let started = std::time::Instant::now();
        self.restore(&mine, server);
        let at = frame as f64 / FRAME_HZ;
        self.fire(Event::RunService("Rollback", vec![at]));
        self.resimulate(frame, true);
        let instances: Vec<Mispredicted> = found
            .into_iter()
            .map(|m| Mispredicted {
                instance: m.instance,
                properties: m.properties,
            })
            .collect();
        let took = started.elapsed().as_secs_f64();
        let changes = self.vm.fire_misprediction(at, &instances, took);
        self.apply(changes);
    }

    /// Replays the frames predicted after `frame` from the state put back
    /// there, with the inputs each ran with, and the bound functions too
    /// when `bindings`.
    fn resimulate(&mut self, frame: u64, bindings: bool) {
        let current = self.frame;
        self.resimulating = true;
        for (f, inputs) in self.predictor.after(frame) {
            if f > current {
                break;
            }
            self.frame = f;
            self.vm.set_time(self.time());
            self.replay(&inputs);
            if bindings {
                self.simulation_phase((f - 1) as f64 / FRAME_HZ, 1.0 / FRAME_HZ, true);
            }
            self.physics_step();
            self.keep_frame(inputs);
        }
        self.resimulating = false;
        self.frame = current;
        self.vm.set_time(self.time());
        self.predictor.checked(frame);
    }

    /// A frame's inputs put back on the client for a resimulated frame:
    /// no events.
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
