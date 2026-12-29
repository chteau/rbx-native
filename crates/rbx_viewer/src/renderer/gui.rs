//! GPU presentation of `crate::scene::gui`: the place's `ScreenGui` trees
//! composited over the finished frame, and its `BillboardGui`/`SurfaceGui`
//! canvases placed inside the scene.
//!
//! The screen overlay is the one pass that runs *after* `Post::resolve` (see
//! `Renderer::draw`), straight onto the caller's own display target. That is
//! deliberate: a `ScreenGui` is not part of the scene, so bloom, depth of
//! field and the tone map must not touch it, and drawing it last is what keeps
//! it crisp. The in-world canvases are the opposite, they *are* scene
//! content, so [`space`] draws them before the resolve, depth-tested against
//! the geometry around them.
//!
//! All three paint through one [`paint::Painter`], parameterised by its target
//! and that target's pixel size; the images they sample live in one shared
//! [`atlas::Atlas`]. Everything about a `ScreenGui` in this viewer is static,
//! so its vertex buffer is built once and kept: only a resize invalidates it,
//! since a `UDim2`'s scale half is a fraction of the viewport.

mod atlas;
mod backdrop;
mod gradient;
mod group;
mod paint;
mod particles;
mod pipeline;
mod pseudo;
mod quads;
mod space;
mod text;
mod twin;
mod viewport;

use glam::{Mat4, Vec3};
use rbx_dom::Ref;

use super::pipeline::Target;
use super::post::Targets;
use crate::fonts::Library;
use crate::load::Answered;
use crate::quality::QualityProfile;
use crate::scene::{
    gui_layout_inset, gui_screen_frame, gui_scroll_target, GuiRect, GuiScreen, GuiScrollWindow,
    PseudoLocale, SafeInsets, ScrollTarget, SpaceGui,
};
use atlas::Atlas;
use group::Baked;
use paint::{Mapping, Painter};
pub use particles::gui_particle_burst;
use particles::Sims;
use space::Space;
use text::Typesetter;
pub use text::{
    measure_text, text_faces_generation, text_fit, GuiTextEdit, GuiTextLine, GuiTextMap,
};
pub(crate) use viewport::Look as FrameLook;
use viewport::Viewports;

/// One laid-out `GuiObject`: where it came to on screen and how far it is
/// turned, `AbsolutePosition`/`AbsoluteSize`/`AbsoluteRotation`, as an
/// editor hit-tests and draws handles against them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuiBox {
    pub referent: Ref,
    /// `x, y, width, height` in pixels of the frame drawn, before the turn:
    /// the box is rotated by `rotation` degrees clockwise about its centre.
    pub rect: [f32; 4],
    pub rotation: f32,
    /// The box this element's children resolve against, its rect less
    /// `UIPadding`, in the same frame, or `None` for a `ScrollingFrame`,
    /// whose children resolve against its scrolled canvas instead.
    pub content: Option<[f32; 4]>,
    /// `UIScale`: what the element's resolved `Size` is multiplied by, so
    /// one pixel of `Size` offset is this many pixels on screen.
    pub size_scale: f32,
    /// Every `UIScale` from this element up, multiplied: how many pixels on
    /// screen one pixel of a child's `Position` or `Size` offset comes to.
    pub content_scale: f32,
    /// Whether an enabled `UIAspectRatioConstraint` decides its shape.
    pub aspect: bool,
}

/// Which part of a canvas [`Gui::draw_canvas`] rasterizes, and how sharp:
/// `region` is `x, y, width, height` in GUI pixels of the laid-out canvas,
/// `scale` the target pixels per GUI pixel. The layout never changes with
/// it, only the raster does, so an editor zoomed in gets text, corners and
/// strokes drawn at the zoom rather than a 1:1 picture blown up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuiRaster {
    pub region: [u32; 4],
    pub scale: f32,
}

/// The largest side a raster target is allowed, whatever the scale asks.
const RASTER_MAX_SIDE: u32 = 8192;

impl GuiRaster {
    /// The whole `size` canvas at 1:1, what a plain canvas draw is.
    pub fn whole((width, height): (u32, u32)) -> Self {
        GuiRaster {
            region: [0, 0, width, height],
            scale: 1.0,
        }
    }

    /// This raster kept inside a `size` canvas, its scale cut down so no
    /// side of the target passes [`RASTER_MAX_SIDE`]; `None` when nothing of
    /// it is left.
    pub fn within(self, (width, height): (u32, u32)) -> Option<Self> {
        let [x, y, w, h] = self.region;
        let (x, y) = (x.min(width), y.min(height));
        let (w, h) = (w.min(width - x), h.min(height - y));
        if w == 0 || h == 0 {
            return None;
        }
        let scale = if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        };
        let scale = scale.min(RASTER_MAX_SIDE as f32 / w.max(h) as f32);
        Some(GuiRaster {
            region: [x, y, w, h],
            scale,
        })
    }

    /// The target's size in pixels.
    pub fn target(&self) -> (u32, u32) {
        let side = |gui: u32| ((gui as f32 * self.scale).ceil() as u32).clamp(1, RASTER_MAX_SIDE);
        (side(self.region[2]), side(self.region[3]))
    }
}

pub(super) struct Gui {
    atlas: Atlas,
    /// The one font system, rasteriser and glyph atlas behind every text
    /// quad, on screen or on a canvas.
    text: Typesetter,
    screen: Painter,
    /// The display format the overlay paints in, and so the format every
    /// `CanvasGroup` is flattened in, since the same painter does both.
    format: wgpu::TextureFormat,
    /// The trees as the scene planned them, and as they are drawn: the
    /// same, or pseudo-localized copies (see [`Gui::set_pseudo_locale`]).
    planned: Vec<GuiScreen>,
    screens: Vec<GuiScreen>,
    pseudo: Option<PseudoLocale>,
    /// The player's language's translations (see [`Gui::set_translations`]).
    translations: Option<std::sync::Arc<crate::scene::Translations>>,
    /// The text objects whose pseudo-localized text overflows, as the
    /// overlay and as the last canvas were laid out. Empty without a
    /// pseudo locale.
    overlay_overflows: Vec<Ref>,
    canvas_overflows: Vec<Ref>,
    /// The viewport the overlay was laid out for, and which screen it holds
    /// every enabled one, or the one [`Gui::draw_canvas`] asked for, and
    /// the scale its glyphs were rasterized at (bits of an `f32`); a
    /// different answer to any rebuilds it.
    built: Option<((u32, u32), Option<Ref>, u32)>,
    /// The images and the glyph atlas the overlay was built from, see
    /// [`Gui::sources`].
    built_from: (u64, u32, u32),
    /// The screen the overlay is laid out as, when it is not the frame: a
    /// device emulated in a smaller view (see [`Gui::set_screen`]).
    screen_size: Option<(u32, u32)>,
    /// Frame pixels per GUI pixel with no screen emulated: the display's
    /// scale factor, since a game's GUI lays out in points (see
    /// [`Gui::set_scale`]).
    scale: f32,
    /// The emulated device's safe-area insets, in the layout's pixels.
    safe_insets: SafeInsets,
    /// The frame the overlay last drew onto, for taking a point on it back
    /// into the layout's pixels.
    drawn: (u32, u32),
    /// Every element of the last layout, in paint order, see [`GuiBox`],
    /// after, for a canvas, the screen's own box.
    boxes: Vec<GuiBox>,
    /// The pixel size the scene gave each `BillboardGui`/`SurfaceGui` it
    /// placed in the world, which is what that tree's canvas is drawn at.
    space_canvases: Vec<(Ref, [f32; 2])>,
    /// Every `ScrollingFrame` window of the current overlay, in paint order,
    /// for [`Gui::scroll_target`]. Empty until the first layout.
    windows: Vec<GuiScrollWindow>,
    /// The flattened `CanvasGroup`s of the current overlay, and every
    /// texture its runs can name (the atlas' slots first, then those).
    baked: Baked,
    bindings: Vec<wgpu::BindGroup>,
    space: Space,
    /// Bind group 0's layout for both painters, kept for the canvas painter a
    /// rebuild may still have to build (see `Space::rebuild`).
    viewport_layout: wgpu::BindGroupLayout,
    /// Whether the quality profile draws GUIs at all, `false` keeps every
    /// tree out. Re-read from the profile by every [`Gui::rebuild`], so a
    /// level switched between two scenes takes.
    enabled: bool,
    /// The pass that bakes a `ViewportFrame`'s 3D content into the texture
    /// its quad samples, on screen or on a canvas.
    viewports: Viewports,
    /// Every `ParticleEmitter2D`'s running particles, on screen or on a
    /// canvas.
    sims: Sims,
    /// The scene pass already started this frame's particles: the overlay
    /// drawn after it moves on the same step rather than a second, tiny one.
    sims_ticked: bool,
}

impl Gui {
    /// `images` is what the loader decoded for the trees' `ImageLabel`s
    /// (see `Decor::gui`) and `fonts` what it fetched for their text; this
    /// pass downloads nothing of its own. `materials` is the renderer's
    /// material arrays, bound with `material_layout`: what a `ViewportFrame`'s
    /// parts are shaded with.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        target: Target,
        (screens, spaces): (&[GuiScreen], &[SpaceGui]),
        (material_layout, materials): (&wgpu::BindGroupLayout, &wgpu::BindGroup),
        images: &Answered,
        fonts: &Library,
        quality: &QualityProfile,
    ) -> Self {
        let mut atlas = Atlas::new(device, queue, &[], images, quality);
        let mut text = Typesetter::new();
        let viewport_layout = pipeline::viewport_layout(device);
        let screen_painter =
            Painter::new(device, queue, format, &viewport_layout, &atlas.image_layout)
                .with_backdrops(backdrop::Blurs::new(device, format, &atlas.image_layout));
        let mut viewports = Viewports::new(device, queue, material_layout, quality);
        let space = Space::new(
            device,
            queue,
            target,
            &viewport_layout,
            (&mut atlas, &mut text, &mut viewports),
            materials,
            &[],
        );

        let mut gui = Gui {
            atlas,
            text,
            screen: screen_painter,
            format,
            planned: Vec::new(),
            screens: Vec::new(),
            pseudo: None,
            translations: None,
            overlay_overflows: Vec::new(),
            canvas_overflows: Vec::new(),
            built: None,
            built_from: (0, 0, 0),
            screen_size: None,
            scale: 1.0,
            safe_insets: SafeInsets::default(),
            drawn: (0, 0),
            boxes: Vec::new(),
            space_canvases: Vec::new(),
            windows: Vec::new(),
            baked: Baked::new(device),
            bindings: Vec::new(),
            space,
            viewport_layout,
            enabled: quality.gui,
            viewports,
            sims: Sims::new(),
            sims_ticked: false,
        };
        gui.rebuild(
            device,
            queue,
            (screens, spaces),
            materials,
            images,
            fonts,
            quality,
        );
        gui
    }

    /// Replaces every tree with `screens` and `spaces`, keeping both painters
    /// and every image the atlas already holds (see [`Atlas::extend`]): the
    /// overlay is laid out again on the next frame, the canvases are baked
    /// again here.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn rebuild(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        trees: (&[GuiScreen], &[SpaceGui]),
        materials: &wgpu::BindGroup,
        images: &Answered,
        fonts: &Library,
        quality: &QualityProfile,
    ) {
        self.built = None;
        self.refresh(device, queue, trees, materials, images, fonts, quality);
    }

    /// [`Gui::rebuild`] after an edit to some of the trees: an overlay none
    /// of it shows on stays laid out. A game writes to menus it hides and to
    /// the name tags in its world all the time, and a layout is every label
    /// on the screen measured and shaped again.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn refresh(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        (screens, spaces): (&[GuiScreen], &[SpaceGui]),
        materials: &wgpu::BindGroup,
        images: &Answered,
        fonts: &Library,
        quality: &QualityProfile,
    ) {
        self.enabled = quality.gui;
        let screens: &[GuiScreen] = match self.enabled {
            true => screens,
            false => &[],
        };
        let spaces: &[SpaceGui] = match self.enabled {
            true => spaces,
            false => &[],
        };

        // One upload for all three container kinds: both collectors skip an
        // asset already in the list, so the same `ImageLabel` image on a
        // screen and on a surface is uploaded once.
        let mut references = Vec::new();
        for screen in screens {
            screen.assets(&mut references);
        }
        for gui in spaces {
            gui.assets(&mut references);
        }
        self.atlas
            .extend(device, queue, &references, images, quality);
        // Same for the faces: a face the loader has since landed is loaded
        // once, and the overlay laid out below is shaped with it.
        let mut faces = Vec::new();
        for screen in screens {
            screen.fonts(&mut faces);
        }
        for gui in spaces {
            gui.fonts(&mut faces);
        }
        let adopted = self.text.adopt(fonts, &faces);
        if adopted {
            self.space.forget_bakes();
        }
        text::share_faces(fonts, &faces);

        let kept = !adopted && same_overlay(&self.planned, screens);
        self.planned = screens.to_vec();
        self.screens = pseudo::localized(&self.planned, self.translations.as_deref(), self.pseudo);
        self.space_canvases = spaces
            .iter()
            .map(|gui| (gui.referent, gui.canvas))
            .collect();
        // The wheel's hit list is deliberately left standing: the draw below
        // replaces it wholesale, and until then one layout's worth of stale
        // windows is far better than none. A scroll writes `CanvasPosition`
        // and comes straight back here as a change, so clearing it would
        // drop every notch of a fast scroll that arrived in the same batch
        // and a dropped notch is not nothing, it is the camera zooming.
        self.space.rebuild(
            device,
            queue,
            &self.viewport_layout,
            (&mut self.atlas, &mut self.text, &mut self.viewports),
            materials,
            spaces,
        );
        // After the canvases above, whose glyphs may have repacked the atlas
        // the overlay's quads point into.
        let overlay = matches!(self.built, Some((_, None, _)));
        if !(kept && overlay && self.built_from == self.sources()) {
            self.built = None;
        }
    }

    /// What a laid-out overlay samples, by the numbers that change with it.
    fn sources(&self) -> (u64, u32, u32) {
        let glyphs = &self.text.atlas;
        (self.atlas.revision(), glyphs.side(), glyphs.generation())
    }

    /// See `Renderer::rehang_gui_spaces`.
    pub(super) fn rehang(&mut self, spaces: &[SpaceGui]) -> bool {
        !self.enabled || self.space.rehang(spaces)
    }

    /// Rebuilds the in-world pipelines for a new sample count, see
    /// `renderer::switch`. The overlay's own pipeline draws after the resolve
    /// and so never multisamples.
    pub(super) fn set_target(&mut self, target: Target) {
        self.space.set_target(target);
    }

    /// Lays the `AlwaysOnTop` canvases over the finished picture, after the
    /// resolve and the rest of what is always on top.
    pub(super) fn draw_space_on_top(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
    ) {
        self.space.draw_on_top(device, encoder, target);
    }

    /// Draws every `BillboardGui`/`SurfaceGui` canvas into the scene, before
    /// the resolve and after the passes it has to blend over.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_space(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        frame: (&wgpu::BindGroupLayout, &wgpu::BindGroup),
        eye: Vec3,
        view_projection: Mat4,
        frame_height: u32,
    ) {
        // Billboard pixels are the same pixels a `ScreenGui` lays out in: a
        // simulated device's screen when there is one, the frame otherwise.
        let screen_height = self
            .screen_size
            .map_or_else(|| self.layout_of((1, frame_height)).1, |(_, h)| h);
        self.sims.tick();
        self.sims_ticked = true;
        self.space
            .animate(device, queue, &mut self.sims, &self.atlas);
        self.space.draw(
            device,
            queue,
            encoder,
            targets,
            frame,
            eye,
            view_projection,
            screen_height,
        );
    }

    /// Lays the screens out for `size` if that is new, baking every
    /// `ViewportFrame` at the pixel size it came to, which is why
    /// `materials` is needed here, then paints every rectangle over
    /// `target` in one load-preserving pass.
    ///
    /// The texture, not a view of it: the overlay composites in encoded space
    /// and so attaches its own non-sRGB view (see `pipeline::encoded`).
    pub(super) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        size: (u32, u32),
        materials: &wgpu::BindGroup,
    ) {
        if !self.screens.iter().any(on_overlay) {
            // Nothing to draw and nothing to scroll: the overlay is gone,
            // so the windows `rebuild` left standing have to go with it.
            self.windows.clear();
            return;
        }
        let layout = self.screen_size.unwrap_or_else(|| self.layout_of(size));
        self.drawn = size;
        self.lay_out(device, queue, layout, None, materials, 1.0);
        self.animate(device, queue);
        // A canvas drawn since may have left its own region in the uniform.
        self.screen
            .set_view(queue, &GuiRaster::whole(layout), layout);
        self.screen.draw_over(
            device,
            encoder,
            target,
            wgpu::LoadOp::Load,
            &self.bindings,
            Mapping::stretch(layout, size),
        );
    }

    /// Lays the overlay out as a `screen`-pixel screen whatever size the
    /// frame is, then draws it scaled to the frame, what a GUI designed
    /// for one device looks like on it, in a view that is not that size.
    /// `None` lays it out at the frame's own size.
    pub(super) fn set_screen(&mut self, screen: Option<(u32, u32)>) {
        if screen != self.screen_size {
            self.screen_size = screen;
            self.built = None;
        }
    }

    /// Lays the overlay out in GUI pixels `scale` frame pixels wide, the
    /// display's scale factor: a `ScreenGui` measures points, as Roblox's
    /// does on a Retina or 125 % display, the same pixels a game's mouse
    /// and `AbsoluteSize` read. An emulated screen keeps its own size.
    pub(super) fn set_scale(&mut self, scale: f32) {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        if scale != self.scale {
            self.scale = scale;
            self.built = None;
        }
    }

    /// The GUI pixels a `size` frame holds with no screen emulated.
    fn layout_of(&self, size: (u32, u32)) -> (u32, u32) {
        points(size, self.scale)
    }

    /// Draws every text pseudo-localized in `locale`, overflowing boxes
    /// marked, or as written with `None`. Display-only: the trees are
    /// copies, the DOM never hears of it.
    pub(super) fn set_pseudo_locale(&mut self, locale: Option<PseudoLocale>) {
        if locale != self.pseudo {
            self.pseudo = locale;
            self.screens = pseudo::localized(&self.planned, self.translations.as_deref(), locale);
            self.built = None;
        }
    }

    /// Draws every `AutoLocalize` text the place's tables translate in the
    /// player's language, `None` as written. Display-only, like the pseudo
    /// locale.
    pub(super) fn set_translations(
        &mut self,
        translations: Option<std::sync::Arc<crate::scene::Translations>>,
    ) {
        if translations != self.translations {
            self.translations = translations;
            self.screens =
                pseudo::localized(&self.planned, self.translations.as_deref(), self.pseudo);
            self.built = None;
        }
    }

    /// The overflowing text objects of the overlay (`canvas` false) or of
    /// the last canvas, in paint order.
    pub(super) fn overflows(&self, canvas: bool) -> &[Ref] {
        match canvas {
            true => &self.canvas_overflows,
            false => &self.overlay_overflows,
        }
    }

    /// Keeps every `ScreenGui` that asks for it clear of `insets`: the
    /// cutouts of the device [`Gui::set_screen`] emulates.
    pub(super) fn set_safe_insets(&mut self, insets: SafeInsets) {
        if insets != self.safe_insets {
            self.safe_insets = insets;
            self.built = None;
        }
    }

    /// The pixel size [`Gui::draw_canvas`] draws `only` at: `requested` for
    /// a `ScreenGui`, whose size is the device's to choose; a
    /// `BillboardGui`/`SurfaceGui`'s own canvas otherwise, the one the scene
    /// placed it in the world with, or the one its properties give without a
    /// part.
    pub(super) fn canvas_size(&self, only: Ref, requested: (u32, u32)) -> (u32, u32) {
        let space = self
            .screens
            .iter()
            .find(|screen| screen.referent == only)
            .and_then(|screen| screen.space);
        let Some(fallback) = space else {
            return requested;
        };
        let [w, h] = self
            .space_canvases
            .iter()
            .find(|(referent, _)| *referent == only)
            .map_or(fallback, |&(_, canvas)| canvas);
        ((w.round() as u32).max(1), (h.round() as u32).max(1))
    }

    /// One `ScreenGui`, or a `BillboardGui`/`SurfaceGui`'s tree, on its own
    /// over a flat `backdrop`: an editor's canvas, enabled or not, laid out
    /// against `size` as if that were the whole screen, with nothing of the
    /// scene under it. The same layout
    /// and painter the overlay uses, so the canvas cannot draw a tree any
    /// differently from the viewport. Only `raster`'s region is drawn, onto
    /// a target of `raster.target()` pixels: the layout is `size`'s whatever
    /// the zoom, the glyphs are rasterized at `raster.scale` and every edge
    /// is shaded at the target's pixels, so a zoomed canvas stays sharp.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_canvas(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        (size, only, raster): ((u32, u32), Ref, GuiRaster),
        backdrop: wgpu::Color,
        materials: &wgpu::BindGroup,
    ) {
        self.lay_out(device, queue, size, Some(only), materials, raster.scale);
        self.animate(device, queue);
        self.screen.set_view(queue, &raster, size);
        self.screen.draw_over(
            device,
            encoder,
            target,
            wgpu::LoadOp::Clear(backdrop),
            &self.bindings,
            Mapping::raster(&raster),
        );
    }

    /// One `ViewportFrame` drawn on its own at `size`: the very bake the
    /// overlay paints it from, and how the overlay lays it over the frame's
    /// background. `None` when no planned tree holds `frame`; no texture
    /// where the bake has nothing to draw, no camera, no parts.
    pub(super) fn viewport_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        materials: &wgpu::BindGroup,
        frame: Ref,
        size: (u32, u32),
    ) -> Option<(Option<wgpu::Texture>, FrameLook)> {
        let framed = self
            .screens
            .iter()
            .find_map(|screen| screen.viewport_frame(frame))?;
        let viewport = framed.viewport;
        let look = FrameLook {
            tint: viewport.tint,
            alpha: viewport.alpha,
            background: framed.background,
            background_alpha: framed.background_alpha,
        };
        let parts: Vec<_> = viewport
            .parts
            .iter()
            .filter(|part| part.is_drawn())
            .collect();
        let texture = match viewport.camera {
            // As `bake_all` has it: a model of meshes alone has no boxes.
            Some(camera) if !parts.is_empty() || viewport.has_meshes() => Some(
                self.viewports
                    .render(device, queue, materials, viewport, camera, &parts, size),
            ),
            _ => None,
        };
        Some((texture, look))
    }

    /// Moves the laid-out tree's particles on to this frame.
    fn animate(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.screen.has_particles() {
            if !std::mem::take(&mut self.sims_ticked) {
                self.sims.tick();
            }
            self.screen
                .animate(device, queue, &mut self.sims, &self.atlas);
        }
    }

    /// Whether a `ParticleEmitter2D` drawn lately is still moving, so a host
    /// that only draws on change keeps drawing.
    pub(super) fn animating(&self) -> bool {
        self.sims.moving()
    }

    /// See `Headless::hold_gui_particles`.
    pub(super) fn hold_particles(&mut self) {
        self.sims.hold();
    }

    /// Every `ScrollingFrame` of the last layout, in paint order.
    pub(super) fn scrolls(&self) -> crate::GuiScrolls {
        crate::GuiScrolls(self.windows.clone())
    }

    /// Every element of the last layout, in paint order.
    pub(super) fn boxes(&self) -> &[GuiBox] {
        &self.boxes
    }

    /// Draws `edit`'s `TextBox` as it is typed in from the next layout on
    /// (see `text::edit`), or none.
    pub(super) fn set_text_edit(&mut self, edit: Option<GuiTextEdit>) {
        if self.text.edit != edit {
            self.text.edit = edit;
            self.text.edit_map = None;
            self.built = None;
        }
    }

    /// Where the last layout put the edited `TextBox`'s characters.
    pub(super) fn text_map(&self) -> Option<&GuiTextMap> {
        self.text.edit_map.as_ref()
    }

    /// Lays out the enabled screens, or `only` that one, enabled or not,
    /// for `size` if that is not what is already built, the glyphs
    /// rasterized `raster` target pixels per GUI pixel.
    fn lay_out(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        only: Option<Ref>,
        materials: &wgpu::BindGroup,
        raster: f32,
    ) {
        if self.built != Some((size, only, raster.to_bits())) {
            let rescaled = self
                .built
                .is_some_and(|(_, _, was)| was != raster.to_bits());
            if rescaled {
                self.text.forget_glyphs();
            }
            self.built = Some((size, only, raster.to_bits()));
            let screens = self.screens.iter().filter(|screen| match only {
                Some(referent) => screen.referent == referent,
                None => on_overlay(screen),
            });
            let mut elements = gui_layout_inset(
                screens,
                [size.0 as f32, size.1 as f32],
                self.safe_insets,
                &mut self.text,
            );
            let overflows = match self.pseudo {
                Some(_) => pseudo::mark_overflows(&mut elements, &mut self.text),
                None => Vec::new(),
            };
            match only {
                Some(_) => self.canvas_overflows = overflows,
                None => self.overlay_overflows = overflows,
            }
            // Before the flatten below as well, for the same reason: a
            // `CanvasGroup`'s children are still things to click on. A
            // canvas leads with the screen's own box: the frame its
            // top-level children resolve against, `ScreenInsets` and all.
            let corners = |rect: &GuiRect| [rect.x, rect.y, rect.width, rect.height];
            let viewport = [size.0 as f32, size.1 as f32];
            let frame = self
                .screens
                .iter()
                .find(|screen| only == Some(screen.referent))
                .map(|screen| {
                    let frame = gui_screen_frame(screen, viewport, self.safe_insets);
                    GuiBox {
                        referent: screen.referent,
                        rect: corners(&frame),
                        rotation: 0.0,
                        content: Some(corners(&frame)),
                        size_scale: 1.0,
                        content_scale: 1.0,
                        aspect: false,
                    }
                });
            self.boxes = frame
                .into_iter()
                .chain(elements.iter().map(|element| GuiBox {
                    referent: element.referent,
                    rect: corners(&element.rect),
                    rotation: element.rotation,
                    content: element.editable.content.as_ref().map(corners),
                    size_scale: element.editable.size_scale,
                    content_scale: element.editable.content_scale,
                    aspect: element.editable.aspect,
                }))
                .collect();
            // Before the flatten below, which folds a `CanvasGroup`'s subtree
            // away: a list inside a group still scrolls.
            self.windows = elements
                .iter()
                .filter_map(|element| element.scroll)
                .collect();
            self.viewports.bake_all(
                device,
                queue,
                materials,
                &mut self.atlas,
                "screen",
                &mut elements,
            );
            self.baked.clear();
            let elements = group::flatten(
                &mut group::Bake {
                    device,
                    queue,
                    painter: &mut self.screen,
                    atlas: &mut self.atlas,
                    fonts: &mut self.text,
                    format: self.format,
                    baked: &mut self.baked,
                },
                elements,
            );
            // Only the screen's own quads: a `CanvasGroup` above was baked
            // into a texture at 1:1 and the in-world canvases share `text`.
            self.text.raster = raster;
            self.screen.prepare(
                device,
                queue,
                &elements,
                self.atlas.slot_of(),
                size,
                &mut self.text,
            );
            self.text.raster = 1.0;
            self.atlas.sync_glyphs(device, queue, &mut self.text.atlas);
            self.bindings = self.baked.bindings(&self.atlas);
            self.built_from = self.sources();
        }
    }

    /// The `ScrollingFrame` the wheel over `point` would scroll along `axis`,
    /// against the overlay as last laid out, `None` before the first draw,
    /// and until the draw after a rebuild.
    pub(super) fn scroll_target(&self, point: [f32; 2], axis: usize) -> Option<ScrollTarget> {
        // From the frame's pixels to the layout's, which differ while a
        // screen is emulated.
        let layout = self
            .screen_size
            .unwrap_or_else(|| self.layout_of(self.drawn));
        let point = [0, 1].map(|axis| {
            let (from, to) = (
                [self.drawn.0, self.drawn.1][axis],
                [layout.0, layout.1][axis],
            );
            point[axis] * to as f32 / from.max(1) as f32
        });
        gui_scroll_target(&self.windows, point, axis)
    }
}

/// The points a `width`×`height`-pixel frame holds, `scale` pixels each.
fn points((width, height): (u32, u32), scale: f32) -> (u32, u32) {
    let points = |pixels: u32| ((pixels as f32 / scale).round() as u32).max(1);
    (points(width), points(height))
}

/// Whether the screen overlay draws `screen`: an enabled `ScreenGui`, never
/// a `BillboardGui`/`SurfaceGui`'s tree, which the scene draws in the world.
fn on_overlay(screen: &GuiScreen) -> bool {
    screen.enabled && screen.space.is_none()
}

/// Whether the overlay `planned` was laid out as draws the same from
/// `screens`. Never with a `ViewportFrame` on it, whose materials and meshes
/// land without its tree being planned again.
fn same_overlay(planned: &[GuiScreen], screens: &[GuiScreen]) -> bool {
    overlay(planned).count() == overlay(screens).count()
        && overlay(planned)
            .zip(overlay(screens))
            .all(|(was, is)| was.same_planning(is) && !is.has_viewport())
}

fn overlay(screens: &[GuiScreen]) -> impl Iterator<Item = &GuiScreen> {
    screens.iter().filter(|screen| on_overlay(screen))
}

#[cfg(test)]
mod tests {
    use rbx_dom::{UDim, UDim2, Variant, WeakDom};
    use rbx_reflection::ReflectionDatabase;

    /// The Mac re-test's Retina view (1928×912 pixels) lays out as the
    /// 964×456 points its game read, the Windows one at 125 % likewise.
    #[test]
    fn the_overlay_lays_out_in_points() {
        assert_eq!(super::points((1928, 912), 2.0), (964, 456));
        assert_eq!(super::points((1920, 1080), 1.25), (1536, 864));
        assert_eq!(super::points((801, 600), 1.0), (801, 600));
    }

    use super::*;
    use crate::quality::QualityLevel;
    use crate::scene::{gui_plan, Catalog};

    #[test]
    fn a_raster_stays_on_its_canvas_and_under_the_target_cap() {
        let size = (1920, 1080);
        let whole = GuiRaster::whole(size);
        assert_eq!(whole.within(size), Some(whole));
        assert_eq!(whole.target(), size);

        let zoomed = GuiRaster {
            region: [1800, 1000, 400, 400],
            scale: 3.0,
        }
        .within(size)
        .unwrap();
        assert_eq!(zoomed.region, [1800, 1000, 120, 80]);
        assert_eq!(zoomed.target(), (360, 240));

        let huge = GuiRaster {
            region: [0, 0, 1920, 1080],
            scale: 8.0,
        }
        .within(size)
        .unwrap();
        let (width, height) = huge.target();
        assert!(width <= RASTER_MAX_SIDE && height <= RASTER_MAX_SIDE);

        let off = GuiRaster {
            region: [1920, 0, 10, 10],
            scale: 1.0,
        };
        assert_eq!(off.within(size), None);
    }

    fn udim2(ox: i32, oy: i32) -> Variant {
        Variant::UDim2(UDim2 {
            x: UDim {
                scale: 0.0,
                offset: ox,
            },
            y: UDim {
                scale: 0.0,
                offset: oy,
            },
        })
    }

    /// A `ScreenGui` holding one 200 × 100 `ScrollingFrame` at the origin
    /// with a canvas of `canvas` pixels.
    fn place(canvas: (i32, i32)) -> (WeakDom, rbx_dom::Ref) {
        let mut dom = WeakDom::new();
        let gui = dom.new_instance("ScreenGui", "ScreenGui", None);
        dom.set_property(gui, "ScreenInsets", Variant::Enum(0))
            .unwrap();
        let frame = dom.new_instance("ScrollingFrame", "List", Some(gui));
        dom.set_property(frame, "Size", udim2(200, 100)).unwrap();
        dom.set_property(frame, "CanvasSize", udim2(canvas.0, canvas.1))
            .unwrap();
        dom.set_property(frame, "ScrollBarThickness", Variant::Int32(12))
            .unwrap();
        (dom, frame)
    }

    fn screens(dom: &WeakDom) -> Vec<GuiScreen> {
        let database = ReflectionDatabase::embedded();
        gui_plan(dom, &database, &mut Catalog::new(dom, &database))
    }

    // The wheel's hit list is a by-product of the overlay's own layout: it
    // exists once the overlay has been drawn, and follows a rebuild, a
    // canvas that has since come to fit its window is no longer a target.
    #[test]
    fn the_scroll_targets_follow_the_overlay_as_drawn() {
        let Some((device, queue)) = crate::gpu::for_tests() else {
            return;
        };
        let target = Target {
            format: crate::renderer::post::HDR_FORMAT,
            samples: 1,
            look: crate::renderer::lean::Look::FULL,
        };
        let mut quality = QualityLevel::Automatic.profile();
        quality.gui = true;
        let images = Answered::new();
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let fonts = Library::default();
        let material_layout = crate::renderer::material::layout(&device);
        let materials = crate::renderer::material::Materials::new(
            &device,
            &queue,
            &material_layout,
            &Catalog::new(&WeakDom::new(), &ReflectionDatabase::embedded()),
            &quality,
        );
        let (dom, frame) = place((200, 300));
        let mut gui = Gui::new(
            &device,
            &queue,
            format,
            target,
            (&screens(&dom), &[]),
            (&material_layout, &materials.bind_group),
            &images,
            &fonts,
            &quality,
        );
        assert!(
            gui.scroll_target([50.0, 50.0], 1).is_none(),
            "not laid out yet"
        );

        let size = (400, 300);
        let display = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[pipeline::encoded(format)],
        });
        let draw = |gui: &mut Gui| {
            let mut encoder = device.create_command_encoder(&Default::default());
            gui.draw(
                &device,
                &queue,
                &mut encoder,
                &display,
                size,
                &materials.bind_group,
            );
            queue.submit(std::iter::once(encoder.finish()));
        };

        draw(&mut gui);
        let hit = gui.scroll_target([50.0, 50.0], 1).unwrap();
        assert_eq!(hit.referent, frame);
        assert_eq!(hit.range, 200.0);
        assert!(gui.scroll_target([50.0, 50.0], 0).is_none(), "fits across");
        assert!(gui.scroll_target([250.0, 50.0], 1).is_none(), "beside it");

        let (fitted, _) = place((200, 100));
        gui.rebuild(
            &device,
            &queue,
            (&screens(&fitted), &[]),
            &materials.bind_group,
            &images,
            &fonts,
            &quality,
        );
        // Standing until the draw that replaces them, not cleared: a scroll
        // writes `CanvasPosition`, which comes back as a rebuild, and the
        // next notch of the same flick must still find the frame.
        assert!(
            gui.scroll_target([50.0, 50.0], 1).is_some(),
            "stale, not gone"
        );
        draw(&mut gui);
        assert!(gui.scroll_target([50.0, 50.0], 1).is_none());

        // The very trees it is laid out as leave it standing, new ones for
        // the same screen do not.
        let planned = screens(&dom);
        let refresh = |gui: &mut Gui, screens: &[GuiScreen]| {
            gui.refresh(
                &device,
                &queue,
                (screens, &[]),
                &materials.bind_group,
                &images,
                &fonts,
                &quality,
            );
        };
        refresh(&mut gui, &planned);
        assert!(gui.built.is_none(), "another canvas size");
        draw(&mut gui);
        assert!(gui.scroll_target([50.0, 50.0], 1).is_some());
        refresh(&mut gui, &planned);
        assert!(gui.built.is_some());
        refresh(&mut gui, &screens(&dom));
        assert!(gui.built.is_none());
        draw(&mut gui);

        // An overlay that goes away takes them with it, since a screenless
        // draw has no layout to replace them with.
        gui.rebuild(
            &device,
            &queue,
            (&[], &[]),
            &materials.bind_group,
            &images,
            &fonts,
            &quality,
        );
        draw(&mut gui);
        assert!(gui.scroll_target([50.0, 50.0], 1).is_none());
    }

    // What decides whether a layout is kept: the screens it shows, in order,
    // and nothing about the ones it does not.
    #[test]
    fn only_a_shown_screen_planned_again_changes_the_overlay() {
        let (mut dom, _) = place((200, 300));
        let hidden = dom.new_instance("ScreenGui", "Hidden", None);
        dom.set_property(hidden, "Enabled", Variant::Bool(false))
            .unwrap();
        dom.new_instance("Frame", "Menu", Some(hidden));
        let was = screens(&dom);
        let again = screens(&dom);
        let with = |index: usize| {
            let mut now = was.clone();
            now[index] = again[index].clone();
            now
        };
        let at = |shown: bool| was.iter().position(|s| s.enabled == shown).unwrap();

        assert!(same_overlay(&was, &was.clone()));
        assert!(same_overlay(&was, &with(at(false))));
        assert!(!same_overlay(&was, &with(at(true))));

        let mut opened = was.clone();
        opened[at(false)].enabled = true;
        assert!(!same_overlay(&was, &opened));
        assert!(!same_overlay(&was, &[]));
    }

    // The canvas is one screen on its own, disabled or not; the overlay is
    // every enabled screen and never a disabled one. Both are read back off
    // the boxes the layout leaves behind.
    #[test]
    fn the_canvas_lays_out_one_screen_and_the_overlay_only_enabled_ones() {
        let Some((device, queue)) = crate::gpu::for_tests() else {
            return;
        };
        let (mut dom, shown) = place((200, 100));
        let hidden = dom.new_instance("ScreenGui", "Hidden", None);
        dom.set_property(hidden, "Enabled", Variant::Bool(false))
            .unwrap();
        dom.set_property(hidden, "ScreenInsets", Variant::Enum(0))
            .unwrap();
        let menu = dom.new_instance("Frame", "Menu", Some(hidden));
        dom.set_property(menu, "Size", udim2(50, 40)).unwrap();

        let target = Target {
            format: crate::renderer::post::HDR_FORMAT,
            samples: 1,
            look: crate::renderer::lean::Look::FULL,
        };
        let mut quality = QualityLevel::Automatic.profile();
        quality.gui = true;
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let material_layout = crate::renderer::material::layout(&device);
        let materials = crate::renderer::material::Materials::new(
            &device,
            &queue,
            &material_layout,
            &Catalog::new(&WeakDom::new(), &ReflectionDatabase::embedded()),
            &quality,
        );
        let mut gui = Gui::new(
            &device,
            &queue,
            format,
            target,
            (&screens(&dom), &[]),
            (&material_layout, &materials.bind_group),
            &Answered::new(),
            &Library::default(),
            &quality,
        );
        let size = (400, 300);
        let display = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[pipeline::encoded(format)],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let referents = |gui: &Gui| -> Vec<rbx_dom::Ref> {
            gui.boxes().iter().map(|placed| placed.referent).collect()
        };

        gui.draw(
            &device,
            &queue,
            &mut encoder,
            &display,
            size,
            &materials.bind_group,
        );
        assert!(referents(&gui).contains(&shown));
        assert!(!referents(&gui).contains(&menu), "disabled, so not drawn");

        gui.draw_canvas(
            &device,
            &queue,
            &mut encoder,
            &display,
            (size, hidden, GuiRaster::whole(size)),
            wgpu::Color::BLACK,
            &materials.bind_group,
        );
        assert_eq!(
            referents(&gui),
            [hidden, menu],
            "that screen alone, led by its frame"
        );
        assert_eq!(gui.boxes()[0].rect, [0.0, 0.0, 400.0, 300.0]);
        assert_eq!(gui.boxes()[1].rect, [0.0, 0.0, 50.0, 40.0]);
        queue.submit(std::iter::once(encoder.finish()));
    }

    // A `SurfaceGui` on no part is still a canvas an editor can draw, at the
    // size its own properties give, and a padded, scaled frame on it says
    // what its children resolve against and what its `Size` is multiplied
    // by, so an editor never has to lay it out again to write it back.
    #[test]
    fn a_surface_canvas_is_drawn_at_its_own_size_with_what_editing_needs() {
        let Some((device, queue)) = crate::gpu::for_tests() else {
            return;
        };
        let mut dom = WeakDom::new();
        let surface = dom.new_instance("SurfaceGui", "Sign", None);
        dom.set_property(surface, "SizingMode", Variant::Enum(0))
            .unwrap();
        dom.set_property(
            surface,
            "CanvasSize",
            Variant::Vector2(rbx_dom::Vector2Data { x: 300.0, y: 120.0 }),
        )
        .unwrap();
        let card = dom.new_instance("Frame", "Card", Some(surface));
        dom.set_property(card, "Size", udim2(100, 60)).unwrap();
        let padding = dom.new_instance("UIPadding", "UIPadding", Some(card));
        dom.set_property(
            padding,
            "PaddingLeft",
            Variant::UDim(UDim {
                scale: 0.0,
                offset: 10,
            }),
        )
        .unwrap();
        let scale = dom.new_instance("UIScale", "UIScale", Some(card));
        dom.set_property(scale, "Scale", Variant::Float32(2.0))
            .unwrap();

        let mut quality = QualityLevel::Automatic.profile();
        quality.gui = true;
        let material_layout = crate::renderer::material::layout(&device);
        let materials = crate::renderer::material::Materials::new(
            &device,
            &queue,
            &material_layout,
            &Catalog::new(&WeakDom::new(), &ReflectionDatabase::embedded()),
            &quality,
        );
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let mut gui = Gui::new(
            &device,
            &queue,
            format,
            Target {
                format: crate::renderer::post::HDR_FORMAT,
                samples: 1,
                look: crate::renderer::lean::Look::FULL,
            },
            (&screens(&dom), &[]),
            (&material_layout, &materials.bind_group),
            &Answered::new(),
            &Library::default(),
            &quality,
        );
        let size = gui.canvas_size(surface, (1920, 1080));
        assert_eq!(size, (300, 120), "its own canvas, not the size asked for");

        let display = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[pipeline::encoded(format)],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        gui.draw_canvas(
            &device,
            &queue,
            &mut encoder,
            &display,
            (size, surface, GuiRaster::whole(size)),
            wgpu::Color::BLACK,
            &materials.bind_group,
        );
        queue.submit(std::iter::once(encoder.finish()));

        let boxes = gui.boxes();
        assert_eq!(boxes[0].referent, surface);
        assert_eq!(boxes[0].rect, [0.0, 0.0, 300.0, 120.0]);
        let placed = boxes[1];
        assert_eq!(placed.referent, card);
        assert_eq!(placed.rect, [0.0, 0.0, 200.0, 120.0], "UIScale doubles it");
        assert_eq!(placed.size_scale, 2.0);
        assert_eq!(placed.content_scale, 2.0);
        // `UIScale` scales the padding too, like the rest of the subtree.
        assert_eq!(placed.content, Some([20.0, 0.0, 180.0, 120.0]));
        assert!(!placed.aspect);
    }

    // A quality level switched between two scenes has to take on the next
    // rebuild: whether GUIs draw is read from the profile every rebuild, not
    // only once when the pass was built.
    #[test]
    fn a_rebuild_follows_the_quality_toggle_it_is_given() {
        let Some((device, queue)) = crate::gpu::for_tests() else {
            return;
        };
        let target = Target {
            format: crate::renderer::post::HDR_FORMAT,
            samples: 1,
            look: crate::renderer::lean::Look::FULL,
        };
        let mut on = QualityLevel::Automatic.profile();
        on.gui = true;
        let mut off = on;
        off.gui = false;
        let images = Answered::new();
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;

        let fonts = Library::default();
        let material_layout = crate::renderer::material::layout(&device);
        let materials = crate::renderer::material::Materials::new(
            &device,
            &queue,
            &material_layout,
            &crate::scene::Catalog::new(&rbx_dom::WeakDom::new(), &ReflectionDatabase::embedded()),
            &on,
        );
        let mut gui = Gui::new(
            &device,
            &queue,
            format,
            target,
            (&[], &[]),
            (&material_layout, &materials.bind_group),
            &images,
            &fonts,
            &off,
        );
        assert!(!gui.enabled);

        gui.rebuild(
            &device,
            &queue,
            (&[], &[]),
            &materials.bind_group,
            &images,
            &fonts,
            &on,
        );
        assert!(gui.enabled);

        gui.rebuild(
            &device,
            &queue,
            (&[], &[]),
            &materials.bind_group,
            &images,
            &fonts,
            &off,
        );
        assert!(!gui.enabled);
    }
}
