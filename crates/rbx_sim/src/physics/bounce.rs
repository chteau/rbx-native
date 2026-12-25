//! What a limp body does when one of its parts lands hard.
//!
//! Rapier bounces the part that touched, on its own and once the joints are
//! solved, so they take the bounce straight back: a ragdoll dropped on the
//! floor stayed there, and one thrown skidded to a stop on its first limb.
//! Studio 0.751 throws the whole body back up at the speed it fell times the
//! elasticity, as it does a block, and the friction of that push slows it
//! through its legs. So a hard landing on something fixed is worked out here
//! instead, after the step and from the speeds before it, over that body's
//! joints and contacts alone.

use std::sync::Mutex;

use rapier3d::prelude::*;
use rustc_hash::FxHashSet as HashSet;

use super::IMPACT_SPEED;

/// How hard a landing is worked out here, in studs/s: under it the joints'
/// give doesn't show, and the tumbling after a throw goes as far as Studio's.
const HARD: Real = 30.0;
/// Rounds over the joints and contacts of a body that landed. By then each
/// limb leaves within a few studs/s of Studio's.
const ROUNDS: usize = 40;
/// The most bodies a landing is carried through, so a long chain hitting
/// the ground link by link costs no more than its nearest links.
const REACH: usize = 32;

/// A hard contact between a free body and a fixed one.
pub(super) struct Hit {
    pub body: RigidBodyHandle,
    pub collider: ColliderHandle,
    /// Where it touches, and the way out of what it met.
    pub at: Vector,
    pub out: Vector,
    /// How fast it comes at what it met.
    pub approach: Real,
    pub elasticity: Real,
    pub friction: Real,
}

pub(super) type Hits = Mutex<Vec<Hit>>;

/// How far from `at`, the middle of its face on the floor, a sliding box's
/// friction is moved when it's right at its tipping point: Studio 0.751
/// keeps a cube flat on friction 1 and tips one 5% taller, where contacts
/// that give a little let the cube go too.
pub(super) fn balanced(
    points: &[Vector],
    at: Vector,
    center: Vector,
    normal: Vector,
    sliding: Vector,
    friction: Real,
) -> Vector {
    let height = (center - at).dot(normal);
    let along = (sliding - normal * normal.dot(sliding)).normalize_or_zero();
    let half = points
        .iter()
        .map(|p| (*p - at).dot(along).abs())
        .fold(0.0, Real::max);
    let lean = height.abs() * friction / half.max(1.0e-9);
    if (0.96..1.02).contains(&lean) {
        normal * height * (1.0 - 0.96 / lean)
    } else {
        Vector::ZERO
    }
}

/// A joint that holds two points together, by its bodies' places in the
/// body's list.
struct Pin {
    ends: [usize; 2],
    arms: [Vector; 2],
}

struct Contact {
    body: usize,
    arm: Vector,
    out: Vector,
    leave: Real,
    friction: Real,
}

struct Moving {
    handle: RigidBodyHandle,
    inv_mass: Real,
    linear: Vector,
    angular: Vector,
}

impl Moving {
    fn at(&self, arm: Vector) -> Vector {
        self.linear + self.angular.cross(arm)
    }
}

/// A body with joints, and its speeds before a step.
pub(super) type Before = (RigidBodyHandle, Vector, Vector);

pub(super) fn note_speeds(
    pinned: &HashSet<RigidBodyHandle>,
    bodies: &RigidBodySet,
    speeds: &mut Vec<Before>,
) {
    speeds.clear();
    speeds.extend(pinned.iter().filter_map(|handle| {
        let body = bodies.get(*handle)?;
        let moves = body.is_dynamic() && !body.is_sleeping();
        moves.then(|| (*handle, body.linvel(), body.angvel()))
    }));
}

/// Works the hard ones of `hits` out again, from the speeds `before` the
/// step, for the whole body that took each.
pub(super) fn carry(
    mut hits: Vec<Hit>,
    before: &[Before],
    bodies: &mut RigidBodySet,
    joints: &ImpulseJointSet,
) {
    if !hits.iter().any(|hit| hit.approach > HARD) {
        return;
    }
    // The contacts are worked out on several threads; the order they were
    // noted in isn't the same from one run to the next.
    hits.sort_by_key(|hit| (hit.body.into_raw_parts(), hit.collider.into_raw_parts()));
    let mut done: Vec<RigidBodyHandle> = Vec::new();
    for i in 0..hits.len() {
        if hits[i].approach <= HARD || done.contains(&hits[i].body) {
            continue;
        }
        let (mut group, pins) = gather(hits[i].body, bodies, joints);
        done.extend(group.iter().map(|b| b.handle));
        if pins.is_empty() {
            continue;
        }
        for moving in &mut group {
            if let Some((_, linear, angular)) = before.iter().find(|b| b.0 == moving.handle) {
                (moving.linear, moving.angular) = (*linear, *angular);
            }
        }
        let contacts: Vec<Contact> = hits
            .iter()
            .filter_map(|hit| {
                let body = group.iter().position(|b| b.handle == hit.body)?;
                Some(Contact {
                    body,
                    arm: hit.at - bodies.get(hit.body)?.center_of_mass(),
                    out: hit.out,
                    leave: if hit.approach > IMPACT_SPEED {
                        hit.approach * hit.elasticity
                    } else {
                        0.0
                    },
                    friction: hit.friction,
                })
            })
            .collect();
        settle(&mut group, &pins, &contacts, bodies);
        for moving in &group {
            if let Some(body) = bodies.get_mut(moving.handle) {
                body.set_linvel(moving.linear, false);
                body.set_angvel(moving.angular, false);
            }
        }
    }
}

/// `first` and every moving body pinned to it, one after the other.
fn gather(
    first: RigidBodyHandle,
    bodies: &RigidBodySet,
    joints: &ImpulseJointSet,
) -> (Vec<Moving>, Vec<Pin>) {
    let moving = |handle: RigidBodyHandle| {
        let body = bodies.get(handle).filter(|b| b.is_dynamic())?;
        Some(Moving {
            handle,
            inv_mass: 1.0 / body.mass().max(1.0e-9),
            linear: body.linvel(),
            angular: body.angvel(),
        })
    };
    let mut group: Vec<Moving> = moving(first).into_iter().collect();
    let mut pins = Vec::new();
    let mut seen = Vec::new();
    let mut next = 0;
    while next < group.len() {
        for (one, two, handle, joint) in joints.attached_enabled_joints(group[next].handle) {
            let pinned = joint.data.locked_axes.contains(JointAxesMask::LIN_AXES);
            if !pinned || seen.contains(&handle) {
                continue;
            }
            let mut place = |body: RigidBodyHandle| {
                if let Some(known) = group.iter().position(|b| b.handle == body) {
                    return Some(known);
                }
                if group.len() >= REACH {
                    return None;
                }
                group.push(moving(body)?);
                Some(group.len() - 1)
            };
            let (Some(a), Some(b)) = (place(one), place(two)) else {
                continue;
            };
            seen.push(handle);
            let arm = |body: RigidBodyHandle, frame: &Pose| {
                bodies.get(body).map_or(Vector::ZERO, |b| {
                    (*b.position() * *frame).translation - b.center_of_mass()
                })
            };
            pins.push(Pin {
                ends: [a, b],
                arms: [
                    arm(one, &joint.data.local_frame1),
                    arm(two, &joint.data.local_frame2),
                ],
            });
        }
        next += 1;
    }
    (group, pins)
}

/// Rounds of impulses until the joints hold and every contact leaves at its
/// speed, rubbing as it's pushed.
fn settle(group: &mut [Moving], pins: &[Pin], contacts: &[Contact], bodies: &RigidBodySet) {
    let turn = |body: &Moving, torque: Vector| {
        bodies.get(body.handle).map_or(Vector::ZERO, |b| {
            b.mass_properties().effective_world_inv_inertia * torque
        })
    };
    // How much a unit push along `way` at `arm` moves that point along it.
    let give = |body: &Moving, arm: Vector, way: Vector| {
        body.inv_mass + turn(body, arm.cross(way)).cross(arm).dot(way)
    };
    let push = |body: &mut Moving, arm: Vector, impulse: Vector| {
        body.linear += impulse * body.inv_mass;
        let spin = turn(body, arm.cross(impulse));
        body.angular += spin;
    };
    let mut pushed = vec![0.0; contacts.len()];
    let mut rubbed = vec![Vector::ZERO; contacts.len()];
    for _ in 0..ROUNDS {
        for (i, contact) in contacts.iter().enumerate() {
            let body = &mut group[contact.body];
            let short = contact.leave - body.at(contact.arm).dot(contact.out);
            let total = (pushed[i] + short / give(body, contact.arm, contact.out)).max(0.0);
            push(body, contact.arm, contact.out * (total - pushed[i]));
            pushed[i] = total;

            let speed = body.at(contact.arm);
            let slide = speed - contact.out * speed.dot(contact.out);
            let along = slide.normalize_or_zero();
            if along != Vector::ZERO {
                let wanted = rubbed[i] - slide / give(body, contact.arm, along);
                let limit = contact.friction * pushed[i];
                let total = wanted.clamp_length_max(limit);
                push(body, contact.arm, total - rubbed[i]);
                rubbed[i] = total;
            }
        }
        for pin in pins {
            let [a, b] = pin.ends;
            for way in [Vector::X, Vector::Y, Vector::Z] {
                let apart = (group[b].at(pin.arms[1]) - group[a].at(pin.arms[0])).dot(way);
                let give = give(&group[a], pin.arms[0], way) + give(&group[b], pin.arms[1], way);
                let impulse = way * (apart / give);
                push(&mut group[a], pin.arms[0], impulse);
                push(&mut group[b], pin.arms[1], -impulse);
            }
        }
    }
}
