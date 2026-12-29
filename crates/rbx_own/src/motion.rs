//! The moves a character plays, worked out in code and handed over as
//! animation files: ours, and the simple ones of [`Look::Classic`].

use rbx_animation::{Clip, Priority};
use rbx_dom::WeakDom;

use crate::{Look, OWN_PREFIX};

mod act;
mod classic;
mod curve;
mod dance;
mod face;
mod gait;
mod pose;
mod stand;

use pose::{Moves, Pose};

const FOLDER: &str = "animations/";

/// A clip before it is keyed.
struct Motion {
    /// Seconds.
    long: f32,
    looped: bool,
    /// Keys a second: the joints go straight from one to the next.
    keys: f32,
    moves: Moves,
    pose: Box<dyn Fn(f32) -> Pose>,
}

fn motion(state: &str, variant: usize) -> Option<Motion> {
    let of = |long, looped, keys, pose: Box<dyn Fn(f32) -> Pose>| Motion {
        long,
        looped,
        keys,
        moves: Moves::Everything,
        pose,
    };
    let looped = |long, keys, pose: fn(f32) -> Pose| of(long, true, keys, Box::new(pose));
    let once = |long, pose: fn(f32) -> Pose| of(long, false, 30., Box::new(pose));
    let step = |gait: &'static gait::Gait| {
        let pose = |t: f32| gait.pose(t / gait.lap);
        of(gait.lap, true, 50., Box::new(pose))
    };
    let dance = |pose| of(dance::DANCE, true, 24., pose);
    let motion = match (state, variant) {
        ("idle", 0) => looped(stand::IDLE, 10., stand::idle),
        ("idle", _) => looped(stand::LOOK_AROUND, 20., stand::look_around),
        ("walk", _) => step(&gait::WALK),
        ("run", _) => step(&gait::RUN),
        ("jump", _) => once(stand::JUMP, stand::jump),
        ("fall", _) => looped(stand::FALL, 20., stand::fall),
        ("climb", _) => looped(stand::CLIMB, 30., stand::climb),
        ("swim", _) => looped(stand::SWIM, 30., stand::swim),
        ("swimidle", _) => looped(stand::TREAD, 20., stand::swim_idle),
        ("sit", _) => looped(stand::SIT, 5., stand::sit),
        ("toolnone", _) => Motion {
            moves: Moves::RightArm,
            ..looped(act::HOLD, 5., act::hold)
        },
        ("toolslash", _) => Motion {
            moves: Moves::RightArmAndChest,
            ..once(act::SLASH, act::slash)
        },
        ("toollunge", _) => Motion {
            moves: Moves::RightArmAndChest,
            ..once(act::LUNGE, act::lunge)
        },
        ("wave", _) => once(act::WAVE, act::hello),
        ("point", _) => once(act::POINT, act::point),
        ("cheer", _) => once(act::CHEER, act::cheer),
        ("laugh", _) => once(act::LAUGH, act::laugh),
        ("dance", v) => dance(Box::new(dance::two_step(v))),
        ("dance2", v) => dance(Box::new(dance::knees_up(v))),
        ("dance3", v) => dance(Box::new(dance::body_wave(v))),
        ("mood", _) => Motion {
            moves: Moves::Face,
            ..looped(face::MOOD, 25., face::mood)
        },
        _ => return None,
    };
    Some(motion)
}

/// The motion of `look` for a state of the `Animate` script (`walk`,
/// `idle`, ...) and which of its variants, counted from 0, on an R15 or an
/// R6 rig. The classic look has none for the emotes.
pub fn clip(look: Look, state: &str, variant: usize, r15: bool) -> Option<Clip> {
    if look == Look::Classic {
        return classic::clip(state, r15);
    }
    let motion = motion(state, variant)?;
    let steps = (motion.long * motion.keys).ceil().max(1.) as usize;
    let keyframes = (0..=steps)
        .map(|i| {
            let time = i as f32 / steps as f32 * motion.long;
            // A loop's last key is its first, to the bit.
            let at = if motion.looped && i == steps {
                0.
            } else {
                time
            };
            pose::keyframe(time, &(motion.pose)(at), r15, motion.moves)
        })
        .collect();
    Some(Clip {
        name: state.to_owned(),
        looped: motion.looped,
        priority: Priority::Core,
        keyframes,
    })
}

/// [`clip`] as the model file an animation asset is.
pub(crate) fn model(look: Look, state: &str, variant: usize, r15: bool) -> Option<Vec<u8>> {
    let clip = clip(look, state, variant, r15)?;
    let mut dom = WeakDom::new();
    rbx_animation::sequence::write(&mut dom, None, &clip, None);
    rbx_binary::serialize(&dom).ok()
}

/// Where our own motion answers, inside `rbxasset://`.
pub(crate) fn path(state: &str, variant: usize, r15: bool) -> String {
    let rig = if r15 { "r15" } else { "r6" };
    let number = match variant {
        0 => String::new(),
        n => format!("-{}", n + 1),
    };
    format!("{OWN_PREFIX}{FOLDER}{rig}/{state}{number}.rbxm")
}

/// The file at `path`, given from [`OWN_PREFIX`] on.
pub(crate) fn file(path: &str) -> Option<Vec<u8>> {
    let path = path.to_ascii_lowercase();
    let (rig, name) = path.strip_prefix(FOLDER)?.split_once('/')?;
    let r15 = match rig {
        "r15" => true,
        "r6" => false,
        _ => return None,
    };
    let name = name.strip_suffix(".rbxm")?;
    let (state, variant) = match name.split_once('-') {
        Some((state, number)) => (state, number.parse::<usize>().ok()?.checked_sub(1)?),
        None => (name, 0),
    };
    model(Look::RbxNative, state, variant, r15)
}

#[cfg(test)]
mod tests;
