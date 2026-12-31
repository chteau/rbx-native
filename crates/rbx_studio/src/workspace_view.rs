//! The 3D view: the wgpu viewer rendered offscreen and shown as a plain image.
//! It opens on the viewpoint the place was saved at, the way Studio does, and
//! flies from there with the same free-flight camera the standalone viewer's
//! window has (right button to look, WASD positions to move, wheel to step or,
//! with the button held, to change speed).
//!
//! GPUI draws on its own wgpu device, which cannot be shared with the viewer's,
//! so every frame travels through system memory: render, read back, upload. All
//! of that but the upload happens on a thread of its own (see [`pump`]); this
//! module is the UI half, events in, finished frames out.

pub(crate) mod camera_row;
mod canvas;
mod changes;
pub(crate) mod core_gui;
pub(crate) mod device;
mod frame;
mod game_text;
mod gizmo;
mod guides;
mod hover;
pub(crate) mod input;
pub(crate) mod joints;
mod label;
mod measure;
mod modeling;
mod notes;
mod orientation;
pub(crate) use orientation::snapped_forward;
mod pivot;
mod play_input;
mod plugin_handles;
mod plugin_mouse;
mod presence;
mod pump;
mod quality;
mod readout;
mod reopen;
mod repaint;
mod scroll;
mod stats;
mod summon;
mod sun;
mod terrain;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::{Mat3, Mat4, Vec3};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_dom::{Ref, WeakDom};
use rbx_viewer::pick::{Meshes, PartSurface, Ray, Selected};
use rbx_viewer::{CameraInput, Headless, Pose, QualityLevel};

use crate::camera::PlaceCamera;
use crate::pointer_lock::{self, PointerLock};
use crate::settle::Settle;
use crate::transform::{self, Targets, Transform};
use crate::{display, pacing, tokens};
pub(crate) use canvas::{Canvas, CanvasUpdated};
use frame::{blurred, device_pixels, Viewport};
use gizmo::Drag;
use input::{camera_key, chorded, tool_key, wheel_notches, Layout};
pub(crate) use joints::JointPhase;
pub(crate) use modeling::{ModelInput, ModelPhase};
pub(crate) use notes::NoteMark;
pub(crate) use play_input::PlayInput;
pub(crate) use play_input::Sink as PlaySink;
pub(crate) use pump::canvas::{FrameRequest, Request as CanvasRequest};
pub(crate) use pump::feed::{PlayFeed, Pose as PlayPose};
use pump::Pump;
pub(crate) use pump::TerrainChunks;
pub(crate) use scroll::{scrolled, Scroll};
pub(crate) use stats::dock_built;
pub(crate) use stats::{requested as stats_requested, stepped as game_stepped};
pub(crate) use summon::install as install_key_bindings;
pub(crate) use terrain::{Dial, TerrainInput, TerrainPhase};

// How long a speed change stays on screen, matching the standalone viewer's
// title bar.
/// How far away a pan grabs when there is nothing under the cursor.
const PAN_DISTANCE_OVER_NOTHING: f32 = 100.0;

const SPEED_LABEL: Duration = Duration::from_millis(1500);
// How many times per frame budget the UI thread looks for a finished frame. Two
// loops running at the same rate beat against each other, and every beat is a
// frame shown a whole budget late; waking four times as often costs a few
// `try_recv`s, and a picture is collected within a quarter of a frame.
const POLLS_PER_FRAME: u32 = 4;

/// The render thread's latest free-flight pose, throttled and deduplicated
/// already (see `pump::due_pose`), emitted at most a few times a second while
/// the camera is actually moving, never on every drawn frame. `Shell`
/// subscribes to mirror it into `Workspace.CurrentCamera.CFrame` (see
/// `crate::camera::write_pose`), through a write that deliberately never goes
/// near `History::push`: nothing about flying the camera is meant to be
/// undoable.
pub(crate) struct PoseSynced(pub(crate) Pose);

impl EventEmitter<PoseSynced> for WorkspaceView {}

/// Asset-fetch/decode warnings drained off the render thread this tick,
/// oldest first, see `pump::Ready::warnings`. `Shell` subscribes to append
/// each one to the Output dock (`shell::output::OutputLog::push_warning`),
/// the same way it mirrors `PoseSynced` into the camera.
pub(crate) struct AssetWarnings(pub(crate) Vec<String>);

impl EventEmitter<AssetWarnings> for WorkspaceView {}

/// Something the 3D view asks of the editor.
///
/// The view owns the cursor and knows the camera; `Shell` owns the DOM and the
/// undo stack. Everything the left mouse button does in the viewport therefore
/// arrives here rather than being carried out on the spot.
pub(crate) enum ViewportAction {
    /// A click, as the world ray under it, `Shell` resolves what that ray
    /// actually hits (see `rbx_viewer::pick::from_click`). `extend` is
    /// `Shift`/`Ctrl`/`Cmd` held: add the hit to the selection (or drop it, if
    /// it was already in) rather than replacing the selection with it.
    ///
    /// `held`: the view has a Move body-drag ready for this same click, to
    /// start only if what is actually under the cursor is already selected
    /// (see [`WorkspaceView::confirm_grab`]), the view sees the selection's
    /// boxes, not whatever unselected part may stand in front of them, and a
    /// click on that part must select it, not drag the selection behind it.
    ///
    /// `locked`: the click may select a `Locked` part (see
    /// `gizmo::picks_locked`), which a plain one passes through.
    Pick {
        ray: Ray,
        cycling: bool,
        extend: bool,
        held: bool,
        locked: bool,
    },
    /// A drag moved every part it carries to a new position, more than one
    /// when the gesture grabbed a multi-part selection's gizmo, each keeping
    /// its offset from the others (see `transform::Targets::translate`).
    /// `first` marks the move that began the gesture, which is the single
    /// undo step the whole drag gets: pushing one per mouse move would bury
    /// the rest of the history in a fraction of a second.
    ///
    /// A cursor drag on a single part also carries a [`Settle`], asking
    /// `Shell` to rest it on whatever the cursor is over instead, the move
    /// already computed is then only the fallback for a cursor over nothing.
    /// A group drag never settles: cursor dragging is Move's own one-part
    /// body-grab gesture (see `gizmo::Drag::Plane`), and a multi-part
    /// selection's gizmo only ever grabs a handle.
    Moved {
        moves: Vec<(Ref, Vec3)>,
        first: bool,
        settle: Option<Box<Settle>>,
    },
    /// A Scale drag resized the part. The centre travels with it: the face
    /// opposite the grabbed one holds still, so growing the part by a stud
    /// moves its middle by half of one, or, with `Ctrl` held, the middle
    /// holds still and both faces move.
    Resized {
        /// Each part's new size and centre, one entry for a lone part's
        /// own Scale, every selected part for a group scaled as a whole (see
        /// `transform::Targets::scale_about`).
        parts: Vec<(Ref, Vec3, Vec3)>,
        /// Where the drag put the selection's pivot, scaled about the same
        /// point as its parts, which carrying it rigidly would not (a lone
        /// part's `PivotOffset` stretches with its `Size`), written as is,
        /// so the pivot does not jump when the drag ends and the view reads
        /// it back.
        pivot: Option<Mat4>,
        first: bool,
    },
    /// A Rotate drag turned the part about its centre, which is where the
    /// rings stand. Only the `CFrame`'s rotation changes.
    Rotated {
        /// Each part's new orientation and centre, the centre unchanged for
        /// a lone part turning about itself, swung round the selection's
        /// centre for every part of a group (see
        /// `transform::Targets::rotate_about`).
        parts: Vec<(Ref, Mat3, Vec3)>,
        first: bool,
    },
    /// An Edit Pivot drag put the selection's pivot on `to` (rigid, no
    /// `Size` in its columns), the geometry left where it is. `first` opens
    /// the gesture's one undo step, as for every other drag.
    Pivot { to: Mat4, first: bool },
    /// The Sun tool's gesture: the ray under the cursor at the press
    /// (`first`) and at every drag step after it. `Shell` works out what it
    /// points at and writes `Lighting` (see `shell::sun`), and answers with
    /// [`WorkspaceView::show_sun`]. `first` is what starts a new gesture,
    /// so a release needs no message of its own.
    Sun { ray: Ray, first: bool },
    /// A click on the orientation indicator's cube: turn the camera to look
    /// this way, around whatever it is looking at (see `Shell::snap_view`).
    SnapView(Vec3),
    /// A transform-toolbar shortcut typed over the view.
    Tool(transform::Action),
    /// Cursor motion with nothing held: `Shell` resolves what is under the
    /// ray and outlines it, distinctly from the selection outline, Studio's
    /// "about to click" cue (see `rbx_viewer::renderer::hover`). `alt` is the
    /// selection-cycling modifier held, so the outline previews what a click
    /// would land on: the whole enclosing `Model` plain, the single part
    /// under the cursor with `Alt`. `ray` `None` clears the outline outright
    /// rather than leaving it to resolve to nothing on its own: the cursor
    /// left the panel (see `render`'s `on_hover`), or a drag or camera look
    /// just began and a hover box hanging over the gesture would look
    /// broken.
    Hover { ray: Option<Ray>, alt: bool },
    /// A Move drag (an arrow, a plane square or the part's own body) was
    /// let go after moving something: Join Surfaces welds what it now
    /// rests against.
    MoveEnded,
    /// `M`, `H` or `R` with the Attachment, Constraint or Weld tool on: its
    /// Multiple Constraint Mode, its key help, a quarter turn of the next
    /// attachment about the surface's normal.
    ConstraintKey(char),
    /// The middle button went down over the view. `Shell` answers with
    /// [`WorkspaceView::set_pan_distance`], the distance to what's under it.
    PanStart(Ray),
    /// The wheel rolled over a `ScrollingFrame` of a `ScreenGui`: `Shell`
    /// moves its `CanvasPosition` (see `shell::scroll`). Not an edit,
    /// Studio's own scroll is not undoable either, so it never goes near
    /// the undo stack, the way a camera pose does not.
    Scrolled(Scroll),
    /// The Terrain Editor's input: a brush or region gesture's press, steps
    /// and release, the cursor's hover, or a `B`-wheel dial (see
    /// `workspace_view::terrain`). `Shell` answers with
    /// [`WorkspaceView::show_terrain`].
    Terrain(TerrainInput),
    /// A drag on one of the auto-rigger's joint markers (see `joints`):
    /// `index` into `rbx_autorig::Joint::ALL`, the world point the joint is
    /// dragged to, and whether the marker was just grabbed, moved or let go.
    /// `Shell` cuts the body again only on the release.
    Joint {
        index: usize,
        to: glam::Vec3,
        phase: JointPhase,
    },
    /// A press, drag step or release while a model is being shaped (see
    /// `modeling`).
    Model(ModelInput),
    /// A press, drag step, release or hover on a plugin's handle (see
    /// `plugin_handles`), for `Shell` to hand to the plugins.
    PluginHandle(rbx_lua::plugin::HandleEvent),
    /// The view's mouse while a plugin is activated (see `plugin_mouse`).
    /// With where the cursor is, in the view's logical pixels.
    PluginMouse(rbx_lua::plugin::MouseInput, [f32; 2]),
    /// The device keyboard cover's globe key: switch the cover to this
    /// layout, which `Shell` persists (see `device::keyboard`).
    KeyboardLayout(crate::device_sim::KeyboardLayout),
    /// A key on the keyboard cover that types: `Shell` sends it to the Play
    /// client, if one runs.
    KeyboardTap(device::KeyTap),
}

impl EventEmitter<ViewportAction> for WorkspaceView {}

/// What a view opens on: the viewer, and the tree it was built from, which
/// the render thread keeps as its own copy of the editor's DOM from then on
/// see `pump::Command::Changes`.
pub(crate) struct Opened {
    pub(crate) viewer: Headless,
    pub(crate) dom: WeakDom,
}

/// Reads the boxes a handle drag can snap onto, see
/// `WorkspaceView::set_neighbours`.
type Neighbours = dyn Fn(&App) -> Rc<Vec<Mat4>>;

pub(crate) struct WorkspaceView {
    /// Why no GPU draws this place (see `Headless::unavailable`), said where
    /// the picture would be.
    unavailable: Option<SharedString>,
    /// The render thread. It owns the viewer, which is why no camera state is
    /// readable from here, only what it reports back with each frame.
    pump: Pump,
    plugin_handles: plugin_handles::PluginHandles,
    /// Keys only reach the camera while the viewport holds focus, so clicking it
    /// is what takes focus away from the Explorer's search boxes.
    focus: FocusHandle,
    /// Where the cursor sat at the previous move, for the unlocked fallback
    /// path: GPUI reports positions, and the camera wants deltas. Cleared when
    /// the look button lands, so the press itself never turns the view; a drag
    /// that wanders off the panel and back keeps the old reference on purpose,
    /// which turns the view by the whole travel rather than losing the part GPUI
    /// could not report. Unused while [`PointerLock`] holds the pointer, which
    /// measures the travel against the centre it warps back to instead.
    cursor: Option<Point<Pixels>>,
    lock: PointerLock,
    /// Whether a look gesture (right-button orbit) is in progress right now
    /// independent of whether `PointerLock` actually captured the OS
    /// pointer, which it never does on Wayland (see `pointer_lock`'s module
    /// doc). What hover resolution gates on instead of `PointerLock::holds`
    /// (see `hover::suppressed`).
    looking: bool,
    /// Where a pan started and the window scale then, while one is going.
    pan_start: Option<(Point<Pixels>, f32)>,
    /// The latest un-resolved cursor position from an ordinary move,
    /// waiting for `advance` to decide it's due (see `hover::due`) and cast
    /// a ray against the DOM. Cleared, not just left to resolve stale, at
    /// every place that already emits `ViewportAction::Hover(None)`: a drag
    /// starting (`gizmo::press`), a look starting (`begin_look`), and the
    /// cursor leaving the panel (`render`'s `on_hover`), or a throttled
    /// move would otherwise un-clear it a moment later.
    hover_pending: Option<(Point<Pixels>, Modifiers)>,
    /// The part under the cursor as of the last hover `Shell` resolved, which
    /// a summon outlines a mesh face from (see `summon::onto_edges`).
    hover_part: Option<PartSurface>,
    /// The cursor's latest position and modifiers while a drag is held, not
    /// yet applied to the part, applied by `advance` at most once per
    /// frame, and by the release (see `gizmo::WorkspaceView::end_drag`).
    drag_pending: Option<(Point<Pixels>, Modifiers)>,
    /// When the drag in progress last stepped, for that once-per-frame gate.
    drag_stepped_at: Option<Instant>,
    /// When the hover ray was last actually resolved, for `hover::due`.
    hover_resolved_at: Option<Instant>,
    /// The one wheel event `RBX_STUDIO_SCROLL` asks for (see [`scroll`]),
    /// held until the first frame is up: the render thread can only hit-test
    /// an overlay it has laid out, which it does on that first draw.
    debug_wheel: Option<([f32; 2], input::Wheel)>,
    /// The panel's place in the window, in physical pixels. Written during
    /// layout and read afterwards, which is why it is shared rather than passed:
    /// both happen on the UI thread, never at the same time.
    viewport: Rc<Cell<Viewport>>,
    /// The size the render thread was last told to draw at.
    sized: (u32, u32),
    /// The window's scale factor at the last frame: the gizmo's and the
    /// guides' screen-constant sizes are logical pixels.
    scale: f32,
    /// The device screen the view emulates, if any, see
    /// `frame::Viewport::letterboxed`.
    screen: Option<(u32, u32)>,
    /// The device whose screen `screen` is, if it is one, see [`device`].
    device: Option<device::Simulated>,
    /// A Play client is embedded over the view, see [`device`].
    playing: bool,
    /// Which page of the device's keyboard cover shows, and its shift.
    keyboard_page: device::KeyboardPage,
    /// The whole panel, in physical pixels: `viewport` less the letterbox
    /// while a screen is emulated, and what the frame is placed against.
    panel: Rc<Cell<Viewport>>,
    /// Where the orientation indicator's sphere was last painted, in window
    /// pixels, for a click on it to find the face under the pointer.
    indicator: Rc<Cell<Bounds<Pixels>>>,
    /// Set by `render` each time GPUI actually paints this view, and cleared by
    /// `advance`, which runs on a plain timer of its own and keeps firing
    /// whether or not the dock currently mounts this panel. The dock renders
    /// only the active tab of a group (see `gpui_component::dock::tab_panel`),
    /// so a viewport switched away from stops calling `render` entirely, this
    /// is the only signal that tells `advance` so, since the panel's last known
    /// size otherwise just sits there unchanged forever.
    painted: Rc<Cell<bool>>,
    /// Whether the render thread was last told the panel is visible, and how
    /// many `advance` ticks in a row have found `painted` unset since. See
    /// [`presence`].
    visible: bool,
    missed_paints: u32,
    /// Whether the render thread was resting at the last tick, see
    /// `Pump::resting`.
    resting: bool,
    frame: Option<Arc<RenderImage>>,
    /// Set with every new `frame`, taken by the paint that uploads it: that
    /// paint is the one to time (see `Stats::uploaded`).
    fresh: Rc<Cell<bool>>,
    /// What a new picture notifies in place of the view, see [`repaint`].
    repaint: repaint::Repaint,
    /// The frame rate the Viewport dock was last told of, as `f32` bits.
    fps_told: u32,
    /// While a test runs where the game can't be shown here (macOS), the
    /// view is veiled: a blurred copy of the last frame stands in for the
    /// live one. `Some(None)`: veiled with no frame to blur.
    veil: Option<Option<Arc<RenderImage>>>,
    /// One display refresh: the budget a frame is given while the window is
    /// focused. Fixed for the life of the view, see `pacing` for the
    /// unfocused cap this and the window's focus state combine into.
    full_interval: Duration,
    /// What the render loop is currently paced to: `full_interval` while
    /// focused, or the capped unfocused rate otherwise, see [`pacing::FocusPacing`].
    /// Drives the UI thread's own poll delay (`advance`'s return value) and
    /// the hover/drag gates below; pushed to the render thread itself
    /// through `Pump::set_interval` whenever `pacing` says it changed.
    interval: Duration,
    /// Whether the window currently has OS focus, and the unfocused fps
    /// preset, see [`pacing::FocusPacing`].
    pacing: pacing::FocusPacing,
    speed: f32,
    speed_shown_until: Option<Instant>,
    /// The beta camera's mode while "New Studio Camera Controls" is on, its
    /// multiplier as the render thread last reported it, and the feel the
    /// settings asked for, which the mode is laid over (see `camera_row`).
    camera_mode: Option<rbx_viewer::CameraMode>,
    multiplier: Option<f32>,
    feel: rbx_viewer::CameraFeel,
    /// The quality mode the user picked, and the level the render thread last
    /// reported drawing at. In `Automatic` the two differ by design: the mode is
    /// the choice, the level is what the frame rate allows.
    quality: QualityLevel,
    /// The editor's own quality while a game's Graphics Quality (Manual)
    /// overrides it.
    play_quality: Option<QualityLevel>,
    /// The frame time the render loop is held to while a game plays: the
    /// display's, or its Maximum Frame Rate's when that is lower.
    play_cap: Option<Duration>,
    /// The Game Language and the place's locales the GUI was last
    /// translated for.
    translated: Option<(Option<String>, Vec<String>)>,
    level: u8,
    /// The projection mode the user last picked from the Viewport panel's
    /// overflow menu (see `Shell::set_orthographic`).
    orthographic: bool,
    /// Whether the top-right orientation indicator draws at all, the
    /// Viewport panel's overflow menu again (see `Shell::set_axis_indicator`).
    axis_indicator: bool,
    /// Whether a part in front of the selection hides its outline box, the
    /// Viewport panel's overflow menu again (see
    /// `Shell::set_selection_occluded`).
    selection_occluded: bool,
    /// The transform toolbar's state, pushed down from `Shell` (see
    /// [`WorkspaceView::set_transform`]).
    transform: Transform,
    /// What the outline was last sent as, so [`WorkspaceView::reoutline`]
    /// only sends one that changed.
    outlined: Vec<Selected>,
    /// Where every selected part stands, so a click can be hit-tested against
    /// the draggers here rather than on the render thread, and a drag can
    /// move the whole selection together (see `transform::Targets`).
    targets: Targets,
    /// The boxes every other drawn part occupies, for a handle drag to
    /// soft-snap onto. Asked of `Shell` at the press, not per move: only the
    /// dragged part is moving, so its neighbours stand still for the length
    /// of a gesture.
    neighbours: Rc<Neighbours>,
    /// The camera the last frame was drawn from, see `pump::Ready::view`.
    /// Everything screen-to-world unprojects against this, so a click resolves
    /// against the view it was aimed at.
    view: Option<Pose>,
    /// The newest frame's width per height.
    aspect: f32,
    /// The 3D notes' billboards (see `notes`).
    notes: Vec<NoteMark>,
    /// The file meshes resident on the render thread, as of the last scene it
    /// built, see `pump::Ready::meshes`. What `Shell` picks a `MeshPart`
    /// against, so a click resolves against the triangles on screen rather
    /// than a box around them; a handle onto the renderer's own data, not a
    /// copy of it.
    meshes: Meshes,
    drag: Option<Drag>,
    /// Whether `B` is held, the Terrain Editor's brush dial key.
    terrain_b: bool,
    /// Play (local) is on: the keyboard and mouse go to the game (see
    /// `play_input`).
    pub(crate) play: Option<PlayInput>,
    /// Play (local)'s default core GUI over the view (see `core_gui`).
    pub(crate) core_gui: core_gui::CoreGuiView,
    /// The loading screen's card the window last drew, whose pictures
    /// leave the sprite atlas once the screen is gone.
    loading_drawn: core_gui::loading::Drawn,
    /// What an input method is composing over a running game, committed
    /// before a key that ends the typing (see `game_text`).
    composing: game_text::Composition,
    /// A key went down over a running game since the last text: the text
    /// is that key's. Text with no key before it (Windows' `VK_PACKET`, an
    /// on-screen keyboard, a remote desktop sending characters) taps its
    /// key for the game too.
    keyed: bool,
    /// Where the MCP input tools last put the game's pointer, in the
    /// game's pixels.
    mcp_pointer: Option<[f32; 2]>,
    /// The free camera from before Play (local), put back on Stop.
    play_return: Option<Pose>,
    /// See [`Self::set_play_sink`].
    play_sink: Option<play_input::Sink>,
    /// Between [`Self::start_play_feed`] and [`Self::end_play_feed`].
    play_fed: bool,
    /// The running game's camera projection the view follows, once it does
    /// (see [`Self::set_play_projection`]).
    play_ortho: Option<Option<(f32, rbx_viewer::OrthoAxis)>>,
    /// The window's scale factor, for the mouse location a game reads.
    play_scale: f32,
    /// Play (local) just began: the view takes the keyboard on its next
    /// render, as Studio's game view does when Play starts.
    play_focus_pending: bool,
    /// Where the cursor last stood across the view, for `B`-drag's dial.
    terrain_dial_x: Option<f32>,
    /// The modifiers of the last terrain input, which a release reports again.
    terrain_modifiers: Modifiers,
    /// A body grab the last press found on the selection, held back until
    /// `Shell` has resolved the same click against the real geometry (see
    /// `ViewportAction::Pick`'s `held`).
    pending_grab: Option<Ray>,
    /// The Select tool's press on the selection: if the button comes up
    /// without the part having moved, it was a click and is resolved as one.
    click_on_release: Option<Ray>,
    /// A Properties `Ref` row is waiting for its target (see
    /// `shell::ref_pick`): a press only picks, and the cursor says so.
    ref_picking: bool,
    /// The auto-rigger's joint markers and the one being edited (see
    /// `joints`): empty while no mesh is being rigged.
    joint_markers: (Vec<glam::Vec3>, Option<usize>),
    /// The 3D Modeling tab has the view (see `modeling`).
    modeling: bool,
    /// Studio's editable measurement box, up after a Move-arrow drag (see
    /// `measure`).
    measure: Option<measure::Measure>,
    /// The selection as it stood when the drag in progress grabbed it: what
    /// a group Scale or Rotate measures from, so a gesture is one absolute
    /// factor or turn rather than a running product (see
    /// `transform::Targets::scale_about`).
    held: Targets,
    /// Whether the drag in progress has actually moved the part yet, which is
    /// what tells `Shell` which move opens the gesture's one undo step.
    dragged: bool,
    /// Where the live stud-count readout sits and what it reads, as of the
    /// current drag's last step, see `gizmo::WorkspaceView::drag_to` and
    /// `readout.rs`. Reset to `None` at the start of every drag (`gizmo::
    /// WorkspaceView::begin`) so a stale number never survives into the next
    /// gesture; `render` only ever shows it while `dragging()` is true, so a
    /// value left over from the drag just released is simply never painted.
    drag_readout: Option<(Point<Pixels>, SharedString)>,
    /// What the Performance view says about the part under the cursor,
    /// shown beside it while nothing is held, see `Shell::perf_readout`.
    heat_readout: Option<SharedString>,
    /// The Attachment, Constraint and Weld tools' key help, bottom right,
    /// as Studio shows it while one is on.
    key_help: Option<Vec<(SharedString, SharedString)>>,
    /// Studio's dragger guides: what they show now, and what they keep
    /// between one event and the next (see [`guides`]).
    guides: guides::State,
    /// `Tab`'s summoned handles, see [`summon`].
    summon: summon::Summon,
    /// The hotspot an Edit Pivot drag has snapped onto, see [`pivot`].
    snapped: Option<Vec3>,
    /// The UI editor's canvas: the request last forwarded, and the last
    /// frame drawn for it, see [`canvas`].
    canvas_request: Option<CanvasRequest>,
    canvas_raster: Option<rbx_viewer::GuiRaster>,
    /// See [`WorkspaceView::overflows`].
    overflows: Vec<rbx_dom::Ref>,
    canvas: Option<Canvas>,
    /// Kept only to stay subscribed: dropping these unregisters the listeners.
    _subscriptions: [Subscription; 2],
}

impl WorkspaceView {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        opened: Opened,
        camera: Option<PlaceCamera>,
        quality: QualityLevel,
        orthographic: bool,
        axis_indicator: bool,
        selection_occluded: bool,
        unfocused_fps: pacing::UnfocusedFps,
        selected: Vec<Selected>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let Opened { mut viewer, dom } = opened;
        // A file with no camera of its own still has to be shown somehow: the
        // viewer then orbits its bounds until the first input, exactly as
        // `rbxview --orbit` does.
        if let Some(camera) = camera {
            viewer.open_at(camera.eye, camera.look_at, camera.fov_degrees);
        }
        viewer.set_selection(&selected);
        let outlined = selected;
        viewer.set_orthographic(orthographic);
        // The Orthographic Camera beta: a place saved with an orthographic
        // camera opens at its size; the shell turned `orthographic` on.
        if let Some((size, axis)) = camera.and_then(|camera| camera.ortho) {
            viewer.set_place_orthographic(true);
            viewer.set_ortho_span(size, axis);
        }
        // Applied here rather than after the view exists, so a saved
        // preference is already in force on the first frame instead of
        // flashing the default for one.
        viewer.set_selection_occluded(selection_occluded);

        let full_interval = pacing::frame_interval(display::refresh_hz());
        let pacing = pacing::FocusPacing::new(unfocused_fps);
        // A freshly opened window is focused (see `FocusPacing::new`), so the
        // loop opens at the full rate; `pacing` only starts mattering once
        // something blurs or deactivates it.
        let interval = pacing.interval(full_interval);
        let speed = viewer.speed();
        let unavailable = viewer
            .unavailable()
            .map(|why| SharedString::from(why.to_string()));
        cx.spawn_in(window, async move |view, cx| {
            let mut delay = interval;
            loop {
                cx.background_executor().timer(delay).await;
                // The window is gone once the update fails; nothing left to draw.
                let Ok(remaining) = view.update_in(cx, |view, window, cx| view.advance(window, cx))
                else {
                    return;
                };
                delay = remaining;
            }
        })
        .detach();

        let focus = cx.focus_handle();
        // Focused up front so the keyboard flies the camera without a click first.
        window.focus(&focus, cx);
        // Nothing held survives losing focus: the release events would be
        // delivered elsewhere, leaving the camera drifting for good and the
        // cursor hidden with no way to bring it back.
        let blur = cx.on_blur(&focus, window, |view, _, _| {
            view.drop_held();
            if let Some(play) = view.play.as_mut() {
                play.release();
            }
        });
        // Alt-tabbing away never blurs the focus handle, so the window's own
        // activation is watched too, and, since it's the authoritative OS
        // focus signal (unlike the in-app `focus` handle above), it's also
        // what drives the render-rate throttle (see `pacing`).
        let deactivated = cx.observe_window_activation(window, |view, window, _| {
            let active = window.is_window_active();
            if !active {
                view.drop_held();
                if let Some(play) = view.play.as_mut() {
                    play.release();
                }
            }
            if view.pacing.set_active(active) {
                view.retarget_pacing();
            }
        });

        WorkspaceView {
            outlined,
            unavailable,
            pump: Pump::spawn(viewer, dom, interval, quality),
            plugin_handles: Default::default(),
            focus,
            cursor: None,
            lock: PointerLock::new(),
            looking: false,
            pan_start: None,
            hover_pending: None,
            hover_part: None,
            drag_pending: None,
            drag_stepped_at: None,
            hover_resolved_at: None,
            debug_wheel: scroll::debug_wheel(),
            play: None,
            core_gui: core_gui::CoreGuiView::default(),
            loading_drawn: Default::default(),
            composing: game_text::Composition::default(),
            keyed: false,
            mcp_pointer: None,
            play_return: None,
            play_sink: None,
            play_fed: false,
            play_ortho: None,
            play_scale: 1.0,
            play_focus_pending: false,
            viewport: Rc::new(Cell::new(Viewport::default())),
            sized: (0, 0),
            scale: 1.0,
            screen: None,
            panel: Rc::default(),
            indicator: Rc::default(),
            device: None,
            playing: false,
            keyboard_page: device::KeyboardPage::default(),
            // Assumed visible until `advance` first has a chance to find out
            // otherwise: `render` runs once as part of mounting, ahead of the
            // first `advance` tick, in the ordinary case of an already-visible
            // panel.
            painted: Rc::new(Cell::new(true)),
            visible: true,
            missed_paints: 0,
            resting: false,
            frame: None,
            fresh: Rc::new(Cell::new(false)),
            repaint: repaint::Repaint::new(cx),
            fps_told: 0,
            veil: None,
            full_interval,
            interval,
            pacing,
            speed,
            speed_shown_until: None,
            camera_mode: crate::beta::enabled(camera_row::BETA_ID)
                .then_some(rbx_viewer::CameraMode::Adaptive),
            multiplier: None,
            feel: rbx_viewer::CameraFeel::default(),
            quality,
            play_quality: None,
            play_cap: None,
            translated: None,
            level: QualityLevel::MAX,
            orthographic,
            axis_indicator,
            selection_occluded,
            transform: Transform::default(),
            targets: Targets::default(),
            neighbours: Rc::new(|_| Rc::default()),
            view: None,
            aspect: 1.0,
            notes: Vec::new(),
            meshes: Meshes::default(),
            drag: None,
            terrain_b: false,
            terrain_dial_x: None,
            terrain_modifiers: Modifiers::default(),
            pending_grab: None,
            click_on_release: None,
            ref_picking: false,
            joint_markers: (Vec::new(), None),
            modeling: false,
            measure: None,
            held: Targets::default(),
            dragged: false,
            drag_readout: None,
            heat_readout: None,
            key_help: None,
            guides: guides::State::default(),
            summon: summon::Summon::default(),
            snapped: None,
            canvas_request: None,
            canvas_raster: None,
            overflows: Vec::new(),
            canvas: None,
            _subscriptions: [blur, deactivated],
        }
    }

    /// The file meshes the render thread last reported drawing, see the
    /// field. `Shell` reads this when it resolves a click, since the DOM it
    /// picks against lives there and the geometry lives here.
    /// The 3D panel's last laid-out rect in its window, device pixels:
    /// `(x, y, width, height)`; zero-sized before the first frame.
    pub(crate) fn panel_rect(&self) -> (u32, u32, u32, u32) {
        let panel = self.panel.get();
        (panel.origin.0, panel.origin.1, panel.size.0, panel.size.1)
    }

    pub(crate) fn meshes(&self) -> &Meshes {
        &self.meshes
    }

    /// The camera as of the last frame, `None` before the first one.
    pub(crate) fn pose(&self) -> Option<Pose> {
        self.view
    }

    /// The newest frame's width per height.
    pub(crate) fn aspect(&self) -> f32 {
        self.aspect
    }

    /// The place camera's orthographic span, `None` once it is
    /// perspective, see `rbx_viewer::Headless::set_ortho_span`.
    pub(crate) fn set_place_ortho(&self, span: Option<(f32, rbx_viewer::OrthoAxis)>) {
        self.pump.place_ortho(span);
    }

    /// A press on the orientation indicator: snaps the view square-on to
    /// the cube face under it. A press between the faces does nothing.
    fn snap_to_face(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(pose) = self.view else {
            return;
        };
        let bounds = self.indicator.get();
        let radius = CUBE_RADIUS * crate::tokens::viewport_scale();
        let centre = bounds.center();
        let unit = (
            f32::from(at.x - centre.x) / radius,
            f32::from(at.y - centre.y) / radius,
        );
        if let Some(face) = orientation::face_at(pose, unit) {
            cx.emit(ViewportAction::SnapView(orientation::snapped_forward(
                pose,
                face.normal,
            )));
        }
    }

    /// Puts whatever the render thread has finished on screen, resolves a
    /// pending hover ray if one is due (see `hover::due`), and returns how
    /// long the loop should wait before looking again.
    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Duration {
        let now = Instant::now();

        // `render` not having run since the last tick may mean the dock
        // switched away to another tab: `viewport`'s size would otherwise sit
        // stale at whatever it last was, so this is the only way to catch it.
        // A single miss is not enough on its own, and a run of them is not
        // conclusive either, see `presence`.
        // A render thread resting on a still picture sends no frames, so
        // nothing repaints and a missed paint means nothing, counted, it
        // would probe a repaint of the whole window every frame. A tab
        // switched away meanwhile is caught by the next frame that is drawn,
        // and until then there is no drawing to stop.
        let resting = self.pump.resting();
        if resting != self.resting {
            // The Viewport dock's frame rate reads "Idle" while resting, and
            // no frame is coming to repaint it.
            self.resting = resting;
            cx.notify();
        }
        let painted = self.painted.replace(false) || resting;
        let presence = presence::presence(painted, self.missed_paints, self.visible);
        self.missed_paints = presence.missed;
        if presence.visible != self.visible {
            self.visible = presence.visible;
            self.pump.set_visible(presence.visible);
        }
        if presence.probe {
            // Nothing else will repaint this panel while the render thread is
            // stalled, and its own silence is the only evidence that it might
            // be hidden, see `presence`.
            cx.notify();
        }

        let scale = window.scale_factor();
        if self.scale != scale {
            self.scale = scale;
            self.pump.gui_scale(scale);
            self.refresh_gizmo();
            self.send_lines();
        }
        self.play_scale = scale;
        let size = self.viewport.get().size;
        if self.sized != size {
            self.sized = size;
            self.pump.resize(size);
            self.send_lines();
        }

        // Everything waiting is drained, not just the first: an overtaken frame
        // is one nobody will ever see, and holding it back would only show it
        // late.
        let mut speed = None;
        let mut level = None;
        let mut latest = None;
        let mut pose = None;
        let mut warnings = Vec::new();
        let mut scrolls = Vec::new();
        let mut drawn = None;
        while let Some(ready) = self.pump.poll() {
            speed = Some(ready.speed);
            if ready.multiplier != self.multiplier {
                self.multiplier = ready.multiplier;
                cx.notify();
            }
            level = Some(ready.level);
            if let Some(image) = ready.image {
                latest = Some(image);
                self.aspect = ready.size.0 as f32 / ready.size.1.max(1) as f32;
            }
            // The render thread already throttles and dedupes this (see
            // `pump::due_pose`), so whichever of possibly several drained
            // messages carries one is the one worth keeping.
            if ready.pose.is_some() {
                pose = ready.pose;
            }
            // Unthrottled, unlike `pose` above: this is what a click
            // unprojects against, and a stale camera picks whatever was under
            // the cursor a fifth of a second ago.
            if ready.view.is_some() {
                self.view = ready.view;
            }
            if let Some(meshes) = ready.meshes {
                self.meshes = meshes;
            }
            warnings.extend(ready.warnings);
            scrolls.extend(ready.scrolls);
            if ready.canvas.is_some() {
                drawn = ready.canvas;
            }
            if let Some(overflows) = ready.overflows {
                self.overflows = overflows;
                cx.emit(CanvasUpdated);
            }
        }
        if let Some(drawn) = drawn {
            self.show_canvas(drawn, window, cx);
        }

        self.show_speed(speed, now, cx);
        if let Some(level) = level.filter(|level| *level != self.level) {
            self.level = level;
            cx.notify();
        }
        // The Viewport dock reads the rate off this view, and a new picture
        // no longer tells it to (see `repaint`): once a second, this does.
        let fps = self.pump.stats().latest_fps().to_bits();
        if fps != self.fps_told {
            self.fps_told = fps;
            cx.notify();
        }
        if let Some(image) = latest {
            self.show_frame(image, window, cx);
            // A frame is up, so the overlay it carries has been laid out:
            // the injected wheel can find a frame under it from here on.
            if let Some((at, wheel)) = self.debug_wheel.take() {
                self.pump.wheel(at, wheel, wheel.notches);
            }
        }
        for scroll in scrolls {
            cx.emit(ViewportAction::Scrolled(scroll));
        }
        if let Some(pose) = pose {
            cx.emit(PoseSynced(pose));
        }
        if !warnings.is_empty() {
            cx.emit(AssetWarnings(warnings));
        }

        // Throttled to at most once per `interval` (see `hover::due`): a raw
        // OS mouse-move can fire far more often than the display refreshes,
        // and `Shell::hover_in_viewport` pays for a full-scene raycast every
        // time this resolves, so recording the position on every move but
        // only casting the ray here keeps that cost tied to frames drawn
        // rather than input events reported.
        if let Some((position, modifiers)) = self.hover_pending.take() {
            let elapsed = self
                .hover_resolved_at
                .map(|at| now.saturating_duration_since(at));
            if hover::due(elapsed, self.interval) {
                let scale = window.scale_factor();
                self.hover_moved(position, modifiers, scale, cx);
                self.hover_resolved_at = Some(now);
            } else {
                self.hover_pending = Some((position, modifiers));
            }
        }
        // Same gate as the hover above: the latest cursor position wins,
        // once per frame, see the `on_mouse_move` handler in `render`.
        if self.drag_pending.is_some() {
            let elapsed = self
                .drag_stepped_at
                .map(|at| now.saturating_duration_since(at));
            if hover::due(elapsed, self.interval) {
                self.step_drag(window, cx);
                self.drag_stepped_at = Some(now);
            }
        }

        (self.interval / POLLS_PER_FRAME).saturating_sub(now.elapsed())
    }

    fn show_frame(&mut self, image: Arc<RenderImage>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(previous) = self.frame.take() {
            // Every image GPUI has drawn stays in the window's sprite atlas
            // until it is dropped: at 60 fps the atlas would grow by 300 MB/s.
            cx.drop_image(previous, Some(window));
        }

        self.frame = Some(image);
        if matches!(self.veil, Some(None)) {
            // Veiled before any frame was drawn: the first one is the still.
            self.veil = Some(self.frame.as_deref().and_then(blurred));
        }
        self.fresh.set(true);
        self.repaint(cx);
    }

    /// Draws the view again for something only it shows, a new picture or
    /// the running game's own GUI, without rebuilding the docks that read
    /// it: see [`repaint`]. A change a dock shows too is a `cx.notify()`.
    pub(crate) fn repaint(&self, cx: &mut App) {
        self.repaint.request(cx);
    }

    /// Puts the flight speed on screen for a moment after the wheel changes it,
    /// where the standalone viewer puts it in its title bar.
    fn show_speed(&mut self, speed: Option<f32>, now: Instant, cx: &mut Context<Self>) {
        let changed = speed.filter(|speed| (speed - self.speed).abs() > f32::EPSILON);
        if let Some(speed) = changed {
            self.speed = speed;
            // The beta camera's speed follows every zoom, and its row under
            // the indicator already shows it.
            if self.camera_mode.is_none() {
                self.speed_shown_until = Some(now + SPEED_LABEL);
            }
            cx.notify();
        } else if self.speed_shown_until.is_some_and(|until| now >= until) {
            self.speed_shown_until = None;
            cx.notify();
        }
    }

    fn begin_look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.cursor = None;
        self.looking = true;
        self.pump.input(CameraInput::LookButton(true));
        // Orbiting the camera would otherwise leave whatever was last
        // hovered stuck on screen for the whole gesture: `mouse_moved` feeds
        // this same motion to the camera instead of resolving a new hover
        // while a look is in progress (see `hover::suppressed`, and
        // `self.looking` above rather than `self.lock.holds()`: the lock
        // never actually engages on Wayland), so nothing else would clear it.
        self.hover_pending = None;
        cx.emit(ViewportAction::Hover {
            ray: None,
            alt: false,
        });

        if let (Some(id), Some(centre)) = (
            pointer_lock::look_window(window),
            self.viewport.get().centre(),
        ) {
            self.lock.hold(id, centre);
        }
    }

    /// Starts a middle-button pan. The point under the cursor stays under it,
    /// so the rate depends on how far away that point is: a guess until
    /// `Shell` has looked (see `ViewportAction::PanStart`).
    fn begin_pan(
        &mut self,
        position: Point<Pixels>,
        scale: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        self.cursor = None;
        self.looking = true;
        self.pan_start = Some((position, scale));
        self.set_pan_distance(PAN_DISTANCE_OVER_NOTHING);
        self.hover_pending = None;
        cx.emit(ViewportAction::Hover {
            ray: None,
            alt: false,
        });
        if let Some(ray) = self.cursor_ray(position, scale) {
            cx.emit(ViewportAction::PanStart(ray));
        }
    }

    /// Sets the pan rate from the distance to the grabbed point: what one
    /// pixel of cursor motion spans out there, which also holds for an
    /// orthographic view, where the two rays run parallel.
    pub(crate) fn set_pan_distance(&mut self, distance: f32) {
        let Some((position, scale)) = self.pan_start else {
            return;
        };
        let next = point(position.x + px(1.0), position.y);
        if let (Some(a), Some(b)) = (
            self.cursor_ray(position, scale),
            self.cursor_ray(next, scale),
        ) {
            let studs_per_pixel = a.at(distance).distance(b.at(distance));
            self.pump
                .input(CameraInput::PanButton(Some(studs_per_pixel)));
        }
    }

    /// Ends the look however it ended, button up inside or outside the panel,
    /// lost focus, window deactivated, because each of those otherwise leaves
    /// the cursor hidden with the camera still turning.
    /// The view lost the keyboard: every release from here on lands
    /// elsewhere (a camera key held while the Command Bar takes focus types
    /// into it and lets go there), so nothing held may stay held, a movement
    /// key or `Shift` no more than the look button.
    fn drop_held(&mut self) {
        self.end_look();
        self.release_summon();
        self.pump.input(CameraInput::Release);
    }

    fn end_look(&mut self) {
        self.lock.release();
        self.cursor = None;
        self.looking = false;
        self.pan_start = None;
        self.pump.input(CameraInput::LookButton(false));
        self.pump.input(CameraInput::PanButton(None));
        self.pump.input(CameraInput::Dolly(false));
    }

    /// Reports the motion since the last move. Whether it turns the view is the
    /// camera's call, not this one's: it only looks while the look button is
    /// held, and drains everything else so a move that preceded the press can
    /// never make it jump.
    fn mouse_moved(&mut self, position: Point<Pixels>) {
        if self.play.is_some() {
            self.play_moved(position);
            return;
        }
        if self.lock.holds() {
            // The release went somewhere else: left on, the hidden pointer
            // would keep turning the view with every move.
            if self.lock.buttons_up() {
                self.end_look();
                return;
            }
            if let Some((dx, dy)) = self.lock.moved() {
                self.pump.input(CameraInput::MouseLook { dx, dy });
            }
            return;
        }

        let Some(previous) = self.cursor.replace(position) else {
            return;
        };

        self.pump.input(CameraInput::MouseLook {
            dx: f32::from(position.x - previous.x),
            dy: f32::from(position.y - previous.y),
        });
    }

    /// Play (local): the motion goes to the game, measured against the held
    /// pointer while the game locks it.
    fn play_moved(&mut self, position: Point<Pixels>) {
        let delta = if self.lock.holds() {
            self.lock.moved()
        } else {
            // The first motion over the view still says where the pointer
            // is (a GUI button under it), with no delta.
            let previous = self.cursor.replace(position).unwrap_or(position);
            Some((
                f32::from(position.x - previous.x),
                f32::from(position.y - previous.y),
            ))
        };
        let at = self.play_position(position);
        if let (Some(play), Some((dx, dy))) = (self.play.as_mut(), delta) {
            play.moved(at, [dx, dy]);
        }
    }

    /// The view's size in the pixels a game's mouse is measured in, what
    /// its `ScreenGui`s lay out in: an emulated device's screen, drawn
    /// scaled to fit, or the view itself.
    pub(crate) fn play_viewport_size(&self) -> [f32; 2] {
        if let Some((w, h)) = self.screen {
            return [w as f32, h as f32];
        }
        // Rounded as the overlay rounds its points (`Gui::set_scale`).
        let scale = self.play_scale.max(0.01);
        let (w, h) = self.viewport.get().size;
        [(w as f32 / scale).round(), (h as f32 / scale).round()]
    }

    /// The emulated device's safe-area insets (left, top, right, bottom),
    /// which the renderer keeps `ScreenGui`s clear of.
    pub(crate) fn play_safe_insets(&self) -> [f32; 4] {
        self.device
            .as_ref()
            .map(|d| [d.insets.left, d.insets.top, d.insets.right, d.insets.bottom])
            .unwrap_or_default()
    }

    /// Where `position` (window, logical pixels) sits in the view: what a
    /// game reads as the mouse location, in `play_viewport_size`'s pixels.
    fn play_position(&self, position: Point<Pixels>) -> [f32; 2] {
        let shown = self.viewport.get();
        let scale = self.play_scale.max(0.01);
        let [w, h] = self.play_viewport_size();
        let to_game = |at: Pixels, origin: u32, shown: u32, game: f32| {
            let local = f32::from(at) - origin as f32 / scale;
            local * game / (shown as f32 / scale).max(1.0)
        };
        [
            to_game(position.x, shown.origin.0, shown.size.0, w),
            to_game(position.y, shown.origin.1, shown.size.1, h),
        ]
    }

    /// Play (local): holds or frees the pointer as the game's
    /// `MouseBehavior` asks (shift lock, first person, a right-drag).
    fn sync_play_lock(&mut self, window: &Window) {
        let Some(wants) = self.play.as_ref().map(PlayInput::wants_lock) else {
            return;
        };
        if wants && !self.lock.holds() {
            if let (Some(id), Some(centre)) = (
                pointer_lock::look_window(window),
                self.viewport.get().centre(),
            ) {
                self.lock.hold(id, centre);
            }
        } else if !wants && self.lock.holds() {
            self.lock.release();
            self.cursor = None;
        }
    }

    /// A mouse button over the view in Play (local): the game's, not a tool's.
    fn play_button(
        &mut self,
        button: u8,
        down: bool,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.play.is_none() {
            return false;
        }
        // The game hit-tests a press where its mouse last was: a click
        // with no motion over the view first (the window just came to the
        // front, a tool that clicks without moving) still lands where it
        // was made.
        if down && !self.lock.holds() {
            self.play_scale = window.scale_factor();
            self.play_moved(position);
        }
        let Some(play) = self.play.as_mut() else {
            return false;
        };
        play.button(button, down);
        if down {
            window.focus(&self.focus, cx);
        }
        true
    }

    /// The MCP pointer at `x, y` in the game's pixels, as a person's
    /// motion over the view arrives.
    pub(crate) fn mcp_pointer(&mut self, x: f32, y: f32) {
        let at = [x, y];
        let previous = self.mcp_pointer.replace(at).unwrap_or(at);
        if let Some(play) = self.play.as_mut() {
            play.moved(at, [x - previous[0], y - previous[1]]);
        }
    }

    pub(crate) fn mcp_button(&mut self, button: u8, down: bool) {
        if let Some(play) = self.play.as_mut() {
            play.button(button, down);
        }
    }

    pub(crate) fn mcp_wheel(&mut self, notches: f32) {
        if let Some(play) = self.play.as_mut() {
            play.wheel(notches);
        }
    }

    /// A key by its `Enum.KeyCode` name, through the same path as a
    /// person's: the chat bar and the menu first, then the game.
    pub(crate) fn mcp_key(&mut self, code: &str, down: bool, cx: &mut Context<Self>) {
        let azerty = Layout::of(cx.keyboard_layout().name()) == Layout::Azerty;
        match play_input::platform_key(code, azerty).and_then(|key| Keystroke::parse(&key).ok()) {
            Some(keystroke) => {
                self.key(&keystroke, down, cx);
            }
            None => {
                if let Some(play) = self.play.as_mut() {
                    play.code_name(code, down);
                }
            }
        }
    }

    /// Text the MCP input tools type, into the open chat bar; `false` when
    /// the chat bar isn't open.
    pub(crate) fn mcp_chat_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let pasted = self.core_gui.paste(text);
        if pasted {
            cx.notify();
        }
        pasted
    }

    /// Text the platform typed into the view while a game runs (see
    /// `game_text`): the open chat bar's, else the game's focused TextBox's.
    fn game_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let keyless = !std::mem::take(&mut self.keyed);
        let typed = game_text::typed(text);
        if typed.is_empty() {
            return;
        }
        if self.core_gui.paste(&typed) {
            cx.notify();
        } else if !self.core_gui.has_keys() {
            let azerty = Layout::of(cx.keyboard_layout().name()) == Layout::Azerty;
            if let Some(play) = self.play.as_mut() {
                play.text(&typed);
                if keyless {
                    play.tap_typed(&typed, azerty);
                }
            }
        }
    }

    /// A key over the view. `true` when the key was the chat bar's or the
    /// menu's to open or work, so the platform mustn't type it as well
    /// (the `/` that opens the chat isn't in the message).
    fn key(&mut self, keystroke: &Keystroke, pressed: bool, cx: &mut Context<Self>) -> bool {
        // A composition still open is the box's text before Return or Tab
        // takes the focus away, so `FocusLost` reads it whole.
        if pressed && self.play.is_some() {
            if let Some(text) = self.composing.before_key(&keystroke.key) {
                self.game_text(&text, cx);
            }
        }
        self.keyed = pressed;
        if self.terrain_key(&keystroke.key, pressed, cx) {
            return false;
        }
        let layout = Layout::of(cx.keyboard_layout().name());
        if self.play.is_some() && pressed && keystroke.key == "v" && keystroke.modifiers.secondary()
        {
            if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                if self.core_gui.paste(&text) {
                    cx.notify();
                    return true;
                }
            }
        }
        let chatting = self.core_gui.chatting();
        let slash = play_input::key_code(&keystroke.key, layout == Layout::Azerty).as_deref()
            == Some("Slash");
        if self.play.is_some() && self.core_gui.key(keystroke, pressed, slash) {
            // Roblox's menu takes Escape and the game still hears it, as
            // input the engine already processed.
            if keystroke.key == "escape" && !chatting {
                if let Some(play) = self.play.as_mut() {
                    play.keystroke(keystroke, pressed, layout == Layout::Azerty);
                }
            }
            if self.core_gui.take_release() || self.core_gui.has_keys() {
                if let Some(play) = self.play.as_mut() {
                    play.release();
                }
            }
            cx.notify();
            // A key typed into an open chat bar comes as text too.
            return !chatting;
        }
        if let Some(play) = self.play.as_mut() {
            // Ctrl+V (Cmd+V) pastes into a focused TextBox, as in Roblox.
            // What a key types comes as text (`game_text`).
            if pressed && keystroke.key == "v" && keystroke.modifiers.secondary() {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    play.text(&text);
                }
            }
            if play.keystroke(keystroke, pressed, layout == Layout::Azerty) {
                return false;
            }
        }
        // Only on the press: a tool switch is an edge, not a state the way the
        // camera's own movement keys are.
        if pressed {
            // Only while a part is actually held by its body, and only then:
            // with nothing in hand these are ordinary keys, and swallowing
            // them would take `r` away from whatever binds it next. First,
            // so that `Alt`, the drag's Hold Orientation, with `R` turns
            // the part rather than jumping to the rotate increment field.
            if self.turn_key(&keystroke.key, keystroke.modifiers, cx) {
                return false;
            }
            // Studio's Attachment, Constraint and Weld tools end on Escape,
            // back to Select.
            if self.transform.tool == transform::Tool::Constraint && !chorded(keystroke.modifiers) {
                match keystroke.key.as_str() {
                    "escape" => cx.emit(ViewportAction::Tool(transform::Action::Use(
                        transform::Tool::Select,
                    ))),
                    key @ ("m" | "h" | "r") => cx.emit(ViewportAction::ConstraintKey(
                        key.chars().next().unwrap_or_default(),
                    )),
                    _ => {}
                }
                if matches!(keystroke.key.as_str(), "escape" | "m" | "h" | "r") {
                    return false;
                }
            }
            let (key, modifiers) = tool_key(&keystroke.key, keystroke.modifiers, layout);
            match transform::action_for(key, modifiers) {
                Some(transform::Action::ToggleJoint) if !self.transform.posing => {}
                Some(action) => {
                    cx.emit(ViewportAction::Tool(action));
                    return false;
                }
                None => {}
            }
        }

        // A chord, Ctrl+Z, Ctrl+S, Ctrl+Y, is a command for whichever
        // handler up the tree binds it, never a camera key: `z` sits on the
        // W position of an AZERTY keyboard, and undo must not also fly the
        // camera forward. Releases are always honoured, so a key pressed
        // plain and released with a modifier already down cannot leave the
        // camera moving on its own.
        // `Tab` comes down as an action (see `summon::install`); only its
        // release arrives here.
        if !pressed
            && crate::shortcuts::released(crate::shortcuts::Command::SummonHandles, keystroke)
        {
            self.release_summon();
            return false;
        }
        if pressed && chorded(keystroke.modifiers) {
            return false;
        }
        if let Some(key) = camera_key(&keystroke.key, layout) {
            self.pump.input(CameraInput::Key { key, pressed });
        }
        false
    }

    /// Switches transform tool, or its world/local orientation, pushed down
    /// from the toolbar, which owns the choice.
    pub(crate) fn set_transform(&mut self, transform: Transform) {
        if transform == self.transform {
            return;
        }

        self.transform = transform;
        self.drop_drag();
        self.close_measure();
        self.show_gizmo(transform.gizmo());
        self.refresh_guides();
        self.rehover();
    }

    /// Where every selected part stands now: after a selection change, and
    /// after any edit that moved or resized one of them.
    pub(crate) fn set_targets(&mut self, targets: Targets) {
        // Never mid-gesture: the drag's own running answer is ahead of
        // whatever round trip through the DOM is landing now, and taking this
        // one would snap the parts back a frame.
        if self.drag.is_none() {
            self.targets = targets;
            // The handles stand on the pivot, which may have moved with it.
            self.refresh_gizmo();
        }
    }

    /// Switches mode at runtime. The render thread owns the viewer, so the switch
    /// happens there, between two frames.
    pub(crate) fn set_quality(&mut self, mode: QualityLevel, cx: &mut Context<Self>) {
        if mode == self.quality {
            return;
        }

        self.quality = mode;
        self.pump.quality(mode);
        cx.notify();
    }

    /// Veils the view (a blurred still of the last frame) or lifts the veil.
    pub(crate) fn set_veiled(&mut self, veiled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if veiled == self.veil.is_some() {
            return;
        }
        if let Some(Some(old)) = self.veil.take() {
            cx.drop_image(old, Some(window));
        }
        if veiled {
            self.veil = Some(self.frame.as_deref().and_then(blurred));
        }
        cx.notify();
    }

    /// The live frame, or the veil's still while veiled.
    fn shown_frame(&self) -> Option<Arc<RenderImage>> {
        match &self.veil {
            Some(still) => still.clone(),
            None => self.frame.clone(),
        }
    }

    /// Drops the viewer while the place is off screen, or brings it back;
    /// see `Pump::park`.
    pub(crate) fn park(&self, parked: bool) {
        self.pump.park(parked);
    }

    /// One frame of the viewport for `screen_capture`, from `at` (eye,
    /// look-at) or the current view; the answer arrives on the receiver.
    pub(crate) fn capture(
        &self,
        at: Option<([f32; 3], [f32; 3])>,
    ) -> Option<std::sync::mpsc::Receiver<pump::Captured>> {
        Some(self.pump.capture(at))
    }

    /// The edit camera's position and look, as the last frame drew them:
    /// where Play Here puts the character.
    pub(crate) fn edit_camera(&self) -> Option<([f32; 3], [f32; 3])> {
        let pose = self.view.as_ref()?;
        Some((
            pose.position.to_array(),
            crate::camera::free_flight_direction(pose.yaw, pose.pitch),
        ))
    }

    /// Hands the keyboard and mouse to Play's game, or (`false`)
    /// back to the free camera where it was.
    pub(crate) fn set_play_local(&mut self, playing: bool) {
        // The loading screen stays up over the view the player joined in.
        let loading = self.core_gui.loading.take();
        self.core_gui.clear();
        if playing {
            self.core_gui.loading = loading;
            let mut play = PlayInput::default();
            play.text("");
            if let Some(sink) = &self.play_sink {
                play.send_to(sink.clone());
            }
            self.play = Some(play);
            // A fed view's camera goes back on the render thread, which
            // knows where it was when the game's first moved it; by now
            // `view` may be the game's already.
            self.play_return = self.view.filter(|_| !self.play_fed);
            self.play_focus_pending = true;
            return;
        }
        self.play = None;
        self.lock.release();
        self.cursor = None;
        self.end_play_projection();
        if let Some(pose) = self.play_return.take() {
            let eye = pose.position.to_array();
            let ahead = crate::camera::free_flight_direction(pose.yaw, pose.pitch);
            let target = [0, 1, 2].map(|i| eye[i] + ahead[i]);
            self.pump.look_at(eye, target, pose.fov_degrees);
        }
    }

    /// Where Play's keyboard and mouse go the moment they happen (`None`:
    /// they wait to be taken, see `PlayInput::take`).
    pub(crate) fn set_play_sink(&mut self, sink: Option<play_input::Sink>) {
        if let (Some(play), Some(sink)) = (self.play.as_mut(), &sink) {
            play.send_to(sink.clone());
        }
        self.play_sink = sink;
    }

    /// A running game's parts and camera reach the render thread through
    /// the feed returned, from its session's own thread, until
    /// [`Self::end_play_feed`].
    pub(crate) fn start_play_feed(&mut self) -> Arc<PlayFeed> {
        self.play_fed = true;
        self.pump.play_feed()
    }

    pub(crate) fn end_play_feed(&mut self) {
        if std::mem::take(&mut self.play_fed) {
            self.pump.end_play_feed();
        }
    }

    /// A running game's camera projection: `Some((OrthographicSize,
    /// OrthographicMode))` while its client camera is Orthographic, which
    /// Studio's Play view follows with the Orthographic Camera beta, flat
    /// and clipped at the eye like an orthographic place camera in Edit.
    pub(crate) fn set_play_projection(&mut self, span: Option<(f32, rbx_viewer::OrthoAxis)>) {
        if self.play_ortho == Some(span) {
            return;
        }
        self.play_ortho = Some(span);
        self.pump.orthographic(span.is_some());
        self.pump.place_ortho(span);
    }

    /// The edit view's own projection again, after a game's camera: on
    /// Stop, or when the view leaves a player for the server's free camera.
    /// The shell puts the place camera's span back once its tree is the
    /// edit one.
    pub(crate) fn end_play_projection(&mut self) {
        if self.play_ortho.take().is_some() {
            self.pump.orthographic(self.orthographic);
            self.pump.place_ortho(None);
        }
    }

    /// Moves the free camera to `eye`, looking at `target`, keeping its
    /// field of view: the Animation Editor framing the rig it binds, and a
    /// snapped view.
    pub(crate) fn look_at(&self, eye: [f32; 3], target: [f32; 3]) {
        let fov = self.view.map_or(70.0, |pose| pose.fov_degrees);
        self.pump.look_at(eye, target, fov);
    }

    /// [`Self::look_at`] at `fov` degrees: a script setting
    /// `workspace.CurrentCamera`'s `CFrame` or `FieldOfView`.
    pub(crate) fn look_at_with(&self, eye: [f32; 3], target: [f32; 3], fov: f32) {
        self.pump.look_at(eye, target, fov);
    }

    /// Draws the running game's `player_gui` instead of `StarterGui` (`None`:
    /// the edit view's again); the GUI is re-planned on the next change.
    pub(crate) fn set_player_gui(&self, player_gui: Option<rbx_dom::Ref>) {
        self.pump.player_gui(player_gui);
    }

    /// A running game's `ParticleEmitter:Emit`/`Clear` calls, for this view.
    pub(crate) fn particle_bursts(&self, bursts: Vec<(rbx_dom::Ref, Option<u32>)>) {
        if !bursts.is_empty() {
            self.pump.bursts(bursts);
        }
    }

    /// The renderer's tuned constants, taken between two frames like the
    /// camera feel.
    pub(crate) fn set_calibration(&self, calibration: rbx_viewer::Calibration) {
        self.pump.calibration(calibration);
    }

    /// Swaps the main camera between perspective and orthographic (parallel)
    /// projection at runtime, the same way `set_quality` above switches
    /// levels: the render thread owns the viewer, so the switch happens
    /// there, between two frames.
    pub(crate) fn set_orthographic(&mut self, orthographic: bool, cx: &mut Context<Self>) {
        if orthographic == self.orthographic {
            return;
        }

        self.orthographic = orthographic;
        self.pump.orthographic(orthographic);
        cx.notify();
    }

    /// Draws Edit mode with flat, shadowless light (the Fullbright view), or
    /// with the place's own `Lighting` again; renderer-only, never saved.
    /// Back online: what failed to download while offline is asked for
    /// again, without reopening the place.
    pub(crate) fn refetch_assets(&self) {
        self.pump.refetch();
    }

    pub(crate) fn set_fullbright(&mut self, fullbright: bool, cx: &mut Context<Self>) {
        self.pump.fullbright(fullbright);
        cx.notify();
    }

    /// Switches the selection outline between drawing through everything and
    /// being depth-tested against the scene, the same way `set_orthographic`
    /// above switches projection: the render thread owns the viewer, so the
    /// switch happens there, between two frames.
    /// Draws GUI text pseudo-localized on the render thread, overlay and
    /// canvas both; `None` for text as written.
    pub(crate) fn set_pseudo_locale(
        &self,
        locale: Option<rbx_viewer::PseudoLocale>,
        cx: &mut Context<Self>,
    ) {
        self.pump.pseudo_locale(locale);
        cx.notify();
    }

    /// What a playing game's Settings ask of the view: Graphics Quality
    /// (Manual) over the editor's quality, Maximum Frame Rate as the render
    /// loop's cap. Both lift once the game stops.
    fn apply_play_settings(&mut self, cx: &mut Context<Self>) {
        let playing = self.core_gui.state.is_some();
        let settings = crate::game_settings::get();
        match (playing, settings.quality_level()) {
            (true, Some(_)) => {
                if self.play_quality.is_none() {
                    self.play_quality = Some(self.quality);
                }
                self.set_quality(settings.render_quality(), cx);
            }
            _ => {
                if let Some(quality) = self.play_quality.take() {
                    self.set_quality(quality, cx);
                }
            }
        }
        let cap = playing.then(|| settings.play_interval(self.full_interval));
        if cap != self.play_cap {
            self.play_cap = cap;
            self.retarget_pacing();
        }
    }

    /// Translates the game's GUI into the player's Game Language from the
    /// tables in `dom`, when the language or the tables' locales changed.
    pub(crate) fn translate_gui(&mut self, dom: &rbx_dom::WeakDom) {
        let locale = crate::game_settings::get().game_locale;
        let locales = self
            .core_gui
            .state
            .as_ref()
            .map(|s| s.locales.clone())
            .unwrap_or_default();
        let key = (locale, locales);
        if self.translated.as_ref() == Some(&key) {
            return;
        }
        let translations = key
            .0
            .as_deref()
            .map(|locale| std::sync::Arc::new(rbx_sim::gui::translations(dom, locale)));
        self.pump.translations(translations);
        self.translated = Some(key);
    }

    /// The overlay's text objects that overflow under the pseudo locale.
    pub(crate) fn overflows(&self) -> &[rbx_dom::Ref] {
        &self.overflows
    }

    /// Shows or hides the `ScreenGui` overlay on the render thread.
    pub(crate) fn set_screen_gui_shown(&self, shown: bool, cx: &mut Context<Self>) {
        self.pump.screen_gui_shown(shown);
        cx.notify();
    }

    /// The Performance view's heat tint, see `rbx_viewer::perf`. An empty
    /// list clears it.
    pub(crate) fn set_heat(&mut self, bins: Vec<rbx_viewer::perf::HeatBin>) {
        self.pump.heat(bins);
    }

    /// The Performance view's line about the hovered part, `None` to hide it.
    pub(crate) fn set_key_help(
        &mut self,
        help: Option<Vec<(SharedString, SharedString)>>,
        cx: &mut Context<Self>,
    ) {
        if self.key_help != help {
            self.key_help = help;
            cx.notify();
        }
    }

    pub(crate) fn set_heat_readout(&mut self, text: Option<SharedString>, cx: &mut Context<Self>) {
        if self.heat_readout != text {
            self.heat_readout = text;
            cx.notify();
        }
    }

    pub(crate) fn set_selection_occluded(&mut self, occluded: bool, cx: &mut Context<Self>) {
        if occluded == self.selection_occluded {
            return;
        }

        self.selection_occluded = occluded;
        self.pump.selection_occluded(occluded);
        cx.notify();
    }

    /// Shows or hides the top-right orientation indicator, purely a local
    /// draw toggle, unlike `set_orthographic`: nothing about the camera or
    /// the render thread changes, so this never touches `self.pump`.
    /// Emulates a `screen`-pixel device in the view: the scene letterboxed
    /// to its shape, the GUI laid out at its size, or neither, with `None`.
    pub(crate) fn set_screen(&mut self, screen: Option<(u32, u32)>, cx: &mut Context<Self>) {
        if screen == self.screen {
            return;
        }
        self.screen = screen;
        self.pump.gui_screen(screen);
        // A screen typed or picked elsewhere is no longer the device's.
        self.set_device(None, cx);
        cx.notify();
    }

    /// The device screen the view emulates, if any.
    pub(crate) fn emulated_screen(&self) -> Option<(u32, u32)> {
        self.screen
    }

    pub(crate) fn set_axis_indicator(&mut self, shown: bool, cx: &mut Context<Self>) {
        if shown == self.axis_indicator {
            return;
        }

        self.axis_indicator = shown;
        cx.notify();
    }

    /// Starts or stops the frame-rate sampling both threads do, on only
    /// while the Viewport dock is on screen (see `Shell::sync_stats`). Takes
    /// `&self`: the switch is an atomic the render thread reads per frame.
    pub(crate) fn set_stats_sampling(&self, on: bool) {
        self.pump.stats().set_sampling(on);
    }

    /// What the Viewport dock lists about the view: the frame rate, then the
    /// quality level, each as a name and a value.
    pub(crate) fn readout(&self) -> [(&'static str, SharedString); 2] {
        [
            (
                t!("misc11-readout-frame-rate"),
                label::frame_rate(self.pump.stats().latest_fps(), self.pump.resting()),
            ),
            (
                t!("misc11-readout-quality"),
                label::quality(self.quality, self.level),
            ),
        ]
    }

    /// The 3D view's own keyboard focus, where the tool keys and the
    /// camera's WASD are bound, for the command palette to hand it on to.
    pub(crate) fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// Switches which unfocused preset `pacing` caps the render loop to,
    /// see `Shell::set_unfocused_fps`. No visible effect while focused, so
    /// unlike `set_quality`/`set_orthographic` this never needs `cx.notify`.
    pub(crate) fn set_unfocused_fps(&mut self, unfocused: pacing::UnfocusedFps) {
        if self.pacing.set_unfocused(unfocused) {
            self.retarget_pacing();
        }
    }

    /// Any keyboard or mouse input reaching the viewport counts as regaining
    /// the user's attention, see `pacing::FocusPacing::mark_input`. Called
    /// from every input handler in `render` below, so the throttle from
    /// before an unfocused window's activation event lands doesn't also
    /// delay the very input that's supposed to end it.
    fn note_input(&mut self) {
        if self.pacing.mark_input() {
            self.retarget_pacing();
        }
    }

    /// Recomputes the render loop's target interval from the current focus
    /// state and pushes it to both halves of the loop: `self.interval` (read
    /// by `advance`'s own poll delay and the hover/drag gates) and the render
    /// thread itself (the actual throttle, see `Pump::set_interval`).
    fn retarget_pacing(&mut self) {
        let full = self.play_cap.unwrap_or(self.full_interval);
        let next = self.pacing.interval(full);
        if next != self.interval {
            self.interval = next;
            self.pump.set_interval(next);
        }
    }
}

impl Render for WorkspaceView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Only called while the dock actually mounts this panel, see
        // `advance` and the `painted` field.
        self.painted.set(true);
        self.repaint.track(cx);
        self.apply_play_settings(cx);
        // Like the viewport's frames (see `show_frame`), the loading
        // card's pictures stay in the sprite atlas until dropped: each
        // Play makes a card of its own, about 3 MB of them.
        let showing = self.core_gui.loading.as_ref().map(|screen| screen.card());
        for image in self.loading_drawn.retire(showing) {
            cx.drop_image(image, Some(window));
        }
        let viewport = self.viewport.clone();
        let panel = self.panel.clone();
        let screen = self.screen;
        let scale = window.scale_factor();
        // Room for a simulated device's bezel around its letterboxed screen.
        let margin = device_pixels(px(self.device_margin()), scale);
        // Display scaling: device points to physical pixels, in Edit only.
        let max_scale = self
            .device
            .as_ref()
            .and_then(|device| device.logical_per_point)
            .map(|per_point| f64::from(per_point * scale));
        // A frame larger than the window itself would be read back only to be
        // scaled down again.
        let cap = window.viewport_size();
        let cap = (
            device_pixels(cap.width, scale),
            device_pixels(cap.height, scale),
        );
        let text_input = self
            .play
            .is_some()
            .then(|| (self.focus.clone(), cx.entity().downgrade()));
        if std::mem::take(&mut self.play_focus_pending) {
            let focus = self.focus.clone();
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }

        div()
            // Only `on_hover` (used below, to clear the hover outline when
            // the cursor leaves the panel) actually needs an id, it is
            // `StatefulInteractiveElement`'s alone, unlike every other
            // handler here.
            .id("workspace-viewport")
            .track_focus(&self.focus)
            .key_context(if self.play.is_some() {
                summon::PLAY_CONTEXT
            } else {
                summon::CONTEXT
            })
            .on_action(cx.listener(Self::summon_handles))
            .on_action(cx.listener(Self::play_tab))
            // A click anywhere on a running game, its core GUI's buttons
            // too, hands it the keyboard: they stop the press before the
            // view's own handlers see it.
            .capture_any_mouse_down(cx.listener(|view, _: &MouseDownEvent, window, cx| {
                if view.play.is_some() {
                    window.focus(&view.focus, cx);
                }
            }))
            .relative()
            .size_full()
            .bg(tokens::viewport_background())
            // The Explorer's own pick cursor, so both places a pick can land
            // read the same while one is armed.
            .when(
                self.ref_picking || self.transform.tool == transform::Tool::Constraint,
                |this| this.cursor(CursorStyle::Crosshair),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &MouseDownEvent, window, cx| {
                    view.note_input();
                    if view.play_button(1, true, event.position, window, cx) {
                        return;
                    }
                    window.focus(&view.focus, cx);
                    let scale = window.scale_factor();
                    // A plugin's handle takes the press before any tool.
                    if view.plugin_press(event.position, scale, cx) {
                        return;
                    }
                    // An activated plugin takes the press instead of a tool.
                    if view.plugin_mouse_press(1, event.position, scale, cx) {
                        return;
                    }
                    view.press(event.position, event.modifiers, scale, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, event: &MouseUpEvent, window, cx| {
                    if view.play_button(1, false, event.position, window, cx) {
                        return;
                    }
                    let scale = window.scale_factor();
                    if !view.plugin_release(cx)
                        && !view.plugin_mouse_release(1, event.position, scale, cx)
                    {
                        view.end_drag(window, cx);
                    }
                }),
            )
            // A drag released off the panel still ends it, or the part would
            // keep following the cursor with nothing to let go of it.
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|view, event: &MouseUpEvent, window, cx| {
                    if view.play_button(1, false, event.position, window, cx) {
                        return;
                    }
                    if !view.plugin_release(cx) {
                        view.end_drag(window, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|view, event: &MouseDownEvent, window, cx| {
                    view.note_input();
                    if view.play_button(3, true, event.position, window, cx) {
                        return;
                    }
                    view.begin_pan(event.position, window.scale_factor(), window, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|view, event: &MouseUpEvent, window, cx| {
                    if !view.play_button(3, false, event.position, window, cx) {
                        view.end_look();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Middle,
                cx.listener(|view, event: &MouseUpEvent, window, cx| {
                    if !view.play_button(3, false, event.position, window, cx) {
                        view.end_look();
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|view, event: &MouseDownEvent, window, cx| {
                    view.note_input();
                    if view.play_button(2, true, event.position, window, cx) {
                        return;
                    }
                    view.plugin_mouse_press(2, event.position, window.scale_factor(), cx);
                    // Studio's Alt + right drag: the beta camera dollies.
                    view.pump.input(CameraInput::Dolly(event.modifiers.alt));
                    view.begin_look(window, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(|view, event: &MouseUpEvent, window, cx| {
                    if view.play_button(2, false, event.position, window, cx) {
                        return;
                    }
                    view.plugin_mouse_release(2, event.position, window.scale_factor(), cx);
                    view.end_look();
                }),
            )
            // A drag released outside the panel still ends the look, or the
            // button would stay logically held with nothing to release it.
            .on_mouse_up_out(
                MouseButton::Right,
                cx.listener(|view, event: &MouseUpEvent, window, cx| {
                    if !view.play_button(2, false, event.position, window, cx) {
                        view.end_look();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|view, event: &MouseMoveEvent, window, cx| {
                view.note_input();
                if let Some(play) = view.play.as_mut() {
                    // A move with no button down lets go of any the game
                    // still holds: macOS sends a Ctrl-click's release as
                    // the left button's, and a release can land in another
                    // window.
                    if event.pressed_button.is_none() {
                        play.buttons_up();
                    }
                    view.play_scale = window.scale_factor();
                    view.sync_play_lock(window);
                    view.mouse_moved(event.position);
                    return;
                }
                if !view.looking && view.plugin_move(event.position, window.scale_factor(), cx) {
                    return;
                }
                // Recorded, not applied: the step itself runs in `advance`,
                // at most once per frame (see `gizmo::Drag`'s doc and
                // `WorkspaceView::step_drag`), the way a hover is. A mouse
                // reports far more moves than the display draws, and each
                // step writes every carried part into the DOM and reflects
                // it, for a large Model, milliseconds the UI thread cannot
                // spend a thousand times a second.
                if view.dragging() {
                    view.drag_pending = Some((event.position, event.modifiers));
                    return;
                }
                view.mouse_moved(event.position);
                view.plugin_mouse_move(event.position, window.scale_factor(), cx);
                // While a look is in progress this same motion just turned
                // the camera above, not the cursor: there is nothing new
                // under it to resolve a hover against, and the last one
                // already stands cleared (see `begin_look`). Gated on
                // `looking`, not `view.lock.holds()`: the lock never
                // actually engages on Wayland (see `hover::suppressed`).
                // Recording the position is cheap; the raycast itself is
                // throttled in `advance` (see `hover::due`), not run here.
                if !hover::suppressed(view.looking) {
                    view.hover_pending = Some((event.position, event.modifiers));
                }
            }))
            // The cursor leaving the panel altogether never fires another
            // `on_mouse_move` to say so, bounds-scoped, like every handler
            // above, so a stale hover box would otherwise outlive it; `false`
            // is exactly that transition (see `Interactivity::on_hover`).
            // Hit-tested whatever the last input was: GPUI's default reads a
            // key press as the cursor leaving, and a key typed over the view
            // (a camera key, a tool shortcut, Ctrl+Z) does not take the
            // cursor anywhere.
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|view, hovering: &bool, _, cx| {
                if !hovering {
                    view.left_view();
                    view.hover_pending = None;
                    cx.emit(ViewportAction::Hover {
                        ray: None,
                        alt: false,
                    });
                }
            }))
            // Not straight to the camera: a `ScrollingFrame` under the
            // cursor takes the notch first (see `scroll`).
            .on_scroll_wheel(cx.listener(|view, event: &ScrollWheelEvent, window, cx| {
                view.note_input();
                if view.terrain_wheel(event.delta, event.modifiers, cx) {
                    return;
                }
                let scale = window.scale_factor();
                let notch = f32::from(event.delta.pixel_delta(px(1.)).y);
                view.plugin_mouse_wheel(notch, event.position, scale, cx);
                if event.modifiers.control
                    && view.core_gui.authority.scrub(wheel_notches(event.delta))
                {
                    cx.notify();
                    return;
                }
                if let Some(play) = view.play.as_mut() {
                    play.wheel(wheel_notches(event.delta));
                    return;
                }
                view.wheel(event.position, event.delta, event.modifiers.shift, scale);
            }))
            .capture_action(
                cx.listener(|view, _: &crate::menu_bar::MenuQuickOpen, _, cx| {
                    if view.play.is_some() && view.core_gui.authority.pause_key() {
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                view.note_input();
                // Typed into the measurement box: its, not the view's,
                // but `Escape` hands the keyboard back.
                if view.typing(window, cx) {
                    if event.keystroke.key == "escape" {
                        window.focus(&view.focus, cx);
                    }
                    return;
                }
                // A fresh press of a key the game still holds: its release
                // may have gone missing, so it is let go first.
                if !event.is_held {
                    if let Some(play) = view.play.as_mut() {
                        let azerty = Layout::of(cx.keyboard_layout().name()) == Layout::Azerty;
                        play.pressed_again(&event.keystroke.key, azerty);
                    }
                }
                if view.key(&event.keystroke, true, cx) {
                    cx.stop_propagation();
                }
            }))
            // Always, the measurement box's focus or not: a camera key held
            // as the box took the keyboard is still released here, or the
            // camera would keep flying. Releasing one never pressed does
            // nothing.
            .on_key_up(cx.listener(|view, event: &KeyUpEvent, _, cx| {
                view.key(&event.keystroke, false, cx);
            }))
            // Shift alone never arrives as a keystroke: modifiers are reported
            // on their own, and Shift is Studio's precision modifier.
            .on_modifiers_changed(cx.listener(|view, event: &ModifiersChangedEvent, _, _| {
                view.note_input();
                if let Some(play) = view.play.as_mut() {
                    // The chat bar and the menu sink Shift as a focused
                    // TextBox does; the game would read it as the shift
                    // lock switch and lock the camera to the mouse.
                    if !view.core_gui.has_keys() || !event.modifiers.shift {
                        play.shift(event.modifiers.shift);
                    }
                    return;
                }
                view.pump.input(CameraInput::Key {
                    key: rbx_viewer::CameraKey::Slow,
                    pressed: event.modifiers.shift,
                });
                // Alt toggles what a click would land on (the whole model, or
                // one part inside it), so the "about to click" outline has to
                // re-resolve the moment Alt is pressed or released, without
                // waiting for the cursor to move. Re-queued at the last known
                // position; suppressed mid-look exactly as an ordinary move is.
                if view.dragging() {
                    view.modifiers_changed(event.modifiers);
                } else if !hover::suppressed(view.looking) {
                    if let Some(position) = view.cursor {
                        view.hover_pending = Some((position, event.modifiers));
                    }
                }
            }))
            .when_some(self.shown_frame(), |this, frame| {
                // Letterboxed, the frame goes exactly where the pointer
                // mapping has it (`Viewport::letterboxed`, from the last
                // layout), not wherever the image's own sizing would put it.
                let placed = self.screen.map(|_| {
                    let (panel, shown) = (self.panel.get(), self.viewport.get());
                    let logical = |device: u32| px(device as f32 / scale);
                    (
                        logical(shown.origin.0.saturating_sub(panel.origin.0)),
                        logical(shown.origin.1.saturating_sub(panel.origin.1)),
                        logical(shown.size.0),
                        logical(shown.size.1),
                    )
                });
                // Painted here rather than by an `img`, to time the paint
                // that uploads a new picture: the first one of each.
                let (fresh, stats) = (self.fresh.clone(), self.pump.stats_handle());
                let image = canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let started = Instant::now();
                        let painted =
                            window.paint_image(bounds, bounds, Corners::default(), frame, 0, false);
                        if fresh.take() && painted.is_ok() {
                            stats.uploaded(started.elapsed());
                        }
                    },
                );
                this.child(match placed {
                    Some((left, top, width, height)) => {
                        image.absolute().left(left).top(top).w(width).h(height)
                    }
                    None => image.size_full(),
                })
            })
            // Nothing is painted here: the canvas is only how an element's laid
            // out bounds reach the render loop and the pointer lock.
            .child(
                canvas(
                    move |bounds, _, _| {
                        panel.set(Viewport {
                            origin: (
                                device_pixels(bounds.origin.x, scale),
                                device_pixels(bounds.origin.y, scale),
                            ),
                            size: (
                                device_pixels(bounds.size.width, scale),
                                device_pixels(bounds.size.height, scale),
                            ),
                        });
                        viewport.set(Viewport::letterboxed(
                            (
                                device_pixels(bounds.origin.x, scale) + margin,
                                device_pixels(bounds.origin.y, scale) + margin,
                            ),
                            (
                                device_pixels(bounds.size.width, scale)
                                    .min(cap.0)
                                    .saturating_sub(margin * 2),
                                device_pixels(bounds.size.height, scale)
                                    .min(cap.1)
                                    .saturating_sub(margin * 2),
                            ),
                            screen,
                            max_scale,
                        ));
                    },
                    // While a game runs, what the keyboard types comes as
                    // the platform's text, for its TextBoxes and chat.
                    move |_, _: (), window, cx| {
                        if let Some((focus, view)) = text_input {
                            window.handle_input(&focus, game_text::GameText(view), cx);
                        }
                    },
                )
                .absolute()
                // Pinned rather than left to `absolute`'s default: with no inset
                // an absolute child takes its static position, which here is
                // below the image it follows, and a viewport whose origin is a
                // panel too low is one the pointer lock pins the cursor outside
                // of.
                .top_0()
                .left_0()
                .size_full(),
            )
            .when_some(self.unavailable.clone(), |this, why| {
                this.child(unavailable_notice(why))
            })
            .children(self.device_overlay(scale, cx))
            .children(self.note_elements(window, cx))
            // Only for the moment after the wheel changes the speed: anything
            // that stays belongs in the Viewport dock, not over the scene.
            .when_some(
                self.speed_shown_until
                    .filter(|_| self.play.is_none())
                    .map(|_| label::speed(self.speed)),
                |this, speed| {
                    this.child(
                        div()
                            .absolute()
                            .bottom_2()
                            .left_2()
                            .px_2()
                            .py_0p5()
                            .bg(tokens::viewport_badge())
                            .text_size(crate::tokens::viewport_text(12.))
                            .text_color(tokens::viewport_badge_text())
                            .child(speed),
                    )
                },
            )
            // Only while a drag is actually moving something, see
            // `drag_readout`'s own doc for why a stale value never leaks
            // into a gesture that hasn't stepped yet. Empty is a Sun step
            // `Shell` has not answered yet.
            .when_some(
                self.dragging()
                    .then(|| self.drag_readout.clone())
                    .flatten()
                    .filter(|(_, text)| !text.is_empty()),
                |this, (position, text)| {
                    this.child(
                        div()
                            .absolute()
                            .left(position.x)
                            .top(position.y)
                            .px_2()
                            .py_0p5()
                            .bg(tokens::viewport_badge())
                            .text_size(crate::tokens::viewport_text(12.))
                            .text_color(tokens::viewport_badge_text())
                            .child(text),
                    )
                },
            )
            .when_some(
                self.heat_readout
                    .clone()
                    .filter(|_| !self.dragging())
                    .zip(self.cursor),
                |this, (text, cursor)| {
                    let at = readout::position(cursor, self.viewport.get().origin, scale);
                    this.child(
                        div()
                            .absolute()
                            .left(at.x)
                            .top(at.y)
                            .px_2()
                            .py_0p5()
                            .bg(tokens::viewport_badge())
                            .text_size(crate::tokens::viewport_text(12.))
                            .text_color(tokens::viewport_badge_text())
                            .child(text),
                    )
                },
            )
            .when_some(self.key_help.clone(), |this, keys| {
                this.child(key_help_card(keys))
            })
            .when_some(
                self.dragging().then(|| self.guides.label.clone()).flatten(),
                |this, (at, text)| this.child(guides::label_element(at, text)),
            )
            .when_some(self.measure_element(window, cx), |this, measure| {
                this.child(measure)
            })
            .children(self.core_gui_element(window, cx))
            // A player's view is the game's (from its loading screen on): no
            // editor camera controls.
            .when(
                self.play.is_none() && self.core_gui.loading.is_none(),
                |this| this.children(self.camera_row(cx)),
            )
            // No pose yet (the very first frame or two, before the render
            // thread's first `Ready` lands, see `self.view`'s own doc) draws
            // nothing rather than a widget with no orientation to show.
            // A player's view is the game's: no editor widget over its GUI.
            .when_some(
                self.view.filter(|_| {
                    self.axis_indicator && self.play.is_none() && self.core_gui.loading.is_none()
                }),
                |this, pose| {
                    this.child(
                        orientation_indicator(pose, self.indicator.clone()).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|view, event: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                view.snap_to_face(event.position, cx);
                            }),
                        ),
                    )
                },
            )
    }
}

/// The top-right orientation indicator: a translucent sphere with the three
/// world axes' orbital rings through it and a small cube at its centre.
///
/// Still a flat 2D overlay rather than a 3D mesh, see `orientation`'s
/// module doc. The depth cue is entirely in the drawing order and the
/// dimming: each ring's far half is painted first and faded, then the
/// sphere's own wash, then the cube, then each ring's near half at full
/// strength. That is what makes a ring read as passing *through* the
/// sphere rather than lying on it.
///
/// Placed opposite the speed toast (bottom-left) rather than colliding with
/// it.
/// Half the indicator's own square, in px, where a face's unit-radius
/// centre/corner offsets (see `orientation::Face`) land once scaled and
/// re-centred inside the widget.
const CUBE_SIZE: f32 = 96.0;
const CUBE_HALF: f32 = CUBE_SIZE / 2.0;
/// The sphere the rings orbit, and the cube tucked inside it. The cube is
/// deliberately well under the sphere so the rings have somewhere to pass.
const SPHERE_RADIUS: f32 = 30.0;
const CUBE_RADIUS: f32 = 11.0;
const RING_WIDTH: f32 = 1.6;
const CUBE_LABEL_WIDTH: f32 = 16.0;
const CUBE_LABEL_HEIGHT: f32 = 14.0;
/// How far out of the sphere an axis's name sits.
const LABEL_RADIUS: f32 = 39.0;

/// Drawn at the viewport text size (`tokens::viewport_scale`) as a whole:
/// its letters are the part that has to be read, and letters grown on a
/// sphere that did not would land on top of it.
fn orientation_indicator(pose: Pose, painted: Rc<Cell<Bounds<Pixels>>>) -> Stateful<Div> {
    let k = crate::tokens::viewport_scale();
    let faces = orientation::visible_faces(pose);
    let rings = orientation::axis_rings(pose);
    let labels = orientation::axis_labels(pose);

    // Which world face the camera is most square-on to. The rings and the
    // cube show the *orientation*; this says it in words, which is the only
    // form of it a screen reader or a hover can use.
    let facing = faces
        .iter()
        .max_by(|a, b| a.prominence.total_cmp(&b.prominence))
        .map(|face| face.label)
        .unwrap_or(t!("misc11-orientation"));
    let facing = SharedString::from(t!("misc11-orientation-facing", face = facing));

    div()
        .id("orientation-indicator")
        .absolute()
        .top_2()
        .right_2()
        .size(px(CUBE_SIZE * k))
        .overflow_hidden()
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(facing.clone()).build(window, cx)
        })
        .child(orientation_sphere(rings, faces, k, painted))
        .children(labels.map(|label| axis_label(label, k)))
}

/// Everything painted rather than laid out: the rings, the sphere's body,
/// and the cube.
fn orientation_sphere(
    rings: [orientation::Ring; 3],
    faces: [orientation::Face; 3],
    k: f32,
    painted: Rc<Cell<Bounds<Pixels>>>,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            painted.set(bounds);
            let center = bounds.center();
            let at = |(x, y): (f32, f32), radius: f32| {
                point(center.x + px(x * radius), center.y + px(y * radius))
            };

            // The half of each ring behind the sphere, dimmed.
            for ring in &rings {
                stroke_arc(window, &ring.far, ring.color, 0.35, center, k);
            }

            // The sphere's body: a flat wash and a rim, which is as much
            // volume as a 2D overlay can honestly claim.
            let mut body = PathBuilder::fill();
            body.add_polygon(&circle(center, SPHERE_RADIUS * k), true);
            if let Ok(path) = body.build() {
                window.paint_path(path, tokens::viewport_orient_body());
            }
            let mut rim = PathBuilder::stroke(px(1.0));
            rim.add_polygon(&circle(center, SPHERE_RADIUS * k), true);
            if let Ok(path) = rim.build() {
                window.paint_path(path, tokens::viewport_orient_rim());
            }

            // The cube, pale rather than per-face-coloured: the rings carry
            // the axis colours now, and three more saturated faces inside
            // them turned the whole thing into a smudge.
            for face in &faces {
                let corners: Vec<_> = face
                    .corners
                    .iter()
                    .map(|&corner| at(corner, CUBE_RADIUS * k))
                    .collect();
                let mut builder = PathBuilder::fill();
                builder.add_polygon(&corners, true);
                // A face that landed exactly edge-on (see
                // `orientation::visible_faces`'s doc) tessellates to nothing
                // rather than erroring, degenerate input, not invalid input.
                if let Ok(path) = builder.build() {
                    window.paint_path(path, cube_face(face));
                }
            }

            // …and the half in front of it, at full strength.
            for ring in &rings {
                stroke_arc(window, &ring.near, ring.color, 1.0, center, k);
            }
        },
    )
    .size_full()
}

/// One cube face's fill: a pale blue, brightened by how square-on the face
/// is and tinted a little toward its own axis colour.
///
/// Pale rather than fully axis-coloured, because the rings around it now
/// carry the axis colours, three saturated faces inside three saturated
/// rings turned the whole thing into a smudge. The tint is just enough that
/// the top face still reads as the green one.
fn cube_face(face: &orientation::Face) -> Rgba {
    const PALE: (f32, f32, f32) = (0.80, 0.86, 0.96);
    const TINT: f32 = 0.22;

    let axis: Rgba = face.color;
    // `prominence` is 0 edge-on and 1 dead-on; the range keeps even a
    // glancing face visible rather than letting it go black.
    let light = 0.62 + 0.38 * face.prominence;
    let mix = |pale: f32, axis: f32| (pale * (1. - TINT) + axis * TINT) * light;

    Rgba {
        r: mix(PALE.0, axis.r),
        g: mix(PALE.1, axis.g),
        b: mix(PALE.2, axis.b),
        a: 0.95,
    }
}

/// One arc of a ring, as an open polyline at `alpha` of its own colour.
fn stroke_arc(
    window: &mut Window,
    arc: &[(f32, f32)],
    color: Rgba,
    alpha: f32,
    center: Point<Pixels>,
    k: f32,
) {
    if arc.len() < 2 {
        return;
    }
    let points: Vec<_> = arc
        .iter()
        .map(|&(x, y)| {
            point(
                center.x + px(x * SPHERE_RADIUS * k),
                center.y + px(y * SPHERE_RADIUS * k),
            )
        })
        .collect();

    let mut builder = PathBuilder::stroke(px(RING_WIDTH * k));
    builder.add_polygon(&points, false);
    if let Ok(path) = builder.build() {
        let mut tint = color;
        tint.a = alpha;
        window.paint_path(path, tint);
    }
}

/// The sphere's outline, as a polygon fine enough to read as a circle.
fn circle(center: Point<Pixels>, radius: f32) -> Vec<Point<Pixels>> {
    (0..64)
        .map(|step| {
            let angle = step as f32 / 64.0 * std::f32::consts::TAU;
            point(
                center.x + px(angle.cos() * radius),
                center.y + px(angle.sin() * radius),
            )
        })
        .collect()
}

/// One axis's name, out past the sphere at that axis's own screen
/// direction, faded as the axis turns away from the camera.
fn axis_label(label: orientation::AxisLabel, k: f32) -> impl IntoElement {
    let x = (CUBE_HALF + label.at.0 * LABEL_RADIUS - CUBE_LABEL_WIDTH / 2.0) * k;
    let y = (CUBE_HALF + label.at.1 * LABEL_RADIUS - CUBE_LABEL_HEIGHT / 2.0) * k;
    // Never fully transparent: an axis pointing straight away from the
    // camera still has a direction worth knowing.
    let opacity = 0.45 + 0.55 * (label.depth * 0.5 + 0.5);

    div()
        .absolute()
        .top(px(y))
        .left(px(x))
        .w(px(CUBE_LABEL_WIDTH * k))
        .h(px(CUBE_LABEL_HEIGHT * k))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(11. * k))
        .font_weight(FontWeight::BOLD)
        .text_color(label.color)
        .opacity(opacity)
        .child(label.text)
}

/// What the viewport shows instead of a picture when no GPU could build the
/// renderer: why, and how to pick another backend.
fn unavailable_notice(why: SharedString) -> impl IntoElement {
    div()
        .absolute()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .max_w(px(520.))
                .text_size(px(13.))
                .text_color(tokens::text())
                .child(why)
                .child(div().text_color(tokens::text2()).child(
                    "Explorer, Properties, scripts and saving still work. To try another \
                     backend, start RbxNative with WGPU_BACKEND set to dx12 or vulkan.",
                )),
        )
}

/// A tool's keys, a chip and what it does a row each, in the view's
/// bottom right corner.
fn key_help_card(keys: Vec<(SharedString, SharedString)>) -> impl IntoElement {
    div()
        .absolute()
        .right(px(12.))
        .bottom(px(12.))
        .flex()
        .flex_col()
        .gap(px(4.))
        .p(px(8.))
        .rounded(tokens::radius())
        .bg(tokens::viewport_badge())
        .text_size(crate::tokens::viewport_text(12.))
        .text_color(tokens::viewport_badge_text())
        .children(keys.into_iter().map(|(key, what)| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .min_w(px(22.))
                        .px(px(5.))
                        .rounded(tokens::radius())
                        .border_1()
                        .border_color(Rgba {
                            a: 0.35,
                            ..tokens::viewport_badge_text()
                        })
                        .text_center()
                        .child(key),
                )
                .child(what)
        }))
}
