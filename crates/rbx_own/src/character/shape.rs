//! The shapes our character is made of, as mesh files written on the spot:
//! its R15 limbs and a head.
//!
//! Standing, an R15 limb is a plain block. Where two of its sections meet,
//! each ends in a round about the joint, hidden inside the other, so a knee
//! bends without a gap or a corner sticking out.

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::fmt::Write;

use glam::{Vec2, Vec3};

use super::rig::{self, Part};

const FOLDER: &str = "character/";

/// Where the limbs that show their joints are, in [`FOLDER`].
const JOINTED: &str = "jointed/";

/// The mesh of an R15 `part`, the same on the left and on the right.
pub(super) fn uri(part: &str, jointed: bool) -> String {
    format!(
        "rbxasset://{}{FOLDER}{}{}.mesh",
        crate::OWN_PREFIX,
        if jointed { JOINTED } else { "" },
        kind(part)
    )
}

fn kind(part: &str) -> &str {
    let one = part.strip_prefix("Left").or(part.strip_prefix("Right"));
    one.unwrap_or(part)
}

/// The file at `path`, given from [`crate::OWN_PREFIX`] on. Case-blind, as
/// `rbxasset://` paths are.
pub(crate) fn file(path: &str) -> Option<Vec<u8>> {
    let name = path.strip_prefix(FOLDER)?.strip_suffix(".mesh")?;
    let (name, jointed) = match name.strip_prefix(JOINTED) {
        Some(name) => (name, true),
        None => (name, false),
    };
    let known = |part: &&Part| kind(part.name).eq_ignore_ascii_case(name);
    let part = rig::R15.iter().find(known)?;
    if jointed {
        jointed_limb(part)
    } else {
        limb(part)
    }
}

#[derive(Clone, Copy)]
struct Corner {
    at: Vec3,
    normal: Vec3,
    uv: Vec2,
}

/// The oldest of the mesh formats, which is text.
fn written(faces: &[[Corner; 3]]) -> Vec<u8> {
    let mut text = format!("version 1.01\n{}\n", faces.len());
    for Corner { at, normal, uv } in faces.iter().flatten() {
        // Its pictures are upside down.
        let _ = write!(
            text,
            "[{},{},{}][{},{},{}][{},{},0]",
            at.x,
            at.y,
            at.z,
            normal.x,
            normal.y,
            normal.z,
            uv.x,
            1. - uv.y
        );
    }
    text.into_bytes()
}

/// How a section ends: with its own flat side, or round about a joint at
/// this height, and no further than that one if there is one.
enum End {
    Flat,
    Round(f32, Option<f32>),
}

/// Bottom and top of a section.
fn ends(part: &str) -> Option<[End; 2]> {
    use End::*;
    let about = |joint: rig::V3| Round(joint[1], None);
    let hip = rig::HIP[1];
    Some(match part {
        // Not out at the bottom of the hips, nor over a leg's own top.
        "UpperTorso" => [Round(rig::WAIST[1], Some(hip)), Flat],
        "LowerTorso" => [Flat, about(rig::WAIST)],
        "UpperArm" => [about(rig::ELBOW), Flat],
        "LowerArm" => [Flat, about(rig::ELBOW)],
        "Hand" => [Flat, about(rig::WRIST)],
        "UpperLeg" => [about(rig::KNEE), Round(hip, Some(hip + 0.1875))],
        "LowerLeg" => [Flat, about(rig::KNEE)],
        "Foot" => [Flat, about(rig::ANKLE)],
        _ => return None,
    })
}

/// How many flat sides a quarter of a round has.
const ROUND: usize = 8;

fn limb(part: &Part) -> Option<Vec<u8>> {
    let [low, high] = ends(kind(part.name))?;
    let [wide, tall, deep] = part.size.map(|size| size * 0.5);
    // Its outline from the side, as (depth, height, which way it faces),
    // from the front over the top and back below.
    let mut outline: Vec<(f32, f32, Option<f32>)> = Vec::new();
    let mut end = |end: End, up: f32| match end {
        End::Flat => outline.extend([(-deep * up, tall * up, None), (deep * up, tall * up, None)]),
        End::Round(joint, last) => {
            let middle = joint - part.at[1];
            // From lying forward (0) to lying back (half a turn).
            let cut = last.map_or(FRAC_PI_2, |last| {
                ((last - joint) * up / deep).clamp(-1., 1.).asin()
            });
            let mut arc = |from: f32, to: f32| {
                for i in 0..=ROUND {
                    let turn = from + (to - from) * i as f32 / ROUND as f32;
                    let depth = -deep * turn.cos() * up;
                    let height = middle + deep * turn.sin() * up;
                    outline.push((depth, height, Some(turn)));
                }
            };
            arc(0., cut);
            arc(PI - cut, PI);
        }
    };
    end(high, 1.);
    end(low, -1.);
    Some(written(&extruded(&outline, wide)))
}

/// How deep the line around a joint is cut.
const GROOVE: f32 = 0.05;

/// A section that shows where it bends: a block that slants in all around
/// where it meets another, and the round of [`limb`], as much thinner, to
/// turn on.
fn jointed_limb(part: &Part) -> Option<Vec<u8>> {
    let ends = ends(kind(part.name))?;
    let [wide, tall, deep] = part.size.map(|size| size * 0.5);
    let mut faces = Vec::new();
    // Rings of the block from the bottom up: how high, how far in.
    let mut rings = Vec::new();
    for (end, up) in ends.iter().zip([-1f32, 1.]) {
        match end {
            End::Flat => rings.push((tall * up, 0.)),
            End::Round(joint, _) => {
                let at = joint - part.at[1];
                rings.extend([(at, GROOVE), (at - GROOVE * up, 0.)]);
            }
        }
    }
    rings.sort_by(|a, b| a.0.total_cmp(&b.0));
    let corners = |(high, inside): (f32, f32)| {
        let (x, z) = (wide - inside, deep - inside);
        [(-x, -z), (x, -z), (x, z), (-x, z)].map(|(x, z)| Vec3::new(x, high, z))
    };
    for pair in rings.windows(2) {
        let (low, high) = (corners(pair[0]), corners(pair[1]));
        for i in 0..4 {
            let next = (i + 1) % 4;
            let out = low[i] + low[next];
            flat(
                &mut faces,
                [low[i], low[next], high[next], high[i]],
                out.with_y(0.),
            );
        }
    }
    for (end, up) in ends.iter().zip([-1f32, 1.]) {
        match *end {
            End::Flat => flat(&mut faces, corners((tall * up, 0.)), Vec3::Y * up),
            End::Round(joint, last) => {
                let to = last.map(|last| (last - joint) * up);
                let across = [wide - GROOVE, deep - GROOVE];
                pin(&mut faces, joint - part.at[1], up, to, across);
            }
        }
    }
    Some(written(&faces))
}

/// A flat side with four corners, facing `out`.
fn flat(faces: &mut Vec<[Corner; 3]>, corners: [Vec3; 4], out: Vec3) {
    let across = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    let normal = across.normalize() * across.dot(out).signum();
    let mut all = corners.map(|at| Corner {
        at,
        normal,
        uv: Vec2::splat(0.5),
    });
    if across.dot(out) < 0. {
        all.reverse();
    }
    let [a, b, c, d] = all;
    faces.extend([[a, b, c], [a, c, d]]);
}

/// Half a drum on its side, sticking out `up` or down from the joint at
/// `middle`, no further than `to`. Open where the block closes it.
fn pin(
    faces: &mut Vec<[Corner; 3]>,
    middle: f32,
    up: f32,
    to: Option<f32>,
    [wide, deep]: [f32; 2],
) {
    let cut = to.map_or(FRAC_PI_2, |to| (to / deep).clamp(-1., 1.).asin());
    let step = |i: usize| cut * i as f32 / ROUND as f32;
    let turns = (0..=ROUND).map(step);
    let turns: Vec<f32> = turns
        .chain((0..=ROUND).rev().map(|i| PI - step(i)))
        .collect();
    let at = |x: f32, turn: f32| Vec3::new(x, middle + deep * turn.sin() * up, -deep * turn.cos());
    let corner = |at: Vec3, normal: Vec3| Corner {
        at,
        normal,
        uv: Vec2::splat(0.5),
    };
    let mut face = |a: Corner, b: Corner, c: Corner| {
        let across = (b.at - a.at).cross(c.at - a.at);
        if across.length() < 1e-6 {
            return;
        }
        let out = across.dot(a.normal + b.normal + c.normal) > 0.;
        faces.push(if out { [a, b, c] } else { [a, c, b] });
    };
    for pair in turns.windows(2) {
        // Between the two rounds of one that is cut off it is flat.
        let level = pair[0] < FRAC_PI_2 && pair[1] > FRAC_PI_2;
        let facing = |turn: f32| match level {
            true => Vec3::Y * up,
            false => Vec3::new(0., turn.sin() * up, -turn.cos()),
        };
        let point = |x: f32, turn: f32| corner(at(x, turn), facing(turn));
        let [a, b] = [point(-wide, pair[0]), point(-wide, pair[1])];
        let [d, c] = [point(wide, pair[0]), point(wide, pair[1])];
        face(a, b, c);
        face(a, c, d);
        for side in [-1f32, 1.] {
            let point = |turn: f32| corner(at(wide * side, turn), Vec3::X * side);
            face(point(turns[0]), point(pair[0]), point(pair[1]));
        }
    }
}

/// The solid whose outline from the side that is, `wide` to either side.
/// It has no hollows, and goes from the front over the top to the back.
fn extruded(outline: &[(f32, f32, Option<f32>)], wide: f32) -> Vec<[Corner; 3]> {
    let mut faces = Vec::new();
    let next = |i: usize| outline[(i + 1) % outline.len()];
    let place = |x: f32, (depth, height, _): (f32, f32, Option<f32>)| Vec3::new(x, height, depth);
    let uv = Vec2::splat(0.5);
    for (i, &here) in outline.iter().enumerate() {
        let there = next(i);
        let along = place(0., there) - place(0., here);
        if along.length() < 1e-5 {
            continue;
        }
        // Rounds are smooth: their corners face away from the joint.
        let flat = along.cross(Vec3::X).normalize();
        let facing = |(_, _, turn): (f32, f32, Option<f32>)| match (here.2, there.2, turn) {
            (Some(a), Some(b), Some(turn)) if a != b && (a - b).abs() < 0.5 => {
                let up = if flat.y >= 0. { 1. } else { -1. };
                Vec3::new(0., turn.sin() * up, -turn.cos() * up)
            }
            _ => flat,
        };
        let corner = |x: f32, point| Corner {
            at: place(x, point),
            normal: facing(point),
            uv,
        };
        let [a, b] = [corner(-wide, here), corner(-wide, there)];
        let [d, c] = [corner(wide, here), corner(wide, there)];
        faces.extend([[a, b, c], [a, c, d]]);
        for side in [-1f32, 1.] {
            let point = |point| Corner {
                at: place(wide * side, point),
                normal: Vec3::X * side,
                uv,
            };
            let (first, here, there) = (point(outline[0]), point(here), point(there));
            let across = (here.at - first.at).cross(there.at - first.at);
            if across.length() < 1e-6 {
                continue;
            }
            faces.push(match across.x * side > 0. {
                true => [first, here, there],
                false => [first, there, here],
            });
        }
    }
    faces
}

/// Width and height of a head, in the space of the engine's own.
const HEAD: f32 = 1.2;
/// How round its rims are, the top one and the bottom one. An R6 head sits a
/// little inside the torso, which is not as deep as the head is wide: the
/// bottom has to be in by then.
const RIMS: [f32; 2] = [0.2, 0.36];
const AROUND: usize = 32;
const RIM_STEPS: usize = 6;

/// A head: a drum with its rims rounded off. A picture on it wraps around
/// the side, its middle in front.
pub(crate) fn head() -> Vec<u8> {
    // From the middle of the lid down to that of the bottom: how far out,
    // how high, and which way the surface faces.
    let half = HEAD * 0.5;
    let mut outline = vec![(0., half, FRAC_PI_2)];
    let [top, bottom] = RIMS;
    for (rim, middle, from) in [(top, half - top, FRAC_PI_2), (bottom, bottom - half, 0.)] {
        for i in 0..=RIM_STEPS {
            let tilt = from - FRAC_PI_2 * i as f32 / RIM_STEPS as f32;
            let out = half - rim + rim * tilt.cos();
            outline.push((out, middle + rim * tilt.sin(), tilt));
        }
    }
    outline.push((0., -half, -FRAC_PI_2));
    let corner = |(out, high, tilt): (f32, f32, f32), i: usize| {
        let part = i as f32 / AROUND as f32;
        // The seam is behind.
        let turn = part * TAU;
        let way = Vec3::new(-turn.sin(), 0., turn.cos());
        Corner {
            at: way * out + Vec3::Y * high,
            normal: way * tilt.cos() + Vec3::Y * tilt.sin(),
            uv: Vec2::new(part, 0.5 - high / HEAD),
        }
    };
    let mut faces = Vec::new();
    for pair in outline.windows(2) {
        for i in 0..AROUND {
            let [a, b] = [corner(pair[0], i), corner(pair[0], i + 1)];
            let [d, c] = [corner(pair[1], i), corner(pair[1], i + 1)];
            if pair[1].0 > 0. {
                faces.push([a, c, d]);
            }
            if pair[0].0 > 0. {
                faces.push([a, b, c]);
            }
        }
    }
    written(&faces)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The box around `bytes`, whose triangles all have to face out of it.
    fn bounds(bytes: &[u8]) -> (Vec3, Vec3) {
        let mesh = rbx_mesh::parse(bytes).unwrap();
        assert!(mesh
            .vertices
            .iter()
            .all(|v| v.position.iter().all(|x| x.is_finite())));
        let points = || mesh.vertices.iter().map(|v| Vec3::from(v.position));
        let low = points().fold(Vec3::MAX, Vec3::min);
        let high = points().fold(Vec3::MIN, Vec3::max);
        let middle = (low + high) * 0.5;
        for face in mesh.indices.as_chunks::<3>().0 {
            let corners = face.map(|i| &mesh.vertices[i as usize]);
            let [a, b, c] = corners.map(|v| Vec3::from(v.position));
            let facing = (b - a).cross(c - a);
            assert!(facing.length() > 1e-7);
            assert!(
                facing.dot((a + b + c) / 3. - middle) > 0.,
                "{a} {b} {c} faces in"
            );
            for corner in corners {
                let normal = Vec3::from(corner.normal);
                assert!((normal.length() - 1.).abs() < 1e-3);
                assert!(facing.normalize().dot(normal) > 0.9, "{normal} at {a}");
            }
        }
        (low, high)
    }

    #[test]
    fn a_head_is_as_wide_as_it_is_high() {
        let (low, high) = bounds(&head());
        assert!((high - low - Vec3::splat(HEAD)).abs().max_element() < 1e-3);
    }

    #[test]
    fn limbs_are_as_wide_as_their_part_and_never_shorter() {
        for part in &rig::R15 {
            for made in [limb(part), jointed_limb(part)] {
                let Some(bytes) = made else {
                    assert!(["HumanoidRootPart", "Head"].contains(&part.name));
                    continue;
                };
                let (low, high) = bounds(&bytes);
                let half = Vec3::from(part.size) * 0.5;
                assert!((high.x - half.x).abs() < 1e-3 && (low.x + half.x).abs() < 1e-3);
                assert!((high.z - half.z).abs() < 1e-3 && (low.z + half.z).abs() < 1e-3);
                assert!(
                    high.y > half.y - 1e-3 && low.y < 1e-3 - half.y,
                    "{}",
                    part.name
                );
            }
        }
    }
}
