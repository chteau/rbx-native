//! A running game as one screen shows and plays it: the picture, the sound
//! and where input goes. The host (`desktop`, or a phone app) owns the
//! window, calls [`View::advance`] and [`View::draw`] once per frame on one
//! thread, puts the pixels on screen and pulls the sound from
//! [`View::sound`] for its output.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rbx_assets::{AssetCache, AssetResolver, NativeContent};
use rbx_dom::{CFrameData, Ref, WeakDom};
use rbx_sim::mix::Mix;
use rbx_sim::{shown, Input, MouseBehavior};
use rbx_viewer::{Applied, FrameRateManager, Headless, QualityLevel, SafeInsets};

use crate::game::{Frame, Game, Start};
use crate::store::Shut;

/// How long a frame may wait for the graphics card, to be shown at once
/// instead of one frame late.
const PATIENCE: Duration = Duration::from_millis(8);
/// The rate the picture's quality is traded for.
const TARGET_HZ: f32 = 60.;

/// The window as the host has it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    /// Pixels.
    pub width: u32,
    pub height: u32,
    /// Pixels per point: what games lay their screens out in.
    pub scale: f32,
    /// Points a notch, a cutout or a home bar covers: left, top, right,
    /// bottom.
    pub insets: [f32; 4],
}

impl Screen {
    fn points(&self) -> [f32; 2] {
        let scale = self.scale.max(0.01);
        [self.width, self.height].map(|side| (side as f32 / scale).round())
    }
}

pub struct View {
    game: Game,
    screen: Screen,
    /// The player's world as the picture has it.
    world: WeakDom,
    picture: Option<Headless>,
    /// What the picture was last told to show, `None` before it was told.
    gui: Option<Option<Ref>>,
    mouse: MouseBehavior,
    quality: FrameRateManager,
    mix: Arc<Mutex<Mix>>,
    drawn: Instant,
    /// Something changed since the last picture.
    stale: bool,
    ended: Option<String>,
    output: Vec<String>,
}

impl View {
    /// Starts `place`. Close the process off first (see
    /// [`crate::store::close_off`]), or the renderer and the simulation go
    /// to the shared asset cache and the network like the editor's do.
    pub fn start(place: Vec<u8>, start: Start, screen: Screen) -> Result<View, String> {
        rbx_lua::server::set_text_measure(Arc::new(rbx_viewer::measure_text));
        rbx_sim::gui::set_text_fitter(Arc::new(DrawnText));
        let game = Game::start(place, start)?;
        let mut mix = Mix::default();
        mix.volume = 1.;
        game.resize(screen.points(), screen.insets);
        Ok(View {
            game,
            screen,
            world: WeakDom::new(),
            picture: None,
            gui: None,
            mouse: MouseBehavior::Default,
            quality: FrameRateManager::new(TARGET_HZ),
            mix: Arc::new(Mutex::new(mix)),
            drawn: Instant::now(),
            stale: false,
            ended: None,
            output: Vec::new(),
        })
    }

    /// Positions in it are points, not pixels.
    pub fn input(&self, input: Input) {
        self.game.input(input);
    }

    pub fn resize(&mut self, screen: Screen) {
        if screen == self.screen {
            return;
        }
        self.screen = screen;
        self.game.resize(screen.points(), screen.insets);
        self.fit();
        self.stale = true;
    }

    /// Holds the game still and silent, or lets it go on.
    pub fn pause(&self, paused: bool) {
        self.game.pause(paused);
        if let Ok(mut mix) = self.mix.lock() {
            mix.muted = paused;
        }
    }

    /// What there is to hear, for an output to render from at
    /// [`rbx_sim::mix::RATE`], on whatever thread it likes.
    pub fn sound(&self) -> Arc<Mutex<Mix>> {
        self.mix.clone()
    }

    /// What the game wants of the mouse.
    pub fn mouse(&self) -> MouseBehavior {
        self.mouse
    }

    /// Whether the player's world is there to draw.
    pub fn loaded(&self) -> bool {
        self.picture.is_some()
    }

    /// Why the game is over, once it is.
    pub fn ended(&self) -> Option<&str> {
        self.ended.as_deref()
    }

    /// What scripts printed since the last call.
    pub fn take_output(&mut self) -> Vec<String> {
        std::mem::take(&mut self.output)
    }

    /// Takes in every step the game made since the last call, and says
    /// whether there was one: when to draw again.
    pub fn advance(&mut self) -> Result<bool, String> {
        let mut stepped = false;
        while let Some(frame) = self.game.frame() {
            self.take(frame)?;
            stepped = true;
        }
        Ok(stepped)
    }

    fn take(&mut self, mut frame: Frame) -> Result<(), String> {
        self.output.append(&mut frame.output);
        if let Some(why) = frame.ended {
            self.ended = Some(why);
            if let Ok(mut mix) = self.mix.lock() {
                mix.muted = true;
            }
            return Ok(());
        }
        if let Some(world) = frame.world.take() {
            self.open(world)?;
        }
        let Some(picture) = self.picture.as_mut() else {
            return Ok(());
        };
        self.mouse = frame.mouse;
        if !frame.changes.is_empty() {
            shown::mirror_shown(&mut self.world, &mut frame.snapshots);
            let _: Applied = picture.apply_changes(&self.world, &frame.changes)?;
            self.stale = true;
        }
        if self.gui != Some(frame.player_gui) {
            let _: Applied = picture.set_player_gui(&self.world, frame.player_gui)?;
            self.gui = Some(frame.player_gui);
            self.stale = true;
        }
        for (emitter, burst) in frame.bursts {
            rbx_viewer::particle_burst(emitter, burst);
            self.stale = true;
        }
        for (emitter, burst) in frame.gui_bursts {
            rbx_viewer::gui_particle_burst(emitter, burst);
            self.stale = true;
        }
        if let Some((camera, fov)) = frame.camera {
            let (eye, target) = eye_and_target(&camera);
            picture.open_at(eye, target, fov);
        }
        if let Ok(mut mix) = self.mix.lock() {
            mix.update(frame.voices);
            mix.queue(frame.audio);
        }
        Ok(())
    }

    /// Builds the picture of a world just joined.
    fn open(&mut self, world: WeakDom) -> Result<(), String> {
        let cache = AssetCache::new(None).map_err(|err| err.to_string())?;
        let native = NativeContent::new(PathBuf::new());
        let resolver = AssetResolver::new(cache, Box::new(Shut), native);
        let picture = Headless::from_dom_shared_resolved(&world, resolver)?;
        if let Some(why) = picture.unavailable() {
            return Err(format!("no graphics card here can draw the game: {why}"));
        }
        self.world = world;
        self.picture = Some(picture);
        self.gui = None;
        self.stale = true;
        self.fit();
        Ok(())
    }

    fn fit(&mut self) {
        let Some(picture) = self.picture.as_mut() else {
            return;
        };
        let [left, top, right, bottom] = self.screen.insets;
        picture.set_gui_scale(self.screen.scale.max(0.01));
        picture.set_gui_safe_insets(SafeInsets {
            left,
            top,
            right,
            bottom,
        });
    }

    /// The picture as it is now, RGBA rows of the screen's size, or `None`
    /// when the last one still holds. Hand the pixels back through
    /// [`View::recycle`] once they are on screen.
    pub fn draw(&mut self) -> Result<Option<Vec<u8>>, String> {
        let Some(picture) = self.picture.as_mut() else {
            return Ok(None);
        };
        let started = Instant::now();
        let since = started.duration_since(self.drawn);
        self.drawn = started;
        let moved = picture.tick(since);
        let (width, height) = (self.screen.width, self.screen.height);
        let frame = if moved || self.stale || picture.animating() {
            self.stale = false;
            picture.set_frame_deadline(started + PATIENCE);
            let frame = picture.render_frame(width, height)?;
            self.quality.record(started.elapsed());
            if let Some(level) = self.quality.changed() {
                picture.set_quality(QualityLevel::Level(level));
            }
            frame
        } else {
            // One may still be on its way from the last call.
            picture.take_frame()?
        };
        // One asked for before a resize has the old size.
        let size = width as usize * height as usize * 4;
        Ok(frame
            .map(|frame| frame.pixels)
            .filter(|pixels| pixels.len() == size))
    }

    pub fn recycle(&mut self, pixels: Vec<u8>) {
        if let Some(picture) = self.picture.as_mut() {
            picture.recycle_frame(pixels);
        }
    }
}

/// A camera's place, and a point it looks at.
fn eye_and_target(camera: &CFrameData) -> ([f32; 3], [f32; 3]) {
    let (p, r) = (camera.position, camera.rotation);
    ([p.x, p.y, p.z], [p.x - r[2], p.y - r[5], p.z - r[8]])
}

/// Text measured as it is drawn, so what scripts read is what players see.
struct DrawnText;

impl rbx_sim::gui::TextFitter for DrawnText {
    fn fit(
        &self,
        properties: &rbx_dom::Properties,
        area: [f32; 2],
        scale: f32,
        size_bounds: Option<(f32, f32)>,
    ) -> ([f32; 2], bool) {
        rbx_viewer::text_fit(properties, area, scale, size_bounds)
    }

    fn generation(&self) -> u64 {
        rbx_viewer::text_faces_generation()
    }
}

#[cfg(test)]
mod tests {
    use rbx_dom::Vector3Data;

    use super::*;

    #[test]
    fn a_camera_looks_down_its_own_minus_z() {
        let camera = CFrameData {
            position: Vector3Data {
                x: 1.,
                y: 2.,
                z: 3.,
            },
            rotation: [1., 0., 0., 0., 1., 0., 0., 0., 1.],
        };
        assert_eq!(eye_and_target(&camera), ([1., 2., 3.], [1., 2., 2.]));
    }

    #[test]
    fn games_lay_out_in_points() {
        let screen = Screen {
            width: 1500,
            height: 900,
            scale: 1.5,
            insets: [0.; 4],
        };
        assert_eq!(screen.points(), [1000., 600.]);
    }
}
