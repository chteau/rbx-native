//! The UI editor's 2D canvas, drawn by the same render thread and viewer as
//! the 3D view: one `ScreenGui` alone, at a simulated screen size, with no
//! scene pass (see `rbx_viewer::Headless::render_gui`).
//!
//! Unlike the 3D view, which draws every tick so animated content keeps
//! moving, a canvas is only redrawn when something it could show has
//! changed, a new request, an edit, an asset landing, since a still GUI
//! tree is a still picture.

use rbx_dom::Ref;
use rbx_pixels::unblend;
use rbx_viewer::{GuiBox, GuiRaster, Headless};

/// The canvas comes back transparent where the GUI is, so the editor's dot
/// grid shows through it: drawn once over black and once over white (see
/// [`unblend`]).
const BLACK: [f32; 3] = [0.0; 3];
const WHITE: [f32; 3] = [1.0; 3];

/// Which screen to draw, and at what simulated resolution, and, while the
/// UI editor's frame sheet is open, the one `ViewportFrame` it shows larger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Request {
    pub(crate) screen: Ref,
    pub(crate) size: (u32, u32),
    pub(crate) frame: Option<FrameRequest>,
}

/// One `ViewportFrame` drawn alone (see
/// `rbx_viewer::Headless::render_viewport_frame`): at `size`, over its own
/// background or not, and over `backdrop` (encoded sRGB, 0–255).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FrameRequest {
    pub(crate) frame: Ref,
    pub(crate) size: (u32, u32),
    pub(crate) background: bool,
    pub(crate) backdrop: [u8; 3],
}

/// A drawn canvas, as the UI thread receives it.
pub(crate) struct Drawn {
    pub(crate) request: Request,
    /// What was drawn: `request.size`, or a `BillboardGui`/`SurfaceGui`'s
    /// own canvas size.
    pub(crate) size: (u32, u32),
    /// The part of it `pixels` shows, `raster.target()` pixels, see
    /// `rbx_viewer::Headless::render_gui_raster`.
    pub(crate) raster: GuiRaster,
    pub(crate) pixels: Vec<u8>,
    pub(crate) boxes: Vec<GuiBox>,
    /// The text objects overflowing under the pseudo locale, see
    /// `rbx_viewer::GuiCanvas::overflows`.
    pub(crate) overflows: Vec<Ref>,
    /// The frame drawn alone, when one was asked for and could be.
    pub(crate) frame: Option<(FrameRequest, Vec<u8>)>,
}

/// What the render loop keeps between ticks: the standing request, the
/// region and zoom it is drawn at, and whether anything has happened since
/// it was last drawn.
#[derive(Default)]
pub(super) struct Canvas {
    request: Option<Request>,
    /// `None` until the editor says: the whole canvas at 1:1.
    raster: Option<GuiRaster>,
    dirty: bool,
}

impl Canvas {
    /// A new request, or `None` once the canvas is off screen. Redraws only
    /// when it differs: the UI thread re-sends the same one every frame.
    pub(super) fn set(&mut self, request: Option<Request>) {
        if request != self.request {
            self.request = request;
            self.dirty = true;
        }
    }

    /// The region and zoom to draw at, sent once the editor's pan and zoom
    /// settle: the layout is the same, only the picture is sharper or
    /// covers another part of the canvas.
    pub(super) fn set_raster(&mut self, raster: GuiRaster) {
        if Some(raster) != self.raster {
            self.raster = Some(raster);
            self.dirty = true;
        }
    }

    /// Something that may show on the canvas changed: an edit, an asset.
    pub(super) fn touch(&mut self) {
        self.dirty = true;
    }

    /// Draws the canvas if it is owed a frame.
    pub(super) fn draw(&mut self, viewer: &mut Headless) -> Option<Drawn> {
        // Moving particles owe the canvas a frame every tick.
        let request = self
            .request
            .filter(|_| self.dirty || viewer.gui_animating())?;
        self.dirty = false;
        // ponytail: two full draws per change; clearing to transparent with a
        // fixed alpha blend in the GUI pipelines would make it one.
        let raster = self.raster;
        let drawn = viewer
            .render_gui_raster(request.screen, request.size, WHITE, raster)
            .and_then(|white| {
                viewer.hold_gui_particles();
                let mut black =
                    viewer.render_gui_raster(request.screen, request.size, BLACK, raster)?;
                unblend(&mut black.pixels, &white.pixels);
                // `RBX_STUDIO_CANVAS_DUMP=<path.png>`: the canvas exactly as
                // drawn, straight alpha, for pixel comparisons.
                if let Some(path) = std::env::var_os("RBX_STUDIO_CANVAS_DUMP") {
                    let (width, height) = black.raster.target();
                    let _ = image::save_buffer(
                        path,
                        &black.pixels,
                        width,
                        height,
                        image::ExtendedColorType::Rgba8,
                    );
                }
                Ok(black)
            });
        match drawn {
            // After the canvas: its layout is what plans the frame's tree.
            Ok(canvas) => Some(Drawn {
                request,
                size: canvas.size,
                raster: canvas.raster,
                pixels: canvas.pixels,
                boxes: canvas.boxes,
                overflows: canvas.overflows,
                frame: request.frame.and_then(|frame| {
                    let backdrop = frame.backdrop.map(|channel| f32::from(channel) / 255.0);
                    viewer
                        .render_viewport_frame(frame.frame, frame.size, backdrop, frame.background)
                        .map_err(|err| eprintln!("rbxstudio: viewport frame: {err}"))
                        .ok()
                        .map(|pixels| (frame, pixels))
                }),
            }),
            Err(err) => {
                eprintln!("rbxstudio: canvas: {err}");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(screen: u32) -> Option<Request> {
        Some(Request {
            screen: Ref::new(screen),
            size: (1920, 1080),
            frame: None,
        })
    }

    #[test]
    fn only_a_changed_request_or_a_touch_owes_a_frame() {
        let mut canvas = Canvas::default();
        assert!(!canvas.dirty, "nothing asked for yet");

        canvas.set(request(1));
        assert!(canvas.dirty);
        canvas.dirty = false;
        canvas.set(request(1));
        assert!(!canvas.dirty, "the same request every frame is not news");

        canvas.set(request(2));
        assert!(canvas.dirty);
        canvas.dirty = false;
        canvas.touch();
        assert!(canvas.dirty);

        canvas.dirty = false;
        let raster = GuiRaster {
            region: [0, 0, 960, 540],
            scale: 2.0,
        };
        canvas.set_raster(raster);
        assert!(canvas.dirty, "a new zoom owes a sharper frame");
        canvas.dirty = false;
        canvas.set_raster(raster);
        assert!(!canvas.dirty);
    }
}
