//! Humanoid characters in the world: the floor under a root part, what is
//! in front of it, and the drive that holds it at its hip height, walks and
//! turns it every substep. Every constant is fitted to the Humanoid goldens
//! (HumanoidStand, HumanoidSensor, HumanoidWalk, HumanoidWalkScale,
//! HumanoidTurn, HumanoidJump, HumanoidJumpScale, HumanoidClimb).

use std::sync::Arc;

use rapier3d::parry::query::ShapeCastOptions;
use rapier3d::prelude::*;
use rbx_dom::Ref;
use rustc_hash::FxHashSet as HashSet;

use super::World;

/// The hip spring, studs/s² per stud below the standing height, and its
/// damping per stud/s. It only pushes up: a root above its standing height
/// falls under gravity (HumanoidSensor's `_d05`, `_d1`: plain free fall
/// until the root passes the standing height).
const HIP_SPRING: Real = 3500.0;
const HIP_DAMPING: Real = 110.0;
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
/// The floor sensor's footprint against the root's own half size: a root
/// walking off a ledge loses the floor a frame before it starts to drop
/// (HumanoidSensor `ledge_states`, `_ledge`).
const FOOTPRINT: Real = 0.6;
/// A root this close to its standing height and this slow is settled: the
/// spring alone holds it, gravity off, so it comes to rest instead of
/// chattering between spring and gravity (HumanoidStand `_vy`: 0.001).
const HOLD_BAND: Real = 0.05;
const SETTLED_SPEED: Real = 1.0;
/// Half the height of the box the floor sensor casts.
const SENSOR_THICKNESS: Real = 0.01;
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
    /// The root's half size along its own X and Z.
    pub half: [Real; 2],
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
    pub normal: [Real; 3],
    pub part: Ref,
    pub friction: Real,
    /// How fast the floor under the root moves (a platform, or a conveyor's
    /// belt): walking is relative to it (HumanoidPlatform, Conveyor).
    pub velocity: [Real; 3],
    /// The `Enum.Material` value of the terrain under it, when it is terrain.
    pub terrain_material: Option<u32>,
}

/// Velocity gained per substep at most, from the floor's friction and the
/// character's density: 3.0435 stud/s on plastic (0.3), 0.9125 on ice
/// (0.02) (HumanoidWalk, HumanoidWalkScale `ice`), a line through both, for
/// plastic's 0.7; a denser rig grips harder in proportion (HumanoidTurnRates
/// `d2` reaches 15.61 stud/s in its first frame, 8.7 a substep, and
/// HumanoidWalkScale `heavy` isn't held back at all).
fn walk_cap(friction: Real, density: Real) -> Real {
    (0.7603 + 7.6107 * friction) * density / 0.7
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

    /// The floor under `root` within `reach` of its standing height: a thin
    /// box the size of the root's footprint cast straight down.
    pub fn floor_under(
        &self,
        root: Ref,
        own: &HashSet<Ref>,
        stand: Real,
        half: [Real; 2],
        yaw: Real,
        reach: Real,
    ) -> Option<Floor> {
        let placed = self.parts.get(&root)?;
        let body = self.assemblies[placed.assembly].body;
        let at = self.part_pose(root)?;
        let shape = Cuboid::new(Vector::new(
            half[0] * FOOTPRINT,
            SENSOR_THICKNESS,
            half[1] * FOOTPRINT,
        ));
        let pose = Pose::from_parts(at.translation, Rotation::from_rotation_y(yaw));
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
        let options = ShapeCastOptions {
            max_time_of_impact: stand + reach - SENSOR_THICKNESS,
            target_distance: 0.0,
            stop_at_penetration: true,
            compute_impact_geometry_on_penetration: true,
        };
        let (collider, hit) =
            pipeline.cast_shape(&pose, Vector::new(0.0, -1.0, 0.0), &shape, options)?;
        // From the root's centre, not the thin box's bottom.
        let distance = hit.time_of_impact + SENSOR_THICKNESS;
        let part = *self.by_collider.get(&collider)?;
        let terrain_material = self.terrain_material(collider).map(|m| m.enum_value());
        let mut normal = hit.normal2;
        if normal.y < 0.0 {
            normal = -normal;
        }
        let collider = self.colliders.get(collider)?;
        let surface = self.surfaces.get(collider.user_data as usize);
        let friction = surface.map_or(0.3, |s| Real::from(s.friction));
        let below = at.translation - Vector::new(0.0, distance, 0.0);
        let velocity = match collider.parent().and_then(|b| self.bodies.get(b)) {
            Some(body) if body.is_dynamic() || body.is_kinematic() => body.velocity_at_point(below),
            _ => surface.map_or(Vector::ZERO, |s| s.conveyor),
        };
        Some(Floor {
            distance,
            normal: normal.to_array(),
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
            let floor = match drive.mode {
                DriveMode::Ground | DriveMode::Swim => self.floor_under(
                    drive.root,
                    &drive.own,
                    drive.stand,
                    drive.half,
                    drive.yaw,
                    HOLD_BAND,
                ),
                _ => None,
            };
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
                    if let Some(floor) = floor {
                        cap = walk_cap(floor.friction, density);
                        let n = Vector::from_array(floor.normal);
                        let walkable = n.y >= drive.max_slope.cos();
                        if walkable && walk.length() > 0.0 {
                            let along = walk - n * n.dot(walk);
                            if along.length() > 1e-9 {
                                target = along * (walk.length() / along.length()) + carried;
                            }
                        }
                        let below = drive.stand - floor.distance;
                        let a = HIP_SPRING * below + HIP_DAMPING * (target.y - v.y);
                        let settled = below.abs() < HOLD_BAND
                            && v.y.abs() < SETTLED_SPEED
                            && target.y.abs() < 1e-9;
                        if walkable && settled {
                            v.y += a * h;
                            weightless = true;
                        } else if walkable && (below > 0.0 || (below > -HOLD_BAND && v.y <= 0.0)) {
                            v.y += (a + gravity) * h;
                        }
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
