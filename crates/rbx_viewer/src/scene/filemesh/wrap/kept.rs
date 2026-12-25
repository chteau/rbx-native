//! What each character's clothing was fitted to, kept for the next resolve.
//!
//! Every asset that lands and every garment a script changes resolves the
//! place's file meshes again, and the fit is by far the slowest part of that:
//! with forty dressed characters it held the render thread for a quarter of a
//! second, every couple of seconds. It only depends on the garments, the body
//! and how they stand to one another, so a character none of that changed for
//! takes the fit it had.

use crate::hash::FastMap;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard};

use glam::Mat4;
use rbx_assets::AssetRef;

use super::{Hsr, HsrSource, Wrapped};
use crate::scene::filemesh::Entry;

/// How many resolves a fit nobody asked for outlives.
const PASSES: u64 = 16;
/// How far apart, in studs or units of rotation, two placements may be and
/// still be the same: less than a garment's lift over the layer below, more
/// than a character's walk across the map rounds off.
const NEAR: f32 = 0.003;

/// What a fit is made from: the garments, the body and their meshes as one
/// number, and where each stands from the first garment.
pub(super) struct Print {
    made_of: u64,
    places: Vec<f32>,
}

impl Print {
    fn is(&self, other: &Print) -> bool {
        let near = |(a, b): (&f32, &f32)| (a - b).abs() <= NEAR;
        self.places.len() == other.places.len() && self.places.iter().zip(&other.places).all(near)
    }
}

struct Fit {
    print: Print,
    used: u64,
    fitted: Arc<Wrapped>,
}

#[derive(Default)]
struct Fits {
    pass: u64,
    /// By [`Print::made_of`].
    known: FastMap<u64, Vec<Fit>>,
}

/// Shared by the clones of a plan.
#[derive(Default, Clone)]
pub(crate) struct Kept(Arc<Mutex<Fits>>);

impl Kept {
    fn fits(&self) -> MutexGuard<'_, Fits> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts a resolve, letting go of what the last ones had no use for.
    pub(in crate::scene::filemesh) fn pass(&self) {
        let mut fits = self.fits();
        fits.pass += 1;
        let pass = fits.pass;
        fits.known.retain(|_, same| {
            same.retain(|fit| pass - fit.used <= PASSES);
            !same.is_empty()
        });
    }

    pub(super) fn get_or(&self, print: Print, fit: impl FnOnce() -> Wrapped) -> Arc<Wrapped> {
        let mut fits = self.fits();
        let pass = fits.pass;
        let same = fits.known.get_mut(&print.made_of);
        if let Some(known) = same.and_then(|same| same.iter_mut().find(|f| f.print.is(&print))) {
            known.used = pass;
            return known.fitted.clone();
        }
        drop(fits);
        let fitted = Arc::new(fit());
        let made_of = print.made_of;
        let new = Fit {
            print,
            used: pass,
            fitted: fitted.clone(),
        };
        self.fits().known.entry(made_of).or_default().push(new);
        fitted
    }
}

/// What `worn`'s fit is made from. Where the parts stand is read from the
/// first garment, so a character that walked away keeps its fit.
pub(super) fn print(
    worn: &[&Entry],
    meshes: &HashMap<AssetRef, Arc<rbx_mesh::SkinnedMesh>>,
    surfaces: &HashMap<AssetRef, Arc<Hsr>>,
) -> Print {
    let mut into = DefaultHasher::new();
    let mut places = Vec::new();
    let mut place = |at: Mat4| places.extend(at.to_cols_array());
    let mesh = |into: &mut DefaultHasher, asset: &AssetRef| {
        asset.hash(into);
        meshes.get(asset).map(Arc::as_ptr).hash(into);
    };
    let hidden = |into: &mut DefaultHasher, source: &Option<HsrSource>| {
        let data = source.as_ref().and_then(|source| source.get(surfaces));
        data.map(std::ptr::from_ref).hash(into);
    };
    let from = worn
        .first()
        .map_or(Mat4::IDENTITY, |entry| entry.fit.frame());
    let back = from.inverse();
    for entry in worn {
        let Some(wrap) = entry.wrap.as_ref() else {
            continue;
        };
        entry.referent.hash(&mut into);
        mesh(&mut into, &entry.mesh);
        entry.fit.hash_shape(&mut into);
        place(back * entry.fit.frame());
        mesh(&mut into, &wrap.reference);
        place(wrap.origin);
        if let Some((outer, origin)) = &wrap.outer {
            mesh(&mut into, outer);
            place(*origin);
        }
        wrap.order.to_bits().hash(&mut into);
        wrap.reskin.hash(&mut into);
        wrap.bind.is_some().hash(&mut into);
        if let Some(bind) = wrap.bind {
            place(back * bind.world() * from);
        }
        hidden(&mut into, &wrap.hsr);
        for target in &wrap.targets {
            target.referent.hash(&mut into);
            target.part.hash(&mut into);
            mesh(&mut into, &target.cage);
            mesh(&mut into, &target.mesh);
            place(target.origin);
            target.fit.hash_shape(&mut into);
            place(back * target.fit.frame());
            hidden(&mut into, &target.hsr);
        }
    }
    Print {
        made_of: into.finish(),
        places,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fit_is_made_once_and_let_go_when_nobody_asks() {
        let kept = Kept::default();
        let made = std::cell::Cell::new(0);
        let ask = |made_of, at: f32| {
            kept.pass();
            let places = vec![at];
            kept.get_or(Print { made_of, places }, || {
                made.set(made.get() + 1);
                Wrapped::default()
            });
            made.get()
        };
        assert_eq!(ask(1, 5.0), 1);
        assert_eq!(ask(1, 5.001), 1, "the same but for rounding");
        assert_eq!(ask(1, 5.1), 2, "the body changed");
        for _ in 0..=PASSES {
            assert_eq!(ask(2, 5.0), 3);
        }
        assert_eq!(ask(1, 5.0), 4);
    }
}
