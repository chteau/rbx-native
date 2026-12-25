//! `Animator` and `AnimationTrack` at runtime: loading animations by id
//! (the asset cache, else the app's fetcher, on a thread of their own),
//! playing them through `rbx_animation`'s blend, and writing the blended
//! pose to each `Motor6D.Transform`. Lifecycle and event order follow the
//! AnimationTrack golden: `Stopped` at once on `Stop` and `Ended` a frame
//! after the fade, a one-shot that ends fires `KeyframeReached`, `Stopped`
//! and `DidLoop` together and keeps posing its last frame.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use rbx_animation::animator::{Animator, Event as TrackEvent, Prepared, TrackId};
use rbx_animation::clip::{Clip, Priority};
use rbx_animation::import::asset::{clip_from_model, content_id};
use rbx_assets::AssetFetcher;
use rbx_dom::{CFrameData, Content, Ref, Variant, WeakDom};
use rbx_lua::server::{Arg, CallReply, Event};
use rbx_reflection::ReflectionDatabase;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::humanoid::{inverse, mul, reference, set};

mod faces;
mod pose;

/// `Play`, `Stop` and `AdjustWeight` fade over 0.1 s unless told otherwise
/// (AnimationTrack `weight_1`, `fade_3`, `adjust_3`).
const DEFAULT_FADE: f64 = 0.1;

struct Rig {
    animator: Animator,
}

struct TrackRef {
    animator: Ref,
    id: TrackId,
    asset: Option<u64>,
    /// `Stop` was called: the fade's end is `Ended`, not `Stopped`.
    stopping: bool,
    /// A script wrote `Priority` or `Looped` before the clip landed: the
    /// clip's own doesn't replace it (Studio 0.751: a track given `Action`
    /// right after `LoadAnimation` layers as `Action`).
    priority_set: bool,
    looped_set: bool,
}

/// What a script did to a track, kept for replication: the owner's tracks
/// replicate to the server and from there to every other client (the
/// PlayersCharacter golden: the server sees the client's Animate tracks).
#[derive(Clone, Debug)]
pub enum TrackOp {
    Load {
        track: Ref,
        animator: Ref,
        animation: Ref,
        id: String,
    },
    Call {
        track: Ref,
        method: String,
        args: Vec<Arg>,
    },
    Write {
        track: Ref,
        key: String,
        value: Arg,
    },
}

#[derive(Default)]
pub struct Animations {
    /// Track operations since the session last took them, with the peer
    /// they came from (`None`: made here).
    pub(crate) ops: Vec<(Option<Ref>, TrackOp)>,
    /// Whether to keep `ops` (a session's peers do).
    pub(crate) record: bool,
    /// The peer the operation being mirrored came from.
    origin: Option<Ref>,
    /// Tracks made here for another peer's: (that peer, its track) → ours.
    mirrors: HashMap<(Option<Ref>, Ref), Ref>,
    /// Inside a recorded call, so it is recorded once.
    recording_call: bool,
    rigs: HashMap<Ref, Rig>,
    tracks: HashMap<Ref, TrackRef>,
    clips: HashMap<u64, Result<Arc<Prepared>, String>>,
    loading: HashMap<u64, Receiver<Result<Clip, String>>>,
    pub fetcher: Option<Arc<dyn AssetFetcher>>,
    /// Record or replay: when loads land.
    pub(crate) gate: Option<crate::replay::Gate>,
    /// The warnings a client prints for animations that failed to load,
    /// for the Output.
    pub failures: Vec<String>,
    /// Tracks whose `Ended` is coming, and in how many frames.
    ended: Vec<(Ref, u32)>,
    pub events: Vec<Event>,
    /// Motor6Ds whose `Transform` a script wrote: laid out like a rig's.
    pub(crate) scripted: HashSet<Ref>,
    /// The `FaceControls` channels the tracks moved since the last take.
    pub(crate) faced: Vec<(Ref, String)>,
    joints: JointsUnder,
}

/// The joints under each rigged model, gathered once while the tree keeps
/// its shape: every rig is posed and laid out each frame.
#[derive(Default)]
struct JointsUnder {
    at: Cell<Option<u64>>,
    found: RefCell<Found>,
}

/// The joints found under a model: those a track poses, and with the welds.
type Found = HashMap<Ref, [Rc<[Ref]>; 2]>;

const POSED: &[&str] = &["Motor6D", "AnimationConstraint"];
const HOLDING: &[&str] = &[
    "Motor6D",
    "AnimationConstraint",
    "Weld",
    "ManualWeld",
    "Snap",
    "Glue",
    "Motor",
    "RigidConstraint",
];

impl JointsUnder {
    /// The Motor6Ds and `AnimationConstraint`s under `model`, or with
    /// `welds` the C0/C1 welds too.
    fn under(&self, dom: &WeakDom, model: Ref, welds: bool) -> Rc<[Ref]> {
        if self.at.get() != Some(dom.tree_version()) {
            self.found.borrow_mut().clear();
            self.at.set(Some(dom.tree_version()));
        }
        let mut found = self.found.borrow_mut();
        // One walk for both: a frame that asks for the one asks for the
        // other, and a game that spawns things makes it every frame.
        let both = found.entry(model).or_insert_with(|| {
            let all = of_classes(dom, model, HOLDING);
            let posed = (all.iter().copied())
                .filter(|j| dom.get(*j).is_some_and(|i| POSED.contains(&i.class())))
                .collect();
            [posed, all.into()]
        });
        Rc::clone(&both[usize::from(welds)])
    }
}

const ANIMATOR_METHODS: &[&str] = &["LoadAnimation", "GetPlayingAnimationTracks"];
const TRACK_METHODS: &[&str] = &[
    "Play",
    "Stop",
    "AdjustSpeed",
    "AdjustWeight",
    "GetTimeOfKeyframe",
];
const TRACK_SIGNALS: &[&str] = &["Stopped", "Ended", "DidLoop", "KeyframeReached"];
const TRACK_PROPERTIES: &[&str] = &[
    "Length",
    "IsPlaying",
    "Speed",
    "TimePosition",
    "WeightCurrent",
    "WeightTarget",
    "Looped",
    "Priority",
];

pub(crate) fn is_method(class: &str, key: &str) -> bool {
    match class {
        "Animator" => ANIMATOR_METHODS.contains(&key) || key == "GetTrackByAnimationId",
        "AnimationTrack" => TRACK_METHODS.contains(&key),
        "Humanoid" | "AnimationController" => ANIMATOR_METHODS.contains(&key),
        "KeyframeSequenceProvider" => {
            matches!(
                key,
                "RegisterKeyframeSequence" | "GetKeyframeSequenceAsync#fetch"
            )
        }
        "AnimationClipProvider" => key == "GetAnimationClipAsync#fetch",
        _ => false,
    }
}

pub(crate) fn is_signal(class: &str, key: &str) -> bool {
    (class == "AnimationTrack" && TRACK_SIGNALS.contains(&key))
        || (class == "Animator" && key == "AnimationPlayed")
}

/// `GetMarkerReachedSignal(name)`: the signal `<method>:<name>`.
pub(crate) fn is_signal_method(class: &str, key: &str) -> bool {
    class == "AnimationTrack" && key == "GetMarkerReachedSignal"
}

fn priority_arg(p: Priority) -> Arg {
    Arg::Enum {
        enum_name: "AnimationPriority".into(),
        item: p.label().into(),
    }
}

fn signal(owner: Ref, name: &str, args: Vec<Arg>) -> (Ref, String, Vec<Arg>) {
    (owner, name.into(), args)
}

fn number(args: &[Arg], i: usize) -> Option<f64> {
    match args.get(i) {
        Some(Arg::Number(n)) => Some(*n),
        _ => None,
    }
}

/// A catalog emote is a model holding an `Animation`: its clip is the one
/// that `AnimationId` names, followed once.
fn load_clip(id: u64, fetcher: Option<Arc<dyn AssetFetcher>>) -> Result<Clip, String> {
    let bytes = fetch(id, fetcher.clone())?;
    match clip_from_model(&bytes, &id.to_string()) {
        Ok(clip) => Ok(clip),
        Err(err) => match inner_animation(&bytes).filter(|inner| *inner != id) {
            Some(inner) => {
                clip_from_model(&fetch(inner, fetcher)?, &id.to_string()).map_err(|e| e.to_string())
            }
            None => Err(err.to_string()),
        },
    }
}

/// The asset the first `Animation` in a model points at.
fn inner_animation(bytes: &[u8]) -> Option<u64> {
    let dom = match rbx_xml::is_xml(bytes) {
        true => rbx_xml::deserialize(std::str::from_utf8(bytes).ok()?).ok()?,
        false => rbx_binary::deserialize(bytes).ok()?,
    };
    let mut stack: Vec<Ref> = dom.root_refs().to_vec();
    while let Some(r) = stack.pop() {
        let instance = dom.get(r)?;
        if instance.class() == "Animation" {
            return match instance.properties().get("AnimationId")? {
                Variant::Content(Content::Uri(uri)) => content_id(uri),
                Variant::String(s) => content_id(s),
                _ => None,
            };
        }
        stack.extend(instance.children().iter().rev());
    }
    None
}

/// An asset's bytes: the asset cache's, else the fetcher's, kept.
fn fetch(id: u64, fetcher: Option<Arc<dyn AssetFetcher>>) -> Result<Vec<u8>, String> {
    let bytes = match crate::replay::cached(fetcher.as_ref(), id) {
        Some(bytes) => bytes,
        None => {
            let fetcher = fetcher
                .ok_or_else(|| format!("animation {id} is not cached and we are offline"))?;
            let bytes = fetcher.fetch_id(id).map_err(|e| e.to_string())?;
            crate::replay::keep_asset(&*fetcher, id, &bytes);
            bytes
        }
    };
    Ok(bytes)
}

/// `GetKeyframeSequenceAsync` and `GetAnimationClipAsync`: the asset's own
/// KeyframeSequence or CurveAnimation, unparented, nil while it's on its
/// way; `animation.luau` waits and words the failure.
pub(crate) fn fetched(
    shared: &mut crate::physics::Shared,
    dom: &mut WeakDom,
    method: &str,
    args: &[Arg],
) -> Result<CallReply, String> {
    let id = match args.first() {
        Some(Arg::String(text)) => content_id(text),
        Some(Arg::Number(n)) => Some(*n as u64),
        _ => None,
    }
    .ok_or("no asset")?;
    let (frame, fetcher) = (shared.players.frame, shared.animations.fetcher.clone());
    let key = format!("animation:{id}");
    let found = shared.fetches.poll("fetch", frame, key, move || {
        crate::load::parse_place(&fetch(id, fetcher)?)
    })?;
    let Some(model) = found else {
        return Ok(CallReply::value(Arg::Nil));
    };
    let wanted: &[&str] = if method.starts_with("GetKeyframe") {
        &["KeyframeSequence"]
    } else {
        &["KeyframeSequence", "CurveAnimation"]
    };
    let root = model
        .root_refs()
        .iter()
        .copied()
        .find(|r| model.get(*r).is_some_and(|i| wanted.contains(&i.class())))
        .ok_or("not an animation")?;
    let copy = crate::players::graft(dom, &model, root, None);
    Ok(CallReply::value(Arg::Instance(copy)))
}

impl Animations {
    fn track_of(&self, track: Ref) -> Result<&TrackRef, String> {
        self.tracks
            .get(&track)
            .ok_or_else(|| "AnimationTrack is not loaded".into())
    }

    fn inner(&self, track: Ref) -> Option<&rbx_animation::animator::Track> {
        let t = self.tracks.get(&track)?;
        self.rigs.get(&t.animator)?.animator.track(t.id)
    }

    fn inner_mut(&mut self, track: Ref) -> Option<&mut rbx_animation::animator::Track> {
        let t = self.tracks.get(&track)?;
        self.rigs.get_mut(&t.animator)?.animator.track_mut(t.id)
    }

    /// `LoadAnimation` on an Animator, or on a Humanoid or
    /// AnimationController (through its Animator, made when missing).
    fn load(
        &mut self,
        dom: &mut WeakDom,
        db: &ReflectionDatabase,
        owner: Ref,
        animation: Ref,
    ) -> Result<Ref, String> {
        let animator = match dom.get(owner).map(|i| i.class()) {
            Some("Animator") => owner,
            _ => animator_under(dom, owner)
                .unwrap_or_else(|| dom.new_instance("Animator", "Animator", Some(owner))),
        };
        let text = match dom
            .get(animation)
            .and_then(|i| i.properties().get("AnimationId"))
        {
            Some(Variant::Content(Content::Uri(uri))) => uri.clone(),
            Some(Variant::String(s)) => s.clone(),
            _ => String::new(),
        };
        let asset = content_id(&text);
        if let Some(id) = asset {
            if !self.clips.contains_key(&id) && !self.loading.contains_key(&id) {
                let (send, receive) = mpsc::channel();
                let fetcher = self.fetcher.clone();
                std::thread::spawn(move || {
                    let _ = send.send(load_clip(id, fetcher));
                });
                self.loading.insert(id, receive);
            }
        }
        // Even a cached animation has no length until the next frame
        // (AnimationTrack `length_now`).
        let clip = Clip::default();
        let rig = self.rigs.entry(animator).or_insert_with(|| Rig {
            animator: Animator::new(),
        });
        let id = rig.animator.load(clip);
        if let Some(track) = rig.animator.track_mut(id) {
            track.hold_at_end = true;
        }
        let name = dom
            .get(animation)
            .map(|i| i.name().to_owned())
            .unwrap_or_default();
        // A track has no parent: in no tree, so no Explorer lists it.
        let track = dom.new_instance("AnimationTrack", &name, None);
        dom.unparent(track);
        set(dom, db, track, "Animation", Variant::Ref(animation));
        self.tracks.insert(
            track,
            TrackRef {
                animator,
                id,
                asset,
                stopping: false,
                priority_set: false,
                looped_set: false,
            },
        );
        Ok(track)
    }

    pub(crate) fn call(
        &mut self,
        dom: &mut WeakDom,
        db: &ReflectionDatabase,
        referent: Ref,
        class: &str,
        method: &str,
        args: &[Arg],
    ) -> Result<CallReply, String> {
        match (class, method) {
            (_, "LoadAnimation") => {
                let Some(Arg::Instance(animation)) = args.first() else {
                    return Err("Argument 1 missing or nil".into());
                };
                if dom.get(*animation).map(|i| i.class()) != Some("Animation") {
                    return Err("Unable to cast value to Object".into());
                }
                let id = dom
                    .get(*animation)
                    .and_then(|i| i.properties().get("AnimationId"));
                if !matches!(id, Some(Variant::Content(Content::Uri(s)) | Variant::String(s)) if !s.is_empty())
                {
                    return Err("LoadAnimation requires the asset id to not be empty".into());
                }
                let track = self.load(dom, db, referent, *animation)?;
                if self.record {
                    let animator = self.track_of(track)?.animator;
                    let id = animation_id(dom, *animation);
                    self.ops.push((
                        self.origin,
                        TrackOp::Load {
                            track,
                            animator,
                            animation: *animation,
                            id,
                        },
                    ));
                }
                Ok(CallReply::value(Arg::Instance(track)))
            }
            (_, "GetPlayingAnimationTracks") => {
                let animator = match class {
                    "Animator" => Some(referent),
                    _ => animator_under(dom, referent),
                };
                let mut playing: Vec<Ref> = self
                    .tracks
                    .iter()
                    .filter(|(_, t)| Some(t.animator) == animator)
                    .filter(|(r, _)| self.inner(**r).is_some_and(|t| t.playing))
                    .map(|(r, _)| *r)
                    .collect();
                playing.sort();
                Ok(CallReply::value(Arg::Instances(playing)))
            }
            // The playing track of that animation, nil when none plays
            // (AnimationApi `an_by_id`: a loaded, stopped one isn't found).
            ("Animator", "GetTrackByAnimationId") => {
                let asset = match args.first() {
                    Some(Arg::String(text)) => content_id(text),
                    _ => None,
                };
                let found = self
                    .tracks
                    .iter()
                    .filter(|(_, t)| t.animator == referent && asset.is_some() && t.asset == asset)
                    .filter(|(r, _)| self.inner(**r).is_some_and(|t| t.playing))
                    .map(|(r, _)| *r)
                    .min();
                Ok(CallReply::value(found.map_or(Arg::Nil, Arg::Instance)))
            }
            ("KeyframeSequenceProvider", "RegisterKeyframeSequence") => {
                // A running server refuses it (AnimationTrack `register`).
                Err("RegisterKeyframeSequence can only be called from Studio".into())
            }
            ("AnimationTrack", "Play" | "Stop" | "AdjustSpeed" | "AdjustWeight")
                if self.record && !self.recording_call =>
            {
                self.recording_call = true;
                let reply = self.call(dom, db, referent, class, method, args);
                self.recording_call = false;
                if reply.is_ok() {
                    self.ops.push((
                        self.origin,
                        TrackOp::Call {
                            track: referent,
                            method: method.to_owned(),
                            args: args.to_vec(),
                        },
                    ));
                }
                reply
            }
            ("AnimationTrack", "Play") => {
                let fade = number(args, 0).unwrap_or(DEFAULT_FADE) as f32;
                let weight = number(args, 1).unwrap_or(1.0) as f32;
                let speed = number(args, 2).unwrap_or(1.0) as f32;
                let animator = self.track_of(referent)?.animator;
                let id = self.track_of(referent)?.id;
                if let Some(t) = self.tracks.get_mut(&referent) {
                    t.stopping = false;
                }
                if let Some(rig) = self.rigs.get_mut(&animator) {
                    rig.animator.play(id, fade, weight, speed);
                }
                Ok(CallReply {
                    fire: vec![signal(
                        animator,
                        "AnimationPlayed",
                        vec![Arg::Instance(referent)],
                    )],
                    ..CallReply::default()
                })
            }
            ("AnimationTrack", "Stop") => {
                let fade = number(args, 0).unwrap_or(DEFAULT_FADE) as f32;
                let (animator, id) = {
                    let t = self.track_of(referent)?;
                    (t.animator, t.id)
                };
                let playing = self.inner(referent).is_some_and(|t| t.playing);
                let mut reply = CallReply::default();
                if playing {
                    let finished = self.inner(referent).is_some_and(|t| t.finished);
                    if let Some(t) = self.tracks.get_mut(&referent) {
                        t.stopping = true;
                    }
                    if let Some(rig) = self.rigs.get_mut(&animator) {
                        rig.animator.stop(id, fade);
                    }
                    if !finished {
                        reply.fire.push(signal(referent, "Stopped", Vec::new()));
                    }
                }
                Ok(reply)
            }
            ("AnimationTrack", "AdjustSpeed") => {
                let speed = number(args, 0).unwrap_or(1.0) as f32;
                let t = self.track_of(referent)?;
                let (animator, id) = (t.animator, t.id);
                if let Some(rig) = self.rigs.get_mut(&animator) {
                    rig.animator.adjust_speed(id, speed);
                }
                Ok(CallReply::default())
            }
            ("AnimationTrack", "AdjustWeight") => {
                let weight = number(args, 0).unwrap_or(1.0) as f32;
                let fade = number(args, 1).unwrap_or(DEFAULT_FADE) as f32;
                let t = self.track_of(referent)?;
                let (animator, id) = (t.animator, t.id);
                if let Some(rig) = self.rigs.get_mut(&animator) {
                    rig.animator.adjust_weight(id, weight, fade);
                }
                Ok(CallReply::default())
            }
            ("AnimationTrack", "GetTimeOfKeyframe") => {
                let Some(Arg::String(name)) = args.first() else {
                    return Err("Argument 1 missing or nil".into());
                };
                let time = self
                    .inner(referent)
                    .and_then(|t| {
                        t.clip()
                            .keyframes
                            .iter()
                            .find(|k| &k.name == name)
                            .map(|k| k.time)
                    })
                    .ok_or_else(|| format!("Could not find a keyframe by that name: {name}"))?;
                Ok(CallReply::value(Arg::Number(f64::from(time))))
            }
            _ => Err(format!("{method} is not a valid member of {class}")),
        }
    }

    pub(crate) fn property(&self, track: Ref, key: &str) -> Option<Arg> {
        if !TRACK_PROPERTIES.contains(&key) {
            return None;
        }
        let stopping = self.tracks.get(&track)?.stopping;
        let t = self.inner(track)?;
        Some(match key {
            "Length" => Arg::Number(f64::from(t.length())),
            "IsPlaying" => Arg::Bool(t.playing && !t.finished && !stopping),
            "Speed" => Arg::Number(f64::from(t.speed)),
            "TimePosition" => Arg::Number(f64::from(t.time)),
            "WeightCurrent" => Arg::Number(f64::from(t.weight())),
            "WeightTarget" => Arg::Number(f64::from(t.weight_target())),
            "Looped" => Arg::Bool(t.looped),
            "Priority" => priority_arg(t.priority),
            _ => return None,
        })
    }

    pub(crate) fn write(&mut self, track: Ref, key: &str, value: &Arg) -> Option<Arg> {
        if self.record && matches!(key, "TimePosition" | "Looped" | "Priority") {
            self.ops.push((
                self.origin,
                TrackOp::Write {
                    track,
                    key: key.to_owned(),
                    value: value.clone(),
                },
            ));
        }
        let t = self.inner_mut(track)?;
        match (key, value) {
            ("TimePosition", Arg::Number(n)) => t.time = (*n as f32).clamp(0.0, t.length()),
            ("Looped", Arg::Bool(b)) => t.looped = *b,
            ("Priority", Arg::Enum { item, .. }) => {
                t.priority = Priority::ALL.into_iter().find(|p| p.label() == item)?;
            }
            _ => return None,
        }
        if let Some(held) = self.tracks.get_mut(&track) {
            held.priority_set |= key == "Priority";
            held.looped_set |= key == "Looped";
        }
        Some(value.clone())
    }

    /// Does here what `op` did on peer `from` (`None`: the server): a
    /// track of our own for theirs, played, stopped and adjusted the same.
    /// Signals it fires go to `events`.
    pub(crate) fn mirror(
        &mut self,
        dom: &mut WeakDom,
        db: &ReflectionDatabase,
        from: Option<Ref>,
        op: TrackOp,
    ) {
        self.origin = from;
        match op {
            TrackOp::Load {
                track,
                animator,
                animation,
                id,
            } => {
                if dom.get(animator).map(|i| i.class()) != Some("Animator") {
                    self.origin = None;
                    return;
                }
                let animation = if dom.get(animation).map(|i| i.class()) == Some("Animation") {
                    animation
                } else {
                    let made = dom.new_instance("Animation", "Animation", None);
                    dom.unparent(made);
                    set(dom, db, made, "AnimationId", Variant::String(id));
                    made
                };
                let reply = self.call(
                    dom,
                    db,
                    animator,
                    "Animator",
                    "LoadAnimation",
                    &[Arg::Instance(animation)],
                );
                if let Ok(CallReply { values, .. }) = reply {
                    if let Some(Arg::Instance(ours)) = values.first() {
                        dom.unparent(*ours);
                        self.mirrors.insert((from, track), *ours);
                    }
                }
            }
            TrackOp::Call {
                track,
                method,
                args,
            } => {
                if let Some(&ours) = self.mirrors.get(&(from, track)) {
                    if let Ok(reply) = self.call(dom, db, ours, "AnimationTrack", &method, &args) {
                        self.events.extend(
                            reply
                                .fire
                                .into_iter()
                                .map(|(owner, name, args)| Event::Signal { owner, name, args }),
                        );
                    }
                }
            }
            TrackOp::Write { track, key, value } => {
                if let Some(&ours) = self.mirrors.get(&(from, track)) {
                    self.write(ours, &key, &value);
                }
            }
        }
        self.origin = None;
    }

    /// Whether the clip of asset `id` loaded: `None` while it loads, or
    /// before anything asked for it.
    pub(crate) fn loaded(&self, id: u64) -> Option<bool> {
        self.clips.get(&id).map(Result::is_ok)
    }

    /// One frame: finished loads join their tracks, every rig steps by
    /// `dt` and its pose goes to its joints' `Transform`s, and with `faces`
    /// (a client) to its head's `FaceControls`. `own` is the character a client
    /// plays.
    pub fn step(&mut self, dom: &mut WeakDom, dt: f64, faces: bool, own: Option<Ref>) {
        let done: Vec<(u64, Result<Clip, String>)> = self
            .loading
            .iter()
            .filter_map(|(id, r)| {
                crate::replay::Gate::take(&self.gate, || format!("animation:{id}"), r)
                    .map(|clip| (*id, clip))
            })
            .collect();
        for (id, clip) in done {
            self.loading.remove(&id);
            if clip.is_err() {
                self.failures.push(format!(
                    "Failed to load animation with sanitized ID rbxassetid://{id}: Animation failed to load, assetId: https://assetdelivery.roblox.com/v1/asset?id={id}"
                ));
            }
            self.clips.insert(id, clip.map(Arc::<Prepared>::from));
        }
        // Only a track still waiting on its clip takes it, shared with every
        // other track on the same clip.
        let waiting: Vec<(Ref, Arc<Prepared>)> = self
            .tracks
            .iter()
            .filter(|(r, _)| {
                self.inner(**r)
                    .is_some_and(|t| t.clip().keyframes.is_empty())
            })
            .filter_map(|(r, t)| Some((*r, self.clips.get(&t.asset?)?.as_ref().ok()?)))
            .filter(|(_, clip)| !clip.clip().keyframes.is_empty())
            .map(|(r, clip)| (r, clip.clone()))
            .collect();
        for (track, clip) in waiting {
            let written = self
                .tracks
                .get(&track)
                .map(|t| (t.priority_set, t.looped_set));
            if let (Some(t), Some((priority_set, looped_set))) = (self.inner_mut(track), written) {
                if !looped_set {
                    t.looped = clip.clip().looped;
                }
                if !priority_set {
                    t.priority = clip.clip().priority;
                }
                t.set_clip(clip);
            }
        }
        // `Ended` comes the frame after the fade-out's last (AnimationTrack
        // `stop_events`: weight 0 on the 6th frame, `ended@7`).
        let mut due = Vec::new();
        self.ended.retain_mut(|(track, frames)| {
            *frames -= 1;
            if *frames == 0 {
                due.push(*track);
            }
            *frames > 0
        });
        for track in due {
            self.events.push(Event::Signal {
                owner: track,
                name: "Ended".into(),
                args: Vec::new(),
            });
        }
        // Tracks whose animator left the place stop with it.
        self.rigs.retain(|animator, _| dom.get(*animator).is_some());
        self.tracks
            .retain(|r, t| self.rigs.contains_key(&t.animator) && dom.get(*r).is_some());
        let by_id: HashMap<(Ref, TrackId), Ref> = self
            .tracks
            .iter()
            .map(|(r, t)| ((t.animator, t.id), *r))
            .collect();
        for (animator, rig) in &mut self.rigs {
            for event in rig.animator.step(dt as f32) {
                let (id, name, args) = match event {
                    TrackEvent::KeyframeReached { track, name } => {
                        (track, "KeyframeReached".to_owned(), vec![Arg::String(name)])
                    }
                    TrackEvent::MarkerReached { track, name, value } => (
                        track,
                        format!("GetMarkerReachedSignal:{name}"),
                        vec![Arg::String(value)],
                    ),
                    TrackEvent::DidLoop(track) => (track, "DidLoop".to_owned(), Vec::new()),
                    TrackEvent::Ended(track) => (track, "Ended".to_owned(), Vec::new()),
                    TrackEvent::Stopped(track) => (track, "Stopped".to_owned(), Vec::new()),
                };
                let Some(&owner) = by_id.get(&(*animator, id)) else {
                    continue;
                };
                let stopping = self.tracks.get(&owner).is_some_and(|t| t.stopping);
                if name == "Stopped" && stopping {
                    if let Some(t) = self.tracks.get_mut(&owner) {
                        t.stopping = false;
                    }
                    self.ended.push((owner, 2));
                    continue;
                }
                self.events.push(Event::Signal { owner, name, args });
            }
            pose::write(dom, &self.joints, *animator, Some(&rig.animator), own);
            if let Some(model) = model_of(dom, *animator).filter(|_| faces) {
                faces::pose(dom, model, &rig.animator, &mut self.faced);
            }
        }
        self.rest_own(dom, own);
    }

    /// Writes every rig's current pose to its joints' `Transform`s again,
    /// without stepping: over what scripts wrote since the last step.
    pub(crate) fn repose(&self, dom: &mut WeakDom, own: Option<Ref>) {
        for (animator, rig) in &self.rigs {
            pose::write(dom, &self.joints, *animator, Some(&rig.animator), own);
        }
        self.rest_own(dom, own);
    }

    /// The played character's joints, when its `Animator` never had a track.
    fn rest_own(&self, dom: &mut WeakDom, own: Option<Ref>) {
        let animator = own.and_then(|model| pose::animator_of(dom, model));
        if let Some(animator) = animator.filter(|a| !self.rigs.contains_key(a)) {
            pose::write(dom, &self.joints, animator, None, own);
        }
    }
}

fn animation_id(dom: &WeakDom, animation: Ref) -> String {
    match dom
        .get(animation)
        .and_then(|i| i.properties().get("AnimationId"))
    {
        Some(Variant::Content(Content::Uri(uri))) => uri.clone(),
        Some(Variant::String(s)) => s.clone(),
        _ => String::new(),
    }
}

fn animator_under(dom: &WeakDom, owner: Ref) -> Option<Ref> {
    dom.get(owner)?
        .children()
        .iter()
        .copied()
        .find(|c| dom.get(*c).is_some_and(|i| i.class() == "Animator"))
}

/// The model an Animator animates: its Humanoid's or
/// AnimationController's parent.
fn model_of(dom: &WeakDom, animator: Ref) -> Option<Ref> {
    dom.parent(dom.parent(animator)?)
}

fn of_classes(dom: &WeakDom, model: Ref, classes: &[&str]) -> Vec<Ref> {
    let mut out = Vec::new();
    let mut stack = vec![model];
    while let Some(at) = stack.pop() {
        let Some(i) = dom.get(at) else { continue };
        stack.extend(i.children().iter().copied());
        if classes.contains(&i.class()) {
            out.push(at);
        }
    }
    out
}

const IDENTITY: CFrameData = CFrameData {
    position: rbx_dom::Vector3Data {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    },
    rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
};

/// Whether `joint` is a kinematic `AnimationConstraint` whose parts aren't
/// where it holds them.
pub(crate) fn stands_apart(dom: &WeakDom, joint: Ref) -> bool {
    let apart = || {
        let instance = dom.get(joint)?;
        let on = |key: &str| instance.properties().get(key);
        if instance.class() != "AnimationConstraint"
            || !matches!(on("IsKinematic"), Some(Variant::Bool(true)))
            || matches!(on("Enabled"), Some(Variant::Bool(false)))
        {
            return None;
        }
        let frame = |at: Ref, key: &str| match dom.get(at)?.properties().get(key) {
            Some(Variant::CFrame(c)) => Some(*c),
            _ => None,
        };
        let world = |key: &str| {
            let attachment = reference(dom, joint, key)?;
            let part = frame(dom.parent(attachment)?, "CFrame")?;
            let at = frame(attachment, "CFrame").unwrap_or(IDENTITY);
            Some(mul(&part, &at))
        };
        let transform = frame(joint, "Transform").unwrap_or(IDENTITY);
        let held = mul(&world("Attachment0")?, &transform);
        let stands = world("Attachment1")?;
        let far = |a: f32, b: f32| (a - b).abs() > 1e-3;
        let (p, q) = (held.position, stands.position);
        let turned = (held.rotation.iter().zip(&stands.rotation)).any(|(a, b)| far(*a, *b));
        Some(far(p.x, q.x) || far(p.y, q.y) || far(p.z, q.z) || turned)
    };
    apart().unwrap_or(false)
}

/// Lays the parts of every animated model out through their joints, from
/// the parts no such joint moves down: a Motor6D puts
/// `Part1 = Part0 * C0 * Transform * C1⁻¹`, a kinematic
/// `AnimationConstraint` its attachments' parts likewise, and a weld (an accessory's
/// `AccessoryWeld`, its handle as `Part0`) holds its two parts the same way
/// with no `Transform`, whichever side is reached first. Where the renderer
/// and scripts see the limbs and what they wear. Not logged: returns the
/// parts it moved.
pub fn lay_out(dom: &mut WeakDom, animations: &Animations) -> Vec<Ref> {
    let mut posed = Vec::new();
    let mut models: Vec<Ref> = animations
        .rigs
        .keys()
        .filter_map(|animator| model_of(dom, *animator))
        .collect();
    // A scripted motor poses the model it is in, or just its own parts
    // when it is in none.
    models.extend(animations.scripted.iter().filter_map(|&motor| {
        let parent = dom.parent(motor)?;
        let mut at = parent;
        while let Some(i) = dom.get(at) {
            match i.class() {
                "Model" => return Some(at),
                "Workspace" => break,
                _ => at = dom.parent(at)?,
            }
        }
        Some(parent)
    }));
    models.sort_unstable();
    models.dedup();
    for model in models {
        let joints: Vec<(Ref, Ref, CFrameData, bool)> = (animations.joints)
            .under(dom, model, true)
            .iter()
            .filter_map(|&j| {
                let instance = dom.get(j)?;
                // A disabled joint holds nothing: physics has its parts.
                if matches!(
                    instance.properties().get("Enabled"),
                    Some(Variant::Bool(false))
                ) {
                    return None;
                }
                // A crowd has thousands of joints: each is looked up once.
                let get = |key: &str| match instance.properties().get(key) {
                    Some(Variant::CFrame(c)) => Some(*c),
                    _ => None,
                };
                let end = |key: &str| match instance.properties().get(key) {
                    Some(Variant::Ref(r)) if dom.get(*r).is_some() => Some(*r),
                    _ => None,
                };
                let frame = |at: Ref| match dom.get(at)?.properties().get("CFrame") {
                    Some(Variant::CFrame(c)) => Some(*c),
                    _ => None,
                };
                // A drive's parts are where physics puts them.
                let animated = instance.class() == "AnimationConstraint";
                let kinematic = || instance.properties().get("IsKinematic");
                if animated && !matches!(kinematic(), Some(Variant::Bool(true))) {
                    return None;
                }
                // `Humanoid:AddAccessory`'s RigidConstraint holds its
                // attachments' parts with the attachments together, an
                // upgraded rig's joint a `Transform` apart.
                if animated || instance.class() == "RigidConstraint" {
                    let a0 = end("Attachment0")?;
                    let a1 = end("Attachment1")?;
                    let (p0, p1) = (dom.parent(a0)?, dom.parent(a1)?);
                    let c0 = frame(a0).unwrap_or(IDENTITY);
                    let c1 = frame(a1).unwrap_or(IDENTITY);
                    let t = match animated {
                        true => get("Transform").unwrap_or(IDENTITY),
                        false => IDENTITY,
                    };
                    let offset = mul(&mul(&c0, &t), &inverse(&c1));
                    return Some((p0, p1, offset, animated));
                }
                let p0 = end("Part0")?;
                let p1 = end("Part1")?;
                let motor = instance.class() == "Motor6D";
                let c0 = get("C0").unwrap_or(IDENTITY);
                let c1 = get("C1").unwrap_or(IDENTITY);
                let t = if motor {
                    get("Transform").unwrap_or(IDENTITY)
                } else {
                    IDENTITY
                };
                Some((p0, p1, mul(&mul(&c0, &t), &inverse(&c1)), motor))
            })
            .collect();
        let moved: HashSet<Ref> = joints.iter().filter(|j| j.3).map(|j| j.1).collect();
        let mut frontier: Vec<Ref> = joints
            .iter()
            .filter(|j| j.3 && !moved.contains(&j.0))
            .map(|j| j.0)
            .collect();
        frontier.dedup();
        let mut done: HashSet<Ref> = frontier.iter().copied().collect();
        while let Some(at) = frontier.pop() {
            let base = match dom.get(at).and_then(|i| i.properties().get("CFrame")) {
                Some(Variant::CFrame(base)) => *base,
                _ => continue,
            };
            for (p0, p1, offset, _) in &joints {
                let (next, frame) = if *p0 == at {
                    (*p1, mul(&base, offset))
                } else if *p1 == at {
                    (*p0, mul(&base, &inverse(offset)))
                } else {
                    continue;
                };
                if !done.insert(next) {
                    continue;
                }
                if let Some(i) = dom.get_mut(next) {
                    let old = i.properties_mut().set("CFrame", Variant::CFrame(frame));
                    if old != Some(Variant::CFrame(frame)) {
                        posed.push(next);
                    }
                }
                frontier.push(next);
            }
        }
    }
    posed
}

#[cfg(test)]
mod joint_tests {
    use super::*;

    #[test]
    fn one_walk_finds_what_a_walk_for_each_would_until_the_tree_changes() {
        let mut dom = WeakDom::new();
        let model = dom.new_instance("Model", "Rig", None);
        for class in HOLDING.iter().chain(&["Part", "WeldConstraint", "Motor6D"]) {
            let part = dom.new_instance("Part", "Part", Some(model));
            dom.new_instance(class, class, Some(part));
        }
        let joints = JointsUnder::default();
        for _ in 0..2 {
            for (welds, classes) in [(true, HOLDING), (false, POSED)] {
                let found = joints.under(&dom, model, welds);
                assert_eq!(*found, *of_classes(&dom, model, classes));
            }
            dom.new_instance("Motor6D", "Neck", Some(model));
        }
    }

    /// `Part1 = Part0 * C0 * Transform * C1⁻¹`, down a chain, whichever
    /// joint is listed first.
    #[test]
    fn limbs_hang_from_the_part_no_motor_moves() {
        let mut dom = WeakDom::new();
        let world = dom.new_instance("Workspace", "Workspace", None);
        let model = dom.new_instance("Model", "Rig", Some(world));
        let at = |x: f32| {
            let mut frame = IDENTITY;
            frame.position.x = x;
            Variant::CFrame(frame)
        };
        let part = |dom: &mut WeakDom, x: f32| {
            let part = dom.new_instance("Part", "Part", Some(model));
            let _ = dom.set_property(part, "CFrame", at(x));
            part
        };
        let (root, arm, hand) = (
            part(&mut dom, 1.0),
            part(&mut dom, 0.0),
            part(&mut dom, 0.0),
        );
        let mut animations = Animations::default();
        for (p0, p1) in [(arm, hand), (root, arm)] {
            let joint = dom.new_instance("Motor6D", "Joint", Some(model));
            for (key, value) in [
                ("Part0", Variant::Ref(p0)),
                ("Part1", Variant::Ref(p1)),
                ("C0", at(2.0)),
                ("C1", at(0.5)),
                ("Transform", at(0.25)),
            ] {
                let _ = dom.set_property(joint, key, value);
            }
            animations.scripted.insert(joint);
        }
        let mut moved = lay_out(&mut dom, &animations);
        moved.sort_unstable();
        assert_eq!(moved, [arm, hand]);
        let held = |r: Ref| dom.get(r).unwrap().properties()["CFrame"].clone();
        assert_eq!((held(arm), held(hand)), (at(2.75), at(4.5)));
        assert!(lay_out(&mut dom, &animations).is_empty(), "already there");
    }
}

#[cfg(test)]
mod emote_tests {
    use super::*;

    #[test]
    fn an_emote_model_names_its_animation() {
        let mut dom = WeakDom::new();
        let model = dom.new_instance("Animation", "R15Anim", None);
        let _ = dom.set_property(
            model,
            "AnimationId",
            Variant::Content(Content::Uri(
                "http://www.roblox.com/asset/?id=3576686446".into(),
            )),
        );
        let bytes = rbx_binary::serialize(&dom).unwrap();
        assert_eq!(inner_animation(&bytes), Some(3576686446));
        assert_eq!(inner_animation(b"not a model"), None);
    }
}
