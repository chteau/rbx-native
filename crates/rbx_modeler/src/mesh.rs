//! The working mesh: shared points and flat-ish faces of any number of
//! sides, wound counter-clockwise from outside.

use std::collections::HashMap;

use glam::DVec3;

use crate::rig::Bone;

/// Points closer than this are the same point.
const WELD: f64 = 1e-5;

#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub ring: Vec<u32>,
    pub color: [u8; 3],
    /// Which shape it came from, into [`Mesh::parts`].
    pub part: u32,
    /// The step that shape is, by its place in the list, from 0.
    pub step: u32,
    /// The bone it moves with, into [`Mesh::bones`] from 1, 0 for none.
    pub bone: u32,
    /// Made or moved by the last step: what `{"last": true}` picks.
    pub last: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub points: Vec<DVec3>,
    pub faces: Vec<Face>,
    /// The names shapes were given.
    pub parts: Vec<String>,
    pub bones: Vec<Bone>,
}

impl Mesh {
    pub fn ring_points(&self, ring: &[u32]) -> Vec<DVec3> {
        ring.iter().map(|&p| self.points[p as usize]).collect()
    }

    /// A face's normal by Newell's method, which holds up for faces that
    /// aren't quite flat; zero for one with no area.
    pub fn normal(&self, face: usize) -> DVec3 {
        self.area_vector(face).normalize_or_zero()
    }

    /// The normal, twice the face's area long.
    pub(crate) fn area_vector(&self, face: usize) -> DVec3 {
        newell(&self.ring_points(&self.faces[face].ring))
    }

    pub fn center(&self, face: usize) -> DVec3 {
        let ring = &self.faces[face].ring;
        ring.iter().map(|&p| self.points[p as usize]).sum::<DVec3>() / ring.len().max(1) as f64
    }

    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let mut used = self.faces.iter().flat_map(|f| &f.ring);
        let first = self.points[*used.next()? as usize];
        Some(used.fold((first, first), |(lo, hi), &p| {
            let p = self.points[p as usize];
            (lo.min(p), hi.max(p))
        }))
    }

    /// Each directed edge and the face it belongs to. In a closed mesh every
    /// edge's twin, the other way round, belongs to exactly one other face.
    pub(crate) fn edges(&self) -> HashMap<(u32, u32), usize> {
        let mut edges = HashMap::with_capacity(self.faces.len() * 4);
        for (at, face) in self.faces.iter().enumerate() {
            for edge in sides(&face.ring) {
                edges.insert(edge, at);
            }
        }
        edges
    }

    /// Whether every edge has one face on each side. Studio draws a stand-in
    /// box for anything else.
    pub fn closed(&self) -> bool {
        let mut count: HashMap<(u32, u32), i32> = HashMap::new();
        for face in &self.faces {
            for (a, b) in sides(&face.ring) {
                let (key, way) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                *count.entry(key).or_default() += way;
            }
        }
        !self.faces.is_empty() && count.values().all(|&n| n == 0)
    }

    pub fn volume(&self) -> f64 {
        (0..self.faces.len())
            .map(|f| self.area_vector(f).dot(self.center(f)) / 6.0)
            .sum()
    }

    pub fn triangle_count(&self) -> usize {
        self.faces
            .iter()
            .map(|f| f.ring.len().saturating_sub(2))
            .sum()
    }

    pub(crate) fn push_point(&mut self, p: DVec3) -> u32 {
        self.points.push(p);
        (self.points.len() - 1) as u32
    }

    /// Joins points that landed on each other, and drops the sides and
    /// faces that leaves with nothing in them.
    pub(crate) fn weld(&mut self) {
        self.weld_within(WELD);
    }

    pub(crate) fn weld_within(&mut self, near: f64) {
        let mut cells: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
        let mut kept: Vec<DVec3> = Vec::new();
        let mut to = Vec::with_capacity(self.points.len());
        for &p in &self.points {
            let cell = (p / near / 4.0).floor().to_array().map(|c| c as i64);
            let found = (-1..=1)
                .flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [x, y, z])))
                .find_map(|d| {
                    cells
                        .get(&std::array::from_fn(|i| cell[i] + d[i]))?
                        .iter()
                        .copied()
                        .find(|&k| kept[k as usize].distance_squared(p) < near * near)
                });
            to.push(found.unwrap_or_else(|| {
                kept.push(p);
                let new = (kept.len() - 1) as u32;
                cells.entry(cell).or_default().push(new);
                new
            }));
        }
        self.points = kept;
        for face in &mut self.faces {
            for p in &mut face.ring {
                *p = to[*p as usize];
            }
            face.ring.dedup();
            while face.ring.len() > 1 && face.ring.first() == face.ring.last() {
                face.ring.pop();
            }
        }
        self.faces.retain(|f| f.ring.len() > 2);
    }

    pub(crate) fn part_id(&mut self, name: &str) -> u32 {
        let at = self.parts.iter().position(|p| p == name);
        at.unwrap_or_else(|| {
            self.parts.push(name.to_owned());
            self.parts.len() - 1
        }) as u32
    }

    /// Splits `faces` into groups that touch along an edge.
    pub(crate) fn regions(&self, faces: &[usize]) -> Vec<Vec<usize>> {
        let edges = self.edges();
        let mut left: std::collections::BTreeSet<usize> = faces.iter().copied().collect();
        let mut regions = Vec::new();
        while let Some(start) = left.pop_first() {
            let mut region = vec![start];
            let mut next = 0;
            while let Some(&at) = region.get(next) {
                for (a, b) in sides(&self.faces[at].ring) {
                    if let Some(&other) = edges.get(&(b, a)) {
                        if left.remove(&other) {
                            region.push(other);
                        }
                    }
                }
                next += 1;
            }
            regions.push(region);
        }
        regions
    }
}

pub(crate) fn newell(points: &[DVec3]) -> DVec3 {
    let origin = points.first().copied().unwrap_or_default();
    (1..points.len().saturating_sub(1))
        .map(|i| (points[i] - origin).cross(points[i + 1] - origin))
        .sum()
}

/// A ring's directed edges, the closing one included.
pub(crate) fn sides(ring: &[u32]) -> impl Iterator<Item = (u32, u32)> + '_ {
    (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()]))
}
