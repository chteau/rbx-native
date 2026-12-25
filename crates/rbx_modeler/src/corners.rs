//! The finished mesh as triangles with a normal at each corner, which is
//! what gets drawn and saved.

use glam::DVec3;

use crate::mesh::Mesh;

#[derive(Debug, Clone, Default)]
pub struct Corners {
    /// Shared points, about the middle of the model's box.
    pub points: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// Three for each triangle.
    pub normals: Vec<[f32; 3]>,
    /// One for each triangle.
    pub colors: Vec<[u8; 3]>,
    /// How lit each corner is, three for each triangle, or empty when the
    /// recipe asks for no shade.
    pub shades: Vec<u8>,
    /// The face each triangle is part of, so a click can find it.
    pub faces: Vec<u32>,
    /// Where that middle is, in the recipe's own numbers.
    pub middle: [f64; 3],
    pub size: [f64; 3],
}

impl Corners {
    /// Bakes soft shadows in, `strength` from 0 to 1.
    pub fn shade(&mut self, strength: f64) {
        self.shades = match strength > 0.0 {
            true => crate::shade::shade(self, strength.min(1.0)),
            false => Vec::new(),
        };
    }
}

impl Mesh {
    /// Triangles, shaded round over edges bent less than `smooth` degrees.
    pub fn corners(&self, smooth: f64) -> Corners {
        let Some((lo, hi)) = self.bounds() else {
            return Corners::default();
        };
        let middle = (lo + hi) / 2.0;
        let limit = smooth.to_radians().cos();
        let areas: Vec<DVec3> = (0..self.faces.len()).map(|f| self.area_vector(f)).collect();
        let normals: Vec<DVec3> = areas.iter().map(|a| a.normalize_or_zero()).collect();
        let mut around: Vec<Vec<u32>> = vec![Vec::new(); self.points.len()];
        for (f, face) in self.faces.iter().enumerate() {
            for &p in &face.ring {
                around[p as usize].push(f as u32);
            }
        }
        let mut out = Corners {
            points: self
                .points
                .iter()
                .map(|p| (*p - middle).as_vec3().to_array())
                .collect(),
            middle: middle.to_array(),
            size: (hi - lo).to_array(),
            ..Corners::default()
        };
        for f in 0..self.faces.len() {
            let own = normals[f];
            for triangle in triangulate(self, f) {
                for p in triangle {
                    let sum: DVec3 = around[p as usize]
                        .iter()
                        .map(|&g| g as usize)
                        .filter(|&g| normals[g].dot(own) >= limit - 1e-9)
                        .map(|g| areas[g])
                        .sum();
                    let normal = sum.normalize_or(own);
                    out.normals.push(normal.as_vec3().to_array());
                }
                out.triangles.push(triangle);
                out.colors.push(self.faces[f].color);
                out.faces.push(f as u32);
            }
        }
        out
    }
}

/// A face's triangles, by cutting off one ear after another where it isn't
/// convex.
pub(crate) fn triangulate(mesh: &Mesh, face: usize) -> Vec<[u32; 3]> {
    let ring = &mesh.faces[face].ring;
    let normal = mesh.area_vector(face);
    let at = |p: u32| mesh.points[p as usize];
    let turn = |a: u32, b: u32, c: u32| (at(b) - at(a)).cross(at(c) - at(b)).dot(normal);
    let n = ring.len();
    let convex = (0..n).all(|i| turn(ring[i], ring[(i + 1) % n], ring[(i + 2) % n]) >= 0.0);
    if n == 3 || convex && !flat_start(mesh, ring) {
        return (1..n - 1)
            .map(|i| [ring[0], ring[i], ring[i + 1]])
            .collect();
    }
    let mut left = ring.clone();
    let mut out = Vec::with_capacity(n - 2);
    while left.len() > 3 {
        let n = left.len();
        let ear = |strict: bool| {
            (0..n).find(|&i| {
                let (a, b, c) = (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
                let area = turn(a, b, c);
                if area < 0.0 || strict && area <= 1e-12 {
                    return false;
                }
                !left.iter().any(|&p| {
                    ![a, b, c].contains(&p)
                        && turn(a, b, p) > 0.0
                        && turn(b, c, p) > 0.0
                        && turn(c, a, p) > 0.0
                })
            })
        };
        let i = ear(true).or_else(|| ear(false)).unwrap_or(0);
        out.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
        left.remove(i);
    }
    out.push([left[0], left[1], left[2]]);
    out
}

/// A fan from the first corner makes an empty triangle when the edges next
/// to it carry extra points on a straight line, which a slice leaves.
fn flat_start(mesh: &Mesh, ring: &[u32]) -> bool {
    let at = |p: u32| mesh.points[p as usize];
    (1..ring.len() - 1).any(|i| {
        let (a, b, c) = (at(ring[0]), at(ring[i]), at(ring[i + 1]));
        (b - a).cross(c - a).length() < 1e-9
    })
}
