//! A running game as one screen shows and plays it: the picture, the sound
//! and where input goes. The host (`desktop`, or a phone app) owns the
//! window, calls [`View::advance`] and [`View::draw`] once per frame on one
//! thread, puts the picture on screen and pulls the sound from
//! [`View::sound`] for its output.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rbx_assets::{AssetCache, AssetResolver, NativeContent};
use rbx_dom::{CFrameData, Ref, WeakDom};
use rbx_sim::mix::Mix;
use rbx_sim::own::{HostRequest, Own, Together as Ask};
use rbx_sim::replay::Action;
use rbx_sim::{shown, Input, MouseBehavior};
use rbx_viewer::{Applied, FrameRateManager, Headless, QualityLevel, SafeInsets, WindowGpu};

use crate::game::{Frame, Game, Start, MOST_AHEAD};
use crate::kept::Kept;
use crate::store::Shut;

/// How many of a screen's turns between two pictures make the second late.
const LATE: f32 = 1.2;
/// The share of a picture's turn its drawing may take: a card busy for all of
/// it leaves none to hand the picture over, and shows 53 a second, not 60.
const HEADROOM: f32 = 0.9;
/// How late a picture is before the graphics card's own word for how long it
/// took isn't taken any more.
const VERY_LATE: u32 = 4;
/// How long a picture may take new parts of the map in for, and how much
/// longer for each thousand that wait: on a slow machine a big map would
/// take minutes to come in otherwise.
const PUT_IN: Duration = Duration::from_millis(3);
const PUT_IN_MORE: Duration = Duration::from_millis(1);
const PUT_IN_MOST: Duration = Duration::from_millis(8);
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
    /// Pictures it shows a second.
    pub hz: f32,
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
    /// The player's settings, and what the game's own menu entries keep.
    kept: Kept,
    left: bool,
    /// Text for the clipboard, and that what is on it is wanted.
    copied: Option<String>,
    pasting: bool,
    /// A page for the player's browser.
    opened: Option<String>,
    /// The window is to fill the screen, or not to any more.
    fullscreen: Option<bool>,
    mouse: MouseBehavior,
    quality: FrameRateManager,
    /// Where the level it settles on is kept for the next time.
    settled: Option<PathBuf>,
    mix: Arc<Mutex<Mix>>,
    /// When [`View::tick`] and [`View::draw`] last ran.
    ticked: Instant,
    drawn: Instant,
    /// How long this thread took over the last picture.
    work: Duration,
    /// What the last picture timed took the graphics card.
    card: Option<Duration>,
    /// When the last picture was out of hand, on its way to the screen.
    back: Option<Instant>,
    /// Whether the graphics card says how long it takes over one.
    times_gpu: bool,
    /// Something changed since the last picture.
    stale: bool,
    /// There was always something new to draw since the last picture, so the
    /// time it took is all its own.
    moving: bool,
    /// Parts that waited were put in since the last picture: once is enough.
    put_in: bool,
    ended: Option<String>,
    output: Vec<String>,
}

impl View {
    /// Starts `place`. Close the process off first (see
    /// [`crate::store::close_off`]), or the renderer and the simulation go
    /// to the shared asset cache and the network like the editor's do.
    pub fn start(place: Vec<u8>, mut start: Start, screen: Screen) -> Result<View, String> {
        rbx_lua::server::set_text_measure(Arc::new(rbx_viewer::measure_text));
        rbx_sim::gui::set_text_fitter(Arc::new(DrawnText));
        let kept = Kept::read(start.saves.as_deref());
        start.settings = kept.settings.clone();
        start.own = Own {
            kept: kept.own.clone(),
            exported: true,
            touch: start.device.touch,
            ..start.own
        };
        let settled = start.saves.as_ref();
        let settled = settled.map(|saves| saves.with_file_name("quality"));
        let game = Game::start(place, start)?;
        let mut mix = Mix::default();
        mix.volume = kept.settings.master_volume;
        game.resize(screen.points(), screen.insets);
        Ok(View {
            game,
            screen,
            world: WeakDom::new(),
            picture: None,
            gui: None,
            fullscreen: kept.settings.fullscreen.then_some(true),
            kept,
            left: false,
            copied: None,
            pasting: false,
            opened: None,
            mouse: MouseBehavior::Default,
            quality: FrameRateManager::new(TARGET_HZ),
            settled,
            mix: Arc::new(Mutex::new(mix)),
            ticked: Instant::now(),
            drawn: Instant::now(),
            work: Duration::ZERO,
            card: None,
            back: None,
            times_gpu: false,
            stale: false,
            moving: false,
            put_in: false,
            ended: None,
            output: Vec::new(),
        })
    }

    /// Positions in it are points, not pixels.
    pub fn input(&mut self, input: Input) {
        self.game.input(input);
    }

    /// Whether the player chose to leave.
    pub fn left(&self) -> bool {
        self.left
    }

    /// Text the player wants on the clipboard.
    pub fn take_copied(&mut self) -> Option<String> {
        self.copied.take()
    }

    /// Whether the player just asked to join with what is on the clipboard:
    /// the host reads it then, and only then, and gives it to
    /// [`View::join`].
    pub fn take_pasting(&mut self) -> bool {
        std::mem::take(&mut self.pasting)
    }

    /// A page the player wants to see: the host shows it in their browser,
    /// never in the game.
    pub fn take_opened(&mut self) -> Option<String> {
        self.opened.take()
    }

    /// Goes to the game `invite` is for. The menu says so when it is none.
    pub fn join(&self, invite: String) {
        self.game.together(Ask::Join(invite));
    }

    /// Whether the window should fill the screen, when that changed.
    pub fn take_fullscreen(&mut self) -> Option<bool> {
        self.fullscreen.take()
    }

    /// The window was made to fill the screen, or not to, by a key of the
    /// host's own: the menu has to know.
    pub fn set_fullscreen(&mut self, on: bool) {
        self.kept.settings.fullscreen = on;
        self.kept.write();
        let settings = self.kept.settings.clone();
        self.game.act(Action::UserSettings(settings));
    }

    /// Does what the player asked for in the menu.
    fn asked(&mut self, request: HostRequest) {
        match request {
            HostRequest::Leave => self.left = true,
            HostRequest::Fullscreen(on) => self.fullscreen = Some(on),
            HostRequest::Copy(text) => self.copied = Some(text),
            HostRequest::Paste => self.pasting = true,
            HostRequest::Open(url) => self.opened = Some(url),
            // The game's thread did these already.
            HostRequest::Together(_) | HostRequest::Selling(_) => {}
            HostRequest::Settings(settings) => {
                if let Ok(mut mix) = self.mix.lock() {
                    mix.volume = settings.master_volume;
                }
                let level = settings.saved_quality;
                if level != self.kept.settings.saved_quality {
                    if let Some(picture) = self.picture.as_mut() {
                        picture.set_quality(chosen(level, &self.quality));
                        self.stale = true;
                    }
                }
                self.kept.settings = settings;
                self.kept.write();
            }
            HostRequest::Save(own) => {
                self.kept.own = own;
                self.kept.write();
            }
        }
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
    pub fn pause(&mut self, paused: bool) {
        self.game.pause(paused);
        self.moving = false;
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
    ///
    /// A world just joined is drawn on `gpu`, the window's.
    pub fn advance(&mut self, gpu: &WindowGpu) -> Result<bool, String> {
        self.back.get_or_insert_with(Instant::now);
        let mut stepped = false;
        let until = Instant::now() + PUT_IN;
        for _ in 0..MOST_AHEAD {
            let Some(frame) = self.game.frame() else {
                break;
            };
            self.take(frame, gpu, until)?;
            stepped = true;
        }
        Ok(self.put_in()? || stepped)
    }

    /// Has the picture take in some of the parts that wait for it.
    fn put_in(&mut self) -> Result<bool, String> {
        let Some(picture) = self.picture.as_mut().filter(|_| !self.put_in) else {
            return Ok(false);
        };
        let until = Instant::now() + put_in_for(picture.parts_waiting());
        self.put_in = picture.put_in_waiting(&self.world, until)?;
        self.stale |= self.put_in;
        Ok(self.put_in)
    }

    /// New parts past `until` are left for [`View::put_in`].
    fn take(&mut self, mut frame: Frame, gpu: &WindowGpu, until: Instant) -> Result<(), String> {
        self.output.append(&mut frame.output);
        if let Some(why) = frame.ended {
            self.ended = Some(why);
            if let Ok(mut mix) = self.mix.lock() {
                mix.muted = true;
            }
            return Ok(());
        }
        if let Some(world) = frame.world.take() {
            self.open(world, gpu)?;
        }
        let Some(picture) = self.picture.as_mut() else {
            return Ok(());
        };
        self.mouse = frame.mouse;
        if !frame.changes.is_empty() {
            shown::mirror_shown(&mut self.world, &mut frame.snapshots);
            let _: Applied = picture.apply_changes_until(&self.world, &frame.changes, until)?;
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
        for request in frame.asked {
            self.asked(request);
        }
        Ok(())
    }

    /// Builds the picture of a world just joined.
    fn open(&mut self, world: WeakDom, gpu: &WindowGpu) -> Result<(), String> {
        let cache = AssetCache::new(None).map_err(|err| err.to_string())?;
        let native = NativeContent::new(PathBuf::new());
        let resolver = AssetResolver::new(cache, Box::new(Shut), native);
        let mut picture = Headless::from_dom_in_window(&world, resolver, gpu)?;
        let timing = wgpu::Features::TIMESTAMP_QUERY;
        self.times_gpu = gpu.device.features().contains(timing);
        if let Some(why) = picture.unavailable() {
            return Err(format!("no graphics card here can draw the game: {why}"));
        }
        let kept = self.settled.as_ref().and_then(|at| {
            let level = std::fs::read_to_string(at).ok()?;
            level.trim().parse().ok()
        });
        let level = kept.unwrap_or_else(|| picture.opening_level());
        self.quality = FrameRateManager::starting(TARGET_HZ / HEADROOM, level);
        picture.set_quality(chosen(self.kept.settings.saved_quality, &self.quality));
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

    /// The graphics level the game is drawn at.
    pub fn level(&self) -> u8 {
        chosen(self.kept.settings.saved_quality, &self.quality).resolved()
    }

    /// What the last picture timed took the graphics card, where it says.
    pub fn gpu_time(&self) -> Option<Duration> {
        self.card
    }

    /// Moves the picture on to now, and says whether it changed: when to
    /// call [`View::draw`].
    pub fn tick(&mut self) -> bool {
        let Some(picture) = self.picture.as_mut() else {
            return false;
        };
        let now = Instant::now();
        let moved = picture.tick(now.duration_since(self.ticked));
        self.ticked = now;
        self.stale |= moved || picture.animating();
        self.moving &= self.stale;
        self.stale
    }

    /// Draws the picture as it is now on the window's device, as a texture
    /// of the screen's size, or `None` before the game is there.
    pub fn draw(&mut self) -> Result<Option<&wgpu::Texture>, String> {
        let Some(picture) = self.picture.as_mut() else {
            return Ok(None);
        };
        // What the level can change, and none of the wait for the screen:
        // the slower of the two ends of the last pictures.
        let started = Instant::now();
        let took = started.duration_since(self.drawn);
        self.drawn = started;
        // A screen slower than the target can't be asked for more.
        let late = Duration::from_secs_f32(LATE / self.screen.hz.clamp(1., TARGET_HZ));
        let card = picture.gpu_time();
        self.card = card.or(self.card);
        // The game took longer than the screen's turn, to make a step or to
        // have it taken in: how late the picture is says nothing about the
        // card then. A place being read in made every level look as slow as
        // the next.
        let held_up = (self.back.take()).is_some_and(|back| started - back > late);
        let cost = match (card, self.times_gpu) {
            // What the card says of itself still holds: left out, a street
            // it took 80 ms over was never drawn any simpler.
            (gpu, _) if held_up => gpu,
            // Far later than both ends account for, it was held up in the
            // driver, where neither clock looks.
            _ if self.moving && took > late * VERY_LATE => Some(took),
            (Some(gpu), _) => Some(gpu.max(self.work)),
            // Its answer is still on the way.
            (None, true) => None,
            // It never answers: a late picture is all there is to go by.
            (None, false) if self.moving && took > late => Some(took),
            (None, false) => Some(self.work),
        };
        if let Some(cost) = cost {
            self.quality.record(cost);
        }
        let automatic = self.kept.settings.saved_quality == 0;
        if let Some(level) = self.quality.changed().filter(|_| automatic) {
            picture.set_quality(QualityLevel::Level(level));
            if let Some(at) = &self.settled {
                // Only the next start's first seconds hang on it.
                let _ = at.parent().map(std::fs::create_dir_all);
                let _ = std::fs::write(at, level.to_string());
            }
        }
        self.stale = false;
        self.put_in = false;
        self.moving = true;
        let drawn = picture.draw_frame(self.screen.width, self.screen.height);
        self.work = started.elapsed();
        drawn
    }
}

/// How long to take parts in for with `waiting` of them left.
fn put_in_for(waiting: usize) -> Duration {
    let thousands = u32::try_from(waiting / 1000).unwrap_or(u32::MAX);
    (PUT_IN + PUT_IN_MORE.saturating_mul(thousands)).min(PUT_IN_MOST)
}

/// The level to draw at: the player's, or with `level` 0 the automatic one.
fn chosen(level: u32, automatic: &FrameRateManager) -> QualityLevel {
    match level {
        0 => QualityLevel::Level(automatic.level()),
        level => QualityLevel::Level((level * 2).min(u32::from(QualityLevel::MAX)) as u8),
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
    fn the_more_parts_wait_the_longer_a_picture_takes_them_in() {
        let ms = Duration::from_millis;
        assert_eq!(put_in_for(1), ms(3));
        assert_eq!(put_in_for(2500), ms(5));
        assert_eq!(put_in_for(usize::MAX), ms(8));
    }

    #[test]
    fn games_lay_out_in_points() {
        let screen = Screen {
            width: 1500,
            height: 900,
            scale: 1.5,
            insets: [0.; 4],
            hz: 60.,
        };
        assert_eq!(screen.points(), [1000., 600.]);
    }
}
