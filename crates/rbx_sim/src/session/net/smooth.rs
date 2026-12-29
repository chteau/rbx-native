//! Between two beats: a guest shows the others a little in the past, so
//! there is nearly always a next pose to glide towards, however unevenly the
//! datagrams come.

use std::collections::VecDeque;

use rbx_dom::{CFrameData, Ref, Vector3Data};
use rustc_hash::FxHashMap;

use crate::sim::Placed;

/// Frames in the past parts are shown.
const BEHIND: f64 = 6.0;
/// Off by more than this, the clock jumps rather than catching up.
const LOST: f64 = 30.0;
/// The share of its error the clock takes back a frame, and at most.
const SLEW: f64 = 0.1;
const MOST_SLEW: f64 = 0.1;
/// Poses kept per part.
const KEPT: usize = 32;
/// Frames a part that lay still takes to its first new pose.
const START: f64 = 3.0;
/// Studs a part may go between two poses before it was put there, unless
/// its speed says it flew.
const HOP: f64 = 8.0;

/// The server's frame as the guest reckons it.
#[derive(Default)]
pub(super) struct Clock {
    now: f64,
    newest: u64,
}

impl Clock {
    pub(super) fn heard(&mut self, frame: u64) {
        self.newest = self.newest.max(frame);
    }

    /// One of the guest's own frames passes.
    pub(super) fn tick(&mut self) {
        self.now += 1.0;
        let off = self.newest as f64 - self.now;
        self.now += if off.abs() > LOST {
            off
        } else {
            (off * SLEW).clamp(-MOST_SLEW, MOST_SLEW)
        };
    }

    pub(super) fn frame(&self) -> u64 {
        self.now.max(0.0).round() as u64
    }

    pub(super) fn newest(&self) -> u64 {
        self.newest
    }
}

struct Path {
    /// Where it was last put, and when that was.
    from: (f64, Placed),
    next: VecDeque<(u64, Placed)>,
}

#[derive(Default)]
pub(super) struct Smooth(FxHashMap<Ref, Path>);

impl Smooth {
    /// `placed`, as the server had it on `frame`.
    pub(super) fn add(&mut self, frame: u64, placed: Placed) {
        let path = self.0.entry(placed.part).or_insert_with(|| Path {
            from: (frame as f64, placed),
            next: VecDeque::new(),
        });
        if path.next.is_empty() && frame as f64 > path.from.0 {
            path.from.0 = path.from.0.max(frame as f64 - START);
        } else if (frame as f64) < path.from.0 {
            return;
        }
        // Mostly the newest; a late one goes where it belongs.
        let at = path.next.partition_point(|(f, _)| *f < frame);
        match path.next.get_mut(at) {
            // Settled where it was, or a datagram twice.
            Some(same) if same.0 == frame => same.1 = placed,
            _ => path.next.insert(at, (frame, placed)),
        }
        if path.next.len() > KEPT {
            path.next.pop_front();
        }
    }

    /// The parts to put somewhere this frame.
    pub(super) fn play(&mut self, clock: &Clock) -> Vec<Placed> {
        let now = clock.now - BEHIND;
        let mut out = Vec::new();
        for path in self.0.values_mut() {
            let mut reached = false;
            while path.next.front().is_some_and(|(f, _)| *f as f64 <= now) {
                if let Some((frame, placed)) = path.next.pop_front() {
                    path.from = (frame as f64, placed);
                    reached = true;
                }
            }
            let Some((frame, to)) = path.next.front() else {
                if reached {
                    out.push(path.from.1);
                }
                continue;
            };
            let (since, from) = &path.from;
            let span = *frame as f64 - since;
            let along = (now - since) / span.max(1.0);
            if along > 0.0 && glides(from, to, span) {
                out.push(between(from, to, along.min(1.0)));
            } else if reached {
                out.push(*from);
            }
        }
        out.sort_unstable_by_key(|p| p.part);
        out
    }

    /// The part was put somewhere by a script, or is the guest's own now.
    pub(super) fn forget(&mut self, part: Ref) {
        self.0.remove(&part);
    }
}

fn length(v: [f64; 3]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

fn array(v: Vector3Data) -> [f64; 3] {
    [v.x, v.y, v.z].map(f64::from)
}

fn glides(from: &Placed, to: &Placed, span: f64) -> bool {
    let (a, b) = (array(from.cframe.position), array(to.cframe.position));
    let went = length([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
    let speed = length(array(from.linear)).max(length(array(to.linear)));
    went <= HOP + 2.0 * speed * span / crate::FRAME_HZ
}

/// `from` to `to`, `t` of the way. The turn is the two matrices mixed and
/// squared up again: as good as a slerp over a few frames.
fn between(from: &Placed, to: &Placed, t: f64) -> Placed {
    let t32 = t as f32;
    let mix = |a: f32, b: f32| a + (b - a) * t32;
    let mix3 = |a: Vector3Data, b: Vector3Data| Vector3Data {
        x: mix(a.x, b.x),
        y: mix(a.y, b.y),
        z: mix(a.z, b.z),
    };
    let (a, b) = (from.cframe.rotation, to.cframe.rotation);
    let mut mixed = [0.0f32; 9];
    for (i, m) in mixed.iter_mut().enumerate() {
        *m = mix(a[i], b[i]);
    }
    Placed {
        part: to.part,
        cframe: CFrameData {
            position: mix3(from.cframe.position, to.cframe.position),
            rotation: squared(mixed).unwrap_or(b),
        },
        linear: to.linear,
        angular: to.angular,
    }
}

/// The turn nearest `m` (rows); `None` when the two mixed were opposite.
fn squared(m: [f32; 9]) -> Option<[f32; 9]> {
    let row = |i: usize| [m[i], m[i + 1], m[i + 2]].map(f64::from);
    let unit = |v: [f64; 3]| {
        let l = length(v);
        (l > 0.1).then(|| v.map(|x| x / l))
    };
    let x = unit(row(0))?;
    let y = row(3);
    let on = x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
    let y = unit([y[0] - on * x[0], y[1] - on * x[1], y[2] - on * x[2]])?;
    let z = [
        x[1] * y[2] - x[2] * y[1],
        x[2] * y[0] - x[0] * y[2],
        x[0] * y[1] - x[1] * y[0],
    ];
    let mut out = [0.0; 9];
    for (i, v) in x.iter().chain(&y).chain(&z).enumerate() {
        out[i] = *v as f32;
    }
    Some(out)
}
