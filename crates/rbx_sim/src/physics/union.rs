//! A union's collision: the convex pieces Studio decomposed it into when
//! it made the union, kept in its `PhysicalConfigData`. A hollow union (a
//! shell, an arch, a tunnel) collides and touches only where it has
//! material, not over its whole `Size` box.
//!
//! The layout below is read off the files Studio writes (no format is
//! published): `CSGPHS`, a little-endian `u32` version, then for versions 6
//! and 7 a header of mass data and the pieces back to back, each:
//!
//! - `u32 16` and four floats (zero in every file seen),
//! - `u32 16` and four floats (an identity quaternion in every file seen),
//! - `u32` float count, `u32 4`, then that many floats: the vertices, in the
//!   union's own space as it was made (against `InitialSize`),
//! - `u32` index count, then that many `u32`s: the hull's triangles.
//!
//! Version 8, what Studio saves now, holds the same convex pieces packed;
//! `rbx_csg::csgphs` reads it. Version 0, `CSGPHS` + four zero bytes +
//! `BLOCK`, is a union that collides as its box; so is anything this can't
//! read.

use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock};

use rapier3d::prelude::*;

use super::mesh::{cached, cached_among, Cache};
use super::pieces::{fitted, Pieces};

/// One convex piece's vertices.
pub(crate) type Hull = Vec<[f32; 3]>;

const MAGIC: &[u8] = b"CSGPHS";

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u32(&mut self) -> Option<u32> {
        let word = self.bytes.get(self.at..self.at + 4)?;
        self.at += 4;
        Some(u32::from_le_bytes(word.try_into().ok()?))
    }

    fn f32(&mut self) -> Option<f32> {
        self.u32().map(f32::from_bits)
    }
}

/// One piece from `at`, and where the next one starts.
fn piece(bytes: &[u8], at: usize) -> Option<(Hull, usize)> {
    let mut r = Reader { bytes, at };
    for _ in 0..2 {
        if r.u32()? != 16 {
            return None;
        }
        for _ in 0..4 {
            r.f32()?;
        }
    }
    let floats = r.u32()? as usize;
    if floats == 0 || !floats.is_multiple_of(3) || r.u32()? != 4 || floats * 4 > bytes.len() {
        return None;
    }
    let mut vertices = Vec::with_capacity(floats / 3);
    for _ in 0..floats / 3 {
        let v = [r.f32()?, r.f32()?, r.f32()?];
        if !v.iter().all(|c| c.is_finite()) {
            return None;
        }
        vertices.push(v);
    }
    let indices = r.u32()? as usize;
    if !indices.is_multiple_of(3) || indices * 4 > bytes.len() {
        return None;
    }
    for _ in 0..indices {
        if r.u32()? as usize >= vertices.len() {
            return None;
        }
    }
    Some((vertices, r.at))
}

/// What a `PhysicalConfigData` says its union collides as.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Saved {
    Box,
    Hulls(Arc<Hulls>),
}

impl Saved {
    /// `None` for a blob this can't read.
    pub(crate) fn read(bytes: &[u8]) -> Option<Saved> {
        if bytes.strip_prefix(MAGIC) == Some(b"\0\0\0\0BLOCK") {
            return Some(Saved::Box);
        }
        hulls(bytes).map(Saved::Hulls)
    }
}

/// A union's pieces, one of these between every union made of the same ones.
#[derive(Debug, PartialEq)]
pub struct Hulls {
    id: u64,
    pieces: Vec<Hull>,
    /// Which of them are more than a flat sheet.
    solid: Vec<bool>,
}

/// How many fitted shapes are kept: more than a big map has, as one let go
/// while its parts still stand is made and held a second time.
const SHAPES_KEPT: usize = 1 << 16;

static HULLS: Cache<u64, Option<Arc<Hulls>>> = LazyLock::new(Default::default);
/// By the pieces and the scale they are fitted with: a map's unions are
/// mostly copies, and a convex hull costs more than all its part's data.
static SHAPES: Cache<(u64, [u32; 3]), Option<SharedShape>> = LazyLock::new(Default::default);

impl Hulls {
    /// The pieces stretched by `scale`, `None` where none is solid.
    pub(super) fn shape(self: &Arc<Self>, scale: [Real; 3]) -> Option<SharedShape> {
        // A copy's saved size is off in the last digit; that is no other shape.
        let near = scale.map(|s| (s as f32).to_bits().saturating_add(32) >> 6);
        cached_among(SHAPES_KEPT, &SHAPES, (self.id, near), || {
            Pieces::new(self.clone(), scale).map(SharedShape::new)
        })
    }

    pub(super) fn solid(&self) -> impl Iterator<Item = &Hull> {
        (self.pieces.iter().zip(&self.solid)).filter_map(|(piece, solid)| solid.then_some(piece))
    }
}

/// The pieces of a `PhysicalConfigData`, `None` for a box (or a blob this
/// can't read whole).
fn hulls(bytes: &[u8]) -> Option<Arc<Hulls>> {
    if !bytes.starts_with(MAGIC) {
        return None;
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    let id = hasher.finish();
    cached(&HULLS, id, || {
        let pieces = pieces(bytes)?;
        let solid = (pieces.iter())
            .map(|piece| fitted(piece, [1.0; 3]).is_some())
            .collect();
        Some(Arc::new(Hulls { id, pieces, solid }))
    })
}

fn pieces(bytes: &[u8]) -> Option<Vec<Hull>> {
    let version = u32::from_le_bytes(bytes.get(6..10)?.try_into().ok()?);
    if version == 8 {
        let decoded = rbx_csg::csgphs::decode(bytes)?;
        let pieces: Vec<Hull> = decoded.hulls.into_iter().map(|h| h.vertices).collect();
        return (!pieces.is_empty()).then_some(pieces);
    }
    if !matches!(version, 6 | 7) {
        return None;
    }
    // The header's length differs by a byte between the versions seen;
    // the first piece is where one parses.
    let first = (10..80).find(|&at| piece(bytes, at).is_some())?;
    let mut pieces = Vec::new();
    let mut at = first;
    while at < bytes.len() {
        let (hull, next) = piece(bytes, at)?;
        pieces.push(hull);
        at = next;
    }
    (!pieces.is_empty()).then_some(pieces)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob(version: u32, header: usize, pieces: &[Hull]) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend(version.to_le_bytes());
        out.extend(std::iter::repeat_n(0x41u8, header));
        let word = |out: &mut Vec<u8>, w: u32| out.extend(w.to_le_bytes());
        for hull in pieces {
            word(&mut out, 16);
            for _ in 0..4 {
                word(&mut out, 0f32.to_bits());
            }
            word(&mut out, 16);
            for q in [0.0f32, 0.0, 0.0, 1.0] {
                word(&mut out, q.to_bits());
            }
            word(&mut out, (hull.len() * 3) as u32);
            word(&mut out, 4);
            for v in hull {
                for c in v {
                    word(&mut out, c.to_bits());
                }
            }
            word(&mut out, 3);
            for i in 0..3 {
                word(&mut out, i);
            }
        }
        out
    }

    fn tetra(at: f32) -> Hull {
        vec![
            [at, 0.0, 0.0],
            [at + 1.0, 0.0, 0.0],
            [at, 1.0, 0.0],
            [at, 0.0, 1.0],
        ]
    }

    #[test]
    fn reads_every_piece_of_both_versions() {
        for (version, header) in [(7, 41), (6, 40)] {
            let found = hulls(&blob(version, header, &[tetra(0.0), tetra(5.0)])).unwrap();
            assert_eq!(found.pieces.len(), 2);
            assert_eq!(found.pieces[1][1], [6.0, 0.0, 0.0]);
        }
    }

    #[test]
    fn reads_the_pieces_studio_saves_now() {
        use rbx_csg::csgphs::{encode_shapes, Fidelity, Shape};
        let shape = |at: f32| Shape {
            vertices: tetra(at),
            triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
        };
        let bytes = encode_shapes(&[shape(0.0), shape(5.0)], Fidelity::Default);
        let Some(Saved::Hulls(found)) = Saved::read(&bytes) else {
            panic!("version 8 isn't read");
        };
        assert_eq!(found.pieces.len(), 2);
        assert!(found.pieces[1].contains(&[6.0, 0.0, 0.0]));
    }

    #[test]
    fn copies_of_a_union_share_their_shape() {
        let bytes = blob(7, 41, &[tetra(2.0), tetra(9.0)]);
        let (a, b) = (hulls(&bytes).unwrap(), hulls(&bytes.clone()).unwrap());
        assert!(Arc::ptr_eq(&a, &b));
        let made = a.shape([1.0; 3]).unwrap();
        assert!(Arc::ptr_eq(&made.0, &b.shape([1.0; 3]).unwrap().0));
        assert!(!Arc::ptr_eq(&made.0, &b.shape([2.0; 3]).unwrap().0));
    }

    /// Far away it is only its box; near, what the engine's own shape is.
    #[test]
    fn a_union_is_made_once_something_asks_what_it_looks_like() {
        let bytes = blob(7, 41, &[tetra(3.0), tetra(11.0)]);
        let scale = [2.0, 0.5, 1.5];
        let union = hulls(&bytes).unwrap();
        let lazy = Arc::new(Pieces::new(union.clone(), scale).unwrap());
        let shape = SharedShape(lazy.clone());
        let hulls = (union.solid())
            .map(|hull| {
                (
                    Pose::IDENTITY,
                    SharedShape::new(fitted(hull, scale).unwrap()),
                )
            })
            .collect();
        let whole = SharedShape::compound(hulls);
        let at = Pose::from_parts(Vector::new(3.0, 1.0, 2.0), Rotation::from_rotation_y(0.7));
        assert_eq!(shape.compute_aabb(&at), whole.compute_aabb(&at));
        assert_eq!(shape.ccd_thickness(), whole.ccd_thickness());
        let spheres = [&shape, &whole].map(|shape| shape.compute_local_bounding_sphere());
        assert_eq!(spheres[0], spheres[1]);
        assert!(!lazy.is_made());
        let ray = Ray::new(Vector::new(6.4, 5.0, 0.3), Vector::new(0.0, -1.0, 0.0));
        let hit = shape.cast_local_ray(&ray, 100.0, true);
        assert_eq!(hit, whole.cast_local_ray(&ray, 100.0, true));
        assert!(lazy.is_made());
        let near = |shape: &SharedShape| {
            let ball = SharedShape::ball(0.4);
            let there = Pose::from_translation(Vector::new(6.4, 0.6, 0.3));
            rapier3d::parry::query::contact(&Pose::IDENTITY, &**shape, &there, &*ball, 5.0).unwrap()
        };
        assert_eq!(near(&shape), near(&whole));
    }

    #[test]
    fn a_block_or_a_cut_blob_is_a_box() {
        let mut block = MAGIC.to_vec();
        block.extend([0, 0, 0, 0]);
        block.extend(b"BLOCK");
        assert!(hulls(&block).is_none());
        assert_eq!(Saved::read(&block), Some(Saved::Box));
        let whole = blob(7, 41, &[tetra(0.0)]);
        assert!(hulls(&whole[..whole.len() - 6]).is_none());
    }
}
