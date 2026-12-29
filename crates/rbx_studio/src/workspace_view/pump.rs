//! Rendering off the UI thread.
//!
//! One thread owns the viewer and does the whole GPU round trip, advance the
//! camera, draw, read back, and hands finished frames over a channel. The UI
//! thread does nothing but upload them, so neither the 5 MB readback nor the wait
//! for the GPU behind it ever sits between a mouse move and the answer to it.
//!
//! The thread paces itself to one display refresh and draws only while the
//! picture can change: a command arrived, the camera moved, an asset landed,
//! or something on screen moves with the clock (particles, `Trail`, `Beam`, a
//! `ForceField`: see `Headless::animating`). A still view over a still place
//! draws nothing, reads nothing back and uploads nothing, which is most of
//! what an editor sits doing; and it sleeps outright once the panel is not
//! visible, which is what keeps a backgrounded view free.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rbx_dom::{Change, Ref, Snapshot, WeakDom};
use rbx_viewer::pick::{Meshes, Selected};
use rbx_viewer::{
    Applied, Calibration, CameraFeel, CameraInput, Gizmo, Headless, JointSolver, Parked, Pose,
    QualityLevel, Segment,
};

pub(crate) mod canvas;
pub(crate) mod feed;
mod handed;

use feed::{Motion, PlayFeed};

use super::input::Wheel;
use super::quality::Quality;
use super::scroll::Scroll;
use super::stats::Stats;

/// How long the thread sleeps between checks while the panel is not visible.
/// Short enough that closing the window is not noticeably slower, long enough
/// that a backgrounded view costs nothing.
const IDLE_WAIT: Duration = Duration::from_millis(100);

/// Pictures drawn and not yet collected by the UI thread before this thread
/// holds the next one back. A picture nobody collected is a megabyte of
/// pixels that will never reach the screen: a UI thread that stalls for a
/// third of a second while a game plays would otherwise be left forty.
const MOST_UNSEEN: usize = 2;
/// The longest step the camera may be advanced by, in frame budgets. A thread
/// that just woke from a long idle would otherwise fly the camera across the map
/// in the single frame that follows the key which woke it.
const MAX_STEPS: u32 = 3;
/// How often a moved pose is worth reporting up to the UI thread for DOM sync
/// (see `WorkspaceView`'s `PoseSynced` event), frames themselves come at
/// ~75/sec (see this module's doc comment), far more often than
/// `Workspace.CurrentCamera.CFrame` needs to track a flying camera.
const POSE_SYNC_INTERVAL: Duration = Duration::from_millis(200);

/// Whole terrain chunks, `None` for one emptied.
pub(crate) type TerrainChunks = Vec<(
    rbx_terrain::ChunkKey,
    Option<std::sync::Arc<rbx_terrain::Cells>>,
)>;

/// What a capture answers with: width, height and RGBA8 rows.
pub(crate) type Captured = Result<(u32, u32, Vec<u8>), String>;

enum Command {
    /// Panics on the render thread, as a bug hit mid-frame would.
    #[cfg(test)]
    Panic,
    Input(CameraInput),
    /// A running game's motion comes straight from its session thread
    /// from here on (`None`: no longer), see [`feed`].
    Feed(Option<Arc<PlayFeed>>),
    /// The feed has a step: nothing to apply, the tick that follows reads it.
    Wake,
    /// One synchronous frame for `screen_capture`, drawn even while the
    /// panel is hidden, from `at` (eye, look-at) or the current view.
    Capture {
        at: Option<([f32; 3], [f32; 3])>,
        reply: Sender<Captured>,
    },
    /// A wheel event at `at`, in the frame's pixels: scrolls the
    /// `ScrollingFrame` under it if one can take `scroll` (reported back
    /// through [`Ready::scrolls`]), else steps the camera by `camera`
    /// notches, see `super::scroll`.
    Wheel {
        at: [f32; 2],
        scroll: Wheel,
        camera: f32,
    },
    Size((u32, u32)),
    /// A new frame budget to pace the loop to, see `crate::pacing::FocusPacing`.
    /// Sent whenever the window's focus state (or the unfocused rate setting)
    /// changes, never on a plain tick.
    Interval(Duration),
    Quality(QualityLevel),
    Orthographic(bool),
    /// The Fullbright view, see `Headless::set_fullbright`.
    Fullbright(bool),
    /// How the free camera responds, see `Headless::set_camera_feel`.
    CameraFeel(CameraFeel),
    /// Focus with Studio's beta camera: see `Headless::focus_on`.
    FocusOn {
        eye: [f32; 3],
        target: [f32; 3],
    },
    /// Puts the camera at `eye` looking at `target`: see `Headless::open_at`.
    LookAt {
        eye: [f32; 3],
        target: [f32; 3],
        fov: f32,
    },
    /// The place camera's orthographic span, `None` once it is perspective:
    /// see `Headless::set_ortho_span` and `set_place_orthographic`.
    PlaceOrtho(Option<(f32, rbx_viewer::OrthoAxis)>),
    /// The renderer's tuned constants, see `Headless::set_calibration`.
    Calibration(Calibration),
    /// Draws only these instances on a plain backdrop, or everything again
    /// see `Headless::set_isolation`.
    Isolation(Option<Vec<rbx_dom::Ref>>),
    /// The editor layers' hidden roots, and the isolated layer's, see
    /// `Headless::set_layer_filter`.
    LayerFilter(Option<Vec<rbx_dom::Ref>>, Vec<rbx_dom::Ref>),
    /// Whether a part in front of the selection hides its outline box, see
    /// `Headless::set_selection_occluded`.
    SelectionOccluded(bool),
    /// The Performance view's heat tint, see `Headless::set_heat`. An
    /// empty list clears it.
    Heat(Vec<rbx_viewer::perf::HeatBin>),
    Selection(Vec<Selected>),
    /// The "about to click" cue, see `Headless::set_hover`. `None` clears
    /// it, the way an empty `Selection` clears the selection outline.
    Hover(Vec<Selected>),
    /// Which transform tool's draggers to draw over the selection, if any,
    /// see `Headless::set_gizmo`.
    Gizmo(Option<Gizmo>),
    /// The device screen the `ScreenGui` overlay is laid out as, see
    /// `Headless::set_gui_screen`.
    GuiScreen(Option<(u32, u32)>),
    /// The display's scale factor the overlay lays out in points by, see
    /// `Headless::set_gui_scale`.
    GuiScale(f32),
    /// Whether the `ScreenGui` overlay is drawn, see
    /// `Headless::set_screen_gui_shown`.
    ScreenGuiShown(bool),
    /// The running game's `PlayerGui` drawn instead of `StarterGui`, see
    /// `rbx_viewer::set_player_gui` (per render thread).
    PlayerGui(Option<rbx_dom::Ref>),
    /// A running game's `Emit`/`Clear` calls, see
    /// `rbx_viewer::particle_burst` (per render thread).
    Bursts(Vec<(rbx_dom::Ref, Option<u32>)>),
    /// The pseudo-localization preview's locale, `None` for text as written,
    /// see `Headless::set_pseudo_locale`.
    PseudoLocale(Option<rbx_viewer::PseudoLocale>),
    /// The player's language's translations, see
    /// `Headless::set_translations`.
    Translations(Option<Arc<rbx_viewer::Translations>>),
    /// That device's safe-area insets, see `Headless::set_gui_safe_insets`.
    GuiSafeInsets(rbx_viewer::SafeInsets),
    /// Where a tool being configured would put the selection, the Align
    /// popover's live preview. An empty list clears it.
    Preview(Vec<glam::Mat4>),
    /// One layer of the world-space line segments drawn over the scene,
    /// see `Headless::set_lines`. An empty list clears that layer.
    Lines(usize, Vec<Segment>),
    /// One layer of flat world-space quads drawn under the lines, see
    /// `Headless::set_fills`. An empty list clears that layer.
    Fills(usize, Vec<rbx_viewer::Fill>),
    /// A terrain edit in progress, as the chunks it changed, see
    /// `Headless::preview_terrain`.
    TerrainPreview(TerrainChunks),
    /// An edit to the DOM, as the `Change` log it produced, patched into the
    /// scene instance by instance, see `Headless::apply_changes`. What
    /// travels with the log is a snapshot of the instances it names (see
    /// `WeakDom::snapshot`), never the tree: the thread keeps a mirror of
    /// the editor's DOM and brings it in step first, so one command costs
    /// the edit, not the place. The few edits that still need a full
    /// rebuild (see `rbx_viewer::Rebuild`) get one right there on the render
    /// thread, and are reported on stderr so the reason is on record.
    Changes(Vec<Snapshot>, Vec<Change>),
    /// The plugins' adornments, replacing the last set: they live in the
    /// plugin host, not the place, so the mirror holds them under its
    /// `Workspace` (where the viewer draws adornments) only for drawing.
    PluginAdornments(Vec<rbx_dom::Instance>),
    Visible(bool),
    /// The UI editor's canvas to draw, or `None` once it is off screen,
    /// see [`canvas`].
    Canvas(Option<canvas::Request>),
    /// The part of the canvas to draw and at what zoom, see
    /// [`canvas::Canvas::set_raster`].
    CanvasRaster(rbx_viewer::GuiRaster),
    /// Lets go of the viewer (`true`) or rebuilds it from the mirror
    /// (`false`); see [`Pump::park`].
    Park(bool),
    /// Rebuilds the scene from the mirror, which asks again for every asset
    /// that failed for this machine's reasons (offline, a dropped request).
    Refetch,
    Stop,
}

/// A frame to upload, carrying the flight speed and the graphics quality level as
/// of the moment it was drawn. `image` is empty on a message sent only to report
/// one of those two changing, and when the frame drawn was the picture already
/// handed over (see [`handed`]). `pose` is `Some` only on the (throttled) tick that
/// is due to report it, see [`POSE_SYNC_INTERVAL`] and [`due_pose`], so most
/// messages carry `None` even while the camera is moving every frame.
pub(super) struct Ready {
    pub(super) image: Option<Arc<gpui_kit::RenderImage>>,
    pub(super) size: (u32, u32),
    pub(super) speed: f32,
    /// The beta camera's speed multiplier, see `Headless::speed_multiplier`.
    pub(super) multiplier: Option<f32>,
    pub(super) level: u8,
    pub(super) pose: Option<Pose>,
    /// The camera this frame was actually drawn from, on every message rather
    /// than on the throttled tick `pose` uses. What the viewport unprojects a
    /// click with: a pick resolved against a pose up to `POSE_SYNC_INTERVAL`
    /// stale would select whatever was under the cursor a fifth of a second
    /// ago, which is exactly the moment after flying the camera when a user is
    /// most likely to click.
    pub(super) view: Option<Pose>,
    /// The file meshes the viewer's scene holds, on the first message and on
    /// the one after every rebuild, see `Headless::pick_meshes`. `None` the
    /// rest of the time: the geometry a click is tested against only changes
    /// when the scene does, and a handle onto it is all the UI thread keeps.
    pub(super) meshes: Option<Meshes>,
    /// Asset-fetch/decode warnings drained off the viewer since the previous
    /// tick, see `Headless::drain_warnings`. Empty on most ticks, same as
    /// `pose`, but unlike `pose` this is never throttled: a warning is worth
    /// showing the moment it exists, not on a sampled interval.
    pub(super) warnings: Vec<String>,
    /// Every wheel notch since the previous tick that landed on a scrolling
    /// frame (see [`Command::Wheel`]), oldest first. Never throttled, like
    /// `warnings`: the UI thread owns the DOM the scroll is written to.
    pub(super) scrolls: Vec<Scroll>,
    /// The UI editor's canvas, on the tick it was redrawn, see [`canvas`].
    pub(super) canvas: Option<canvas::Drawn>,
    /// The overlay's text objects that overflow under the pseudo locale,
    /// on the tick that list changed, see `Headless::gui_overflows`.
    pub(super) overflows: Option<Vec<Ref>>,
}

pub(super) struct Pump {
    commands: Sender<Command>,
    ready: Receiver<Ready>,
    stats: Arc<Stats>,
    /// Whether the thread has nothing to draw, see [`Pump::resting`].
    resting: Arc<AtomicBool>,
    /// Pictures sent and not yet polled, see [`MOST_UNSEEN`].
    unseen: Arc<AtomicUsize>,
    /// Joined on drop: the thread holds a GPU device of its own, and letting it
    /// draw into a window that is being torn down is how a driver crash starts.
    thread: Option<JoinHandle<()>>,
}

impl Pump {
    /// `dom` is the tree `viewer` was built from, handed over once: the
    /// thread keeps it as its mirror of the editor's DOM from here on, see
    /// [`Command::Changes`].
    pub(super) fn spawn(
        viewer: Headless,
        dom: WeakDom,
        interval: Duration,
        quality: QualityLevel,
    ) -> Self {
        let (commands, orders) = mpsc::channel();
        let (frames, ready) = mpsc::channel();
        let stats = Arc::new(Stats::default());
        let counters = stats.clone();
        let resting = Arc::new(AtomicBool::new(false));
        let rests = resting.clone();
        let unseen = Arc::new(AtomicUsize::new(0));
        let drawn = unseen.clone();

        let thread = thread::Builder::new()
            .name("rbxstudio-render".to_string())
            .spawn(move || {
                run(
                    viewer,
                    dom,
                    &orders,
                    &frames,
                    &counters,
                    &rests,
                    Opened {
                        interval,
                        quality,
                        unseen: drawn,
                    },
                )
            })
            .ok();
        if thread.is_none() {
            eprintln!("rbxstudio: no render thread could be started");
        }

        Pump {
            commands,
            ready,
            stats,
            resting,
            unseen,
            thread,
        }
    }

    pub(super) fn input(&self, event: CameraInput) {
        let _ = self.commands.send(Command::Input(event));
    }

    /// A wheel event at `at`: see [`Command::Wheel`].
    pub(super) fn wheel(&self, at: [f32; 2], scroll: Wheel, camera: f32) {
        let _ = self.commands.send(Command::Wheel { at, scroll, camera });
    }

    pub(super) fn resize(&self, size: (u32, u32)) {
        let _ = self.commands.send(Command::Size(size));
    }

    /// Retargets the render thread's own pacing, the actual throttle: unlike
    /// the UI thread's polling delay (`WorkspaceView::advance`'s return
    /// value), this is what stops the GPU render and readback themselves from
    /// running at the display's full rate while the window is unfocused.
    pub(super) fn play_feed(&self) -> Arc<PlayFeed> {
        let commands = self.commands.clone();
        let feed = PlayFeed::new(move || {
            let _ = commands.send(Command::Wake);
        });
        let _ = self.commands.send(Command::Feed(Some(feed.clone())));
        feed
    }

    pub(super) fn end_play_feed(&self) {
        let _ = self.commands.send(Command::Feed(None));
    }

    pub(super) fn set_interval(&self, interval: Duration) {
        let _ = self.commands.send(Command::Interval(interval));
    }

    /// Switches the graphics quality mode, `Automatic` included.
    pub(super) fn quality(&self, mode: QualityLevel) {
        let _ = self.commands.send(Command::Quality(mode));
    }

    pub(super) fn camera_feel(&self, feel: CameraFeel) {
        let _ = self.commands.send(Command::CameraFeel(feel));
    }

    pub(super) fn focus_on(&self, eye: [f32; 3], target: [f32; 3]) {
        let _ = self.commands.send(Command::FocusOn { eye, target });
    }

    pub(super) fn look_at(&self, eye: [f32; 3], target: [f32; 3], fov: f32) {
        let _ = self.commands.send(Command::LookAt { eye, target, fov });
    }

    pub(super) fn place_ortho(&self, span: Option<(f32, rbx_viewer::OrthoAxis)>) {
        let _ = self.commands.send(Command::PlaceOrtho(span));
    }

    pub(super) fn isolation(&self, roots: Option<Vec<rbx_dom::Ref>>) {
        let _ = self.commands.send(Command::Isolation(roots));
    }

    pub(super) fn layer_filter(&self, only: Option<Vec<rbx_dom::Ref>>, hidden: Vec<rbx_dom::Ref>) {
        let _ = self.commands.send(Command::LayerFilter(only, hidden));
    }

    pub(super) fn calibration(&self, calibration: Calibration) {
        let _ = self.commands.send(Command::Calibration(calibration));
    }

    /// Swaps the main camera between perspective and orthographic projection.
    pub(super) fn orthographic(&self, orthographic: bool) {
        let _ = self.commands.send(Command::Orthographic(orthographic));
    }

    pub(super) fn player_gui(&self, player_gui: Option<rbx_dom::Ref>) {
        let _ = self.commands.send(Command::PlayerGui(player_gui));
    }

    pub(super) fn bursts(&self, bursts: Vec<(rbx_dom::Ref, Option<u32>)>) {
        let _ = self.commands.send(Command::Bursts(bursts));
    }

    /// Draws with flat, shadowless light, or with the place's own again.
    pub(super) fn fullbright(&self, fullbright: bool) {
        let _ = self.commands.send(Command::Fullbright(fullbright));
    }

    /// Switches whether the selection outline is depth-tested against the
    /// scene or drawn through it.
    pub(super) fn selection_occluded(&self, occluded: bool) {
        let _ = self.commands.send(Command::SelectionOccluded(occluded));
    }

    /// Tints parts by cost, or nothing with an empty list.
    pub(super) fn heat(&self, bins: Vec<rbx_viewer::perf::HeatBin>) {
        let _ = self.commands.send(Command::Heat(bins));
    }

    /// Outlines what `selected` covers in the viewport.
    pub(super) fn select(&self, selected: Vec<Selected>) {
        let _ = self.commands.send(Command::Selection(selected));
    }

    /// Outlines the hovered part in the viewport, distinctly from the
    /// selection, `None` clears it.
    pub(super) fn hover(&self, selected: Vec<Selected>) {
        let _ = self.commands.send(Command::Hover(selected));
    }

    /// Draws ghost boxes where the tool being configured would put the
    /// selection, see `Headless::set_preview`.
    pub(super) fn preview(&self, boxes: Vec<glam::Mat4>) {
        let _ = self.commands.send(Command::Preview(boxes));
    }

    /// Draws one layer of line segments over the scene, see
    /// `Headless::set_lines`.
    pub(super) fn terrain_preview(&self, chunks: TerrainChunks) {
        let _ = self.commands.send(Command::TerrainPreview(chunks));
    }

    pub(super) fn lines(&self, layer: usize, segments: Vec<Segment>) {
        let _ = self.commands.send(Command::Lines(layer, segments));
    }

    /// Fills one layer of flat quads under the lines, see
    /// `Headless::set_fills`.
    pub(super) fn fills(&self, layer: usize, fills: Vec<rbx_viewer::Fill>) {
        let _ = self.commands.send(Command::Fills(layer, fills));
    }

    /// Shows or hides the transform tool's draggers over the selection.
    pub(super) fn gizmo(&self, gizmo: Option<Gizmo>) {
        let _ = self.commands.send(Command::Gizmo(gizmo));
    }

    /// Lays the GUI overlay out as a `screen`-pixel device, or at the
    /// frame's own size with `None`.
    pub(super) fn gui_screen(&self, screen: Option<(u32, u32)>) {
        let _ = self.commands.send(Command::GuiScreen(screen));
    }

    pub(super) fn gui_scale(&self, scale: f32) {
        let _ = self.commands.send(Command::GuiScale(scale));
    }

    pub(super) fn screen_gui_shown(&self, shown: bool) {
        let _ = self.commands.send(Command::ScreenGuiShown(shown));
    }

    pub(super) fn pseudo_locale(&self, locale: Option<rbx_viewer::PseudoLocale>) {
        let _ = self.commands.send(Command::PseudoLocale(locale));
    }

    pub(super) fn translations(&self, translations: Option<Arc<rbx_viewer::Translations>>) {
        let _ = self.commands.send(Command::Translations(translations));
    }

    pub(super) fn gui_safe_insets(&self, insets: rbx_viewer::SafeInsets) {
        let _ = self.commands.send(Command::GuiSafeInsets(insets));
    }

    /// Patches the viewer's scene for one edit's `Change` log, see
    /// [`Command::Changes`].
    pub(super) fn apply_changes(&self, snapshots: Vec<Snapshot>, changes: Vec<Change>) {
        let _ = self.commands.send(Command::Changes(snapshots, changes));
    }

    /// Replaces the plugins' adornments drawn over the scene.
    pub(super) fn plugin_adornments(&self, adornments: Vec<rbx_dom::Instance>) {
        let _ = self.commands.send(Command::PluginAdornments(adornments));
    }

    /// Tells the render thread whether the panel is actually on screen, the
    /// dock only mounts the active tab of a group, so a hidden viewport never
    /// calls back into `render` to report a size. Draws stop entirely while
    /// it is not, rather than going on into a picture nobody can see.
    pub(super) fn set_visible(&self, visible: bool) {
        let _ = self.commands.send(Command::Visible(visible));
    }

    /// Asks for the UI editor's canvas, or stops drawing it, see
    /// [`canvas`]. Sending the same request again costs nothing.
    pub(super) fn canvas(&self, request: Option<canvas::Request>) {
        let _ = self.commands.send(Command::Canvas(request));
    }

    /// Asks for the canvas drawn at `raster`, see [`canvas`].
    pub(super) fn canvas_raster(&self, raster: rbx_viewer::GuiRaster) {
        let _ = self.commands.send(Command::CanvasRaster(raster));
    }

    /// Asks for one frame at the panel's last known size, see
    /// [`Command::Capture`].
    pub(super) fn capture(&self, at: Option<([f32; 3], [f32; 3])>) -> Receiver<Captured> {
        let (reply, answer) = mpsc::channel();
        if let Err(mpsc::SendError(Command::Capture { reply, .. })) =
            self.commands.send(Command::Capture { at, reply })
        {
            let _ = reply.send(Err(t!("misc12-capture-closed").to_string()));
        }
        answer
    }

    /// Drops the viewer (scene, GPU device, decoded assets) while the place
    /// is not on screen, keeping the mirror, camera and view; unparking
    /// rebuilds it from the mirror. Every command sent meanwhile waits and
    /// is applied, in order, once it is back.
    pub(super) fn park(&self, parked: bool) {
        let _ = self.commands.send(Command::Park(parked));
    }

    /// Fetches again what failed while the network was gone: the scene is
    /// rebuilt from the mirror, and a rebuild asks for every asset that
    /// failed for this machine's reasons (see `Headless::reload`).
    pub(super) fn refetch(&self) {
        let _ = self.commands.send(Command::Refetch);
    }

    /// Whether the thread is still there to draw: it ends once the view is
    /// dropped, or when a scene it had to rebuild could not be.
    pub(super) fn alive(&self) -> bool {
        self.thread
            .as_ref()
            .is_some_and(|thread| !thread.is_finished())
    }

    /// The next message waiting, without ever blocking the UI thread.
    pub(super) fn poll(&self) -> Option<Ready> {
        let ready = self.ready.try_recv().ok()?;
        if ready.image.is_some() {
            self.unseen.fetch_sub(1, Ordering::Relaxed);
        }
        Some(ready)
    }

    /// Whether the thread is idle by choice, visible, but with nothing that
    /// would change the picture, rather than stalled: no frame is coming
    /// until something does, so no frame arriving says nothing about whether
    /// the panel is still on screen (see `super::presence`).
    pub(super) fn resting(&self) -> bool {
        self.resting.load(Ordering::Relaxed)
    }

    /// The same counters, for a paint that outlives the borrow.
    pub(super) fn stats_handle(&self) -> Arc<Stats> {
        self.stats.clone()
    }

    pub(super) fn stats(&self) -> &Stats {
        &self.stats
    }
}

impl Drop for Pump {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What the thread opens with: the frame budget it paces itself to, and the
/// quality mode the command line asked for.
struct Opened {
    interval: Duration,
    quality: QualityLevel,
    unseen: Arc<AtomicUsize>,
}

fn run(
    mut viewer: Headless,
    mut mirror: WeakDom,
    commands: &Receiver<Command>,
    frames: &Sender<Ready>,
    stats: &Stats,
    resting: &AtomicBool,
    opened: Opened,
) {
    let Opened {
        interval,
        quality,
        unseen,
    } = opened;
    let mut interval = interval;
    // ponytail: `Quality`'s automatic-level target (`target_hz`) is fixed at
    // this full-focus budget for the thread's whole life, even once
    // `Command::Interval` later slows `interval` itself down while
    // unfocused, Automatic then keeps sizing the level for the display's
    // full rate rather than the looser unfocused one, which only leaves
    // headroom on the table, never breaks anything. Upgrade path: fold the
    // new budget into `quality` too wherever `Command::Interval` is applied,
    // the way `Command::Quality` already reaches `quality.set`.
    let mut quality = Quality::new(quality, interval, &mut viewer);
    viewer.set_bgra_frames(true);
    // The place is read and its scene built: what that took to get there
    // is free now.
    rbx_sim::heap::trim_soon();
    let mut handed = handed::Handed::default();
    let mut size = (0, 0);
    let mut visible = true;
    let mut in_flight = false;
    // Owed from the start: nothing has been drawn yet.
    let mut owed = true;
    let mut ticked = Instant::now();
    let mut speed = viewer.speed();
    let mut multiplier = viewer.speed_multiplier();
    let mut idle = false;
    let mut due = Instant::now();
    let mut shown = viewer.quality().resolved();
    // `Instant::now()`, not `ticked`: due right away, so a place that opens
    // already aimed at its own saved `Camera` reports that pose once even with
    // zero input, see `due_pose`'s doc comment.
    let mut pose_due = Instant::now();
    let mut pose_sent = None;
    // True to begin with: the scene the thread opened with is as new to the
    // UI thread as any rebuilt one.
    let mut rebuilt = true;
    let mut scrolls = Vec::new();
    let mut canvas = canvas::Canvas::default();
    let mut joints = JointSolver::new();
    let mut overlay: Option<rbx_viewer::OverlayColors> = None;
    let mut plugin_adornments = Vec::new();
    let mut park = false;
    let mut motion: Option<Motion> = None;
    let mut free: Option<Pose> = None;
    let mut pseudo = None;
    let mut translations = None;
    let mut overflows_sent = Vec::new();
    // Commands that arrived while parked, applied once the viewer is back.
    let mut held = Vec::new();
    let mut captures = Vec::new();

    loop {
        let flow = panic::catch_unwind(AssertUnwindSafe(|| {
            let mut slow = super::stats::Slow::start();
            let wait =
                (idle && held.is_empty()).then_some(if visible { interval } else { IDLE_WAIT });
            if !drain(
                commands,
                Rendering {
                    viewer: &mut viewer,
                    mirror: &mut mirror,
                    joints: &mut joints,
                    quality: &mut quality,
                    size: &mut size,
                    visible: &mut visible,
                    rebuilt: &mut rebuilt,
                    scrolls: &mut scrolls,
                    interval: &mut interval,
                    canvas: &mut canvas,
                    owed: &mut owed,
                    plugin_adornments: &mut plugin_adornments,
                    park: &mut park,
                    motion: &mut motion,
                    free: &mut free,
                    pseudo: &mut pseudo,
                    translations: &mut translations,
                    captures: &mut captures,
                },
                wait,
                std::mem::take(&mut held),
            ) {
                return Flow::Stop;
            }
            if idle {
                // Woken from rest: this tick's beat starts now, not when the
                // rest began.
                due = Instant::now();
                slow = super::stats::Slow::start();
            }
            slow.lap("commands");
            if park {
                return Flow::Park;
            }

            // Polled because a theme switch happens on the UI thread and sends
            // no command; this is one `Arc` read per frame.
            let colors = rbx_viewer::OverlayColors {
                selection: crate::tokens::linear(crate::tokens::viewport_selection()),
                hover: crate::tokens::linear(crate::tokens::viewport_hover()),
                preview: crate::tokens::linear(crate::tokens::viewport_preview()),
            };
            if overlay != Some(colors) {
                viewer.set_overlay_colors(colors);
                overlay = Some(colors);
                owed = true;
            }

            // A script's `Emit`/`Clear` on a particle emitter, from the Command
            // Bar or a plugin: queued by the VM, played by the next frame.
            for (emitter, burst) in rbx_lua::take_world_particle_bursts() {
                rbx_viewer::particle_burst(emitter, burst);
            }
            for (emitter, burst) in rbx_lua::take_particle_bursts() {
                rbx_viewer::gui_particle_burst(emitter, burst);
            }
            let now = Instant::now();
            // A running game's parts and camera, where they are between two of
            // its steps at this instant.
            let mut moving = false;
            if let Some(motion) = motion.as_mut() {
                let mut moved = motion.advance(now, &mut mirror);
                stats.posed(moved.steps);
                owed |=
                    !moved.changes.is_empty() || !moved.posed.is_empty() || moved.camera.is_some();
                let mut slow = Vec::new();
                patched(
                    viewer.pose_parts(&mirror, &moved.posed, &mut slow),
                    &mut rebuilt,
                );
                motion.slowed(&slow);
                moved
                    .changes
                    .extend(slow.into_iter().map(|referent| Change::Property {
                        referent,
                        name: "CFrame".to_owned(),
                    }));
                patch(&mut viewer, &mirror, &moved.changes, &mut rebuilt);
                if let Some((eye, target, fov)) = moved.camera {
                    // Where the view's own camera was, for when the game's
                    // lets go of it.
                    free.get_or_insert_with(|| viewer.view_pose());
                    viewer.open_at(eye, target, fov);
                } else if moved.camera_ended {
                    free_camera(&mut viewer, free.take());
                    owed = true;
                }
                moving = motion.moving();
            }
            slow.lap("motion");
            let changed = viewer.tick(step(now.duration_since(ticked), interval));
            slow.lap("tick");
            if !captures.is_empty() {
                capture(
                    &mut viewer,
                    &mut mirror,
                    (motion.as_mut(), &mut free),
                    (size, &mut rebuilt),
                    std::mem::take(&mut captures),
                );
                owed = true;
            }
            ticked = now;

            // Not `||`: `animating` is only worth asking once nothing else asked.
            let wanted = visible && (std::mem::take(&mut owed) | changed || viewer.animating());
            // The UI thread is behind on the pictures it already has: this one
            // waits a tick, still owed.
            let held = wanted && unseen.load(Ordering::Relaxed) >= MOST_UNSEEN;
            owed = held;
            let draw = wanted && !held;
            // The frame about to be drawn comes back in this very tick if the
            // GPU is done with it before the next one is due: time this thread
            // would only sleep through, and a whole frame less between a key
            // and its picture.
            viewer.set_frame_deadline(due + interval - AFTER_FRAME);
            let frame = next_frame(&mut viewer, size, draw, &mut in_flight, stats);
            slow.lap("frame");
            // Nothing to draw, and the last frame queued already collected: wait
            // for an event rather than for the clock, for no longer than a frame
            // while visible, since the camera and the asset pool are only ever
            // looked at from here.
            idle = !draw && !held && frame.is_none() && !in_flight && !moving;
            resting.store(visible && idle, Ordering::Relaxed);
            if idle {
                stats.rested();
            }

            let current = viewer.speed();
            let told =
                (current - speed).abs() > f32::EPSILON || viewer.speed_multiplier() != multiplier;
            speed = current;
            multiplier = viewer.speed_multiplier();
            let cost = frame.as_ref().map(|frame| frame.cost);
            if let Some(frame) = &frame {
                shown = frame.level;
            }

            let view = Some(viewer.view_pose());
            let pose = due_pose(viewer.pose(), pose_sent, now >= pose_due);
            if let Some(pose) = pose {
                pose_sent = Some(pose);
                pose_due = now + POSE_SYNC_INTERVAL;
            }

            let warnings = viewer.drain_warnings();
            // Either a command rebuilt the scene, or an asset landed on this tick
            // and was swapped into it, both mean new geometry to pick against.
            let meshes = (std::mem::take(&mut rebuilt) | viewer.pick_meshes_changed())
                .then(|| viewer.pick_meshes());
            // A swap-in is news to the canvas as much as to the scene.
            if meshes.is_some() {
                canvas.touch();
            }
            let drawn = canvas.draw(&mut viewer);
            let scrolled = std::mem::take(&mut scrolls);
            let overflows = Some(viewer.gui_overflows()).filter(|now| *now != overflows_sent);
            if let Some(now) = &overflows {
                overflows_sent.clone_from(now);
            }

            let image = frame.and_then(|frame| handed.image(frame.pixels, size, &mut viewer));
            if image.is_some() {
                unseen.fetch_add(1, Ordering::Relaxed);
                due = phase(due, interval, Instant::now(), stats.last_paint());
            }
            if (image.is_some()
                || told
                || pose.is_some()
                || !warnings.is_empty()
                || meshes.is_some()
                || !scrolled.is_empty()
                || drawn.is_some()
                || overflows.is_some())
                && frames
                    .send(Ready {
                        image,
                        size,
                        speed,
                        multiplier,
                        level: shown,
                        pose,
                        view,
                        meshes,
                        warnings,
                        scrolls: scrolled,
                        canvas: drawn,
                        overflows,
                    })
                    .is_err()
            {
                return Flow::Stop;
            }

            // After the frame was handed over, never before: a level change rebuilds
            // the renderer, and the upload it would otherwise wait behind is the
            // whole reason this thread exists. The UI thread's upload is not
            // fed: it moves a full-size picture whatever the level, so a slow
            // one only ever walked the level down for nothing.
            if let Some(cost) = cost {
                quality.record(cost, &mut viewer);
            }

            slow.lap("handover");
            slow.report();
            stats.report(interval, shown);
            let now = Instant::now();
            due = deadline(due, interval, now);
            if idle {
                // Nothing to be on time for: the next frame starts when the next
                // event does.
                due = now;
            } else if let Some(rest) = due.checked_duration_since(now) {
                thread::sleep(rest);
            }
            Flow::Next
        }));
        // A panic drops the scene where it stood, mid-frame: the frame that
        // panicked is lost, but the scene is built again from the mirror like
        // an unparked one, so the viewport (and `screen_capture`) keep going
        // rather than closing for good.
        let resumed = match flow {
            Ok(Flow::Next) => continue,
            Ok(Flow::Stop) => return,
            Ok(Flow::Park) => {
                park = false;
                parked(viewer.park(), &mirror, commands, resting)
            }
            Err(_) => {
                eprintln!("rbxstudio: the viewport's renderer panicked, rebuilding the scene");
                in_flight = false;
                resume(viewer.park(), &mirror).map(|viewer| (viewer, Vec::new()))
            }
        };
        let Some((resumed, waiting)) = resumed else {
            return;
        };
        viewer = resumed;
        viewer.set_bgra_frames(true);
        viewer.set_pseudo_locale(pseudo);
        viewer.set_translations(translations.clone());
        held = waiting;
        rebuilt = true;
        owed = true;
        overlay = None;
    }
}

/// How one turn of `run`'s loop ended.
enum Flow {
    Next,
    Park,
    Stop,
}

/// What the rest of a tick needs once its frame is back: handing it over
/// and the bookkeeping after, with room for a late wake.
const AFTER_FRAME: Duration = Duration::from_millis(2);

/// How far into the UI thread's paint beat a picture should be handed over,
/// as a share of a frame: just after a paint, so the UI thread has most of
/// a frame to collect it before the next one. Two loops each keeping their
/// own 75 Hz beat drift through each other: where they line up, two
/// pictures land between two paints and one is never seen, and the next
/// paint has nothing new.
const HANDED_PHASE: f64 = 0.1;
/// How much of the distance to [`HANDED_PHASE`] one frame closes, and the
/// most it moves the beat by, as shares of a frame: slow enough that a
/// frame that ran long once does not throw the beat about.
const PHASE_GAIN: f64 = 0.25;
const MOST_PHASE_STEP: f64 = 0.1;

/// The next frame's `due`, nudged so pictures are handed over at
/// [`HANDED_PHASE`] of the UI thread's paint beat, which repeats every
/// `interval` from `painted`, its last paint. `handed` is when this one was.
fn phase(due: Instant, interval: Duration, handed: Instant, painted: Option<Instant>) -> Instant {
    let Some(since) = painted
        .map(|painted| handed.saturating_duration_since(painted))
        .filter(|since| *since < interval * 8)
    else {
        return due;
    };
    let frame = interval.as_secs_f64();
    let at = since.as_secs_f64().rem_euclid(frame) / frame;
    let off = (HANDED_PHASE - at + 0.5).rem_euclid(1.) - 0.5;
    let step = (off * PHASE_GAIN).clamp(-MOST_PHASE_STEP, MOST_PHASE_STEP) * frame;
    match step >= 0. {
        true => due + Duration::from_secs_f64(step),
        false => due
            .checked_sub(Duration::from_secs_f64(-step))
            .unwrap_or(due),
    }
}

/// When the next frame is due: one budget after the last one was, never in the
/// past.
///
/// Sleeping "what is left of the budget" instead would lose a frame every few:
/// each sleep overshoots by a millisecond or two, and counted from `now` that
/// overshoot is never made up, 75 Hz asked for, 60 delivered.
fn deadline(previous: Instant, interval: Duration, now: Instant) -> Instant {
    (previous + interval).max(now)
}

/// A frame off the GPU, with what it cost this thread and the quality level it
/// was drawn at.
struct Frame {
    pixels: Vec<u8>,
    /// Render plus readback. The upload is the UI thread's share and is added
    /// where the manager is fed, not here. Time spent waiting for the GPU out
    /// of the tick's spare time (`Rendered::awaited`) is not a cost: the
    /// thread would have slept it.
    cost: Duration,
    level: u8,
}

/// Draws the frame the viewport is owed, or collects the one still in flight.
///
/// `draw` is false both while the panel is hidden and while nothing would
/// change the picture; either way the frame queued last is collected once,
/// so the one on screen is the latest.
///
/// Panels the dock is not currently showing never report a size, the active
/// tab of a group is the only one mounted, so a hidden viewport's `render`
/// simply never runs to say otherwise, but `visible` is driven by that same
/// absence (see `WorkspaceView::advance`), which is what actually stops the
/// draw: a size left over from before the tab was switched away is not enough
/// on its own. Going invisible still has to collect the frame queued just
/// before it happened, or the view would stand one frame short once it comes
/// back; going visible again starts drawing every tick, at rest or not, which
/// is what keeps animated content (particles, `Trail`, `Clouds`) moving
/// without camera input.
fn next_frame(
    viewer: &mut Headless,
    size: (u32, u32),
    draw: bool,
    in_flight: &mut bool,
    stats: &Stats,
) -> Option<Frame> {
    if size.0 == 0 || size.1 == 0 || !draw {
        let draining = std::mem::replace(in_flight, false);
        return if draining {
            drain_pending_frame(viewer, stats)
        } else {
            None
        };
    }
    *in_flight = true;

    // Read before the frame is queued, because that is the frame it applies to:
    // what comes back below was queued at the previous call, so a level that
    // just changed reaches the label one frame early.
    let level = viewer.quality().resolved();
    let rendered = viewer.render_frame(size.0, size.1);

    match rendered {
        Ok(Some(rendered)) => {
            stats.drew(rendered.render, rendered.readback + rendered.awaited);
            Some(Frame {
                pixels: rendered.pixels,
                cost: rendered.render + rendered.readback,
                level,
            })
        }
        Ok(None) => None,
        Err(err) => {
            eprintln!("rbxstudio: {err}");
            None
        }
    }
}

/// Collects the one frame `render_frame` had already queued when the viewport
/// stopped being visible or came to rest, without queuing another behind it.
fn drain_pending_frame(viewer: &mut Headless, stats: &Stats) -> Option<Frame> {
    let level = viewer.quality().resolved();
    match viewer.take_frame() {
        Ok(Some(rendered)) => {
            stats.drew(rendered.render, rendered.readback + rendered.awaited);
            Some(Frame {
                pixels: rendered.pixels,
                cost: rendered.render + rendered.readback,
                level,
            })
        }
        Ok(None) => None,
        Err(err) => {
            eprintln!("rbxstudio: {err}");
            None
        }
    }
}

/// A `screen_capture` waiting for the tick: where the camera stands for
/// it, if it says, and where the shot goes.
type Asked = (Option<([f32; 3], [f32; 3])>, Sender<Captured>);

/// Everything a command may reach: the viewer, what it draws at, the size it
/// draws at and whether the panel is currently visible.
struct Rendering<'a> {
    viewer: &'a mut Headless,
    /// The editor's DOM as this thread last saw it, see [`Command::Changes`].
    mirror: &'a mut WeakDom,
    /// Poses the mirror's parts from their joints' `Transform`, which is all
    /// the animation editor writes, see [`JointSolver`].
    joints: &'a mut JointSolver,
    quality: &'a mut Quality,
    size: &'a mut (u32, u32),
    visible: &'a mut bool,
    /// Set by any command that rebuilt the scene, so the tick that follows
    /// reports the geometry the UI thread now has to pick against, see
    /// [`Ready::meshes`].
    rebuilt: &'a mut bool,
    /// The wheel notches that landed on a scrolling frame this tick, for
    /// [`Ready::scrolls`].
    scrolls: &'a mut Vec<Scroll>,
    /// The budget the loop is currently pacing itself to, see
    /// [`Command::Interval`]. Note: this is only the *pacing* budget;
    /// `quality`'s automatic-level target stays fixed to the rate `Quality::new`
    /// opened with, not to this, see this module's `run` for why that's fine.
    interval: &'a mut Duration,
    canvas: &'a mut canvas::Canvas,
    /// Set by every command, so the tick that follows draws: nearly all of
    /// them change the picture, and one frame for one that did not is cheap.
    owed: &'a mut bool,
    /// The plugin adornments the mirror holds, see
    /// [`Command::PluginAdornments`].
    plugin_adornments: &'a mut Vec<Ref>,
    /// Set by [`Command::Park`]; `run` parks once the batch is through.
    park: &'a mut bool,
    /// A running game's feed, see [`Command::Feed`].
    motion: &'a mut Option<Motion>,
    /// The free camera's pose from before a fed game's camera took the
    /// view, to go back to.
    free: &'a mut Option<Pose>,
    /// What [`Command::PseudoLocale`] last set, put back after a park.
    pseudo: &'a mut Option<rbx_viewer::PseudoLocale>,
    /// What [`Command::Translations`] last set, put back after a park.
    translations: &'a mut Option<Arc<rbx_viewer::Translations>>,
    /// The `screen_capture` frames asked for, drawn later in the tick.
    captures: &'a mut Vec<Asked>,
}

/// Applies everything the UI thread has asked for, blocking for up to `idle`
/// for the first order while there is nothing to draw. Returns `false` once
/// the view is gone.
fn drain(
    commands: &Receiver<Command>,
    mut rendering: Rendering<'_>,
    idle: Option<Duration>,
    held: Vec<Command>,
) -> bool {
    if let Some(wait) = idle {
        match commands.recv_timeout(wait) {
            Ok(command) => {
                *rendering.owed = true;
                if !apply(command, &mut rendering) {
                    return false;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }

    let mut queued = held;
    loop {
        match commands.try_recv() {
            Ok(command) => queued.push(command),
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => return false,
        }
    }
    if !queued.is_empty() {
        *rendering.owed = true;
    }
    for command in coalesce(queued) {
        if !apply(command, &mut rendering) {
            return false;
        }
    }
    true
}

/// Holds every command until the viewer is asked back, then rebuilds it
/// from `mirror` and hands the held commands back to be applied in order.
/// `None` once the view is gone or the rebuild fails.
fn parked(
    parked: Parked,
    mirror: &WeakDom,
    commands: &Receiver<Command>,
    resting: &AtomicBool,
) -> Option<(Headless, Vec<Command>)> {
    resting.store(true, Ordering::Relaxed);
    // A parked scene is hundreds of megabytes nobody will ask for until it
    // is rebuilt.
    rbx_sim::heap::trim();
    let mut held = Vec::new();
    loop {
        match commands.recv().ok()? {
            Command::Park(false) => break,
            Command::Park(true) | Command::Wake => {}
            Command::Stop => return None,
            command => held.push(command),
        }
    }
    resume(parked, mirror).map(|viewer| (viewer, held))
}

/// The scene built again from `mirror`; `None` when it cannot be.
fn resume(parked: Parked, mirror: &WeakDom) -> Option<Headless> {
    parked
        .resume(mirror)
        .map_err(|err| eprintln!("rbxstudio: the scene could not be rebuilt: {err}"))
        .ok()
}

/// Folds every run of consecutive [`Command::Changes`] into one, keeping
/// everything else where it was.
///
/// A drag sends one change batch per mouse-move event, and a mouse reports
/// far more of those than the display draws frames, up to a thousand a
/// second. Each batch is a hint about *which* instances to re-read from the
/// mirror (see `Headless::apply_changes`), never a value, so applying the
/// union once is the same picture as applying each in turn, while the
/// per-batch cost that does not scale with the edit (the effect, GUI and
/// light plans a moved part's children invalidate) is paid once a frame
/// instead of once a move. Without this a place big enough for those plans
/// to cost a few milliseconds fell behind the mouse and stayed there for
/// the whole gesture. Snapshots keep their order, so the mirror ends up
/// where the last batch left it.
///
/// Line segments are folded past as well: a drag's guides move with it and
/// send a fresh list almost every step, between one change batch and the
/// next, and a list replaces whatever that layer held before, so only the
/// last one per layer is kept, and the batches either side of it still
/// fold into one.
fn coalesce(commands: Vec<Command>) -> Vec<Command> {
    let mut folded: Vec<Command> = Vec::with_capacity(commands.len());
    for command in commands {
        match command {
            Command::Changes(more, further) => {
                let open = folded
                    .iter_mut()
                    .rev()
                    .find(|queued| !matches!(queued, Command::Lines(..) | Command::Fills(..)));
                if let Some(Command::Changes(snapshots, changes)) = open {
                    snapshots.extend(more);
                    changes.extend(further);
                } else {
                    folded.push(Command::Changes(more, further));
                }
            }
            // Its work was done by arriving: kept, one a step of a game kept
            // every batch behind it from folding.
            Command::Wake => {}
            Command::Lines(layer, segments) => {
                folded
                    .retain(|queued| !matches!(queued, Command::Lines(held, _) if *held == layer));
                folded.push(Command::Lines(layer, segments));
            }
            Command::Fills(layer, fills) => {
                folded
                    .retain(|queued| !matches!(queued, Command::Fills(held, _) if *held == layer));
                folded.push(Command::Fills(layer, fills));
            }
            // Back to back, two previews are one: each carries whole chunks,
            // and the later copy of a chunk is the one that stands.
            Command::TerrainPreview(chunks) => match folded.last_mut() {
                Some(Command::TerrainPreview(held)) => {
                    held.retain(|(key, _)| !chunks.iter().any(|(new, _)| new == key));
                    held.extend(chunks);
                }
                _ => folded.push(Command::TerrainPreview(chunks)),
            },
            command => folded.push(command),
        }
    }
    folded
}

fn apply(command: Command, rendering: &mut Rendering<'_>) -> bool {
    match command {
        Command::Input(event) => rendering.viewer.input(event),
        Command::Feed(feed) => {
            let mut back = Vec::new();
            if let Some(mut over) = rendering.motion.take() {
                over.release(rendering.mirror, &mut back);
            }
            patch(rendering.viewer, rendering.mirror, &back, rendering.rebuilt);
            free_camera(rendering.viewer, rendering.free.take());
            *rendering.motion = feed.map(Motion::new);
        }
        Command::Wake => {}
        Command::Wheel { at, scroll, camera } => {
            match rendering.viewer.gui_scroll_target(at, scroll.axis) {
                Some(target) => rendering.scrolls.push(Scroll::of(target, scroll)),
                None => {
                    rendering.viewer.set_cursor(Some(at));
                    rendering
                        .viewer
                        .input(CameraInput::Wheel { notches: camera });
                }
            }
        }
        Command::Size(new) => *rendering.size = new,
        Command::Interval(new) => *rendering.interval = new,
        Command::Quality(mode) => rendering.quality.set(mode, rendering.viewer),
        Command::Orthographic(orthographic) => rendering.viewer.set_orthographic(orthographic),
        Command::Fullbright(fullbright) => rendering.viewer.set_fullbright(fullbright),
        Command::PlayerGui(player_gui) => patched(
            rendering
                .viewer
                .set_player_gui(rendering.mirror, player_gui),
            rendering.rebuilt,
        ),
        Command::Bursts(bursts) => {
            for (emitter, burst) in bursts {
                rbx_viewer::particle_burst(emitter, burst);
            }
        }
        Command::CameraFeel(feel) => rendering.viewer.set_camera_feel(feel),
        // Studio's own default field of view.
        Command::LookAt { eye, target, fov } => rendering.viewer.open_at(eye, target, fov),
        Command::FocusOn { eye, target } => rendering.viewer.focus_on(eye, target),
        Command::PlaceOrtho(span) => {
            rendering.viewer.set_place_orthographic(span.is_some());
            if let Some((size, axis)) = span {
                rendering.viewer.set_ortho_span(size, axis);
            }
        }
        Command::Isolation(roots) => rendering.viewer.set_isolation(roots),
        Command::LayerFilter(only, hidden) => rendering.viewer.set_layer_filter(only, hidden),
        Command::Calibration(calibration) => rendering.viewer.set_calibration(calibration),
        Command::SelectionOccluded(occluded) => rendering.viewer.set_selection_occluded(occluded),
        Command::Heat(bins) => rendering.viewer.set_heat(bins),
        Command::Selection(selected) => rendering.viewer.set_selection(&selected),
        Command::Hover(selected) => rendering.viewer.set_hover(selected),
        Command::Preview(boxes) => rendering.viewer.set_preview(boxes),
        Command::Lines(layer, segments) => rendering.viewer.set_lines(layer, segments),
        Command::Fills(layer, fills) => rendering.viewer.set_fills(layer, fills),
        Command::TerrainPreview(chunks) => rendering.viewer.preview_terrain(chunks),
        Command::Gizmo(gizmo) => rendering.viewer.set_gizmo(gizmo),
        Command::GuiScreen(screen) => rendering.viewer.set_gui_screen(screen),
        Command::GuiScale(scale) => rendering.viewer.set_gui_scale(scale),
        Command::ScreenGuiShown(shown) => rendering.viewer.set_screen_gui_shown(shown),
        Command::PseudoLocale(locale) => {
            *rendering.pseudo = locale;
            rendering.viewer.set_pseudo_locale(locale);
            rendering.canvas.touch();
        }
        Command::Translations(translations) => {
            rendering.translations.clone_from(&translations);
            rendering.viewer.set_translations(translations);
            rendering.canvas.touch();
        }
        Command::GuiSafeInsets(insets) => rendering.viewer.set_gui_safe_insets(insets),
        Command::Changes(snapshots, changes) => {
            rendering.canvas.touch();
            let mut changes = changes;
            match rendering.motion.as_mut() {
                // A running game poses its own parts: they arrive posed, and
                // laying every joint of the place out again here for each
                // batch a script wrote a `Transform` in held a heavy place's
                // view to a few frames a second.
                Some(motion) => {
                    let brought: Vec<Ref> = snapshots.iter().map(Snapshot::referent).collect();
                    rendering.mirror.mirror(snapshots);
                    motion.reassert(rendering.mirror, &brought, &mut changes);
                }
                None => {
                    rendering.mirror.mirror(snapshots);
                    // The editor's parts arrive at rest; a pose is put on
                    // here, as Roblox's Animator puts one on from
                    // `Motor6D.Transform`.
                    let posed = rendering.joints.solve(rendering.mirror, &changes);
                    changes.extend(posed);
                }
            }
            patch(
                rendering.viewer,
                rendering.mirror,
                &changes,
                rendering.rebuilt,
            );
        }
        Command::PluginAdornments(adornments) => {
            let changes =
                swap_plugin_adornments(rendering.mirror, rendering.plugin_adornments, adornments);
            match rendering.viewer.apply_changes(rendering.mirror, &changes) {
                Ok(Applied::Patched) => {}
                Ok(Applied::Rebuilt(why)) => {
                    *rendering.rebuilt = true;
                    eprintln!("rbxstudio: scene rebuilt: {why}");
                }
                Err(err) => eprintln!("rbxstudio: plugin adornments failed: {err}"),
            }
        }
        // Drawn once the tick has the game's latest step in, see `capture`.
        Command::Capture { at, reply } => rendering.captures.push((at, reply)),
        Command::Visible(new) => *rendering.visible = new,
        Command::Canvas(request) => rendering.canvas.set(request),
        Command::CanvasRaster(raster) => rendering.canvas.set_raster(raster),
        // The last word wins: shown again in the same batch is not parked.
        Command::Park(parked) => *rendering.park = parked,
        Command::Refetch => match rendering.viewer.reload(rendering.mirror) {
            Ok(()) => *rendering.rebuilt = true,
            Err(err) => eprintln!("rbxstudio: refetch failed: {err}"),
        },
        Command::Stop => return false,
        #[cfg(test)]
        Command::Panic => panic!("a frame panicked"),
    }

    true
}

/// Draws the frames `screen_capture` asked for, of the picture as it
/// stands: a running game's latest step shown at once rather than the one
/// the view is still easing towards, so a camera a script has just moved is
/// in it, not a frame behind.
fn capture(
    viewer: &mut Headless,
    mirror: &mut WeakDom,
    (motion, free): (Option<&mut Motion>, &mut Option<Pose>),
    ((width, height), rebuilt): ((u32, u32), &mut bool),
    asked: Vec<Asked>,
) {
    if let Some(motion) = motion {
        let moved = motion.catch_up(mirror);
        patch(viewer, mirror, &moved.changes, rebuilt);
        if let Some((eye, target, fov)) = moved.camera {
            free.get_or_insert_with(|| viewer.view_pose());
            viewer.open_at(eye, target, fov);
        }
    }
    for (at, reply) in asked {
        let outcome = if width == 0 || height == 0 {
            Err(t!("misc12-capture-no-size").to_string())
        } else {
            viewer
                .capture(width, height, at)
                .map(|rendered| (width, height, rendered.pixels))
        };
        let _ = reply.send(outcome);
    }
}

/// Puts the free camera back at `pose`, where a game's camera found it.
fn free_camera(viewer: &mut Headless, pose: Option<Pose>) {
    let Some(pose) = pose else {
        return;
    };
    let eye = pose.position.to_array();
    let ahead = crate::camera::free_flight_direction(pose.yaw, pose.pitch);
    let target = [0, 1, 2].map(|i| eye[i] + ahead[i]);
    viewer.open_at(eye, target, pose.fov_degrees);
}

/// Patches `changes`, already in `mirror`, into the scene.
fn patch(viewer: &mut Headless, mirror: &WeakDom, changes: &[Change], rebuilt: &mut bool) {
    if changes.is_empty() {
        return;
    }
    patched(viewer.apply_changes(mirror, changes), rebuilt);
}

fn patched(result: Result<Applied, String>, rebuilt: &mut bool) {
    match result {
        Ok(Applied::Patched) => {}
        Ok(Applied::Rebuilt(why)) => {
            *rebuilt = true;
            eprintln!("rbxstudio: scene rebuilt: {why}");
        }
        Err(err) => eprintln!("rbxstudio: edit failed: {err}"),
    }
}

/// Takes the last plugin adornments out of `mirror` and puts `adornments`
/// in under its `Workspace` (the viewer draws no root-level adornment),
/// returning the change log for both. An adornment whose referent the place
/// already uses is skipped rather than overwriting a real instance.
fn swap_plugin_adornments(
    mirror: &mut WeakDom,
    held: &mut Vec<Ref>,
    adornments: Vec<rbx_dom::Instance>,
) -> Vec<Change> {
    let mut changes = Vec::new();
    for referent in held.drain(..) {
        changes.extend(mirror.remove(referent).into_iter().map(Change::Removed));
    }
    let workspace = mirror.root_refs().iter().copied().find_map(|root| {
        let instance = mirror.get(root)?;
        if instance.class() == "Workspace" {
            return Some(root);
        }
        instance
            .children()
            .iter()
            .copied()
            .find(|&child| mirror.get(child).is_some_and(|c| c.class() == "Workspace"))
    });
    for adornment in adornments {
        let referent = adornment.referent();
        if mirror.get(referent).is_some() {
            continue;
        }
        mirror.insert(adornment);
        if workspace.is_some() {
            mirror.set_parent(referent, workspace);
        }
        held.push(referent);
        changes.push(Change::Added(referent));
    }
    // The mirror's own log is never read; the list above is what the viewer
    // patches from.
    mirror.take_changes();
    changes
}

/// How far to advance the camera for a frame that took `since` to come round.
fn step(since: Duration, interval: Duration) -> Duration {
    since.min(interval * MAX_STEPS)
}

/// Whether this tick's pose (`candidate`, `None` while the view is still
/// auto-orbiting, see [`Headless::pose`]) is worth reporting up to the UI
/// thread: gated on [`POSE_SYNC_INTERVAL`] (`ready`) and on actually differing
/// from the last one sent, so a camera at rest, the common case, since a
/// frame is drawn every tick regardless of movement, never re-reports the
/// same value once `ready` comes back around.
///
/// A plain function of three values rather than a method on any of the loop's
/// running state, so it can be unit-tested the way [`step`] and [`deadline`]
/// are, with no `Headless` or GPU device involved.
fn due_pose<T: Copy + PartialEq>(
    candidate: Option<T>,
    last_sent: Option<T>,
    ready: bool,
) -> Option<T> {
    let pose = candidate?;
    if !ready || last_sent == Some(pose) {
        return None;
    }
    Some(pose)
}

#[cfg(test)]
#[path = "pump/tests.rs"]
mod tests;
