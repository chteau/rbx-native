//! Soft shadows baked into the colours: a corner tucked under another part
//! is darker than one out in the open. A low-poly model has no texture to
//! tell its overlapping pieces apart, and this does it without one.

use std::collections::HashMap;
use std::f64::consts::TAU;

use glam::DVec3;

use crate::corners::Corners;

/// Rays cast from each corner. Fewer shows as blotches.
const RAYS: usize = 40;
/// How far off a corner something still shadows it, of the model's size.
const REACH: f64 = 0.16;
/// How far a ray starts in from its corner, towards the triangle's middle:
/// from the very edge it would run along the neighbour's face.
const IN: f64 = 0.12;
/// Triangles turned less apart than this are one side, and shaded as one.
const SAME: f64 = 0.95;
/// Triangles in one leaf of the tree.
const LEAF: usize = 4;

struct Node {
    low: DVec3,
    high: DVec3,
    /// The triangles of a leaf, or of an inner node, where its second child
    /// is; the first is the next node.
    from: usize,
    count: usize,
}

struct Tree {
    nodes: Vec<Node>,
    triangles: Vec<[DVec3; 3]>,
}

impl Tree {
    fn new(mut triangles: Vec<[DVec3; 3]>) -> Tree {
        let mut nodes = Vec::new();
        let count = triangles.len();
        split(&mut nodes, &mut triangles, 0, count);
        Tree { nodes, triangles }
    }

    /// The nearest thing a ray meets within `far`, either side of it.
    fn nearest(&self, from: DVec3, way: DVec3, mut far: f64) -> Option<f64> {
        let one_over = way.recip();
        let mut found = None;
        let mut stack = [0usize; 64];
        let mut left = 1;
        while left > 0 {
            left -= 1;
            let at = stack[left];
            let node = &self.nodes[at];
            let (a, b) = ((node.low - from) * one_over, (node.high - from) * one_over);
            let (near, end) = (a.min(b).max_element(), a.max(b).min_element());
            if near > end || end < 0.0 || near > far {
                continue;
            }
            if node.count == 0 {
                stack[left] = node.from;
                stack[left + 1] = at + 1;
                left += 2;
                continue;
            }
            for triangle in &self.triangles[node.from..node.from + node.count] {
                if let Some(t) = meet(from, way, triangle).filter(|t| *t < far) {
                    far = t;
                    found = Some(t);
                }
            }
        }
        found
    }
}

fn split(nodes: &mut Vec<Node>, triangles: &mut [[DVec3; 3]], from: usize, count: usize) {
    let own = &mut triangles[from..from + count];
    let (low, high) = own
        .iter()
        .flatten()
        .fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
    let at = nodes.len();
    let leaf = count <= LEAF;
    nodes.push(Node {
        low,
        high,
        from,
        count: if leaf { count } else { 0 },
    });
    if leaf {
        return;
    }
    let axis = (0..3)
        .max_by(|&a, &b| (high - low)[a].total_cmp(&(high - low)[b]))
        .unwrap_or(0);
    let middle = |t: &[DVec3; 3]| t[0][axis] + t[1][axis] + t[2][axis];
    let half = count / 2;
    own.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
    split(nodes, triangles, from, half);
    nodes[at].from = nodes.len();
    split(nodes, triangles, from + half, count - half);
}

fn meet(from: DVec3, way: DVec3, [a, b, c]: &[DVec3; 3]) -> Option<f64> {
    let (ab, ac) = (*b - *a, *c - *a);
    let p = way.cross(ac);
    let det = ab.dot(p);
    if det.abs() < 1e-14 {
        return None;
    }
    let s = from - *a;
    let u = s.dot(p) / det;
    let q = s.cross(ab);
    let v = way.dot(q) / det;
    let t = ac.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 1e-6).then_some(t)
}

/// Directions over a half ball about +Z, more of them near the middle, the
/// way light from all over the sky counts.
fn sky() -> [DVec3; RAYS] {
    std::array::from_fn(|i| {
        let out = (i as f64 + 0.5) / RAYS as f64;
        let turn = i as f64 * TAU * 0.618_033_988_75;
        let flat = out.sqrt();
        DVec3::new(flat * turn.cos(), flat * turn.sin(), (1.0 - out).sqrt())
    })
}

/// How lit each corner is, 0 to 255, three for each triangle: `strength` 1
/// takes one with no sky at all down to black.
pub(crate) fn shade(corners: &Corners, strength: f64) -> Vec<u8> {
    let at = |p: u32| DVec3::from(corners.points[p as usize].map(f64::from));
    let triangles: Vec<[DVec3; 3]> = corners.triangles.iter().map(|t| t.map(at)).collect();
    if triangles.is_empty() {
        return Vec::new();
    }
    let reach = DVec3::from(corners.size).length() * REACH;
    let tree = Tree::new(triangles.clone());
    let sky = sky();
    let faces = |[a, b, c]: &[DVec3; 3]| (*b - *a).cross(*c - *a).normalize_or(DVec3::Y);
    let one = |triangle: &[DVec3; 3]| -> [f64; 3] {
        let [a, b, c] = *triangle;
        let out = faces(triangle);
        let (right, up) = out.any_orthonormal_pair();
        let middle = (a + b + c) / 3.0;
        triangle.map(|corner| {
            let from = corner.lerp(middle, IN) + out * reach * 0.004;
            let dark: f64 = sky
                .iter()
                .map(|d| right * d.x + up * d.y + out * d.z)
                .filter_map(|way| tree.nearest(from, way, reach))
                .map(|t| 1.0 - (t / reach).powi(2))
                .sum();
            dark / RAYS as f64
        })
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let share = triangles.len().div_ceil(threads).max(64);
    let dark: Vec<f64> = std::thread::scope(|scope| {
        let parts: Vec<_> = triangles
            .chunks(share)
            .map(|part| scope.spawn(|| part.iter().flat_map(&one).collect::<Vec<f64>>()))
            .collect();
        parts
            .into_iter()
            .flat_map(|part| part.join().unwrap_or_default())
            .collect()
    });
    // Each triangle looks from its own inside, so two halves of one flat
    // side would see a small thing by their shared corner differently, and
    // show as a zigzag.
    let outs: Vec<DVec3> = triangles.iter().map(faces).collect();
    let mut round: HashMap<u32, Vec<usize>> = HashMap::new();
    for (corner, &p) in corners.triangles.iter().flatten().enumerate() {
        round.entry(p).or_default().push(corner);
    }
    let level = |(corner, p): (usize, &u32)| {
        let out = outs[corner / 3];
        let like = round[p].iter().filter(|&&c| outs[c / 3].dot(out) > SAME);
        let (sum, count) = like.fold((0.0, 0.0), |(sum, n), &c| (sum + dark[c], n + 1.0));
        let lit = 1.0 - strength * sum / count;
        // In steps, so corners share their colours in the file.
        ((lit * 32.0).round() * 8.0).clamp(0.0, 255.0) as u8
    };
    let every = corners.triangles.iter().flatten();
    every.enumerate().map(level).collect()
}
