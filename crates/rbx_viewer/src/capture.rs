//! Offscreen path: renders frames into a texture the GPU reads straight back,
//! either written out as a PNG or handed to an embedder (see [`crate::headless`]).

pub(crate) mod readback;
mod upscale;

use std::path::Path;
use std::time::{Duration, Instant};

use glam::Vec3;

use crate::camera::{self, Camera, Viewpoint};
use crate::gizmo::Gizmo;
use crate::gpu;
use crate::pick::Selected;
use crate::quality::QualityProfile;
use crate::renderer::{gpu_times, Fill, Renderer, Segment, World};
use crate::scene::{Bounds, Scene};
use crate::view::View;
use readback::{Pending, Stream, Target};
use upscale::Upscale;

/// A finished frame and where its time went.
///
/// The costs are what an embedder needs to see to know which end of the
/// pipeline is the slow one. They do not split GPU from CPU: the draw is only
/// *queued* during `render`, so the time the GPU spends on it lands in
/// `readback`, where it is waited for, or in `awaited`.
pub struct Rendered {
    /// Tightly packed RGBA8 (sRGB) rows, `width * height * 4` bytes long, or
    /// BGRA8 after `Headless::set_bgra_frames`.
    pub pixels: Vec<u8>,
    pub render: Duration,
    pub readback: Duration,
    /// Time spent waiting for this very frame in the call that drew it (see
    /// `Headless::set_frame_deadline`), out of time the caller said it had
    /// to spare: zero for a frame handed back one call late.
    pub awaited: Duration,
}

/// A wait shorter than this is not worth trying: a frame that misses it is
/// taken for a GPU that cannot keep up (see `readback::Pace`), when it was
/// only given no time.
const SHORTEST_WAIT: Duration = Duration::from_millis(1);

/// A renderer drawing into its own texture rather than into a window surface.
pub(crate) struct Offscreen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    target: Option<Target>,
    /// The frame already queued, waiting to be handed back by the next call.
    pending: Option<Pending>,
    /// Whether a frame is waited for in the call that queued it instead.
    pace: readback::Pace,
    /// When [`Offscreen::queue_frame`] last handed a frame back: from there
    /// to the next frame queued is the CPU's share of it. `None` once the
    /// view came to rest, a time that is nobody's share.
    returned: Option<Instant>,
    /// What the frames of [`Offscreen::queue_frame`] come back in.
    stream: Stream,
    /// What [`Offscreen::gui_canvas`] draws into: a size of its own, so an
    /// editor switching between the scene and a canvas never resizes the
    /// other's target out from under it.
    canvas: Option<Target>,
    /// What [`Offscreen::viewport_frame`] reads a frame's bake back
    /// through, for the same reason.
    frame: Option<Target>,
    /// Where a frame drawn below the viewport's size goes first, made the
    /// first time the quality level asks for one.
    upscale: Option<Upscale>,
}

impl Offscreen {
    /// Opens a GPU device of its own, builds a renderer for `world` on it and
    /// puts that straight into `view`.
    ///
    /// `view` is not optional on purpose: the state that does not come from
    /// the place has to be said out loud wherever a renderer is built or
    /// rebuilt (see [`Offscreen::reload`]), which is what stops one from
    /// silently starting blank, see [`View`].
    ///
    /// Running out of GPU memory building it is not the end: it is built
    /// again one [`gpu::Rung`] cheaper until it fits, starting at level
    /// `cap` (or the level last asked for, see [`gpu::prefer_level`]), then
    /// on the next backend (see [`gpu::backend_order`]). The rung it ended up
    /// at comes back with it, and the highest level it may be drawn at (see
    /// [`gpu::Rung::ceiling`]).
    pub(crate) fn new(
        world: World<'_>,
        cap: u8,
        view: &View,
    ) -> Result<(Self, gpu::Rung, u8), gpu::Unavailable> {
        let mut unavailable = gpu::Unavailable::default();
        for backends in gpu::backend_order() {
            let instance = gpu::instance_for(backends);
            let opened = gpu::adapter(&instance, None).and_then(|adapter| {
                unavailable.found(&adapter);
                gpu::device(&adapter)
            });
            let (device, queue) = match opened {
                Ok(opened) => opened,
                Err(err) => {
                    eprintln!("rbxview: {backends:?}: {err}");
                    unavailable.reason = err;
                    continue;
                }
            };
            match Self::fitted((device, queue), world, cap, view) {
                Ok(built) => return Ok(built),
                Err(why) => {
                    eprintln!("rbxview: {backends:?}: {why}");
                    unavailable.reason = why;
                }
            }
        }
        Err(unavailable)
    }

    /// [`Offscreen::new`] on one device: the cheapest rung that fits it, or
    /// why none does.
    pub(crate) fn fitted(
        (device, queue): (wgpu::Device, wgpu::Queue),
        world: World<'_>,
        cap: u8,
        view: &View,
    ) -> Result<(Self, gpu::Rung, u8), String> {
        let first = gpu::Rung::start(cap);
        let mut rung = Some(first);
        let mut why = String::new();
        while let Some(trying) = rung {
            trying.apply();
            let ooms = gpu::ooms();
            let invalid = gpu::invalid();
            let scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
            let started = std::time::Instant::now();
            let offscreen = Self::on_device(
                device.clone(),
                queue.clone(),
                world,
                &trying.profile(),
                view,
            );
            let caught = pollster::block_on(scope.pop());
            // An out-of-memory error that slipped past the scope invalidated
            // something just the same.
            let simulated = trying.over_budget(world.scene.materials().layers());
            let out_of_memory = caught.is_some() || gpu::ooms() != ooms || simulated;
            let built = gpu::built(out_of_memory, gpu::invalid() != invalid);
            // A shader or pipeline this backend cannot build (the GL backend
            // has no depth `textureLoad`, say) leaves every frame invalid:
            // the next backend is tried instead.
            if built == gpu::Built::Broken {
                return Err("its shaders do not build there".to_owned());
            }
            if built == gpu::Built::Fits {
                gpu::report::log(&device, "the build");
                // The time is mostly compiling pipelines: what a slow shader
                // compiler shows up in (see the static-dxc note in
                // Cargo.toml).
                eprintln!(
                    "rbxview: built the scene at {trying} in {} ms, Neon glow {}",
                    started.elapsed().as_millis(),
                    trying.profile().neon_glow
                );
                return Ok((offscreen, trying, trying.ceiling(first, cap)));
            }
            let err = caught.map_or_else(|| "Out of Memory".to_owned(), |err| err.to_string());
            eprintln!("rbxview: building the scene at {trying} ran out of GPU memory: {err}");
            why = format!("the GPU ran out of memory: {err}");
            drop(offscreen);
            gpu::release(&device, &queue);
            rung = trying.step_down();
        }
        Err(why)
    }

    /// Same as [`Offscreen::new`], but on a device/queue the caller already
    /// has open rather than acquiring its own, what a batch run shares
    /// across every file instead of paying `gpu::adapter`/`gpu::device` (and
    /// the driver work behind them) once per file. `wgpu::Device`/`Queue` are
    /// themselves cheap `Arc` handles, so cloning one into each file's
    /// `Offscreen` costs nothing beyond the ref count.
    pub(crate) fn on_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        world: World<'_>,
        quality: &QualityProfile,
        view: &View,
    ) -> Self {
        let renderer = Renderer::new(&device, &queue, readback::format(&device), world, quality);

        let mut offscreen = Offscreen {
            device,
            queue,
            renderer,
            target: None,
            pending: None,
            pace: readback::Pace::default(),
            returned: None,
            stream: Stream::default(),
            canvas: None,
            frame: None,
            upscale: None,
        };
        offscreen.set_orthographic(view.orthographic);
        offscreen.set_selection(&view.selected, world.scene);
        offscreen.set_selection_occluded(view.selection_occluded, world.scene);
        offscreen.set_overlay_colors(view.overlay, world.scene);
        offscreen.set_heat(&view.heat, world.scene);
        offscreen.set_hover(view.hovered.clone(), world.scene);
        offscreen.set_preview(&view.preview);
        for (layer, segments) in view.lines.iter().enumerate() {
            offscreen.set_lines(layer, segments);
        }
        for (layer, fills) in view.fills.iter().enumerate() {
            offscreen.set_fills(layer, fills);
        }
        offscreen.set_gizmo(view.gizmo);
        offscreen.set_isolated(view.isolated());
        offscreen.set_fullbright(view.fullbright);
        offscreen.set_stage(world.scene.stage_bounds());
        offscreen
    }

    /// The device it draws on, for work that prepares it elsewhere.
    pub(crate) fn device(&self) -> (&wgpu::Device, &wgpu::Queue) {
        (&self.device, &self.queue)
    }

    /// See [`Renderer::expect_sky`].
    pub(crate) fn expect_sky(&mut self) {
        self.renderer.expect_sky(&self.device);
    }

    /// Rebuilds the renderer around `world` on the device it already has,
    /// see [`Renderer::rebuild`] for what that keeps, and puts it back into
    /// `view`, for the same reason [`Offscreen::new`] takes one. The frame
    /// still in flight, if any, is left to be collected as usual: it is a
    /// finished picture of the previous scene, not a stale one.
    pub(crate) fn reload(&mut self, world: World<'_>, view: &View) {
        self.renderer.rebuild(&self.device, &self.queue, world);
        gpu::report::log(&self.device, "a rebuild");
        self.set_orthographic(view.orthographic);
        self.set_selection(&view.selected, world.scene);
        self.set_selection_occluded(view.selection_occluded, world.scene);
        self.set_overlay_colors(view.overlay, world.scene);
        self.set_heat(&view.heat, world.scene);
        self.set_hover(view.hovered.clone(), world.scene);
        self.set_preview(&view.preview);
        for (layer, segments) in view.lines.iter().enumerate() {
            self.set_lines(layer, segments);
        }
        for (layer, fills) in view.fills.iter().enumerate() {
            self.set_fills(layer, fills);
        }
        self.set_gizmo(view.gizmo);
        self.set_isolated(view.isolated());
        self.set_fullbright(view.fullbright);
        self.set_stage(world.scene.stage_bounds());
    }

    /// See [`Renderer::set_stage`].
    pub(crate) fn set_stage(&mut self, stage: Option<Bounds>) {
        self.renderer.set_stage(stage);
    }

    /// See [`Renderer::set_fullbright`].
    pub(crate) fn set_fullbright(&mut self, fullbright: bool) {
        self.renderer.set_fullbright(fullbright);
    }

    /// Draws an isolated view or the whole place, see
    /// [`Renderer::set_isolated`].
    pub(crate) fn set_isolated(&mut self, isolated: bool) {
        self.renderer.set_isolated(isolated);
    }

    /// Lets go of every frame target, so the next frame makes them anew:
    /// one the GPU ran out of memory making is invalid for good.
    pub(crate) fn drop_targets(&mut self) {
        self.discard();
        self.target = None;
        self.canvas = None;
        self.frame = None;
    }

    /// See [`gpu::release`].
    pub(crate) fn release(&self) {
        gpu::release(&self.device, &self.queue);
    }

    /// Moves the renderer to another graphics quality level, in place: see
    /// [`Renderer::set_quality`] for why that costs no upload and no rebatching.
    pub(crate) fn set_quality(&mut self, quality: &QualityProfile) {
        self.renderer.set_quality(&self.device, quality);
        gpu::report::log(&self.device, "a quality change");
    }

    pub(crate) fn set_calibration(&mut self, calibration: crate::lighting::Calibration) {
        self.renderer.set_calibration(calibration);
    }

    /// Looks from another height, in degrees above the target.
    pub(crate) fn pitch(&mut self, degrees: f32) {
        self.renderer.pitch(degrees);
    }

    /// Scales the orbit distance -- see `Camera::zoomed`.
    pub(crate) fn zoom(&mut self, factor: f32) {
        self.renderer.zoom(factor);
    }

    /// Swaps the main camera between perspective and orthographic projection.
    pub(crate) fn set_place_orthographic(&mut self, place: bool) {
        self.renderer.set_place_orthographic(place);
    }

    pub(crate) fn set_orthographic(&mut self, orthographic: bool) {
        self.renderer.set_orthographic(orthographic);
    }

    /// Replaces the outlined selection box(es), rebuilding their tiny vertex
    /// buffer right away.
    pub(crate) fn set_selection(&mut self, selected: &[Selected], scene: &Scene) {
        self.renderer
            .set_selection(&self.device, &self.queue, selected, scene);
    }

    /// Whether geometry in front of the selection hides its outline.
    pub(crate) fn set_selection_occluded(&mut self, occluded: bool, scene: &Scene) {
        self.renderer
            .set_selection_occluded(&self.device, &self.queue, occluded, scene);
    }

    /// Replaces the hover outline box, rebuilding its tiny vertex buffer
    /// right away.
    pub(crate) fn set_hover(&mut self, selected: Vec<Selected>, scene: &Scene) {
        self.renderer
            .set_hover(&self.device, &self.queue, selected, scene);
    }

    /// Recolours the editor cues, see [`Renderer::set_overlay_colors`].
    pub(crate) fn set_overlay_colors(&mut self, colors: crate::OverlayColors, scene: &Scene) {
        self.renderer
            .set_overlay_colors(&self.device, &self.queue, colors, scene);
    }

    /// Tints parts by cost, see [`Renderer::set_heat`].
    pub(crate) fn set_heat(&mut self, bins: &[crate::perf::HeatBin], scene: &Scene) {
        self.renderer
            .set_heat(&self.device, &self.queue, bins, scene);
    }

    /// Replaces the ghost boxes a tool is previewing.
    pub(crate) fn set_preview(&mut self, boxes: &[glam::Mat4]) {
        self.renderer.set_preview(&self.device, boxes);
    }

    /// Replaces the editor's line segments.
    pub(crate) fn set_lines(&mut self, layer: usize, segments: &[Segment]) {
        self.renderer.set_lines(&self.device, layer, segments);
    }

    /// Replaces the editor's filled quads.
    pub(crate) fn set_fills(&mut self, layer: usize, fills: &[Fill]) {
        self.renderer.set_fills(&self.device, layer, fills);
    }

    /// Shows or hides the transform tool's draggers over the selection.
    pub(crate) fn set_gizmo(&mut self, gizmo: Option<Gizmo>) {
        self.renderer.set_gizmo(gizmo);
    }

    /// The renderer, read-only: for what an embedder asks of the last frame
    /// rather than writes into the next (see `Headless::gui_scroll_target`).
    pub(crate) fn renderer(&self) -> &Renderer {
        &self.renderer
    }

    pub(crate) fn renderer_mut(&mut self) -> &mut Renderer {
        &mut self.renderer
    }

    /// The renderer with the device and queue it draws through, for an
    /// edit applied one instance at a time (see `Headless::apply_changes`):
    /// every per-instance write the renderer offers needs the same two
    /// handles, and one door for all of them beats a forwarder each.
    pub(crate) fn with_renderer<T>(
        &mut self,
        f: impl FnOnce(&mut Renderer, &wgpu::Device, &wgpu::Queue) -> T,
    ) -> T {
        f(&mut self.renderer, &self.device, &self.queue)
    }

    /// Forwards to [`Renderer::finish_loading`], for [`write_png`], which
    /// draws exactly one frame and so has no later frame to finish the load
    /// spread across (see [`Renderer::draw`]'s own texture-upload budget).
    pub(crate) fn finish_loading(&mut self) {
        self.renderer.finish_loading(&self.device, &self.queue);
    }

    /// Draws one frame and waits for it, for a caller that wants this very view
    /// and nothing after it.
    pub(crate) fn frame(&mut self, size: (u32, u32), from: Viewpoint) -> Result<Vec<u8>, String> {
        match self.queue_frame(size, from, None)? {
            Some(rendered) => Ok(rendered.pixels),
            None => self
                .take_frame()?
                .map(|rendered| rendered.pixels)
                .ok_or_else(|| "the rendered frame went missing".to_string()),
        }
    }

    /// See [`Renderer::animating`].
    pub(crate) fn animating(&self) -> bool {
        self.renderer.animating()
    }

    /// See [`Renderer::set_whole_grass`].
    pub(crate) fn set_whole_grass(&mut self, whole: bool) {
        self.renderer.set_whole_grass(whole);
    }

    /// See [`Renderer::set_elapsed`]. The `--screenshot` path only calls it
    /// with `--elapsed`'s fixed value, which is what keeps it repeatable.
    pub(crate) fn set_elapsed(&mut self, elapsed: std::time::Duration) {
        self.renderer.set_elapsed(elapsed);
    }

    /// Draws the next frame into the target, made anew when `size` changed.
    fn draw_target(&mut self, size: (u32, u32), from: Viewpoint) -> Result<(), String> {
        if size.0 == 0 || size.1 == 0 {
            return Err(format!("cannot render a {}x{} frame", size.0, size.1));
        }
        if self
            .target
            .as_ref()
            .is_none_or(|target| target.size() != size)
        {
            self.discard();
            self.target = Some(Target::new(
                &self.device,
                size,
                readback::format(&self.device),
            ));
        }
        // Just assigned above when it was missing or stale.
        let Some(target) = &self.target else {
            return Err("the offscreen target went missing".to_string());
        };

        let inner = Upscale::scaled(size, self.renderer.render_scale());
        if inner == size {
            self.renderer
                .draw(&self.device, &self.queue, target.texture(), size, from);
        } else {
            let format = target.texture().format();
            let upscale = self
                .upscale
                .get_or_insert_with(|| Upscale::new(&self.device, format));
            let scaled = upscale.texture(&self.device, inner).clone();
            let (device, queue) = (&self.device, &self.queue);
            let shown = target.texture();
            self.renderer
                .draw_scaled(device, queue, (&scaled, inner), (shown, size), from, || {
                    upscale.onto(device, queue, shown)
                });
        }
        Ok(())
    }

    /// Draws the next frame and leaves it on the GPU, for a window on the
    /// same device to show: nothing is read back.
    pub(crate) fn draw_frame(
        &mut self,
        size: (u32, u32),
        from: Viewpoint,
    ) -> Result<&wgpu::Texture, String> {
        self.draw_target(size, from)?;
        self.renderer
            .mark(&self.device, &self.queue, gpu_times::WHOLE);
        self.renderer.finish_marks(&self.device, &self.queue);
        self.target
            .as_ref()
            .map(Target::texture)
            .ok_or_else(|| "the offscreen target went missing".to_string())
    }

    /// How long the GPU took over the last [`Offscreen::draw_frame`] it has
    /// answered for, once each. `None` for good where it can't say.
    pub(crate) fn gpu_time(&mut self) -> Option<std::time::Duration> {
        self.renderer.gpu_time()
    }

    /// Queues the next frame and returns it if the GPU finishes it by
    /// `wait_until`, the frame the previous call queued otherwise, so the GPU
    /// draws while the CPU is already busy with the frame after it.
    ///
    /// `None` when there is neither: the first call and every size change
    /// with nothing to wait until, or with a frame that outlasted it.
    pub(crate) fn queue_frame(
        &mut self,
        size: (u32, u32),
        from: Viewpoint,
        wait_until: Option<Instant>,
    ) -> Result<Option<Rendered>, String> {
        let queued = Instant::now();
        self.draw_target(size, from)?;
        let Some(target) = &mut self.target else {
            return Err("the offscreen target went missing".to_string());
        };
        let pending = target.copy(&self.device, &self.queue);
        self.renderer.mark(&self.device, &self.queue, "readback");
        self.renderer.finish_marks(&self.device, &self.queue);
        let render = queued.elapsed();

        // Counted from here, once the frame is queued: what queuing it took
        // has come out of the caller's time already.
        let waiting = Instant::now();
        let patience = wait_until
            .map(|until| until.saturating_duration_since(waiting))
            .filter(|patience| *patience >= SHORTEST_WAIT);
        let in_time = patience.is_some_and(|patience| {
            self.pace.tries() && {
                let ready = target.ready(&self.device, &pending, Some(patience));
                self.pace.came(ready);
                ready
            }
        });
        let tried = waiting.elapsed();
        // Only for a host with a clock to keep: any other counts on getting
        // the frame before.
        let alone = !in_time && wait_until.is_some() && self.pace.alone();
        let fresh = in_time || (alone && target.ready(&self.device, &pending, None));
        let previous = self.pending.take();
        let handed = if fresh {
            // Overtaken: a picture older than the one about to be shown.
            if let Some(stale) = previous {
                target.skip(stale);
            }
            pending
        } else {
            self.pending = Some(pending);
            match previous {
                Some(previous) => previous,
                None => return Ok(None),
            }
        };
        target.ready(&self.device, &handed, None);
        if let Some(returned) = self.returned {
            self.pace
                .waited(waiting.duration_since(returned), waiting.elapsed());
        }
        let mut pixels = self.stream.buffer();
        target.collect_into(&self.device, handed, &mut pixels, self.stream.bgra)?;
        self.returned = Some(Instant::now());

        Ok(Some(Rendered {
            pixels,
            render,
            // A try that missed took spare time too, unless the frame was
            // then waited for to the end: all of that is what it costs.
            readback: waiting
                .elapsed()
                .saturating_sub(if alone { Duration::ZERO } else { tried }),
            awaited: if in_time { tried } else { Duration::ZERO },
        }))
    }

    /// Frames from [`Offscreen::queue_frame`] in BGRA order rather than RGBA.
    pub(crate) fn set_bgra(&mut self, bgra: bool) {
        self.stream.bgra = bgra;
    }

    /// Hands a frame's buffer back to be read into again.
    pub(crate) fn recycle(&mut self, pixels: Vec<u8>) {
        self.stream.recycle(pixels);
    }

    /// Hands back the queued frame without drawing another, which is how the last
    /// frame before the view came to rest still reaches the screen.
    pub(crate) fn take_frame(&mut self) -> Result<Option<Rendered>, String> {
        self.take_frame_in(self.stream.bgra)
    }

    /// [`Offscreen::take_frame`] in RGBA order, whatever the stream's: a
    /// one-off frame (a capture, a thumbnail) is encoded as RGBA by whoever
    /// asked for it.
    pub(crate) fn take_frame_rgba(&mut self) -> Result<Option<Rendered>, String> {
        self.take_frame_in(false)
    }

    fn take_frame_in(&mut self, bgra: bool) -> Result<Option<Rendered>, String> {
        self.returned = None;
        let (Some(pending), Some(target)) = (self.pending.take(), &self.target) else {
            return Ok(None);
        };

        let waited = Instant::now();
        let mut pixels = self.stream.buffer();
        target.collect_into(&self.device, pending, &mut pixels, bgra)?;
        Ok(Some(Rendered {
            pixels,
            render: Duration::ZERO,
            readback: waited.elapsed(),
            awaited: Duration::ZERO,
        }))
    }

    /// Draws `screen` alone over `backdrop` (see `Renderer::draw_gui_canvas`)
    /// and waits for it: a canvas is redrawn only when something on it
    /// changed, so there is no stream of frames to overlap the readback with.
    /// The size laid out is `size`, unless the tree has a canvas size of its
    /// own (see `Renderer::gui_canvas_size`); what is drawn of it, and how
    /// sharp, is `raster` (the whole canvas at 1:1 with `None`).
    pub(crate) fn gui_canvas(
        &mut self,
        size: (u32, u32),
        screen: rbx_dom::Ref,
        backdrop: [f32; 3],
        raster: Option<crate::GuiRaster>,
    ) -> Result<crate::headless::GuiCanvas, String> {
        let size = self.renderer.gui_canvas_size(screen, size);
        if size.0 == 0 || size.1 == 0 {
            return Err(format!("cannot render a {}x{} canvas", size.0, size.1));
        }
        let raster = raster
            .unwrap_or_else(|| crate::GuiRaster::whole(size))
            .within(size)
            .ok_or_else(|| "the canvas region is off the canvas".to_string())?;
        let drawn = raster.target();
        // One target, reused while the size holds: a pan at the same zoom
        // draws into the same texture.
        let target = match &mut self.canvas {
            Some(target) if target.size() == drawn => target,
            canvas => canvas.insert(Target::new(
                &self.device,
                drawn,
                readback::format(&self.device),
            )),
        };
        let [r, g, b] = backdrop.map(f64::from);
        self.renderer.draw_gui_canvas(
            &self.device,
            &self.queue,
            target.texture(),
            (size, screen, raster),
            wgpu::Color { r, g, b, a: 1.0 },
        );
        let pending = target.copy(&self.device, &self.queue);
        let pixels = target.collect(&self.device, pending)?;
        Ok(crate::headless::GuiCanvas {
            pixels,
            size,
            raster,
            boxes: self.renderer.gui_boxes().to_vec(),
            overflows: self.renderer.gui_overflows(true).to_vec(),
            scrolls: self.renderer.gui_scrolls(),
        })
    }

    /// One `ViewportFrame` alone at `size`, composited over its background
    /// (when `background`) and `backdrop` (encoded sRGB) as the GUI would, see
    /// `Renderer::viewport_frame`: and waited for, like a canvas.
    pub(crate) fn viewport_frame(
        &mut self,
        size: (u32, u32),
        frame: rbx_dom::Ref,
        backdrop: [f32; 3],
        background: bool,
    ) -> Result<Vec<u8>, String> {
        if size.0 == 0 || size.1 == 0 {
            return Err(format!("cannot render a {}x{} frame", size.0, size.1));
        }
        let (baked, mut look) = self
            .renderer
            .viewport_frame(&self.device, &self.queue, frame, size)
            .ok_or_else(|| format!("no ViewportFrame {frame:?} is laid out"))?;
        let mut pixels = match baked {
            Some(texture) => {
                let target = match &mut self.frame {
                    Some(target) if target.size() == size => target,
                    slot => slot.insert(Target::new(&self.device, size, texture.format())),
                };
                let mut encoder =
                    self.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("rbxview viewport frame copy"),
                        });
                encoder.copy_texture_to_texture(
                    texture.as_image_copy(),
                    target.texture().as_image_copy(),
                    texture.size(),
                );
                self.queue.submit(std::iter::once(encoder.finish()));
                let pending = target.copy(&self.device, &self.queue);
                target.collect(&self.device, pending)?
            }
            None => vec![0; size.0 as usize * size.1 as usize * 4],
        };
        if !background {
            look.background_alpha = 0.0;
        }
        look.composite(&mut pixels, backdrop);
        Ok(pixels)
    }

    /// Drops the queued frame, mapping and all: a readback buffer left mapped is
    /// one the next copy into it cannot use.
    fn discard(&mut self) {
        if let (Some(pending), Some(target)) = (self.pending.take(), &self.target) {
            let _ = target.collect(&self.device, pending);
        }
    }
}

/// How `write_png` frames its single offscreen frame, every `--yaw`/
/// `--pitch`/`--eye`/`--look-at`/`--orthographic` option `rbxview`'s CLI
/// takes, bundled together so the function they configure stays under
/// clippy's argument-count lint rather than growing a ninth positional `bool`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Framing {
    pub(crate) yaw: Option<f32>,
    pub(crate) pitch: Option<f32>,
    /// Scales the default bounds-framing distance: < 1.0 closer, > 1.0 further. Ignored
    /// when `eye_look_at` is given, same as `yaw`/`pitch` -- an explicit camera position
    /// already says exactly how far away it is.
    pub(crate) zoom: Option<f32>,
    /// When given, places the camera directly instead of framing the scene's
    /// bounds, the only way to get close enough to examine a small prop in a
    /// huge map, and takes over from `yaw`/`pitch` entirely, matching how
    /// the free camera's pose already overrides the orbit camera in the
    /// windowed path.
    pub(crate) eye_look_at: Option<(Vec3, Vec3)>,
    pub(crate) orthographic: bool,
    /// Where the animation clock stands for this one frame.
    pub(crate) elapsed: std::time::Duration,
}

/// Renders a single frame offscreen and writes it as PNG, on a GPU device of
/// its own.
pub(crate) fn write_png(
    world: World<'_>,
    quality: &QualityProfile,
    output: &Path,
    size: (u32, u32),
    framing: Framing,
) -> Result<(), String> {
    let instance = gpu::instance();
    let adapter = gpu::adapter(&instance, None)?;
    let (device, queue) = gpu::device(&adapter)?;
    write_png_on(&device, &queue, world, quality, output, size, framing)
}

/// Same as [`write_png`], but on a device/queue the caller already has open,
/// what a `--batch` run shares across every file. See
/// [`Offscreen::on_device`].
pub(crate) fn write_png_on(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    world: World<'_>,
    quality: &QualityProfile,
    output: &Path,
    size: (u32, u32),
    framing: Framing,
) -> Result<(), String> {
    check_size(device, size)?;
    // A single capture outlines nothing and has no tool active; only the
    // projection mode is ever asked for from the command line.
    let view = View {
        orthographic: framing.orthographic,
        ..View::default()
    };
    let mut offscreen = Offscreen::on_device(device.clone(), queue.clone(), world, quality, &view);
    // A single offscreen frame is drawn below and nothing after it, so there
    // is no later frame for `Renderer::draw`'s own texture-upload budget to
    // spread the rest of the load across, finish it now instead of writing
    // out a PNG with some textures still on their placeholder.
    offscreen.finish_loading();
    offscreen.set_elapsed(framing.elapsed);
    offscreen.set_whole_grass(true);

    if let Some(degrees) = framing.pitch {
        offscreen.pitch(degrees);
    }
    if let Some(factor) = framing.zoom {
        offscreen.zoom(factor);
    }

    let from = match framing.eye_look_at {
        Some((eye, look_at)) => Viewpoint::Free(camera::look_at_pose(eye, look_at)),
        None => Viewpoint::Orbit(Camera::screenshot_yaw(framing.yaw)),
    };
    let pixels = offscreen.frame(size, from)?;
    encode(output, &pixels, size)
}

/// Rejects a capture bigger than the device can make a texture of, which wgpu
/// would otherwise answer with a validation panic.
fn check_size(device: &wgpu::Device, (width, height): (u32, u32)) -> Result<(), String> {
    let max = device.limits().max_texture_dimension_2d;
    if width > max || height > max {
        return Err(format!(
            "--size {width}x{height} is bigger than this GPU can render, the limit is {max} pixels on each side"
        ));
    }
    Ok(())
}

/// Writes tightly packed RGBA8 pixel data to a PNG file.
fn encode(output: &Path, pixels: &[u8], size: (u32, u32)) -> Result<(), String> {
    let file = std::fs::File::create(output)
        .map_err(|err| format!("failed to create {output:?}: {err}"))?;

    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), size.0, size.1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);

    let mut writer = encoder
        .write_header()
        .map_err(|err| format!("failed to write {output:?}: {err}"))?;
    writer
        .write_image_data(pixels)
        .map_err(|err| format!("failed to write {output:?}: {err}"))?;

    Ok(())
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn a_size_past_the_device_limit_is_an_error_not_a_panic() {
        let Some((device, _queue)) = gpu::for_tests() else {
            return;
        };
        let max = device.limits().max_texture_dimension_2d;
        assert!(check_size(&device, (max, max)).is_ok());
        let err = check_size(&device, (20000, 20000)).unwrap_err();
        assert!(
            err.contains("20000x20000") && err.contains(&max.to_string()),
            "{err}"
        );
        assert!(check_size(&device, (64, max + 1)).is_err());
    }
}
