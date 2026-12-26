//! Roblox's constraints and movers on Rapier.
//!
//! - `HingeConstraint`, `PrismaticConstraint`, `CylindricalConstraint`
//!   (both on one axis), `PlaneConstraint`, `BallSocketConstraint` and
//!   `RopeConstraint` are Rapier impulse joints between the attachments'
//!   frames (the attachment's X axis is the hinge or slide axis, as the
//!   docs say). Hinge and prismatic motors and servos drive the joint's
//!   velocity motor every substep; a servo moves at `AngularSpeed`/`Speed`
//!   towards its target, the HingeServo golden.
//!   Roblox lets the two parts of a socket or a hinge pass through each
//!   other, near the joint or not (SocketTouching, SocketThrough,
//!   HingeDoor). A socket's `UpperAngle` limits its swing about
//!   the attachment's Y and Z axes (a square cone, close enough to
//!   Roblox's round one), `TwistLowerAngle`/`TwistUpperAngle` its twist;
//!   `MaxFrictionTorque` brakes it.
//! - `SpringConstraint` is Hooke's law plus damping along the line between
//!   the attachments, applied as an impulse every substep (the Spring
//!   golden).
//! - `AnimationConstraint` holds `Attachment1` at `Attachment0 * Transform`:
//!   a spring of `LinearStrength`/`AngularStrength` times 60 Hz, damped by
//!   the ratio `LinearDamping`/`AngularDamping`, within `MaxForce`/
//!   `MaxTorque`; its parts don't collide either. An `IsKinematic` one is a rigid joint (`Joint::read`), not one
//!   of these.
//! - `AlignPosition`/`AlignOrientation` pull like a critically damped
//!   spring whose natural frequency is half the `Responsiveness`, fitted to
//!   the AlignPosition and AlignOrientation goldens (both follow the same
//!   curve). `RigidityEnabled` stands in as a responsiveness of 200.
//! - `LinearVelocity`/`AngularVelocity` reach their target within a substep
//!   as far as `MaxForce`/`MaxTorque` allow; `VectorForce`/`Torque` push
//!   every substep.
//! - `AlignOrientation` and `AngularVelocity` turn their part through a
//!   velocity motor on a joint (to the other part with
//!   `ReactionTorqueEnabled`, else to the world), so the solver weighs
//!   them against the part's other joints: a ball-socketed limb turns
//!   about its socket as it does in Roblox (SocketDrives).
//!
//! - The legacy body movers act on their parent part. `BodyForce` and
//!   `BodyThrust` push like a `VectorForce` (world, and the part's frame at
//!   `Location`). `BodyPosition`/`BodyGyro` close on their goal at a rate
//!   set by `P` and `D` (see `legacy_rate`), capped per world axis by
//!   `MaxForce`/`MaxTorque`; a BodyPosition holds its part's weight up
//!   within its MaxForce, so it reaches its goal as Roblox's does.
//!   `BodyVelocity`/`BodyAngularVelocity` reach their target within a
//!   substep as far as the per-axis caps allow.
//! - A `RocketPropulsion` does nothing until `Fire()` (the firing set
//!   lives in [`super::Shared`], out of scripts' sight). Then it flies its
//!   part at up to `MaxSpeed` toward `Target` (plus `TargetOffset`), the
//!   thrust (weight held up) capped by `MaxThrust`, braking so it stops
//!   on the goal, and turns the part's front to face it as a BodyGyro
//!   would (`TurnP`, `TurnD`, scaled by `CartoonFactor`). Roblox doesn't
//!   publish the curve: this matches Studio's end state (it reaches the
//!   goal, overshoots by about the braking distance and holds there).
//!
//! Parameters are read again from the DOM every frame
//! ([`World::refresh_constraints`]), so a script changing `TargetAngle` or
//! `VectorVelocity` takes effect on the next step without a rebuild.

use rapier3d::prelude::*;
use rbx_dom::{Instance, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;
use rustc_hash::FxHashSet as HashSet;

use super::{pose_of, vec3, World};

/// Natural frequency of hinge and ball-socket joints, Hz.
const JOINT_HZ: f64 = 60.0;

/// Responsiveness `RigidityEnabled` stands for.
const RIGID_RESPONSIVENESS: Real = 200.0;
/// Velocity motor gain: high enough to hold a target within a substep.
const MOTOR_GAIN: Real = 1.0e4;
/// Natural frequency (rad/s) of a non-kinematic `AnimationConstraint` at a
/// strength of 1: 60 Hz.
const ANIMATION_OMEGA: Real = 120.0 * std::f64::consts::PI;
/// How much harder than that spring Roblox pulls. Measured in Studio with a
/// part on the joint shoved at strengths 0.02 to 0.1 and dampings 0.5 to 2:
/// its speed after a step is `1 / (1 + 1.5 (2 d w h + w^2 h^2))` of what it
/// was, whatever the part's size and shape, turning or sliding.
const ANIMATION_GAIN: Real = 1.5;

const ANGULAR: [JointAxis; 3] = [JointAxis::AngX, JointAxis::AngY, JointAxis::AngZ];
const LINEAR: [JointAxis; 3] = [JointAxis::LinX, JointAxis::LinY, JointAxis::LinZ];

/// One end of a constraint: the body its attachment's part belongs to and
/// the attachment's frame in that body's frame.
#[derive(Clone, Copy)]
pub(super) struct End {
    body: RigidBodyHandle,
    frame: Pose,
}

/// How an `AnimationConstraint` pulls along its linear or angular axes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pull {
    /// Natural frequency, in 60 Hz.
    strength: Real,
    /// Damping ratio: 1 is critical.
    damping: Real,
    max: Real,
}

impl Pull {
    fn read(db: &ReflectionDatabase, instance: &Instance, props: [&str; 3]) -> Self {
        let [strength, damping, max] = props;
        Self {
            strength: num(db, instance, strength, 1.0).max(0.0),
            damping: num(db, instance, damping, 1.0).max(0.0),
            max: cap(num(db, instance, max, 10000.0)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Actuator {
    Free,
    Motor {
        velocity: Real,
        max: Real,
    },
    Servo {
        target: Real,
        speed: Real,
        max: Real,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Relative {
    World,
    Attachment0,
    Attachment1,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drive {
    Hinge(Actuator),
    Prismatic(Actuator),
    /// A slide and a turn about the same axis (a wheel on its suspension).
    Cylindrical {
        slide: Actuator,
        turn: Actuator,
    },
    /// Attachment1 kept on the plane through Attachment0 across its axis.
    Plane,
    BallSocket,
    Rope {
        length: Real,
    },
    Animation {
        transform: Pose,
        linear: Pull,
        angular: Pull,
    },
    Spring {
        free_length: Real,
        stiffness: Real,
        damping: Real,
        max_force: Real,
    },
    AlignPosition {
        target: Option<Vector>,
        omega: Real,
        max_force: Real,
        max_velocity: Real,
        reaction: bool,
    },
    AlignOrientation {
        target: Option<Rotation>,
        omega: Real,
        max_torque: Real,
        reaction: bool,
    },
    LinearVelocity {
        /// The directions it holds, in the `relative` frame (unused ones
        /// zero), each with its target speed and its own force cap.
        axes: [Axis; 3],
        /// Cap on the whole force.
        max_force: Real,
        relative: Relative,
        reaction: bool,
    },
    AngularVelocity {
        velocity: Vector,
        max_torque: Real,
        relative: Relative,
    },
    VectorForce {
        force: Vector,
        relative: Relative,
        at_center: bool,
    },
    Torque {
        torque: Vector,
        relative: Relative,
    },
    BodyPosition {
        position: Vector,
        max_force: Vector,
        p: Real,
        d: Real,
    },
    BodyVelocity {
        velocity: Vector,
        max_force: Vector,
    },
    BodyGyro {
        target: Rotation,
        max_torque: Vector,
        p: Real,
        d: Real,
    },
    BodyAngularVelocity {
        velocity: Vector,
        max_torque: Vector,
    },
    Rocket {
        /// Where it flies, while fired.
        aim: Option<Vector>,
        max_speed: Real,
        max_thrust: Real,
        /// How fast it closes on the goal near it, per second.
        rate: Real,
        max_torque: Vector,
        /// How fast it turns to face the goal, per second.
        turn_rate: Real,
        radius: Real,
    },
}

/// One direction a `LinearVelocity` holds the velocity along.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Axis {
    direction: Vector,
    speed: Real,
    max_force: Real,
}

#[derive(Clone, Copy)]
pub(super) struct Constraint {
    referent: Ref,
    ends: [End; 2],
    /// Whether the second attachment exists (a one-attachment mover has
    /// only `ends[0]` meaningful).
    two: bool,
    joint: Option<ImpulseJointHandle>,
    drive: Drive,
    /// The attachments it was built from, so a change to one builds it
    /// again.
    attachments: [Option<Ref>; 2],
}

fn prop<'a>(
    db: &'a ReflectionDatabase,
    instance: &'a Instance,
    name: &'a str,
) -> Option<&'a Variant> {
    db.stored_or_default(instance, name).map(|(_, v)| v)
}

fn num(db: &ReflectionDatabase, instance: &Instance, name: &str, default: Real) -> Real {
    match prop(db, instance, name) {
        Some(Variant::Float32(v)) => Real::from(*v),
        Some(Variant::Float64(v)) => *v,
        Some(Variant::Int32(v)) => *v as Real,
        _ => default,
    }
}

fn flag(db: &ReflectionDatabase, instance: &Instance, name: &str, default: bool) -> bool {
    match prop(db, instance, name) {
        Some(Variant::Bool(v)) => *v,
        _ => default,
    }
}

fn vector(db: &ReflectionDatabase, instance: &Instance, name: &str) -> Vector {
    match prop(db, instance, name) {
        Some(Variant::Vector3(v)) => vec3(*v),
        _ => Vector::ZERO,
    }
}

fn enum_name(db: &ReflectionDatabase, instance: &Instance, name: &str, enum_: &str) -> String {
    match prop(db, instance, name) {
        Some(Variant::Enum(raw)) => db.enum_name(enum_, *raw).unwrap_or_default().to_owned(),
        _ => String::new(),
    }
}

fn vector2(db: &ReflectionDatabase, instance: &Instance, name: &str) -> [Real; 2] {
    match prop(db, instance, name) {
        Some(Variant::Vector2(v)) => [Real::from(v.x), Real::from(v.y)],
        _ => [0.0; 2],
    }
}

/// A per-axis cap: `inf` (`math.huge`) as Rapier's largest force.
fn caps(db: &ReflectionDatabase, instance: &Instance, name: &str) -> Vector {
    let v = vector(db, instance, name);
    Vector::new(cap(v.x), cap(v.y), cap(v.z))
}

/// `v` with each component within `max`'s.
/// How fast a legacy `BodyPosition`/`BodyGyro` closes on its goal, per
/// second: Roblox's movers approach it exponentially at `fit · P / D²`.
/// Fit on Studio's physics-clocked samples of a 5.6 mass part: a
/// BodyPosition at 380 (2.47/s at the default P 10000 D 1250, 4.47/s at
/// P 3000 D 500), a BodyGyro at 395 (4.7/s at its default P 3000 D 500,
/// mass and inertia not bearing on it). At most once a substep.
fn legacy_rate(fit: Real, p: Real, d: Real) -> Real {
    if p <= 0.0 {
        return 0.0;
    }
    if d <= 0.0 {
        return super::PHYSICS_HZ;
    }
    (fit * p / (d * d)).min(super::PHYSICS_HZ)
}

/// How fast a fired `RocketPropulsion` closes on its goal once near it,
/// per second: `ThrustP / ThrustD` (the defaults make it brake hard right
/// at the goal), at most once a substep.
fn thrust_rate(p: Real, d: Real) -> Real {
    if p <= 0.0 {
        0.0
    } else if d <= 0.0 {
        super::PHYSICS_HZ
    } else {
        (p / d).min(super::PHYSICS_HZ)
    }
}

fn clamp_axes(v: Vector, max: Vector) -> Vector {
    v.clamp(-max, max)
}

/// `inf` (`math.huge`) as Rapier's largest force.
fn cap(value: Real) -> Real {
    if value.is_finite() {
        value.max(0.0)
    } else {
        Real::MAX
    }
}

fn relative(db: &ReflectionDatabase, instance: &Instance, default: Relative) -> Relative {
    match enum_name(db, instance, "RelativeTo", "ActuatorRelativeTo").as_str() {
        "World" => Relative::World,
        "Attachment0" => Relative::Attachment0,
        "Attachment1" => Relative::Attachment1,
        _ => default,
    }
}

fn actuator(db: &ReflectionDatabase, instance: &Instance, kind: &str, angular: bool) -> Actuator {
    let (velocity, motor_max, target, speed, servo_max) = if angular {
        (
            "AngularVelocity",
            "MotorMaxTorque",
            "TargetAngle",
            "AngularSpeed",
            "ServoMaxTorque",
        )
    } else {
        (
            "Velocity",
            "MotorMaxForce",
            "TargetPosition",
            "Speed",
            "ServoMaxForce",
        )
    };
    let unit = if angular {
        std::f64::consts::PI / 180.0
    } else {
        1.0
    };
    match enum_name(db, instance, kind, "ActuatorType").as_str() {
        "Motor" => Actuator::Motor {
            velocity: num(db, instance, velocity, 0.0),
            max: cap(num(db, instance, motor_max, 0.0)),
        },
        "Servo" => Actuator::Servo {
            target: num(db, instance, target, 0.0) * unit,
            speed: num(db, instance, speed, 0.0),
            max: cap(num(db, instance, servo_max, 0.0)),
        },
        _ => Actuator::Free,
    }
}

/// What `instance` asks for this frame, or `None` when it isn't a
/// constraint we drive (or is disabled).
fn read_drive(db: &ReflectionDatabase, instance: &Instance) -> Option<Drive> {
    if !flag(db, instance, "Enabled", true) {
        return None;
    }
    // A rigid joint, not a drive: see `Joint::read`.
    if instance.class() == "AnimationConstraint" && flag(db, instance, "IsKinematic", false) {
        return None;
    }
    let omega = |rigid: bool| {
        if rigid {
            RIGID_RESPONSIVENESS / 2.0
        } else {
            num(db, instance, "Responsiveness", 10.0) / 2.0
        }
    };
    let one = |mode_enum: &str| enum_name(db, instance, "Mode", mode_enum) == "OneAttachment";
    Some(match instance.class() {
        "HingeConstraint" => Drive::Hinge(actuator(db, instance, "ActuatorType", true)),
        "PrismaticConstraint" => Drive::Prismatic(actuator(db, instance, "ActuatorType", false)),
        "CylindricalConstraint" => Drive::Cylindrical {
            slide: actuator(db, instance, "ActuatorType", false),
            turn: actuator(db, instance, "AngularActuatorType", true),
        },
        "PlaneConstraint" => Drive::Plane,
        "BallSocketConstraint" => Drive::BallSocket,
        "AnimationConstraint" => Drive::Animation {
            transform: match prop(db, instance, "Transform") {
                Some(Variant::CFrame(cf)) => pose_of(cf),
                _ => Pose::IDENTITY,
            },
            linear: Pull::read(
                db,
                instance,
                ["LinearStrength", "LinearDamping", "MaxForce"],
            ),
            angular: Pull::read(
                db,
                instance,
                ["AngularStrength", "AngularDamping", "MaxTorque"],
            ),
        },
        "RopeConstraint" => Drive::Rope {
            length: num(db, instance, "Length", 5.0),
        },
        "SpringConstraint" => Drive::Spring {
            free_length: num(db, instance, "FreeLength", 1.0),
            stiffness: num(db, instance, "Stiffness", 0.0),
            damping: num(db, instance, "Damping", 0.0),
            max_force: cap(num(db, instance, "MaxForce", Real::INFINITY)),
        },
        "AlignPosition" => Drive::AlignPosition {
            target: one("PositionAlignmentMode").then(|| vector(db, instance, "Position")),
            omega: omega(flag(db, instance, "RigidityEnabled", false)),
            max_force: cap(num(db, instance, "MaxForce", 10000.0)),
            max_velocity: cap(num(db, instance, "MaxVelocity", Real::INFINITY)),
            reaction: flag(db, instance, "ReactionForceEnabled", false),
        },
        "AlignOrientation" => Drive::AlignOrientation {
            target: one("OrientationAlignmentMode").then(|| match prop(db, instance, "CFrame") {
                Some(Variant::CFrame(cf)) => pose_of(cf).rotation,
                _ => Rotation::IDENTITY,
            }),
            omega: omega(flag(db, instance, "RigidityEnabled", false)),
            max_torque: cap(num(db, instance, "MaxTorque", 10000.0)),
            reaction: flag(db, instance, "ReactionTorqueEnabled", false),
        },
        "LinearVelocity" => linear_velocity(db, instance),
        "AngularVelocity" => Drive::AngularVelocity {
            velocity: vector(db, instance, "AngularVelocity"),
            max_torque: cap(num(db, instance, "MaxTorque", 0.0)),
            relative: relative(db, instance, Relative::World),
        },
        "VectorForce" => Drive::VectorForce {
            force: vector(db, instance, "Force"),
            relative: relative(db, instance, Relative::Attachment0),
            at_center: flag(db, instance, "ApplyAtCenterOfMass", false),
        },
        "Torque" => Drive::Torque {
            torque: vector(db, instance, "Torque"),
            relative: relative(db, instance, Relative::Attachment0),
        },
        "BodyForce" => Drive::VectorForce {
            force: vector(db, instance, "Force"),
            relative: Relative::World,
            at_center: true,
        },
        "BodyThrust" => Drive::VectorForce {
            force: vector(db, instance, "Force"),
            relative: Relative::Attachment0,
            at_center: false,
        },
        "BodyPosition" => Drive::BodyPosition {
            position: vector(db, instance, "Position"),
            max_force: caps(db, instance, "MaxForce"),
            p: num(db, instance, "P", 10000.0),
            d: num(db, instance, "D", 1250.0),
        },
        "BodyVelocity" => Drive::BodyVelocity {
            velocity: vector(db, instance, "Velocity"),
            max_force: caps(db, instance, "MaxForce"),
        },
        "BodyGyro" => Drive::BodyGyro {
            target: match prop(db, instance, "CFrame") {
                Some(Variant::CFrame(cf)) => pose_of(cf).rotation,
                _ => Rotation::IDENTITY,
            },
            max_torque: caps(db, instance, "MaxTorque"),
            p: num(db, instance, "P", 3000.0),
            d: num(db, instance, "D", 500.0),
        },
        "BodyAngularVelocity" => Drive::BodyAngularVelocity {
            velocity: vector(db, instance, "AngularVelocity"),
            max_torque: caps(db, instance, "MaxTorque"),
        },
        "RocketPropulsion" => Drive::Rocket {
            aim: None,
            max_speed: num(db, instance, "MaxSpeed", 30.0).max(0.0),
            max_thrust: cap(num(db, instance, "MaxThrust", 4000.0)),
            rate: thrust_rate(
                num(db, instance, "ThrustP", 5.0),
                num(db, instance, "ThrustD", 0.001),
            ),
            max_torque: caps(db, instance, "MaxTorque"),
            turn_rate: legacy_rate(
                395.0,
                num(db, instance, "TurnP", 3000.0),
                num(db, instance, "TurnD", 500.0),
            ) * num(db, instance, "CartoonFactor", 0.7).clamp(0.0, 1.0),
            radius: num(db, instance, "TargetRadius", 4.0),
        },
        _ => return None,
    })
}

/// A `LinearVelocity`: along a line, in a plane or in all three
/// directions, the force capped as a whole (`Magnitude`), per axis of the
/// `RelativeTo` frame (`PerAxis`), or not at all. Relative to an
/// attachment, the plane is that attachment's `Axis` and `SecondaryAxis`.
fn linear_velocity(db: &ReflectionDatabase, instance: &Instance) -> Drive {
    let relative = relative(db, instance, Relative::World);
    let limited = flag(db, instance, "ForceLimitsEnabled", true);
    let per_axis =
        limited && enum_name(db, instance, "ForceLimitMode", "ForceLimitMode") == "PerAxis";
    let max_force = cap(num(db, instance, "MaxForce", 1000.0));
    let axis = |direction: Vector, speed: Real, max: Real| Axis {
        direction: direction.normalize_or_zero(),
        speed,
        max_force: if per_axis { cap(max) } else { Real::MAX },
    };
    let axes = match enum_name(
        db,
        instance,
        "VelocityConstraintMode",
        "VelocityConstraintMode",
    )
    .as_str()
    {
        "Line" => [
            axis(
                vector(db, instance, "LineDirection"),
                num(db, instance, "LineVelocity", 0.0),
                max_force,
            ),
            Axis::default(),
            Axis::default(),
        ],
        "Plane" => {
            let (primary, secondary) = if relative == Relative::World {
                let u = vector(db, instance, "PrimaryTangentAxis").normalize_or_zero();
                let v = vector(db, instance, "SecondaryTangentAxis");
                (u, v - u * u.dot(v))
            } else {
                (Vector::X, Vector::Y)
            };
            let (speed, max) = (
                vector2(db, instance, "PlaneVelocity"),
                vector2(db, instance, "MaxPlanarAxesForce"),
            );
            [
                axis(primary, speed[0], max[0]),
                axis(secondary, speed[1], max[1]),
                Axis::default(),
            ]
        }
        _ => {
            let (velocity, max) = (
                vector(db, instance, "VectorVelocity"),
                vector(db, instance, "MaxAxesForce"),
            );
            [
                axis(Vector::X, velocity.x, max.x),
                axis(Vector::Y, velocity.y, max.y),
                axis(Vector::Z, velocity.z, max.z),
            ]
        }
    };
    Drive::LinearVelocity {
        axes,
        max_force: if limited && !per_axis {
            max_force
        } else {
            Real::MAX
        },
        relative,
        reaction: relative == Relative::Attachment1
            && flag(db, instance, "ReactionForceEnabled", true),
    }
}

/// Whether `class` is one of the constraints this module drives.
/// Whether `drive` keeps its bodies on fixed stepping. Force and spin
/// movers and a slack rope leave a body on adaptive stepping (the
/// AngularVelocity, VectorForce and Rope goldens fall as a free block does).
fn holds_stepping(drive: &Drive) -> bool {
    !matches!(
        drive,
        Drive::Rope { .. }
            | Drive::AngularVelocity { .. }
            | Drive::VectorForce { .. }
            | Drive::Torque { .. }
    )
}

pub(crate) fn is_constraint(class: &str) -> bool {
    matches!(
        class,
        "HingeConstraint"
            | "PrismaticConstraint"
            | "CylindricalConstraint"
            | "PlaneConstraint"
            | "BallSocketConstraint"
            | "AnimationConstraint"
            | "RopeConstraint"
            | "SpringConstraint"
            | "AlignPosition"
            | "AlignOrientation"
            | "LinearVelocity"
            | "AngularVelocity"
            | "VectorForce"
            | "Torque"
    ) || is_body_mover(class)
}

/// The legacy movers, which act on their parent part.
fn is_body_mover(class: &str) -> bool {
    matches!(
        class,
        "BodyForce"
            | "BodyThrust"
            | "BodyPosition"
            | "BodyVelocity"
            | "BodyGyro"
            | "BodyAngularVelocity"
            | "RocketPropulsion"
    )
}

fn attachment(instance: &Instance, name: &str) -> Option<Ref> {
    match instance.properties().get(name) {
        Some(Variant::Ref(r)) => Some(*r),
        _ => None,
    }
}

/// A non-kinematic animation joint's motors: every axis pulled to its
/// target by its spring, within the caps.
fn hold(joint: &mut GenericJoint, linear: Pull, angular: Pull) {
    for (axes, pull) in [(LINEAR, linear), (ANGULAR, angular)] {
        let omega = ANIMATION_OMEGA * pull.strength;
        let stiffness = ANIMATION_GAIN * omega * omega;
        let damping = ANIMATION_GAIN * 2.0 * pull.damping * omega;
        for axis in axes {
            joint
                .set_motor(axis, 0.0, 0.0, stiffness, damping)
                .set_motor_max_force(axis, pull.max);
        }
    }
}

/// Signed angle of `b` about `axis` from `a` (both perpendicular-ish to it).
fn angle_about(axis: Vector, a: Vector, b: Vector) -> Real {
    a.cross(b).dot(axis).atan2(a.dot(b))
}

impl World {
    /// The end an attachment gives: its part's body and its frame there.
    fn end_of(&self, dom: &WeakDom, db: &ReflectionDatabase, attachment: Ref) -> Option<End> {
        let instance = dom.get(attachment)?;
        if !db.is_subclass_of(instance.class(), "Attachment") {
            return None;
        }
        let mut local = match prop(db, instance, "CFrame") {
            Some(Variant::CFrame(cf)) => pose_of(cf),
            _ => Pose::IDENTITY,
        };
        // One in another attachment (an upgraded rig's `JointRotation`) is
        // in that one's frame.
        let mut on = dom.parent(attachment)?;
        while let Some(outer) = dom
            .get(on)
            .filter(|i| db.is_subclass_of(i.class(), "Attachment"))
        {
            if let Some(Variant::CFrame(cf)) = prop(db, outer, "CFrame") {
                local = pose_of(cf) * local;
            }
            on = dom.parent(on)?;
        }
        let placed = self.parts.get(&on)?;
        Some(End {
            body: self.assemblies[placed.assembly].body,
            frame: placed.offset * local,
        })
    }

    /// A body mover's end: its parent part's body, at `BodyThrust`'s
    /// `Location` in the part's frame.
    fn mover_end(&self, dom: &WeakDom, db: &ReflectionDatabase, mover: Ref) -> Option<End> {
        let instance = dom.get(mover)?;
        let placed = self.parts.get(&dom.parent(mover)?)?;
        let location = if instance.class() == "BodyThrust" {
            vector(db, instance, "Location")
        } else {
            Vector::ZERO
        };
        Some(End {
            body: self.assemblies[placed.assembly].body,
            frame: placed.offset * Pose::from_translation(location),
        })
    }

    /// Builds every enabled constraint under the workspace whose
    /// attachments sit on simulated parts. Called at the end of a rebuild.
    pub(super) fn add_constraints(
        &mut self,
        dom: &WeakDom,
        db: &ReflectionDatabase,
        found: &[Ref],
    ) {
        for &referent in found {
            let Some(instance) = dom.get(referent) else {
                continue;
            };
            let Some(mut drive) = read_drive(db, instance) else {
                continue;
            };
            self.aim(dom, db, referent, &mut drive);
            let end0 = if is_body_mover(instance.class()) {
                self.mover_end(dom, db, referent)
            } else {
                attachment(instance, "Attachment0").and_then(|a| self.end_of(dom, db, a))
            };
            let Some(end0) = end0 else {
                continue;
            };
            let end1 = attachment(instance, "Attachment1").and_then(|a| self.end_of(dom, db, a));
            let needs_two = matches!(
                drive,
                Drive::Hinge(_)
                    | Drive::Prismatic(_)
                    | Drive::Cylindrical { .. }
                    | Drive::Plane
                    | Drive::BallSocket
                    | Drive::Animation { .. }
                    | Drive::Rope { .. }
                    | Drive::Spring { .. }
            ) || matches!(drive, Drive::AlignPosition { target: None, .. })
                || matches!(drive, Drive::AlignOrientation { target: None, .. });
            if needs_two && end1.is_none() {
                continue;
            }
            let ends = [end0, end1.unwrap_or(end0)];
            let joint = match drive {
                Drive::AlignOrientation { reaction, .. } => {
                    self.make_drive_joint(&ends, reaction && end1.is_some())
                }
                Drive::AngularVelocity { .. } | Drive::BodyGyro { .. } => {
                    self.make_drive_joint(&ends, false)
                }
                _ => self.make_joint(&drive, &ends, instance, db),
            };
            for end in ends {
                if let Some(body) = self.bodies.get_mut(end.body) {
                    body.wake_up(true);
                }
            }
            if holds_stepping(&drive) {
                self.constrained.extend(ends.iter().map(|e| e.body));
            }
            self.constraints.push(Constraint {
                referent,
                ends,
                two: end1.is_some(),
                joint,
                drive,
                attachments: [
                    attachment(instance, "Attachment0"),
                    attachment(instance, "Attachment1"),
                ],
            });
        }
    }

    /// Takes out the constraints acting on any of `bodies`, before their
    /// assemblies are built again, and gives them back to [`World::rig`]
    /// once they are.
    pub(super) fn unrig(&mut self, bodies: &HashSet<RigidBodyHandle>) -> Vec<Ref> {
        let (gone, kept): (Vec<Constraint>, Vec<Constraint>) =
            std::mem::take(&mut self.constraints)
                .into_iter()
                .partition(|c| c.ends.iter().any(|end| bodies.contains(&end.body)));
        self.constraints = kept;
        for constraint in &gone {
            if let Some(handle) = constraint.joint {
                self.impulse_joints.remove(handle, true);
            }
            // What it held is free to move now (a rope cut, a weld gone).
            for end in constraint.ends {
                self.thaw(end.body);
                if let Some(body) = self.bodies.get_mut(end.body) {
                    body.wake_up(true);
                }
            }
        }
        self.recount_constrained();
        gone.into_iter().map(|c| c.referent).collect()
    }

    /// The built constraints on `attachment`.
    pub(crate) fn rigged_on(&self, attachment: Ref) -> Vec<Ref> {
        self.constraints
            .iter()
            .filter(|c| c.attachments.contains(&Some(attachment)))
            .map(|c| c.referent)
            .collect()
    }

    /// Whether `referent` is a built constraint.
    pub(super) fn is_rigged(&self, referent: Ref) -> bool {
        self.constraints.iter().any(|c| c.referent == referent)
    }

    /// Builds the constraints in `referents` again from the DOM (new ones,
    /// ones whose attachments or switches changed, ones [`World::unrig`]
    /// took out), the rest of the world left as it is. One no longer
    /// `placed` in the workspace is just taken out.
    pub fn rig(
        &mut self,
        dom: &WeakDom,
        db: &ReflectionDatabase,
        referents: &[Ref],
        placed: impl Fn(Ref) -> bool,
    ) {
        if referents.is_empty() {
            return;
        }
        let these: HashSet<Ref> = referents.iter().copied().collect();
        let (gone, kept): (Vec<Constraint>, Vec<Constraint>) =
            std::mem::take(&mut self.constraints)
                .into_iter()
                .partition(|c| these.contains(&c.referent));
        self.constraints = kept;
        for constraint in &gone {
            if let Some(handle) = constraint.joint {
                self.impulse_joints.remove(handle, true);
            }
            // What it held is free to move now (a rope cut, a weld gone).
            for end in constraint.ends {
                self.thaw(end.body);
                if let Some(body) = self.bodies.get_mut(end.body) {
                    body.wake_up(true);
                }
            }
        }
        let mut seen = HashSet::default();
        let found: Vec<Ref> = referents
            .iter()
            .copied()
            .filter(|&r| seen.insert(r) && placed(r))
            .collect();
        self.add_constraints(dom, db, &found);
        self.recount_constrained();
        for &referent in &found {
            self.joints.insert(referent);
            if let Some(instance) = dom.get(referent) {
                for name in ["Attachment0", "Attachment1"] {
                    if let Some(Variant::Ref(a)) = instance.properties().get(name) {
                        self.joints.insert(*a);
                    }
                }
            }
        }
        self.shared.borrow_mut().generation += 1;
    }

    fn recount_constrained(&mut self) {
        self.constrained = self
            .constraints
            .iter()
            .filter(|c| holds_stepping(&c.drive))
            .flat_map(|c| c.ends.iter().map(|e| e.body))
            .collect();
    }

    /// The joint an angular drive turns `ends[0]`'s body through: a free
    /// one, its velocity motors set every substep, to `ends[1]`'s body when
    /// the drive pushes back on it, else to the world.
    fn make_drive_joint(&mut self, ends: &[End; 2], reaction: bool) -> Option<ImpulseJointHandle> {
        let other = if reaction {
            ends[1].body
        } else {
            *self
                .ground
                .get_or_insert_with(|| self.bodies.insert(RigidBodyBuilder::fixed()))
        };
        if other == ends[0].body || !self.bodies.get(ends[0].body)?.is_dynamic() {
            return None;
        }
        let joint = GenericJointBuilder::new(JointAxesMask::empty()).build();
        Some(self.impulse_joints.insert(other, ends[0].body, joint, true))
    }

    fn make_joint(
        &mut self,
        drive: &Drive,
        ends: &[End; 2],
        instance: &Instance,
        db: &ReflectionDatabase,
    ) -> Option<ImpulseJointHandle> {
        if ends[0].body == ends[1].body {
            return None;
        }
        let limits = flag(db, instance, "LimitsEnabled", false);
        let joint: GenericJoint = match drive {
            Drive::Hinge(_) => {
                let mut b = GenericJointBuilder::new(JointAxesMask::LOCKED_REVOLUTE_AXES)
                    .local_frame1(ends[0].frame)
                    .local_frame2(ends[1].frame);
                if limits {
                    let deg = std::f64::consts::PI / 180.0;
                    b = b.limits(
                        JointAxis::AngX,
                        [
                            num(db, instance, "LowerAngle", -45.0) * deg,
                            num(db, instance, "UpperAngle", 45.0) * deg,
                        ],
                    );
                }
                b.build()
            }
            Drive::Prismatic(_) => {
                let mut b = GenericJointBuilder::new(JointAxesMask::LOCKED_PRISMATIC_AXES)
                    .local_frame1(ends[0].frame)
                    .local_frame2(ends[1].frame);
                if limits {
                    b = b.limits(
                        JointAxis::LinX,
                        [
                            num(db, instance, "LowerLimit", 0.0),
                            num(db, instance, "UpperLimit", 5.0),
                        ],
                    );
                }
                b.build()
            }
            Drive::Cylindrical { .. } => {
                let mask = JointAxesMask::LIN_Y
                    | JointAxesMask::LIN_Z
                    | JointAxesMask::ANG_Y
                    | JointAxesMask::ANG_Z;
                let mut b = GenericJointBuilder::new(mask)
                    .local_frame1(ends[0].frame)
                    .local_frame2(ends[1].frame);
                if limits {
                    b = b.limits(
                        JointAxis::LinX,
                        [
                            num(db, instance, "LowerLimit", 0.0),
                            num(db, instance, "UpperLimit", 5.0),
                        ],
                    );
                }
                if flag(db, instance, "AngularLimitsEnabled", false) {
                    let deg = std::f64::consts::PI / 180.0;
                    b = b.limits(
                        JointAxis::AngX,
                        [
                            num(db, instance, "LowerAngle", -45.0) * deg,
                            num(db, instance, "UpperAngle", 45.0) * deg,
                        ],
                    );
                }
                b.build()
            }
            Drive::Plane => GenericJointBuilder::new(JointAxesMask::LIN_X)
                .local_frame1(ends[0].frame)
                .local_frame2(ends[1].frame)
                .build(),
            Drive::BallSocket => {
                let deg = std::f64::consts::PI / 180.0;
                let mut b = GenericJointBuilder::new(JointAxesMask::LOCKED_SPHERICAL_AXES)
                    .local_frame1(ends[0].frame)
                    .local_frame2(ends[1].frame);
                if limits {
                    let swing = num(db, instance, "UpperAngle", 45.0) * deg;
                    b = b
                        .limits(JointAxis::AngY, [-swing, swing])
                        .limits(JointAxis::AngZ, [-swing, swing]);
                }
                if flag(db, instance, "TwistLimitsEnabled", false) {
                    b = b.limits(
                        JointAxis::AngX,
                        [
                            num(db, instance, "TwistLowerAngle", -45.0) * deg,
                            num(db, instance, "TwistUpperAngle", 45.0) * deg,
                        ],
                    );
                }
                let friction = num(db, instance, "MaxFrictionTorque", 0.0);
                if friction > 0.0 {
                    for axis in ANGULAR {
                        b = b
                            .motor_velocity(axis, 0.0, MOTOR_GAIN)
                            .motor_max_force(axis, cap(friction));
                    }
                }
                b.build()
            }
            Drive::Animation {
                transform,
                linear,
                angular,
            } => {
                let mut joint = GenericJointBuilder::new(JointAxesMask::empty())
                    .local_frame1(ends[0].frame * *transform)
                    .local_frame2(ends[1].frame)
                    .build();
                hold(&mut joint, *linear, *angular);
                joint
            }
            Drive::Rope { length } => RopeJointBuilder::new(*length)
                .local_anchor1(ends[0].frame.translation)
                .local_anchor2(ends[1].frame.translation)
                .build()
                .into(),
            _ => return None,
        };
        // Roblox's sockets and hinges give a little (a 4 stud BallSocket arm
        // stretches to 4.046 at the bottom of its swing); a 60 Hz spring
        // keeps the HingeFree swing within 0.08 stud over 30 frames.
        let mut joint = joint;
        if matches!(
            drive,
            Drive::Hinge(_) | Drive::Cylindrical { .. } | Drive::BallSocket
        ) {
            let _ = joint.set_softness(SpringCoefficients::new(JOINT_HZ, 1.0));
        }
        // The two parts of a socket, a hinge or an animation joint pass
        // through each other anywhere, not only at the joint: a door goes
        // through the part it's hinged to (HingeDoor), an arm swings into
        // its torso, and a NoCollisionConstraint changes nothing
        // (SocketThrough). Other parts still stop them (HingeDoor `frame`).
        if matches!(
            drive,
            Drive::Hinge(_)
                | Drive::Cylindrical { .. }
                | Drive::BallSocket
                | Drive::Animation { .. }
        ) {
            joint.set_contacts_enabled(false);
        }
        Some(
            self.impulse_joints
                .insert(ends[0].body, ends[1].body, joint, true),
        )
    }

    /// Re-reads every constraint's parameters (scripts change them between
    /// frames), keeping the joints.
    pub(crate) fn refresh_constraints(&mut self, dom: &WeakDom, db: &ReflectionDatabase) {
        for i in 0..self.constraints.len() {
            let referent = self.constraints[i].referent;
            let Some(mut drive) = dom
                .get(referent)
                .and_then(|instance| read_drive(db, instance))
            else {
                continue;
            };
            self.aim(dom, db, referent, &mut drive);
            let constraint = &mut self.constraints[i];
            if std::mem::discriminant(&drive) != std::mem::discriminant(&constraint.drive) {
                continue;
            }
            let was = std::mem::replace(&mut constraint.drive, drive);
            if let (
                Drive::Animation {
                    transform,
                    linear,
                    angular,
                },
                Some(handle),
            ) = (drive, constraint.joint)
            {
                if was != drive {
                    if let Some(joint) = self.impulse_joints.get_mut(handle, true) {
                        joint
                            .data
                            .set_local_frame1(constraint.ends[0].frame * transform);
                        hold(&mut joint.data, linear, angular);
                    }
                }
            }
            if let (Drive::Rope { length }, Some(handle)) = (drive, constraint.joint) {
                if let Some(joint) = self.impulse_joints.get_mut(handle, true) {
                    joint.data.set_limits(JointAxis::LinX, [0.0, length]);
                }
            }
            if let Drive::Rocket {
                aim: Some(aim),
                radius,
                ..
            } = drive
            {
                let end = self.constraints[i].ends[0];
                self.thaw(end.body);
                if (self.frame_of(&end).translation - aim).length() <= radius {
                    let mut shared = self.shared.borrow_mut();
                    if shared.rockets.insert(referent, true) == Some(false) {
                        shared.reached.push(referent);
                    }
                }
            }
        }
    }

    /// A fired `RocketPropulsion`'s goal: its `Target`'s position plus
    /// `TargetOffset` (the offset alone with no target).
    fn aim(&self, dom: &WeakDom, db: &ReflectionDatabase, referent: Ref, drive: &mut Drive) {
        let Drive::Rocket { aim, .. } = drive else {
            return;
        };
        if !self.shared.borrow().rockets.contains_key(&referent) {
            return;
        }
        let Some(instance) = dom.get(referent) else {
            return;
        };
        let target = match attachment(instance, "Target").and_then(|t| dom.get(t)) {
            Some(part) => match prop(db, part, "CFrame") {
                Some(Variant::CFrame(cf)) => pose_of(cf).translation,
                _ => return,
            },
            None => Vector::ZERO,
        };
        *aim = Some(target + vector(db, instance, "TargetOffset"));
    }

    /// World frame of `end` now.
    fn frame_of(&self, end: &End) -> Pose {
        self.bodies
            .get(end.body)
            .map(|b| *b.position() * end.frame)
            .unwrap_or(end.frame)
    }

    /// The turn (radians, `JointAxis::AngX`) or slide position
    /// (`JointAxis::LinX`) of a joint constraint.
    fn joint_position(&self, constraint: &Constraint, axis: JointAxis) -> Real {
        let (f0, f1) = (
            self.frame_of(&constraint.ends[0]),
            self.frame_of(&constraint.ends[1]),
        );
        let x = f0.rotation * Vector::X;
        match axis {
            JointAxis::LinX => (f1.translation - f0.translation).dot(x),
            _ => angle_about(x, f0.rotation * Vector::Y, f1.rotation * Vector::Y),
        }
    }

    /// One substep of `h` seconds of every constraint's drive, before the
    /// solver step adds `g` (gravity) to the bodies it acts on.
    /// `kicked` are the bodies on adaptive stepping this frame (rate, and
    /// whether it switched up): a VectorForce on one pushes with the
    /// gravity kicks, switch kick included (VectorForce golden).
    pub(super) fn drive_constraints(
        &mut self,
        h: Real,
        g: Vector,
        substep: u32,
        kicked: &[(RigidBodyHandle, u32, bool)],
    ) {
        for constraint in &self.constraints {
            for end in constraint.ends {
                if let Some(body) = self.bodies.get_mut(end.body) {
                    body.reset_forces(false);
                    body.reset_torques(false);
                }
            }
        }
        for i in 0..self.constraints.len() {
            let constraint = &self.constraints[i].clone();
            let drive = constraint.drive;
            match drive {
                Drive::Hinge(actuator) => {
                    self.actuate(constraint, JointAxis::AngX, actuator, h);
                }
                Drive::Prismatic(actuator) => {
                    self.actuate(constraint, JointAxis::LinX, actuator, h);
                }
                Drive::Cylindrical { slide, turn } => {
                    self.actuate(constraint, JointAxis::LinX, slide, h);
                    self.actuate(constraint, JointAxis::AngX, turn, h);
                }
                Drive::Spring {
                    free_length,
                    stiffness,
                    damping,
                    max_force,
                } => {
                    let (p0, p1) = (
                        self.frame_of(&constraint.ends[0]).translation,
                        self.frame_of(&constraint.ends[1]).translation,
                    );
                    let d = p1 - p0;
                    let length = d.length();
                    if length < 1e-6 {
                        continue;
                    }
                    let n = d / length;
                    let v = |end: &End, p: Vector| {
                        self.bodies
                            .get(end.body)
                            .map_or(Vector::ZERO, |b| b.velocity_at_point(p))
                    };
                    let closing = (v(&constraint.ends[1], p1) - v(&constraint.ends[0], p0)).dot(n);
                    let force = (stiffness * (length - free_length) + damping * closing)
                        .clamp(-max_force, max_force);
                    let impulse = n * (force * h);
                    let ends = constraint.ends;
                    self.push(ends[0].body, impulse, Some(p0), h);
                    self.push(ends[1].body, -impulse, Some(p1), h);
                }
                Drive::AlignPosition {
                    target,
                    omega,
                    max_force,
                    max_velocity,
                    reaction,
                } => {
                    let ends = constraint.ends;
                    let p0 = self.frame_of(&ends[0]).translation;
                    let goal = target.unwrap_or_else(|| self.frame_of(&ends[1]).translation);
                    let other = if target.is_none() {
                        self.bodies
                            .get(ends[1].body)
                            .map_or(Vector::ZERO, |b| b.velocity_at_point(goal))
                    } else {
                        Vector::ZERO
                    };
                    let Some(body) = self.bodies.get(ends[0].body) else {
                        continue;
                    };
                    let v = body.linvel() - other;
                    let mass = body.mass();
                    // The solver adds gravity after this: hold against it.
                    let mut dv = (omega * omega * (goal - p0) - 2.0 * omega * v) * h
                        - g * (h * body.gravity_scale());
                    if (mass * dv.length() / h) > max_force {
                        dv *= max_force * h / (mass * dv.length());
                    }
                    let after = v + dv;
                    if after.length() > max_velocity {
                        dv = after.normalize() * max_velocity - v;
                    }
                    self.push(ends[0].body, dv * mass, None, h);
                    if reaction && constraint.two {
                        self.push(ends[1].body, -dv * mass, None, h);
                    }
                }
                Drive::AlignOrientation {
                    target,
                    omega,
                    max_torque,
                    reaction: _,
                } => {
                    let ends = constraint.ends;
                    let current = self.frame_of(&ends[0]).rotation;
                    let goal = target.unwrap_or_else(|| self.frame_of(&ends[1]).rotation);
                    let mut error = goal * current.inverse();
                    if error.w < 0.0 {
                        error = -error;
                    }
                    let (axis, angle) = error.to_axis_angle();
                    let Some(body) = self.bodies.get(ends[0].body) else {
                        continue;
                    };
                    let w = body.angvel();
                    let alpha = omega * omega * angle * axis - 2.0 * omega * w;
                    self.turn(constraint, w + alpha * h, Vector::splat(max_torque));
                }
                Drive::LinearVelocity {
                    axes,
                    max_force,
                    relative,
                    reaction,
                } => {
                    let ends = constraint.ends;
                    let reaction = reaction && constraint.two && ends[1].body != ends[0].body;
                    let force =
                        self.linear_velocity_force(constraint, &axes, relative, reaction, h, g);
                    let force = if force.length() > max_force {
                        force * (max_force / force.length())
                    } else {
                        force
                    };
                    self.push(ends[0].body, force * h, None, h);
                    if reaction {
                        self.push(ends[1].body, -force * h, None, h);
                    }
                }
                Drive::AngularVelocity {
                    velocity,
                    max_torque,
                    relative,
                } => {
                    let goal = self.oriented(constraint, velocity, relative);
                    self.turn(constraint, goal, Vector::splat(max_torque));
                }
                Drive::VectorForce {
                    force,
                    relative,
                    at_center,
                } => {
                    let end = constraint.ends[0];
                    let kicks = match kicked.iter().find(|k| k.0 == end.body) {
                        Some(&(_, rate, switched)) if substep.is_multiple_of(rate) => {
                            Some(rate * if switched && substep == 0 { 2 } else { 1 })
                        }
                        Some(_) => continue,
                        None => None,
                    };
                    let force = self.oriented(constraint, force, relative);
                    let at = (!at_center).then(|| self.frame_of(&end).translation);
                    match kicks {
                        // With the gravity kick, as a kick: spread over the
                        // solver's substeps instead, a weight-cancelling
                        // force let the part sink 1.5 g h² a frame.
                        Some(kicks) => {
                            let impulse = force * (h * kicks as Real);
                            if let Some(body) = self.bodies.get_mut(end.body) {
                                match at {
                                    Some(point) => {
                                        body.apply_impulse_at_point(impulse, point, true)
                                    }
                                    None => body.apply_impulse(impulse, true),
                                }
                            }
                        }
                        None => self.push(end.body, force * h, at, h),
                    }
                }
                Drive::Torque { torque, relative } => {
                    let end = constraint.ends[0];
                    let torque = self.oriented(constraint, torque, relative);
                    if let Some(body) = self.bodies.get_mut(end.body) {
                        if body.is_dynamic() {
                            body.add_torque(torque, true);
                        }
                    }
                }
                Drive::BodyPosition {
                    position,
                    max_force,
                    p,
                    d,
                } => {
                    let end = constraint.ends[0];
                    let at = self.frame_of(&end).translation;
                    let Some(body) = self.bodies.get(end.body) else {
                        continue;
                    };
                    let (mass, v) = (body.mass(), body.linvel());
                    if mass <= 0.0 {
                        continue;
                    }
                    // A velocity target that closes the gap at `rate` per
                    // second, gravity held up within MaxForce: no sag.
                    let goal = (position - at) * legacy_rate(380.0, p, d);
                    let dv = goal - v - g * (h * body.gravity_scale());
                    let force = clamp_axes(dv * (mass / h), max_force);
                    self.push(end.body, force * h, None, h);
                }
                Drive::BodyVelocity {
                    velocity,
                    max_force,
                } => {
                    let end = constraint.ends[0];
                    let Some(body) = self.bodies.get(end.body) else {
                        continue;
                    };
                    let mass = body.mass();
                    let dv = velocity - body.linvel() - g * (h * body.gravity_scale());
                    let force = clamp_axes(dv * (mass / h), max_force);
                    self.push(end.body, force * h, None, h);
                }
                Drive::BodyGyro {
                    target,
                    max_torque,
                    p,
                    d,
                } => {
                    let end = constraint.ends[0];
                    let current = self.frame_of(&end).rotation;
                    let mut error = target * current.inverse();
                    if error.w < 0.0 {
                        error = -error;
                    }
                    let (axis, angle) = error.to_axis_angle();
                    // Turns at `rate` times the sine of what is left (a
                    // quarter turn starts at about 4.5 rad/s), through the
                    // solver's motor so floor friction doesn't hold it back.
                    let goal = axis * (angle.sin() * legacy_rate(395.0, p, d));
                    if constraint.joint.is_some() {
                        self.turn(constraint, goal, max_torque);
                        continue;
                    }
                    // No motor joint when the part wasn't simulated here as
                    // the gyro came (owned elsewhere then): a torque instead.
                    let Some(body) = self.bodies.get_mut(end.body) else {
                        continue;
                    };
                    if body.is_dynamic() {
                        let inertia = body.mass_properties().effective_angular_inertia();
                        let i = Vector::new(inertia.m11, inertia.m22, inertia.m33)
                            .max(Vector::splat(1e-9));
                        let torque = clamp_axes((goal - body.angvel()) * i / h, max_torque);
                        body.add_torque(torque, true);
                    }
                }
                Drive::BodyAngularVelocity {
                    velocity,
                    max_torque,
                } => {
                    let end = constraint.ends[0];
                    let Some(body) = self.bodies.get(end.body) else {
                        continue;
                    };
                    let inertia = body.mass_properties().effective_angular_inertia();
                    let torque = clamp_axes(inertia * ((velocity - body.angvel()) / h), max_torque);
                    if let Some(body) = self.bodies.get_mut(end.body) {
                        if body.is_dynamic() {
                            body.add_torque(torque, true);
                        }
                    }
                }
                Drive::Rocket {
                    aim: Some(aim),
                    max_speed,
                    max_thrust,
                    rate,
                    max_torque,
                    turn_rate,
                    ..
                } => {
                    let end = constraint.ends[0];
                    let frame = self.frame_of(&end);
                    let Some(body) = self.bodies.get(end.body) else {
                        continue;
                    };
                    let (mass, v, w) = (body.mass(), body.linvel(), body.angvel());
                    if mass <= 0.0 || !body.is_dynamic() {
                        continue;
                    }
                    let weight = g * body.gravity_scale();
                    let inertia = body.mass_properties().effective_angular_inertia();
                    let gap = aim - frame.translation;
                    let distance = gap.length();
                    // Brakes with what thrust is left over the weight, so it
                    // stops on the goal instead of swinging about it.
                    let brake = (max_thrust / mass - weight.length()).max(0.0);
                    let speed = max_speed
                        .min(distance * rate)
                        .min((2.0 * brake * distance).sqrt());
                    let goal = gap.normalize_or_zero() * speed;
                    let dv = goal - v - weight * h;
                    let force = (dv * (mass / h)).clamp_length_max(max_thrust);
                    self.push(end.body, force * h, None, h);
                    // Its front (-Z) turned toward the goal.
                    let front = frame.rotation * -Vector::Z;
                    let to = gap.normalize_or_zero();
                    let axis = front.cross(to);
                    if axis.length() < 1e-9 && front.dot(to) >= 0.0 {
                        continue;
                    }
                    let angle = axis.length().atan2(front.dot(to));
                    let axis = if axis.length() < 1e-9 {
                        frame.rotation * Vector::Y
                    } else {
                        axis.normalize()
                    };
                    let spin = axis * (angle.min(std::f64::consts::FRAC_PI_2).sin() * turn_rate);
                    let i =
                        Vector::new(inertia.m11, inertia.m22, inertia.m33).max(Vector::splat(1e-9));
                    let torque = clamp_axes((spin - w) * i / h, max_torque);
                    if let Some(body) = self.bodies.get_mut(end.body) {
                        body.add_torque(torque, true);
                    }
                }
                Drive::Plane
                | Drive::BallSocket
                | Drive::Rope { .. }
                | Drive::Animation { .. }
                | Drive::Rocket { aim: None, .. } => {}
            }
        }
    }

    /// The force a `LinearVelocity` needs this substep to bring its part's
    /// velocity (relative to `Attachment1`'s part, when that is the frame)
    /// to the target along each of `axes`, each within its own cap. The
    /// solver adds gravity after this, so it holds against it too.
    fn linear_velocity_force(
        &self,
        constraint: &Constraint,
        axes: &[Axis; 3],
        relative: Relative,
        reaction: bool,
        h: Real,
        g: Vector,
    ) -> Vector {
        let ends = constraint.ends;
        let Some(body) = self.bodies.get(ends[0].body).filter(|b| b.mass() > 0.0) else {
            return Vector::ZERO;
        };
        let mut v = body.linvel() + g * (h * body.gravity_scale());
        let mut inverse_mass = 1.0 / body.mass();
        let other =
            (relative == Relative::Attachment1 && constraint.two && ends[1].body != ends[0].body)
                .then(|| self.bodies.get(ends[1].body))
                .flatten();
        if let Some(other) = other {
            let at = self.frame_of(&ends[0]).translation;
            v -= other.velocity_at_point(at);
            if other.is_dynamic() {
                v -= g * (h * other.gravity_scale());
                if reaction && other.mass() > 0.0 {
                    inverse_mass += 1.0 / other.mass();
                }
            }
        }
        axes.iter()
            .filter(|axis| axis.direction != Vector::ZERO)
            .map(|axis| {
                let direction = self.oriented(constraint, axis.direction, relative);
                let force = (axis.speed - v.dot(direction)) / (inverse_mass * h);
                direction * force.clamp(-axis.max_force, axis.max_force)
            })
            .sum()
    }

    /// `v` in world space, from the frame `relative` names.
    fn oriented(&self, constraint: &Constraint, v: Vector, relative: Relative) -> Vector {
        match relative {
            Relative::World => v,
            Relative::Attachment0 => self.frame_of(&constraint.ends[0]).rotation * v,
            Relative::Attachment1 => self.frame_of(&constraint.ends[1]).rotation * v,
        }
    }

    /// Sets an angular drive's motors so its part spins at `w` (world)
    /// after this substep, relative to what the drive's joint holds it to,
    /// within `max` torque per axis.
    fn turn(&mut self, constraint: &Constraint, w: Vector, max: Vector) {
        let Some(handle) = constraint.joint else {
            return;
        };
        let Some(joint) = self.impulse_joints.get(handle) else {
            return;
        };
        let (other, to) = (joint.body1(), constraint.ends[0].body);
        let Some(other) = self.bodies.get(other) else {
            return;
        };
        // The motors work about the other body's axes (the world's, for the
        // ground body).
        let relative = other.rotation().inverse() * (w - other.angvel());
        if let Some(joint) = self.impulse_joints.get_mut(handle, true) {
            let max = max.to_array();
            for ((axis, v), max) in ANGULAR.into_iter().zip(relative.to_array()).zip(max) {
                joint.data.set_motor_velocity(axis, v, MOTOR_GAIN);
                joint.data.set_motor_max_force(axis, max);
            }
        }
        if let Some(body) = self.bodies.get_mut(to) {
            body.wake_up(true);
        }
    }

    /// Sets a joint's velocity motor on `axis` for this substep: a motor's
    /// own velocity, a servo's step toward its target at its speed.
    fn actuate(&mut self, constraint: &Constraint, axis: JointAxis, actuator: Actuator, h: Real) {
        let (velocity, max) = match actuator {
            Actuator::Free => (0.0, 0.0),
            Actuator::Motor { velocity, max } => (velocity, max),
            Actuator::Servo { target, speed, max } => {
                let mut error = target - self.joint_position(constraint, axis);
                if axis == JointAxis::AngX {
                    error = (error + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                        - std::f64::consts::PI;
                }
                ((error / h).clamp(-speed, speed), max)
            }
        };
        if let Some(handle) = constraint.joint {
            if let Some(joint) = self.impulse_joints.get_mut(handle, true) {
                joint.data.set_motor_velocity(axis, velocity, MOTOR_GAIN);
                joint.data.set_motor_max_force(axis, max);
            }
        }
    }

    /// An impulse on a dynamic body, at `point` (world) or its centre of mass.
    /// `impulse` spread over the substep as a force, at `point` (world) or
    /// the centre of mass: the solver integrates it the way it does
    /// gravity, so a drive cancelling gravity cancels it exactly.
    fn push(&mut self, body: RigidBodyHandle, impulse: Vector, point: Option<Vector>, h: Real) {
        let Some(body) = self.bodies.get_mut(body) else {
            return;
        };
        if !body.is_dynamic() {
            return;
        }
        match point {
            Some(point) => body.add_force_at_point(impulse / h, point, true),
            None => body.add_force(impulse / h, true),
        }
    }

    /// Writes the read-only `Current*` properties scripts read back.
    pub(crate) fn write_constraints(&self, dom: &mut WeakDom) {
        for constraint in &self.constraints {
            let angle = || {
                self.joint_position(constraint, JointAxis::AngX)
                    .to_degrees()
            };
            let slide = || self.joint_position(constraint, JointAxis::LinX);
            let values = match constraint.drive {
                Drive::Hinge(_) => vec![("CurrentAngle", angle())],
                Drive::Prismatic(_) => vec![("CurrentPosition", slide())],
                Drive::Cylindrical { .. } => {
                    vec![("CurrentAngle", angle()), ("CurrentPosition", slide())]
                }
                Drive::Rope { .. } => vec![("CurrentDistance", self.end_distance(constraint))],
                Drive::Spring { .. } => vec![("CurrentLength", self.end_distance(constraint))],
                _ => continue,
            };
            if let Some(instance) = dom.get_mut(constraint.referent) {
                for (name, value) in values {
                    instance
                        .properties_mut()
                        .insert(name.into(), Variant::Float32(value as f32));
                }
            }
        }
    }

    fn end_distance(&self, constraint: &Constraint) -> Real {
        (self.frame_of(&constraint.ends[1]).translation
            - self.frame_of(&constraint.ends[0]).translation)
            .length()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angle_about_is_right_handed() {
        let a = angle_about(Vector::Z, Vector::Y, -Vector::X);
        assert!((a - std::f64::consts::FRAC_PI_2).abs() < 1e-5);
    }

    #[test]
    fn infinite_force_caps_to_the_largest() {
        assert_eq!(cap(Real::INFINITY), Real::MAX);
        assert_eq!(cap(-1.0), 0.0);
    }
}
