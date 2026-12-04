//! What the Attachment, Constraint and Weld tools write into the DOM, as
//! measured in Studio 0.748's own tools:
//!
//! - an attachment placed on a part is a child of that part, standing where
//!   the click met the surface, its primary axis (X) along the surface's
//!   outward normal: a click on the middle of a 4-stud block's top lands at
//!   `CFrame.new(0, 2, 0, 0, -1, 0, 1, 0, 0, 0, 0, 1)`;
//! - a two-attachment constraint names its new attachments `Attachment0`
//!   and `Attachment1` and is parented beside the first, to the first part;
//!   a one-attachment constraint (VectorForce and the like) names its own
//!   plain `Attachment`;
//! - a `RopeConstraint` comes out visible and as long as the two
//!   attachments are apart;
//! - a weld is a `WeldConstraint` (or `NoCollisionConstraint`) under the
//!   first part clicked, `Part0` that one and `Part1` the second.

use glam::{Mat4, Quat, Vec3};
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::transform;

/// A constraint the Constraint tool makes, as its menu lists it.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::shell) struct ConstraintKind {
    /// A catalog key.
    pub(in crate::shell) label: &'static str,
    pub(in crate::shell) class: &'static str,
    /// Acts on one attachment: one click makes it.
    pub(in crate::shell) single: bool,
}

const fn kind(label: &'static str, class: &'static str, single: bool) -> ConstraintKind {
    ConstraintKind {
        label,
        class,
        single,
    }
}

/// Model › Constraint's menu, in Studio 0.748's order (its three columns
/// read top to bottom, left to right).
pub(in crate::shell) static CONSTRAINTS: [ConstraintKind; 19] = [
    kind(
        key!("constrainttool-align-position"),
        "AlignPosition",
        false,
    ),
    kind(
        key!("constrainttool-align-orientation"),
        "AlignOrientation",
        false,
    ),
    kind(
        key!("constrainttool-angular-velocity"),
        "AngularVelocity",
        true,
    ),
    kind(
        key!("constrainttool-animation-constraint"),
        "AnimationConstraint",
        false,
    ),
    kind(
        key!("constrainttool-ball-socket"),
        "BallSocketConstraint",
        false,
    ),
    kind(
        key!("constrainttool-cylindrical"),
        "CylindricalConstraint",
        false,
    ),
    kind(key!("constrainttool-hinge"), "HingeConstraint", false),
    kind(
        key!("constrainttool-linear-velocity"),
        "LinearVelocity",
        true,
    ),
    kind(key!("constrainttool-line-force"), "LineForce", false),
    kind(key!("constrainttool-plane"), "PlaneConstraint", false),
    kind(
        key!("constrainttool-prismatic"),
        "PrismaticConstraint",
        false,
    ),
    kind(key!("constrainttool-rigid"), "RigidConstraint", false),
    kind(key!("constrainttool-rod"), "RodConstraint", false),
    kind(key!("constrainttool-rope"), "RopeConstraint", false),
    kind(key!("constrainttool-spring"), "SpringConstraint", false),
    kind(key!("constrainttool-torque"), "Torque", true),
    kind(
        key!("constrainttool-torsion-spring"),
        "TorsionSpringConstraint",
        false,
    ),
    kind(
        key!("constrainttool-universal"),
        "UniversalConstraint",
        false,
    ),
    kind(key!("constrainttool-vector-force"), "VectorForce", true),
];

/// The constraints drawn as a visible line or coil, which the tool makes
/// visible: the rest have nothing to show.
const DRAWN: [&str; 3] = ["RopeConstraint", "RodConstraint", "SpringConstraint"];
/// The constraints whose length the tool sets to how far apart their
/// attachments are, so they hold the parts where they stand.
const MEASURED: [&str; 2] = ["RopeConstraint", "RodConstraint"];

/// What a click hit: an attachment or bone already there, or a part's
/// surface at `point`, facing `normal`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::shell) enum Spot {
    Existing(Ref),
    Surface {
        part: Ref,
        point: Vec3,
        normal: Vec3,
    },
}

impl Spot {
    /// The part this spot is on.
    pub(in crate::shell) fn part(
        self,
        dom: &WeakDom,
        database: &ReflectionDatabase,
    ) -> Option<Ref> {
        match self {
            Spot::Existing(attachment) => host_part(dom, database, attachment),
            Spot::Surface { part, .. } => Some(part),
        }
    }
}

/// A part's placement, its `CFrame`.
pub(in crate::shell) fn frame_of(dom: &WeakDom, referent: Ref) -> Option<Mat4> {
    match dom.get(referent)?.properties().get("CFrame")? {
        Variant::CFrame(cframe) => Some(transform::rigid(cframe)),
        _ => None,
    }
}

/// The `BasePart` an attachment or bone hangs off: its nearest such
/// ancestor (a bone can sit under another bone).
pub(in crate::shell) fn host_part(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    attachment: Ref,
) -> Option<Ref> {
    dom.get(attachment)?;
    let mut at = dom.parent(attachment);
    while let Some(referent) = at {
        let instance = dom.get(referent)?;
        if database.is_subclass_of(instance.class(), "BasePart") {
            return Some(referent);
        }
        at = dom.parent(referent);
    }
    None
}

/// Whether `referent` is an attachment or a bone.
pub(in crate::shell) fn is_attachment(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    referent: Ref,
) -> bool {
    dom.get(referent)
        .is_some_and(|i| database.is_subclass_of(i.class(), "Attachment"))
}

/// Where an attachment or bone stands in the world: its part's placement
/// times its own `CFrame`, through every bone between.
pub(in crate::shell) fn world_of(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    attachment: Ref,
) -> Option<Mat4> {
    let mut chain = vec![frame_of(dom, attachment)?];
    dom.get(attachment)?;
    let mut at = dom.parent(attachment);
    while let Some(referent) = at {
        let instance = dom.get(referent)?;
        let own = frame_of(dom, referent)?;
        chain.push(own);
        if database.is_subclass_of(instance.class(), "BasePart") {
            return Some(
                chain
                    .into_iter()
                    .rev()
                    .fold(Mat4::IDENTITY, |acc, m| acc * m),
            );
        }
        at = dom.parent(referent);
    }
    None
}

/// An attachment's `CFrame` on a part placed at `part`, for a click at
/// `point` on a surface facing `normal` (both in world space): its X axis
/// turned onto the normal by the shortest turn, as Studio's tool does, then
/// `turns` quarter turns about that normal (Studio's `R`).
pub(in crate::shell) fn surface_frame(part: Mat4, point: Vec3, normal: Vec3, turns: u8) -> Mat4 {
    let inverse = part.inverse();
    let local_point = inverse.transform_point3(point);
    let local_normal = inverse.transform_vector3(normal).normalize_or_zero();
    let turn = if local_normal == Vec3::ZERO {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_arc(Vec3::X, local_normal)
    };
    let about = Quat::from_rotation_x(f32::from(turns % 4) * std::f32::consts::FRAC_PI_2);
    Mat4::from_rotation_translation(turn * about, local_point)
}

fn set(dom: &mut WeakDom, referent: Ref, name: &str, value: Variant) {
    let _ = dom.set_property(referent, name, value);
}

/// Puts a new `class` (`Attachment` or `Bone`) named `name` on `spot`'s
/// part, or hands back the one `spot` already is.
pub(in crate::shell) fn attachment_at(
    dom: &mut WeakDom,
    class: &str,
    name: &str,
    spot: Spot,
    turns: u8,
) -> Option<Ref> {
    let (part, point, normal) = match spot {
        Spot::Existing(attachment) => return Some(attachment),
        Spot::Surface {
            part,
            point,
            normal,
        } => (part, point, normal),
    };
    let placed = surface_frame(frame_of(dom, part)?, point, normal, turns);
    let referent = dom.new_instance(class, name, Some(part));
    set(
        dom,
        referent,
        "CFrame",
        Variant::CFrame(transform::cframe(placed)),
    );
    Some(referent)
}

/// A new `kind` constraint between the attachments at `first` and, for a
/// two-attachment one, `second`; `None` if a spot has no part under it, or
/// both spots are the same attachment.
pub(in crate::shell) fn constraint(
    dom: &mut WeakDom,
    database: &ReflectionDatabase,
    kind: &ConstraintKind,
    first: Spot,
    second: Option<Spot>,
    turns: u8,
) -> Option<Ref> {
    let (name0, name1) = if kind.single {
        ("Attachment", "Attachment")
    } else {
        ("Attachment0", "Attachment1")
    };
    if let (Spot::Existing(a), Some(Spot::Existing(b))) = (first, second) {
        if a == b {
            return None;
        }
    }
    first.part(dom, database)?;
    if let Some(second) = second {
        second.part(dom, database)?;
    }
    let a0 = attachment_at(dom, "Attachment", name0, first, turns)?;
    let a1 = match second {
        Some(spot) => Some(attachment_at(dom, "Attachment", name1, spot, turns)?),
        None => None,
    };
    let parent = host_part(dom, database, a0)?;
    let referent = dom.new_instance(kind.class, kind.class, Some(parent));
    set(dom, referent, "Attachment0", Variant::Ref(a0));
    if let Some(a1) = a1 {
        set(dom, referent, "Attachment1", Variant::Ref(a1));
        if MEASURED.contains(&kind.class) {
            let apart = world_of(dom, database, a0)
                .zip(world_of(dom, database, a1))
                .map(|(p, q)| p.w_axis.truncate().distance(q.w_axis.truncate()));
            if let Some(apart) = apart {
                set(dom, referent, "Length", Variant::Float32(apart));
            }
        }
    }
    if DRAWN.contains(&kind.class) {
        set(dom, referent, "Visible", Variant::Bool(true));
    }
    Some(referent)
}

/// A new `class` (`WeldConstraint` or `NoCollisionConstraint`) joining
/// `part0` to `part1`, under `part0`; `None` for a part joined to itself.
pub(in crate::shell) fn weld(
    dom: &mut WeakDom,
    class: &str,
    part0: Ref,
    part1: Ref,
) -> Option<Ref> {
    if part0 == part1 || dom.get(part0).is_none() || dom.get(part1).is_none() {
        return None;
    }
    let referent = dom.new_instance(class, class, Some(part0));
    set(dom, referent, "Part0", Variant::Ref(part0));
    set(dom, referent, "Part1", Variant::Ref(part1));
    Some(referent)
}

/// Whether a `class` already joins `a` and `b`, either way round.
pub(in crate::shell) fn already_joined(dom: &WeakDom, class: &str, a: Ref, b: Ref) -> bool {
    let joins = |joint: Ref| {
        let Some(instance) = dom.get(joint).filter(|i| i.class() == class) else {
            return false;
        };
        let part = |name| match instance.properties().get(name) {
            Some(Variant::Ref(r)) => Some(*r),
            _ => None,
        };
        let pair = (part("Part0"), part("Part1"));
        pair == (Some(a), Some(b)) || pair == (Some(b), Some(a))
    };
    [a, b].iter().any(|&p| {
        dom.get(p)
            .is_some_and(|i| i.children().iter().any(|&c| joins(c)))
    })
}

/// Studio's Weld with several parts selected: every pair of them that
/// touches or overlaps is welded, once, the first of each pair holding the
/// weld. Pairs already welded are left alone.
pub(in crate::shell) fn weld_touching(dom: &mut WeakDom, class: &str, parts: &[Ref]) -> Vec<Ref> {
    crate::dragger::contact::touching_pairs(dom, parts)
        .into_iter()
        .filter(|&(a, b)| !already_joined(dom, class, a, b))
        .collect::<Vec<_>>()
        .into_iter()
        .filter_map(|(a, b)| weld(dom, class, a, b))
        .collect()
}
