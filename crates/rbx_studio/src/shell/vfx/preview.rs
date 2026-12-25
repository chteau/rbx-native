//! The effect's clip: filmed again a moment after each change, shown as it
//! comes in, the last one kept up until the new one has got that far.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{Pixels, RenderImage, Size};
use rbx_dom::WeakDom;
use rbx_vfx::Effect;

use super::stage;
use crate::shell::mcp::render_effect::clip::{self, ClipShot, News, FPS};

/// How long an edit rests before the clip is filmed: a drag or a few
/// keystrokes are one clip, not twenty.
const REST: Duration = Duration::from_millis(250);

/// How many pixels one picture has at most: sharp across a wide tab, and
/// still filmed faster than it plays.
const PIXELS: f32 = 960.0 * 540.0;
/// How far the tab's shape goes from the clip's before it is filmed again.
const SHAPE: f32 = 0.03;

/// The size of the pictures that fill `pane`, whatever its shape.
pub(super) fn size_for(pane: Option<Size<Pixels>>) -> (u32, u32) {
    let (width, height) = pane.map_or((16.0, 9.0), |pane| {
        (f32::from(pane.width), f32::from(pane.height))
    });
    if width < 1.0 || height < 1.0 {
        return (960, 540);
    }
    let shape = (width / height).clamp(0.4, 4.0);
    let height = (PIXELS / shape).sqrt();
    let even = |side: f32| (side / 2.0).round() as u32 * 2;
    (even(height * shape), even(height))
}

fn shape((width, height): (u32, u32)) -> f32 {
    width as f32 / height as f32
}

/// Where the camera stands when the effect brings none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

impl Default for Orbit {
    fn default() -> Self {
        Orbit {
            yaw: 0.9,
            pitch: 0.18,
            zoom: 1.0,
        }
    }
}

#[derive(Default)]
pub(super) struct Preview {
    /// The newest clip's pictures so far, then the one before it.
    frames: Vec<Vec<u8>>,
    old: Vec<Vec<u8>>,
    /// How many the newest clip will have.
    expected: usize,
    incoming: Option<Receiver<News>>,
    stop: Option<Arc<AtomicBool>>,
    due: Option<Instant>,
    /// The last picture decoded, and which one.
    shown: Option<((usize, usize), Arc<RenderImage>)>,
    clips: usize,
    /// The size of the newest clip's pictures.
    size: Option<(u32, u32)>,
    /// What went wrong in the newest clip, if anything did.
    pub(super) error: Option<String>,
}

impl Preview {
    /// The effect changed: film it once it has rested.
    pub(super) fn touch(&mut self) {
        self.due = Some(Instant::now() + REST);
    }

    pub(super) fn cancel(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        self.incoming = None;
    }

    /// Whether anything is on its way.
    pub(super) fn busy(&self) -> bool {
        self.due.is_some() || self.incoming.is_some()
    }

    /// How much of the clip is in, 0 to 1.
    pub(super) fn progress(&self) -> f32 {
        match self.expected {
            0 => 0.0,
            expected => (self.frames.len() as f32 / expected as f32).min(1.0),
        }
    }

    /// Starts a clip that is due and takes in what one has sent.
    pub(super) fn poll(
        &mut self,
        place: &WeakDom,
        effect: &Effect,
        orbit: Orbit,
        size: (u32, u32),
    ) {
        self.reshape(size);
        if self.due.is_some_and(|due| Instant::now() >= due) {
            self.due = None;
            self.cancel();
            self.size = Some(size);
            self.start(place, effect, orbit, size);
        }
        while let Some(news) = &self.incoming {
            match news.try_recv() {
                Ok(News::Frame(picture)) => self.frames.push(picture),
                Ok(News::Done(lines)) => {
                    let mut wrong = lines.iter().filter_map(|l| l.strip_prefix("error: "));
                    self.error = wrong.next().map(str::to_owned);
                    self.end();
                }
                Ok(News::Failed(err)) => {
                    self.error = Some(err);
                    self.end();
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.end(),
            }
        }
    }

    /// Films again when the tab has taken another shape than the clip's: a
    /// window pulled wider would crop it. Filmed once the pulling stops.
    fn reshape(&mut self, size: (u32, u32)) {
        let Some(filmed) = self.size else {
            return;
        };
        if (shape(size) / shape(filmed) - 1.0).abs() > SHAPE {
            self.size = Some(size);
            self.touch();
        }
    }

    fn end(&mut self) {
        self.incoming = None;
        self.stop = None;
        self.old = Vec::new();
        self.expected = self.frames.len();
    }

    fn start(&mut self, place: &WeakDom, effect: &Effect, orbit: Orbit, size: (u32, u32)) {
        let camera = (!effect.has_camera())
            .then(|| stage::eye(effect, stage::ORIGIN, orbit.yaw, orbit.pitch, orbit.zoom));
        let shot = ClipShot {
            code: stage::code(stage::ORIGIN, stage::aside(effect)),
            camera,
            seconds: effect.total(),
            size,
        };
        self.expected = (shot.seconds * FPS) as usize + 1;
        // A clip cut short by the next edit still beats the one before it
        // only as far as it got.
        let mut before = std::mem::take(&mut self.frames);
        if before.len() < self.old.len() {
            let from = before.len();
            before.extend(self.old.drain(from..));
        }
        self.old = before;
        self.clips += 1;
        self.error = None;
        let stop = Arc::new(AtomicBool::new(false));
        match clip::film(stage::bare(place, effect), shot, stop.clone()) {
            Ok(incoming) => {
                self.incoming = Some(incoming);
                self.stop = Some(stop);
            }
            Err(err) => self.error = Some(err),
        }
    }

    /// The JPEG for `time`, for a scripted run to write out.
    pub(super) fn jpeg(&self, time: f32) -> Option<&[u8]> {
        self.pick(time).map(|(_, picture)| picture)
    }

    /// Whether the picture for `time` is in, or none is coming any more.
    pub(super) fn has(&self, time: f32) -> bool {
        let at = (time * FPS + 0.01) as usize;
        let in_hand = at < self.frames.len().max(self.old.len());
        in_hand || !(self.busy() || self.frames.is_empty())
    }

    fn pick(&self, time: f32) -> Option<((usize, usize), &[u8])> {
        let at = (time * FPS + 0.01) as usize;
        if let Some(picture) = self.frames.get(at) {
            return Some(((self.clips, at), picture));
        }
        if let Some(picture) = self.old.get(at) {
            return Some(((self.clips - 1, at), picture));
        }
        let last = self.frames.len().checked_sub(1)?;
        Some(((self.clips, last), &self.frames[last]))
    }

    /// The picture for `time`, and the one it takes the place of, which the
    /// window has to let go of.
    pub(super) fn show(
        &mut self,
        time: f32,
    ) -> (Option<Arc<RenderImage>>, Option<Arc<RenderImage>>) {
        let Some((key, jpeg)) = self.pick(time) else {
            return (self.shown.as_ref().map(|(_, image)| image.clone()), None);
        };
        if let Some((held, image)) = &self.shown {
            if *held == key {
                return (Some(image.clone()), None);
            }
        }
        let Some(image) = decode(jpeg) else {
            return (None, None);
        };
        let gone = self.shown.replace((key, image.clone()));
        (Some(image), gone.map(|(_, image)| image))
    }

    pub(super) fn take_shown(&mut self) -> Option<Arc<RenderImage>> {
        self.shown.take().map(|(_, image)| image)
    }
}

pub(super) fn decode(jpeg: &[u8]) -> Option<Arc<RenderImage>> {
    let picture = image::load_from_memory(jpeg).ok()?.into_rgba8();
    let (width, height) = picture.dimensions();
    crate::render_image::to_render_image(picture.into_raw(), width, height)
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(frames: usize, old: usize) -> Preview {
        let mut preview = Preview::default();
        preview.frames = vec![vec![1]; frames];
        preview.old = vec![vec![2]; old];
        preview.clips = 2;
        preview
    }

    #[test]
    fn the_last_clip_stays_up_where_the_new_one_has_not_got_to() {
        let preview = with(5, 20);
        assert_eq!(preview.jpeg(0.1), Some(&[1u8][..]));
        assert_eq!(preview.jpeg(0.5), Some(&[2u8][..]));
        // Past both: the newest there is.
        assert_eq!(preview.jpeg(5.0), Some(&[1u8][..]));
        assert_eq!(with(0, 0).jpeg(0.0), None);
    }

    #[test]
    fn the_pictures_have_the_shape_of_the_tab() {
        use gpui_kit::{px, size};
        assert_eq!(size_for(None), (960, 540));
        assert_eq!(size_for(Some(size(px(0.), px(400.)))), (960, 540));
        for (width, height) in [(1300., 560.), (700., 700.), (400., 900.)] {
            let (w, h) = size_for(Some(size(px(width), px(height))));
            assert!((shape((w, h)) / (width / height) - 1.0).abs() < 0.01);
            assert!((w * h) as f32 <= PIXELS * 1.01, "{w} x {h}");
        }
    }

    #[test]
    fn a_tab_that_changes_shape_is_filmed_again() {
        let mut preview = with(5, 0);
        preview.reshape((960, 540));
        assert!(!preview.busy(), "nothing has been filmed yet");
        preview.size = Some((960, 540));
        preview.reshape((968, 536));
        assert!(!preview.busy());
        preview.reshape((1200, 440));
        assert!(preview.busy());
    }

    #[test]
    fn playing_waits_for_a_picture_that_is_still_coming() {
        let mut preview = with(5, 0);
        // The clip is whole: past its end is its last picture.
        assert!(preview.has(0.1) && preview.has(3.0));
        preview.touch();
        assert!(preview.has(0.1) && !preview.has(3.0));
        assert!(!with(0, 0).has(0.0));
    }

    #[test]
    fn stopping_tells_the_thread() {
        let mut preview = with(0, 0);
        let stop = Arc::new(AtomicBool::new(false));
        preview.stop = Some(stop.clone());
        drop(preview);
        assert!(stop.load(Ordering::Relaxed));
        preview = with(0, 0);
        preview.touch();
        assert!(preview.busy());
    }
}
