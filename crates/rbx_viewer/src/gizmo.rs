//! The viewport's transform draggers: where each axis handle sits in the
//! world, which one a ray is pointing at, and how far along it, or how far
//! around it, a drag has travelled.
//!
//! Pure geometry, no GPU and no DOM. Both halves of the editor read it: the
//! renderer builds the arrows, balls and rings' triangles from [`Handles`] and
//! [`Faces`] (see `renderer::gizmo`), and `rbxstudio`'s viewport hit-tests the
//! very same two against the cursor ray. One definition, so what you can grab
//! is exactly what you can see.
//!
//! Matches Studio's documented transform tools (`creator-docs`
//! `parts/index.md#transform-parts`): Move's arrow per axis and Rotate's ring
//! per axis, both reaching a constant distance on screen out of the
//! selection's pivot ([`Handles`]), and Scale's ball on each face of the
//! part's own box ([`Faces`]). Coloured red/green/blue for X/Y/Z, and drawn in
//! world orientation or, with the local toggle on, in the part's own frame.

use glam::{Mat3, Mat4, Vec3};

use crate::pick::Ray;
use crate::Pose;

mod bounds;
mod faces;
mod origin;
mod skin;

pub use bounds::{bounds_along, bounds_of, box_along, centre_of, scale_box};
pub use faces::{Faces, Hotspots, HOTSPOTS, HOTSPOT_PARTS, PART_HOTSPOTS};
pub(crate) use origin::ORIGIN_RADIUS;
pub use skin::{trackball_point, Grip, Skin};
pub(crate) use skin::{Profile, HOVER_THICKNESS, PLANE_HALF, VIEW_COLOR, VIEW_RING_RADIUS};

/// The arm length of one dragger as a fraction of the viewport's half-height,
/// so the gizmo keeps the same size on screen however far away the part is.
/// Chosen to read like Studio's: comfortably grabbable without burying a
/// small part inside its own handles.
const SCREEN_FRACTION: f32 = 0.2;
/// Where a dragger's shaft starts, in arm lengths. The gap around the origin
/// is what leaves the part itself clickable for a free cursor drag.
pub const SHAFT_START: f32 = 0.24;
/// Where the shaft ends and the arrowhead begins, in arm lengths.
pub(crate) const HEAD_START: f32 = 0.72;
/// The shaft's and the arrowhead's radii, in arm lengths.
pub(crate) const SHAFT_RADIUS: f32 = 0.03;
pub(crate) const HEAD_RADIUS: f32 = 0.105;
/// How far off a dragger's centre line a ray still counts as grabbing it, in
/// arm lengths. Wider than the arrowhead on purpose: a handle that can only
/// be grabbed by its exact silhouette is one the user misses repeatedly.
const PICK_RADIUS: f32 = 0.15;
/// A rotation ring's radius, in arm lengths, the same reach a Move arrow has,
/// so switching tools does not change how far out the user has to aim.
pub(crate) const RING_RADIUS: f32 = 1.0;
/// Half the thickness of a ring's drawn tube, in arm lengths.
pub(crate) const RING_THICKNESS: f32 = 0.024;
/// How far off a ring's own circle a ray still counts as grabbing it, in arm
/// lengths, wider than the tube, for the same reason [`PICK_RADIUS`] is.
const RING_PICK: f32 = 0.09;
/// Below this, a ray runs so nearly along a ring's plane that the crossing it
/// would report is numerical noise. Deliberately tiny rather than a
/// comfortable margin: the radius test alongside it already rejects a crossing
/// that landed nowhere near the circle, so this only has to keep the division
/// itself meaningful.
const RING_EDGE_ON: f32 = 1e-6;
/// A part sitting practically on top of the camera would otherwise scale its
/// gizmo to nothing; a perspective dragger never shrinks below the size it
/// has at this distance.
const MIN_DISTANCE: f32 = 1.0;

/// Which axis a dragger acts along, or, for Rotate, turns about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    /// The dragger's colour: Studio's red/green/blue for X/Y/Z, given here
    /// already linearized (from sRGB `(0.90, 0.16, 0.16)`, `(0.16, 0.78,
    /// 0.22)` and `(0.20, 0.36, 0.95)`) the way `scene::srgb_to_linear`
    /// linearizes every other colour in this renderer, so the HDR target's
    /// tonemap lands them back on those values rather than on washed-out
    /// ones.
    pub fn color(self) -> [f32; 3] {
        match self {
            Axis::X => [0.787, 0.022, 0.022],
            Axis::Y => [0.022, 0.649, 0.040],
            Axis::Z => [0.033, 0.106, 0.890],
        }
    }

    /// The next axis round the cycle X → Y → Z → X, which is where a ring
    /// takes its own zero angle from (see [`Handles::ring_frame`]).
    fn next(self) -> Axis {
        match self {
            Axis::X => Axis::Y,
            Axis::Y => Axis::Z,
            Axis::Z => Axis::X,
        }
    }
}

/// Which transform tool's handles the viewport is showing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    /// An arrow along each axis; dragging one slides the part along it.
    #[default]
    Move,
    /// A ball on the middle of each face of the part's own box; dragging one
    /// resizes the part along that face's axis.
    Scale,
    /// A ring around each axis; dragging one turns the part about it.
    Rotate,
    /// Move's arrows, Scale's balls and Rotate's rings, all at once,
    /// `Enum.RibbonTool.Transform`: "provides combined move, scale, and
    /// rotate handles in a single gizmo" (`reference/engine/enums/
    /// RibbonTool.yaml`, confirmed against the API dump this project syncs
    /// daily, `assets/API-Dump.json`). `creator-docs`' own prose never names
    /// a distinct Transform tool, it uses "transform" only as the umbrella
    /// term for Move+Scale+Rotate together, so the enum and the dump are
    /// the only primary sources this is built from.
    Transform,
    /// Studio's Edit Pivot (`studio/pivot-tools.md`): Move's arrows and
    /// Rotate's rings standing on the selection's pivot and turned with it,
    /// plus the free-drag ball at their origin, and, with snapping on, the
    /// magenta hotspots the pivot snaps onto. Dragging any of them moves the
    /// pivot alone, never the geometry.
    Pivot,
}

/// What the viewport draws over the selection, and in which frame of
/// reference.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Gizmo {
    pub kind: Kind,
    /// The part's own orientation rather than the world's, Studio's
    /// `Ctrl`/`Cmd`+`L` toggle.
    pub local: bool,
    /// The Move arrow or Scale ball a drag holds, drawn alone while it does:
    /// Studio's `MoveHandles:_renderDraggingAxisHandles` and
    /// `ExtrudeHandles:_renderDraggingHandles` each build just the one
    /// handle being dragged. `None` draws them all.
    pub held: Option<End>,
    /// The next-gen plane square, ring, view ring or trackball a drag
    /// holds, drawn alone (or, the trackball, with no handle at all) while
    /// it does.
    pub grip: Option<Grip>,
    /// Where `Tab` has summoned the handles to (Studio's "handle summoning",
    /// see [`Faces::summoned`] for Scale's own reading of it), or `None` to
    /// draw them at the selection's own pivot.
    pub summon: Option<Vec3>,
    /// The selection's pivot, rigid (no `Size` in its columns), when it is
    /// one part or one model: Move's and Rotate's handles stand on it
    /// rather than on the selection's centre, so a turn goes round it
    /// (`studio/pivot-tools.md`: "Once set, rotation and scaling occur
    /// around the pivot point"), and Edit Pivot's handles take its axes.
    pub pivot: Option<Mat4>,
    /// Whether Edit Pivot's snap hotspots are drawn (see [`Faces::hotspots`]).
    pub hotspots: bool,
    /// The hotspot a pivot drag has snapped onto, drawn larger than the
    /// rest.
    pub snapped: Option<Vec3>,
    /// The axis whose handle the cursor rests on, drawn brighter so the
    /// user can see what a press would grab before pressing, Studio lights
    /// a hovered arrow or ring the same way.
    pub hover: Option<Axis>,
    /// Studio's "Next-Gen Draggers" look, or the classic one.
    pub skin: Skin,
    /// The window's scale factor, device pixels per logical pixel, which
    /// [`handle_length`] measures its floor in. `0.0` (the default) reads as
    /// 1.
    pub scale: f32,
}

/// One Move arrow or Scale ball: the axis it stands on, and which end of it
/// what [`Handles::grab_arm`] and [`Faces::grab`] report as a sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct End {
    pub axis: Axis,
    pub negative: bool,
}

impl End {
    pub fn of((axis, sign): (Axis, f32)) -> End {
        End {
            axis,
            negative: sign < 0.0,
        }
    }

    /// Whether this is the end `(axis, sign)` names.
    pub fn is(self, axis: Axis, sign: f32) -> bool {
        self == End::of((axis, sign))
    }
}

/// The Move and Rotate tools' draggers, placed in the world: where they meet,
/// which way each axis points, and how long an arm is in studs at the current
/// camera distance.
///
/// Scale's handles are [`Faces`] instead: they are pinned to the part's own
/// surface rather than reaching a fixed distance on screen out of the pivot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handles {
    origin: Vec3,
    basis: [Vec3; 3],
    arm: f32,
    /// How far out of `origin` each classic Move arrow stands, per axis, on
    /// its positive end then its negative one (see [`Handles::standing_on`]).
    faces: [[f32; 2]; 3],
    /// The look they take and the camera they are seen from, see
    /// [`Handles::skinned`].
    skin: Skin,
    eye: Vec3,
}

impl Handles {
    pub fn new(origin: Vec3, basis: [Vec3; 3], arm: f32) -> Self {
        Handles {
            origin,
            basis,
            arm,
            faces: [[0.0; 2]; 3],
            skin: Skin::Classic,
            eye: Vec3::ZERO,
        }
    }

    /// These handles with each classic Move arrow standing on the face of
    /// `models`' box (squared to the handles' axes) it points out of, as
    /// Studio's classic Move draws them: an arrow reaches an arm past the
    /// selection whatever its size, rather than an arm from its middle,
    /// which left a 4-stud part's arrows half the length Studio shows past
    /// its faces and buried a big part's inside it. Next-gen arrows stay on
    /// the pivot (see `skin::ARROW_GAP`).
    pub fn standing_on(mut self, models: impl IntoIterator<Item = Mat4>) -> Self {
        let axes = Mat3::from_cols(self.basis[0], self.basis[1], self.basis[2]);
        let Some(bounds) = bounds_along(models, axes) else {
            return self;
        };
        let half = 0.5
            * Vec3::new(
                bounds.x_axis.length(),
                bounds.y_axis.length(),
                bounds.z_axis.length(),
            );
        let off = axes.transpose() * (self.origin - bounds.w_axis.truncate());
        for axis in Axis::ALL {
            let i = axis as usize;
            self.faces[i] = [(half[i] - off[i]).max(0.0), (half[i] + off[i]).max(0.0)];
        }
        self
    }

    /// How far out of the origin the arrow on `axis`'s `sign` end begins its
    /// own arm: on the selection's face for classic Move, else nothing.
    fn standoff(&self, axis: Axis, sign: f32) -> f32 {
        if self.next_gen() {
            return 0.0;
        }
        self.faces[axis as usize][usize::from(sign < 0.0)]
    }

    /// Where the arrow on `axis`'s `sign` end starts measuring its arm from:
    /// its shaft starts [`Handles::shaft_start`] past this and its tip is an
    /// arm past it.
    pub fn arrow_base(&self, axis: Axis, sign: f32) -> Vec3 {
        self.origin + self.direction(axis) * sign * self.standoff(axis, sign)
    }

    /// The tip of the arrow on `axis`'s `sign` end.
    pub fn arrow_tip(&self, axis: Axis, sign: f32) -> Vec3 {
        self.arrow_base(axis, sign) + self.direction(axis) * sign * self.arm
    }

    pub fn origin(&self) -> Vec3 {
        self.origin
    }

    /// The unit vector this axis's dragger points along.
    pub fn direction(&self, axis: Axis) -> Vec3 {
        self.basis[axis as usize]
    }

    /// One arm's length in studs.
    pub fn arm(&self) -> f32 {
        self.arm
    }

    /// Which dragger `ray` is pointing at and which end of it, the nearest
    /// one, so an axis pointing at the camera never loses to the one behind
    /// it. The sign is `+1` on the arm running along the axis and `-1` on the
    /// one opposite it.
    ///
    /// Both directions of each axis count: Studio's Move gizmo puts an arrow
    /// on each end, and grabbing either drags along the same line.
    pub fn grab_arm(&self, ray: Ray) -> Option<(Axis, f32)> {
        self.arm_within(ray, PICK_RADIUS * self.arm)
    }

    fn arm_within(&self, ray: Ray, reach: f32) -> Option<(Axis, f32)> {
        Axis::ALL
            .into_iter()
            .filter_map(|axis| {
                let direction = self.direction(axis);
                let along = along_axis(self.origin, direction, ray)?;
                // Off the ends and into the gap around the origin, the nearest
                // point on the *dragger* is its endpoint, not the nearest point
                // on the infinite axis line.
                let sign = if along < 0.0 { -1.0 } else { 1.0 };
                // Next-gen draws the positive arrows only ("Show Move
                // Dragger Negative Axes" is off by default).
                if sign < 0.0 && self.next_gen() {
                    return None;
                }
                // `max`/`min`, not `clamp`: a NaN arm (a NaN pivot) must not panic.
                let standoff = self.standoff(axis, sign);
                let clamped = along
                    .abs()
                    .max(standoff + self.shaft_start())
                    .min(standoff + self.arm)
                    * sign;
                let (distance, offset) = ray.nearest(self.origin + direction * clamped);
                (offset <= reach && distance > 0.0).then_some((axis, sign, distance))
            })
            .min_by(|(.., a), (.., b)| a.total_cmp(b))
            .map(|(axis, sign, _)| (axis, sign))
    }

    /// Which dragger `ray` is pointing at, if any, [`Handles::grab_arm`]
    /// without the end it was grabbed by, which is all the Move tool needs.
    pub fn grab(&self, ray: Ray) -> Option<Axis> {
        self.grab_arm(ray).map(|(axis, _)| axis)
    }

    /// The frame one rotation ring lives in: the axis it turns about, then two
    /// perpendicular directions spanning the ring's own plane, the first of
    /// them standing at the ring's zero angle.
    ///
    /// Built from the gizmo's own basis rather than from an arbitrary
    /// perpendicular so that turning from the first towards the second is a
    /// *positive* rotation about the axis by the right-hand rule, which is
    /// what lets the angle this measures be handed straight to
    /// `Mat3::from_axis_angle`.
    pub fn ring_frame(&self, axis: Axis) -> (Vec3, Vec3, Vec3) {
        let normal = self.direction(axis);
        let reference = self.direction(axis.next());
        // A degenerate basis (see [`basis`]) can leave those two parallel; any
        // perpendicular will do then, since there is no part frame left to
        // agree with anyway.
        let across = normal
            .cross(reference)
            .normalize_or(normal.any_orthonormal_vector());
        (normal, across.cross(normal), across)
    }

    /// Which rotation ring `ray` is pointing at, if any, the nearest, so the
    /// ring in front of the part never loses to the one crossing behind it.
    pub fn grab_ring(&self, ray: Ray) -> Option<Axis> {
        self.ring_within(ray, RING_PICK * self.arm)
    }

    /// Whether `ray` passes within `slack` times the grab band of any arm or
    /// ring: a press there missed a handle by a hair rather than aiming at
    /// the scene behind it, so a view that cares (the Animation Editor's
    /// posing) can swallow it instead of letting it clear the selection.
    pub fn near(&self, ray: Ray, slack: f32) -> bool {
        self.arm_within(ray, slack * PICK_RADIUS * self.arm)
            .is_some()
            || self
                .ring_within(ray, slack * RING_PICK * self.arm)
                .is_some()
    }

    fn ring_within(&self, ray: Ray, reach: f32) -> Option<Axis> {
        let radius = RING_RADIUS * self.arm;
        Axis::ALL
            .into_iter()
            .filter_map(|axis| {
                let (_, out, distance) = ring_crossing(self.origin, self.ring_frame(axis), ray)?;
                ((out - radius).abs() <= reach && self.faces_eye(ray.at(distance)))
                    .then_some((axis, distance))
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(axis, _)| axis)
    }
}

/// Where `ray` crosses the plane through `origin` that a ring frame spans (see
/// [`Handles::ring_frame`]): the angle round the ring, how far out from the
/// centre the crossing landed, and how far along the ray it is. `None` when
/// the ray runs along that plane, where every angle is equally close to being
/// the answer.
///
/// The angle is the whole of a rotate drag: sample it once when the ring is
/// grabbed and again on every move, and the steps between those samples (see
/// [`angle_step`]) are how far the part has turned. A drag measures against
/// the frame it *started* in rather than against a live [`Handles`], in local
/// orientation the handles turn with the part as it goes, and measuring
/// against those would cancel out the very rotation being applied.
pub fn ring_crossing(
    origin: Vec3,
    (normal, zero, quarter): (Vec3, Vec3, Vec3),
    ray: Ray,
) -> Option<(f32, f32, f32)> {
    let slope = ray.direction.dot(normal);
    if slope.abs() < RING_EDGE_ON {
        return None;
    }
    let distance = (origin - ray.origin).dot(normal) / slope;
    if distance <= 0.0 {
        return None;
    }

    let offset = ray.at(distance) - origin;
    let (x, y) = (offset.dot(zero), offset.dot(quarter));
    Some((y.atan2(x), x.hypot(y), distance))
}

/// How far along the line through `origin` in direction `axis` the point
/// closest to `ray` sits, in studs. `None` when the two are close enough to
/// parallel that the answer would be meaningless, which is exactly when a
/// drag along that axis has no usable screen direction either.
///
/// This is the whole of an axis drag: sample it once when the handle is
/// grabbed and again on every move, and the difference is how far the part
/// travelled.
pub fn along_axis(origin: Vec3, axis: Vec3, ray: Ray) -> Option<f32> {
    let between = origin - ray.origin;
    let projection = axis.dot(ray.direction);
    let denominator = 1.0 - projection * projection;
    if denominator < 1e-4 {
        return None;
    }
    Some((projection * between.dot(ray.direction) - between.dot(axis)) / denominator)
}

/// The shortest way round from one ring angle to another, in radians.
///
/// A ring angle is only defined up to a full turn, so a drag that walks across
/// the seam reads as nearly a whole turn *backwards* unless each step is taken
/// the short way. Measuring every mouse move against the previous one and
/// summing these is what lets a drag pass 180° and keep going.
pub fn angle_step(from: f32, to: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (to - from + PI).rem_euclid(TAU) - PI
}

/// The rotation Move's and Rotate's handles take, or `None` for the
/// world's: the pivot's own while `editing` it (Edit Pivot), and with local
/// space on the pivot's too when there is one, Studio orients local handles
/// by the pivot, else the `anchor` part's. Shared by the renderer and the
/// editor's hit test, so the handles drawn and grabbed agree.
pub fn handle_axes(editing: bool, local: bool, pivot: Option<Mat4>, anchor: Mat3) -> Option<Mat3> {
    (editing || local).then(|| pivot.map_or(anchor, Mat3::from_mat4))
}

/// The world-space directions the three draggers point along: the world axes,
/// or, with the local toggle on, the part's own, taken from its rotation.
///
/// A degenerate rotation (a part scaled to nothing on an axis, so its basis
/// vector can't be normalized) falls back to the world axis rather than
/// producing a NaN dragger that can never be grabbed.
pub fn basis(rotation: Option<Mat3>) -> [Vec3; 3] {
    let Some(rotation) = rotation else {
        return [Vec3::X, Vec3::Y, Vec3::Z];
    };
    [
        rotation.x_axis.normalize_or(Vec3::X),
        rotation.y_axis.normalize_or(Vec3::Y),
        rotation.z_axis.normalize_or(Vec3::Z),
    ]
}

/// How long one dragger arm should be, in studs, for a gizmo at `origin` seen
/// from this pose, the conversion that keeps the handles a constant size on
/// screen.
///
/// Under a parallel projection there is no such thing as camera distance, so
/// the zoom level (`Pose::ortho_scale`, itself a half-height in studs) stands
/// in for it directly.
pub fn arm_length(origin: Vec3, pose: Pose, orthographic: bool) -> f32 {
    if orthographic {
        return pose.ortho_scale * SCREEN_FRACTION;
    }
    let distance = (origin - pose.position).length().max(MIN_DISTANCE);
    distance * (pose.fov_degrees * 0.5).to_radians().tan() * SCREEN_FRACTION
}

/// The shortest a Move arrow or a Rotate ring's radius may be on screen, in
/// logical pixels of the viewport's height, so a HiDPI screen draws the
/// handles the same size on the glass as a plain one, as Studio does. [`arm_length`] keeps the handles a fifth
/// of the half-height, which in a small 3D view, the Animation editor's,
/// above its timeline, left a ring's whole grab band
/// ([`RING_PICK`] of an arm) under 4 pixels. At this floor that band is 7
/// pixels either side of the circle and an arrow's ([`PICK_RADIUS`]) 12; a
/// view taller than 800 logical pixels never reaches it.
pub const MIN_ARM_PIXELS: f32 = 80.0;

/// [`arm_length`] in a viewport `height` device pixels tall on a window
/// whose scale factor is `scale`, never shorter on screen than
/// [`MIN_ARM_PIXELS`] logical pixels. The renderer draws Move's and Rotate's
/// handles at this length and the 3D view grabs them at it, so both must
/// call it with the same height (the render target's own) and scale.
pub fn handle_length(origin: Vec3, pose: Pose, orthographic: bool, height: f32, scale: f32) -> f32 {
    let arm = arm_length(origin, pose, orthographic);
    let scale = if scale > 0.0 { scale } else { 1.0 };
    // `arm_length` is `SCREEN_FRACTION` of the half-height, whatever the
    // projection.
    let pixels = SCREEN_FRACTION * height * 0.5 / scale;
    if pixels > 0.0 && pixels < MIN_ARM_PIXELS {
        arm * MIN_ARM_PIXELS / pixels
    } else {
        arm
    }
}

/// A quarter turn about `axis`, the rotation `T` and `R` apply to a part
/// being cursor-dragged (`creator-docs` `parts/index.md#transform-parts`:
/// "`T` and `R` can be used to quickly rotate the part in 90&deg; increments
/// around the point you picked it up by").
///
/// Positive by the right-hand rule, which is what makes a turn about the
/// camera's right vector tilt the part's top *towards* the camera rather than
/// away from it.
pub fn quarter_turn(axis: Vec3) -> Mat3 {
    Mat3::from_axis_angle(axis.normalize_or(Vec3::Y), std::f32::consts::FRAC_PI_2)
}

/// A placement carried through `turn` about `pivot`: its linear part (a
/// rotation, possibly still carrying a part's `Size` in its column lengths)
/// and where it stands.
///
/// Shared by the two halves of a `T`/`R` turn, the viewport rotates the
/// matrix its draggers are drawn from, the editor rotates the `CFrame` it
/// writes into the DOM, so the handles cannot end up describing a different
/// rotation than the one that was saved.
pub fn turned(linear: Mat3, position: Vec3, pivot: Vec3, turn: Mat3) -> (Mat3, Vec3) {
    (turn * linear, pivot + turn * (position - pivot))
}

/// One frame's gizmo, as the geometry it is drawn and grabbed from.
///
/// Move and Rotate share [`Handles`]; Scale's [`Faces`] are a different shape
/// entirely, so there is no one type both halves of the editor can pass around
/// this is it, and it is what keeps the renderer and the hit-test from being
/// handed different geometry for the same tool.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Move(Handles),
    Scale(Faces),
    Rotate(Handles),
    /// Transform's combined gizmo: Move's and Rotate's shared [`Handles`]
    /// plus Scale's own [`Faces`], all drawn together.
    Transform(Handles, Faces),
    /// Edit Pivot's: the arrows, rings and free-drag ball on the pivot, and
    /// the hotspots drawn, with the one snapped onto, when snapping is on.
    Pivot(Handles, Option<(Hotspots, Option<Vec3>)>),
}

#[cfg(test)]
#[path = "gizmo/tests.rs"]
mod tests;
