//! A whole effect filmed as a clip of small pictures, frame after frame as
//! they're drawn: what the VFX tab plays and scrubs. The same scratch copy
//! and steps as `render_effect`, so the two can't disagree.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use image::codecs::jpeg::JpegEncoder;
use image::RgbaImage;
use rbx_dom::WeakDom;
use rbx_sim::Peer;

use super::{stage, Rig};

/// One picture every other step of 1/60 s.
const EVERY: u32 = 2;
pub(in crate::shell) const FPS: f32 = 60.0 / EVERY as f32;
/// All the pictures of one clip together: past it the clip stops there.
const MOST_BYTES: usize = 96 << 20;
/// A texture that takes longer is drawn once it's there, the clip goes on.
const ASSET_WAIT: Duration = Duration::from_secs(6);

/// What to film: `code` run on a plain floor from `camera`, or from the
/// player's own camera, which the code may be driving.
pub(in crate::shell) struct ClipShot {
    pub code: String,
    pub camera: Option<([f32; 3], [f32; 3])>,
    pub seconds: f32,
    /// How wide and high the pictures are.
    pub size: (u32, u32),
}

pub(in crate::shell) enum News {
    /// The next picture, a JPEG.
    Frame(Vec<u8>),
    /// No more are coming; what the code printed, errors marked.
    Done(Vec<String>),
    Failed(String),
}

/// Films on a thread of its own. Setting `stop` or dropping the receiver
/// ends it at the next step.
pub(in crate::shell) fn film(
    dom: WeakDom,
    shot: ClipShot,
    stop: Arc<AtomicBool>,
) -> Result<Receiver<News>, String> {
    let (sender, receiver) = channel();
    std::thread::Builder::new()
        .name("effect clip".into())
        .spawn(move || {
            let outcome = run(&dom, &shot, &stop, &sender);
            rbx_viewer::hold_effects(None);
            let _ = sender.send(match outcome {
                Ok(lines) => News::Done(lines),
                Err(err) => News::Failed(err),
            });
        })
        .map_err(|err| err.to_string())?;
    Ok(receiver)
}

fn run(
    dom: &WeakDom,
    shot: &ClipShot,
    stop: &AtomicBool,
    sender: &Sender<News>,
) -> Result<Vec<String>, String> {
    let mut rig = Rig::new(stage(dom, true))?;
    rig.session
        .sim_mut(Peer::Client(0))
        .ok_or("the scratch copy's player never joined")?
        .run_command(&shot.code);
    let mut waited = Duration::ZERO;
    let mut bytes = 0;
    let steps = (shot.seconds * 60.0).ceil() as u32;
    for step in 0..=steps {
        if stop.load(Ordering::Relaxed) || bytes > MOST_BYTES {
            break;
        }
        if step % EVERY != 0 {
            rig.step()?;
            continue;
        }
        rig.aim(shot.camera);
        let mut pixels = rig.step_at(shot.size)?;
        if rig.viewer.assets_in_flight() > 0 && waited < ASSET_WAIT {
            rig.wait_for_assets(&mut waited, ASSET_WAIT);
            pixels = rig.viewer.capture(shot.size.0, shot.size.1, None)?.pixels;
        }
        let picture = encode(pixels, shot.size)?;
        bytes += picture.len();
        if sender.send(News::Frame(picture)).is_err() {
            break;
        }
    }
    Ok(std::mem::take(&mut rig.lines))
}

fn encode(pixels: Vec<u8>, (width, height): (u32, u32)) -> Result<Vec<u8>, String> {
    let picture =
        RgbaImage::from_raw(width, height, pixels).ok_or("a picture came back the wrong size")?;
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&image::DynamicImage::from(picture).into_rgb8())
        .map_err(|err| err.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use rbx_dom::{Instance, Ref};

    use super::*;

    fn place() -> WeakDom {
        let mut dom = WeakDom::new();
        for (id, class) in (1..).zip(["Workspace", "Lighting", "ReplicatedStorage"]) {
            dom.insert(Instance::new(Ref::new(id), class, class));
        }
        dom
    }

    fn shot(code: &str) -> ClipShot {
        ClipShot {
            code: code.to_owned(),
            camera: Some(([0.0, 60.0, 30.0], [0.0, 60.0, 0.0])),
            seconds: 0.5,
            size: (320, 180),
        }
    }

    #[test]
    fn a_clip_has_thirty_pictures_a_second() {
        let code = "print('hello') error('oh no')";
        let news = film(place(), shot(code), Arc::default()).unwrap();
        let mut frames = 0;
        let lines = loop {
            match news.recv().unwrap() {
                News::Frame(jpeg) => {
                    let picture = image::load_from_memory(&jpeg).unwrap();
                    assert_eq!((picture.width(), picture.height()), (320, 180));
                    frames += 1;
                }
                News::Done(lines) => break lines,
                News::Failed(err) if crate::shell::mcp::no_gpu(&err) => return,
                News::Failed(err) => panic!("{err}"),
            }
        };
        assert_eq!(frames, (0.5 * FPS) as u32 + 1);
        assert_eq!(lines[0], "hello");
        assert!(lines[1].starts_with("error: ") && lines[1].contains("oh no"));
    }

    #[test]
    fn a_stopped_clip_ends_without_its_pictures() {
        let stop = Arc::new(AtomicBool::new(true));
        let news = film(place(), shot(""), stop).unwrap();
        assert!(matches!(news.recv().unwrap(), News::Done(_)));
    }
}
