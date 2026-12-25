//! Getting the GPU ready for a quality level nobody has asked for yet.

use rbx_dom::WeakDom;

use super::Headless;
use crate::load::{Loaded, Resident, Toggles};
use crate::quality::{QualityLevel, QualityProfile, LEAN};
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

/// Whether a view at `level` may soon cross between the lean shaders and the
/// full ones. One at the bottom stays there more often than not, on a machine
/// with better uses for its cores.
fn look_due(level: u8) -> bool {
    (LEAN - 1..=LEAN + NEAR).contains(&level)
}

/// The profile of `level` as the pipelines see it: the features that add
/// passes or allocate maps are off this low, and so not compiled either.
fn bare(level: u8) -> QualityProfile {
    QualityLevel::Level(level).profile()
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
    ///
    /// The switch at `quality::LEAN` compiles the surfaces alone, and is
    /// seen to the same way as a view comes near it.
    pub fn warm_levels(&mut self) -> bool {
        let level = self.drawn_level();
        let now = self.profile();
        if !self.look_warmed && look_due(level) {
            self.look_warmed = true;
            let other = if now.lean { LEAN + 1 } else { LEAN };
            self.warm(vec![QualityProfile {
                msaa_samples: now.msaa_samples,
                ..bare(other)
            }]);
        }
        let levels = 1..=self.rung.level;
        let bands = &self.calibration.quality_bands;
        let first = levels
            .clone()
            .find(|&level| QualityLevel::Level(level).profile_in(bands).msaa_samples > 1);
        if first.is_some_and(|first| !due(level, first)) {
            return false;
        }
        let now = now.msaa_samples;
        let Some(other) = levels
            .map(|level| QualityLevel::Level(level).profile().msaa_samples)
            .find(|&samples| samples != now)
        else {
            return self.look_warmed;
        };
        let full = QualityProfile {
            msaa_samples: other,
            ..bare(LEAN + 1)
        };
        // This high, a fall may end on either side of the lean switch.
        let mut profiles = vec![full];
        if !self.look_warmed {
            self.look_warmed = true;
            profiles.push(bare(LEAN));
        }
        self.warm(profiles);
        true
    }

    /// Compiles what each of `profiles` draws with, on a thread of its own.
    fn warm(&self, profiles: Vec<QualityProfile>) {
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
            for profile in &profiles {
                let mut renderer = Renderer::new(&device, &queue, format, empty.world(), profile);
                renderer.expect_sky(&device);
            }
        };
        // Without the thread the switch compiles them, as it always could.
        let _ = std::thread::Builder::new()
            .name("rbxview-warm".into())
            .spawn(compile);
    }
}

#[cfg(test)]
mod tests {
    use super::{bare, due, look_due, LEAN};

    #[test]
    fn the_other_sample_count_waits_until_the_switch_is_near() {
        assert!(due(21, 16), "coming down happens in one leap");
        assert!(due(16, 16));
        assert!(due(8, 16));
        assert!(!due(7, 16));
        assert!(!due(1, 16));
    }

    #[test]
    fn the_lean_switch_is_compiled_from_the_step_before_it() {
        assert!(!look_due(1), "most views at the bottom stay there");
        assert!(look_due(LEAN - 1));
        assert!(look_due(LEAN + 1));
        assert!(!look_due(21), "the other switch sees to it");
        assert!(bare(LEAN).lean && !bare(LEAN + 1).lean);
    }
}
