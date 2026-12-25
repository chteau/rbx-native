//! What Studio asks of a mesh's points beyond the mesh being closed. It
//! draws its stand-in box for one where two pieces share a point and no side
//! (a spike's tip on a wall), and for one that lists a point no triangle
//! uses. Found by opening ten closed models there: the four it refused were
//! the four with one of these.

use std::collections::HashMap;

/// The same mesh with a point of its own for every piece that meets at one,
/// and only the points some triangle uses.
pub(super) fn apart(positions: &[[f32; 3]], corners: &[u32]) -> (Vec<[f32; 3]>, Vec<u32>) {
    let mut fans = Fans((0..corners.len() as u32).collect());
    let after = |corner: usize| corner - corner % 3 + (corner + 1) % 3;
    let mut open: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    // Triangles on the two sides of an edge turn round the same points.
    for corner in 0..corners.len() {
        let (a, b) = (corners[corner], corners[after(corner)]);
        match open.get_mut(&(b, a)).and_then(Vec::pop) {
            Some(twin) => {
                fans.join(corner, after(twin));
                fans.join(after(corner), twin);
            }
            None => open.entry((a, b)).or_default().push(corner),
        }
    }
    let mut points = Vec::with_capacity(positions.len());
    let mut at: HashMap<u32, u32> = HashMap::new();
    let corners = (0..corners.len())
        .map(|corner| {
            *at.entry(fans.root(corner as u32)).or_insert_with(|| {
                points.push(positions[corners[corner] as usize]);
                (points.len() - 1) as u32
            })
        })
        .collect();
    (points, corners)
}

/// Corners gathered by the fan of triangles they turn in.
struct Fans(Vec<u32>);

impl Fans {
    fn root(&mut self, mut at: u32) -> u32 {
        while self.0[at as usize] != at {
            let up = self.0[self.0[at as usize] as usize];
            self.0[at as usize] = up;
            at = up;
        }
        at
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a as u32), self.root(b as u32));
        self.0[a as usize] = b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tetrahedron on the points `at`.
    fn tetra(at: [u32; 4]) -> [u32; 12] {
        [0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3].map(|i| at[i])
    }

    #[test]
    fn pieces_that_touch_at_a_point_get_one_each() {
        let positions: Vec<[f32; 3]> = (0..7).map(|i| [i as f32, 0.0, 0.0]).collect();
        let corners = [tetra([0, 1, 2, 3]), tetra([3, 4, 5, 6])].concat();
        let (points, split) = apart(&positions, &corners);
        assert_eq!(points.len(), 8);
        let where_from = |list: &[[f32; 3]], corners: &[u32]| -> Vec<[f32; 3]> {
            corners.iter().map(|&c| list[c as usize]).collect()
        };
        assert_eq!(
            where_from(&points, &split),
            where_from(&positions, &corners),
            "nothing moved"
        );
    }

    #[test]
    fn a_whole_piece_stays_whole_and_unused_points_go() {
        let positions = vec![[0.0; 3]; 9];
        let (points, corners) = apart(&positions, &tetra([1, 4, 6, 8]));
        assert_eq!(points.len(), 4);
        assert_eq!(corners.iter().max(), Some(&3));
    }
}
