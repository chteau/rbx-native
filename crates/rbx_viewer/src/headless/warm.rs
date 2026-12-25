//! Getting the GPU ready for a quality level nobody has asked for yet.

use rbx_dom::WeakDom;

use super::Headless;
use crate::load::{Loaded, Resident, Toggles};
use crate::quality::{QualityLevel, QualityProfile};
use crate::renderer::Renderer;

/// How far under the first multisampled level a view has to be for that switch
/// to be worth preparing: two of the biggest climbs Automatic makes, seconds
/// apart.
const NEAR: u8 = 8;

/// Whether a view at `level` is about to need the other sample count, with
/// multisampling starting at `first`. Above it always: a machine that opened
/// too high comes down in one leap. A weak one down where it belongs never
/// needs it, and has better uses for its two cores while a place opens.
fn due(level: u8, first: u8) -> bool {
    level.saturating_add(NEAR) >= first
}

impl Headless {
    /// Compiles, on a thread of its own, what the picture is drawn with on
    /// the other side of the level where multisampling starts. Every
    /// surface pipeline is built for one sample count, so the switch across
    /// compiles them all, and on a driver that has never seen them that
    /// froze the view for seconds. The driver keeps what it compiled: once
    /// this is done, the switch finds them all there.
    ///
    /// For a host that moves the level by itself while the view is live, to
    /// call at every level until it answers `true`: `false` is too far from
    /// the switch to spend the time yet.
    pub fn warm_levels(&self) -> bool {
        let levels = 1..=self.rung.level;
        let bands = &self.calibration.quality_bands;
        let first = levels
            .clone()
            .find(|&level| QualityLevel::Level(level).profile_in(bands).msaa_samples > 1);
        if first.is_some_and(|first| !due(self.drawn_level(), first)) {
            return false;
        }
        let now = self.profile().msaa_samples;
        let Some(other) = levels
            .map(|level| QualityLevel::Level(level).profile().msaa_samples)
            .find(|&samples| samples != now)
        else {
            return true;
        };
        // The cheapest level but for the samples: no pipeline depends on
        // anything else in it, and it allocates next to nothing.
        let profile = QualityProfile {
            msaa_samples: other,
            ..QualityLevel::Level(1).profile()
        };
        let (device, queue) = self.offscreen.device();
        let (device, queue) = (device.clone(), queue.clone());
        let database = self.database.clone();
        // Nothing to fetch: what is drawn does not decide a pipeline.
        let toggles = Toggles {
            textures: false,
            materials: false,
            ..self.toggles
        };
        let compile = move || {
            let empty = Loaded::from_dom(
                &WeakDom::new(),
                &database,
                toggles,
                &mut Resident::streaming(),
            );
            let Ok(empty) = empty else {
                return;
            };
            let format = crate::capture::readback::format(&device);
            let mut renderer = Renderer::new(&device, &queue, format, empty.world(), &profile);
            renderer.expect_sky(&device);
        };
        // Without the thread the switch compiles them, as it always could.
        let _ = std::thread::Builder::new()
            .name("rbxview-warm".into())
            .spawn(compile);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::due;

    #[test]
    fn the_other_sample_count_waits_until_the_switch_is_near() {
        assert!(due(21, 16), "coming down happens in one leap");
        assert!(due(16, 16));
        assert!(due(8, 16));
        assert!(!due(7, 16));
        assert!(!due(1, 16));
    }
}
