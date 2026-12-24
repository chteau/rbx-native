//! A particle emitter's `Emit(count)` and `Clear()` outside a run, 3D and
//! 2D. Neither touches the DOM: they act on the particles a renderer is
//! running, so a call is queued here for the host to hand on
//! (`rbx_viewer::particle_burst` and `gui_particle_burst`).

use std::sync::Mutex;

use rbx_dom::Ref;

/// `Emit`'s count when none is given.
pub(crate) const DEFAULT_COUNT: u32 = 16;

type Bursts = Vec<(Ref, Option<u32>)>;

/// `ParticleEmitter`s in the world.
static WORLD: Mutex<Bursts> = Mutex::new(Vec::new());
/// `ParticleEmitter2D`s on a screen.
static SCREEN: Mutex<Bursts> = Mutex::new(Vec::new());

fn queue(class: &str) -> Option<&'static Mutex<Bursts>> {
    match class {
        "ParticleEmitter" => Some(&WORLD),
        "ParticleEmitter2D" => Some(&SCREEN),
        _ => None,
    }
}

pub(crate) fn emits(class: &str) -> bool {
    queue(class).is_some()
}

pub(crate) fn push(class: &str, emitter: Ref, burst: Option<u32>) {
    if let Some(Ok(mut queue)) = queue(class).map(Mutex::lock) {
        queue.push((emitter, burst));
    }
}

fn take(queue: &Mutex<Bursts>) -> Bursts {
    queue
        .lock()
        .map(|mut queue| std::mem::take(&mut *queue))
        .unwrap_or_default()
}

/// Every `Emit(count)` (`Some`) and `Clear()` (`None`) scripts made on a
/// `ParticleEmitter2D` since the last call, oldest first.
pub fn take_particle_bursts() -> Bursts {
    take(&SCREEN)
}

/// The same for the `ParticleEmitter`s in the world.
pub fn take_world_particle_bursts() -> Bursts {
    take(&WORLD)
}
