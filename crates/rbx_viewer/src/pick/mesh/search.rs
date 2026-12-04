//! How a ray finds the triangle of a mesh it meets: every triangle in turn
//! ([`nearest_of_all`]), or, through [`Pickable`], without testing every one:
//! the box round the whole mesh first, then, on a mesh big enough to be worth
//! it, a bounding volume hierarchy grown off the UI thread (see [`plant`]).

use std::sync::{Arc, OnceLock};

use glam::Vec3;
use rbx_mesh::Mesh;

use super::Local;

/// Below this many triangles a ray simply tests them all: a mesh that small
/// costs less to walk than to build a tree for.
const TREE_FROM: usize = 256;
/// Triangles a leaf of the tree holds at most.
const LEAF: usize = 4;

/// An axis-aligned box in a mesh's own units.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Extent {
    min: Vec3,
    max: Vec3,
}

impl Extent {
    const EMPTY: Extent = Extent {
        min: Vec3::INFINITY,
        max: Vec3::NEG_INFINITY,
    };

    /// The box round every vertex of `mesh` as it stands, not
    /// [`Mesh::bounds`], which a posed skinned mesh keeps from its rest pose
    /// (see `Meshes::drawn`).
    fn of(mesh: &Mesh) -> Self {
        Self::round(
            mesh.vertices
                .iter()
                .map(|vertex| Vec3::from(vertex.position)),
        )
    }

    fn round(points: impl IntoIterator<Item = Vec3>) -> Self {
        points
            .into_iter()
            .fold(Self::EMPTY, |extent, point| Extent {
                min: extent.min.min(point),
                max: extent.max.max(point),
            })
    }

    fn union(self, other: Extent) -> Self {
        Extent {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// How far along `local` it enters the box, 0 when it starts inside,
    /// `None` when it passes beside or lies wholly behind: the slab test.
    /// Padded by a sliver of the box's own size so rounding can never turn
    /// away a triangle lying flush on a face (a flat mesh is a box of no
    /// thickness at all), nor report an entry past a triangle in it.
    fn entry(&self, local: &Local) -> Option<f32> {
        let pad = Vec3::splat((self.max - self.min).max_element().max(1.0) * 1e-4);
        let (min, max) = (self.min - pad, self.max + pad);
        let (mut entry, mut exit) = (0.0f32, f32::INFINITY);
        for axis in 0..3 {
            let (origin, direction) = (local.origin[axis], local.direction[axis]);
            if direction.abs() < f32::EPSILON {
                if origin < min[axis] || origin > max[axis] {
                    return None;
                }
                continue;
            }
            let near = (min[axis] - origin) / direction;
            let far = (max[axis] - origin) / direction;
            entry = entry.max(near.min(far));
            exit = exit.min(near.max(far));
        }
        (entry <= exit).then_some(entry)
    }
}

/// What a hit test keeps beside one mesh's triangles: their box, and the
/// tree over them once it has grown.
#[derive(Debug)]
pub(in crate::pick) struct Pickable {
    extent: Extent,
    tree: OnceLock<Tree>,
}

impl Pickable {
    pub(in crate::pick) fn of(mesh: &Mesh) -> Self {
        Pickable {
            extent: Extent::of(mesh),
            tree: OnceLock::new(),
        }
    }

    /// The box round the mesh's vertices, in its own units.
    pub(in crate::pick) fn extent(&self) -> (Vec3, Vec3) {
        (self.extent.min, self.extent.max)
    }

    /// The nearest triangle `local` crosses, exactly what testing every
    /// triangle in order answers (see [`nearest_of_all`]): how far along it,
    /// its unnormalized plane normal, and its index in [`Mesh::lod0`]. Two
    /// triangles at the very same distance resolve to the lower index, as
    /// that walk resolves them.
    pub(super) fn nearest(&self, mesh: &Mesh, local: &Local) -> Option<(f32, Vec3, usize)> {
        self.extent.entry(local)?;
        if !wants_tree(mesh) {
            return nearest_of_all(mesh, local);
        }
        // A ray that comes before the tree has grown walks every triangle:
        // the same answer, and never a wait on the thread growing it. The
        // browser has no thread to spare, so there the first ray grows it.
        #[cfg(target_arch = "wasm32")]
        let tree = Some(self.grow(mesh));
        #[cfg(not(target_arch = "wasm32"))]
        let tree = self.tree.get();
        match tree {
            Some(tree) => tree.nearest(mesh, local),
            None => nearest_of_all(mesh, local),
        }
    }

    /// The tree over `mesh` (which must be this one's), built here if no
    /// one has yet.
    fn grow(&self, mesh: &Mesh) -> &Tree {
        self.tree.get_or_init(|| Tree::build(mesh))
    }
}

fn wants_tree(mesh: &Mesh) -> bool {
    mesh.lod0().len() / 3 >= TREE_FROM
}

/// Grows the tree of every mesh in `picks` that wants one and has none yet,
/// biggest first, on a thread of its own, so the first hover after a new
/// pick set never pays for it. Holds them weakly: a set replaced before its
/// trees are all grown stops costing anything. `None` where no thread was
/// needed (or none could be had, which only makes rays walk every triangle).
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::pick) fn plant<'a>(
    picks: impl IntoIterator<Item = (&'a Arc<rbx_mesh::SkinnedMesh>, &'a Arc<Pickable>)>,
) -> Option<std::thread::JoinHandle<()>> {
    let mut wanted: Vec<_> = picks
        .into_iter()
        .filter(|(mesh, pickable)| wants_tree(mesh) && pickable.tree.get().is_none())
        .map(|(mesh, pickable)| {
            (
                mesh.lod0().len(),
                Arc::downgrade(mesh),
                Arc::downgrade(pickable),
            )
        })
        .collect();
    if wanted.is_empty() {
        return None;
    }
    wanted.sort_by_key(|wanted| std::cmp::Reverse(wanted.0));
    std::thread::Builder::new()
        .name("rbxview pick trees".into())
        .spawn(move || {
            for (_, mesh, pickable) in wanted {
                if let (Some(mesh), Some(pickable)) = (mesh.upgrade(), pickable.upgrade()) {
                    pickable.grow(&mesh);
                }
            }
        })
        .ok()
}

/// A bounding volume hierarchy over one mesh's triangles, split at the
/// median along the longest axis of their centres.
#[derive(Debug)]
struct Tree {
    nodes: Vec<Node>,
    /// Triangle indices, reordered so every leaf's are contiguous.
    order: Vec<u32>,
}

#[derive(Debug, Clone, Copy)]
struct Node {
    extent: Extent,
    /// A leaf's first entry in [`Tree::order`]; an inner node's first child,
    /// the second following it.
    first: u32,
    /// How many triangles a leaf holds; 0 for an inner node.
    count: u32,
}

/// One triangle while the tree is being built.
struct Item {
    index: u32,
    centre: Vec3,
    extent: Extent,
}

impl Tree {
    fn build(mesh: &Mesh) -> Self {
        // A triangle naming a vertex past the end is never hit (see
        // `nearest_of_all`), so it is left out of the tree altogether.
        let mut items: Vec<Item> = (0..mesh.lod0().len() / 3)
            .filter_map(|index| {
                let corners = corners(mesh, index)?;
                let extent = Extent::round(corners);
                Some(Item {
                    index: index as u32,
                    centre: (extent.min + extent.max) * 0.5,
                    extent,
                })
            })
            .collect();
        let placeholder = Node {
            extent: Extent::EMPTY,
            first: 0,
            count: 0,
        };
        let mut nodes = vec![placeholder];
        split(&mut nodes, 0, &mut items, 0);
        Tree {
            nodes,
            order: items.iter().map(|item| item.index).collect(),
        }
    }

    fn nearest(&self, mesh: &Mesh, local: &Local) -> Option<(f32, Vec3, usize)> {
        if self.order.is_empty() {
            return None;
        }
        let mut best: Option<(f32, usize)> = None;
        let mut stack = vec![0];
        while let Some(at) = stack.pop() {
            let node = self.nodes[at];
            let Some(entry) = node.extent.entry(local) else {
                continue;
            };
            // Strictly past, not level with: a triangle at the very distance
            // of the best so far may still win it on a lower index.
            if best.is_some_and(|(distance, _)| entry > distance) {
                continue;
            }
            let first = node.first as usize;
            if node.count == 0 {
                stack.extend([first + 1, first]);
                continue;
            }
            for &index in &self.order[first..first + node.count as usize] {
                let index = index as usize;
                let Some([a, b, c]) = corners(mesh, index) else {
                    continue;
                };
                let Some(distance) = triangle_hit(local.origin, local.direction, a, b, c) else {
                    continue;
                };
                if best.is_none_or(|(near, at)| (distance, index) < (near, at)) {
                    best = Some((distance, index));
                }
            }
        }
        let (distance, index) = best?;
        let [a, b, c] = corners(mesh, index)?;
        Some((distance, (b - a).cross(c - a), index))
    }
}

/// Fills `nodes[at]` with `items` (whose leaves start at `first` in the
/// finished order), splitting them in two below it while there are more
/// than a leaf holds and their centres are not all one point.
fn split(nodes: &mut Vec<Node>, at: usize, items: &mut [Item], first: usize) {
    let extent = items
        .iter()
        .fold(Extent::EMPTY, |extent, item| extent.union(item.extent));
    let centres = Extent::round(items.iter().map(|item| item.centre));
    let spread = centres.max - centres.min;
    let leaf = Node {
        extent,
        first: first as u32,
        count: items.len() as u32,
    };
    if items.len() <= LEAF || spread.max_element() <= 0.0 {
        nodes[at] = leaf;
        return;
    }
    let axis = spread.max_position();
    let middle = items.len() / 2;
    items.select_nth_unstable_by(middle, |a, b| a.centre[axis].total_cmp(&b.centre[axis]));
    let children = nodes.len();
    nodes.extend([leaf, leaf]);
    nodes[at] = Node {
        extent,
        first: children as u32,
        count: 0,
    };
    let (left, right) = items.split_at_mut(middle);
    split(nodes, children, left, first);
    split(nodes, children + 1, right, first + middle);
}

/// The nearest triangle `local` crosses, testing every one: how far along
/// it, in the mesh's own units, the triangle's (unnormalized) plane normal,
/// and which triangle of [`Mesh::lod0`] it is. [`Pickable::nearest`] answers
/// the same faster.
pub(super) fn nearest_of_all(mesh: &Mesh, local: &Local) -> Option<(f32, Vec3, usize)> {
    (0..mesh.lod0().len() / 3)
        .filter_map(|index| {
            let [a, b, c] = corners(mesh, index)?;
            let distance = triangle_hit(local.origin, local.direction, a, b, c)?;
            Some((distance, (b - a).cross(c - a), index))
        })
        .min_by(|(a, ..), (b, ..)| a.total_cmp(b))
}

/// Triangle `index` of [`Mesh::lod0`], `None` where it names a vertex past
/// the end.
fn corners(mesh: &Mesh, index: usize) -> Option<[Vec3; 3]> {
    let triangle = mesh.lod0().get(index * 3..index * 3 + 3)?;
    let vertex = |at: u32| {
        mesh.vertices
            .get(at as usize)
            .map(|vertex| Vec3::from(vertex.position))
    };
    Some([
        vertex(triangle[0])?,
        vertex(triangle[1])?,
        vertex(triangle[2])?,
    ])
}

/// Möller–Trumbore: where the ray crosses the plane of triangle `abc`,
/// expressed in the triangle's own barycentric coordinates so "inside" is
/// two comparisons rather than a separate point-in-triangle test.
fn triangle_hit(origin: Vec3, direction: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let edge_ab = b - a;
    let edge_ac = c - a;
    let normal_ish = direction.cross(edge_ac);
    let determinant = edge_ab.dot(normal_ish);
    // Relative to the triangle's own size, so a small but real triangle isn't
    // mistaken for one seen edge-on.
    if determinant.abs() <= f32::EPSILON * edge_ab.length() * edge_ac.length() {
        return None;
    }
    let inverse = 1.0 / determinant;
    let from_a = origin - a;
    let u = from_a.dot(normal_ish) * inverse;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let across = from_a.cross(edge_ab);
    let v = direction.dot(across) * inverse;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let distance = edge_ac.dot(across) * inverse;
    (distance >= 0.0).then_some(distance)
}

#[cfg(test)]
#[path = "search/tests.rs"]
mod tests;
