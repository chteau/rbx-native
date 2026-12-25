//! An `Animator`: plays several clips at once and blends them into one pose
//! per joint, the way Roblox's does.
//!
//! The blend rule is the one the `AnimationPriority` enum documents. For each
//! joint, tracks are taken from the highest priority down, and evaluation
//! stops once the summed weight reaches 1. Tracks of equal priority blend in
//! proportion to their weights, normalised if they sum past 1. A total under 1
//! leaves the rest to the joint's rest pose, which is why one track at weight
//! 0.5 poses a joint halfway. The fades of `Play`, `Stop` and `AdjustWeight`
//! are linear here. Roblox does not document their curve.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use crate::clip::{Clip, PoseKey, Priority};
use crate::facs::FaceKey;
use crate::frame::Frame;
use crate::sample::sample_keys;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TrackId(u32);

/// What a step of the clock made happen, in the order it happened.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// `AnimationTrack.KeyframeReached`, for a keyframe with its own name.
    KeyframeReached {
        track: TrackId,
        name: String,
    },
    /// `GetMarkerReachedSignal(name)` firing with the marker's value.
    MarkerReached {
        track: TrackId,
        name: String,
        value: String,
    },
    DidLoop(TrackId),
    /// A track that does not loop reached its end.
    Ended(TrackId),
    /// A track's weight reached zero after `Stop`.
    Stopped(TrackId),
}

/// What a clip keys, joint by joint or channel by channel, in name order.
type ByName<K> = Vec<(Arc<str>, Vec<K>)>;

/// A clip as tracks play it, shared by every track playing the same one: a
/// map's dozens of rigs on the same idle each held a copy of it, keys twice.
#[derive(Debug, Default)]
pub struct Prepared {
    clip: Clip,
    /// The clip's keys regrouped per joint, sorted by joint name, each in
    /// time order: [`Animator::pose`] runs for every rig every frame, and
    /// walking every keyframe's pose map for every joint there was most of a
    /// Local Run frame.
    joints: ByName<(f32, PoseKey)>,
    /// The clip's face channel keys, grouped the same way.
    faces: ByName<(f32, FaceKey)>,
}

impl Prepared {
    pub fn clip(&self) -> &Clip {
        &self.clip
    }
}

impl From<Clip> for Arc<Prepared> {
    fn from(clip: Clip) -> Self {
        Arc::new(Prepared {
            joints: joint_keys(&clip),
            faces: faces::channel_keys(&clip),
            clip,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Track {
    clip: Arc<Prepared>,
    pub time: f32,
    pub speed: f32,
    pub looped: bool,
    pub priority: Priority,
    pub playing: bool,
    /// Keeps a track that does not loop among the playing ones when it
    /// ends, at its last frame but with no weight, firing `Stopped` and
    /// `DidLoop` instead of `Ended`: what a running game's `AnimationTrack`
    /// does.
    pub hold_at_end: bool,
    /// A held track that reached its end.
    pub finished: bool,
    weight: f32,
    target: f32,
    /// Weight per second towards `target`.
    rate: f32,
    stopping: bool,
}

impl Track {
    fn new(clip: Arc<Prepared>) -> Track {
        Track {
            looped: clip.clip.looped,
            priority: clip.clip.priority,
            clip,
            time: 0.,
            speed: 1.,
            playing: false,
            hold_at_end: false,
            finished: false,
            weight: 0.,
            target: 1.,
            rate: 0.,
            stopping: false,
        }
    }

    /// `WeightCurrent`.
    pub fn weight(&self) -> f32 {
        self.weight
    }

    /// `WeightTarget`.
    pub fn weight_target(&self) -> f32 {
        self.target
    }

    pub fn length(&self) -> f32 {
        self.clip.clip.length()
    }

    pub fn clip(&self) -> &Clip {
        &self.clip.clip
    }

    /// Swaps the clip the track plays, keeping its clock and weights.
    pub fn set_clip(&mut self, clip: impl Into<Arc<Prepared>>) {
        self.clip = clip.into();
    }

    fn fade_to(&mut self, target: f32, fade: f32) {
        self.target = target.max(0.);
        if fade > 0. {
            self.rate = (self.target - self.weight).abs() / fade;
        } else {
            self.rate = 0.;
            self.weight = self.target;
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Animator {
    tracks: BTreeMap<TrackId, Track>,
    next: u32,
    /// What [`Animator::posed`] worked out, until a track changes: a client
    /// poses its rigs twice a frame, over what its render step wrote.
    posed: OnceLock<Vec<(Arc<str>, Frame)>>,
}

/// The rank a priority blends at: `Core` is numerically 1000 but the lowest.
fn rank(priority: Priority) -> u32 {
    match priority {
        Priority::Core => 0,
        other => other.value() + 1,
    }
}

impl Animator {
    pub fn new() -> Animator {
        Animator::default()
    }

    /// `Animator:LoadAnimation`: a new, stopped track every call.
    pub fn load(&mut self, clip: impl Into<Arc<Prepared>>) -> TrackId {
        let id = TrackId(self.next);
        self.next += 1;
        self.tracks.insert(id, Track::new(clip.into()));
        id
    }

    pub fn track(&self, id: TrackId) -> Option<&Track> {
        self.tracks.get(&id)
    }

    pub fn track_mut(&mut self, id: TrackId) -> Option<&mut Track> {
        self.posed.take();
        self.tracks.get_mut(&id)
    }

    /// `GetPlayingAnimationTracks`.
    pub fn playing(&self) -> impl Iterator<Item = TrackId> + '_ {
        self.tracks
            .iter()
            .filter(|(_, t)| t.playing)
            .map(|(id, _)| *id)
    }

    pub fn unload(&mut self, id: TrackId) {
        self.posed.take();
        self.tracks.remove(&id);
    }

    /// `AnimationTrack:Play(fadeTime, weight, speed)`. Playing an already
    /// playing track restarts its fade but not its time, as Roblox's does.
    pub fn play(&mut self, id: TrackId, fade: f32, weight: f32, speed: f32) {
        self.posed.take();
        let Some(track) = self.tracks.get_mut(&id) else {
            return;
        };
        if !track.playing || track.finished {
            track.time = if speed < 0. { track.length() } else { 0. };
            track.weight = 0.;
        }
        track.playing = true;
        track.finished = false;
        track.stopping = false;
        track.speed = speed;
        track.fade_to(weight, fade);
    }

    /// `AnimationTrack:Stop(fadeTime)`.
    pub fn stop(&mut self, id: TrackId, fade: f32) {
        self.posed.take();
        if let Some(track) = self.tracks.get_mut(&id) {
            if track.playing {
                track.stopping = true;
                track.fade_to(0., fade);
            }
        }
    }

    pub fn adjust_weight(&mut self, id: TrackId, weight: f32, fade: f32) {
        self.posed.take();
        if let Some(track) = self.tracks.get_mut(&id) {
            track.fade_to(weight, fade);
        }
    }

    pub fn adjust_speed(&mut self, id: TrackId, speed: f32) {
        self.posed.take();
        if let Some(track) = self.tracks.get_mut(&id) {
            track.speed = speed;
        }
    }

    /// Advances every playing track by `dt` seconds of wall time.
    pub fn step(&mut self, dt: f32) -> Vec<Event> {
        self.posed.take();
        let mut events = Vec::new();
        for (&id, track) in &mut self.tracks {
            if !track.playing {
                continue;
            }
            if track.finished {
                track.weight = fade_step(track, dt);
                if track.stopping && track.weight <= 0. {
                    track.playing = false;
                    track.finished = false;
                    track.stopping = false;
                    events.push(Event::Stopped(id));
                }
                continue;
            }
            let length = track.length();
            let from = track.time;
            let mut to = from + dt * track.speed;
            let mut ended = false;
            if length > 0. && (to > length || to < 0.) {
                if track.looped {
                    crossed(
                        track,
                        id,
                        from,
                        if to > length { length } else { 0. },
                        &mut events,
                    );
                    events.push(Event::DidLoop(id));
                    to = to.rem_euclid(length);
                    let start = if track.speed >= 0. { 0. } else { length };
                    crossed(track, id, start, to, &mut events);
                } else {
                    to = to.clamp(0., length);
                    crossed(track, id, from, to, &mut events);
                    ended = true;
                }
            } else {
                crossed(track, id, from, to, &mut events);
            }
            track.time = to;
            track.weight = fade_step(track, dt);

            if ended && track.hold_at_end {
                track.finished = true;
                track.weight = 0.;
                track.target = 0.;
                events.push(Event::Stopped(id));
                events.push(Event::DidLoop(id));
            } else if ended {
                events.push(Event::Ended(id));
                track.playing = false;
                track.weight = 0.;
                events.push(Event::Stopped(id));
            } else if track.stopping && track.weight <= 0. {
                track.playing = false;
                track.stopping = false;
                events.push(Event::Stopped(id));
            }
        }
        events
    }

    /// The blended `Transform` of every joint any playing track poses.
    pub fn pose(&self) -> BTreeMap<String, Frame> {
        let posed = self.posed().iter();
        posed
            .map(|(name, frame)| (name.to_string(), *frame))
            .collect()
    }

    /// [`Animator::pose`] as a list in the joints' name order, worked out
    /// once until a track changes: this runs for every rig every frame.
    pub fn posed(&self) -> &[(Arc<str>, Frame)] {
        self.posed.get_or_init(|| {
            let mut active = self.active(|clip| &clip.joints);
            let mut out = Vec::with_capacity(active.first().map_or(0, |a| a.left.len()));
            let mut parts: Vec<(Frame, f32)> = Vec::new();
            while let Some(joint) = next_name(&active) {
                parts.clear();
                let mut total = 0.;
                for level in active.chunk_by_mut(|a, b| a.level == b.level) {
                    let first = parts.len();
                    let mut sum = 0.;
                    // Whether the levels above left anything.
                    let room = total < 1.;
                    for one in level {
                        let keys = one.keys(&joint).filter(|_| room);
                        if let Some(s) = keys.and_then(|keys| sample_keys(keys, one.time)) {
                            let weight = one.weight * s.weight;
                            parts.push((s.transform, weight));
                            sum += weight;
                        }
                    }
                    let scale = if sum > 1. { 1. / sum } else { 1. };
                    for (_, weight) in &mut parts[first..] {
                        *weight *= scale;
                    }
                    total += sum.min(1.);
                }
                if let Some(frame) = average(&parts) {
                    out.push((joint, frame));
                }
            }
            out
        })
    }

    /// The tracks that show, the highest priority first, each at the start
    /// of what `of` lists of its clip.
    fn active<K>(&self, of: impl Fn(&Prepared) -> &[(Arc<str>, Vec<K>)]) -> Vec<Active<'_, K>> {
        let mut active: Vec<_> = (self.tracks.values())
            .filter(|t| t.playing && t.weight > 0.)
            .map(|t| Active {
                level: rank(t.priority),
                time: local_time(t),
                weight: t.weight,
                left: of(&t.clip),
            })
            .collect();
        active.sort_by_key(|a| std::cmp::Reverse(a.level));
        active
    }
}

/// A track that shows, and what is left of its clip's lists to blend: they
/// are in name order, so the tracks are walked side by side.
struct Active<'a, K> {
    level: u32,
    time: f32,
    weight: f32,
    left: &'a [(Arc<str>, Vec<K>)],
}

impl<'a, K> Active<'a, K> {
    /// The keys of `name`, the first of all the tracks' next ones, if this
    /// track has any.
    fn keys(&mut self, name: &str) -> Option<&'a [K]> {
        let ((next, keys), left) = self.left.split_first()?;
        (**next == *name).then(|| {
            self.left = left;
            &keys[..]
        })
    }
}

/// The first name, in order, that some of `active` still has to blend.
fn next_name<K>(active: &[Active<K>]) -> Option<Arc<str>> {
    let names = active.iter().filter_map(|a| Some(&a.left.first()?.0));
    names.min().cloned()
}

/// Every joint `clip` poses with its keys in time order, sorted by name.
fn joint_keys(clip: &Clip) -> ByName<(f32, PoseKey)> {
    let mut joints: BTreeMap<&str, Vec<(f32, PoseKey)>> = BTreeMap::new();
    for keyframe in &clip.keyframes {
        for (joint, key) in &keyframe.poses {
            joints
                .entry(joint.as_str())
                .or_default()
                .push((keyframe.time, *key));
        }
    }
    joints
        .into_iter()
        .map(|(joint, keys)| (joint.into(), keys))
        .collect()
}

/// Where in its clip a track is: wrapped when the track (not just its clip)
/// loops, held at the ends when it doesn't.
fn local_time(track: &Track) -> f32 {
    if track.looped {
        let length = track.length();
        if length <= 0. {
            0.
        } else {
            track.time.rem_euclid(length)
        }
    } else {
        track.time.clamp(0., track.length())
    }
}

/// The weight `dt` later, moving linearly towards the target.
fn fade_step(track: &Track, dt: f32) -> f32 {
    let step = track.rate * dt;
    if (track.target - track.weight).abs() <= step || track.rate == 0. {
        track.target
    } else {
        track.weight + step.copysign(track.target - track.weight)
    }
}

/// Fires the markers and named keyframes strictly after `from` and up to and
/// including `to`, in playback order (either direction).
fn crossed(track: &Track, id: TrackId, from: f32, to: f32, events: &mut Vec<Event>) {
    let hit = |time: f32| {
        if to >= from {
            time > from && time <= to
        } else {
            time < from && time >= to
        }
    };
    let mut reached: Vec<_> = track
        .clip()
        .keyframes
        .iter()
        .filter(|k| hit(k.time))
        .collect();
    if to < from {
        reached.reverse();
    }
    for k in reached {
        if k.name != "Keyframe" && !k.name.is_empty() {
            events.push(Event::KeyframeReached {
                track: id,
                name: k.name.clone(),
            });
        }
        for m in &k.markers {
            events.push(Event::MarkerReached {
                track: id,
                name: m.name.clone(),
                value: m.value.clone(),
            });
        }
    }
}

/// The weighted average of the given frames, with whatever weight is missing
/// from 1 going to the identity (the joint's rest pose).
pub fn average(parts: &[(Frame, f32)]) -> Option<Frame> {
    let mut acc: Option<Frame> = None;
    let mut seen = 0.;
    for &(frame, w) in parts {
        if w <= 0. {
            continue;
        }
        seen += w;
        acc = Some(match acc {
            None => frame,
            Some(so_far) => so_far.lerp(&frame, w / seen),
        });
    }
    let acc = acc?;
    Some(if seen < 1. {
        Frame::IDENTITY.lerp(&acc, seen)
    } else {
        acc
    })
}

mod faces;
#[cfg(test)]
mod tests;
