//! Embedding API: a place rendered into plain pixel buffers, with no window of
//! its own, for hosts that draw the result themselves (the editor shell does).

mod changes;

use std::path::Path;
use std::time::{Duration, Instant};

use glam::Vec3;
use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::camera::{self, Pose, Viewpoint};
use crate::capture::{Offscreen, Rendered};
use crate::changes::Roles;
use crate::controller::{CameraFeel, Controller, Start, DEFAULT_SENSITIVITY};
use crate::gizmo::Gizmo;
use crate::gpu;
use crate::input::{CameraInput, Input};
use crate::load::{Loaded, Resident, Toggles};
use crate::pick::Selected;
use crate::quality::QualityLevel;
use crate::renderer::{Fill, GuiBox, Segment};
use crate::scene::{Bounds, ScrollTarget};
use crate::view::View;

mod assets;
#[cfg(test)]
mod gl_tests;
#[cfg(test)]
mod gui_tests;
mod join;
#[cfg(test)]
mod join_tests;
#[cfg(test)]
mod landing_tests;
mod park;
#[cfg(test)]
mod posed_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod vram_tests;
mod waiting;
#[cfg(test)]
mod waiting_tests;
mod warm;

pub use park::Parked;

/// One [`Headless::render_gui`] frame.
pub struct GuiCanvas {
    /// Tightly packed RGBA8 (sRGB) rows of `raster.target()` pixels, which is
    /// `size` for a whole canvas at 1:1.
    pub pixels: Vec<u8>,
    /// What was laid out: the size asked for, or a `BillboardGui`/
    /// `SurfaceGui`'s own canvas size, which is not the caller's to choose.
    pub size: (u32, u32),
    /// Which part of it the pixels show, and at what scale, see
    /// [`Headless::render_gui_raster`].
    pub raster: crate::GuiRaster,
    /// The screen's own frame, what its top-level children resolve
    /// against, below any top-bar inset, then every element as laid out,
    /// in paint order: what the canvas is hit-tested against.
    pub boxes: Vec<GuiBox>,
    /// The text objects whose text overflows their box, in paint order,
    /// while a pseudo locale is set (see [`Headless::set_pseudo_locale`]).
    pub overflows: Vec<Ref>,
    /// Every `ScrollingFrame` as laid out, for scrolling them by wheel and
    /// by thumb.
    pub scrolls: crate::GuiScrolls,
}

/// A loaded place that renders frames on demand, flown with the very same
/// free-flight camera as the windowed viewer.
///
/// Holds its own GPU device, so it never shares state with the host's renderer.
/// Every frame is read back over PCIe (about 5 MB at 1500x900), which is cheap
/// enough for a continuously redrawn view but is not free: render at the size
/// actually displayed, and only when [`Headless::tick`] says the view moved.
pub struct Headless {
    offscreen: Offscreen,
    /// A patch re-planned GUI trees whose GPU passes are not rebuilt yet:
    /// the rebuild waits for the next draw, so a burst of patches between
    /// two frames (every pose step moving a billboard) costs one.
    gui_owed: bool,
    /// Patches applied since the GPU last heard from them, see
    /// `Headless::patched`.
    unsent: u32,
    /// The clothing a patch left to join again, spaced like an asset
    /// swap-in (see `Headless::redress`) instead of run on every batch.
    dressing: join::Dressing,
    /// New parts a game's frames had no time for yet.
    waiting: waiting::Waiting,
    /// Whether a game on screen hands its changes in, see
    /// [`Headless::apply_changes_until`]: what lands is folded in a little
    /// each frame then.
    playing: bool,
    /// Parts still to be drawn with the material that landed for them.
    remade: std::collections::VecDeque<Ref>,
    /// How many meshes the last whole swap-in or sweep left, see
    /// `Headless::join`.
    meshes_kept: usize,
    /// The level the host asked for; what is drawn is capped by `rung`.
    quality: QualityLevel,
    /// What the place fit in GPU memory at: its level caps every
    /// [`Headless::set_quality`], and it steps down again when the GPU runs
    /// out later on (see [`Headless::recover`]).
    rung: gpu::Rung,
    /// [`gpu::ooms`] as of the last build or step down.
    ooms: u32,
    /// Whether [`Headless::warm_levels`] has seen to the switch between the
    /// lean shaders and the full ones.
    look_warmed: bool,
    /// What [`Headless::set_calibration`] last set, kept for its band ends.
    calibration: crate::lighting::Calibration,
    /// What the embedder asked the renderer to show that the place itself does
    /// not say: the projection mode, the outlined selection and the transform
    /// gizmo. Kept here, not only inside the renderer, as the one copy every
    /// rebuild is put back into, see [`View`].
    view: View,
    bounds: Bounds,
    controller: Controller,
    /// Put back on every controller a reload or `open_at` builds afresh.
    feel: CameraFeel,
    input: Input,
    /// Wall clock the orbit is driven by, so it turns at the same rate however
    /// many frames the host managed to draw.
    start: Instant,
    /// Where [`Headless::hold_clock`] stopped the animation clock, if it did.
    held: Option<Duration>,
    from: Viewpoint,
    /// A `Camera.OrthographicSize` waiting for the next frame's aspect, see
    /// [`Headless::set_ortho_span`].
    ortho_span: Option<(f32, crate::OrthoAxis)>,
    /// The cursor over the view, in pixels of the last frame drawn, and that
    /// frame's size: the beta camera zooms towards what the cursor is over.
    cursor: Option<[f32; 2]>,
    size: (u32, u32),
    /// See [`Headless::set_frame_deadline`].
    deadline: Option<Instant>,
    /// What [`Headless::load`] downloaded with: replayed by [`Headless::reload`]
    /// so a command-bar edit keeps the same textures/materials/lights choice.
    toggles: Toggles,
    /// Built once here rather than by every reload: it parses the several-
    /// megabyte embedded API dump (see [`ReflectionDatabase::embedded`]), and
    /// an editor calling [`Headless::apply_changes`] once per keystroke
    /// cannot afford to pay that again and again.
    database: ReflectionDatabase,
    /// The scene/decor/lighting the current frame draws from, kept (not just
    /// borrowed into `Offscreen::new` and dropped) so
    /// [`Headless::apply_changes`] can recompute the one piece of it an edit
    /// touched instead of the whole place.
    loaded: Loaded,
    /// Whether skinned meshes may be posed on the GPU; see
    /// [`Headless::set_skins_on_gpu`].
    skinning_wanted: bool,
    /// What every instance of the DOM the scene was built from is to the
    /// picture, so a `Change::Removed`: a bare referent, its instance
    /// already gone, can still be taken out of the right pass; see
    /// [`Roles`].
    roles: Roles,
    /// Every asset the place's loads decoded so far, and the background pool
    /// that decodes the ones it has not seen, see [`Resident`]. Nothing on
    /// this struct ever waits on it: an asset that is not here yet is drawn as
    /// its fallback and swapped in when it lands (see [`Headless::tick`]).
    resident: Resident,
    /// References answered since the last swap-in, held until one is due.
    landed: Vec<rbx_assets::AssetRef>,
    /// When the last swap-in ran, so a cold load's few hundred assets cost a
    /// bounded number of rebuilds rather than one per tick they trickle in on.
    swapped: Instant,
    /// How long the last swap-in took, which is what spaces the next.
    swap_cost: std::time::Duration,
    /// Whether a swap-in has changed the resolved meshes since the host last
    /// took them, see [`Headless::pick_meshes_changed`].
    meshes_changed: bool,
    /// The last [`Headless::pick_meshes`] handed out, whose hit-test trees
    /// the next one takes over for every mesh the two share.
    picked: std::sync::Mutex<crate::pick::Meshes>,
    /// How many material layers the renderer's texture arrays actually hold.
    ///
    /// Not `scene.materials().layers()`: a single-part edit naming a material
    /// the place had not used adds a layer to the catalog there and then,
    /// while the arrays on the GPU are only ever resized by a rebuild. An
    /// instance written with a layer past this would sample past the end of
    /// them.
    uploaded_material_layers: usize,
    /// Asset-fetch/decode warnings from every [`Headless::load`]/
    /// [`Headless::reload`] so far, not yet claimed by
    /// [`Headless::drain_warnings`], an embedder (`rbxstudio`'s render
    /// thread) polls this instead of scraping stderr to surface them in its
    /// own UI.
    warnings: Vec<String>,
    /// See [`Headless::unavailable`].
    unavailable: Option<gpu::Unavailable>,
}

/// What a viewer that draws nothing loads: no texture or material pack.
fn undrawn_toggles() -> Toggles {
    Toggles {
        textures: false,
        materials: false,
        lights: true,
        clock_time: None,
        show_development_gui: false,
    }
}

/// The device a [`Headless`] is built on, when not one of its own.
enum On {
    /// Shared with others, or never drawn on: taken as it is.
    Given((wgpu::Device, wgpu::Queue)),
    /// A window's, which has to fit the place like one of its own does.
    #[cfg(not(target_arch = "wasm32"))]
    Window(wgpu::Device, wgpu::Queue),
}

/// wgpu's no-op device: no adapter, no driver, nothing drawn.
fn noop_device() -> (wgpu::Device, wgpu::Queue) {
    wgpu::Device::noop(&wgpu::DeviceDescriptor::default())
}

impl Headless {
    /// Parses `path` and uploads it to a GPU of its own.
    ///
    /// Returns with the place drawable and its assets still arriving: every
    /// decal, material pack and file mesh is asked for in the background and
    /// swapped in by [`Headless::tick`] as it lands, so the first frame is a
    /// scene of plain boxes under a default sky rather than a wait. That is
    /// what Roblox's own engine does, and it is the only shape that also
    /// answers the harder case, a keystroke naming an asset nobody has
    /// fetched, where there is no "before the window exists" left to hide a
    /// download in. `textures` off skips those requests entirely.
    ///
    /// The view opens orbiting the place's bounds and flies freely from there on
    /// the first input; [`Headless::open_at`] starts from a pose instead.
    pub fn load(path: &Path, textures: bool) -> Result<Self, String> {
        let dom = crate::load::read_place(path)?;
        Headless::from_dom(&dom, textures).map_err(|err| format!("{err} in {}", path.display()))
    }

    /// [`Headless::load`] for an editor, which has more to show than the
    /// picture: when no GPU can build the renderer (or building it panics),
    /// the place still opens, on wgpu's no-op device, and
    /// [`Headless::unavailable`] says why nothing is drawn.
    pub fn load_or_undrawn(path: &Path) -> Result<Self, String> {
        let dom = crate::load::read_place(path)?;
        Headless::from_dom_in(&dom, true, true)
            .map_err(|err| format!("{err} in {}", path.display()))
    }

    /// [`Headless::load`] on wgpu's no-op device: no adapter, no driver and
    /// no shader compiled, so it returns at once and draws nothing. For a
    /// host that never shows its place, where a real renderer only cost
    /// seconds (tens on a laptop GPU compiling every pipeline).
    pub fn load_undrawn(path: &Path) -> Result<Self, String> {
        let dom = crate::load::read_place(path)?;
        Headless::build(
            &dom,
            undrawn_toggles(),
            ReflectionDatabase::embedded(),
            View::default(),
            QualityLevel::MAX,
            Some(On::Given(noop_device())),
            false,
        )
        .map_err(|err| format!("{err} in {}", path.display()))
    }

    /// [`Headless::load`] for a tree already in memory, e.g. one plugin
    /// widget's GUI, drawn on its own with [`Headless::render_gui`].
    pub fn from_dom(dom: &WeakDom, textures: bool) -> Result<Self, String> {
        Headless::from_dom_in(dom, textures, false)
    }

    /// [`Headless::load_or_undrawn`] for a tree in memory, on one GPU device
    /// every caller shares (opened by the first): a test's Server and Player
    /// windows each draw their own peer's world without a device apiece.
    pub fn from_dom_shared(dom: &WeakDom) -> Result<Self, String> {
        Headless::shared(dom, &Resident::streaming)
    }

    /// [`Headless::from_dom_shared`] with every asset resolved through
    /// `resolver` (its cache first, then its fetcher) instead of the
    /// editor's: a test's images, with no real cache or network in reach.
    pub fn from_dom_shared_resolved(
        dom: &WeakDom,
        resolver: rbx_assets::AssetResolver,
    ) -> Result<Self, String> {
        let source = crate::assets::resolved(resolver);
        Headless::shared(dom, &|| Resident::fed_by(std::sync::Arc::clone(&source)))
    }

    /// [`Headless::from_dom_shared_resolved`] on a window's own device, for
    /// [`Headless::draw_frame`] to leave its pictures on.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_dom_in_window(
        dom: &WeakDom,
        resolver: rbx_assets::AssetResolver,
        gpu: &gpu::WindowGpu,
    ) -> Result<Self, String> {
        let toggles = Toggles {
            textures: true,
            materials: true,
            ..undrawn_toggles()
        };
        Headless::build_fed(
            dom,
            toggles,
            ReflectionDatabase::embedded(),
            View::default(),
            QualityLevel::MAX,
            Some(On::Window(gpu.device.clone(), gpu.queue.clone())),
            false,
            Resident::fed_by(crate::assets::resolved(resolver)),
        )
    }

    fn shared(dom: &WeakDom, resident: &dyn Fn() -> Resident) -> Result<Self, String> {
        static SHARED: std::sync::OnceLock<Option<(wgpu::Device, wgpu::Queue)>> =
            std::sync::OnceLock::new();
        let shared = SHARED.get_or_init(|| {
            let instance = gpu::instance();
            gpu::adapter(&instance, None)
                .and_then(|adapter| gpu::device(&adapter))
                .ok()
        });
        let Some(device) = shared.clone() else {
            return Headless::from_dom_fed(dom, true, true, resident);
        };
        let toggles = Toggles {
            textures: true,
            materials: true,
            ..undrawn_toggles()
        };
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            Headless::build_fed(
                dom,
                toggles,
                ReflectionDatabase::embedded(),
                View::default(),
                QualityLevel::MAX,
                Some(On::Given(device)),
                true,
                resident(),
            )
        }))
        .unwrap_or_else(|_| Headless::from_dom_fed(dom, true, true, resident))
    }

    /// [`Headless::from_dom`], opening undrawn when no GPU can draw if
    /// `or_undrawn` (see [`Headless::load_or_undrawn`]).
    fn from_dom_in(dom: &WeakDom, textures: bool, or_undrawn: bool) -> Result<Self, String> {
        Headless::from_dom_fed(dom, textures, or_undrawn, &Resident::streaming)
    }

    /// [`Headless::from_dom_in`] with its assets from `resident`.
    fn from_dom_fed(
        dom: &WeakDom,
        textures: bool,
        or_undrawn: bool,
        resident: &dyn Fn() -> Resident,
    ) -> Result<Self, String> {
        let toggles = Toggles {
            textures,
            materials: textures,
            ..undrawn_toggles()
        };
        let build = |device| {
            Headless::build_fed(
                dom,
                toggles,
                ReflectionDatabase::embedded(),
                View::default(),
                QualityLevel::MAX,
                device,
                or_undrawn,
                resident(),
            )
        };
        // An embedder builds this from a UI callback, where a panic aborts
        // the whole process instead of unwinding (any Win32 window message).
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(None))).unwrap_or_else(
            |_| {
                let reason = "the 3D renderer crashed building this place".to_owned();
                if !or_undrawn {
                    return Err(reason);
                }
                let mut headless = build(Some(On::Given(noop_device())))?;
                headless.unavailable = Some(gpu::Unavailable {
                    found: gpu::chosen_adapter().into_iter().collect(),
                    reason,
                });
                Ok(headless)
            },
        )
    }

    /// Why this place is not drawn, when no GPU could build its renderer:
    /// it was built on wgpu's no-op device instead, so everything but the
    /// picture still works. A host shows this where the picture would be.
    pub fn unavailable(&self) -> Option<&gpu::Unavailable> {
        self.unavailable.as_ref()
    }

    /// [`Headless::from_dom`] with the toggles, database and view given,
    /// at the default quality and calibration, no higher than level `cap`,
    /// on `device` or, without one, a GPU of its own: when none can draw,
    /// an error, or the no-op device if `or_undrawn` (see
    /// [`Headless::unavailable`]).
    fn build(
        dom: &WeakDom,
        toggles: Toggles,
        database: ReflectionDatabase,
        view: View,
        cap: u8,
        device: Option<On>,
        or_undrawn: bool,
    ) -> Result<Self, String> {
        let resident = Resident::streaming();
        Headless::build_fed(
            dom, toggles, database, view, cap, device, or_undrawn, resident,
        )
    }

    /// [`Headless::build`] with its assets from `resident`.
    #[allow(clippy::too_many_arguments)]
    fn build_fed(
        dom: &WeakDom,
        toggles: Toggles,
        database: ReflectionDatabase,
        view: View,
        cap: u8,
        device: Option<On>,
        or_undrawn: bool,
        mut resident: Resident,
    ) -> Result<Self, String> {
        let mut loaded = Loaded::from_dom(dom, &database, toggles, &mut resident)
            .map_err(|err| format!("nothing to show: {err}"))?;
        let mut warnings = loaded.take_warnings();
        if view.filters_scene() {
            warnings.extend(loaded.isolate(
                view.scene_roots(),
                &view.layer_hidden,
                view.isolated(),
                |at| dom.parent(at),
                &mut resident,
            ));
        }
        let roles = Roles::of_dom(dom, &database);

        let bounds = *loaded.world().scene.bounds();
        let uploaded_material_layers = loaded.scene().materials().layers();
        // A device handed in is shared or never drawn on (wgpu's no-op one
        // for a host that is never shown), so it doesn't walk down the
        // out-of-memory rungs: only a GPU of our own does.
        let mut unavailable = None;
        let built = match device {
            Some(On::Given(device)) => Err(device),
            #[cfg(not(target_arch = "wasm32"))]
            Some(On::Window(device, queue)) => Ok(Offscreen::fitted(
                (device, queue),
                loaded.world(),
                cap,
                &view,
            )?),
            None => match Offscreen::new(loaded.world(), cap, &view) {
                Err(why) if !or_undrawn => return Err(why.to_string()),
                built => built.map_err(|why| {
                    eprintln!("rbxview: drawing nothing: {why}");
                    unavailable = Some(why);
                    noop_device()
                }),
            },
        };
        let (offscreen, built, ceiling) = built.unwrap_or_else(|(device, queue)| {
            let rung = gpu::Rung::start(cap);
            let offscreen =
                Offscreen::on_device(device, queue, loaded.world(), &rung.profile(), &view);
            (offscreen, rung, cap)
        });
        let mut headless = Headless {
            gui_owed: false,
            unsent: 0,
            dressing: Default::default(),
            waiting: Default::default(),
            playing: false,
            remade: Default::default(),
            meshes_kept: 0,
            offscreen,
            quality: QualityLevel::Level(built.level),
            rung: gpu::Rung {
                level: ceiling,
                ..built
            },
            look_warmed: false,
            ooms: gpu::ooms(),
            calibration: crate::lighting::Calibration::default(),
            view,
            bounds,
            controller: Controller::new(Start::Orbit, &bounds, None, DEFAULT_SENSITIVITY),
            feel: CameraFeel::default(),
            input: Input::default(),
            start: Instant::now(),
            held: None,
            from: Viewpoint::Orbit(0.0),
            ortho_span: None,
            cursor: None,
            size: (0, 0),
            deadline: None,
            toggles,
            database,
            loaded,
            roles,
            resident,
            landed: Vec::new(),
            swapped: Instant::now(),
            swap_cost: std::time::Duration::ZERO,
            meshes_changed: false,
            picked: Default::default(),
            uploaded_material_layers,
            warnings,
            skinning_wanted: true,
            unavailable,
        };
        headless.sync_skinning();
        if headless.unavailable.is_none() && headless.resident.in_flight() > 0 {
            headless.offscreen.expect_sky();
        }
        Ok(headless)
    }

    /// Hands skinning to the GPU when the renderer can do it there (not on
    /// WebGL, which has no compute), then re-uploads every rig to match.
    fn sync_skinning(&mut self) {
        let on = self.skinning_wanted && self.skins_on_gpu_available();
        let keys = self.loaded.scene_mut().set_skins_on_gpu(on);
        if keys.is_empty() {
            return;
        }
        let resolved = self.loaded.scene().resolved_file_meshes();
        self.offscreen.with_renderer(|renderer, device, queue| {
            renderer.refresh_meshes(device, queue, resolved, &keys)
        });
    }

    fn skins_on_gpu_available(&mut self) -> bool {
        self.offscreen
            .with_renderer(|renderer, _, _| renderer.skins_on_gpu())
    }

    /// Whether skinned meshes are posed by a compute pass on the GPU (true
    /// wherever the device has compute shaders) rather than deformed on the
    /// CPU.
    pub fn skins_on_gpu(&mut self) -> bool {
        self.skinning_wanted && self.skins_on_gpu_available()
    }

    /// Poses skinned meshes on the CPU even where the GPU could (`false`),
    /// or hands them back to the GPU (`true`, the default), for comparing
    /// the two paths. Lasts across reloads.
    pub fn set_skins_on_gpu(&mut self, on: bool) {
        self.skinning_wanted = on;
        self.sync_skinning();
    }

    /// Rebuilds every render input from a DOM already in memory, a file on
    /// disk plays no part, keeping the current camera pose and quality
    /// level exactly as they were. What [`Headless::apply_changes`] falls
    /// back to for the few edits it names in [`crate::Rebuild`], and what a
    /// host with no change log to offer calls.
    ///
    /// The whole scene is re-derived from the DOM rather than patched, which
    /// is the one answer that is right whatever the edit did; neither the
    /// assets nor the GPU are started over for it. Every asset the place
    /// already decoded is answered from memory (see [`Resident`]), and the
    /// device, its pipelines and every upload the new scene names the same
    /// asset for, material packs, sky, decal images, file meshes, effect
    /// textures, stay where they are (see `renderer::rebuild`). An asset the
    /// place never showed before is asked for rather than waited for, exactly
    /// as at load: a reload never blocks on the network either.
    pub fn reload(&mut self, dom: &WeakDom) -> Result<(), String> {
        // All of `dom` is drawn from here on.
        self.waiting = Default::default();
        self.remade.clear();
        let ground = self.loaded.scene_mut().take_terrain();
        let mut loaded = Loaded::from_dom_on(
            dom,
            &self.database,
            self.toggles,
            &mut self.resident,
            ground,
        )?;
        self.warnings.extend(loaded.take_warnings());
        // The scene is new and knows nothing of an isolation; the roots are
        // `self.view`'s, and the DOM is right here to place every part
        // against them before anything is uploaded.
        if self.view.filters_scene() {
            let warnings = loaded.isolate(
                self.view.scene_roots(),
                &self.view.layer_hidden,
                self.view.isolated(),
                |at| dom.parent(at),
                &mut self.resident,
            );
            self.warnings.extend(warnings);
        }
        let bounds = *loaded.world().scene.bounds();

        let start = match self.from {
            Viewpoint::Orbit(_) => Start::Orbit,
            Viewpoint::Free(pose) => Start::Pose(pose),
        };
        // `self.view`, not a fresh one: the selection outline, the gizmo and
        // the projection mode are not rebuilt from the DOM, and this is the
        // copy of them the rebuild is put back into.
        self.offscreen.reload(loaded.world(), &self.view);
        let mut controller = Controller::new(
            start,
            &bounds,
            Some(self.controller.speed()),
            DEFAULT_SENSITIVITY,
        );
        controller.set_feel(self.feel);
        controller.adopt(&self.controller, None);
        self.controller = controller;
        self.bounds = bounds;
        self.uploaded_material_layers = loaded.scene().materials().layers();
        self.loaded = loaded;
        self.roles = Roles::of_dom(dom, &self.database);
        self.sync_skinning();
        Ok(())
    }

    /// Opens the view standing at `eye` and looking toward `look_at`, both in
    /// studs, at `fov_degrees`, and flies on from there, what a host opening a
    /// place at its own `Camera` uses. Nothing orbits afterwards.
    ///
    /// An orthographic view keeps its zoom: a game camera moved every frame
    /// in Play stays at its `OrthographicSize`, whatever the distance
    /// between `eye` and `look_at`.
    pub fn open_at(&mut self, eye: [f32; 3], look_at: [f32; 3], fov_degrees: f32) {
        let mut pose = camera::look_at_pose(Vec3::from(eye), Vec3::from(look_at));
        pose.fov_degrees = fov_degrees;
        if let (true, Viewpoint::Free(current)) = (self.view.orthographic, self.from) {
            pose.ortho_scale = current.ortho_scale;
        }
        let mut controller =
            Controller::new(Start::Pose(pose), &self.bounds, None, DEFAULT_SENSITIVITY);
        controller.set_feel(self.feel);
        controller.adopt(
            &self.controller,
            Some(Vec3::from(eye).distance(Vec3::from(look_at))),
        );
        self.controller = controller;
        self.from = Viewpoint::Free(pose);
    }

    /// Focus and the View Selector's jumps: with Studio's beta camera the
    /// view glides there and then orbits `look_at`; the classic camera snaps,
    /// as [`Headless::open_at`] does.
    pub fn focus_on(&mut self, eye: [f32; 3], look_at: [f32; 3]) {
        let fov = self.view_pose().fov_degrees;
        let mut pose = camera::look_at_pose(Vec3::from(eye), Vec3::from(look_at));
        pose.fov_degrees = fov;
        if let Viewpoint::Free(current) = self.from {
            pose.ortho_scale = current.ortho_scale;
        }
        let depth = Vec3::from(eye).distance(Vec3::from(look_at));
        if !self.controller.frame(pose, depth) {
            self.open_at(eye, look_at, fov);
        }
    }

    /// Where the cursor is over the view, in pixels of the last frame drawn,
    /// or `None` once it leaves.
    pub fn set_cursor(&mut self, cursor: Option<[f32; 2]>) {
        self.cursor = cursor;
    }

    /// The beta camera's speed multiplier, Studio's "2.00x", or `None` while
    /// the classic camera or the beta's FPS mode flies.
    pub fn speed_multiplier(&self) -> Option<f32> {
        self.controller.multiplier()
    }

    /// Redraws every following frame at `level`, leaving the camera and the place
    /// itself alone.
    ///
    /// Cheap enough to do between two frames: the images, meshes and instance
    /// buffers a place uploaded are level-independent, so only the bind groups
    /// that view them, the shadow map and, where the sample count changes, the
    /// surface pipelines are rebuilt. Setting the level it is already at costs
    /// nothing.
    ///
    /// Never above the level the place fit in GPU memory at. After the GPU
    /// ran out of memory, a change of level rebuilds everything rather than
    /// re-viewing what may be invalid (see [`Headless::recover`]).
    pub fn set_quality(&mut self, level: QualityLevel) {
        gpu::prefer_level(level);
        if self.ooms != gpu::ooms() {
            self.quality = level;
            self.recover();
            return;
        }
        let before = self.drawn_level();
        self.quality = level;
        if self.drawn_level() != before {
            let profile = self.profile();
            self.offscreen.set_quality(&profile);
            // Once per change, manual or automatic: the level decides how
            // Neon glows, and a tester's report needs both.
            eprintln!(
                "rbxview: drawing at Level{:02}, Neon glow {}",
                self.drawn_level(),
                profile.neon_glow
            );
        }
    }

    fn drawn_level(&self) -> u8 {
        self.quality.resolved().min(self.rung.level)
    }

    /// The drawn level's profile under the calibrated band ends.
    fn profile(&self) -> crate::quality::QualityProfile {
        self.rung.limit(
            QualityLevel::Level(self.drawn_level()).profile_in(&self.calibration.quality_bands),
        )
    }

    /// Steps one [`gpu::Rung`] down after the GPU ran out of memory outside a
    /// build (a level switch, a bigger frame, assets landing), and makes again
    /// everything that may have been left invalid: the frame targets, the
    /// shadow maps and every bind group viewing them (through the level
    /// switch), then the material arrays at the smaller size (through the
    /// rebuild). One rung per call: running out again moves [`gpu::ooms`],
    /// and the next frame steps on down.
    fn recover(&mut self) {
        self.ooms = gpu::ooms();
        let from = gpu::Rung {
            level: self.drawn_level(),
            lean: gpu::lean().max(self.rung.lean),
            ..self.rung
        };
        let Some(rung) = from.step_down() else {
            eprintln!("rbxview: out of GPU memory even at {from}, nothing smaller to try");
            return;
        };
        eprintln!("rbxview: ran out of GPU memory, rebuilding at {rung}");
        rung.apply();
        self.rung = rung;
        self.offscreen.drop_targets();
        self.offscreen.set_quality(&self.profile());
        self.offscreen.release();
        // Edits and joins since the last whole swap-in painted their faces
        // on the GPU alone.
        self.loaded.resolve_decor(&mut self.resident);
        self.offscreen.reload(self.loaded.world(), &self.view);
        self.offscreen.release();
        self.sync_skinning();
    }

    /// Recalibrates the renderer's tuned constants (see
    /// [`crate::Calibration`]); the next frame draws with them. Band ends that
    /// are not [`crate::valid_band_ends`] fall back to the tuned ones.
    pub fn set_calibration(&mut self, mut calibration: crate::lighting::Calibration) {
        if !crate::quality::valid_band_ends(&calibration.quality_bands) {
            calibration.quality_bands = crate::quality::TUNED_BAND_ENDS;
        }
        let bands_changed = calibration.quality_bands != self.calibration.quality_bands;
        self.calibration = calibration;
        self.offscreen.set_calibration(calibration);
        if bands_changed {
            self.offscreen.set_quality(&self.profile());
        }
    }

    /// The level Automatic quality opens at on a machine it knows nothing
    /// about but the GPU: the top one, but on a GPU sure to be weak.
    pub fn opening_level(&self) -> u8 {
        gpu::opening_level()
    }

    /// The level drawn: what [`Headless::set_quality`] last set, or lower
    /// where the GPU had no memory for it.
    pub fn quality(&self) -> QualityLevel {
        QualityLevel::Level(self.drawn_level())
    }

    /// Swaps the viewport's main camera between perspective and orthographic
    /// (parallel) projection, leaving its position/yaw/pitch and the
    /// WASD/mouse-look controller untouched, see `Camera::with_orthographic`.
    /// Resyncs the free camera's orthographic zoom to a reasonable starting
    /// guess the moment orthographic switches on (see
    /// `Controller::sync_ortho_scale`); the mouse wheel takes over from there.
    pub fn set_orthographic(&mut self, orthographic: bool) {
        if orthographic == self.view.orthographic {
            return;
        }
        self.view.set_orthographic(orthographic);
        if orthographic {
            self.controller.sync_ortho_scale(&self.bounds);
        }
        self.offscreen.set_orthographic(orthographic);
    }

    /// Draws the place with flat, shadowless light and none of its local
    /// lights, or with its own `Lighting` again: the editor's Fullbright
    /// view. The place is not touched, and an isolated view keeps its own
    /// neutral light. Read on the next frame.
    pub fn set_fullbright(&mut self, fullbright: bool) {
        self.view.fullbright = fullbright;
        self.offscreen.set_fullbright(fullbright);
    }

    /// Zooms the orthographic view to span `size` studs along `axis`, a
    /// place's `Camera.OrthographicSize` and `OrthographicMode`. Applied at
    /// the next frame, the first one whose aspect is known.
    pub fn set_ortho_span(&mut self, size: f32, axis: crate::OrthoAxis) {
        if size.is_finite() && size > 0.0 {
            self.ortho_span = Some((size, axis));
        }
    }

    /// Whether the orthographic view is the place camera's own, which Studio
    /// clips at the eye and draws over a near-flat sky (the sky along the
    /// look vector); the editor's own toggle keeps the whole sky behind it.
    pub fn set_place_orthographic(&mut self, place: bool) {
        self.offscreen.set_place_orthographic(place);
    }

    /// The projection mode [`Headless::set_orthographic`] last set.
    pub fn orthographic(&self) -> bool {
        self.view.orthographic
    }

    /// Draws only the instances under `roots` (and the roots themselves) on a
    /// plain backdrop, or everything again with `None`: the Animation
    /// Editor's view of one rig, the way Blender's animation workspace shows
    /// a lone armature rather than the whole scene.
    ///
    /// While isolated, only the parts, meshes, unions and the decals,
    /// textures and `SurfaceAppearance`s on them that stand under a root are
    /// drawn or cast a shadow; everything else in `Workspace` is neither
    /// drawn nor hit by a [`crate::pick::parts_along`] test made through
    /// [`Headless::pick_meshes`]. Terrain and its water, the sky, clouds,
    /// atmosphere and fog, the place's lights and post effects, beams,
    /// trails, particles, adornments and every GUI are left out whether
    /// under a root or not, and the rig is lit by a fixed neutral key (see
    /// `Lighting::neutral`) over [`crate::ISOLATION_BACKDROP`].
    ///
    /// Every instance keeps its `Ref`: selection, hover, the gizmo and
    /// [`Headless::apply_changes`] work on the real place exactly as before,
    /// and an edit under a root, a pose moving the rig's parts sixty times
    /// a second, a part added or removed, is patched in place like any
    /// other. The isolation survives [`Headless::reload`] and every asset
    /// landing; `None` restores exactly the picture a never-isolated view
    /// would draw.
    ///
    /// Setting it rebuilds the GPU batches once (the same rebuild an asset
    /// landing costs). Setting the roots it already has costs nothing. The
    /// host has to force a frame afterwards, and take
    /// [`Headless::pick_meshes`] again: [`Headless::pick_meshes_changed`]
    /// reports true.
    pub fn set_isolation(&mut self, roots: Option<Vec<Ref>>) {
        if roots == self.view.isolation {
            return;
        }
        self.view.set_isolation(roots);
        let roles = &self.roles;
        let warnings = self.loaded.isolate(
            self.view.scene_roots(),
            &self.view.layer_hidden,
            self.view.isolated(),
            |at| roles.get(at).and_then(|known| known.parent),
            &mut self.resident,
        );
        self.warnings.extend(warnings);
        self.offscreen.reload(self.loaded.world(), &self.view);
        self.meshes_changed = true;
    }

    /// Draws only `only` (and what hangs under it) when set, and never
    /// `hidden` or anything beneath it: the editor's layer visibility.
    /// Unlike [`Headless::set_isolation`] it keeps the place's own sky,
    /// lighting and backdrop; an animation isolation's roots win over `only`
    /// while both are set. Setting what is already set costs nothing;
    /// otherwise the host forces a frame and re-takes
    /// [`Headless::pick_meshes`], as after `set_isolation`.
    pub fn set_layer_filter(&mut self, only: Option<Vec<Ref>>, hidden: Vec<Ref>) {
        if only == self.view.layer_only && hidden == self.view.layer_hidden {
            return;
        }
        self.view.set_layer_filter(only, hidden);
        let roles = &self.roles;
        let warnings = self.loaded.isolate(
            self.view.scene_roots(),
            &self.view.layer_hidden,
            self.view.isolated(),
            |at| roles.get(at).and_then(|known| known.parent),
            &mut self.resident,
        );
        self.warnings.extend(warnings);
        self.offscreen.reload(self.loaded.world(), &self.view);
        self.meshes_changed = true;
    }

    /// Whether [`Headless::set_isolation`] last isolated some roots.
    pub fn isolation(&self) -> bool {
        self.view.isolated()
    }

    pub fn input(&mut self, event: CameraInput) {
        self.input.apply(event);
    }

    /// Outlines what `selected` covers in the viewport, a slice so a
    /// multi-select has somewhere to grow into. Each entry names an instance
    /// and the parts it stands for, resolved by the host against its own DOM
    /// (`crate::pick::Selected`): a `Model` or a `Folder` has no placement to
    /// outline itself, so what is drawn for one is the box around the parts
    /// beneath it, and only a container with none of those draws nothing.
    ///
    /// A host with an idle-skipping render loop (see `Headless::tick`) still
    /// has to force one frame after this: the camera has not moved, but the
    /// picture has.
    pub fn set_selection(&mut self, selected: &[Selected]) {
        self.view.select(selected);
        self.offscreen.set_selection(selected, self.loaded.scene());
    }

    /// Whether scene geometry standing in front of the selection hides its
    /// outline. `false` by default: the box is a control the user is acting
    /// on rather than scenery, so it shows through whatever it is behind,
    /// see `renderer::selection`. Same idle-skipping caveat as
    /// [`Headless::set_selection`]: nothing moved, but the picture changed.
    pub fn set_selection_occluded(&mut self, occluded: bool) {
        if occluded == self.view.selection_occluded {
            return;
        }
        self.view.set_selection_occluded(occluded);
        self.offscreen
            .set_selection_occluded(occluded, self.loaded.scene());
    }

    /// Whether [`Headless::set_selection_occluded`] last asked for an
    /// occluded selection box.
    pub fn selection_occluded(&self) -> bool {
        self.view.selection_occluded
    }

    /// Outlines whatever `BasePart` the cursor is over, distinctly from the
    /// selection outline above, Studio's "about to click" cue. `None` clears
    /// it. Unlike `set_selection`, the caller is expected to have already
    /// resolved this down to a `BasePart` referent (or nothing) rather than
    /// walking up to an enclosing `Model`: there is no click here to apply
    /// Studio's "select the model" convention to, only a cursor position.
    ///
    /// Same idle-skipping caveat as `set_selection`: force a frame afterwards
    /// if the host's render loop only draws on camera movement.
    pub fn set_hover(&mut self, selected: Vec<Selected>) {
        self.view.set_hover(selected.clone());
        self.offscreen.set_hover(selected, self.loaded.scene());
    }

    /// Tints every part in `bins` its bin's colour, the Performance view's
    /// heatmap (see [`crate::perf`]), or clears the tint with an empty list.
    /// Nothing about the place changes; same idle-skipping caveat as
    /// [`Headless::set_hover`].
    pub fn set_heat(&mut self, bins: Vec<crate::perf::HeatBin>) {
        if self.view.heat == bins {
            return;
        }
        self.offscreen.set_heat(&bins, self.loaded.scene());
        self.view.heat = bins;
    }

    /// Recolours the editor cues, the selection and hover silhouettes and
    /// boxes, and the preview's ghost boxes, from linear RGB plus alpha. A
    /// no-op when `colors` equals what is already set; otherwise only the
    /// pipelines that draw those cues are rebuilt.
    ///
    /// Same idle-skipping caveat as `set_hover`: force a frame afterwards if
    /// the host's render loop only draws on camera movement.
    pub fn set_overlay_colors(&mut self, colors: crate::OverlayColors) {
        if self.view.overlay == colors {
            return;
        }
        self.view.set_overlay(colors);
        self.offscreen
            .set_overlay_colors(colors, self.loaded.scene());
    }

    /// Draws ghost boxes where a tool being configured would put things,
    /// the Align tool's live preview (`studio/align-tool.md`: "dynamically
    /// previewing the point of alignment before confirming"). An empty
    /// list clears them, which is what closing the tool sends.
    ///
    /// Plain world matrices rather than anything read out of the DOM: the
    /// whole point is a placement no instance has yet.
    pub fn set_preview(&mut self, boxes: Vec<glam::Mat4>) {
        self.offscreen.set_preview(&boxes);
        self.view.set_preview(boxes);
    }

    /// An editor's terrain edit still in progress, shown at once: the chunks
    /// it changed, as whole chunks (`None` for emptied), put straight into
    /// the scene's grid and re-meshed, no `SmoothGrid` encode, snapshot or
    /// decode per step of a brush stroke. The finished write still arrives
    /// through [`Headless::apply_changes`], and finds these already in
    /// place. A material the place never drew shows as plastic until then,
    /// when the reload that fetches its pack runs.
    pub fn preview_terrain(
        &mut self,
        chunks: Vec<(
            rbx_terrain::ChunkKey,
            Option<std::sync::Arc<rbx_terrain::Cells>>,
        )>,
    ) {
        let Some(keys) = self.loaded.scene_mut().preview_terrain(chunks) else {
            return;
        };
        let scene = self.loaded.scene();
        let (terrain, catalog) = (scene.terrain(), scene.materials());
        self.offscreen.with_renderer(|renderer, device, queue| {
            renderer.sync_terrain(device, queue, (terrain, catalog), &keys)
        });
    }

    /// Draws world-space line segments over the scene, Studio's light
    /// guides (see [`crate::light_guides`]), an editor's dragger guides.
    /// Replaces every segment sent before on `layer` alone: each source of
    /// lines has a layer of its own, so one that changes every mouse move
    /// never re-uploads another that has not. An empty list clears the
    /// layer. Kept across a reload like the selection is.
    pub fn set_lines(&mut self, layer: usize, segments: Vec<Segment>) {
        self.offscreen.set_lines(layer, &segments);
        self.view.set_lines(layer, segments);
    }

    /// Fills flat world-space quads under the lines, a heat map's cells.
    /// Layered, replaced, cleared and kept across a reload exactly like
    /// [`Headless::set_lines`]; drawn before every layer's lines.
    pub fn set_fills(&mut self, layer: usize, fills: Vec<Fill>) {
        self.offscreen.set_fills(layer, &fills);
        self.view.set_fills(layer, fills);
    }

    /// Draws the transform tool's axis draggers over the selected part, or
    /// hides them again with `None`: Studio's Select tool, where there is
    /// nothing to drag.
    ///
    /// Where the handles land is worked out per frame from the selection and
    /// the live camera (see `renderer::Renderer::handles`), so this only has
    /// to be called when the tool or its world/local setting changes, not as
    /// the camera moves. The embedder hit-tests the cursor against the same
    /// geometry through [`crate::gizmo`].
    /// Lays the `ScreenGui` overlay out as a `screen`-pixel device's screen
    /// and draws it scaled onto each frame, whatever size that is: an editor
    /// emulating the device a GUI was designed for, in a view of its own
    /// size. `None` goes back to laying it out at the frame's size.
    /// [`Headless::gui_scroll_target`] keeps taking points in the frame's
    /// pixels either way.
    pub fn set_gui_screen(&mut self, screen: Option<(u32, u32)>) {
        self.offscreen
            .with_renderer(|renderer, _, _| renderer.set_gui_screen(screen));
    }

    /// Lays the `ScreenGui` overlay out in points, `scale` frame pixels
    /// each (the display's scale factor), when no screen is emulated: what
    /// a game's `AbsoluteSize` and mouse read, so its GUI draws where it is
    /// clicked at any scale.
    pub fn set_gui_scale(&mut self, scale: f32) {
        self.offscreen
            .with_renderer(|renderer, _, _| renderer.set_gui_scale(scale));
    }

    /// The safe-area insets of the device [`Headless::set_gui_screen`]
    /// emulates, in its pixels: every `ScreenGui` whose `ScreenInsets` is
    /// not `None` lays its children out clear of them.
    pub fn set_gui_safe_insets(&mut self, insets: crate::SafeInsets) {
        self.offscreen
            .with_renderer(|renderer, _, _| renderer.set_gui_safe_insets(insets));
    }

    /// Draws every GUI text pseudo-localized, on the overlay and on every
    /// canvas, each text object that no longer fits marked; `None` draws the
    /// text as written. Display-only, nothing reaches the place.
    pub fn set_pseudo_locale(&mut self, locale: Option<crate::PseudoLocale>) {
        self.offscreen
            .with_renderer(|renderer, _, _| renderer.set_pseudo_locale(locale));
    }

    /// Draws every `AutoLocalize` GUI text the place's `LocalizationTable`s
    /// translate in the player's language (the Escape menu's Game
    /// Language), `None` as written. Display-only.
    pub fn set_translations(&mut self, translations: Option<std::sync::Arc<crate::Translations>>) {
        self.offscreen
            .with_renderer(|renderer, _, _| renderer.set_translations(translations));
    }

    /// Draws a `TextBox` as it is typed in, selection, scroll and all, from
    /// the next [`Headless::render_gui`] on; `None` draws every box plainly.
    pub fn set_gui_text_edit(&mut self, edit: Option<crate::GuiTextEdit>) {
        self.offscreen
            .with_renderer(|renderer, _, _| renderer.set_gui_text_edit(edit));
    }

    /// Where the last [`Headless::render_gui`] put the edited `TextBox`'s
    /// characters, for the host to place the caret and hit-test clicks.
    pub fn gui_text_map(&mut self) -> Option<crate::GuiTextMap> {
        self.settle_gui();
        self.offscreen
            .with_renderer(|renderer, _, _| renderer.gui_text_map())
    }

    /// The overlay's text objects that overflow under the pseudo locale, as
    /// last drawn, in paint order.
    pub fn gui_overflows(&mut self) -> Vec<Ref> {
        self.settle_gui();
        self.offscreen
            .with_renderer(|renderer, _, _| renderer.gui_overflows(false).to_vec())
    }

    /// Shows or hides the `ScreenGui` overlay (Studio's View > UI); the
    /// `BillboardGui`/`SurfaceGui` canvases are scene content and stay.
    pub fn set_screen_gui_shown(&mut self, shown: bool) {
        self.offscreen
            .with_renderer(|renderer, _, _| renderer.set_screen_gui_shown(shown));
    }

    pub fn set_gizmo(&mut self, gizmo: Option<Gizmo>) {
        self.view.set_gizmo(gizmo);
        self.offscreen.set_gizmo(gizmo);
    }

    /// The `ScreenGui` `ScrollingFrame` the mouse wheel over `point`: in
    /// pixels of the last frame drawn, would scroll along `axis` (0 across,
    /// 1 down), with how far its `CanvasPosition` can go. The innermost
    /// frame under the point whose canvas overflows its window on that axis;
    /// `None` over anything else, which is what leaves the wheel to the
    /// camera. Only the screen overlay is tested: a `SurfaceGui`/
    /// `BillboardGui` canvas has no cursor in pixels to test against.
    ///
    /// Scrolling it is the host's job: it writes `CanvasPosition` and hands
    /// the change back through [`Headless::apply_changes`], and the next
    /// frame lays the overlay out again.
    pub fn gui_scroll_target(&self, point: [f32; 2], axis: usize) -> Option<ScrollTarget> {
        self.offscreen.renderer().gui_scroll_target(point, axis)
    }

    /// Draws one `ScreenGui` on its own, enabled or not, laid out against a
    /// `width`×`height` screen (a `BillboardGui`/`SurfaceGui` at its own
    /// canvas size instead), over a flat `backdrop` (encoded sRGB) with no
    /// scene behind it: an editor's 2D canvas, through the very layout and
    /// painter the overlay uses. Synchronous, unlike
    /// [`Headless::render_frame`]: call it when the tree changed, not every
    /// frame.
    pub fn render_gui(
        &mut self,
        screen: Ref,
        (width, height): (u32, u32),
        backdrop: [f32; 3],
    ) -> Result<GuiCanvas, String> {
        self.render_gui_raster(screen, (width, height), backdrop, None)
    }

    /// [`Headless::render_gui`] for an editor zoomed into the canvas: the
    /// layout is the same `width`×`height` one, but only `raster`'s region of
    /// it is drawn, `raster.scale` pixels per GUI pixel, so text, corners and
    /// strokes come out sharp at the zoom instead of a 1:1 picture blown up.
    /// The region is kept inside the canvas and the scale capped so no side
    /// of the picture passes 8192 pixels; `GuiCanvas::raster` says what came
    /// of it. `None` draws the whole canvas at 1:1.
    pub fn render_gui_raster(
        &mut self,
        screen: Ref,
        (width, height): (u32, u32),
        backdrop: [f32; 3],
        raster: Option<crate::GuiRaster>,
    ) -> Result<GuiCanvas, String> {
        self.settle_gui();
        self.offscreen
            .gui_canvas((width, height), screen, backdrop, raster)
    }

    /// Whether a `ParticleEmitter2D` is moving: a [`Headless::render_gui`]
    /// canvas is then owed a frame every tick, not only on change.
    pub fn gui_animating(&self) -> bool {
        self.offscreen.renderer().gui_animating()
    }

    /// The next [`Headless::render_gui`] shows the same particles as the
    /// last one rather than moving them on: for a canvas drawn twice over
    /// two backdrops.
    pub fn hold_gui_particles(&mut self) {
        self.offscreen.renderer_mut().hold_gui_particles();
    }

    /// Draws one `ViewportFrame`'s content on its own at `width`×`height`
    /// the same bake the GUI paints it from, through its `CurrentCamera`
    /// (or saved pose), laid over the frame's background (unless
    /// `background` is off) and `backdrop` (encoded sRGB) with its
    /// `ImageColor3`/`ImageTransparency`: for an
    /// editor that shows the frame larger than it sits on its screen. Tightly
    /// packed RGBA8 (sRGB) rows. An error when no laid-out tree holds
    /// `frame`. Synchronous, like [`Headless::render_gui`].
    pub fn render_viewport_frame(
        &mut self,
        frame: Ref,
        (width, height): (u32, u32),
        backdrop: [f32; 3],
        background: bool,
    ) -> Result<Vec<u8>, String> {
        self.settle_gui();
        self.offscreen
            .viewport_frame((width, height), frame, backdrop, background)
    }

    /// Advances the camera by `dt` and reports whether the next frame would
    /// differ from the last: the view moved, or an asset landed and was swapped
    /// into the picture. A camera at rest over a place whose assets are all in
    /// returns `false` every tick, so an untouched view costs no render and no
    /// readback at all.
    ///
    /// This is also the one place a background fetch is ever collected, see
    /// `Headless::take_landed_assets`. A host that stops ticking stops
    /// streaming, which is the right way round: a viewport nobody is looking
    /// at has nothing to swap anything into.
    pub fn tick(&mut self, dt: Duration) -> bool {
        let ahead = self.wheel_ahead();
        let cursor = self.cursor_room();
        self.controller
            .set_view(cursor, (self.size.1 > 0).then_some(self.size.1 as f32));
        let from = self.controller.update(
            &mut self.input,
            dt,
            self.start.elapsed(),
            &self.bounds,
            self.view.orthographic,
            ahead,
        );
        let moved = from != self.from;
        self.from = from;
        // Not `||`: the assets have to be collected whether the camera moved
        // or not, and short-circuiting would leave them waiting for a tick
        // that happens to be still. Nothing is drawn without a GPU, so
        // nothing ever differs then: a host waits instead of spinning.
        (moved | self.take_landed_assets()) && self.unavailable.is_none()
    }

    /// The surface straight ahead of the eye while a wheel notch waits to
    /// dolly in: only then, it costs a ray against every part.
    fn wheel_ahead(&self) -> Option<f32> {
        if self.input.wheel_notches() <= 0.0 {
            return None;
        }
        let pose = self.pose()?;
        let ray = crate::pick::Ray::new(pose.position, pose.basis().0);
        self.loaded.scene().distance_ahead(ray)
    }

    /// The ray under the cursor and what it meets, only while a wheel notch
    /// or an orbit point waits for it: it costs a ray against every part.
    fn cursor_room(&self) -> Option<crate::controller::Cursor> {
        if !self.input.wants_cursor() {
            return None;
        }
        let (pose, cursor) = (self.pose()?, self.cursor?);
        let extent = glam::Vec2::new(self.size.0 as f32, self.size.1 as f32);
        if extent.x <= 0.0 || extent.y <= 0.0 {
            return None;
        }
        let projection = pose.view_projection(self.view.orthographic, extent.x / extent.y);
        let ray = crate::pick::ray_through(
            projection,
            crate::pick::ndc_of(glam::Vec2::from(cursor), extent),
        );
        let hit = self
            .loaded
            .scene()
            .distance_ahead(ray)
            .map(|distance| ray.at(distance));
        Some(crate::controller::Cursor {
            direction: ray.direction,
            hit,
        })
    }

    /// Whether the picture moves on its own, with no input and no edit: a
    /// `ForceField`, `Beam`, `Trail` or particle is on screen, or textures are
    /// still being uploaded a few per frame. A host that draws only when
    /// [`Headless::tick`] reports a change keeps drawing while this holds.
    pub fn animating(&self) -> bool {
        self.unavailable.is_none() && self.offscreen.animating()
    }

    /// How the free camera responds to the mouse and the keys, from now on.
    pub fn set_camera_feel(&mut self, feel: CameraFeel) {
        self.feel = feel;
        self.controller.set_feel(feel);
    }

    /// The flight speed in studs per second, for a host that shows it the way
    /// the windowed viewer shows it in its title bar.
    pub fn speed(&self) -> f32 {
        self.controller.speed()
    }

    /// The current free-flight pose, for a host that mirrors it somewhere the
    /// renderer itself never writes to (`rbxstudio`'s DOM sync). `None` while
    /// the view is still auto-orbiting with no pose of its own, see
    /// [`Headless::load`]'s doc comment for when that ends.
    pub fn pose(&self) -> Option<Pose> {
        match self.from {
            Viewpoint::Free(pose) => Some(pose),
            Viewpoint::Orbit(_) => None,
        }
    }

    /// The camera this frame is drawn from as a free-flight pose, an
    /// auto-orbit included: what is on screen, for a host that saves the view
    /// or unprojects a click against it.
    pub fn view_pose(&self) -> Pose {
        match self.from {
            Viewpoint::Free(pose) => pose,
            Viewpoint::Orbit(yaw) => camera::Camera::orbit_pose(&self.bounds, yaw),
        }
    }

    /// Returns and clears every asset-fetch/decode warning collected by
    /// [`Headless::load`]/[`Headless::reload`] since the last call, an
    /// embedder with nowhere better to look than the return value polls this
    /// instead of scraping stderr. Empty most of the time (nothing failed, or
    /// nothing failed since the last poll), which costs nothing beyond an
    /// empty `Vec`'s allocation-free drop.
    pub fn drain_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.warnings)
    }

    /// The font families no source has, whose text is set in another one,
    /// as `rbxasset://` references, see `Loaded::missing_fonts`.
    pub(crate) fn missing_fonts(&self) -> Vec<String> {
        let mut families: Vec<String> = Vec::new();
        for face in self.loaded.missing_fonts() {
            let family = crate::assets::describe(&face.family);
            if !families.contains(&family) {
                families.push(family);
            }
        }
        families
    }

    /// Every file mesh the current scene resolved, for a hit test against
    /// the triangles actually drawn, see [`crate::pick::parts_along`]. A
    /// handle onto the renderer's own copies rather than a duplicate of them,
    /// so an embedder can pass it to another thread for the cost of a few
    /// reference counts. Changes when the scene is rebuilt
    /// ([`Headless::load`]/[`Headless::reload`]) and when an asset lands and
    /// is swapped in, see [`Headless::pick_meshes_changed`], which is how a
    /// host notices the second of those without a command having been applied.
    pub fn pick_meshes(&self) -> crate::pick::Meshes {
        let mut picked = self.picked.lock().unwrap_or_else(|e| e.into_inner());
        *picked = crate::pick::Meshes::after(self.loaded.scene(), &picked);
        picked.clone()
    }

    /// Whether a landed asset has changed the geometry a click is tested
    /// against since the last call, and clears that. A host that holds only a
    /// handle onto [`Headless::pick_meshes`] has to take the new one, or a
    /// click on a mesh that has just streamed in would be tested against a set
    /// that did not have it.
    /// Stops the clock every animated surface (water, ForceField, clouds,
    /// particles) is drawn at, at `at` seconds in, or lets it run again on
    /// `None`: two runs that must draw the very same pixels hold it at the
    /// same instant.
    pub fn hold_clock(&mut self, at: Option<Duration>) {
        self.held = at;
    }

    fn clock(&self) -> Duration {
        self.held.unwrap_or_else(|| self.start.elapsed())
    }

    /// The scene geometry the frames drawn on this thread since the last
    /// call submitted (draw calls and triangles), and starts counting again:
    /// what a culling change is measured by.
    pub fn take_submitted(&self) -> crate::Submitted {
        crate::renderer::submitted::take()
    }

    /// Bytes the GPU allocator holds for this renderer's device (buffers
    /// and textures), where the backend reports it (Vulkan, D3D12, Metal).
    pub fn gpu_allocated(&mut self) -> Option<u64> {
        self.offscreen.with_renderer(|_, device, _| {
            device
                .generate_allocator_report()
                .map(|report| report.total_allocated_bytes)
        })
    }

    pub fn pick_meshes_changed(&mut self) -> bool {
        std::mem::take(&mut self.meshes_changed)
    }

    /// How many recovered fallback pieces the picture draws `referent` as,
    /// zero for everything but a legacy `UnionOperation`/`NegateOperation`
    /// whose boolean could not be computed, which is drawn as the additive
    /// parts recovered from its operation tree instead (see `scene::union`).
    ///
    /// Public because a union drawn that way is the one instance a place
    /// draws as several, and nothing about its class says so: which of the
    /// two a given union is depends on what its asset carved to. A harness
    /// or a test that means to exercise that case has no other way to find
    /// one, and guessing from the class would measure whichever kind the
    /// fixture happened to list first.
    pub fn fallback_pieces(&self, referent: Ref) -> usize {
        self.loaded.scene().piece_count(referent) as usize
    }

    /// Draws the current view and returns it if the GPU is done with it
    /// by [`Headless::set_frame_deadline`], and otherwise the frame the
    /// *previous* call asked for: the GPU is left drawing this one while the
    /// host uploads that one.
    ///
    /// `None` when there is neither. A host that stops calling this collects
    /// the frame still in flight with [`Headless::take_frame`], or it never
    /// reaches the screen.
    pub fn render_frame(&mut self, width: u32, height: u32) -> Result<Option<Rendered>, String> {
        if self.unavailable.is_some() {
            return Ok(None);
        }
        self.ready(width, height);
        self.offscreen
            .queue_frame((width, height), self.from, self.deadline.take())
    }

    /// Draws the current view and leaves it on the GPU: the texture is the
    /// frame, encoded sRGB, until the next call. For a host whose window is
    /// on the same device (see [`Headless::from_dom_in_window`]).
    ///
    /// `None` when no GPU can draw this place.
    pub fn draw_frame(
        &mut self,
        width: u32,
        height: u32,
    ) -> Result<Option<&wgpu::Texture>, String> {
        if self.unavailable.is_some() {
            return Ok(None);
        }
        self.ready(width, height);
        self.offscreen
            .draw_frame((width, height), self.from)
            .map(Some)
    }

    /// How long the GPU took over the last [`Headless::draw_frame`] it has
    /// answered for, a few frames late and once each. `None` for good on a
    /// GPU that can't say.
    pub fn gpu_time(&mut self) -> Option<Duration> {
        self.offscreen.gpu_time()
    }

    /// What every frame needs seen to before it is drawn.
    fn ready(&mut self, width: u32, height: u32) {
        self.settle_gui();
        if self.ooms != gpu::ooms() {
            self.recover();
        }
        self.apply_ortho_span(width, height);
        self.size = (width, height);
        self.offscreen.set_elapsed(self.clock());
        self.sync_underwater(self.from);
    }

    /// Until when the next [`Headless::render_frame`] may wait for the GPU
    /// to finish the frame it queues, to hand that one back rather than the
    /// one before it: a host pacing itself gives the time its next frame is
    /// due less what it still has to do with this one, time it would only
    /// sleep through. For that one call; without it nothing is waited for.
    pub fn set_frame_deadline(&mut self, deadline: Instant) {
        self.deadline = Some(deadline);
    }

    /// Rebuilds the GUI passes a patch left owed (see `gui_owed`).
    fn settle_gui(&mut self) {
        if std::mem::take(&mut self.gui_owed) {
            let world = self.loaded.world();
            self.offscreen.with_renderer(|renderer, device, queue| {
                renderer.refresh_gui(device, queue, world)
            });
        }
    }

    /// Tells the renderer whether `from` puts the eye under the terrain's
    /// water, the surface being where its water fraction crosses a half, as
    /// a swimmer's is.
    fn sync_underwater(&mut self, from: Viewpoint) {
        let terrain = self.loaded.scene().terrain();
        self.offscreen.with_renderer(|renderer, _, _| {
            let eye = renderer.eye_position(from).as_dvec3().to_array();
            let water = terrain
                .filter(|t| t.grid.water_at(eye) >= 0.5)
                .map(|t| t.water);
            renderer.set_underwater(water);
        });
    }

    fn apply_ortho_span(&mut self, width: u32, height: u32) {
        if let Some((size, axis)) = self.ortho_span.take() {
            let half_height = axis.half_height(size, width as f32 / height.max(1) as f32);
            self.controller.set_ortho_scale(half_height);
            if let Viewpoint::Free(pose) = &mut self.from {
                pose.ortho_scale = half_height;
            }
        }
    }

    /// Hands [`Headless::render_frame`]'s and [`Headless::take_frame`]'s
    /// frames back in BGRA order, what GPUI uploads, instead of RGBA.
    /// [`Headless::capture`] stays RGBA.
    pub fn set_bgra_frames(&mut self, bgra: bool) {
        self.offscreen.set_bgra(bgra);
    }

    /// Gives a frame's pixels back once the host is done with them, for a
    /// later frame to be read into instead of a fresh allocation.
    pub fn recycle_frame(&mut self, pixels: Vec<u8>) {
        self.offscreen.recycle(pixels);
    }

    /// The frame already drawn but not yet handed back, without drawing another:
    /// what a host calls once the view comes to rest.
    pub fn take_frame(&mut self) -> Result<Option<Rendered>, String> {
        if self.unavailable.is_some() {
            return Ok(None);
        }
        self.offscreen.take_frame()
    }

    /// Draws one frame at `width`×`height` right now and returns it: from the
    /// current viewpoint, or from `at` (eye, look-at, in studs) at the current
    /// field of view. The camera is only borrowed: neither the controller nor
    /// the viewpoint the host flies from changes.
    pub fn capture(
        &mut self,
        width: u32,
        height: u32,
        at: Option<([f32; 3], [f32; 3])>,
    ) -> Result<Rendered, String> {
        if let Some(why) = &self.unavailable {
            return Err(why.to_string());
        }
        self.offscreen.take_frame()?;
        self.settle_gui();
        let from = match at {
            Some((eye, look_at)) => {
                let mut pose = camera::look_at_pose(Vec3::from(eye), Vec3::from(look_at));
                if let Viewpoint::Free(current) = self.from {
                    pose.fov_degrees = current.fov_degrees;
                }
                Viewpoint::Free(pose)
            }
            None => self.from,
        };
        self.offscreen.set_elapsed(self.clock());
        self.sync_underwater(from);
        self.offscreen.set_whole_grass(true);
        let queued = self.offscreen.queue_frame((width, height), from, None);
        self.offscreen.set_whole_grass(false);
        queued?;
        // RGBA even while the viewport streams BGRA frames (see
        // `set_bgra_frames`): captures are encoded as RGBA.
        self.offscreen
            .take_frame_rgba()?
            .ok_or_else(|| "the frame was not drawn".to_string())
    }
}
