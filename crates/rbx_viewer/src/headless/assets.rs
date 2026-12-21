//! The streaming half of [`Headless`]: folding a landed asset into the
//! picture once one arrives from the background pool an edit or a load asked
//! it to fetch (see `headless::changes::Patcher::request_assets_of` and
//! `Loaded::resolve` for the asking and joining halves).
//!
//! # Why the swap-in is a rebuild and not a per-instance sync
//!
//! An asset does not reach one instance. A landed mesh suppresses a part's
//! box, which takes that part's `Decal`s out of the plan; a landed material
//! pack changes every layer that shares it and resizes the texture arrays; a
//! landed sky panel changes the environment probe every pass binds. Doing each
//! of those by hand would be five partial answers where
//! [`crate::renderer::Renderer::rebuild`] is one whole one, and the rebuild is
//! not the expensive thing here anyway: it keeps the device, its pipelines and
//! every upload whose invalidation key says the new scene would upload it
//! identically, so what it actually uploads for one landed asset is that one
//! asset. On the 16k-instance fixture it is about thirty milliseconds, paid
//! once per batch of landings rather than once per landing, and never on the
//! path of the edit that asked.

use std::time::{Duration, Instant};

use rbx_assets::AssetRef;

use super::Headless;

/// How long a swap-in waits to collect more landings before rebuilding.
///
/// A cold load's several hundred assets arrive over a second or two on six
/// workers; folding each in the tick it arrives would mean a rebuild every few
/// milliseconds, all of them thrown away by the next. Ten a second is enough
/// that a place fills in visibly while it loads, and few enough that the
/// rebuilds are a fraction of one core. A landing that empties the queue is
/// never held back by it: the last one is what completes the picture.
const SWAP_INTERVAL: Duration = Duration::from_millis(100);

/// A swap-in this long or longer is one the frames around it feel.
const HEAVY_SWAP: Duration = Duration::from_millis(20);

/// How many times its own length a heavy swap-in leaves before the next.
///
/// A swap-in resolves every mesh of the place again and uploads the scene
/// again, so its cost is the place's, not the landing's: a few milliseconds
/// on most, a quarter of a second on one with tens of thousands of meshes,
/// where ten a second, or one a tick once nothing is in flight, left the
/// thread doing nothing else while a character's assets came in. Spaced by
/// their own cost, they take a ninth of the thread at most whatever the
/// place, and a light one is not spaced at all.
const SWAP_REST: u32 = 8;

/// How long after a swap-in that took `cost` the next one waits, `last`
/// being whether nothing else is in flight.
fn swap_wait(cost: Duration, last: bool) -> Duration {
    let rest = if cost >= HEAVY_SWAP {
        cost * SWAP_REST
    } else {
        Duration::ZERO
    };
    if last {
        rest
    } else {
        rest.max(SWAP_INTERVAL)
    }
}

impl Headless {
    /// Collects everything the background pool has finished, and folds it into
    /// the picture once a swap-in is due. `true` when the frame changed.
    pub(super) fn take_landed_assets(&mut self) -> bool {
        let settled = self.resident.poll();
        self.warnings.extend(settled.warnings);
        self.landed.extend(settled.references);
        if self.landed.is_empty() {
            return self.redress();
        }
        // Everything is in: this is the landing that finishes the place, and
        // holding it back would leave the last assets out of the picture for
        // another tenth of a second for no reason.
        let last = self.resident.in_flight() == 0;
        if self.swapped.elapsed() < swap_wait(self.swap_cost, last) {
            return false;
        }

        let landed = std::mem::take(&mut self.landed);
        // A fetch cannot be cancelled, so a `MeshId` typed, corrected and
        // typed again leaves a result arriving for a reference nothing names
        // any more. It stays filed in the `Resident`: the next place to name
        // it gets it free, and costs nothing else. The throttle is not
        // touched on the way out: nothing was swapped in, so the next batch
        // that matters must not be held back on this one's account.
        if !self.loaded.wants_any(&landed) {
            return self.redress();
        }

        let began = Instant::now();
        // Clothing owed a join takes the whole resolve, which covers what
        // landed too.
        let warnings = match std::mem::take(&mut self.clothing_owed) {
            true => self.loaded.resolve(&mut self.resident),
            false => self.loaded.resolve_landed(&mut self.resident, &landed),
        };
        for warning in warnings {
            if !self.warnings.contains(&warning) {
                self.warnings.push(warning);
            }
        }
        self.offscreen.reload(self.loaded.world(), &self.view);
        self.uploaded_material_layers = self.loaded.scene().materials().layers();
        self.meshes_changed = true;
        // Counted from the swap's end: the rest is time given to frames.
        self.swapped = Instant::now();
        self.swap_cost = self.swapped.duration_since(began);
        true
    }

    /// Joins the clothing a patch left owed (see `clothing_owed`) once the
    /// last swap-in has rested as long as its cost asks. On a place with a
    /// crowd of dressed characters spawning, that join is the whole place's
    /// resolve and upload on every batch, and run back to back it held the
    /// render thread for seconds, frames and `screen_capture` with it.
    /// `true` when the frame changed.
    pub(super) fn redress(&mut self) -> bool {
        if !self.clothing_owed || self.swapped.elapsed() < swap_wait(self.swap_cost, true) {
            return false;
        }
        self.clothing_owed = false;
        let began = Instant::now();
        let _ = self.loaded.resolve(&mut self.resident);
        self.offscreen.reload(self.loaded.world(), &self.view);
        self.uploaded_material_layers = self.loaded.scene().materials().layers();
        self.meshes_changed = true;
        self.swapped = Instant::now();
        self.swap_cost = self.swapped.duration_since(began);
        true
    }

    /// Drops what one asset reference decoded to, so the next edit naming it
    /// fetches and decodes it again.
    ///
    /// For the benchmark harness alone: it is how "an edit naming an asset
    /// this session has never seen" is staged against a fixture whose assets
    /// are all in the on-disk cache, without evicting that cache and measuring
    /// a download instead of the path under test. Nothing in the editor calls
    /// this, and nothing should.
    #[doc(hidden)]
    pub fn forget_asset(&mut self, reference: &str) {
        let Ok(reference) = AssetRef::parse(reference) else {
            return;
        };
        self.resident.forget(&reference);
    }

    /// How many asset fetches are still running: the harness's cue that a
    /// streamed load has finished arriving, and an idle host's cue that
    /// [`Headless::tick`] still has something to collect, so it can stop
    /// ticking once this reaches zero. Landings held back for their swap-in
    /// (see [`SWAP_REST`]) count as one more, and so does clothing waiting
    /// for its join: they are not in the picture yet, and only another tick
    /// puts them there.
    pub fn assets_in_flight(&self) -> usize {
        self.resident.in_flight()
            + usize::from(!self.landed.is_empty())
            + usize::from(self.clothing_owed)
    }

    /// [`Headless::tick`]'s asset half on its own, without advancing the
    /// camera: `true` when a landing was folded into the picture.
    ///
    /// For the benchmark, which times how long a requested asset takes to
    /// reach a frame and cannot have the orbit camera moving underneath that
    /// measurement, and for a host that only draws GUI (`render_gui`) and
    /// has no camera whose motion would mean anything. Everything else
    /// should tick.
    pub fn swap_assets(&mut self) -> bool {
        self.take_landed_assets()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_swap_in_is_spaced_as_before_and_a_heavy_one_by_its_own_cost() {
        let ms = Duration::from_millis;
        // Light: ten a second while more is coming, at once for the last.
        assert_eq!(swap_wait(ms(3), false), SWAP_INTERVAL);
        assert_eq!(swap_wait(ms(3), true), Duration::ZERO);
        // Heavy: whatever is in flight, the thread keeps eight parts in
        // nine for its frames.
        assert_eq!(swap_wait(ms(250), false), ms(2000));
        assert_eq!(swap_wait(ms(250), true), ms(2000));
        assert_eq!(swap_wait(ms(20), false), ms(160));
    }
}
