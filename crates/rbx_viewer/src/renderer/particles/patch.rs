//! The Properties-panel fast path for a `ParticleEmitter` edit: swapping the
//! static definitions under the running simulations, keeping every texture
//! [`Particles::new`] uploaded and every particle already in the air.

use crate::hash::FastMap;
use rbx_assets::AssetRef;
use rbx_dom::Ref;

use super::{Live, Particles};
use crate::load::Answered;
use crate::quality::QualityProfile;
use crate::scene::{Emitter, Simulation};

impl Particles {
    /// Replaces the emitter set with `emitters`: the scene's freshly
    /// re-planned list (see `Scene::replan_effect`), keeping the running
    /// simulation of every emitter still present, so a `Rate` or `Color`
    /// edit changes what the next frame spawns rather than restarting the
    /// effect. One that just appeared starts with nothing in the air, as in
    /// Studio.
    ///
    /// An emitter whose texture failed is dropped, exactly as at load. One
    /// whose texture is still on its way runs unseen: a `Texture` edit has
    /// already asked the loader for it, and [`Particles::land`] follows.
    pub(in crate::renderer) fn replace(&mut self, emitters: &[Emitter]) {
        if !self.enabled {
            return;
        }
        let previous = std::mem::take(&mut self.live);
        self.live = carry_over(previous, emitters, |texture| self.texture_of(texture));
    }

    /// Takes the images that landed since, and leaves everything running:
    /// one emitter's texture coming in must not restart the others.
    pub(in crate::renderer) fn land(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        emitters: &[Emitter],
        images: &Answered,
        quality: &QualityProfile,
    ) {
        if self.enabled {
            self.take_images(device, queue, emitters, images, quality);
            // Pairs of layer images may resolve now that didn't before.
            self.layer_sets.clear();
            self.replace(emitters);
        }
    }
}

/// [`Particles::replace`]'s pure half: every emitter in `emitters` whose
/// texture has not failed, paired with its own simulation out of `previous`
/// where its referent was already live, and with an empty one otherwise.
/// `slot` is [`Particles::texture_of`].
fn carry_over(
    previous: Vec<Live>,
    emitters: &[Emitter],
    slot: impl Fn(&AssetRef) -> Option<Option<usize>>,
) -> Vec<Live> {
    let mut running: FastMap<(Ref, u8), Live> = previous
        .into_iter()
        .map(|live| (live.emitter.id(), live))
        .collect();
    emitters
        .iter()
        .filter_map(|emitter| {
            let texture = slot(&emitter.texture)?;
            let layers = super::layer_key(emitter, |image| slot(image).flatten());
            let simulation = match running.remove(&emitter.id()) {
                Some(live) => live.carried_on(emitter),
                None => Simulation::new(emitter.seed),
            };
            Some(Live {
                emitter: emitter.clone(),
                simulation,
                texture,
                layers,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use rbx_assets::AssetRef;
    use rbx_dom::Ref;

    use super::super::tests::emitter;
    use super::*;

    fn busy_emitter(referent: u32) -> Emitter {
        Emitter {
            rate: 50.0,
            cap: 100,
            referent: Ref::new(referent),
            ..emitter(AssetRef::Id(1))
        }
    }

    // A `Rate` edit must not restart the effect: the particles already in the
    // air belong to the same emitter and keep flying under the new definition.
    #[test]
    fn a_surviving_emitter_keeps_its_particles_in_the_air() {
        let emitter = busy_emitter(7);
        let mut simulation = Simulation::new(emitter.seed);
        simulation.step(&emitter, 1.0);
        let flying = simulation.len();
        assert!(flying > 0);
        let previous = vec![Live {
            emitter: emitter.clone(),
            simulation,
            texture: Some(3),
            layers: (None, None),
        }];

        let edited = Emitter {
            rate: 1.0,
            ..emitter
        };
        let live = carry_over(previous, &[edited], |_| Some(Some(3)));

        assert_eq!(live.len(), 1);
        assert_eq!(live[0].simulation.len(), flying);
        assert_eq!(live[0].emitter.rate, 1.0);
        assert_eq!(live[0].texture, Some(3));
    }

    // Studio: an emitter put in or turned on has nothing in the air yet.
    #[test]
    fn a_new_emitter_starts_empty() {
        let live = carry_over(Vec::new(), &[busy_emitter(1)], |_| Some(Some(0)));

        assert_eq!(live.len(), 1);
        assert_eq!(live[0].simulation.len(), 0);
    }

    // `Emit` right after `Instance.new`, its texture never seen before.
    #[test]
    fn a_burst_waits_in_the_air_for_its_texture() {
        let emitter = busy_emitter(1);
        let mut live = carry_over(Vec::new(), std::slice::from_ref(&emitter), |_| Some(None));
        assert_eq!(live[0].texture, None);
        live[0].simulation.burst(&emitter, 5);

        let landed = carry_over(live, &[emitter], |_| Some(Some(2)));
        assert_eq!(landed[0].texture, Some(2));
        assert_eq!(landed[0].simulation.len(), 5);
    }

    #[test]
    fn an_emitter_whose_texture_failed_is_dropped_like_at_load() {
        let live = carry_over(Vec::new(), &[busy_emitter(1)], |_| None);

        assert!(live.is_empty());
    }

    // The referent, not the list position, is what identifies an emitter: a
    // disabled neighbour vanishing from the list must not hand its
    // simulation to the emitter after it.
    #[test]
    fn simulations_follow_referents_not_positions() {
        let first = busy_emitter(1);
        let second = busy_emitter(2);
        let mut kept = Simulation::new(second.seed);
        kept.step(&second, 1.0);
        let flying = kept.len();
        let previous = vec![
            Live {
                emitter: first,
                simulation: Simulation::new(1),
                texture: Some(0),
                layers: (None, None),
            },
            Live {
                emitter: second.clone(),
                simulation: kept,
                texture: Some(0),
                layers: (None, None),
            },
        ];

        let live = carry_over(previous, &[second], |_| Some(Some(0)));

        assert_eq!(live.len(), 1);
        assert_eq!(live[0].emitter.referent, Ref::new(2));
        assert_eq!(live[0].simulation.len(), flying);
    }
}
