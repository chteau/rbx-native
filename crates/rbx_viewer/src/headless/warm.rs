//! Getting the GPU ready for a quality level nobody has asked for yet.

use rbx_dom::WeakDom;

use super::Headless;
use crate::load::{Loaded, Resident, Toggles};
use crate::quality::{QualityLevel, QualityProfile};
use crate::renderer::Renderer;

impl Headless {
    /// Compiles, on a thread of its own, what the picture is drawn with on
    /// the other side of the level where multisampling starts. Every
    /// surface pipeline is built for one sample count, so the switch across
    /// compiles them all, and on a driver that has never seen them that
    /// froze the view for seconds. The driver keeps what it compiled: once
    /// this is done, the switch finds them all there.
    ///
    /// For a host that moves the level by itself while the view is live.
    pub fn warm_levels(&self) {
        let levels = 1..=self.rung.level;
        let now = self.profile().msaa_samples;
        let Some(other) = levels
            .map(|level| QualityLevel::Level(level).profile().msaa_samples)
            .find(|&samples| samples != now)
        else {
            return;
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
    }
}
