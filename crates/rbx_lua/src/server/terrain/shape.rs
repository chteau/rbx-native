//! The shapes `FillBlock`, `FillBall`, `FillCylinder` and `FillWedge`
//! fill, and how much of each cell they cover.

use glam::{DMat3, DQuat, DVec3};
use rbx_dom::CFrameData;

use super::TerrainOp;

/// Studs along a voxel edge.
const CELL: f64 = 4.0;

/// How full a cell is of a shape whose signed distance (studs, negative
/// inside, the largest of the per-axis distances for a box) is `d` at its
/// centre: a cell half covered along an axis is half full, as Studio's
/// `FillBlock` leaves it (TerrainFill `block`, `rotated`, `ball`).
fn coverage(d: f64) -> f64 {
    (0.5 - d / CELL).clamp(0.0, 1.0)
}

/// How much of a cell centred at `p` (studs, along one axis of the shape's
/// frame) the span `-half..half` covers: a cell half covered is half full,
/// and so is one holding a 2-stud block whole (TerrainFill `block`,
/// TerrainEdit `tiny_block*`: 1, 2 and 3 studs wide fill 1/4, 1/2, 3/4).
fn span(p: f64, half: f64) -> f64 {
    ((p + CELL / 2.0).min(half) - (p - CELL / 2.0).max(-half)).clamp(0.0, CELL) / CELL
}

/// A box's fill: its thinnest cover along any axis.
fn box_fill(p: DVec3, half: DVec3) -> f64 {
    span(p.x, half.x)
        .min(span(p.y, half.y))
        .min(span(p.z, half.z))
}

/// A shape in its own frame: half extents for the cells it can reach, and
/// how full it makes a cell whose centre is at a local point.
pub(super) struct Shape {
    rotation: DMat3,
    position: DVec3,
    reach: DVec3,
    fill: Box<dyn Fn(DVec3) -> f64>,
}

/// A `CFrame`'s rotation (re-orthonormalised, as a quaternion would be) and
/// position.
fn pose(cframe: &CFrameData) -> (DMat3, DVec3) {
    let r = cframe.rotation.map(f64::from);
    let matrix = DMat3::from_cols(
        DVec3::new(r[0], r[3], r[6]),
        DVec3::new(r[1], r[4], r[7]),
        DVec3::new(r[2], r[5], r[8]),
    );
    let p = cframe.position;
    (
        DMat3::from_quat(DQuat::from_mat3(&matrix).normalize()),
        DVec3::new(p.x.into(), p.y.into(), p.z.into()),
    )
}

impl Shape {
    /// The shape a fill makes, and its material; `None` for anything but a
    /// fill. A negative size, radius or height is refused (TerrainEdit
    /// `block_neg`, `cyl_neg_r`, `err_ball_neg`); zero fills nothing, bar
    /// a ball's centre cell and a flat cylinder's disc, as in Studio.
    pub(super) fn of(op: &TerrainOp) -> Result<Option<(Shape, &str)>, String> {
        let negative = match op {
            TerrainOp::FillBlock { size, .. } | TerrainOp::FillWedge { size, .. } => {
                size.iter().any(|v| *v < 0.0)
            }
            TerrainOp::FillBall { radius, .. } => *radius < 0.0,
            TerrainOp::FillCylinder { height, radius, .. } => *radius < 0.0 || *height < 0.0,
            _ => false,
        };
        if negative {
            return Err("Extents cannot be empty".into());
        }
        let ((rotation, position), reach, fill, material): (_, _, Box<dyn Fn(DVec3) -> f64>, _) =
            match op {
                TerrainOp::FillBlock {
                    cframe,
                    size,
                    material,
                } => {
                    let half = DVec3::from_array(*size) / 2.0;
                    let fill = move |p| box_fill(p, half);
                    (pose(cframe), half, Box::new(fill), material)
                }
                TerrainOp::FillBall {
                    center,
                    radius,
                    material,
                } => {
                    let r = *radius;
                    let fill = move |p: DVec3| coverage(p.length() - r);
                    let at = (DMat3::IDENTITY, DVec3::from_array(*center));
                    (at, DVec3::splat(r), Box::new(fill), material)
                }
                // Measured, not derived (TerrainFill `cylinder*`, `cyl_*`):
                // any cell the height overlaps at all is in, and across the
                // axis a cell is (radius - r) / 4 full, r its centre's
                // distance from the axis (a ball's rule less half a cell).
                TerrainOp::FillCylinder {
                    cframe,
                    height,
                    radius,
                    material,
                } => {
                    let (r, h) = (*radius, *height / 2.0);
                    let fill = move |p: DVec3| {
                        if p.y.abs() >= h + CELL / 2.0 {
                            return 0.0;
                        }
                        ((r - DVec3::new(p.x, 0.0, p.z).length()) / CELL).clamp(0.0, 1.0)
                    };
                    (pose(cframe), DVec3::new(r, h, r), Box::new(fill), material)
                }
                // A WedgePart's shape: full height at +Z, nothing at -Z. A
                // cell is filled as a block would be up to the slope's height
                // at its low edge (half a cell toward -Z), and not at all once
                // that edge is past the wedge's high end (TerrainFill
                // `wedge*`, TerrainProfile `voxels*`).
                TerrainOp::FillWedge {
                    cframe,
                    size,
                    material,
                } => {
                    let half = DVec3::from_array(*size) / 2.0;
                    let fill = move |p: DVec3| {
                        let low = p.z - CELL / 2.0;
                        if low >= half.z {
                            return 0.0;
                        }
                        let top = if half.z > 0.0 {
                            half.y * low / half.z
                        } else {
                            half.y
                        };
                        let sides = span(p.x, half.x).min(span(p.y, half.y));
                        sides.min(coverage(p.y - top))
                    };
                    (pose(cframe), half, Box::new(fill), material)
                }
                _ => return Ok(None),
            };
        Ok(Some((
            Shape {
                rotation,
                position,
                reach,
                fill,
            },
            material,
        )))
    }

    /// The cells whose centres it can reach, `max` exclusive.
    pub(super) fn cells(&self) -> ([i32; 3], [i32; 3]) {
        let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
        for i in 0..8 {
            let corner = DVec3::new(
                if i & 1 == 0 { -1.0 } else { 1.0 },
                if i & 2 == 0 { -1.0 } else { 1.0 },
                if i & 4 == 0 { -1.0 } else { 1.0 },
            ) * (self.reach + DVec3::splat(CELL / 2.0));
            let p = self.rotation * corner + self.position;
            lo = lo.min(p);
            hi = hi.max(p);
        }
        (
            (lo / CELL).floor().to_array().map(|v| v as i32),
            (hi / CELL).ceil().to_array().map(|v| v as i32),
        )
    }

    pub(super) fn coverage(&self, v: [i32; 3]) -> f32 {
        let centre = (DVec3::new(v[0].into(), v[1].into(), v[2].into()) + 0.5) * CELL;
        (self.fill)(self.rotation.transpose() * (centre - self.position)) as f32
    }
}
