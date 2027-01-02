//! Rigid-body physics on Rapier: the workspace's parts, glued into
//! assemblies by their rigid joints, stepped at Roblox's 240 Hz.
//!
//! What stands in for what (see `docs/research/local-run/PLAN.md`):
//! - an assembly (parts joined by `WeldConstraint`, `Weld`, `Motor6D`,
//!   any other `JointInstance`) is one rigid body; a joint holds its parts
//!   where they stood when the world was built, `C0`/`C1` aren't re-solved;
//! - each part is one collider on that body: a box, a ball, a cylinder or
//!   a convex hull for the wedges; a `MeshPart` per its `CollisionFidelity`
//!   (`mesh.rs`); `TrussPart` and the CSG classes collide as their `Size` box;
//! - friction and elasticity of a contact are the pairwise weighted average
//!   the `PhysicalProperties` docs give, done in a contact hook;
//! - constraints and movers are in `constraints.rs`.

mod apart;
mod bounce;
mod character;
mod constraints;
pub(crate) mod mesh;

/// Gives each of `parts` (`MeshPart`s) the mesh `(vertices, triangles)` to
/// collide as, decomposed once: the busy-place test and bench, whose place
/// has no mesh assets to load. Set before the simulations start.
pub fn share_mesh(parts: &[Ref], vertices: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) {
    mesh::share(parts, vertices, triangles);
}
pub(crate) mod part;
mod pieces;
mod pool;
mod posed;
#[cfg(test)]
mod tests;
mod union;
mod warm;

pub(crate) use mesh::warm_mesh;
pub(crate) use warm::warm_model;
pub use warm::{warm, warm_storages, Warming};

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Mutex;

use rapier3d::prelude::*;
use rbx_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};
use rbx_lua::server::{
    CollisionGroups, Physics, QueryFilter, QueryHit, QueryShape, TerrainOp, TerrainReply,
};
use rbx_reflection::ReflectionDatabase;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

pub(crate) use apart::is_no_collision;
pub use character::{Drive, DriveMode, Floor, SwimDrive, FLOOR_REACH};
pub(crate) use constraints::is_constraint;
pub use part::Shape;
use part::{Joint, PartData};

use crate::spatial::Spatial;

/// Roblox's physics rate: four solver steps per 60 Hz frame.
pub const PHYSICS_HZ: f64 = 240.0;

/// Spin lost per second, exponentially (the Damping golden: 10 rad/s
/// falls to 9.019 in 2 s). Roblox applies no linear damping.
const ANGULAR_DAMPING: Real = 0.052;

/// Approach speed (studs/s) above which a contact counts as an impact,
/// solved at one point so the bounce adds no spin (the BoxBounce golden).
const IMPACT_SPEED: Real = 1.5;
/// A free body meeting something faster than this takes three quarters of
/// its free frame's gravity kick before it bounces; a slower one settles
/// (TouchedOrder's clean passes bounce for bounce, SurfaceMix, BoxBounce,
/// RestingContact).
const KICKED_IMPACT: Real = 6.0;
const IMPACT_KICK: Real = 0.75;
const FRAME: Real = 1.0 / 60.0;
/// A body deeper than this in something is put back out at once, to
/// `RESTING_DEPTH`: Roblox resolves a deep overlap within the frame (a block
/// made 6 studs into a slab is out 5.89 studs one frame later, two that
/// share 1.5 studs part by 1.45; SleepPile), while shallow resting contacts
/// stay soft (BoxStack).
const DEEP_OVERLAP: Real = 0.25;
const RESTING_DEPTH: Real = 0.05;
/// Below this speed (studs/s, at the body's farthest point) for half a
/// second, a body sleeps: frictionless blocks at 0.4 stud/s stop dead, at
/// 0.8 they slide on (SleepPile `slide_*`). Rapier compares half the
/// speed against its threshold.
const SLEEP_SPEED: Real = 0.6;
/// How long a body stays under [`SLEEP_SPEED`] before it sleeps. Roblox's
/// moments of going still scatter from 11 to 32 frames with no single rule
/// (SleepWake, SleepPile `*_still_from`); this splits them.
const SLEEP_AFTER: Real = 0.35;
/// Drag of terrain water on the face a part moves toward, per stud² of
/// it, per stud/s, once that face is under (Buoyancy: a 1.5 block sinks
/// at 17.4 stud/s, a 0.95 one rises at 1.7).
const WATER_FACE_DRAG: Real = 11.3;
/// Studs a face goes under before its drag is whole (Buoyancy `*_min`:
/// blocks dropped in dip 0.15 to 3.35 under).
const WATER_FACE_RAMP: Real = 0.75;
/// A character's drag in water per stud³ submerged, per stud/s: its
/// controller's, not its faces' (Swim `r15_vx*`, `r15_jump_rise`).
const WATER_DRAG_CHARACTER: Real = 5.7;
/// The same once it's Swimming (WaterEntry `r6_lake*_vy`: 6.4 slows a
/// dropped R6 frame for frame like the real client; 5.7 sinks it 1.5 deeper).
const WATER_DRAG_SWIMMER: Real = 6.4;
/// Studs between the points a part is sampled at for water.
const WATER_SAMPLE: Real = 0.5;

/// Friction and elasticity of one part with their weights, for the
/// contact hook (indexed by collider user data).
#[derive(Clone, Copy, Debug)]
struct Surface {
    friction: f32,
    elasticity: f32,
    friction_weight: f32,
    elasticity_weight: f32,
    /// An anchored part's `AssemblyLinearVelocity`: it stays put, but what
    /// touches it is carried as on a conveyor belt (Conveyor golden).
    conveyor: Vector,
    /// A terrain chunk's collider.
    terrain: bool,
    /// Its part's, as Roblox counts it: what `Mass` goes by, and what the
    /// part displaces in water.
    volume: Real,
}

struct Placed {
    assembly: usize,
    /// The part's pose in its body's frame.
    offset: Pose,
    can_touch: bool,
    anchored: bool,
    collider: ColliderHandle,
}

struct Assembly {
    body: RigidBodyHandle,
    parts: Vec<Ref>,
    anchored: bool,
    /// The anchored part its unanchored ones hang from: the root when
    /// that is anchored, else the first anchored one. Roblox makes every
    /// anchored part the root of its own assembly, so the other anchored
    /// parts joined to it stay where they are when it is moved.
    holder: Option<Ref>,
    /// Another peer simulates it: this one moves it where it is told.
    remote: bool,
    /// The smallest `Size` component of its thickest part: the adaptive
    /// thresholds scale with it (Studio moves a falling 4x2x4 block to
    /// 120 Hz where it does a 2 stud cube).
    size: Real,
    /// Substeps per gravity kick while free: 4 (60 Hz), 2 (120), 1 (240).
    rate: std::cell::Cell<u32>,
    /// Free (adaptive) on the last frame: it went through whatever it met.
    was_free: std::cell::Cell<bool>,
    /// Written back on the last frame: awake, or just fallen asleep.
    moved: std::cell::Cell<bool>,
    /// Asleep on its own (see [`World::freeze_resting`]): its body is fixed
    /// until something wakes it.
    frozen: bool,
    /// Its pose at the end of the last frame and how long it has been
    /// still.
    rest: std::cell::Cell<(Pose, Real)>,
    /// Its colliders' total volume, which a character's drive divides its
    /// mass by every substep: a mesh collider's volume is a sum over its
    /// tetrahedra, far too slow to work out that often.
    volume: Real,
}

impl Assembly {
    /// Anchored, or about to be (see [`World::set_anchored`]).
    fn held(&self) -> bool {
        self.anchored || self.holder.is_some()
    }
}

/// What scripts can ask of physics between steps (`Physics` for the VM):
/// masses as of the last build, impulses for the next step.
#[derive(Default)]
pub struct Shared {
    masses: HashMap<Ref, (f64, f64)>,
    impulses: Vec<(Ref, [f64; 3], bool)>,
    /// Unanchored parts awake after the last step.
    pub(crate) awake: usize,
    pub(crate) explosions: crate::explosion::Explosions,
    /// Bumped whenever the world steps or is rebuilt.
    generation: u64,
    /// Parts moved without a logged edit (physics, replication, animation
    /// posing) since the query index last caught up.
    pub(crate) moved: HashSet<Ref>,
    pub(crate) motion_keys: MotionKeys,
    queries: Option<Queries>,
    /// The humanoids the simulation runs (scripts call into them).
    pub(crate) humanoids: crate::humanoid::Humanoids,
    /// The Players service's local player and characters.
    pub(crate) players: crate::players::Players,
    /// Animators and their tracks.
    pub(crate) animations: crate::animation::Animations,
    /// Who simulates what.
    pub(crate) ownership: crate::ownership::Ownership,
    /// Server Authority: who predicts what.
    pub(crate) prediction: crate::authority::Prediction,
    /// Engine calls on a humanoid or a part another peer simulates, for
    /// the session to hand to its owner: (instance, method, arguments).
    pub(crate) forwarded: Vec<(Ref, String, Vec<rbx_lua::server::Arg>)>,
    /// Parts a script wrote the `Position` or `Orientation` of since the
    /// last changes were applied: a `WeldConstraint` lets such a part go
    /// alone, where a `CFrame` write takes what it holds along.
    pub(crate) placed_alone: HashSet<Ref>,
    /// A client's GUI: layout, focus, the core GUI switches.
    pub(crate) gui: crate::gui::Gui,
    pub(crate) tools: crate::tools::Tools,
    pub(crate) teams: crate::teams::Teams,
    /// What each `ViewportFrame` looks through, see [`crate::viewport_camera`].
    pub(crate) viewport_cameras: crate::viewport_camera::ViewportCameras,
    /// `ParticleEmitter:Emit`/`Clear` calls not yet handed to a renderer.
    pub(crate) bursts: Vec<(Ref, crate::Burst)>,
    /// `ParticleEmitter2D:Emit`/`Clear` calls not yet taken.
    pub(crate) gui_bursts: Vec<(Ref, crate::Burst)>,
    pub(crate) sounds: crate::sound::Sounds,
    pub(crate) videos: crate::video::Videos,
    pub(crate) images: crate::images::Images,
    /// `require(assetId)`'s modules, by asset id: a second require of the
    /// same id gets the same module (and so its cached result).
    pub(crate) modules: HashMap<u64, Ref>,
    /// The assets scripts wait on whole: `require(assetId)`'s and the
    /// animation providers'.
    pub(crate) fetches: crate::jobs::Jobs,
    pub(crate) audio: crate::audio_api::Audio,
    pub(crate) terrain: crate::terrain::Terrain,
    /// The fired `RocketPropulsion`s, each with whether it has reached its
    /// target since.
    pub(crate) rockets: HashMap<Ref, bool>,
    /// Rockets that reached their target this frame, for `ReachedTarget`.
    pub(crate) reached: Vec<Ref>,
}

/// What spatial queries read: the live DOM, the groups, the index.
struct Queries {
    dom: Rc<RefCell<WeakDom>>,
    db: &'static ReflectionDatabase,
    groups: Rc<RefCell<CollisionGroups>>,
    spatial: Rc<RefCell<Spatial>>,
}

impl Shared {
    /// Wires the spatial queries to the DOM and the VM's collision groups.
    pub fn connect(
        &mut self,
        dom: Rc<RefCell<WeakDom>>,
        db: &'static ReflectionDatabase,
        groups: Rc<RefCell<CollisionGroups>>,
    ) {
        self.terrain.load(&dom.borrow());
        self.queries = Some(Queries {
            dom,
            db,
            groups,
            spatial: Rc::new(RefCell::new(Spatial::default())),
        });
    }

    /// Reads the terrain again if an edit changed it (an edited place's,
    /// where nothing hands this the changes as a run does).
    pub(crate) fn sync_terrain(&mut self, dom: &WeakDom) {
        match self.terrain.referent.filter(|t| dom.get(*t).is_some()) {
            Some(terrain) => {
                self.terrain.changed(dom, terrain);
            }
            None => self.terrain.load(dom),
        }
    }

    /// Takes note of `changes`, drained from the DOM's log (numbered from
    /// `first`), for the indexes kept up from its edits.
    pub(crate) fn note(&mut self, dom: &WeakDom, first: u64, changes: &[rbx_dom::Change]) {
        self.humanoids.note(dom, first, changes);
        self.gui.note(dom, first, changes);
        if let Some(q) = &self.queries {
            q.spatial.borrow_mut().note(dom, q.db, first, changes);
        }
    }

    /// The DOM and the reflection database, once connected.
    pub(crate) fn dom_and_db(&self) -> Option<(Rc<RefCell<WeakDom>>, &'static ReflectionDatabase)> {
        self.queries.as_ref().map(|q| (q.dom.clone(), q.db))
    }

    /// The mass of a part the world hasn't built yet (made this frame):
    /// its volume times its density, read from the DOM.
    fn unbuilt_mass(&self, part: Ref) -> Option<f64> {
        let queries = self.queries.as_ref()?;
        let dom = queries.dom.try_borrow().ok()?;
        part_mass(&dom, queries.db, part)
    }
}

/// A part's volume times its density, read from the DOM.
fn part_mass(dom: &WeakDom, db: &ReflectionDatabase, part: Ref) -> Option<f64> {
    let data = PartData::read_in(dom, db, part)?;
    if data.worn {
        return Some(0.0);
    }
    Some(data.volume() * f64::from(data.physics[0]))
}

/// The mass of the assembly the DOM's joints put `part` in. An anchored
/// assembly is immovable: its mass reads as inf. A massless part weighs
/// nothing unless it is the root.
fn assembly_mass(dom: &WeakDom, db: &ReflectionDatabase, part: Ref) -> Option<f64> {
    let (parts, _) = crate::ownership::assembly_in_dom(dom, db, part);
    let root = crate::joints::root_of(dom, db, &parts);
    parts.iter().try_fold(0.0, |sum, &p| {
        let data = PartData::read_in(dom, db, p)?;
        if data.anchored {
            return Some(f64::INFINITY);
        }
        if data.massless && Some(p) != root {
            return Some(sum);
        }
        Some(sum + data.volume() * f64::from(data.physics[0]))
    })
}

/// Gives scripts in Edit the masses a run works out before its world is
/// built.
pub fn serve_edit_masses() {
    rbx_lua::set_edit_masses(rbx_lua::EditMasses {
        part: |dom, db, part| mesh::unremembered(|| part_mass(dom, db, part)),
        assembly: |dom, db, part| mesh::unremembered(|| assembly_mass(dom, db, part)),
    });
}

/// An assembly's mass, centre of mass and inertia tensor about that
/// centre in world axes, read from the DOM.
pub(crate) struct MassProps {
    pub(crate) center: Vector,
    pub(crate) inertia: Mat3,
}

/// The mass properties of `parts` as they stand in the DOM: each part's
/// volume times its density at its own centre, its inertia that of its
/// shape (box, ball, cylinder along X), moved to the joint centre. A
/// massless part adds nothing; when every part is, the root alone counts.
pub(crate) fn mass_props(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    parts: &[Ref],
) -> Option<MassProps> {
    let data: Vec<PartData> = parts
        .iter()
        .filter_map(|p| PartData::read_in(dom, db, *p))
        .collect();
    // All massless, the root alone weighs.
    let all_massless = data.iter().all(|d| d.massless);
    let root = all_massless
        .then(|| crate::joints::root_of(dom, db, parts))
        .flatten();
    let weighed: Vec<(&PartData, f64)> = data
        .iter()
        .filter(|d| !d.massless || Some(d.referent) == root)
        .map(|d| (d, d.volume() * f64::from(d.physics[0])))
        .collect();
    let mass: f64 = weighed.iter().map(|(_, m)| m).sum();
    if weighed.is_empty() || mass <= 0.0 {
        return None;
    }
    let placed: Vec<(Mat3, Vector, Mat3, f64)> = weighed
        .iter()
        .map(|(d, m)| {
            let rotation = Mat3::from_quat(pose_of(&d.cframe).rotation);
            let (offset, own) = d.local_mass(*m);
            let at = vec3(d.cframe.position) + rotation * offset;
            (rotation, at, own, *m)
        })
        .collect();
    let center = placed
        .iter()
        .fold(Vector::ZERO, |sum, (_, at, _, m)| sum + *at * *m)
        / mass;
    let mut inertia = Mat3::ZERO;
    for (rotation, at, own, m) in &placed {
        let r = *at - center;
        let shift = Mat3::from_diagonal(Vector::splat(r.length_squared()))
            - Mat3::from_cols(r * r.x, r * r.y, r * r.z);
        inertia += *rotation * *own * rotation.transpose() + shift * *m;
    }
    Some(MassProps { center, inertia })
}

/// The VM's view of [`Shared`].
pub struct Bridge(pub Rc<RefCell<Shared>>);

impl Bridge {
    fn query<R>(&self, f: impl FnOnce(&Spatial, &WeakDom, &CollisionGroups) -> R) -> Option<R> {
        let (dom, db, groups, spatial, moved) = {
            let mut shared = self.0.borrow_mut();
            let moved = std::mem::take(&mut shared.moved);
            let q = shared.queries.as_ref()?;
            (
                q.dom.clone(),
                q.db,
                q.groups.clone(),
                q.spatial.clone(),
                moved,
            )
        };
        let dom = dom.borrow();
        let mut spatial = spatial.borrow_mut();
        spatial.refresh(&dom, db, moved);
        let groups = groups.borrow();
        Some(f(&spatial, &dom, &groups))
    }
}

impl Bridge {
    /// Whether a query's filter lets it hit terrain.
    fn terrain_allowed(&self, filter: &QueryFilter) -> bool {
        let (terrain, dom) = {
            let shared = self.0.borrow();
            let dom = shared.queries.as_ref().map(|q| q.dom.clone());
            match (shared.terrain.referent, dom) {
                (Some(terrain), Some(dom)) => (terrain, dom),
                _ => return false,
            }
        };
        let named = filter.names(&dom.borrow(), terrain);
        named == filter.include
    }
}

fn nearest(a: Option<QueryHit>, b: Option<QueryHit>) -> Option<QueryHit> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if b.distance < a.distance { b } else { a }),
        (a, b) => a.or(b),
    }
}

impl Physics for Bridge {
    fn raycast(
        &self,
        origin: [f64; 3],
        direction: [f64; 3],
        filter: &QueryFilter,
    ) -> Option<QueryHit> {
        let part = self.query(|s, d, g| s.raycast(origin, direction, filter, d, g))?;
        let terrain = self
            .terrain_allowed(filter)
            .then(|| {
                let mut shared = self.0.borrow_mut();
                shared
                    .terrain
                    .raycast(origin, direction, filter.ignore_water)
            })
            .flatten();
        nearest(part, terrain)
    }

    fn shapecast(
        &self,
        shape: &QueryShape,
        from: &CFrameData,
        direction: [f64; 3],
        filter: &QueryFilter,
    ) -> Option<QueryHit> {
        let part = self.query(|s, d, g| s.shapecast(shape, from, direction, filter, d, g))?;
        let terrain = self
            .terrain_allowed(filter)
            .then(|| {
                let mut shared = self.0.borrow_mut();
                shared.terrain.shapecast(shape, &pose_of(from), direction)
            })
            .flatten();
        nearest(part, terrain)
    }

    fn overlap(
        &self,
        shape: &QueryShape,
        at: &CFrameData,
        exact: bool,
        filter: &QueryFilter,
    ) -> Vec<Ref> {
        self.query(|s, d, g| s.overlap(shape, at, exact, filter, d, g))
            .unwrap_or_default()
    }

    fn terrain(&self, op: TerrainOp) -> Result<TerrainReply, String> {
        let mut shared = self.0.borrow_mut();
        let (reply, changed) = shared.terrain.apply(op)?;
        let dom = shared.queries.as_ref().map(|q| q.dom.clone());
        if let (true, Some(dom)) = (changed, dom) {
            shared.terrain.write_back(&mut dom.borrow_mut());
        }
        Ok(reply)
    }

    fn register_mesh(&self, part: Ref, vertices: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) {
        mesh::register(part, vertices, triangles);
    }

    fn mass(&self, part: Ref) -> Option<f64> {
        let shared = self.0.borrow();
        shared
            .masses
            .get(&part)
            .map(|m| m.0)
            .or_else(|| shared.unbuilt_mass(part))
    }

    /// From the DOM's joints as they are now, so a weld made this frame
    /// counts at once (DensityMass `weld_assembly`); a massless part
    /// leaves it to the last build, which knows the root.
    fn assembly_mass(&self, part: Ref) -> Option<f64> {
        let shared = self.0.borrow();
        let built = shared.masses.get(&part).map(|m| m.1);
        let fresh = shared.queries.as_ref().and_then(|queries| {
            let dom = queries.dom.try_borrow().ok()?;
            assembly_mass(&dom, queries.db, part)
        });
        fresh.or(built).or_else(|| shared.unbuilt_mass(part))
    }

    fn apply_impulse(&self, part: Ref, impulse: [f64; 3], angular: bool) {
        self.0.borrow_mut().impulses.push((part, impulse, angular));
    }

    fn awake_parts(&self) -> usize {
        self.0.borrow().awake
    }

    fn engine_method(&self, class: &str, key: &str) -> bool {
        crate::engine::is_method(class, key)
    }

    fn engine_signal(&self, class: &str, key: &str) -> bool {
        crate::engine::is_signal(class, key)
    }

    fn call(
        &self,
        referent: Ref,
        class: &str,
        method: &str,
        args: Vec<rbx_lua::server::Arg>,
    ) -> Result<rbx_lua::server::CallReply, String> {
        crate::engine::call(&self.0, referent, class, method, args)
    }

    fn engine_property(
        &self,
        referent: Ref,
        class: &str,
        key: &str,
    ) -> Option<rbx_lua::server::Arg> {
        crate::engine::property(&self.0, referent, class, key)
    }

    fn signal_method(&self, class: &str, key: &str) -> bool {
        crate::animation::is_signal_method(class, key)
    }

    fn engine_write(
        &self,
        referent: Ref,
        class: &str,
        key: &str,
        value: &rbx_lua::server::Arg,
    ) -> Option<rbx_lua::server::Arg> {
        crate::engine::write(&self.0, referent, class, key, value)
    }

    fn network_owner(&self, part: Ref) -> Result<Option<Ref>, String> {
        if self.0.borrow().prediction.on {
            return Ok(None);
        }
        let (_, anchored) = self.assembly(part)?;
        if anchored {
            return Err(crate::ownership::ANCHORED.into());
        }
        Ok(self.0.borrow().ownership.owner(part))
    }

    fn set_network_owner(&self, part: Ref, owner: Option<Ref>, auto: bool) -> Result<(), String> {
        if self.0.borrow().prediction.on {
            return Err(crate::authority::NO_OWNERSHIP.into());
        }
        let (parts, anchored) = self.assembly(part)?;
        if anchored {
            return Err(crate::ownership::ANCHORED.into());
        }
        self.0.borrow_mut().ownership.pin(&parts, owner, auto);
        Ok(())
    }

    fn network_ownership_auto(&self, part: Ref) -> Result<bool, String> {
        let (_, anchored) = self.assembly(part)?;
        if anchored {
            return Err(crate::ownership::ANCHORED.into());
        }
        Ok(self.0.borrow().ownership.is_auto(part))
    }

    /// The server's statuses (the golden's `server_status`): its
    /// players' characters and anchored parts are `Authoritative`, a loose
    /// part `None`.
    fn prediction_status(&self, instance: Ref) -> u32 {
        use crate::authority::{AUTHORITATIVE, NONE};
        let shared = self.0.borrow();
        let prediction = &shared.prediction;
        if !prediction.on || prediction.client {
            return prediction.client_status(instance);
        }
        let Some((dom, db)) = shared.dom_and_db() else {
            return NONE;
        };
        let dom = dom.borrow();
        let in_character = shared.players.members.iter().any(|m| {
            crate::humanoid::reference(&dom, m.player, "Character").is_some_and(|model| {
                let mut at = Some(instance);
                while let Some(r) = at {
                    if r == model {
                        return true;
                    }
                    at = dom.parent(r);
                }
                false
            })
        });
        let anchored = dom.get(instance).is_some_and(|i| {
            db.is_subclass_of(i.class(), "BasePart")
                && matches!(i.properties().get("Anchored"), Some(Variant::Bool(true)))
        });
        if in_character || anchored {
            AUTHORITATIVE
        } else {
            NONE
        }
    }

    /// A client's `SetPredictionMode`; the server's does nothing (the
    /// golden's `server_set_mode`).
    fn set_prediction_mode(&self, instance: Ref, mode: u32) -> Result<(), String> {
        let mut shared = self.0.borrow_mut();
        let prediction = &mut shared.prediction;
        if !prediction.client {
            return Ok(());
        }
        if mode == crate::authority::AUTOMATIC {
            prediction.modes.remove(&instance);
        } else {
            prediction.modes.insert(instance, mode);
        }
        Ok(())
    }

    fn reparented(
        &self,
        child: Ref,
        old: Option<Ref>,
        new: Option<Ref>,
        after: bool,
    ) -> Vec<(Ref, String, Vec<rbx_lua::server::Arg>)> {
        let Some((dom, db)) = self.0.borrow().dom_and_db() else {
            return Vec::new();
        };
        let Ok(mut dom) = dom.try_borrow_mut() else {
            return Vec::new();
        };
        let mut shared = self.0.borrow_mut();
        let server = !shared.players.client;
        let local = shared.players.local;
        let mut fire = shared
            .tools
            .reparented(&mut dom, db, server, local, child, old, new, after);
        if after && server && dom.get(child).is_some_and(|i| i.class() == "Team") {
            fire.extend(shared.teams.sync(&mut dom, db));
        }
        fire
    }

    fn property_written(
        &self,
        referent: Ref,
        class: &str,
        key: &str,
    ) -> Vec<(Ref, String, Vec<rbx_lua::server::Arg>)> {
        let Some((dom, db)) = self.0.borrow().dom_and_db() else {
            return Vec::new();
        };
        let Ok(mut dom) = dom.try_borrow_mut() else {
            return Vec::new();
        };
        let mut shared = self.0.borrow_mut();
        if matches!(key, "Position" | "Orientation" | "Rotation")
            && db.is_subclass_of(class, "BasePart")
        {
            shared.placed_alone.insert(referent);
        }
        (shared.viewport_cameras).written(&mut dom, db, referent, class, key);
        if shared.players.client {
            return Vec::new();
        }
        shared.teams.written(&mut dom, db, referent, class, key)
    }
}

impl Bridge {
    /// `part`'s assembly as the DOM has it now; the ownership API is
    /// server-only.
    fn assembly(&self, part: Ref) -> Result<(Vec<Ref>, bool), String> {
        let shared = self.0.borrow();
        if shared.ownership.client {
            return Err("Network Ownership API can only be called from the Server.".into());
        }
        let (dom, db) = shared.dom_and_db().ok_or("not running")?;
        drop(shared);
        let dom = dom.borrow();
        let mut top = part;
        while let Some(parent) = dom.parent(top) {
            top = parent;
        }
        if dom.get(top).is_none_or(|i| i.class() != "Workspace") {
            return Err(
                "Can only call Network Ownership API on a part that is descendent of Workspace"
                    .into(),
            );
        }
        Ok(crate::ownership::assembly_in_dom(&dom, db, part))
    }
}

/// The two parts a rigid joint holds together.
pub(crate) fn joint_parts(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    instance: &rbx_dom::Instance,
) -> Option<(Ref, Ref)> {
    Joint::read(dom, db, instance).map(|j| (j.part0, j.part1))
}

/// A touch that began or ended during a step, between two parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touch {
    pub a: Ref,
    pub b: Ref,
    pub began: bool,
}

#[derive(Default)]
struct Events(Mutex<Vec<CollisionEvent>>);

impl EventHandler for Events {
    fn handle_collision_event(
        &self,
        _: &RigidBodySet,
        _: &ColliderSet,
        event: CollisionEvent,
        _: Option<&ContactPair>,
    ) {
        if let Ok(mut list) = self.0.lock() {
            list.push(event);
        }
    }

    fn handle_contact_force_event(
        &self,
        _: Real,
        _: &RigidBodySet,
        _: &ColliderSet,
        _: &ContactPair,
        _: Real,
    ) {
    }

    fn handle_soft_body_tear_event(&self, _: &SoftBodySet, _: &SoftBodyTearEvent) {}
}

/// The contact hook: surfaces by collider, and the bodies that are free
/// (on adaptive stepping) this frame, and last the ones a humanoid holds up,
/// which don't land as a block does, where hard landings are noted, the parts
/// that pass through each other, and how far the bodies that land on this
/// substep were taken out of what they went into.
struct Mixer<'a>(
    &'a [Surface],
    &'a HashSet<RigidBodyHandle>,
    Option<Quiet<'a>>,
    Unnoticed<'a>,
    &'a HashSet<RigidBodyHandle>,
    &'a bounce::Hits,
    &'a HashSet<RigidBodyHandle>,
    apart::Through<'a>,
    &'a HashMap<RigidBodyHandle, Vector>,
);

/// What a sleeping assembly doesn't notice: an anchored part a script
/// moved into it this frame. Roblox fires no `Touched` on either and
/// leaves the sleeper where it is until something wakes it; Rapier would
/// wake it on the new contact and push it out. What the moved part
/// already touched before the move is kept. The pairs left out are noted
/// (`ghosts`): Roblox does fire `TouchEnded` on both once they part.
struct Unnoticed<'a> {
    moved: &'a HashMap<ColliderHandle, bool>,
    touching: &'a HashSet<(ColliderHandle, RigidBodyHandle)>,
    ghosts: &'a Mutex<HashSet<(ColliderHandle, ColliderHandle)>>,
}

impl Unnoticed<'_> {
    fn ignores(&self, context: &PairFilterContext) -> bool {
        let ignored = [
            (context.collider1, context.rigid_body2),
            (context.collider2, context.rigid_body1),
        ]
        .into_iter()
        .any(|(moved, other)| {
            self.moved.contains_key(&moved)
                && other.is_some_and(|other| {
                    !self.touching.contains(&(moved, other))
                        && context
                            .bodies
                            .get(other)
                            .is_some_and(|b| b.is_sleeping() || b.is_fixed())
                })
        });
        if ignored {
            if let Ok(mut ghosts) = self.ghosts.lock() {
                ghosts.insert((context.collider1, context.collider2));
            }
        }
        ignored
    }
}

/// On a client, what keeps contacts between two bodies it doesn't simulate
/// (remote ones and anchored ones) from being worked out: only a touch a
/// script there listens to is. Remote props resting on the map cost their
/// contacts every substep otherwise, for nothing.
struct Quiet<'a> {
    by_collider: &'a HashMap<ColliderHandle, Ref>,
    listened: &'a HashSet<Ref>,
}

impl Mixer<'_> {
    /// Whether the pair in `context` is worth working out.
    fn wanted(&self, context: &PairFilterContext) -> bool {
        let Some(quiet) = &self.2 else {
            return true;
        };
        let dynamic = |b: Option<RigidBodyHandle>| {
            b.and_then(|b| context.bodies.get(b))
                .is_some_and(|b| b.is_dynamic())
        };
        let listened = |c: ColliderHandle| {
            quiet
                .by_collider
                .get(&c)
                .is_some_and(|part| quiet.listened.contains(part))
        };
        dynamic(context.rigid_body1)
            || dynamic(context.rigid_body2)
            || listened(context.collider1)
            || listened(context.collider2)
    }

    /// Whether the pair is a ball whose centre is under the terrain surface
    /// it touches: terrain is a skin, not a solid, and such a ball goes on
    /// through it where a block half under is lifted out (TerrainPhysics
    /// `ball_y`: a ball made half into the ground falls through it,
    /// `placed_y`: a block does not).
    fn buried_ball(&self, context: &mut ContactModificationContext) -> bool {
        let terrain = |c: ColliderHandle| {
            context
                .colliders
                .get(c)
                .and_then(|c| self.0.get(c.user_data as usize))
                .is_some_and(|s| s.terrain)
        };
        let (ball, sign) = if terrain(context.collider1) {
            (context.collider2, 1.0)
        } else if terrain(context.collider2) {
            (context.collider1, -1.0)
        } else {
            return false;
        };
        let Some(centre) = context
            .colliders
            .get(ball)
            .filter(|c| c.shape().as_ball().is_some())
            .map(|c| c.position().translation)
        else {
            return false;
        };
        let Some(rigid) = context.rigid_mut() else {
            return false;
        };
        let out = *rigid.normal * sign;
        rigid.solver_contacts.iter().any(|contact| {
            let surface = if sign > 0.0 {
                contact.anchor1
            } else {
                contact.anchor2
            };
            (centre - surface).dot(out) < 0.0
        })
    }
}

/// How far from `at`, the middle of a face landing at `points`, its friction
/// is to act. The one contact standing for the face pushes up at its middle
/// only, so friction there tips a sliding box over, where the face itself
/// leans on its front edge: it takes up to half its length of the friction's
/// torque, and a flat box lands flat whatever its speed, as in Studio 0.751.
fn steadied(
    points: &[Vector],
    at: Vector,
    center: Vector,
    normal: Vector,
    sliding: Vector,
    friction: Real,
) -> Vector {
    let height = (center - at).dot(normal);
    let along = sliding - normal * normal.dot(sliding);
    let speed = along.length();
    if speed < 1.0e-6 || friction <= 0.0 {
        return Vector::ZERO;
    }
    let half = points
        .iter()
        .map(|p| (*p - at).dot(along / speed).abs())
        .fold(0.0, Real::max);
    normal * height.signum() * height.abs().min(half / friction)
}

impl PhysicsHooks for Mixer<'_> {
    fn filter_contact_pair(&self, context: &PairFilterContext) -> Option<SolverFlags> {
        (self.wanted(context) && !self.7.passes(context) && !self.3.ignores(context))
            .then_some(SolverFlags::COMPUTE_RIGID_IMPULSES)
    }

    fn filter_intersection_pair(&self, context: &PairFilterContext) -> bool {
        self.wanted(context)
    }

    fn modify_solver_contacts(&self, context: &mut ContactModificationContext) {
        if self.buried_ball(context) {
            if let Some(rigid) = context.rigid_mut() {
                rigid.solver_contacts.clear();
            }
            return;
        }
        // A free body moves its whole frame through what it meets; the
        // contact is found after, and resolved the next frame (TouchedOrder
        // `_y`: the block ends its last falling frame 0.9 stud into the
        // floor, then bounces from the surface at half the speed it had).
        // The contacts stay, inert, so the touch is still seen this frame.
        let free = |b: Option<RigidBodyHandle>| b.is_some_and(|b| self.1.contains(&b));
        if free(context.rigid_body1) || free(context.rigid_body2) {
            if let Some(rigid) = context.rigid_mut() {
                *rigid.friction = 0.0;
                *rigid.restitution = 0.0;
                for contact in rigid.solver_contacts.iter_mut() {
                    contact.dist = 1.0e3;
                }
            }
            return;
        }
        let surface = |handle: ColliderHandle| {
            context
                .colliders
                .get(handle)
                .and_then(|c| self.0.get(c.user_data as usize))
                .copied()
        };
        let (Some(a), Some(b)) = (surface(context.collider1), surface(context.collider2)) else {
            return;
        };
        // Two weights of 0 give 0 (SurfaceMix `f_both0` slides on).
        let mix = |x: f32, wx: f32, y: f32, wy: f32| {
            if wx + wy > 0.0 {
                (x * wx + y * wy) / (wx + wy)
            } else {
                0.0
            }
        };
        let velocity = |handle: Option<RigidBodyHandle>, at: Vector| {
            handle
                .and_then(|h| context.bodies.get(h))
                .map_or(Vector::ZERO, |b| b.velocity_at_point(at))
        };
        let (body1, body2) = (context.rigid_body1, context.rigid_body2);
        let (collider1, collider2) = (context.collider1, context.collider2);
        let first_moves = body1
            .and_then(|h| context.bodies.get(h))
            .is_some_and(|b| b.is_dynamic());
        // The one body free to tip, when what it meets doesn't move.
        let landing = {
            let free = |h: Option<RigidBodyHandle>| {
                h.and_then(|h| context.bodies.get(h))
                    .filter(|b| b.is_dynamic())
                    .map(|b| (b.center_of_mass(), b.linvel()))
            };
            match (free(body1), free(body2)) {
                (Some(b), None) | (None, Some(b)) => Some(b),
                _ => None,
            }
        };
        // A ball that falls freely is well inside the floor by the time it
        // lands, and rubs on it halfway down to its lowest point: Studio's
        // slows down more than one rubbing at its lowest point would, and
        // spins as fast (two of a ball's bounces, to 0.05 studs/s).
        let sunk = |body: Option<RigidBodyHandle>, collider: ColliderHandle| {
            let out = *self.8.get(&body?)?;
            let shape = context.colliders.get(collider)?.shape();
            shape.as_ball().map(|_| out * 0.5)
        };
        let sunk = sunk(body1, collider1).or_else(|| sunk(body2, collider2));
        let Some(rigid) = context.rigid_mut() else {
            return;
        };
        let belt = a.conveyor - b.conveyor;
        if belt != Vector::ZERO {
            let n = *rigid.normal;
            let along = belt - n * n.dot(belt);
            for contact in rigid.solver_contacts.iter_mut() {
                contact.tangent_velocity = along;
            }
        }
        *rigid.friction = mix(a.friction, a.friction_weight, b.friction, b.friction_weight).into();
        *rigid.restitution = Real::from(mix(
            a.elasticity,
            a.elasticity_weight,
            b.elasticity,
            b.elasticity_weight,
        ));
        if let Some(up) = sunk {
            for contact in rigid.solver_contacts.iter_mut() {
                contact.anchor1 += up;
                contact.anchor2 += up;
            }
        }
        let count = rigid.solver_contacts.len();
        let held_up = |b: Option<RigidBodyHandle>| b.is_some_and(|b| self.4.contains(&b));
        let block = !held_up(body1) && !held_up(body2);
        if count == 0 || (!block && *rigid.restitution <= 0.0) {
            return;
        }
        let n = count as Real;
        let (mut at1, mut at2) = (Vector::ZERO, Vector::ZERO);
        let mut dist = Real::MAX;
        for contact in rigid.solver_contacts.iter() {
            at1 += contact.anchor1 / n;
            at2 += contact.anchor2 / n;
            dist = dist.min(contact.dist);
        }
        let approach = (velocity(body1, at1) - velocity(body2, at2)).dot(*rigid.normal);
        let fallen = match (first_moves, body1, body2) {
            (true, Some(body), _) => Some((body, collider1, -*rigid.normal)),
            (_, _, Some(body)) => Some((body, collider2, *rigid.normal)),
            _ => None,
        };
        if let (true, Some(_), Some((body, collider, out))) = (block, landing, fallen) {
            if let (true, Ok(mut hits)) = (self.6.contains(&body), self.5.lock()) {
                hits.extend(rigid.solver_contacts.iter().map(|contact| bounce::Hit {
                    body,
                    collider,
                    at: contact.anchor1,
                    out,
                    approach,
                    elasticity: *rigid.restitution,
                    friction: *rigid.friction,
                }));
            }
        }
        if count < 2 {
            return;
        }
        if approach > IMPACT_SPEED {
            let normal = *rigid.normal;
            let lift = landing
                .filter(|_| block)
                .map(|(center, sliding)| {
                    let points: Vec<Vector> =
                        rigid.solver_contacts.iter().map(|c| c.anchor1).collect();
                    steadied(&points, at1, center, normal, sliding, *rigid.friction)
                })
                .unwrap_or(Vector::ZERO);
            rigid.solver_contacts.truncate(1);
            let contact = &mut rigid.solver_contacts[0];
            contact.anchor1 = at1 + lift;
            contact.anchor2 = at2 + lift;
            contact.dist = dist;
            // Friction is solved against the push that stops the body; the
            // one that throws it back rubs as much (Studio 0.751: a block
            // sliding into a bounce loses `friction * (1 + elasticity)` of
            // the speed it lands with).
            if block {
                let rub = 1.0 + *rigid.restitution;
                *rigid.friction *= rub;
            }
        } else if let (true, Some((center, sliding))) = (block, landing) {
            let points: Vec<Vector> = rigid.solver_contacts.iter().map(|c| c.anchor1).collect();
            let (normal, friction) = (*rigid.normal, *rigid.friction);
            let lift = bounce::balanced(&points, at1, center, normal, sliding, friction);
            for contact in rigid.solver_contacts.iter_mut() {
                contact.anchor1 += lift;
                contact.anchor2 += lift;
            }
        }
    }
}

pub struct World {
    pipeline: PhysicsPipeline,
    turns: pool::Turns,
    params: IntegrationParameters,
    islands: IslandManager,
    broad: BroadPhaseBvh,
    narrow: NarrowPhase,
    bodies: RigidBodySet,
    colliders: ColliderSet,
    impulse_joints: ImpulseJointSet,
    multibody_joints: MultibodyJointSet,
    soft: SoftBodySet,
    ccd: CCDSolver,
    surfaces: Vec<Surface>,
    parts: HashMap<Ref, Placed>,
    by_collider: HashMap<ColliderHandle, Ref>,
    /// On a client, the parts its scripts listen to touches of (see
    /// [`Quiet`]); `None` on a server.
    listened: Option<HashSet<Ref>>,
    assemblies: Vec<Assembly>,
    /// The indices of the unanchored assemblies, in order: what every
    /// per-frame walk goes through, so a map's anchored parts cost a step
    /// nothing however many there are.
    free: Vec<usize>,
    /// Joints and parts the last build saw, so a change can tell whether
    /// it touches physics.
    joints: HashSet<Ref>,
    /// The parts each built joint joins, and every part some joint names,
    /// so adding or removing one can tell whether it joins or splits
    /// assemblies.
    joint_ends: HashMap<Ref, (Ref, Ref)>,
    jointed: HashSet<Ref>,
    /// The joints naming each part, from `joint_ends`: built when asked
    /// for, dropped when a joint comes or goes.
    joints_by_part: RefCell<Option<HashMap<Ref, Vec<Ref>>>>,
    shared: Rc<RefCell<Shared>>,
    /// Built since the last step, so no contact is known yet.
    fresh: bool,
    events: Events,
    constraints: Vec<constraints::Constraint>,
    /// Bodies a constraint acts on: always at 240 Hz.
    constrained: HashSet<RigidBodyHandle>,
    /// Colliders of anchored parts a script moved since the last step,
    /// each with whether it already asked for the pair filter (see
    /// [`Unnoticed`]).
    moved_anchored: HashMap<ColliderHandle, bool>,
    /// Parts moved since the last step and where to, their loose assembly
    /// with them: the DOM doesn't say so of its other parts until then.
    moved_loose: Vec<(Ref, CFrameData)>,
    /// Assemblies with a part anchored or let go since they were built, that
    /// have yet to look for their holder again.
    reheld: HashSet<usize>,
    /// How the second part of each `WeldConstraint` between two anchored
    /// parts stands to the first by it: they move apart, and it puts
    /// whichever is let go back (Studio).
    welded: HashMap<Ref, Pose>,
    posed: posed::Posed,
    /// Parts given an offset in their body since the last step, see
    /// [`World::apply_offsets`].
    shifted: Vec<Ref>,
    apart: apart::Apart,
    /// Pairs [`Unnoticed`] left out that still overlap: they end their
    /// touch once apart.
    ghosts: Mutex<HashSet<(ColliderHandle, ColliderHandle)>>,
    /// A fixed body with no colliders, the world end of the joints that
    /// carry a one-sided drive's torque.
    ground: Option<RigidBodyHandle>,
    terrain: TerrainColliders,
}

/// Terrain's collision meshes in the world, one fixed body for them all.
#[derive(Default)]
struct TerrainColliders {
    body: Option<RigidBodyHandle>,
    /// The terrain version they were last brought in line with.
    version: Option<u64>,
    chunks: HashMap<rbx_terrain::ChunkKey, (u64, Vec<ColliderHandle>)>,
    materials: HashMap<ColliderHandle, rbx_terrain::Material>,
    /// The surface index of each material's friction and elasticity.
    surfaces: HashMap<rbx_terrain::Material, usize>,
    /// The `Default` collision group, which terrain is in.
    groups: Option<InteractionGroups>,
    /// Empty colliders made ahead of the parts' for a big terrain's chunks
    /// to take as they come in, the oldest last. Rapier solves a pair in the
    /// order its two were made, and how a hard hit bounces depends on it.
    vacant: Vec<ColliderHandle>,
    /// The world has stepped, so its queries see what was built with it.
    stepped: bool,
    /// How far below its root a character looks for the floor, at most.
    sight: Real,
}

/// How far around a body terrain is brought into the world ahead of it, in
/// studs, on top of where its speed takes it in a frame: more than anything
/// can speed it up by within one.
const TERRAIN_NEAR: Real = 32.0;

impl World {
    pub fn new(shared: Rc<RefCell<Shared>>) -> Self {
        // Contacts between two moving bodies softer than Rapier's 30 Hz: a
        // stack of five sinks 0.16 to 0.25 stud at the top (BoxStack). No
        // continuous collision: Roblox has none to speak of (fast parts
        // tunnel there too), the goldens read the same without it, and its
        // sweeps were a tenth of a busy place's frame. No speed cap either:
        // Roblox parts keep falling past 400 stud/s (Rapier's default).
        let params = IntegrationParameters {
            max_ccd_substeps: 0,
            normalized_max_linear_velocity: Real::MAX,
            dt: 1.0 / PHYSICS_HZ,
            contact_softness: SpringCoefficients::new(25.0, 10.0),
            ..Default::default()
        };
        World {
            pipeline: PhysicsPipeline::new(),
            turns: pool::Turns::default(),
            params,
            islands: IslandManager::new(),
            broad: BroadPhaseBvh::new(),
            narrow: NarrowPhase::new(),
            bodies: RigidBodySet::new(),
            colliders: ColliderSet::new(),
            impulse_joints: ImpulseJointSet::new(),
            multibody_joints: MultibodyJointSet::new(),
            soft: SoftBodySet::new(),
            ccd: CCDSolver::new(),
            surfaces: Vec::new(),
            parts: HashMap::default(),
            by_collider: HashMap::default(),
            listened: None,
            assemblies: Vec::new(),
            free: Vec::new(),
            joints: HashSet::default(),
            joint_ends: HashMap::default(),
            jointed: HashSet::default(),
            joints_by_part: RefCell::new(None),
            shared,
            fresh: true,
            events: Events::default(),
            constraints: Vec::new(),
            constrained: HashSet::default(),
            moved_anchored: HashMap::default(),
            moved_loose: Vec::new(),
            reheld: HashSet::default(),
            welded: HashMap::default(),
            posed: posed::Posed::default(),
            shifted: Vec::new(),
            apart: apart::Apart::default(),
            ghosts: Mutex::default(),
            ground: None,
            terrain: TerrainColliders::default(),
        }
    }

    /// Brings terrain's colliders in line with its voxels: the chunks edited
    /// since the last call, and every chunk of a small terrain. A big one's
    /// come in as bodies near them ([`World::reach_terrain`]).
    fn sync_terrain(&mut self) {
        let shared = self.shared.clone();
        let mut shared = shared.borrow_mut();
        let terrain = &mut shared.terrain;
        if terrain.referent.is_none() || self.terrain.version == Some(terrain.version) {
            return;
        }
        self.terrain.version = Some(terrain.version);
        let mut stale: Vec<_> = self
            .terrain
            .chunks
            .iter()
            .filter(|(key, (stamp, _))| terrain.stamp(**key) != Some(*stamp))
            .map(|(key, _)| *key)
            .collect();
        // What rested on ground that changed wakes: it may be gone.
        let mut resting = Vec::new();
        for handle in stale.iter().flat_map(|key| &self.terrain.chunks[key].1) {
            self.touching(*handle, &mut resting);
        }
        for handle in resting {
            self.thaw(handle);
        }
        for key in &stale {
            for handle in self
                .terrain
                .chunks
                .remove(key)
                .map(|c| c.1)
                .unwrap_or_default()
            {
                self.colliders.remove(
                    handle,
                    &mut self.islands,
                    &mut self.bodies,
                    &mut self.soft,
                    true,
                );
                self.by_collider.remove(&handle);
                self.terrain.materials.remove(&handle);
            }
        }
        if terrain.is_small() {
            stale = terrain.chunks().into_iter().collect();
        } else if self.terrain.body.is_none() {
            let empty = ColliderBuilder::ball(0.0).enabled(false).build();
            // About two materials a chunk; past that they are made late.
            self.terrain.vacant = (0..terrain.grid.chunk_count() * 2)
                .map(|_| self.colliders.insert(empty.clone()))
                .collect();
            self.terrain.vacant.reverse();
        }
        stale.sort_unstable();
        self.add_terrain(terrain, &stale);
    }

    /// Adds the colliders of the chunks among `keys` that have none yet, and
    /// answers them.
    fn add_terrain(
        &mut self,
        terrain: &mut crate::terrain::Terrain,
        keys: &[rbx_terrain::ChunkKey],
    ) -> Vec<ColliderHandle> {
        let Some(referent) = terrain.referent else {
            return Vec::new();
        };
        let body = *self
            .terrain
            .body
            .get_or_insert_with(|| self.bodies.insert(RigidBodyBuilder::fixed().build()));
        let groups = self.terrain.groups.unwrap_or_default();
        terrain.build(keys);
        let mut added = Vec::new();
        for key in keys {
            if self.terrain.chunks.contains_key(key) {
                continue;
            }
            let (stamp, shapes) = terrain.shapes(*key);
            let mut handles = Vec::with_capacity(shapes.len());
            for (material, shape) in shapes {
                let surfaces = &mut self.surfaces;
                let surface = *self.terrain.surfaces.entry(*material).or_insert_with(|| {
                    let p = rbx_materials::physics::PHYSICS
                        .iter()
                        .find(|(n, _)| *n == material.name())
                        .map_or(part::PLASTIC, |(_, p)| *p);
                    surfaces.push(Surface {
                        friction: p[1],
                        elasticity: p[2],
                        friction_weight: p[3],
                        elasticity_weight: p[4],
                        conveyor: Vector::ZERO,
                        terrain: true,
                        volume: 0.0,
                    });
                    surfaces.len() - 1
                });
                // No density: they share a fixed body, and Rapier would work
                // out its mass from every triangle at each chunk added.
                let collider = ColliderBuilder::new(shape.clone())
                    .density(0.0)
                    .user_data(surface as u128)
                    .active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS)
                    .active_events(ActiveEvents::COLLISION_EVENTS)
                    .collision_groups(groups)
                    .build();
                let vacant = self.terrain.vacant.pop();
                let handle = match vacant.and_then(|h| Some((h, self.colliders.get_mut(h)?))) {
                    Some((handle, place)) => {
                        *place = collider;
                        self.colliders
                            .set_parent(handle, Some(body), &mut self.bodies);
                        handle
                    }
                    None => self
                        .colliders
                        .insert_with_parent(collider, body, &mut self.bodies),
                };
                self.by_collider.insert(handle, referent);
                self.terrain.materials.insert(handle, *material);
                handles.push(handle);
            }
            added.extend_from_slice(&handles);
            self.terrain.chunks.insert(*key, (*stamp, handles));
        }
        added
    }

    /// Adds the terrain near every free body that isn't in the world yet, so
    /// a body finds it there as if it always had been. `awake` leaves out
    /// the sleeping ones, which don't move within a frame.
    fn reach_terrain(&mut self, awake: bool) {
        let shared = self.shared.clone();
        let mut shared = shared.borrow_mut();
        let terrain = &mut shared.terrain;
        if terrain.referent.is_none() || terrain.is_small() {
            return;
        }
        let near = TERRAIN_NEAR.max(self.terrain.sight);
        let mut missing = Vec::new();
        for &i in &self.free {
            let Some(body) = self.bodies.get(self.assemblies[i].body) else {
                continue;
            };
            if awake && body.is_sleeping() {
                continue;
            }
            let mass = body.mass_properties();
            let centre = body.position() * mass.local_mprops.local_com;
            let extent = Vector::splat(mass.max_extent());
            let (mut lo, mut hi) = (centre - extent, centre + extent);
            if mass.max_extent() == 0.0 {
                // Rapier works it out in the body's first step.
                for collider in body
                    .colliders()
                    .iter()
                    .filter_map(|&c| self.colliders.get(c))
                {
                    let aabb = collider.compute_aabb();
                    (lo, hi) = (lo.min(aabb.mins), hi.max(aabb.maxs));
                }
            }
            let ahead = body.linvel() * FRAME;
            let chunks = terrain.chunks_in(lo.min(lo + ahead) - near, hi.max(hi + ahead) + near);
            missing.extend(chunks.filter(|key| !self.terrain.chunks.contains_key(key)));
        }
        if missing.is_empty() {
            return;
        }
        missing.sort_unstable();
        missing.dedup();
        let added = self.add_terrain(terrain, &missing);
        if !self.terrain.stepped {
            return;
        }
        // The broad phase takes in new colliders when it steps, and a
        // character looks for its floor before that.
        for handle in added {
            if let Some(collider) = self.colliders.get(handle) {
                let aabb = collider.compute_aabb();
                self.broad.set_aabb(&self.params, handle, aabb);
            }
        }
    }

    /// The anchored parts scripts moved since the last step, where they are
    /// now: colliders follow their bodies in the step, and a character
    /// looks for its floor before that (HumanoidPlatform `_passenger`: off
    /// the lift the very frame its edge passes).
    fn ready_moved(&mut self) {
        for &handle in self.moved_anchored.keys() {
            let Some(collider) = self.colliders.get_mut(handle) else {
                continue;
            };
            let body = collider.parent().and_then(|body| self.bodies.get(body));
            let (Some(body), Some(offset)) = (body, collider.position_wrt_parent()) else {
                continue;
            };
            collider.set_position(*body.position() * offset);
            let aabb = collider.compute_aabb();
            self.broad.set_aabb(&self.params, handle, aabb);
        }
    }

    /// Before anything asks this world what is under a character that looks
    /// up to `sight` below its root: the terrain there, wherever scripts or
    /// replication put it since the last step.
    pub(crate) fn ready_terrain(&mut self, sight: Real) {
        self.terrain.sight = sight;
        self.reach_terrain(false);
        self.ready_moved();
    }

    /// Lifts every free body with a part's centre inside terrain onto its
    /// surface: a block made under the collision surface comes up to rest
    /// on it (TerrainPhysics `placed_y`). A ball is left to fall through
    /// ([`Mixer::buried_ball`]).
    fn out_of_terrain(&mut self) {
        let shared = self.shared.clone();
        let mut shared = shared.borrow_mut();
        if shared.terrain.grid.chunk_count() == 0 {
            return;
        }
        for &i in &self.free {
            let assembly = &self.assemblies[i];
            if assembly.remote {
                continue;
            }
            let Some(body) = self.bodies.get(assembly.body).filter(|b| !b.is_sleeping()) else {
                continue;
            };
            let lift = body
                .colliders()
                .iter()
                .filter_map(|&c| self.colliders.get(c))
                .filter(|c| !c.is_sensor() && c.shape().as_ball().is_none())
                .filter_map(|c| {
                    let depth = shared.terrain.depth(c.position().translation)?;
                    Some(depth + c.compute_aabb().half_extents().y)
                })
                .fold(0.0, Real::max);
            if lift > 0.0 {
                let body = &mut self.bodies[assembly.body];
                body.set_translation(body.translation() + Vector::new(0.0, lift, 0.0), true);
            }
        }
    }

    /// Terrain water's push on every free body: the weight of the water
    /// each part displaces, up, where it displaces it, and a drag against
    /// the motion on the faces moving into it ([`Self::face_drag`];
    /// Buoyancy: blocks float as deep as their density, 1 being water's).
    /// `driven` bodies are characters, whose drag is their controller's.
    /// Force and torque for this frame, by body.
    fn water_forces(
        &self,
        gravity: Real,
        driven: &HashSet<RigidBodyHandle>,
        swimming: &HashSet<RigidBodyHandle>,
        steered: &HashSet<RigidBodyHandle>,
    ) -> Vec<(RigidBodyHandle, Vector, Vector)> {
        let shared = self.shared.borrow();
        let terrain = &shared.terrain;
        if !terrain.has_water() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for assembly in self.unanchored_assemblies().filter(|a| !a.remote) {
            let Some(body) = self.bodies.get(assembly.body).filter(|b| !b.is_sleeping()) else {
                continue;
            };
            let centre = body.center_of_mass();
            let character = driven.contains(&assembly.body);
            // Water takes a character once its middle is a stud from the
            // surface: the legs going in first don't slow the fall
            // (WaterEntry `_r6_lake4_trace`: slowing from 0.77 above).
            if (character && terrain.water_at(centre) < 0.25) || steered.contains(&assembly.body) {
                continue;
            }
            let (mut force, mut torque) = (Vector::ZERO, Vector::ZERO);
            for collider in body
                .colliders()
                .iter()
                .filter_map(|&c| self.colliders.get(c))
            {
                let shape = collider.shape();
                let local = shape.compute_local_aabb();
                let extent = local.maxs - local.mins;
                let n = (extent / WATER_SAMPLE)
                    .ceil()
                    .clamp(Vector::splat(2.0), Vector::splat(6.0));
                let step = extent / n;
                let mut points = Vec::new();
                for i in 0..(n.x * n.y * n.z) as usize {
                    let (nx, ny) = (n.x as usize, n.y as usize);
                    let at = Vector::new(
                        (i % nx) as Real,
                        ((i / nx) % ny) as Real,
                        (i / (nx * ny)) as Real,
                    );
                    let p = local.mins + (at + 0.5) * step;
                    if shape.contains_local_point(p) {
                        points.push(p);
                    }
                }
                if points.is_empty() {
                    continue;
                }
                let volume = self.surfaces[collider.user_data as usize].volume;
                let dv = volume / points.len() as Real;
                let edge = dv.cbrt();
                let pose = collider.position();
                for local_p in points {
                    let p = pose * local_p;
                    // Studs above the surface, from the water fraction
                    // there (it falls by a quarter a stud across it).
                    let above = (0.5 - terrain.water_at(p)) * 4.0;
                    let wet = (0.5 - above / edge).clamp(0.0, 1.0);
                    let v = body.velocity_at_point(p);
                    let drag = if character {
                        let k = if swimming.contains(&assembly.body) {
                            WATER_DRAG_SWIMMER
                        } else {
                            WATER_DRAG_CHARACTER
                        };
                        v * (k * dv * wet)
                    } else {
                        Self::face_drag(shape, terrain, pose, local_p, v, dv)
                    };
                    if wet == 0.0 && drag == Vector::ZERO {
                        continue;
                    }
                    let push = Vector::new(0.0, gravity * dv * wet, 0.0) - drag;
                    force += push;
                    torque += (p - centre).cross(push);
                }
            }
            if force != Vector::ZERO {
                out.push((assembly.body, force, torque));
            }
        }
        out
    }

    /// The drag on one sample of a part moving through water at `v`: the
    /// face it moves toward pushes back once that face is under, so a
    /// block entering water is braked where one bobbing up out of it
    /// coasts (Buoyancy `_d03`: it dips 0.54 under its float line and
    /// bobs back 0.55 over it). `dv` over the chord through the sample
    /// along the motion is the sample's share of that face.
    fn face_drag(
        shape: &dyn rapier3d::parry::shape::Shape,
        terrain: &crate::terrain::Terrain,
        pose: &Pose,
        local_p: Vector,
        v: Vector,
        dv: Real,
    ) -> Vector {
        let speed = v.length();
        if speed < 1e-9 {
            return Vector::ZERO;
        }
        let dir = pose.rotation.inverse() * (v / speed);
        let exit = |d: Vector| {
            shape
                .cast_local_ray(&Ray::new(local_p, d), Real::MAX, false)
                .unwrap_or(0.0)
        };
        let (ahead, behind) = (exit(dir), exit(-dir));
        let chord = ahead + behind;
        if chord < 1e-6 {
            return Vector::ZERO;
        }
        let face = pose * (local_p + dir * ahead);
        let depth = (terrain.water_at(face) - 0.5) * 4.0;
        let wet = (depth / WATER_FACE_RAMP).clamp(0.0, 1.0);
        v * (WATER_FACE_DRAG * dv / chord * wet)
    }

    /// Water's push as forces for one substep (`sign` 1), taken off after
    /// (-1). It wakes nothing: a body settled in water sleeps as one on the
    /// ground does (pushing woke every wet body every substep, so nothing
    /// in a sea ever slept).
    fn push_water(&mut self, wet: &[(RigidBodyHandle, Vector, Vector)], sign: Real) {
        for &(handle, force, torque) in wet {
            if let Some(body) = self.bodies.get_mut(handle) {
                body.add_force(force * sign, false);
                body.add_torque(torque * sign, false);
            }
        }
    }

    /// The terrain material a collider is, if it is terrain.
    pub(crate) fn terrain_material(
        &self,
        collider: ColliderHandle,
    ) -> Option<rbx_terrain::Material> {
        self.terrain.materials.get(&collider).copied()
    }

    pub fn is_part(&self, part: Ref) -> bool {
        self.parts.contains_key(&part)
    }

    pub fn is_joint(&self, joint: Ref) -> bool {
        self.joints.contains(&joint)
    }

    pub fn part_count(&self) -> usize {
        self.parts.len()
    }

    pub fn assembly_count(&self) -> usize {
        self.assemblies.len()
    }

    /// Throws the world away and builds it again from the workspace in
    /// `dom`: parts, assemblies, velocities as the DOM holds them.
    pub fn rebuild(&mut self, dom: &WeakDom, db: &ReflectionDatabase, groups: &CollisionGroups) {
        let welded = std::mem::take(&mut self.welded);
        *self = World::new(self.shared.clone());
        self.welded = welded;
        self.shared.borrow_mut().generation += 1;
        let Some(workspace) = dom
            .root_refs()
            .iter()
            .copied()
            .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
        else {
            return;
        };
        let mut all = Vec::new();
        let mut stack = vec![workspace];
        while let Some(at) = stack.pop() {
            let Some(instance) = dom.get(at) else {
                continue;
            };
            stack.extend(instance.children().iter().rev());
            all.push(instance);
        }
        let mut parts = Vec::new();
        let mut joints = Vec::new();
        let mut rigging = Vec::new();
        for instance in all {
            let at = instance.referent();
            if let Some(part) = PartData::read_in(dom, db, at) {
                parts.push(part);
            } else if let Some(joint) = Joint::read(dom, db, instance) {
                joints.push(joint);
            } else if is_constraint(instance.class()) {
                rigging.push(at);
            } else if is_no_collision(instance.class()) {
                self.keep_apart(db, at, Some(instance));
            }
        }
        let default = "Default".to_owned();
        let filter = groups
            .names()
            .iter()
            .enumerate()
            .filter(|(_, other)| groups.collides(&default, other))
            .fold(0u32, |bits, (j, _)| bits | (1 << j));
        self.terrain.groups = Some(InteractionGroups::new(
            Group::from_bits_truncate(1 << groups.index(&default)),
            Group::from_bits_truncate(filter),
            InteractionTestMode::And,
        ));
        self.sync_terrain();
        self.shared.borrow_mut().masses.clear();
        self.add_assemblies(&parts, &joints, groups);
        self.add_constraints(dom, db, &rigging);
        // A change to a constraint or its attachments rebuilds the world.
        for &referent in &rigging {
            self.joints.insert(referent);
            if let Some(instance) = dom.get(referent) {
                for name in ["Attachment0", "Attachment1"] {
                    if let Some(Variant::Ref(a)) = instance.properties().get(name) {
                        self.joints.insert(*a);
                    }
                }
            }
        }
    }

    /// `parts` as assemblies, joined by `joints`.
    fn add_assemblies(&mut self, parts: &[PartData], joints: &[Joint], groups: &CollisionGroups) {
        let index: HashMap<Ref, usize> = parts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.referent, i))
            .collect();
        let mut sets = UnionFind::new(parts.len());
        for joint in joints {
            self.joints.insert(joint.referent);
            self.joint_ends
                .insert(joint.referent, (joint.part0, joint.part1));
            *self.joints_by_part.get_mut() = None;
            self.jointed.extend([joint.part0, joint.part1]);
            if let (Some(&a), Some(&b)) = (index.get(&joint.part0), index.get(&joint.part1)) {
                sets.union(a, b);
                if joint.measures && parts[a].anchored && parts[b].anchored {
                    let offset = pose_of(&parts[a].cframe).inverse() * pose_of(&parts[b].cframe);
                    self.welded.entry(joint.referent).or_insert(offset);
                }
            }
        }
        let mut groups_of: HashMap<usize, Vec<usize>> = HashMap::default();
        for i in 0..parts.len() {
            groups_of.entry(sets.find(i)).or_default().push(i);
        }
        let mut members: Vec<Vec<usize>> = groups_of.into_values().collect();
        members.sort_by_key(|m| m[0]);
        for member in members {
            self.add_assembly(parts, &member, groups);
        }
        self.publish_masses(parts);
    }

    /// Builds what is new under `roots` (in Workspace) as new assemblies,
    /// leaving the rest of the world as it is. The joints between them and
    /// parts already built go to `later`, for [`World::rejoin`], and the
    /// constraints to `rig`.
    pub fn add(
        &mut self,
        dom: &WeakDom,
        db: &ReflectionDatabase,
        groups: &CollisionGroups,
        roots: &[Ref],
        later: &mut Vec<Ref>,
        rig: &mut Vec<Ref>,
    ) {
        let mut parts = Vec::new();
        let mut joints = Vec::new();
        let mut seen = HashSet::default();
        // In the order a whole build meets them (pre-order), so a world
        // built bit by bit steps as one built at once.
        let mut stack: Vec<Ref> = roots.iter().rev().copied().collect();
        while let Some(at) = stack.pop() {
            let Some(instance) = dom.get(at).filter(|_| seen.insert(at)) else {
                continue;
            };
            stack.extend(instance.children().iter().rev().copied());
            if self.parts.contains_key(&at) || self.joints.contains(&at) {
                continue;
            }
            if let Some(part) = PartData::read_in(dom, db, at) {
                // A joint that came first and waited for it (a character
                // streams in piece by piece) is made once it is built.
                let mut waiting = self.joints_of(at);
                waiting.sort_unstable();
                later.extend(waiting);
                parts.push(part);
            } else if let Some(joint) = Joint::read(dom, db, instance) {
                // Joined to what's built: its assemblies are built again
                // with it (see [`World::rejoin`]).
                if self.parts.contains_key(&joint.part0) || self.parts.contains_key(&joint.part1) {
                    later.push(at);
                    continue;
                }
                joints.push(joint);
            } else if is_constraint(instance.class()) {
                rig.push(at);
            } else if is_no_collision(instance.class()) {
                self.keep_apart(db, at, Some(instance));
            }
        }
        if parts.is_empty() && joints.is_empty() {
            return;
        }
        self.add_assemblies(&parts, &joints, groups);
        self.shared.borrow_mut().generation += 1;
        self.fresh = true;
    }

    /// Takes out the parts and joints in `gone` (no longer in Workspace),
    /// leaving the rest of the world as it is. An assembly losing only some
    /// of its parts is built again from the ones that stay, grouped by the
    /// joints left between them. A joint between two parts that stay goes
    /// to `later`, for [`World::rejoin`]. `false`, with nothing changed in
    /// the world, when it needs a rebuild: a part that stays but can't be
    /// read.
    #[allow(clippy::too_many_arguments)]
    pub fn remove(
        &mut self,
        dom: &WeakDom,
        db: &ReflectionDatabase,
        groups: &CollisionGroups,
        gone: &[Ref],
        present: impl Fn(Ref) -> bool,
        later: &mut Vec<Ref>,
        rig: &mut Vec<Ref>,
    ) -> bool {
        let mut assemblies = std::collections::BTreeSet::new();
        for &r in gone {
            if let Some(placed) = self.parts.get(&r) {
                assemblies.insert(placed.assembly);
            } else if let Some(&(a, b)) = self.joint_ends.get(&r) {
                if [a, b]
                    .iter()
                    .all(|&p| self.parts.contains_key(&p) && present(p))
                {
                    later.push(r);
                }
            } else if self.is_rigged(r) {
                rig.push(r);
            } else if self.apart.has(r) {
                self.keep_apart(db, r, None);
            } else if self.joints.contains(&r) {
                rig.extend(self.rigged_on(r));
            }
        }
        let (split, assemblies): (
            std::collections::BTreeSet<usize>,
            std::collections::BTreeSet<usize>,
        ) = assemblies
            .into_iter()
            .partition(|&i| self.assemblies[i].parts.iter().any(|&p| present(p)));
        let Some(kept) = split
            .iter()
            .flat_map(|&i| self.assemblies[i].parts.iter().copied())
            .filter(|&p| present(p))
            .map(|p| PartData::read_in(dom, db, p))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        let bodies = assemblies
            .iter()
            .map(|&i| self.assemblies[i].body)
            .collect();
        rig.extend(self.unrig(&bodies));
        for &r in gone {
            if !later.contains(&r) {
                self.joints.remove(&r);
                self.joint_ends.remove(&r);
                *self.joints_by_part.get_mut() = None;
            }
        }
        if !assemblies.is_empty() {
            for i in assemblies {
                self.take_out(i);
            }
            self.shared.borrow_mut().generation += 1;
        }
        if !split.is_empty() {
            self.regroup(groups, &split, kept, Vec::new(), rig);
        }
        true
    }

    /// Builds the assemblies of `parts` again from the DOM, joined as they
    /// were: a part's size, shape, anchoring or surface changed. `false`,
    /// with nothing changed, when one of their parts is gone.
    pub fn refit(
        &mut self,
        dom: &WeakDom,
        db: &ReflectionDatabase,
        groups: &CollisionGroups,
        parts: &[Ref],
        rig: &mut Vec<Ref>,
    ) -> bool {
        let assemblies: std::collections::BTreeSet<usize> = parts
            .iter()
            .filter_map(|p| self.parts.get(p).map(|placed| placed.assembly))
            .collect();
        let mut rebuilt = Vec::new();
        for &i in &assemblies {
            let Some(data) = self.assemblies[i]
                .parts
                .iter()
                .map(|p| PartData::read_in(dom, db, *p))
                .collect::<Option<Vec<_>>>()
            else {
                return false;
            };
            rebuilt.push(data);
        }
        let bodies = assemblies
            .iter()
            .map(|&i| self.assemblies[i].body)
            .collect();
        rig.extend(self.unrig(&bodies));
        for i in assemblies {
            self.take_out(i);
        }
        for data in &rebuilt {
            self.add_assembly(data, &(0..data.len()).collect::<Vec<_>>(), groups);
            self.publish_masses(data);
        }
        if !rebuilt.is_empty() {
            self.shared.borrow_mut().generation += 1;
            self.fresh = true;
        }
        true
    }

    /// Builds again the assemblies the joints in `changed` join or used to
    /// join, grouped by the joints as they are now: a weld made, broken or
    /// moved to other parts. The rest of the world stays as it is, so a
    /// script welding a car together doesn't rebuild a whole city. `false`,
    /// with nothing changed, when that isn't enough: a part they name that
    /// is in the workspace but not built, or a constraint on one of them.
    pub fn rejoin(
        &mut self,
        dom: &WeakDom,
        db: &ReflectionDatabase,
        groups: &CollisionGroups,
        changed: &[Ref],
        placed: impl Fn(Ref) -> bool,
        rig: &mut Vec<Ref>,
    ) -> bool {
        if changed.is_empty() {
            return true;
        }
        // In the order given, so a replay rebuilds the same way.
        let mut once = HashSet::default();
        let now: Vec<(Ref, Option<Joint>)> = changed
            .iter()
            .filter(|&&r| once.insert(r))
            .map(|&r| {
                let joint = dom
                    .get(r)
                    .filter(|_| placed(r))
                    .and_then(|instance| Joint::read(dom, db, instance));
                (r, joint)
            })
            .collect();
        let mut touched = HashSet::default();
        for (r, joint) in &now {
            if let Some(&(a, b)) = self.joint_ends.get(r) {
                touched.extend([a, b]);
            }
            if let Some(joint) = joint {
                touched.extend([joint.part0, joint.part1]);
            }
        }
        let mut assemblies = std::collections::BTreeSet::new();
        for &part in &touched {
            match self.parts.get(&part) {
                Some(placed) => {
                    assemblies.insert(placed.assembly);
                }
                None if placed(part) => return false,
                None => {}
            }
        }
        let Some(data) = assemblies
            .iter()
            .flat_map(|&i| self.assemblies[i].parts.iter())
            .map(|p| PartData::read_in(dom, db, *p))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        for (r, _) in &now {
            self.joints.remove(r);
            self.joint_ends.remove(r);
            *self.joints_by_part.get_mut() = None;
        }
        let new = now.into_iter().filter_map(|(_, joint)| joint).collect();
        self.regroup(groups, &assemblies, data, new, rig);
        true
    }

    /// Takes `assemblies` out and builds `parts` (what stays of them, read
    /// from the DOM) again, joined by the joints kept between them and
    /// `new` ones.
    fn regroup(
        &mut self,
        groups: &CollisionGroups,
        assemblies: &std::collections::BTreeSet<usize>,
        parts: Vec<PartData>,
        new: Vec<Joint>,
        rig: &mut Vec<Ref>,
    ) {
        let members: HashSet<Ref> = parts.iter().map(|p| p.referent).collect();
        let mut joints: Vec<Joint> = self
            .joint_ends
            .iter()
            .filter(|(_, (a, b))| members.contains(a) && members.contains(b))
            .map(|(&referent, &(part0, part1))| Joint {
                referent,
                part0,
                part1,
                measures: false,
            })
            .collect();
        joints.sort_by_key(|j| j.referent);
        joints.extend(new);
        let bodies = assemblies
            .iter()
            .map(|&i| self.assemblies[i].body)
            .collect();
        rig.extend(self.unrig(&bodies));
        for &i in assemblies {
            self.take_out(i);
        }
        self.add_assemblies(&parts, &joints, groups);
        // Joined or let go, they move from here, as a whole build's would.
        for part in &parts {
            if let Some(placed) = self.parts.get(&part.referent) {
                let handle = self.assemblies[placed.assembly].body;
                if let Some(body) = self.bodies.get_mut(handle) {
                    body.wake_up(true);
                }
                self.thaw(handle);
            }
        }
        self.shared.borrow_mut().generation += 1;
        self.fresh = true;
    }

    /// Takes assembly `i`'s body and parts out of the world; it stays in
    /// the list, dead, skipped like an anchored one.
    fn take_out(&mut self, i: usize) {
        let assembly = &mut self.assemblies[i];
        let mut shared = self.shared.borrow_mut();
        for part in std::mem::take(&mut assembly.parts) {
            self.parts.remove(&part);
            self.posed.forget(part);
            shared.masses.remove(&part);
        }
        assembly.anchored = true;
        if let Ok(at) = self.free.binary_search(&i) {
            self.free.remove(at);
        }
        let handle = assembly.body;
        drop(shared);
        // What rested on it wakes and falls (SleepWake `upper_dy_30`).
        let partners = self.partners(handle);
        let assembly = &mut self.assemblies[i];
        if let Some(body) = self.bodies.remove(
            assembly.body,
            &mut self.islands,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            &mut self.soft,
            true,
        ) {
            for collider in body.colliders() {
                self.by_collider.remove(collider);
            }
        }
        for partner in partners {
            self.thaw(partner);
        }
    }

    fn add_assembly(&mut self, parts: &[PartData], member: &[usize], groups: &CollisionGroups) {
        let anchored = member.iter().any(|&i| parts[i].anchored);
        let root = root_part(parts, member);
        // Root part first: its network owner is the assembly's.
        let referents: Vec<Ref> = std::iter::once(root)
            .chain(member.iter().copied().filter(|&i| i != root))
            .map(|i| parts[i].referent)
            .collect();
        let remote = !anchored && self.shared.borrow().ownership.remote(&referents);
        let client = self.shared.borrow().players.client;
        let root_pose = pose_of(&parts[root].cframe);
        let builder = if anchored {
            RigidBodyBuilder::fixed()
        } else if remote {
            RigidBodyBuilder::kinematic_position_based()
        } else {
            RigidBodyBuilder::dynamic()
                .angular_damping(ANGULAR_DAMPING)
                .linvel(vec3(parts[root].linear_velocity))
                .angvel(vec3(parts[root].angular_velocity))
        };
        let assembly = self.assemblies.len();
        // Fast rotation: Rapier otherwise caps a spin at 45° a substep
        // (188 rad/s), kept for a fixed or held body that turns dynamic.
        let body = self.bodies.insert(
            builder
                .pose(root_pose)
                .allow_fast_rotation(true)
                .user_data(assembly as u128)
                .build(),
        );
        let activation = self.bodies[body].activation_mut();
        activation.normalized_linear_threshold = SLEEP_SPEED / 2.0;
        activation.time_until_sleep = SLEEP_AFTER;
        for &i in member {
            let part = &parts[i];
            let offset = root_pose.inverse() * pose_of(&part.cframe);
            let surface = self.surfaces.len();
            self.surfaces.push(Surface {
                friction: part.physics[1],
                elasticity: part.physics[2],
                friction_weight: part.physics[3],
                elasticity_weight: part.physics[4],
                conveyor: if anchored {
                    vec3(parts[root].linear_velocity)
                } else {
                    Vector::ZERO
                },
                terrain: false,
                volume: part.volume(),
            });
            // A massless part adds no mass, unless it is the root (docs).
            let density = if part.massless && i != root {
                0.0
            } else {
                part.physics[0]
            };
            let group = groups.index(&part.collision_group);
            let filter = groups
                .names()
                .iter()
                .enumerate()
                .filter(|(_, other)| groups.collides(&part.collision_group, other))
                .fold(0u32, |bits, (j, _)| bits | (1 << j));
            let mut collider = part.shape_collider().position(offset);
            collider.mass_properties = part.body_mass(density.into());
            let collider = collider
                .sensor(!part.can_collide)
                .user_data(surface as u128)
                .active_hooks(hooks(remote, client) | self.apart.hooks(part.referent))
                .active_events(if part.can_touch {
                    ActiveEvents::COLLISION_EVENTS
                } else {
                    ActiveEvents::empty()
                })
                .collision_groups(InteractionGroups::new(
                    Group::from_bits_truncate(1 << group),
                    Group::from_bits_truncate(filter),
                    InteractionTestMode::And,
                ))
                .active_collision_types(collision_types(remote, client))
                .build();
            let handle = pieces::standing(|| {
                self.colliders
                    .insert_with_parent(collider, body, &mut self.bodies)
            });
            self.by_collider.insert(handle, part.referent);
            self.parts.insert(
                part.referent,
                Placed {
                    assembly,
                    offset,
                    can_touch: part.can_touch,
                    anchored: part.anchored,
                    collider: handle,
                },
            );
        }
        let volume = member.iter().map(|&i| parts[i].volume()).sum();
        if !anchored {
            self.free.push(self.assemblies.len());
        }
        let holder = std::iter::once(root)
            .chain(member.iter().copied())
            .find(|&i| parts[i].anchored)
            .map(|i| parts[i].referent);
        self.assemblies.push(Assembly {
            body,
            volume,
            parts: referents,
            anchored,
            holder,
            remote,
            size: member
                .iter()
                .map(|&i| {
                    let s = parts[i].size;
                    Real::from(s.x.min(s.y).min(s.z))
                })
                .fold(0.0, Real::max),
            rate: std::cell::Cell::new(4),
            was_free: std::cell::Cell::new(false),
            moved: std::cell::Cell::new(true),
            frozen: false,
            rest: std::cell::Cell::new((Pose::IDENTITY, 0.0)),
        });
    }

    fn publish_masses(&self, parts: &[PartData]) {
        let mut shared = self.shared.borrow_mut();
        for part in parts {
            let Some(placed) = self.parts.get(&part.referent) else {
                continue;
            };
            let assembly = &self.assemblies[placed.assembly];
            // A massless part reads 0 unless it is the root (Studio).
            let own =
                if part.worn || part.massless && assembly.parts.first() != Some(&part.referent) {
                    0.0
                } else {
                    part.volume() * f64::from(part.physics[0])
                };
            let total = if assembly.anchored {
                f64::INFINITY
            } else {
                self.bodies.get(assembly.body).map_or(own, |b| b.mass())
            };
            shared.masses.insert(part.referent, (own, total));
        }
    }

    /// Moves `part` to `cframe` as a script's `CFrame` write does: what is
    /// rigidly joined to it comes along, keeping its offset. An anchored
    /// part joined to another anchored one is its own assembly in Roblox,
    /// so it stays when the other moves and moves alone when written.
    ///
    /// Returns the parts an anchored assembly carried along, with where
    /// they stand now: physics writes back the unanchored assemblies only.
    pub fn teleport(&mut self, part: Ref, cframe: &CFrameData) -> Vec<(Ref, CFrameData)> {
        let Some(placed) = self.parts.get(&part) else {
            return Vec::new();
        };
        let (index, offset, anchored) = (placed.assembly, placed.offset, placed.anchored);
        self.rehold(index);
        let (handle, holder) = {
            let assembly = &self.assemblies[index];
            (assembly.body, assembly.holder)
        };
        if anchored && holder != Some(part) {
            self.place_alone(part, cframe);
            return Vec::new();
        }
        self.note_posed(index);
        let shown = self
            .parts
            .get(&part)
            .map_or(offset, |p| self.shown(part, p));
        let pose = pose_of(cframe) * shown.inverse();
        self.thaw(handle);
        let Some(body) = self.bodies.get_mut(handle) else {
            return Vec::new();
        };
        let was = *body.position();
        body.set_position(pose, true);
        let assembly = &self.assemblies[index];
        if assembly.anchored {
            self.note_moved_anchored(handle);
        }
        let assembly = &self.assemblies[index];
        if !assembly.held() || assembly.parts.len() < 2 {
            return Vec::new();
        }
        let mut carried = Vec::new();
        let mut stay = Vec::new();
        for &other in assembly.parts.iter().filter(|&&other| other != part) {
            let Some(placed) = self.parts.get(&other) else {
                continue;
            };
            if placed.anchored && holder != Some(other) {
                stay.push((other, was * placed.offset));
            } else {
                carried.push((other, cframe_of(&(pose * self.shown(other, placed)))));
            }
        }
        for (other, at) in stay {
            self.set_offset(other, pose.inverse() * at);
        }
        carried
    }

    /// A script or the server moved `part` to `to`: what holds to it went
    /// along, see [`World::took_along`].
    pub fn note_moved(&mut self, part: Ref, to: CFrameData) {
        let held = (self.parts.get(&part)).is_some_and(|p| self.assemblies[p.assembly].held());
        if !held {
            self.moved_loose.push((part, to));
        }
    }

    /// `part` was anchored or let go. Its assembly is only built again with
    /// the next step, but what a script moves until then goes by it: a part
    /// let go follows, an anchored one stays.
    pub fn set_anchored(&mut self, part: Ref, anchored: bool) {
        let Some(placed) = self.parts.get_mut(&part) else {
            return;
        };
        placed.anchored = anchored;
        self.reheld.insert(placed.assembly);
    }

    /// Finds assembly `index`'s holder again if a part of it was anchored or
    /// let go.
    fn rehold(&mut self, index: usize) {
        if self.reheld.is_empty() || !self.reheld.remove(&index) {
            return;
        }
        let mut parts = self.assemblies[index].parts.iter().copied();
        let holder = parts.find(|p| self.parts.get(p).is_some_and(|p| p.anchored));
        self.assemblies[index].holder = holder;
    }

    /// Whether `part` is anchored, one just let go no more.
    pub(crate) fn is_anchored(&self, part: Ref) -> bool {
        self.parts.get(&part).is_some_and(|p| p.anchored)
    }

    /// How `joint`, a `WeldConstraint`, holds its second part to the first
    /// when both are anchored.
    pub(crate) fn welded(&self, joint: Ref) -> Option<(Ref, Ref, Pose)> {
        let (a, b) = *self.joint_ends.get(&joint)?;
        Some((a, b, *self.welded.get(&joint)?))
    }

    /// Has the `WeldConstraint`s between `part` and other anchored parts
    /// hold them as they stand now, those that already did too if `anew`.
    pub(crate) fn measure_welds(&mut self, dom: &WeakDom, part: Ref, anew: bool) {
        for joint in self.joints_of(part) {
            let class = dom.get(joint).map(|i| i.class());
            let Some(&(a, b)) = self.joint_ends.get(&joint) else {
                continue;
            };
            if class != Some("WeldConstraint")
                || !(self.is_anchored(a) && self.is_anchored(b))
                || !anew && self.welded.contains_key(&joint)
            {
                continue;
            }
            if let (Some(a), Some(b)) = (self.stands(a), self.stands(b)) {
                self.welded.insert(joint, a.inverse() * b);
            }
        }
    }

    /// `joints` hold nothing apart any more, or are about to be measured
    /// again.
    pub(crate) fn forget_welds(&mut self, joints: &[Ref]) {
        if !self.welded.is_empty() {
            for joint in joints {
                self.welded.remove(joint);
            }
        }
    }

    /// Where `part` is shown.
    pub(crate) fn stands(&self, part: Ref) -> Option<Pose> {
        let placed = self.parts.get(&part)?;
        let body = self.bodies.get(self.assemblies[placed.assembly].body)?;
        Some(*body.position() * self.shown(part, placed))
    }

    /// Where the parts belong of loose assemblies moved since the last step,
    /// by the last move of each. Asked once: before they are built again
    /// from the DOM.
    pub fn took_along(&mut self) -> Vec<(Ref, CFrameData)> {
        let mut once = HashSet::default();
        let mut along = Vec::new();
        for (part, to) in std::mem::take(&mut self.moved_loose).iter().rev() {
            let Some(placed) = self.parts.get(part) else {
                continue;
            };
            let assembly = &self.assemblies[placed.assembly];
            if assembly.anchored || !once.insert(placed.assembly) {
                continue;
            }
            let pose = pose_of(to) * self.shown(*part, placed).inverse();
            for other in &assembly.parts {
                if let Some(placed) = self.parts.get(other) {
                    along.push((*other, cframe_of(&(pose * self.shown(*other, placed)))));
                }
            }
        }
        along
    }

    /// Has the pair filter look at `handle`'s colliders' new contacts this
    /// step (see [`Unnoticed`]).
    fn note_moved_anchored(&mut self, handle: RigidBodyHandle) {
        let Some(body) = self.bodies.get(handle) else {
            return;
        };
        for &collider in body.colliders() {
            if let Some(c) = self.colliders.get_mut(collider) {
                let had = c.active_hooks().contains(ActiveHooks::FILTER_CONTACT_PAIRS);
                self.moved_anchored.entry(collider).or_insert(had);
                c.set_active_hooks(c.active_hooks() | ActiveHooks::FILTER_CONTACT_PAIRS);
            }
        }
    }

    /// Moves `part` on its own, its assembly left where it is: a script's
    /// `Position` write to a part held by a `WeldConstraint`, which keeps
    /// the new offset from then on (the docs' "Repositioning behavior").
    pub fn place_alone(&mut self, part: Ref, cframe: &CFrameData) {
        let Some(placed) = self.parts.get(&part) else {
            return;
        };
        let (handle, offset) = (self.assemblies[placed.assembly].body, placed.offset);
        self.thaw(handle);
        let Some(body) = self.bodies.get_mut(handle) else {
            return;
        };
        if body.colliders().len() < 2 {
            let pose = pose_of(cframe) * offset.inverse();
            body.set_position(pose, true);
            return;
        }
        let offset = body.position().inverse() * pose_of(cframe);
        body.wake_up(true);
        self.set_offset(part, offset);
    }

    /// Puts `part`'s collider at `offset` in its body's frame.
    fn set_offset(&mut self, part: Ref, offset: Pose) {
        let Some(placed) = self.parts.get_mut(&part) else {
            return;
        };
        placed.offset = offset;
        self.posed.forget(part);
        self.shifted.push(part);
    }

    /// Hands the engine the offsets given since the last step, now that every
    /// body is where it stays until it. A script drives a model of anchored
    /// parts by writing each of them, each moved in its body on its own.
    fn apply_offsets(&mut self) {
        for part in std::mem::take(&mut self.shifted) {
            let Some(placed) = self.parts.get(&part) else {
                continue;
            };
            let Some(body) = self.bodies.get(self.assemblies[placed.assembly].body) else {
                continue;
            };
            let Some(collider) = self.colliders.get_mut(placed.collider) else {
                continue;
            };
            match body.is_fixed() {
                true => collider.shift_in_parent(placed.offset, body.position()),
                // Its mass moves with it.
                false => collider.set_position_wrt_parent(placed.offset),
            }
        }
    }

    /// Whether `part`'s assembly is anchored and already puts `part` at
    /// `cframe` (as [`same_place`] has it): moving it there again would
    /// carry the rest of the assembly nowhere. A script pivoting a welded
    /// model writes every part, and the first write has moved them all.
    pub fn stands_at(&self, part: Ref, cframe: &CFrameData) -> bool {
        let Some(placed) = self.parts.get(&part) else {
            return false;
        };
        let assembly = &self.assemblies[placed.assembly];
        assembly.anchored
            && self.bodies.get(assembly.body).is_some_and(|body| {
                same_place(
                    &cframe_of(&(*body.position() * self.shown(part, placed))),
                    cframe,
                )
            })
    }

    /// Whether `part`'s assembly is anchored.
    pub fn is_held(&self, part: Ref) -> bool {
        self.parts
            .get(&part)
            .is_some_and(|p| self.assemblies[p.assembly].anchored)
    }

    /// Whether a `WeldConstraint` holds `part`.
    pub fn weld_constrained(&self, dom: &WeakDom, part: Ref) -> bool {
        self.joints_of(part)
            .iter()
            .any(|j| dom.get(*j).is_some_and(|i| i.class() == "WeldConstraint"))
    }

    /// The parts `joint` holds together.
    pub(crate) fn ends(&self, joint: Ref) -> Option<(Ref, Ref)> {
        self.joint_ends.get(&joint).copied()
    }

    /// The joints that name `part`, whether it is built or not.
    pub(crate) fn joints_of(&self, part: Ref) -> Vec<Ref> {
        if !self.jointed.contains(&part) {
            return Vec::new();
        }
        let mut index = self.joints_by_part.borrow_mut();
        let index = index.get_or_insert_with(|| {
            let mut index: HashMap<Ref, Vec<Ref>> = HashMap::default();
            for (&joint, &(a, b)) in &self.joint_ends {
                index.entry(a).or_default().push(joint);
                index.entry(b).or_default().push(joint);
            }
            index
        });
        index.get(&part).cloned().unwrap_or_default()
    }

    /// The joints that hold their parts together by `attachment`: a
    /// `RigidConstraint` or a kinematic `AnimationConstraint`.
    pub(crate) fn rigid_on(&self, dom: &WeakDom, attachment: Ref) -> Vec<Ref> {
        let by_it = |joint: &Ref| {
            dom.get(*joint).is_some_and(|joint| {
                ["Attachment0", "Attachment1"].iter().any(|name| {
                    matches!(joint.properties().get(name), Some(Variant::Ref(a)) if *a == attachment)
                })
            })
        };
        let mut on = dom
            .parent(attachment)
            .map(|part| self.joints_of(part))
            .unwrap_or_default();
        on.retain(by_it);
        on
    }

    /// A script's velocity write.
    pub fn set_velocity(&mut self, part: Ref, velocity: Vector3Data, angular: bool) {
        let Some(index) = self.parts.get(&part).map(|p| p.assembly) else {
            return;
        };
        let assembly = &self.assemblies[index];
        if assembly.anchored && !angular {
            if let Some(body) = self.bodies.get(assembly.body) {
                for collider in body.colliders() {
                    let surface = self.colliders.get(*collider).map(|c| c.user_data as usize);
                    if let Some(surface) = surface.and_then(|s| self.surfaces.get_mut(s)) {
                        surface.conveyor = vec3(velocity);
                    }
                }
            }
            return;
        }
        let handle = assembly.body;
        self.thaw(handle);
        let assembly = &self.assemblies[index];
        // A speed under the sleep speed wakes the body without restarting
        // its rest timer: a resting block given one is asleep again a frame
        // later (SleepPile `slide_*`).
        if let Some(body) = self.bodies.get_mut(assembly.body) {
            let v = vec3(velocity);
            if angular {
                body.set_angvel(v, false);
            } else {
                body.set_linvel(v, false);
            }
            body.wake_up(v.length() >= SLEEP_SPEED);
        }
    }

    /// A client's parts its scripts listen to touches of, for this frame.
    pub fn set_listened(&mut self, listened: HashSet<Ref>) {
        self.listened = Some(listened);
    }

    /// Hands assemblies to and from other peers as ownership changed:
    /// a remote one is kinematic, moved where replication puts it. One
    /// taken over carries on at the velocities its last owner gave it
    /// (replicated into `dom`), as Roblox hands over a moving assembly.
    pub fn sync_ownership(&mut self, dom: &WeakDom, db: &ReflectionDatabase) {
        let shared = self.shared.clone();
        let shared = shared.borrow();
        for &i in &self.free {
            let assembly = &mut self.assemblies[i];
            let remote = shared.ownership.remote(&assembly.parts);
            let client = shared.players.client;
            if remote == assembly.remote {
                continue;
            }
            assembly.remote = remote;
            assembly.frozen = false;
            let Some(body) = self.bodies.get_mut(assembly.body) else {
                continue;
            };
            body.set_body_type(
                if remote {
                    RigidBodyType::KinematicPositionBased
                } else {
                    RigidBodyType::Dynamic
                },
                true,
            );
            if let (false, Some(&part)) = (remote, assembly.parts.first()) {
                let velocity = |name| Vector::from(crate::humanoid::vector(dom, db, part, name));
                body.set_linvel(velocity("AssemblyLinearVelocity"), true);
                body.set_angvel(velocity("AssemblyAngularVelocity"), true);
                body.set_angular_damping(ANGULAR_DAMPING);
            }
            for collider in body.colliders().to_vec() {
                if let Some(c) = self.colliders.get_mut(collider) {
                    c.set_active_collision_types(collision_types(remote, client));
                    let part = self.by_collider.get(&collider);
                    let apart = part.map_or(ActiveHooks::empty(), |&p| self.apart.hooks(p));
                    c.set_active_hooks(hooks(remote, client) | apart);
                }
            }
        }
    }

    /// Whether another peer simulates `part`.
    pub fn is_remote(&self, part: Ref) -> bool {
        self.parts
            .get(&part)
            .is_some_and(|p| self.assemblies[p.assembly].remote)
    }

    /// The parts of the assembly `part` is in, its root part first.
    pub fn assembly_parts(&self, part: Ref) -> &[Ref] {
        self.parts
            .get(&part)
            .map_or(&[], |p| &self.assemblies[p.assembly].parts)
    }

    /// The parts of every unanchored assembly, its root part first.
    pub fn unanchored(&self) -> Vec<Vec<Ref>> {
        self.unanchored_assemblies()
            .map(|a| a.parts.clone())
            .collect()
    }

    fn unanchored_assemblies(&self) -> impl Iterator<Item = &Assembly> + '_ {
        self.free.iter().map(|&i| &self.assemblies[i])
    }

    /// How far to move `body` to take it out of everything it has gone
    /// into: along the deepest contact's normal.
    fn way_out(&self, body: RigidBodyHandle) -> Vector {
        let Some(rigid) = self.bodies.get(body) else {
            return Vector::ZERO;
        };
        let velocity = rigid.linvel();
        let mut out = Vector::ZERO;
        for &handle in rigid.colliders() {
            let Some(collider) = self.colliders.get(handle) else {
                continue;
            };
            let mut met: Vec<ColliderHandle> = self
                .narrow
                .contact_pairs_with(handle)
                .map(|pair| {
                    if pair.collider1 == handle {
                        pair.collider2
                    } else {
                        pair.collider1
                    }
                })
                .collect();
            for fixed in self.fixed_around(collider) {
                if !met.contains(&fixed) {
                    met.push(fixed);
                }
            }
            for met in met {
                let Some(other) = self.colliders.get(met) else {
                    continue;
                };
                if other.parent() == Some(body)
                    || other.is_sensor()
                    || (self.apart).pair(&self.by_collider, handle, met).is_some()
                {
                    continue;
                }
                let found = rapier3d::parry::query::contact(
                    collider.position(),
                    collider.shape(),
                    other.position(),
                    other.shape(),
                    0.0,
                );
                let Ok(Some(contact)) = found else {
                    continue;
                };
                let mut push = contact.normal1 * contact.dist;
                // Gone in past halfway, the shortest way out is the far
                // side: back along the way it came instead.
                if push.dot(velocity) > 0.0 && velocity.length() > 0.0 {
                    let mut from = *collider.position();
                    from.translation -= velocity * FRAME;
                    let options = rapier3d::parry::query::ShapeCastOptions {
                        max_time_of_impact: FRAME,
                        ..Default::default()
                    };
                    let hit = rapier3d::parry::query::cast_shapes(
                        &from,
                        velocity,
                        collider.shape(),
                        other.position(),
                        Vector::ZERO,
                        other.shape(),
                        options,
                    );
                    if let Ok(Some(hit)) = hit {
                        push = -velocity * (FRAME - hit.time_of_impact);
                    }
                }
                if push.length() > out.length() {
                    out = push;
                }
            }
        }
        out
    }

    /// The bodies `handle` is in contact with.
    fn partners(&self, handle: RigidBodyHandle) -> Vec<RigidBodyHandle> {
        let Some(body) = self.bodies.get(handle) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for &collider in body.colliders() {
            self.touching(collider, &mut out);
        }
        out.retain(|other| *other != handle);
        out
    }

    /// Adds the bodies `collider` touches to `out`, each once.
    fn touching(&self, collider: ColliderHandle, out: &mut Vec<RigidBodyHandle>) {
        for pair in self.narrow.contact_pairs_with(collider) {
            if !pair.has_any_active_contact() {
                continue;
            }
            let other = if pair.collider1 == collider {
                pair.collider2
            } else {
                pair.collider1
            };
            if let Some(parent) = self.colliders.get(other).and_then(|c| c.parent()) {
                if !out.contains(&parent) {
                    out.push(parent);
                }
            }
        }
    }

    /// How fast `body`'s farthest point moves (studs/s).
    fn speed(body: &RigidBody) -> Real {
        body.linvel().length() + body.angvel().length() * body.mass_properties().max_extent()
    }

    /// Wakes a frozen body (see [`World::freeze_resting`]).
    fn thaw(&mut self, handle: RigidBodyHandle) {
        let Some(body) = self.bodies.get_mut(handle) else {
            return;
        };
        let i = body.user_data as usize;
        let Some(assembly) = self.assemblies.get_mut(i).filter(|a| a.body == handle) else {
            return;
        };
        if assembly.frozen {
            assembly.frozen = false;
            body.set_body_type(RigidBodyType::Dynamic, true);
            body.wake_up(true);
            for &collider in body.colliders() {
                self.colliders[collider]
                    .set_active_collision_types(ActiveCollisionTypes::default());
            }
        }
    }

    /// Roblox sleeps assemblies one by one, and a sleeping one holds still
    /// for the awake ones touching it, like an anchored part: a settled
    /// prop in a pile sleeps while a neighbour still slides (Rapier would
    /// only sleep the whole pile at once). An assembly under the sleep
    /// speed for [`SLEEP_AFTER`], touching nothing awake that moves faster,
    /// freezes: its body turns fixed.
    fn freeze_resting(&mut self, driven: &HashSet<RigidBodyHandle>) {
        let mut freeze = Vec::new();
        for &i in &self.free {
            let assembly = &self.assemblies[i];
            if assembly.remote || assembly.frozen {
                continue;
            }
            let handle = assembly.body;
            if driven.contains(&handle) || self.constrained.contains(&handle) {
                continue;
            }
            let Some(body) = self.bodies.get(handle) else {
                continue;
            };
            if body.is_sleeping() {
                continue;
            }
            // Still is judged on what the frame did to its pose, so the
            // solver's position corrections count as motion too.
            let pose = *body.position();
            let (last, still) = assembly.rest.get();
            let moved = (pose.translation - last.translation).length()
                + pose.rotation.angle_between(last.rotation) * assembly.size;
            let slow = moved < SLEEP_SPEED * FRAME && Self::speed(body) < SLEEP_SPEED;
            let still = if slow { still + FRAME } else { 0.0 };
            assembly.rest.set((pose, still));
            if still < SLEEP_AFTER {
                continue;
            }
            let fast_neighbour = self.partners(handle).into_iter().any(|partner| {
                self.bodies.get(partner).is_some_and(|other| {
                    other.is_kinematic()
                        || driven.contains(&partner)
                        || other.is_dynamic()
                            && !other.is_sleeping()
                            && Self::speed(other) >= SLEEP_SPEED
                })
            });
            if !fast_neighbour {
                freeze.push(i);
            }
        }
        for i in freeze {
            let body = &mut self.bodies[self.assemblies[i].body];
            body.set_body_type(RigidBodyType::Fixed, false);
            body.sleep();
            // It keeps touching what it rests on (TouchedOrder: no
            // TouchEnded when the block goes still on the floor).
            for &collider in body.colliders() {
                self.colliders[collider].set_active_collision_types(
                    ActiveCollisionTypes::default() | ActiveCollisionTypes::FIXED_FIXED,
                );
            }
            self.assemblies[i].frozen = true;
            self.assemblies[i].rest.set((Pose::IDENTITY, 0.0));
        }
    }

    /// Wakes the frozen bodies an awake one moving faster than the sleep
    /// speed touches, as Roblox wakes a sleeping assembly that is hit.
    fn wake_touched(&mut self) {
        let mut thaw = Vec::new();
        for assembly in self.unanchored_assemblies().filter(|a| !a.frozen) {
            let Some(body) = self.bodies.get(assembly.body) else {
                continue;
            };
            if body.is_sleeping() || Self::speed(body) < SLEEP_SPEED {
                continue;
            }
            for partner in self.partners(assembly.body) {
                let i = self
                    .bodies
                    .get(partner)
                    .map_or(usize::MAX, |b| b.user_data as usize);
                if self
                    .assemblies
                    .get(i)
                    .is_some_and(|a| a.frozen && a.body == partner)
                {
                    thaw.push(partner);
                }
            }
        }
        for handle in thaw {
            self.thaw(handle);
        }
    }

    /// Puts every awake body that is more than [`DEEP_OVERLAP`] into
    /// something back out to [`RESTING_DEPTH`], along each deep contact's
    /// normal; two free bodies share the move by inverse mass. `skip`:
    /// characters, which keep to their own drive, and bodies that fell
    /// free this frame, which come out the way they went in (`way_out`).
    fn push_out_deep(&mut self, skip: &HashSet<RigidBodyHandle>) {
        let mut moves: Vec<(RigidBodyHandle, Vector)> = Vec::new();
        for assembly in self.unanchored_assemblies().filter(|a| !a.remote) {
            let handle = assembly.body;
            let Some(body) = self.bodies.get(handle) else {
                continue;
            };
            if body.is_sleeping() || skip.contains(&handle) {
                continue;
            }
            let inverse = |b: &RigidBody| {
                if b.is_dynamic() && !b.is_sleeping() && b.mass() > 0.0 {
                    1.0 / b.mass()
                } else {
                    0.0
                }
            };
            let own = inverse(body);
            let mut out = Vector::ZERO;
            for &collider in body.colliders() {
                for pair in self.narrow.contact_pairs_with(collider) {
                    let (first, other) = if pair.collider1 == collider {
                        (true, pair.collider2)
                    } else {
                        (false, pair.collider1)
                    };
                    let Some(other) = self.colliders.get(other) else {
                        continue;
                    };
                    if other.is_sensor() || other.parent() == Some(handle) {
                        continue;
                    }
                    let theirs = other
                        .parent()
                        .and_then(|h| self.bodies.get(h))
                        .map_or(0.0, inverse);
                    let share = own / (own + theirs);
                    for manifold in pair.manifolds() {
                        let deepest = manifold.points.iter().map(|p| -p.dist).fold(0.0, Real::max);
                        if deepest <= DEEP_OVERLAP {
                            continue;
                        }
                        // The normal points from the first collider to the second.
                        let normal = if first {
                            -manifold.data.normal
                        } else {
                            manifold.data.normal
                        };
                        let needed = (deepest - RESTING_DEPTH) * share - out.dot(normal);
                        if needed > 0.0 {
                            out += normal * needed;
                        }
                    }
                }
            }
            if out != Vector::ZERO {
                moves.push((handle, out));
            }
        }
        for (handle, out) in moves {
            let body = &mut self.bodies[handle];
            body.set_translation(body.translation() + out, true);
        }
    }

    /// The pairs [`Unnoticed`] left out that are apart now, as the touch
    /// ends Roblox fires for them. One the solver has taken up since (the
    /// sleeper woke) is forgotten.
    fn parted_ghosts(&mut self) -> Vec<CollisionEvent> {
        let Ok(ghosts) = self.ghosts.get_mut() else {
            return Vec::new();
        };
        let mut ended = Vec::new();
        ghosts.retain(|&(c1, c2)| {
            let (Some(a), Some(b)) = (self.colliders.get(c1), self.colliders.get(c2)) else {
                return false;
            };
            if self
                .narrow
                .contact_pair(c1, c2)
                .is_some_and(|pair| pair.has_any_active_contact())
            {
                return false;
            }
            let overlapping = rapier3d::parry::query::intersection_test(
                a.position(),
                a.shape(),
                b.position(),
                b.shape(),
            )
            .is_ok_and(|hit| hit.intersecting);
            if !overlapping {
                ended.push(CollisionEvent::Stopped(
                    c1,
                    c2,
                    CollisionEventFlags::empty(),
                ));
            }
            overlapping
        });
        ended
    }

    /// Whether any of `assembly`'s parts is in contact with something.
    fn in_contact(&self, assembly: &Assembly) -> bool {
        let Some(body) = self.bodies.get(assembly.body) else {
            return false;
        };
        if assembly.was_free.get() && self.reached(body) {
            return true;
        }
        body.colliders().iter().any(|&collider| {
            self.narrow.contact_pairs_with(collider).any(|pair| {
                pair.has_any_active_contact()
                    || pair
                        .manifolds()
                        .iter()
                        .any(|m| m.points.iter().any(|p| p.dist < 0.0))
            })
        })
    }

    /// Whether a falling body went into something fixed on the very last
    /// substep, which the contacts, worked out before it moved, don't know
    /// yet. Studio bounces it on this frame, not the next.
    fn reached(&self, body: &RigidBody) -> bool {
        let ahead = body.linvel() * self.params.dt;
        if body.is_sleeping() || ahead.length_squared() < 1.0e-4 {
            return false;
        }
        body.colliders().iter().any(|&handle| {
            let Some(collider) = self.colliders.get(handle).filter(|c| !c.is_sensor()) else {
                return false;
            };
            self.fixed_around(collider).into_iter().any(|other| {
                self.apart.pair(&self.by_collider, handle, other).is_none()
                    && self.colliders.get(other).is_some_and(|fixed| {
                        rapier3d::parry::query::contact(
                            collider.position(),
                            collider.shape(),
                            fixed.position(),
                            fixed.shape(),
                            0.0,
                        )
                        .is_ok_and(|c| c.is_some_and(|c| c.dist < 0.0))
                    })
            })
        })
    }

    /// The fixed, solid colliders whose bounds reach into `collider`'s,
    /// where it is now.
    fn fixed_around(&self, collider: &Collider) -> Vec<ColliderHandle> {
        let filter = rapier3d::pipeline::QueryFilter::only_fixed()
            .exclude_sensors()
            .groups(collider.collision_groups());
        self.broad
            .as_query_pipeline(
                self.narrow.query_dispatcher(),
                &self.bodies,
                &self.colliders,
                filter,
            )
            .intersect_aabb_conservative(collider.compute_aabb())
            .map(|(handle, _)| handle)
            .collect()
    }

    /// This thread's CPU time in the solver since the last call, see
    /// [`pool::Turns::take_cpu`].
    pub(crate) fn take_solver_cpu(&mut self) -> std::time::Duration {
        self.turns.take_cpu()
    }

    /// One frame of physics: `steps` solver steps of 1/240 s under
    /// `gravity` (studs/s², down), with the impulses scripts queued applied
    /// first. Returns the touches that began or ended.
    ///
    /// `adaptive` is Roblox's adaptive timestepping (its docs keep the
    /// criteria to themselves); ours is fitted to the FreeFall,
    /// FreeFallTrace and FreeFallRates goldens. Anything in contact or
    /// held by a constraint, and every assembly on the frame after a build,
    /// steps at 240 Hz. A free assembly starts at 60 Hz (one gravity kick a
    /// frame, then the substeps coast) and, while gravity speeds it up,
    /// moves to 120 Hz past `T120` and to 240 Hz past `T240` (speeds that
    /// grow with its size). Each switch up adds one kick of the new rate.
    pub fn step(
        &mut self,
        gravity: f64,
        steps: u32,
        adaptive: bool,
        drives: &mut [Drive],
    ) -> Vec<Touch> {
        self.moved_loose.clear();
        self.posed.clear();
        self.shared.borrow_mut().generation += 1;
        self.apply_offsets();
        self.sync_terrain();
        self.reach_terrain(false);
        self.wake_touched();
        self.out_of_terrain();
        // Characters always step at 240 Hz (HumanoidDrop: a falling
        // character's first frames are 240 Hz free fall).
        // A dead (undriven) root is a loose part like the rest.
        let driven: HashSet<RigidBodyHandle> = drives
            .iter()
            .filter(|d| d.mode != DriveMode::Off)
            .filter_map(|d| self.parts.get(&d.root))
            .map(|p| self.assemblies[p.assembly].body)
            .collect();
        let swimming: HashSet<RigidBodyHandle> = drives
            .iter()
            .filter(|d| d.mode == DriveMode::Swim)
            .filter_map(|d| self.parts.get(&d.root))
            .map(|p| self.assemblies[p.assembly].body)
            .collect();
        // A steered swimmer's drive holds it up instead of the water, and
        // so does a jump's way out.
        let steered: HashSet<RigidBodyHandle> = drives
            .iter()
            .filter(|d| (d.mode == DriveMode::Swim && d.swim.vertical.is_some()) || d.swim.launched)
            .filter_map(|d| self.parts.get(&d.root))
            .map(|p| self.assemblies[p.assembly].body)
            .collect();
        let wet = self.water_forces(gravity, &driven, &swimming, &steered);
        // A world just built has no contacts yet: everything takes 240 Hz once.
        let adaptive = adaptive && !std::mem::replace(&mut self.fresh, false);
        let g = Vector::new(0.0, -gravity, 0.0);
        let h = self.params.dt;
        let mut kicked: Vec<(RigidBodyHandle, u32, bool)> = Vec::new();
        let mut landed: HashMap<RigidBodyHandle, Vector> = HashMap::default();
        for &i in &self.free {
            let assembly = &self.assemblies[i];
            if assembly.remote {
                continue;
            }
            let free = adaptive
                && !driven.contains(&assembly.body)
                && !wet.iter().any(|w| w.0 == assembly.body)
                && !self.constrained.contains(&assembly.body)
                && !self.in_contact(assembly);
            let was_free = assembly.was_free.replace(free);
            let out = if was_free && !free {
                self.way_out(assembly.body)
            } else {
                Vector::ZERO
            };
            let Some(body) = self.bodies.get_mut(assembly.body) else {
                continue;
            };
            if out != Vector::ZERO {
                // Out of what it went into, and a fast one still takes its
                // free kick for this frame: it meets the floor at the speed
                // a free frame gives (TouchedOrder: 0.49 stud the second
                // frame up).
                let impact = -body.linvel().dot(out.normalize());
                // What a corner went in by turning isn't the fall's to take
                // back: lifted out of that too, a rocking block gains
                // height at every tap and never lies still, and a character
                // let go on its feet topples (HumanoidPosture `stand_up`).
                let out = out.clamp_length_max(impact.max(0.0) * FRAME + RESTING_DEPTH);
                body.set_translation(body.translation() + out, false);
                landed.insert(assembly.body, out);
                if impact > KICKED_IMPACT {
                    let kick = g * (h * assembly.rate.get() as Real * IMPACT_KICK);
                    body.set_linvel(body.linvel() + kick, false);
                }
            }
            if !free {
                assembly.rate.set(4);
                body.set_gravity_scale(1.0, false);
                continue;
            }
            body.set_gravity_scale(0.0, false);
            if body.is_sleeping() {
                continue;
            }
            let v = body.linvel();
            let speed = v.length();
            let mut rate = assembly.rate.get();
            let mut switched = false;
            if v.dot(g) > 0.0 {
                let next = match rate {
                    4 if speed > 29.86 * assembly.size + 15.14 => 2,
                    2 if speed > 91.0 * assembly.size + 49.0 => 1,
                    _ => rate,
                };
                if next != rate {
                    body.set_linvel(v + g * (h * next as Real), false);
                    rate = next;
                    switched = true;
                }
            }
            assembly.rate.set(rate);
            kicked.push((assembly.body, rate, switched));
        }
        let free_bodies: HashSet<RigidBodyHandle> = kicked.iter().map(|k| k.0).collect();
        let moved_anchored = std::mem::take(&mut self.moved_anchored);
        let (narrow, colliders) = (&self.narrow, &self.colliders);
        let touching: HashSet<(ColliderHandle, RigidBodyHandle)> = moved_anchored
            .keys()
            .flat_map(|&c| {
                narrow
                    .contact_pairs_with(c)
                    .filter(|pair| pair.has_any_active_contact())
                    .filter_map(move |pair| {
                        let other = if pair.collider1 == c {
                            pair.collider2
                        } else {
                            pair.collider1
                        };
                        Some((c, colliders.get(other)?.parent()?))
                    })
            })
            .collect();
        let impulses = std::mem::take(&mut self.shared.borrow_mut().impulses);
        for (part, impulse, angular) in impulses {
            let Some(placed) = self.parts.get(&part) else {
                continue;
            };
            let assembly = &self.assemblies[placed.assembly];
            if assembly.remote {
                // A client simulates it: the server hands the impulse to
                // the client auto ownership gave it to, and drops it on one
                // a script gave a player, as Roblox does (ImpulseOwned).
                let mut shared = self.shared.borrow_mut();
                if !shared.ownership.client && shared.ownership.is_auto(part) {
                    let method = if angular {
                        "ApplyAngularImpulse"
                    } else {
                        "ApplyImpulse"
                    };
                    let arg = rbx_lua::server::Arg::Vector3(impulse.map(|c| c as f32));
                    shared.forwarded.push((part, method.to_owned(), vec![arg]));
                }
                continue;
            }
            let handle = assembly.body;
            self.thaw(handle);
            if let Some(body) = self.bodies.get_mut(handle) {
                let impulse = Vector::from_array(impulse);
                if angular {
                    body.apply_torque_impulse(impulse, true);
                } else {
                    body.apply_impulse(impulse, true);
                }
            }
        }

        // The bodies with joints, which take a hard landing as a whole.
        let pinned: HashSet<RigidBodyHandle> = self
            .impulse_joints
            .iter()
            .flat_map(|(_, joint)| [joint.body1(), joint.body2()])
            .collect();
        let mut before = Vec::new();
        let entered = Mutex::default();
        for substep in 0..steps {
            for &(handle, rate, _) in &kicked {
                if substep % rate == 0 {
                    if let Some(body) = self.bodies.get_mut(handle) {
                        body.set_linvel(body.linvel() + g * (h * rate as Real), false);
                    }
                }
            }
            self.drive_constraints(h, g, substep, &kicked);
            self.drive_characters(drives, h, gravity, substep);
            // Water pushes as a force, integrated with gravity (an impulse
            // ahead of the step reads back a frame's gravity short).
            let wet = self.water_forces(gravity, &driven, &swimming, &steered);
            self.push_water(&wet, 1.0);
            self.reach_terrain(true);
            let quiet = self.listened.as_ref().map(|listened| Quiet {
                by_collider: &self.by_collider,
                listened,
            });
            let unnoticed = Unnoticed {
                moved: &moved_anchored,
                touching: &touching,
                ghosts: &self.ghosts,
            };
            bounce::note_speeds(&pinned, &self.bodies, &mut before);
            let hits = bounce::Hits::default();
            let mixer = Mixer(
                &self.surfaces,
                &free_bodies,
                quiet,
                unnoticed,
                &driven,
                &hits,
                &pinned,
                apart::Through {
                    apart: &self.apart,
                    by_collider: &self.by_collider,
                    entered: &entered,
                },
                &landed,
            );
            self.turns.run(|| {
                self.pipeline.step(
                    g,
                    &self.params,
                    &mut self.islands,
                    &mut self.broad,
                    &mut self.narrow,
                    &mut self.bodies,
                    &mut self.colliders,
                    &mut self.impulse_joints,
                    &mut self.multibody_joints,
                    &mut self.soft,
                    &mut self.ccd,
                    &mixer,
                    &self.events,
                )
            });
            self.terrain.stepped = true;
            let hits = hits.into_inner().unwrap_or_else(|e| e.into_inner());
            bounce::carry(hits, &before, &mut self.bodies, &self.impulse_joints);
            self.push_water(&wet, -1.0);
            landed.clear();
        }
        for (collider, had) in moved_anchored {
            if let (Some(c), false) = (self.colliders.get_mut(collider), had) {
                c.set_active_hooks(c.active_hooks() - ActiveHooks::FILTER_CONTACT_PAIRS);
            }
        }
        self.push_out_deep(&driven.union(&free_bodies).copied().collect());
        self.freeze_resting(&driven);
        let mut events = self
            .events
            .0
            .lock()
            .map(|mut list| std::mem::take(&mut *list))
            .unwrap_or_default();
        events.extend(self.parted_ghosts());
        let mut touches: Vec<Touch> = events
            .into_iter()
            .filter_map(|event| {
                let (c1, c2, began) = match event {
                    CollisionEvent::Started(a, b, _) => (a, b, true),
                    CollisionEvent::Stopped(a, b, _) => (a, b, false),
                };
                let (a, b) = (*self.by_collider.get(&c1)?, *self.by_collider.get(&c2)?);
                // The older part's Touched fires first (TouchedOrder), whatever
                // order the colliders were built in.
                let (a, b) = if a.value() <= b.value() {
                    (a, b)
                } else {
                    (b, a)
                };
                Some(Touch { a, b, began })
            })
            .collect();
        self.touch_apart(entered.into_inner().unwrap_or_default(), &mut touches);
        let terrain = self.shared.borrow().terrain.referent;
        let touchable =
            |r: Ref| Some(r) == terrain || self.parts.get(&r).is_some_and(|p| p.can_touch);
        touches.retain(|t| touchable(t.a) && touchable(t.b));
        touches
    }

    /// Writes every moving part's `CFrame` and its assembly's velocities
    /// into `dom`, unlogged: Roblox fires no `Changed` for what physics
    /// moves. A body asleep since the last frame stays as it was written.
    pub fn write_back(&self, dom: &mut WeakDom, db: &'static ReflectionDatabase) {
        let mut shared = self.shared.borrow_mut();
        shared.awake = 0;
        for assembly in self.unanchored_assemblies() {
            if assembly.remote {
                continue;
            }
            let Some(body) = self.bodies.get(assembly.body) else {
                continue;
            };
            let awake = !body.is_sleeping();
            if awake {
                shared.awake += assembly.parts.len();
            }
            if !assembly.moved.replace(awake) && !awake {
                continue;
            }
            shared.moved.extend(assembly.parts.iter().copied());
            let pose = *body.position();
            let linear = vector_data(body.linvel());
            let angular = vector_data(body.angvel());
            for part in &assembly.parts {
                let Some(placed) = self.parts.get(part) else {
                    continue;
                };
                if let Some(instance) = dom.get_mut(*part) {
                    let keys = shared.motion_keys.of(db, instance.class());
                    let cframe = cframe_of(&(pose * placed.offset));
                    set_motion(instance, keys, cframe, linear, angular);
                }
            }
        }
    }

    /// The parts physics moved this frame: what [`World::write_back`]
    /// wrote `CFrame` for (awake assemblies, and ones that just fell
    /// asleep).
    pub fn moving_parts(&self) -> impl Iterator<Item = Ref> + '_ {
        self.unanchored_assemblies()
            .filter(|a| !a.remote && a.moved.get())
            .flat_map(|a| a.parts.iter().copied())
    }

    /// The parts of every unanchored assembly whose position is below
    /// `height` (`Workspace.FallenPartsDestroyHeight`), the remote ones
    /// too when `remote` (the server destroys what clients drop).
    pub fn fallen(&self, height: f64, remote: bool) -> Vec<Ref> {
        let mut out = Vec::new();
        for assembly in self.unanchored_assemblies().filter(|a| remote || !a.remote) {
            let Some(body) = self.bodies.get(assembly.body) else {
                continue;
            };
            for part in &assembly.parts {
                let Some(placed) = self.parts.get(part) else {
                    continue;
                };
                let y = (*body.position() * placed.offset).translation.y;
                if y < height {
                    out.push(*part);
                }
            }
        }
        out
    }
}

/// Whether two CFrames are the same place, to the rounding between the
/// DOM's floats and physics': a thousandth of a stud, a few float steps far
/// from the origin. Any more and a lift a script moves a little each frame
/// stands still there, then jumps.
pub(crate) fn same_place(a: &CFrameData, b: &CFrameData) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() <= (1e-6 * a.abs()).max(1e-3);
    near(a.position.x, b.position.x)
        && near(a.position.y, b.position.y)
        && near(a.position.z, b.position.z)
        && (a.rotation.iter().zip(&b.rotation)).all(|(a, b)| (a - b).abs() <= 1e-4)
}

/// The names each part class stores its assembly's velocities under,
/// looked up once: physics writes them for every moving part each frame.
#[derive(Default)]
pub(crate) struct MotionKeys(Vec<(String, [&'static str; 2])>);

impl MotionKeys {
    pub(crate) fn of(&mut self, db: &'static ReflectionDatabase, class: &str) -> [&'static str; 2] {
        if let Some((_, keys)) = self.0.iter().find(|(known, _)| known == class) {
            return *keys;
        }
        let keys = ["AssemblyLinearVelocity", "AssemblyAngularVelocity"]
            .map(|name| db.saved_name(class, name));
        self.0.push((class.to_owned(), keys));
        keys
    }
}

/// Writes a part's `CFrame` and its assembly's velocities (under `keys`,
/// from [`MotionKeys`]), unlogged.
pub(crate) fn set_motion(
    instance: &mut rbx_dom::Instance,
    [linear_key, angular_key]: [&str; 2],
    cframe: CFrameData,
    linear: Vector3Data,
    angular: Vector3Data,
) {
    let props = instance.properties_mut();
    for (key, value) in [
        ("CFrame", Variant::CFrame(cframe)),
        (linear_key, Variant::Vector3(linear)),
        (angular_key, Variant::Vector3(angular)),
    ] {
        // In place: a key is only allocated the first time.
        match props.get_mut(key) {
            Some(old) => *old = value,
            None => {
                props.insert(key.into(), value);
            }
        }
    }
}

/// The hooks a collider asks for: every one has its contacts mixed, and a
/// client's remote ones are filtered (see [`Quiet`]).
fn hooks(remote: bool, client: bool) -> ActiveHooks {
    if remote && client {
        ActiveHooks::MODIFY_SOLVER_CONTACTS
            | ActiveHooks::FILTER_CONTACT_PAIRS
            | ActiveHooks::FILTER_INTERSECTION_PAIR
    } else {
        ActiveHooks::MODIFY_SOLVER_CONTACTS
    }
}

/// What a collider reports contacts with: a remote (kinematic) assembly
/// still touches anchored parts, so `Touched` fires where it lands. On a
/// server, remote assemblies are players' characters and their touches with
/// each other count; on a client, two remote assemblies are the server's
/// (or another player's) to report, and a busy place's thousand remote
/// props resting on each other would cost their contacts every substep.
fn collision_types(remote: bool, client: bool) -> ActiveCollisionTypes {
    match (remote, client) {
        (false, _) => ActiveCollisionTypes::default(),
        (true, false) => ActiveCollisionTypes::all(),
        (true, true) => ActiveCollisionTypes::all() - ActiveCollisionTypes::KINEMATIC_KINEMATIC,
    }
}

/// The part an assembly's body is built at: one with mass over a massless
/// one, then the biggest by volume, the oldest on a tie (Roblox also weighs
/// `RootPriority`; close enough for a body origin, which changes nothing
/// physical, and which part's mass a massless assembly keeps).
fn root_part(parts: &[PartData], member: &[usize]) -> usize {
    member
        .iter()
        .copied()
        .max_by(|&a, &b| {
            (!parts[a].massless)
                .cmp(&!parts[b].massless)
                .then(parts[a].volume().total_cmp(&parts[b].volume()))
                .then(parts[b].referent.cmp(&parts[a].referent))
        })
        .unwrap_or(member[0])
}

struct UnionFind(Vec<usize>);

impl UnionFind {
    fn new(n: usize) -> Self {
        UnionFind((0..n).collect())
    }

    fn find(&mut self, i: usize) -> usize {
        let mut root = i;
        while self.0[root] != root {
            root = self.0[root];
        }
        let mut at = i;
        while self.0[at] != root {
            let next = self.0[at];
            self.0[at] = root;
            at = next;
        }
        root
    }

    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a.max(b)] = a.min(b);
        }
    }
}

fn vec3(v: Vector3Data) -> Vector {
    Vector::new(v.x.into(), v.y.into(), v.z.into())
}

fn vector_data(v: Vector) -> Vector3Data {
    Vector3Data {
        x: v.x as f32,
        y: v.y as f32,
        z: v.z as f32,
    }
}

/// `CFrameData`'s rotation is row-major.
pub(crate) fn pose_of(cframe: &CFrameData) -> Pose {
    let r = cframe.rotation.map(Real::from);
    let matrix = Mat3::from_cols(
        Vector::new(r[0], r[3], r[6]),
        Vector::new(r[1], r[4], r[7]),
        Vector::new(r[2], r[5], r[8]),
    );
    Pose::from_parts(
        vec3(cframe.position),
        Rotation::from_mat3(&matrix).normalize(),
    )
}

pub(crate) fn cframe_of(pose: &Pose) -> CFrameData {
    let m = Mat3::from_quat(pose.rotation);
    let (x, y, z) = (m.x_axis, m.y_axis, m.z_axis);
    CFrameData {
        position: vector_data(pose.translation),
        rotation: [x.x, y.x, z.x, x.y, y.y, z.y, x.z, y.z, z.z].map(|v| v as f32),
    }
}
