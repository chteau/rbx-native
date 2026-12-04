//! How much scene geometry a frame handed the GPU: draw calls and the
//! triangles they cover, the colour passes and the shadow maps apart. What
//! culling is measured by (see `examples/views.rs`); counted on the thread
//! that records the frame, so two renderers on two threads never mix.

use std::cell::Cell;
use std::ops::Range;

/// Draw calls and triangles, for one kind of pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Drawn {
    pub draws: u32,
    pub triangles: u64,
}

/// What the frames recorded since the last [`take`] submitted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Submitted {
    /// The scene's own surfaces: parts, meshes, terrain, decals.
    pub colour: Drawn,
    /// The same geometry drawn again into the sun's and the lights' maps.
    pub shadow: Drawn,
}

thread_local! {
    static SUBMITTED: Cell<Submitted> = const { Cell::new(Submitted {
        colour: Drawn { draws: 0, triangles: 0 },
        shadow: Drawn { draws: 0, triangles: 0 },
    }) };
    static IN_SHADOW: Cell<bool> = const { Cell::new(false) };
}

/// One indexed draw of `indices` indices over `instances`.
pub(super) fn count(indices: u32, instances: Range<u32>) {
    let triangles =
        u64::from(indices / 3) * u64::from(instances.end.saturating_sub(instances.start));
    SUBMITTED.with(|cell| {
        let mut submitted = cell.get();
        let drawn = if IN_SHADOW.get() {
            &mut submitted.shadow
        } else {
            &mut submitted.colour
        };
        drawn.draws += 1;
        drawn.triangles += triangles;
        cell.set(submitted);
    });
}

/// While held, every draw counts as a shadow map's.
pub(super) struct InShadow;

impl InShadow {
    pub(super) fn enter() -> Self {
        IN_SHADOW.set(true);
        InShadow
    }
}

impl Drop for InShadow {
    fn drop(&mut self) {
        IN_SHADOW.set(false);
    }
}

/// What was counted since the last call, and starts again from nothing.
pub(crate) fn take() -> Submitted {
    SUBMITTED.take()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_count_their_instances_triangles_and_shadow_maps_apart() {
        take();
        count(36, 0..10);
        {
            let _shadow = InShadow::enter();
            count(6, 2..5);
        }
        count(3, 4..4);
        assert_eq!(
            take(),
            Submitted {
                colour: Drawn {
                    draws: 2,
                    triangles: 120
                },
                shadow: Drawn {
                    draws: 1,
                    triangles: 6
                },
            }
        );
        assert_eq!(take(), Submitted::default());
    }
}
