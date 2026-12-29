//! Humanoid characters in the world: the floor under a root part, what is
//! in front of it, and the drive that holds it at its hip height, walks and
//! turns it every substep. Every constant is fitted to the Humanoid goldens
//! (HumanoidStand, HumanoidSensor, HumanoidStep, HumanoidSlope, HumanoidWalk,
//! HumanoidWalkScale, HumanoidTurn, HumanoidJump, HumanoidJumpScale,
//! HumanoidClimb).

use std::cell::Cell;
use std::sync::Arc;

use rapier3d::prelude::*;
use rbx_dom::Ref;
use rustc_hash::FxHashSet as HashSet;

use super::World;

/// The hip spring, studs/s² per stud below the standing height, and its
/// damping per stud/s. It only pushes up: a root above its standing height
/// falls under gravity (HumanoidSensor's `_d05`, `_d1`: plain free fall
/// until the root passes the standing height).
///
/// The damping is against the root's own vertical speed, a slope's climb
/// included, so a walker trails the floor it climbs: 0.3 stud up 30 degrees,
/// 0.5 up 60 (HumanoidSlope). With the floor's height read once a frame,
/// these two give HumanoidStep's `_r15_15` and `_r6_2` to 0.02 stud a frame
/// and HumanoidSlope's `_s30` to 0.03.
const HIP_SPRING: Real = 3350.0;
const HIP_DAMPING: Real = 122.0;
/// Each substep the walk closes this share of the gap to the target
/// velocity, by at most [`walk_cap`]. HumanoidWalk: 16 → 12.174 after one
/// frame, 15.924 after two; WalkSpeed 32: 12.174, 24.348, 31.757.
const WALK_GAIN: Real = 0.625;
/// AutoRotate turns at `TURN_GAIN` × the angle left (rad/s per radian),
/// the turn rate closing `TURN_LAG` of its gap each substep, so a turn
/// starts slow (HumanoidTurnRates `_w`: 12.2 rad/s at the end of the first
/// frame of a 90 degree turn, then 9.3 × the angle). Roblox's rigs take
/// one of two lags, 0.69 or 0.4 a substep, with nothing in the rig to say
/// which (identical rigs differ, the same rig changes mid-walk); 0.45 is
/// within two degrees of both, the 180 degree turn included.
const TURN_GAIN: Real = 8.4;
const TURN_LAG: Real = 0.45;
/// Turning with the camera (shift lock, first person) is far quicker than
/// walking's turn: in real Studio the root is on the camera's new facing by
/// the end of the frame the camera swung, whatever the frame's length (34 to
/// 340 ms seen), then stays on it. The 12 to 25 % it lands past the camera
/// on that frame follows the frame time's jitter, which a fixed 60 Hz step
/// doesn't have. Closing 63 % of the gap a 240 Hz substep leaves 2 % after
/// one frame.
const CAMERA_TURN_RATE: Real = 240.0;
/// A swimmer's turn starts slower and settles faster than a walker's
/// (SwimMove `*_turn_heading`: 0.81 of the turn left after two frames,
/// then 0.64 every two, a walker's 0.74 throughout).
const SWIM_TURN_GAIN: Real = 9.7;
const SWIM_TURN_LAG: Real = 0.2;
/// The floor sensor is a grid of rays straight down, read once a frame. The
/// root stands on the mean height of what they hit, and walks along the
/// mean of the normals.
///
/// Along its facing they come in five rows, as far apart as this much of
/// the root's half depth: climbing a step, the height a character heads for
/// goes up by a fifth as each row passes the edge (HumanoidStep `_r15_15`,
/// `_r6_2`: 0.2, 0.2, 0.4, 0.6, 0.6, 0.8, 1 of the step, a frame each), and
/// down by one as each leaves the top of a slope (HumanoidSlope `_s60`).
/// The two outer rows count for the height alone: with nothing under the
/// others there is no floor (HumanoidSensor `ledge_states`, `_ledge`).
///
/// Across, the outer rays are this much of the half width out: a standing
/// character keeps a floor whose edge is 0.8 stud past its middle and has
/// lost it at 0.93 (HumanoidPlatform `_passenger`). How many there are
/// between them isn't measured; one in the middle here.
const FOOTPRINT: Real = 0.81;
/// The rows and columns of rays, in [`FOOTPRINT`]s, the middle ones first.
const SENSOR_ROWS: [Real; 5] = [0.0, 1.0, -1.0, 2.0, -2.0];
const SENSOR_COLUMNS: [Real; 3] = [0.0, 1.0, -1.0];
/// The grid runs ahead of a moving root by its velocity times this
/// (HumanoidStep, HumanoidSlope: 0.12 stud at 16 stud/s, 0.06 at 8).
const SENSOR_LEAD: Real = 0.0075;
/// The rays start this far over the root's underside: a walker climbs onto
/// a step level with it and is stopped by one half a stud higher
/// (HumanoidStep `r15_2`, `r15_25`).
const STEP_OVER: Real = 0.35;
/// How far past the standing height the rays go. The frames Landed comes on
/// after 3, 5 and 8 stud drops (HumanoidSensor `d3`, `d5`, `d8`, five
/// passes) bound it to 0.99 to 1.2 studs; HumanoidStep `_r6_2` still counts
/// a floor 1.17 under.
pub const FLOOR_REACH: Real = 1.185;
/// How fast a character slides back down a floor steeper than its
/// `MaxSlopeAngle`, stud/s across. It doesn't walk there, but its hips
/// still hold it up, so at the foot of a slope it steps up and slides back
/// over and over (HumanoidSlope `_s60m`: 0.83 to 1.1 studs up throughout,
/// going back at 3.55 and 5.04 stud/s when looked at).
const SLIDE_SPEED: Real = 5.0;
/// A root this close to its standing height and this slow is settled: the
/// spring alone holds it, gravity off, so it comes to rest instead of
/// chattering between spring and gravity (HumanoidStand `_vy`: 0.001).
const HOLD_BAND: Real = 0.05;
const SETTLED_SPEED: Real = 1.0;
/// How much of its speed a swimmer keeps, upwards, off the bottom.
const SWIM_BOUNCE: Real = 0.5;
/// How fast a swimmer leans over and stands back up: a critically damped
/// turn at this rate, rad/s (SwimMove `_*_turn`: up.y 0.991, 0.942,
/// 0.852, 0.734 over the first frames, then 0.68 of the rest a frame).
/// How fast a character in the air speeds up toward its Move, stud/s²
/// (SwimMove `_*_ledge3`: hopping out of the water from rest with Move
/// held, 9.5 stud/s 5 frames on and 16 by 10).
const AIR_ACCEL: Real = 130.0;
const SWIM_LEAN_RATE: Real = 24.0;
/// How fast a standing character's spin about the vertical dies out while
/// nothing turns it, per second (AngularImpulseMore `root_wy`, `root_yaw_30`: an
/// impulse that would spin the whole rig at 4.7 rad/s leaves 0.79 a frame
/// later and 2.7 degrees turned in all).
const SPIN_DAMPING: Real = 100.0;

/// What the drive does with a character this substep.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DriveMode {
    /// A plain rigid body: physics, ragdoll, platform standing, dead.
    #[default]
    Off,
    /// On the ground: hip spring, walking on the floor's plane.
    Ground,
    /// In the air: gravity, walking still steers.
    Air,
    /// On a truss: no gravity, up or down at `climb`.
    Climb,
    /// In terrain water: the water holds it up, `walk` steers it.
    Swim,
}

/// One character's drive, rebuilt every frame by the humanoid code.
#[derive(Clone, Debug)]
pub struct Drive {
    pub root: Ref,
    /// Every part of the character's model: its floor and truss checks see
    /// through the ones their rays start inside, whatever assembly they
    /// are in.
    pub own: Arc<HashSet<Ref>>,
    pub mode: DriveMode,
    /// Root centre to the floor when standing.
    pub stand: Real,
    /// The root's half size.
    pub half: [Real; 3],
    /// The floor as this frame found it, kept through its substeps.
    pub floor: Option<Floor>,
    /// The normal of the last floor it walked on, handed back like `yaw`:
    /// straight up once it left the ground.
    pub plane: [Real; 3],
    /// Target velocity on flat ground: MoveDirection × WalkSpeed.
    pub walk: [Real; 3],
    /// `MaxSlopeAngle`, radians.
    pub max_slope: Real,
    /// Facing, as a turn about +Y (0 faces -Z).
    pub yaw: Real,
    /// The facing to turn toward.
    pub turn: Option<Real>,
    /// Whether that facing is the camera's (`RotationType.CameraRelative`).
    pub camera_relative: bool,
    /// How fast the facing turns, rad/s.
    pub spin: Real,
    /// A jump's take-off speed and how far the root is lifted, used on the
    /// first substep of the frame it's handed in.
    pub launch: Option<[Real; 2]>,
    /// On a truss: how far to walk in to it this frame, along the facing.
    pub approach: Real,
    /// Vertical speed on a truss.
    pub climb: Real,
    /// In water: how fast vertical motion dies out, per second.
    pub swim_damping: Real,
    pub swim: SwimDrive,
    /// How far the root leans over, radians toward its facing, and how
    /// fast it is leaning: handed back like `yaw`.
    pub tilt: [Real; 2],
}

/// A swimmer's drive on top of `walk`, its horizontal target.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SwimDrive {
    /// Steered up or down (or held at the surface): the vertical speed it
    /// heads for and how fast, per second. The water's own push is off
    /// meanwhile.
    pub vertical: Option<[Real; 2]>,
    /// Jump held under water: how hard it pushes the swimmer up, stud/s².
    pub rise: Real,
    /// Jumping with its root still under water: the water neither pushes
    /// nor slows it.
    pub launched: bool,
    /// ... and holds it up against gravity meanwhile (an R6).
    pub buoyed: bool,
    /// How hard it can slow down across, stud/s², when that's capped.
    pub coast: Option<Real>,
    /// The lean it heads for, radians from upright.
    pub lean: Real,
}

/// What the sensor found under a root.
#[derive(Clone, Copy, Debug)]
pub struct Floor {
    /// Root centre down to the floor's surface.
    pub distance: Real,
    /// How high that is in the world.
    pub surface: Real,
    pub normal: [Real; 3],
    pub part: Ref,
    pub friction: Real,
    /// How fast the floor under the root moves (a platform, or a conveyor's
    /// belt): walking is relative to it (HumanoidPlatform, Conveyor).
    pub velocity: [Real; 3],
    /// The `Enum.Material` value of the terrain under it, when it is terrain.
    pub terrain_material: Option<u32>,
}

/// How much of a slope's rise between two looks at it the hip spring
/// allows for, between the speeds HumanoidSlope records up 30 and 60
/// degrees (7.84 and 13.01 stud/s: 7.55 and 13.3 here, 6.96 and 12.28
/// without).
const SLOPE_LEAD: Real = 0.8;

/// Velocity gained per substep at most, from the floor's friction and the
/// character's density: 3.0435 stud/s on plastic (0.3), 0.9125 on ice
/// (0.02) (HumanoidWalk, HumanoidWalkScale `ice`), a line through both, for
/// plastic's 0.7; a denser rig grips harder in proportion (HumanoidTurnRates
/// `d2` reaches 15.61 stud/s in its first frame, 8.7 a substep, and
/// HumanoidWalkScale `heavy` isn't held back at all).
fn walk_cap(friction: Real, density: Real) -> Real {
    (0.7603 + 7.6107 * friction) * density / 0.7
}

/// Whether a ray from `at` starts inside `collider`: it passes through that
/// one, as Roblox's do.
fn starts_inside(collider: &Collider, at: Vector) -> bool {
    let shape = collider.shape();
    shape.as_trimesh().is_none() && shape.contains_point(collider.position(), at)
}

fn wrap(angle: Real) -> Real {
    (angle + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

impl World {
    fn body_of(&self, part: Ref) -> Option<(RigidBodyHandle, Pose)> {
        let placed = self.parts.get(&part)?;
        let assembly = &self.assemblies[placed.assembly];
        (!assembly.anchored).then_some((assembly.body, placed.offset))
    }

    /// Where `part` is in the world.
    pub fn part_pose(&self, part: Ref) -> Option<Pose> {
        let placed = self.parts.get(&part)?;
        let body = self.bodies.get(self.assemblies[placed.assembly].body)?;
        Some(*body.position() * placed.offset)
    }

    /// The root's assembly velocity.
    pub fn part_velocity(&self, part: Ref) -> Option<[Real; 3]> {
        let placed = self.parts.get(&part)?;
        let body = self.bodies.get(self.assemblies[placed.assembly].body)?;
        Some(body.linvel().to_array())
    }

    /// Whether a sensor starting at `origin` (the root's centre) can see a
    /// collider: not one of the character's `own` parts it starts inside.
    /// Roblox's rays pass through those (HumanoidOwnParts `torso`: an upper
    /// torso on its own joint around the root), while its colliding legs
    /// below the root are floor to them (`legs`: the character climbs).
    /// Nor one its root passes through (a `NoCollisionConstraint`), as with
    /// [`Self::root_groups`].
    fn sees<'a>(
        &'a self,
        root: Ref,
        own: &'a HashSet<Ref>,
        origin: Vector,
    ) -> impl Fn(ColliderHandle, &Collider) -> bool + 'a {
        let through = self.apart.others_of(root);
        move |handle, collider| {
            let part = self.by_collider.get(&handle);
            !(part.is_some_and(|p| own.contains(p))
                && collider.shape().contains_point(collider.position(), origin))
                && !part.is_some_and(|p| through.contains(p))
        }
    }

    /// The collision groups of `root`'s own collider: a humanoid only
    /// stands on, and walks up to, what its root could collide with
    /// (Roblox: two NPCs in a group not collidable with itself pass
    /// through each other instead of standing on each other's heads).
    fn root_groups(&self, root: Ref, body: RigidBodyHandle) -> Option<InteractionGroups> {
        let body = self.bodies.get(body)?;
        body.colliders()
            .iter()
            .find(|h| self.by_collider.get(h) == Some(&root))
            .and_then(|h| self.colliders.get(*h))
            .map(|c| c.collision_groups())
    }

    /// The floor under `root`, up to `FLOOR_REACH` past its standing
    /// height: the mean of a grid of rays (see `FOOTPRINT`). What it's made
    /// of and how it moves are the middlemost ray's.
    pub fn floor_under(
        &self,
        root: Ref,
        own: &HashSet<Ref>,
        stand: Real,
        half: [Real; 3],
        yaw: Real,
    ) -> Option<Floor> {
        let placed = self.parts.get(&root)?;
        let body = self.assemblies[placed.assembly].body;
        let at = self.part_pose(root)?.translation;
        let velocity = self.bodies.get(body)?.linvel();
        let start = (half[1] - STEP_OVER).max(0.0);
        let middle = at + Vector::new(velocity.x * SENSOR_LEAD, -start, velocity.z * SENSOR_LEAD);
        let turn = Rotation::from_rotation_y(yaw);
        let from = Cell::new(middle);
        let sees = self.sees(root, own, at);
        let others = |handle: ColliderHandle, collider: &Collider| {
            sees(handle, collider) && !starts_inside(collider, from.get())
        };
        let filter = QueryFilter::default()
            .exclude_rigid_body(body)
            .exclude_sensors()
            .predicate(&others);
        let filter = match self.root_groups(root, body) {
            Some(groups) => filter.groups(groups),
            None => filter,
        };
        let pipeline = self.broad.as_query_pipeline(
            self.narrow.query_dispatcher(),
            &self.bodies,
            &self.colliders,
            filter,
        );
        let (mut depth, mut hits): (Real, Real) = (0.0, 0.0);
        let mut normals = Vector::ZERO;
        let mut under = None;
        for row in SENSOR_ROWS {
            for column in SENSOR_COLUMNS {
                let out = Vector::new(column * half[0], 0.0, row * half[2]) * FOOTPRINT;
                from.set(middle + turn * out);
                let ray = Ray::new(from.get(), Vector::new(0.0, -1.0, 0.0));
                let length = stand + FLOOR_REACH - start;
                let Some((collider, hit)) = pipeline.cast_ray_and_get_normal(&ray, length, true)
                else {
                    continue;
                };
                let distance = start + hit.time_of_impact;
                depth += distance;
                normals += if hit.normal.y < 0.0 {
                    -hit.normal
                } else {
                    hit.normal
                };
                hits += 1.0;
                if under.is_none() && row.abs() < 2.0 {
                    under = Some((collider, distance));
                }
            }
        }
        let (collider, straight) = under?;
        let distance = depth / hits;
        let part = *self.by_collider.get(&collider)?;
        let terrain_material = self.terrain_material(collider).map(|m| m.enum_value());
        let collider = self.colliders.get(collider)?;
        let surface = self.surfaces.get(collider.user_data as usize);
        let friction = surface.map_or(0.3, |s| Real::from(s.friction));
        let below = at - Vector::new(0.0, straight, 0.0);
        let velocity = match collider.parent().and_then(|b| self.bodies.get(b)) {
            Some(body) if body.is_dynamic() || body.is_kinematic() => body.velocity_at_point(below),
            _ => surface.map_or(Vector::ZERO, |s| s.conveyor),
        };
        Some(Floor {
            distance,
            surface: at.y - distance,
            normal: normals.normalize().to_array(),
            part,
            friction,
            velocity: velocity.to_array(),
            terrain_material,
        })
    }

    /// The nearest part straight ahead of `root` (along its facing) within
    /// `reach` of its front face, and how far that is from the face.
    pub fn part_ahead(
        &self,
        root: Ref,
        own: &HashSet<Ref>,
        half_depth: Real,
        yaw: Real,
        reach: Real,
    ) -> Option<(Ref, Real)> {
        let placed = self.parts.get(&root)?;
        let body = self.assemblies[placed.assembly].body;
        let at = self.part_pose(root)?;
        let look = Vector::new(-yaw.sin(), 0.0, -yaw.cos());
        let others = self.sees(root, own, at.translation);
        let filter = QueryFilter::default()
            .exclude_rigid_body(body)
            .exclude_sensors()
            .predicate(&others);
        let filter = match self.root_groups(root, body) {
            Some(groups) => filter.groups(groups),
            None => filter,
        };
        let pipeline = self.broad.as_query_pipeline(
            self.narrow.query_dispatcher(),
            &self.bodies,
            &self.colliders,
            filter,
        );
        let ray = Ray::new(at.translation, look);
        let (collider, toi) = pipeline.cast_ray(&ray, half_depth + reach, true)?;
        Some((
            *self.by_collider.get(&collider)?,
            (toi - half_depth).max(0.0),
        ))
    }

    /// One substep of every character's drive, before the solver runs.
    pub(super) fn drive_characters(
        &mut self,
        drives: &mut [Drive],
        h: Real,
        gravity: Real,
        substep: u32,
    ) {
        for drive in drives.iter_mut() {
            let Some((handle, offset)) = self.body_of(drive.root) else {
                continue;
            };
            if drive.mode == DriveMode::Off {
                // Undriven (seated, dead, a platform stand) the root is a loose
                // part. The step already gave it its weight for this frame,
                // as solver gravity or as kicks: turning solver gravity on
                // here gave a kicked one both, and it fell at 2 g.
                continue;
            }
            // Standing and not turning itself, it faces wherever it was
            // turned: by an AlignOrientation on the root
            // (AlignOrientationJointed `root`), an impulse, a push.
            let free = drive.turn.is_none() && drive.mode == DriveMode::Ground;
            if free {
                if let Some(now) = self.part_pose(drive.root) {
                    let right = now.rotation * Vector::new(1.0, 0.0, 0.0);
                    drive.yaw = (-right.z).atan2(right.x);
                }
            }
            match drive.turn {
                Some(target) => {
                    let mut left = wrap(target - drive.yaw);
                    // Straight behind, it turns to its left (HumanoidTurnRates `back`).
                    if left <= 1e-9 - std::f64::consts::PI {
                        left = std::f64::consts::PI;
                    }
                    if drive.camera_relative {
                        drive.spin = left * (1.0 - (-CAMERA_TURN_RATE * h).exp()) / h;
                    } else {
                        let (gain, lag) = if drive.mode == DriveMode::Swim {
                            (SWIM_TURN_GAIN, SWIM_TURN_LAG)
                        } else {
                            (TURN_GAIN, TURN_LAG)
                        };
                        drive.spin += lag * (gain * left - drive.spin);
                    }
                    drive.yaw += drive.spin * h;
                }
                None => drive.spin = 0.0,
            }
            let look =
                || self.floor_under(drive.root, &drive.own, drive.stand, drive.half, drive.yaw);
            let floor = match drive.mode {
                DriveMode::Ground if substep == 0 => look(),
                DriveMode::Ground => drive.floor,
                DriveMode::Swim => look().filter(|f| f.distance <= drive.stand + HOLD_BAND),
                _ => None,
            };
            drive.floor = floor;
            let volume = self
                .parts
                .get(&drive.root)
                .map_or(0.0, |p| self.assemblies[p.assembly].volume);
            let Some(body) = self.bodies.get_mut(handle) else {
                continue;
            };
            let density = if volume > 0.0 {
                body.mass() / volume
            } else {
                0.7
            };
            let root_now = *body.position() * offset;
            if drive.mode == DriveMode::Swim {
                let [angle, rate] = drive.tilt;
                let rate = rate
                    + (SWIM_LEAN_RATE * SWIM_LEAN_RATE * (drive.swim.lean - angle)
                        - 2.0 * SWIM_LEAN_RATE * rate)
                        * h;
                drive.tilt = [angle + rate * h, rate];
            } else {
                drive.tilt = [0.0, 0.0];
            }
            let turn =
                Rotation::from_rotation_y(drive.yaw) * Rotation::from_rotation_x(-drive.tilt[0]);
            if root_now.rotation.angle_between(turn) > 1e-9 {
                let rotation = turn * offset.rotation.inverse();
                // A swimmer turns about its middle, so its root swings
                // round as it leans and stands up (SwimMove `_*_stop`: the
                // root goes on 0.3 stud and comes back as it stands).
                let translation = if drive.mode == DriveMode::Swim {
                    body.center_of_mass() - rotation * body.mass_properties().local_mprops.local_com
                } else {
                    (Pose::from_parts(root_now.translation, turn) * offset.inverse()).translation
                };
                body.set_position(Pose::from_parts(translation, rotation), false);
            }
            let spin = if free {
                body.angvel().y * (-SPIN_DAMPING * h).exp()
            } else {
                0.0
            };
            body.set_angvel(Vector::new(0.0, spin, 0.0), false);
            // A character never sleeps: its drive moves it every substep.
            body.activation_mut().normalized_linear_threshold = -1.0;
            body.activation_mut().angular_threshold = -1.0;
            let mut v = body.linvel();
            // Gravity is off while the root is settled on its floor; on a
            // truss and a jump's first substep the drive cancels it.
            let mut weightless = false;
            let carried = floor.map_or(Vector::ZERO, |f| {
                let v = Vector::from_array(f.velocity);
                Vector::new(v.x, 0.0, v.z)
            });
            let walk = Vector::from_array(drive.walk);
            let mut target = walk + carried;
            let mut cap = walk_cap(0.3, density);
            match drive.mode {
                DriveMode::Ground => {
                    let plane = floor.map_or(drive.plane, |f| f.normal);
                    drive.plane = plane;
                    let n = Vector::from_array(plane);
                    let steep = n.y < drive.max_slope.cos();
                    if !steep && walk.length() > 0.0 {
                        let along = walk - n * n.dot(walk);
                        if along.length() > 1e-9 {
                            target = along * (walk.length() / along.length()) + carried;
                        }
                    }
                    if let Some(floor) = floor {
                        cap = walk_cap(floor.friction, density);
                        if steep {
                            let down = Vector::new(n.x, 0.0, n.z).normalize_or_zero();
                            target = down * SLIDE_SPEED + carried;
                        }
                        // Looked for once a frame, a slope goes on rising
                        // under it in between.
                        let on = match steep {
                            true => 0.0,
                            false => {
                                let rise = -(n.x * v.x + n.z * v.z) / n.y;
                                SLOPE_LEAD * rise * h * Real::from(substep)
                            }
                        };
                        let below = floor.surface + on + drive.stand - root_now.translation.y;
                        // Going down, it keeps up with the slope (not
                        // measured: no golden walks down one).
                        let sinking = target.y.min(0.0);
                        let a = HIP_SPRING * below + HIP_DAMPING * (sinking - v.y);
                        let settled = below.abs() < HOLD_BAND
                            && v.y.abs() < SETTLED_SPEED
                            && target.y.abs() < 1e-9;
                        if settled {
                            v.y += a * h;
                            weightless = true;
                        } else if below > 0.0 || (below > -HOLD_BAND && v.y <= 0.0) {
                            v.y += (a + gravity) * h;
                        }
                    } else if target.y > 1e-9 {
                        // Walked off the top of a slope, it goes on up at the
                        // slope's speed until it's Freefall (HumanoidSlope
                        // `_s60`: 0.23 stud a frame for six frames, 0.77 stud
                        // over the edge, then a throw), where off a level
                        // ledge it drops at once.
                        v.y += WALK_GAIN * (target.y - v.y);
                        weightless = true;
                    }
                }
                DriveMode::Climb => {
                    let pace = drive.approach / (4.0 * h);
                    v = Vector::new(
                        -drive.yaw.sin() * pace,
                        drive.climb + gravity * h,
                        -drive.yaw.cos() * pace,
                    );
                    target = Vector::new(0.0, v.y, 0.0);
                }
                DriveMode::Swim => {
                    match drive.swim.vertical {
                        Some([speed, rate]) if drive.launch.is_none() => {
                            v.y += (speed - v.y) * (1.0 - (-rate * h).exp());
                            weightless = true;
                        }
                        // Not a jump's way out, though (Swim `r15_jump_rise`).
                        _ if drive.launch.is_none() && !drive.swim.launched => {
                            v.y *= (-drive.swim_damping * h).exp();
                            v.y += drive.swim.rise * h;
                        }
                        _ => {}
                    }
                    // Feet meeting the bottom bounce off it like a part
                    // (WaterEntry `_r6_pool48_trace`: -52.7 to 23.6 stud/s).
                    if floor.is_some_and(|f| f.distance <= drive.stand) && v.y < 0.0 {
                        v.y *= -SWIM_BOUNCE;
                    }
                }
                DriveMode::Air => {
                    weightless = drive.swim.buoyed;
                    cap = cap.min(AIR_ACCEL * h);
                }
                DriveMode::Off => {}
            }
            if drive.mode != DriveMode::Ground {
                drive.plane = [0.0, 1.0, 0.0];
            }
            if substep == 0 {
                if let Some([speed, lift]) = drive.launch {
                    v.y = speed + gravity * h;
                    if lift != 0.0 {
                        let up = body.translation() + Vector::new(0.0, lift, 0.0);
                        body.set_translation(up, false);
                    }
                }
            }
            if let (DriveMode::Swim, Some(coast)) = (drive.mode, drive.swim.coast) {
                if target.x * target.x + target.z * target.z < v.x * v.x + v.z * v.z {
                    cap = cap.min(coast * h);
                }
            }
            if drive.mode != DriveMode::Climb {
                let gap = Vector::new(target.x - v.x, 0.0, target.z - v.z);
                let size = gap.length();
                if size > 1e-12 {
                    let step = (WALK_GAIN * size).min(cap);
                    v += gap * (step / size);
                }
            }
            body.set_gravity_scale(if weightless { 0.0 } else { 1.0 }, false);
            body.set_linvel(v, true);
        }
    }
}
