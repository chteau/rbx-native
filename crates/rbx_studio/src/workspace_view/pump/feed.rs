//! A running game's motion, straight from its session thread.
//!
//! The session steps at a fixed 60 Hz and the display refreshes at whatever
//! it likes, so a view that drew each step once, as it landed, showed 60
//! poses a second on any monitor and beat against a faster one. Here the
//! session publishes each step's moved parts and camera into a slot
//! ([`PlayFeed`]) the render thread reads on its own tick, with no hop
//! through the UI thread, and the render thread draws at the display's rate
//! between two steps ([`Motion`]), a step behind the session, as Roblox's
//! own client draws between physics steps.
//!
//! Everything else a step changed (a new part, a colour, the GUI) still
//! comes through the UI thread's change batches, at whatever rate it
//! manages. Those batches carry whole instances, so one can hold a part's
//! `CFrame` as of an older step than the feed has shown: [`Motion::reassert`]
//! keeps the mirror on what the feed shows and remembers what the batch said
//! ([`Track::truth`]), which is what goes back into the mirror once the feed
//! ends, so the mirror and the editor's tree agree again.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use glam::{Mat3, Quat, Vec3};
use rbx_dom::{CFrameData, Change, Ref, Variant, Vector3Data, WeakDom};

/// A part or camera moving further than this in one step was put there
/// (a respawn, a `PivotTo`, a cut): it shows there at once rather than
/// sliding across the map. 960 studs a second, past anything that drives.
const SNAP_STUDS: f32 = 16.0;
/// Past this many moving parts the scene cannot place from their `CFrame`
/// alone (meshes, unions: each is read back off the mirror), those parts
/// are shown whole when a step's turn comes rather than every display
/// frame: that many re-reads a frame would cost more than the smoothness
/// is worth. Plain boxes always move at the display's rate.
const MOST_SLOW_BLENDED: usize = 512;
/// The longest a step is spread over: past it a stalled session shows a
/// jump rather than its parts sliding over seconds.
const MOST_GAP: Duration = Duration::from_millis(250);
/// The most the picture trails the session's clock by. A session that
/// cannot keep up publishes every step well after it was due, the clock
/// having moved on while it ran, so this is far more than the picture
/// trails what was published, which is about one step.
const MOST_LAG: Duration = Duration::from_millis(500);
/// Steps kept for a render thread that is not reading.
const MOST_QUEUED: usize = 8;

/// One step of the session, as the view shows it.
pub(crate) struct Pose {
    /// When the step was due on the session's clock, and how long a step
    /// lasts on the wall (a replay at double speed halves it).
    pub(crate) due: Instant,
    pub(crate) span: Duration,
    /// How long after it was due the step is published.
    pub(crate) late: Duration,
    /// The player's camera and its field of view; `None` while the view
    /// keeps the editor's free camera.
    pub(crate) camera: Option<(CFrameData, f32)>,
    pub(crate) moved: Vec<(Ref, CFrameData)>,
    /// The view starts over on another tree: what moved before is void.
    pub(crate) reset: bool,
}

/// A published step waiting for the render thread.
struct Queued {
    due: Instant,
    span: Duration,
    /// How long after it was due the step was published.
    late: Duration,
    camera: Option<(CFrameData, f32)>,
    moved: HashMap<Ref, CFrameData>,
    reset: bool,
}

/// The slot between the session thread and the render thread.
pub(crate) struct PlayFeed {
    queued: Mutex<VecDeque<Queued>>,
    /// The camera last published, to tell a step that changed nothing.
    camera: Mutex<Option<(CFrameData, f32)>>,
    /// Wakes a render thread resting on a still picture.
    wake: Box<dyn Fn() + Send + Sync>,
}

impl PlayFeed {
    pub(super) fn new(wake: impl Fn() + Send + Sync + 'static) -> Arc<PlayFeed> {
        Arc::new(PlayFeed {
            queued: Mutex::default(),
            camera: Mutex::default(),
            wake: Box::new(wake),
        })
    }

    /// One step, from the session thread. A step nothing moved in is not
    /// kept, and leaves the render thread asleep.
    pub(crate) fn publish(&self, pose: Pose) {
        let mut camera = self.camera.lock().unwrap_or_else(PoisonError::into_inner);
        let news = pose.reset || !pose.moved.is_empty() || *camera != pose.camera;
        *camera = pose.camera;
        drop(camera);
        if !news {
            return;
        }
        let mut queued = self.queued.lock().unwrap_or_else(PoisonError::into_inner);
        let full = queued.len() >= MOST_QUEUED && !pose.reset;
        match queued.back_mut() {
            // Nobody is reading (the view is parked): the newest step
            // stands for the ones it follows, so the queue stays short.
            Some(back) if full => {
                back.due = pose.due;
                back.span = pose.span;
                back.late = pose.late;
                back.camera = pose.camera;
                back.moved.extend(pose.moved);
            }
            _ => {
                if pose.reset {
                    queued.clear();
                }
                queued.push_back(Queued {
                    due: pose.due,
                    span: pose.span,
                    late: pose.late,
                    camera: pose.camera,
                    moved: pose.moved.into_iter().collect(),
                    reset: pose.reset,
                });
            }
        }
        drop(queued);
        (self.wake)();
    }

    fn take(&self) -> VecDeque<Queued> {
        std::mem::take(&mut *self.queued.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// How far between a step's start and its end the picture is at `now`,
/// from 0 to 1.
pub(super) fn alpha(now: Instant, start: Instant, end: Instant) -> f32 {
    let whole = end.saturating_duration_since(start).as_secs_f32();
    if whole <= 0. {
        return 1.;
    }
    (now.saturating_duration_since(start).as_secs_f32() / whole).clamp(0., 1.)
}

fn position(cframe: &CFrameData) -> Vec3 {
    Vec3::new(cframe.position.x, cframe.position.y, cframe.position.z)
}

/// `CFrameData` keeps its rotation in rows.
fn rotation(cframe: &CFrameData) -> Quat {
    Quat::from_mat3(&Mat3::from_cols_array(&cframe.rotation).transpose()).normalize()
}

/// `from` to `to` at `alpha`: the position in a line, the rotation along
/// the shortest arc.
pub(super) fn blend(from: &CFrameData, to: &CFrameData, alpha: f32) -> CFrameData {
    if alpha <= 0. {
        return *from;
    }
    if alpha >= 1. || from == to {
        return *to;
    }
    let at = position(from).lerp(position(to), alpha);
    let turned = rotation(from).slerp(rotation(to), alpha);
    CFrameData {
        position: Vector3Data {
            x: at.x,
            y: at.y,
            z: at.z,
        },
        rotation: Mat3::from_quat(turned).transpose().to_cols_array(),
    }
}

/// Where a move to `to` starts from: `shown`, or `to` itself for a
/// teleport, which is not travelled.
pub(super) fn start_of(shown: CFrameData, to: &CFrameData) -> CFrameData {
    if position(&shown).distance(position(to)) > SNAP_STUDS {
        *to
    } else {
        shown
    }
}

/// A part between two steps: at `from` when the step before the newest
/// shown was due, at `to` when the newest was.
struct Track {
    from: CFrameData,
    to: CFrameData,
    shown: CFrameData,
    /// The mirror holds `shown` and the scene was told.
    written: bool,
    /// The scene could not place it from its `CFrame` alone.
    slow: bool,
    /// The part's `CFrame` as the UI thread's batches last had it, `None`
    /// while the mirror has no such part.
    truth: Option<CFrameData>,
}

/// What one render tick of the feed did.
#[derive(Default)]
pub(super) struct Moved {
    /// `CFrame` changes written into the mirror, for the scene.
    pub(super) changes: Vec<Change>,
    /// Parts moved in the mirror, and where to: only their `CFrame`
    /// changed, which the scene can take without the change log.
    pub(super) posed: Vec<(Ref, CFrameData)>,
    /// The camera's eye, look-at and field of view, when it moved.
    pub(super) camera: Option<([f32; 3], [f32; 3], f32)>,
    /// The game's camera let go of the view: it is the free camera's again.
    pub(super) camera_ended: bool,
    /// Session steps taken in.
    pub(super) steps: u32,
}

fn cframe_of(mirror: &WeakDom, part: Ref) -> Option<CFrameData> {
    match mirror.get(part)?.properties().get("CFrame") {
        Some(Variant::CFrame(cframe)) => Some(*cframe),
        _ => None,
    }
}

fn set(mirror: &mut WeakDom, part: Ref, cframe: CFrameData) -> bool {
    let Some(instance) = mirror.get_mut(part) else {
        return false;
    };
    instance
        .properties_mut()
        .insert("CFrame".into(), Variant::CFrame(cframe));
    true
}

fn write(mirror: &mut WeakDom, part: Ref, cframe: CFrameData, changes: &mut Vec<Change>) -> bool {
    let written = set(mirror, part, cframe);
    if written {
        changes.push(Change::Property {
            referent: part,
            name: "CFrame".to_owned(),
        });
    }
    written
}

/// The render thread's side of a [`PlayFeed`]: where each moving part and
/// the camera are between two steps, one step (and [`Motion::lag`]) behind
/// the session, so the step being drawn towards has always landed.
pub(super) struct Motion {
    feed: Arc<PlayFeed>,
    /// Steps taken off the feed whose turn has not come.
    ahead: VecDeque<Queued>,
    tracks: HashMap<Ref, Track>,
    camera: Option<[(CFrameData, f32); 2]>,
    camera_shown: Option<(CFrameData, f32)>,
    /// When the step every track's `to` belongs to was due, and when the
    /// one every `from` belongs to was: the picture goes from one to the
    /// other over the time the session took between them, which is a
    /// step's span while it keeps up and longer when it can't.
    due: Instant,
    before: Instant,
    span: Duration,
    /// When the newest step taken off the feed was due; `None` before the
    /// first, and after the view started over.
    taken: Option<Instant>,
    /// No step has started yet: the first has no step before it to be
    /// drawn from.
    fresh: bool,
    /// How far behind the session the picture has lately had to be
    /// (`wanted`) for the next step to have landed by the time the one
    /// before it has played out: how long after it was due a step is
    /// published, and how long until the next one is due. The picture
    /// trails by `lag`, which grows towards `wanted` a tenth as fast as
    /// time passes, so a longer wait slows the picture for a moment and
    /// never runs it back.
    lag: Duration,
    wanted: Duration,
    ticked: Instant,
}

impl Motion {
    pub(super) fn new(feed: Arc<PlayFeed>) -> Motion {
        Motion {
            feed,
            ahead: VecDeque::new(),
            tracks: HashMap::new(),
            camera: None,
            camera_shown: None,
            due: Instant::now(),
            before: Instant::now(),
            span: Duration::from_secs(1) / 60,
            taken: None,
            fresh: true,
            lag: Duration::ZERO,
            wanted: Duration::ZERO,
            ticked: Instant::now(),
        }
    }

    /// The moment of the session's clock the picture shows at `now`.
    fn playhead(&self, now: Instant) -> Instant {
        now.checked_sub(self.lag).unwrap_or(now)
    }

    /// `step`'s turn: every track moves on to it.
    fn start(&mut self, step: Queued, mirror: &mut WeakDom, changes: &mut Vec<Change>) {
        if step.reset {
            self.release(mirror, changes);
        }
        let slow = (self.tracks.values().filter(|track| track.slow).count()) > MOST_SLOW_BLENDED;
        for track in self.tracks.values_mut() {
            track.from = track.to;
        }
        for (part, to) in step.moved {
            let track = self.tracks.entry(part).or_insert_with(|| {
                let truth = cframe_of(mirror, part);
                let shown = truth.unwrap_or(to);
                Track {
                    from: shown,
                    to: shown,
                    shown,
                    written: truth.is_some(),
                    slow: false,
                    truth,
                }
            });
            track.from = match slow && track.slow {
                true => to,
                false => start_of(track.to, &to),
            };
            track.to = to;
        }
        self.camera = step.camera.map(|to| match self.camera {
            Some([_, was]) => [(start_of(was.0, &to.0), was.1), to],
            None => [to, to],
        });
        self.before = match step.reset || std::mem::take(&mut self.fresh) {
            true => step.due.checked_sub(step.span).unwrap_or(step.due),
            false => self
                .due
                .clamp(step.due.checked_sub(MOST_GAP).unwrap_or(step.due), step.due),
        };
        self.due = step.due;
        self.span = step.span;
    }

    /// Takes in the steps published since the last tick and moves every
    /// track to where it is at `now`.
    pub(super) fn advance(&mut self, now: Instant, mirror: &mut WeakDom) -> Moved {
        let mut moved = Moved::default();
        let had_camera = self.camera.is_some();
        for step in self.feed.take() {
            moved.steps += 1;
            let gap = match self.taken.filter(|_| !step.reset) {
                Some(taken) => step.due.saturating_duration_since(taken),
                None => step.span,
            };
            self.taken = Some(step.due);
            let wanted = (step.late + gap.min(MOST_GAP).max(step.span)).min(MOST_LAG);
            self.wanted = wanted.max(self.wanted.mul_f32(0.98));
            self.ahead.push_back(step);
        }
        let since = now.saturating_duration_since(self.ticked);
        self.ticked = now;
        self.lag = self.wanted.min(self.lag + since / 10);
        // A step starts once the one before it has played out; all of
        // them at once after a pause in the drawing.
        while self.playhead(now) >= self.due {
            let Some(step) = self.ahead.pop_front() else {
                break;
            };
            self.start(step, mirror, &mut moved.changes);
        }
        let alpha = alpha(self.playhead(now), self.before, self.due);
        for (part, track) in &mut self.tracks {
            let at = blend(&track.from, &track.to, alpha);
            if at != track.shown || !track.written {
                track.shown = at;
                track.written = set(mirror, *part, at);
                if track.written {
                    moved.posed.push((*part, at));
                }
            }
        }
        // A part at rest where the UI thread's batches have it needs no
        // track: the mirror already holds the truth.
        self.tracks
            .retain(|_, track| track.shown != track.to || track.truth != Some(track.to));
        match self.camera {
            Some([from, to]) => {
                let at = (
                    blend(&from.0, &to.0, alpha),
                    from.1 + (to.1 - from.1) * alpha,
                );
                if self.camera_shown != Some(at) {
                    self.camera_shown = Some(at);
                    let eye = position(&at.0);
                    let r = at.0.rotation;
                    let target = eye - Vec3::new(r[2], r[5], r[8]);
                    moved.camera = Some((eye.to_array(), target.to_array(), at.1));
                }
            }
            None => self.camera_shown = None,
        }
        moved.camera_ended = had_camera && self.camera.is_none();
        moved
    }

    /// Every step published so far, shown at once: what a capture draws.
    /// The picture carries on from there without sliding back, each track
    /// standing at its last step until the next one comes.
    pub(super) fn catch_up(&mut self, mirror: &mut WeakDom) -> Moved {
        let now = Instant::now();
        let moved = self.advance(now + Duration::from_secs(3600), mirror);
        self.ticked = now;
        for track in self.tracks.values_mut() {
            track.from = track.to;
        }
        if let Some([_, to]) = self.camera {
            self.camera = Some([to, to]);
        }
        moved
    }

    /// `parts` are ones the scene could not place from their `CFrame`
    /// alone, see [`MOST_SLOW_BLENDED`].
    pub(super) fn slowed(&mut self, parts: &[Ref]) {
        for part in parts {
            if let Some(track) = self.tracks.get_mut(part) {
                track.slow = true;
            }
        }
    }

    /// Whether the picture is still on its way somewhere: the render
    /// thread keeps ticking at the display's rate while it is.
    pub(super) fn moving(&self) -> bool {
        !self.ahead.is_empty()
            || self.tracks.values().any(|track| track.shown != track.to)
            || matches!((self.camera, self.camera_shown), (Some([_, to]), shown) if shown != Some(to))
    }

    /// After the UI thread's batch was mirrored: the parts it brought
    /// (`referents`) that the feed moves go back to where the feed shows
    /// them, and the batch's own `CFrame` change for one is dropped when
    /// the scene already has it there.
    pub(super) fn reassert(
        &mut self,
        mirror: &mut WeakDom,
        referents: &[Ref],
        changes: &mut Vec<Change>,
    ) {
        if self.tracks.is_empty() {
            return;
        }
        let mut held = HashSet::new();
        for part in referents {
            let Some(track) = self.tracks.get_mut(part) else {
                continue;
            };
            track.truth = cframe_of(mirror, *part);
            if track.truth.is_none() {
                self.tracks.remove(part);
                continue;
            }
            if let Some(instance) = mirror.get_mut(*part) {
                instance
                    .properties_mut()
                    .insert("CFrame".into(), Variant::CFrame(track.shown));
            }
            if std::mem::replace(&mut track.written, true) {
                held.insert(*part);
            }
        }
        changes.retain(|change| {
            !matches!(change, Change::Property { referent, name }
                if name == "CFrame" && held.contains(referent))
        });
    }

    /// The feed is over (or starts over): every part goes back to where
    /// the UI thread's batches have it.
    pub(super) fn release(&mut self, mirror: &mut WeakDom, changes: &mut Vec<Change>) {
        for (part, track) in self.tracks.drain() {
            if let Some(truth) = track.truth.filter(|truth| *truth != track.shown) {
                write(mirror, part, truth, changes);
            }
        }
        self.camera = None;
        self.camera_shown = None;
    }
}

#[cfg(test)]
#[path = "feed_tests.rs"]
mod tests;
