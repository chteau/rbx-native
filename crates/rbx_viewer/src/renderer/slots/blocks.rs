//! One sphere round each stretch of a buffer's instances: what a cull test
//! asks about first, so most of a big place is ruled out a stretch at a
//! time rather than an instance at a time, every frame, for every map.

use std::ops::Range;

use glam::Vec3;

use super::super::cull::Sphere;

/// How many instances one sphere stands for. Instances sit in the buffer in
/// the order of the place's tree, where neighbours are mostly near each other.
const BLOCK: usize = 32;

/// What rides beside each record of a buffer.
pub(in crate::renderer) trait Side: Copy {
    /// Where the record draws, for a buffer that is culled by it.
    fn reach(&self) -> Option<Sphere> {
        None
    }
}

impl Side for () {}

impl Side for Sphere {
    fn reach(&self) -> Option<Sphere> {
        Some(*self)
    }
}

/// The spheres of one buffer, brought in step with it before each frame.
#[derive(Default)]
pub(super) struct Blocks {
    /// `None` for a block that holds something with no bounds.
    spheres: Vec<Option<Sphere>>,
    /// Whether each is behind the records, and which are.
    stale: Vec<bool>,
    owed: Vec<usize>,
}

impl Blocks {
    pub(super) fn of<S: Side>(sides: &[S]) -> Self {
        let mut blocks = Blocks::default();
        for offset in (0..sides.len()).step_by(BLOCK) {
            blocks.mark(offset);
        }
        blocks.settle(sides);
        blocks
    }

    /// The record at `offset` is another one, or moved. One that is only
    /// gone needs no word: a sphere too wide rules out less, never more.
    pub(super) fn mark(&mut self, offset: usize) {
        let block = offset / BLOCK;
        if block >= self.stale.len() {
            self.stale.resize(block + 1, false);
            self.spheres.resize(block + 1, None);
        }
        if !std::mem::replace(&mut self.stale[block], true) {
            self.owed.push(block);
        }
    }

    pub(super) fn settle<S: Side>(&mut self, sides: &[S]) {
        for block in self.owed.drain(..) {
            self.stale[block] = false;
            let start = (block * BLOCK).min(sides.len());
            let end = (start + BLOCK).min(sides.len());
            self.spheres[block] = around(&sides[start..end]);
        }
    }

    /// [`super::super::cull::visible_runs`] over `sides`, a block that
    /// `visible` rules out as one skipped whole. That takes a test that
    /// never passes a sphere where it fails one holding it, which any test
    /// of a sphere against a volume is.
    pub(super) fn visible_runs<S: Side>(
        &self,
        sides: &[S],
        visible: impl Fn(Vec3, f32) -> bool,
    ) -> Vec<Range<u32>> {
        let mut runs: Vec<Range<u32>> = Vec::new();
        for (block, held) in sides.chunks(BLOCK).enumerate() {
            let around = match self.stale.get(block) {
                Some(false) => self.spheres[block],
                _ => None,
            };
            if around.is_some_and(|(center, radius)| !visible(center, radius)) {
                continue;
            }
            for (at, side) in held.iter().enumerate() {
                if side.reach().is_some_and(|(c, r)| !visible(c, r)) {
                    continue;
                }
                let index = (block * BLOCK + at) as u32;
                match runs.last_mut() {
                    Some(run) if run.end == index => run.end += 1,
                    _ => runs.push(index..index + 1),
                }
            }
        }
        runs
    }
}

/// A sphere holding every one of `sides`' own, a little wider than it has to
/// be: a test rounds, and must not rule this one out over a member it would
/// have let through.
fn around<S: Side>(sides: &[S]) -> Option<Sphere> {
    let spheres = || sides.iter().map(|side| side.reach());
    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for sphere in spheres() {
        let (center, _) = sphere?;
        low = low.min(center);
        high = high.max(center);
    }
    let middle = (low + high) * 0.5;
    let mut radius = 0.0f32;
    for (center, reach) in spheres().flatten() {
        radius = radius.max(center.distance(middle) + reach);
    }
    let slack = 1e-2 + radius * 1e-4 + middle.abs().max_element() * 1e-5;
    (middle.is_finite() && radius.is_finite()).then_some((middle, radius + slack))
}

#[cfg(test)]
mod tests {
    use super::super::super::cull::visible_runs;
    use super::*;

    fn sphere(seed: u32) -> Sphere {
        let at = |n: u32| ((seed.wrapping_mul(2_654_435_761) >> n) % 400) as f32 - 200.0;
        (Vec3::new(at(3), at(9), at(17)), (seed % 7) as f32)
    }

    /// Spheres near the origin, and spheres on one side of a plane.
    fn tests() -> [fn(Vec3, f32) -> bool; 3] {
        [
            |center, radius| center.length() - radius < 90.0,
            |center, radius| center.dot(Vec3::new(0.6, 0.0, 0.8)) >= 120.0 - radius,
            |_, _| false,
        ]
    }

    fn check(blocks: &Blocks, sides: &[Sphere]) {
        for visible in tests() {
            let one_by_one = visible_runs(sides.len() as u32, |index| {
                let (center, radius) = sides[index as usize];
                visible(center, radius)
            });
            assert_eq!(blocks.visible_runs(sides, visible), one_by_one);
        }
    }

    // Whatever is moved, added and taken out between two frames, the runs
    // are those of asking about every instance.
    #[test]
    fn the_runs_are_those_of_testing_every_instance() {
        let mut sides: Vec<Sphere> = (0..200).map(sphere).collect();
        // One stretch that is all in one place, for a block to be skipped.
        for side in &mut sides[64..128] {
            side.0 = Vec3::splat(-150.0);
        }
        let mut blocks = Blocks::of(&sides);
        check(&blocks, &sides);
        for step in 0..300u32 {
            let offset = (step as usize * 37) % sides.len();
            match step % 3 {
                0 => {
                    sides[offset] = sphere(step + 1000);
                    blocks.mark(offset);
                }
                1 => {
                    sides.push(sphere(step + 5000));
                    blocks.mark(sides.len() - 1);
                }
                _ => {
                    sides.swap_remove(offset);
                    if offset < sides.len() {
                        blocks.mark(offset);
                    }
                }
            }
            // Before it is settled too: a block that is behind rules out
            // nothing.
            check(&blocks, &sides);
            if step % 4 == 0 {
                blocks.settle(&sides);
                check(&blocks, &sides);
            }
        }
        check(&Blocks::of::<Sphere>(&[]), &[]);
    }

    #[test]
    fn a_block_with_something_that_may_be_anywhere_is_never_skipped() {
        let mut sides = vec![(Vec3::splat(500.0), 1.0); 40];
        sides[3] = (Vec3::ZERO, f32::INFINITY);
        let blocks = Blocks::of(&sides);
        let near = |center: Vec3, radius: f32| center.length() - radius < 90.0;
        assert_eq!(blocks.visible_runs(&sides, near), vec![3..4]);
    }
}
