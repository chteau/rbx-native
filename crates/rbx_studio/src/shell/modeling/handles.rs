//! The arrows, rings and sticks a picked shape or face is moved, turned and
//! sized by. Everything here is in the recipe's own numbers; only the lines
//! drawn are in the world's.

use glam::{DMat3, DMat4, DVec3};
use gpui_kit::Rgba;
use rbx_modeler::Axis;
use rbx_viewer::Segment;

use crate::tokens;

pub(super) const AXES: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Grip {
    #[default]
    Move,
    Turn,
    Size,
}

/// One of the three, or for a size, all of them at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    Along(usize),
    All,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Handles {
    pub grip: Grip,
    pub pivot: DVec3,
    /// Its axes, as columns.
    pub axes: DMat3,
    /// How long an arrow is.
    pub reach: f64,
}

/// How far along the line from `from` the point nearest to the ray is.
pub(super) fn slide(from: DVec3, along: DVec3, ray_from: DVec3, way: DVec3) -> Option<f64> {
    let way = way.normalize_or_zero();
    let off = from - ray_from;
    let lean = along.dot(way);
    let apart = 1.0 - lean * lean;
    // Looking straight down the line, no move of the mouse is along it.
    (apart > 1e-4).then(|| (lean * way.dot(off) - along.dot(off)) / apart)
}

/// Where the ray crosses the plane through `at` that faces `out`.
pub(super) fn cross(at: DVec3, out: DVec3, ray_from: DVec3, way: DVec3) -> Option<DVec3> {
    let lean = way.dot(out);
    if lean.abs() < 1e-6 * way.length() {
        return None;
    }
    let t = (at - ray_from).dot(out) / lean;
    (t > 0.0).then(|| ray_from + way * t)
}

fn off_ray(p: DVec3, ray_from: DVec3, way: DVec3) -> f64 {
    let way = way.normalize_or_zero();
    let to = p - ray_from;
    (to - way * to.dot(way)).length()
}

impl Handles {
    fn axis(&self, i: usize) -> DVec3 {
        self.axes.col(i)
    }

    /// The handle the ray is on.
    pub fn grab(&self, ray_from: DVec3, way: DVec3) -> Option<Way> {
        let near = self.reach * 0.09;
        if self.grip == Grip::Size && off_ray(self.pivot, ray_from, way) < near * 1.3 {
            return Some(Way::All);
        }
        let mut best: Option<(f64, usize)> = None;
        for i in 0..3 {
            let off = match self.grip {
                Grip::Turn => {
                    let Some(p) = cross(self.pivot, self.axis(i), ray_from, way) else {
                        continue;
                    };
                    (p.distance(self.pivot) - self.reach).abs()
                }
                Grip::Move | Grip::Size => {
                    let Some(at) = slide(self.pivot, self.axis(i), ray_from, way) else {
                        continue;
                    };
                    let at = at.clamp(self.reach * 0.15, self.reach * 1.08);
                    off_ray(self.pivot + self.axis(i) * at, ray_from, way)
                }
            };
            if off < near && best.is_none_or(|(least, _)| off < least) {
                best = Some((off, i));
            }
        }
        best.map(|(_, i)| Way::Along(i))
    }

    /// Where on handle `on` the ray is: studs along an arrow, degrees round
    /// a ring, and for all sides at once, doublings.
    pub fn read(&self, on: Way, ray_from: DVec3, way: DVec3) -> Option<f64> {
        match (on, self.grip) {
            (Way::Along(i), Grip::Turn) => {
                let axis = self.axis(i);
                let p = cross(self.pivot, axis, ray_from, way)? - self.pivot;
                let (a, b) = (self.axis((i + 1) % 3), self.axis((i + 2) % 3));
                Some(p.dot(b).atan2(p.dot(a)).to_degrees())
            }
            (Way::Along(i), _) => slide(self.pivot, self.axis(i), ray_from, way),
            (Way::All, _) => {
                let p = cross(self.pivot, way.normalize_or_zero(), ray_from, way)? - self.pivot;
                let right = way.cross(DVec3::Y).normalize_or(DVec3::X);
                let up = right.cross(way).normalize_or(DVec3::Y);
                Some(p.dot((right + up).normalize()) / self.reach)
            }
        }
    }

    pub fn lines(&self, frame: DMat4, lit: Option<Way>) -> Vec<Segment> {
        let mut out = Vec::new();
        let colors = [
            tokens::viewport_axis_x(),
            tokens::viewport_axis_y(),
            tokens::viewport_axis_z(),
        ];
        let mut line = |a: DVec3, b: DVec3, color: Rgba, width: f32| {
            out.push(Segment {
                from: frame.transform_point3(a).as_vec3(),
                to: frame.transform_point3(b).as_vec3(),
                color: tokens::linear(color),
                on_top: true,
                width,
            });
        };
        for (i, color) in colors.into_iter().enumerate() {
            let on = lit == Some(Way::Along(i));
            let color = if on { tokens::viewport_hover() } else { color };
            let width = if on { 5.0 } else { 3.0 };
            let (axis, side) = (self.axis(i), self.axis((i + 1) % 3));
            let other = self.axis((i + 2) % 3);
            let tip = self.pivot + axis * self.reach;
            match self.grip {
                Grip::Move => {
                    line(self.pivot, tip, color, width);
                    let back = tip - axis * self.reach * 0.18;
                    let r = self.reach * 0.06;
                    for k in 0..8 {
                        let a = f64::from(k) * std::f64::consts::FRAC_PI_4;
                        line(
                            back + (side * a.cos() + other * a.sin()) * r,
                            tip,
                            color,
                            width,
                        );
                    }
                }
                Grip::Size => {
                    line(self.pivot, tip, color, width);
                    line(tip, tip, color, width * 4.5);
                }
                Grip::Turn => {
                    let at = |k: u32| {
                        let a = f64::from(k) / 48.0 * std::f64::consts::TAU;
                        self.pivot + (side * a.cos() + other * a.sin()) * self.reach
                    };
                    (0..48).for_each(|k| line(at(k), at(k + 1), color, width));
                }
            }
        }
        if self.grip == Grip::Size {
            let all = match lit == Some(Way::All) {
                true => tokens::viewport_hover(),
                false => tokens::viewport_selection(),
            };
            line(self.pivot, self.pivot, all, 16.0);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handles(grip: Grip) -> Handles {
        Handles {
            grip,
            pivot: DVec3::new(1.0, 0.0, 0.0),
            axes: DMat3::IDENTITY,
            reach: 2.0,
        }
    }

    #[test]
    fn a_face_follows_the_mouse_along_the_way_it_looks() {
        // From the front, the cursor two studs above where it was grabbed.
        let by = slide(
            DVec3::ZERO,
            DVec3::Y,
            DVec3::new(0.0, 2.0, -10.0),
            DVec3::Z * 3.0,
        );
        assert!((by.unwrap() - 2.0).abs() < 1e-9);
        // From an angle the same.
        let from = DVec3::new(0.0, 9.0, -7.0);
        let by = slide(
            DVec3::ZERO,
            DVec3::Y,
            from,
            DVec3::new(0.0, 2.0, 0.0) - from,
        );
        assert!((by.unwrap() - 2.0).abs() < 1e-9);
        assert!(slide(DVec3::ZERO, DVec3::Y, DVec3::Y * 9.0, -DVec3::Y).is_none());
    }

    #[test]
    fn an_arrow_is_grabbed_and_read_along_its_axis() {
        let handles = handles(Grip::Move);
        let from = DVec3::new(2.5, 0.05, -10.0);
        assert_eq!(handles.grab(from, DVec3::Z), Some(Way::Along(0)));
        let at = handles.read(Way::Along(0), from, DVec3::Z).unwrap();
        assert!((at - 1.5).abs() < 1e-9);
        assert_eq!(handles.grab(DVec3::new(2.5, 1.0, -10.0), DVec3::Z), None);
    }

    #[test]
    fn a_ring_reads_degrees_about_its_axis() {
        let handles = handles(Grip::Turn);
        // From above, on the ring about Y, a quarter round from the start.
        let read = |p: DVec3| {
            let from = p + DVec3::Y * 10.0;
            assert_eq!(handles.grab(from, -DVec3::Y), Some(Way::Along(1)));
            handles.read(Way::Along(1), from, -DVec3::Y).unwrap()
        };
        let start = read(DVec3::new(1.0, 0.0, 2.0));
        let end = read(DVec3::new(3.0, 0.0, 0.0));
        assert!((end - start - 90.0).abs() < 1e-9, "{start} {end}");
    }

    #[test]
    fn the_middle_sizes_every_side() {
        let handles = handles(Grip::Size);
        let front = DVec3::new(1.0, 0.0, -10.0);
        assert_eq!(handles.grab(front, DVec3::Z), Some(Way::All));
        let up = front + DVec3::Y;
        assert!(handles.read(Way::All, up, DVec3::Z).unwrap() > 0.2);
        assert!(handles.read(Way::All, front - DVec3::Y, DVec3::Z).unwrap() < -0.2);
    }
}
