//! From a shape to triangles: a net over the grid cells the surface passes
//! through, pulled onto the surface, then thinned out.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use glam::{DVec3, Vec3};

use crate::sdf::normal;

#[derive(Default, Clone)]
pub struct Mesh {
    pub at: Vec<Vec3>,
    pub faces: Vec<[u32; 3]>,
}

type Shape<'a> = &'a dyn Fn(Vec3) -> f32;

/// The surface of `shape` inside the box `low`..`high`, on a grid of `cell`.
pub fn net(shape: Shape, low: Vec3, high: Vec3, cell: f32) -> Mesh {
    let n = ((high - low) / cell).ceil().as_ivec3() + 1;
    let index = |x: i32, y: i32, z: i32| ((z * n.y + y) * n.x + x) as usize;
    let point = |x: i32, y: i32, z: i32| low + Vec3::new(x as f32, y as f32, z as f32) * cell;
    let mut value = vec![0f32; (n.x * n.y * n.z) as usize];
    for z in 0..n.z {
        for y in 0..n.y {
            for x in 0..n.x {
                value[index(x, y, z)] = shape(point(x, y, z));
            }
        }
    }
    let mut mesh = Mesh::default();
    let mut vertex = HashMap::new();
    for z in 0..n.z - 1 {
        for y in 0..n.y - 1 {
            for x in 0..n.x - 1 {
                let corner = |i: i32| (x + (i & 1), y + (i >> 1 & 1), z + (i >> 2));
                let v = |i: i32| {
                    let (x, y, z) = corner(i);
                    value[index(x, y, z)]
                };
                let inside = (0..8).filter(|&i| v(i) < 0.).count();
                if inside == 0 || inside == 8 {
                    continue;
                }
                let (mut sum, mut count) = (Vec3::ZERO, 0.);
                for i in 0..8 {
                    for bit in [1, 2, 4] {
                        let j = i | bit;
                        if i & bit != 0 || (v(i) < 0.) == (v(j) < 0.) {
                            continue;
                        }
                        let (a, b) = (corner(i), corner(j));
                        let t = v(i) / (v(i) - v(j));
                        sum += point(a.0, a.1, a.2).lerp(point(b.0, b.1, b.2), t);
                        count += 1.;
                    }
                }
                vertex.insert((x, y, z), mesh.at.len() as u32);
                mesh.at.push(sum / count);
            }
        }
    }
    for z in 1..n.z - 1 {
        for y in 1..n.y - 1 {
            for x in 1..n.x - 1 {
                let here = value[index(x, y, z)] < 0.;
                for (axis, (dx, dy, dz)) in [(1, 0, 0), (0, 1, 0), (0, 0, 1)].iter().enumerate() {
                    let there = value[index(x + dx, y + dy, z + dz)] < 0.;
                    if here == there {
                        continue;
                    }
                    let quad = match axis {
                        0 => [(x, y - 1, z - 1), (x, y, z - 1), (x, y, z), (x, y - 1, z)],
                        1 => [(x - 1, y, z - 1), (x - 1, y, z), (x, y, z), (x, y, z - 1)],
                        _ => [(x - 1, y - 1, z), (x, y - 1, z), (x, y, z), (x - 1, y, z)],
                    };
                    let mut q = quad.map(|c| vertex[&c]);
                    if !here {
                        q.reverse();
                    }
                    let d = |a: u32, b: u32| mesh.at[a as usize].distance(mesh.at[b as usize]);
                    match d(q[0], q[2]) < d(q[1], q[3]) {
                        true => mesh.faces.extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]),
                        false => mesh.faces.extend([[q[0], q[1], q[3]], [q[1], q[2], q[3]]]),
                    }
                }
            }
        }
    }
    mesh.settle(shape, cell);
    mesh
}

#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);

impl Quadric {
    fn plane(n: DVec3, d: f64, w: f64) -> Quadric {
        let (a, b, c) = (n.x, n.y, n.z);
        Quadric(
            [
                a * a,
                a * b,
                a * c,
                a * d,
                b * b,
                b * c,
                b * d,
                c * c,
                c * d,
                d * d,
            ]
            .map(|q| q * w),
        )
    }

    fn add(self, o: Quadric) -> Quadric {
        Quadric(std::array::from_fn(|i| self.0[i] + o.0[i]))
    }

    fn at(&self, p: DVec3) -> f64 {
        let q = &self.0;
        let (x, y, z) = (p.x, p.y, p.z);
        q[0] * x * x
            + 2. * q[1] * x * y
            + 2. * q[2] * x * z
            + 2. * q[3] * x
            + q[4] * y * y
            + 2. * q[5] * y * z
            + 2. * q[6] * y
            + q[7] * z * z
            + 2. * q[8] * z
            + q[9]
    }
}

impl Mesh {
    /// Pulls every vertex onto the surface.
    pub fn settle(&mut self, shape: Shape, reach: f32) {
        for p in &mut self.at {
            let from = *p;
            for _ in 0..4 {
                let step = shape(*p) * 0.9;
                *p -= normal(shape, *p) * step.clamp(-reach, reach);
            }
            if p.distance(from) > reach * 1.5 {
                *p = from;
            }
        }
    }

    pub fn face_normal(&self, f: [u32; 3]) -> Vec3 {
        let [a, b, c] = f.map(|i| self.at[i as usize]);
        (b - a).cross(c - a)
    }

    /// Joins edges until `target` faces are left, the flattest places first.
    /// `fine` says how much a spot is worth keeping detailed, 1 for normal.
    pub fn thin(&mut self, target: usize, fine: &dyn Fn(Vec3) -> f32) {
        let mut quadrics = vec![Quadric::default(); self.at.len()];
        let mut around: Vec<HashSet<usize>> = vec![HashSet::new(); self.at.len()];
        for (i, &f) in self.faces.iter().enumerate() {
            let n = self.face_normal(f).as_dvec3();
            let area = n.length() * 0.5;
            let n = n.normalize_or_zero();
            let p = self.at[f[0] as usize].as_dvec3();
            for v in f {
                let q = Quadric::plane(n, -n.dot(p), area);
                quadrics[v as usize] = quadrics[v as usize].add(q);
                around[v as usize].insert(i);
            }
        }
        let mut alive = vec![true; self.faces.len()];
        let mut left = self.faces.len();
        let mut stamp = vec![0u32; self.at.len()];
        let mut heap = BinaryHeap::new();
        let key = |cost: f64| (cost * 1e15) as i64;
        let price = |mesh: &Mesh, quadrics: &[Quadric], a: u32, b: u32| {
            let (pa, pb) = (mesh.at[a as usize], mesh.at[b as usize]);
            let q = quadrics[a as usize].add(quadrics[b as usize]);
            let best = [(pa + pb) * 0.5, pa, pb]
                .into_iter()
                .min_by(|x, y| q.at(x.as_dvec3()).total_cmp(&q.at(y.as_dvec3())))
                .unwrap();
            let long = pa.distance_squared(pb) as f64;
            let worth = fine(best) as f64;
            (
                (q.at(best.as_dvec3()).max(0.) + 2e-5 * long * long) * worth,
                best,
            )
        };
        let edges = |faces: &[[u32; 3]]| -> HashSet<(u32, u32)> {
            let pairs = |f: &[u32; 3]| [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])];
            (faces.iter().flat_map(pairs))
                .map(|(a, b)| (a.min(b), a.max(b)))
                .collect()
        };
        let mut all: Vec<_> = edges(&self.faces).into_iter().collect();
        all.sort();
        for (a, b) in all {
            let (cost, _) = price(self, &quadrics, a, b);
            heap.push(Reverse((key(cost), a, b, 0, 0)));
        }
        while left > target {
            let Some(Reverse((_, a, b, sa, sb))) = heap.pop() else {
                break;
            };
            let (ia, ib) = (a as usize, b as usize);
            if stamp[ia] != sa || stamp[ib] != sb {
                continue;
            }
            let near = |v: usize| -> HashSet<u32> {
                around[v].iter().flat_map(|&f| self.faces[f]).collect()
            };
            // Two neighbours in common, or the surface folds into itself.
            if near(ia).intersection(&near(ib)).count() != 4 {
                continue;
            }
            let (_, to) = price(self, &quadrics, a, b);
            let flips = around[ia].symmetric_difference(&around[ib]).any(|&f| {
                let old = self.face_normal(self.faces[f]);
                let [x, y, z] = self.faces[f].map(|v| match v == a || v == b {
                    true => to,
                    false => self.at[v as usize],
                });
                let new = (y - x).cross(z - x);
                new.dot(old) < 0.35 * new.length() * old.length() || new.length() < 1e-7
            });
            if flips {
                continue;
            }
            self.at[ia] = to;
            quadrics[ia] = quadrics[ia].add(quadrics[ib]);
            stamp[ia] += 1;
            stamp[ib] = u32::MAX;
            for f in around[ib].clone() {
                if self.faces[f].contains(&a) {
                    alive[f] = false;
                    left -= 1;
                    for v in self.faces[f] {
                        around[v as usize].remove(&f);
                    }
                } else {
                    self.faces[f] = self.faces[f].map(|v| if v == b { a } else { v });
                    around[ia].insert(f);
                }
            }
            let mut next: Vec<u32> = around[ia]
                .iter()
                .flat_map(|&f| self.faces[f])
                .filter(|&v| v != a)
                .collect();
            next.sort();
            next.dedup();
            for v in next {
                let (cost, _) = price(self, &quadrics, a, v);
                heap.push(Reverse((key(cost), a, v, stamp[ia], stamp[v as usize])));
            }
        }
        let mut keep = alive.iter();
        self.faces.retain(|_| *keep.next().unwrap());
        self.tidy();
    }

    /// Drops vertices no face uses.
    fn tidy(&mut self) {
        let mut to = HashMap::new();
        let mut at = Vec::new();
        for v in self.faces.iter_mut().flatten() {
            *v = *to.entry(*v).or_insert_with(|| {
                at.push(self.at[*v as usize]);
                at.len() as u32 - 1
            });
        }
        self.at = at;
    }

    /// Cuts along where `side` is 0 and gives back what is below and what is
    /// above it, both closed with a lid.
    pub fn split(&self, side: &dyn Fn(Vec3) -> f32) -> (Mesh, Mesh) {
        let mut at = self.at.clone();
        let far: Vec<f32> = at.iter().map(|&p| side(p)).collect();
        let mut on = HashMap::new();
        let (mut below, mut above) = (Vec::new(), Vec::new());
        for f in &self.faces {
            let s = f.map(|v| far[v as usize] >= 0.);
            let count = s.iter().filter(|s| **s).count();
            if count == 0 || count == 3 {
                (if count == 0 { &mut below } else { &mut above }).push(*f);
                continue;
            }
            // Turn it so that its lone corner comes first.
            let lone = (0..3).find(|&i| s[i] == (count == 1)).unwrap();
            let [a, b, c] = [f[lone], f[(lone + 1) % 3], f[(lone + 2) % 3]];
            let mut middle = |u: u32, v: u32| {
                *on.entry((u.min(v), u.max(v))).or_insert_with(|| {
                    let (fu, fv) = (far[u as usize], far[v as usize]);
                    let p = at[u as usize].lerp(at[v as usize], fu / (fu - fv));
                    at.push(p);
                    at.len() as u32 - 1
                })
            };
            let (ab, ac) = (middle(a, b), middle(a, c));
            let (one, two) = match s[lone] {
                true => (&mut above, &mut below),
                false => (&mut below, &mut above),
            };
            one.push([a, ab, ac]);
            two.extend([[ab, b, c], [ab, c, ac]]);
        }
        let done = |faces: Vec<[u32; 3]>| {
            let mut mesh = Mesh {
                at: at.clone(),
                faces,
            };
            mesh.close();
            mesh.tidy();
            mesh
        };
        (done(below), done(above))
    }

    /// Edges only one face has, as from vertex and to vertex.
    pub fn open_edges(&self) -> Vec<(u32, u32)> {
        let pairs = |f: &[u32; 3]| [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])];
        let all: HashSet<(u32, u32)> = self.faces.iter().flat_map(pairs).collect();
        let mut open: Vec<_> = (all.iter())
            .filter(|(a, b)| !all.contains(&(*b, *a)))
            .copied()
            .collect();
        open.sort();
        open
    }

    /// Puts a lid on every open loop.
    fn close(&mut self) {
        let mut next: HashMap<u32, u32> = self.open_edges().into_iter().collect();
        while let Some(&start) = next.keys().min() {
            let mut ring = vec![start];
            while let Some(v) = next.remove(ring.last().unwrap()) {
                if v == start {
                    break;
                }
                ring.push(v);
            }
            if ring.len() < 3 {
                continue;
            }
            let middle =
                ring.iter().map(|&v| self.at[v as usize]).sum::<Vec3>() / ring.len() as f32;
            self.at.push(middle);
            let hub = self.at.len() as u32 - 1;
            for i in 0..ring.len() {
                self.faces.push([ring[(i + 1) % ring.len()], ring[i], hub]);
            }
        }
    }
}
