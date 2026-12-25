//! The model in the 3D view: alone on a floor grid, its edges drawn, the
//! faces picked and the one under the cursor filled in.

use std::collections::{BTreeSet, HashSet};

use glam::{DMat4, DVec3, Vec3};
use gpui_kit::Context;
use rbx_modeler::{Corners, Mesh};
use rbx_viewer::pick::Ray;
use rbx_viewer::{Fill, Segment};

use super::handles::{Handles, Way};
use super::{Pick, Shell};
use crate::modeling as keep;
use crate::tokens;

/// Past this many edges the lines would hide the model, and are left out.
const MOST_EDGES: usize = 6000;
/// How far a fill stands off its face, of the model's size, so the two
/// don't fight.
const LIFT: f64 = 0.002;

/// What the 3D view was last sent.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Lit {
    faces: BTreeSet<usize>,
    hover: Option<usize>,
    frame: DMat4,
    handles: Option<Handles>,
    /// The bone whose settings show, drawn in another colour.
    bone: Option<usize>,
    over: Option<Way>,
    /// The points shown, the one under the cursor and the one picked.
    points: Vec<[f64; 3]>,
    dot: [Option<usize>; 2],
}

fn alpha(mut color: [f32; 4], a: f32) -> [f32; 4] {
    color[3] = a;
    color
}

pub(super) fn edges(mesh: &Mesh, frame: DMat4) -> Vec<Segment> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let color = alpha(tokens::linear(tokens::viewport_hover()), 0.35);
    for face in &mesh.faces {
        for (i, &a) in face.ring.iter().enumerate() {
            let b = face.ring[(i + 1) % face.ring.len()];
            if !seen.insert((a.min(b), a.max(b))) {
                continue;
            }
            if out.len() == MOST_EDGES {
                return Vec::new();
            }
            let at = |p: u32| frame.transform_point3(mesh.points[p as usize]).as_vec3();
            out.push(Segment {
                from: at(a),
                to: at(b),
                color,
                on_top: false,
                width: 1.0,
            });
        }
    }
    out
}

pub(super) fn fills(
    mesh: &Mesh,
    corners: &Corners,
    frame: DMat4,
    faces: &BTreeSet<usize>,
    hover: Option<usize>,
    strength: f32,
) -> Vec<Fill> {
    let picked = alpha(tokens::linear(tokens::viewport_selection()), strength);
    let under = alpha(tokens::linear(tokens::viewport_hover()), 0.25);
    let lift = DVec3::from(corners.size).length() * LIFT;
    corners
        .triangles
        .iter()
        .zip(&corners.faces)
        .filter_map(|(triangle, &face)| {
            let face = face as usize;
            let color = match (faces.contains(&face), hover == Some(face)) {
                (true, _) => picked,
                (_, true) => under,
                _ => return None,
            };
            let off = mesh.normal(face) * lift;
            let [a, b, c] = triangle.map(|p| {
                frame
                    .transform_point3(mesh.points[p as usize] + off)
                    .as_vec3()
            });
            Some(Fill {
                corners: [a, b, c, c],
                color,
            })
        })
        .collect()
}

/// The face `ray` meets first and where, in the recipe's own numbers.
pub(super) fn face_at(
    mesh: &Mesh,
    corners: &Corners,
    frame: DMat4,
    ray: Ray,
) -> Option<(usize, DVec3)> {
    let back = frame.inverse();
    let from = back.transform_point3(ray.origin.as_dvec3());
    let way = back.transform_vector3(ray.direction.as_dvec3());
    let mut best: Option<(f64, usize)> = None;
    for (triangle, &face) in corners.triangles.iter().zip(&corners.faces) {
        let [a, b, c] = triangle.map(|p| mesh.points[p as usize]);
        let Some(t) = meet(from, way, a, b, c) else {
            continue;
        };
        if best.is_none_or(|(nearest, _)| t < nearest) {
            best = Some((t, face as usize));
        }
    }
    best.map(|(t, face)| (face, from + way * t))
}

/// Where a ray goes in through a triangle's front, as a multiple of `way`.
fn meet(from: DVec3, way: DVec3, a: DVec3, b: DVec3, c: DVec3) -> Option<f64> {
    let (ab, ac) = (b - a, c - a);
    let p = way.cross(ac);
    let det = ab.dot(p);
    if det <= 1e-12 {
        return None;
    }
    let s = from - a;
    let u = s.dot(p) / det;
    let q = s.cross(ab);
    let v = way.dot(q) / det;
    let t = ac.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0).then_some(t)
}

/// Handles of a size that changes in steps, so a camera gliding past does
/// not have them drawn again for nothing.
fn steady(mut handles: Handles) -> Handles {
    handles.reach = (handles.reach.max(1e-6).ln() * 24.0).round();
    handles.reach = (handles.reach / 24.0).exp();
    handles
}

/// The points of a step, a dot each.
fn dots(points: &[[f64; 3]], [over, picked]: [Option<usize>; 2], frame: DMat4) -> Vec<Segment> {
    let dot = |(i, p): (usize, &[f64; 3])| {
        let at = frame.transform_point3(DVec3::from(*p)).as_vec3();
        let color = match (over == Some(i), picked == Some(i)) {
            (true, _) => tokens::viewport_hover(),
            (_, true) => tokens::viewport_joint_selected(),
            _ => tokens::viewport_joint(),
        };
        Segment {
            from: at,
            to: at,
            color: tokens::linear(color),
            on_top: true,
            width: if picked == Some(i) { 15.0 } else { 11.0 },
        }
    };
    points.iter().enumerate().map(dot).collect()
}

impl Shell {
    /// From the shown model's own numbers to the world.
    pub(super) fn model_frame(&self) -> Option<DMat4> {
        let middle = self.modeling.model.corners.middle;
        keep::frame(&self.dom, &self.database, self.modeling.target?, middle)
    }

    /// Tells the 3D view what changed since it was last told.
    pub(super) fn stage_model(&mut self, cx: &mut Context<Self>) {
        let (Some(target), Some(frame)) = (self.modeling.target, self.model_frame()) else {
            self.unstage_model(cx);
            return;
        };
        if self.modeling.staged != Some(target) {
            self.modeling.staged = Some(target);
            self.modeling.lit = None;
            let alone = !self.modeling.around;
            self.viewport.update(cx, |view, _| {
                view.set_isolation(alone.then(|| vec![target]));
            });
            self.look_at_model(cx);
        }
        let points = self.modeling.shown_points();
        let now = Lit {
            faces: self.modeling.faces.clone(),
            hover: self.modeling.hover,
            frame,
            handles: self.model_handles().map(steady),
            bone: self.modeling.shown_bone(),
            over: self.modeling.over,
            points: points.map_or(Vec::new(), |(_, points)| points),
            dot: [self.modeling.dot, self.modeling.point],
        };
        if self.modeling.lit.as_ref() == Some(&now) {
            return;
        }
        let (mesh, corners) = (&self.modeling.model.mesh, &self.modeling.model.corners);
        let mut lines = edges(mesh, frame);
        if let Some(handles) = &now.handles {
            lines.extend(handles.lines(frame, now.over));
        }
        lines.extend(self.modeling.skeleton(frame));
        lines.extend(dots(&now.points, now.dot, frame));
        // A whole shape is tinted, a face picked to be worked on is lit.
        let strength = match self.modeling.pick {
            Pick::Faces => 0.45,
            _ => 0.14,
        };
        let fills = fills(mesh, corners, frame, &now.faces, now.hover, strength);
        let (low, middle) = floor(mesh, frame);
        let grid = crate::shell::animation::stage_grid(middle, low);
        self.modeling.lit = Some(now);
        self.viewport.update(cx, |view, _| {
            view.set_model_lines(lines, fills);
            view.set_stage_grid(grid);
        });
    }

    pub(super) fn unstage_model(&mut self, cx: &mut Context<Self>) {
        if self.modeling.staged.take().is_some() {
            self.viewport.update(cx, |view, _| {
                view.set_isolation(None);
                view.set_stage_grid(Vec::new());
                view.set_model_lines(Vec::new(), Vec::new());
            });
        }
    }

    /// Points the camera at the whole model from its front and above.
    pub(super) fn look_at_model(&mut self, cx: &mut Context<Self>) {
        let Some(frame) = self.model_frame() else {
            return;
        };
        let corners = &self.modeling.model.corners;
        let centre = frame
            .transform_point3(DVec3::from(corners.middle))
            .as_vec3();
        let across = frame.transform_vector3(DVec3::from(corners.size)).length() as f32;
        let from = Vec3::new(-0.6, 0.45, -1.0).normalize();
        let eye = centre + from * (across * 0.85).max(2.0);
        // Known before a frame is drawn from there.
        self.modeling.eye = eye.as_dvec3();
        let view = self.viewport.read(cx);
        view.look_at(eye.to_array(), centre.to_array());
    }
}

/// The height of the model's lowest point and its middle.
fn floor(mesh: &Mesh, frame: DMat4) -> (f32, Vec3) {
    let mut low = DVec3::INFINITY;
    let mut high = DVec3::NEG_INFINITY;
    for &p in &mesh.points {
        let p = frame.transform_point3(p);
        low = low.min(p);
        high = high.max(p);
    }
    (low.y as f32, ((low + high) / 2.0).as_vec3())
}
