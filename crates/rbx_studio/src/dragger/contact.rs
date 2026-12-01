//! How two parts' boxes sit against each other, for the dragger options
//! that care: Collisions (a move stops against other parts instead of
//! passing into them), Join Surfaces (what a moved part rests against gets
//! welded to it) and the Weld tool's multi-part weld (touching or
//! overlapping parts get welded).
//!
//! Each part is its box, the scaled model matrix `pick::model_of` reads:
//! exact for blocks, the bounding box for a ball, a cylinder or a wedge.

use glam::{Mat4, Vec3};
use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;
use rbx_viewer::pick;

/// Closer than this counts as face to face: what a part dragged onto
/// another one or typed in to the hundredth of a stud ends up at.
pub(crate) const TOUCH: f32 = 0.01;

/// How far apart `a` and `b` stand along the axis that separates them
/// best (the separating axis test over both boxes' faces and their edges'
/// cross products): positive is a gap, zero is face to face, negative is
/// how deep they overlap along the shallowest axis.
pub(crate) fn gap(a: Mat4, b: Mat4) -> f32 {
    let half = |m: Mat4| [m.x_axis, m.y_axis, m.z_axis].map(|column| column.truncate() * 0.5);
    let (ha, hb) = (half(a), half(b));
    let between = b.w_axis.truncate() - a.w_axis.truncate();
    let units = |h: [Vec3; 3]| h.map(|v| v.normalize_or_zero());
    let (ua, ub) = (units(ha), units(hb));
    let mut axes: Vec<Vec3> = ua.into_iter().chain(ub).collect();
    for x in ua {
        for y in ub {
            let cross = x.cross(y);
            // Parallel edges give no axis of their own.
            if cross.length_squared() > 1e-6 {
                axes.push(cross.normalize());
            }
        }
    }
    axes.into_iter()
        .filter(|axis| axis.length_squared() > 0.5)
        .map(|axis| {
            let reach = |h: &[Vec3; 3]| h.iter().map(|v| v.dot(axis).abs()).sum::<f32>();
            between.dot(axis).abs() - reach(&ha) - reach(&hb)
        })
        .fold(f32::MIN, f32::max)
}

/// Whether `a` and `b` overlap by more than a hair.
pub(crate) fn overlaps(a: Mat4, b: Mat4) -> bool {
    gap(a, b) < -TOUCH
}

/// Whether `a` and `b` touch or overlap.
pub(crate) fn touches(a: Mat4, b: Mat4) -> bool {
    gap(a, b) <= TOUCH
}

/// A world-aligned box round `model`, for a cheap first pass.
fn aabb(model: Mat4) -> (Vec3, Vec3) {
    let half = (model.x_axis.truncate().abs()
        + model.y_axis.truncate().abs()
        + model.z_axis.truncate().abs())
        * 0.5;
    let centre = model.w_axis.truncate();
    (centre - half, centre + half)
}

/// Whether two world boxes come within `slack` of each other.
fn near((a_min, a_max): (Vec3, Vec3), (b_min, b_max): (Vec3, Vec3), slack: f32) -> bool {
    (a_min - slack).cmple(b_max).all() && (b_min - slack).cmple(a_max).all()
}

/// Every part under Workspace but `skip`, with its box: what a moved part
/// can run into. Terrain's `Size` is a box round the whole map, not
/// something to stop against.
pub(crate) fn obstacles(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    workspace: Ref,
    skip: &[Ref],
) -> Vec<(Ref, Mat4)> {
    pick::parts_of(dom, database, workspace)
        .filter(|part| !skip.contains(part))
        .filter(|&part| dom.get(part).is_some_and(|i| i.class() != "Terrain"))
        .filter_map(|part| Some((part, pick::model_of(dom, part)?)))
        .collect()
}

/// Whether any of `moved` would overlap any of `others`.
pub(crate) fn blocked(moved: &[Mat4], others: &[(Ref, Mat4)]) -> bool {
    moved.iter().any(|&m| {
        let reach = aabb(m);
        others
            .iter()
            .any(|&(_, o)| near(reach, aabb(o), 0.0) && overlaps(m, o))
    })
}

/// How far along a step from `from` to `to` (each part's box before and
/// after, in the same order) the parts can go before they would overlap
/// one of `others`: `1.0` when the whole step is clear, `0.0` when not even
/// a sliver of it is. The step's turn, if it has one, is taken whole; only
/// its travel is cut short. A part the moved ones already sink into at
/// `from` doesn't stop them: a drag can always pull parts apart.
pub(crate) fn clear_fraction(from: &[Mat4], to: &[Mat4], others: &[(Ref, Mat4)]) -> f32 {
    let free: Vec<(Ref, Mat4)> = others
        .iter()
        .copied()
        .filter(|&other| !blocked(from, &[other]))
        .collect();
    let others = free.as_slice();
    let at = |t: f32| -> Vec<Mat4> {
        from.iter()
            .zip(to)
            .map(|(a, b)| {
                let mut m = *b;
                let position = a.w_axis.truncate().lerp(b.w_axis.truncate(), t);
                m.w_axis = position.extend(1.0);
                m
            })
            .collect()
    };
    if !blocked(&at(1.0), others) {
        return 1.0;
    }
    if blocked(&at(0.0), others) {
        return 0.0;
    }
    let (mut clear, mut hit) = (0.0, 1.0);
    for _ in 0..16 {
        let mid = (clear + hit) * 0.5;
        if blocked(&at(mid), others) {
            hit = mid;
        } else {
            clear = mid;
        }
    }
    clear
}

/// Every pair of `parts` whose boxes touch or overlap, each once, in
/// `parts`' order.
pub(crate) fn touching_pairs(dom: &WeakDom, parts: &[Ref]) -> Vec<(Ref, Ref)> {
    let boxes: Vec<(Ref, Mat4)> = parts
        .iter()
        .filter_map(|&p| Some((p, pick::model_of(dom, p)?)))
        .collect();
    let mut pairs = Vec::new();
    for (i, &(a, ma)) in boxes.iter().enumerate() {
        for &(b, mb) in &boxes[i + 1..] {
            if near(aabb(ma), aabb(mb), TOUCH) && touches(ma, mb) {
                pairs.push((a, b));
            }
        }
    }
    pairs
}

/// The parts of `others` that `part` rests against: touching, face to
/// face or within a hair, without sinking into them.
pub(crate) fn resting_on(model: Mat4, others: &[(Ref, Mat4)]) -> Vec<Ref> {
    others
        .iter()
        .filter(|&&(_, o)| near(aabb(model), aabb(o), TOUCH))
        .filter(|&&(_, o)| {
            let gap = gap(model, o);
            gap.abs() <= TOUCH
        })
        .map(|&(r, _)| r)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    fn block(at: Vec3, size: Vec3) -> Mat4 {
        Mat4::from_scale_rotation_translation(size, Quat::IDENTITY, at)
    }

    #[test]
    fn face_to_face_is_a_zero_gap_and_apart_is_positive() {
        let a = block(Vec3::ZERO, Vec3::splat(4.0));
        assert!(gap(a, block(Vec3::new(4.0, 0.0, 0.0), Vec3::splat(4.0))).abs() < 1e-5);
        assert!((gap(a, block(Vec3::new(5.0, 0.0, 0.0), Vec3::splat(4.0))) - 1.0).abs() < 1e-5);
        assert!(touches(
            a,
            block(Vec3::new(4.0, 0.0, 0.0), Vec3::splat(4.0))
        ));
        assert!(!overlaps(
            a,
            block(Vec3::new(4.0, 0.0, 0.0), Vec3::splat(4.0))
        ));
        assert!(overlaps(
            a,
            block(Vec3::new(3.0, 0.5, 0.0), Vec3::splat(4.0))
        ));
    }

    #[test]
    fn a_turned_box_is_measured_on_its_own_axes() {
        let a = block(Vec3::ZERO, Vec3::splat(2.0));
        // A 2-stud cube turned 45° about Y reaches sqrt(2) along X.
        let turned = Mat4::from_scale_rotation_translation(
            Vec3::splat(2.0),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_4),
            Vec3::new(2.5, 0.0, 0.0),
        );
        assert!(!touches(a, turned));
        let closer = Mat4::from_scale_rotation_translation(
            Vec3::splat(2.0),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_4),
            Vec3::new(2.2, 0.0, 0.0),
        );
        assert!(overlaps(a, closer));
    }

    #[test]
    fn a_step_into_a_wall_stops_against_it() {
        let wall = (
            Ref::new(1),
            block(Vec3::new(10.0, 0.0, 0.0), Vec3::new(2.0, 10.0, 10.0)),
        );
        let from = [block(Vec3::ZERO, Vec3::splat(2.0))];
        let to = [block(Vec3::new(10.0, 0.0, 0.0), Vec3::splat(2.0))];
        let t = clear_fraction(&from, &to, &[wall]);
        // Stops with its face on the wall's (x = 9): centre at x = 8.
        assert!((t * 10.0 - 8.0).abs() < 0.02, "{t}");
        let clear = [block(Vec3::new(5.0, 0.0, 0.0), Vec3::splat(2.0))];
        assert_eq!(clear_fraction(&from, &clear, &[wall]), 1.0);
        // Already sunk into the wall: free to move out, or further in.
        let inside = [block(Vec3::new(9.5, 0.0, 0.0), Vec3::splat(2.0))];
        assert_eq!(clear_fraction(&inside, &to, &[wall]), 1.0);
    }
}
