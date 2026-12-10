//! A short benchmark of one graphics API: what the Android app runs once,
//! in the background, to tell whether this phone's Vulkan driver or its GLES
//! one draws the editor faster (`rbx_studio::mobile::gpu_choice`). The
//! vendor drivers differ wildly there, Adreno's proprietary Vulkan against
//! Mesa's Turnip for one, and only measuring tells.

use std::time::Duration;

use crate::fidelity::{at, Scene, BLOCK, PLASTIC};
use crate::{Headless, QualityLevel};

/// Frames drawn before any is timed: the first ones compile pipelines and
/// upload the scene.
const WARM_UP: usize = 6;
const TIMED: usize = 12;
const SIZE: (u32, u32) = (480, 320);

/// What one API scored.
#[derive(Debug, Clone, PartialEq)]
pub struct Probed {
    /// The median frame, render and readback.
    pub frame: Duration,
    /// The adapter it ran on, as [`crate::chosen_adapter`] names it.
    pub adapter: String,
}

/// Draws a small scene of plastic blocks at the lowest quality level on GL
/// (`gl`) or Vulkan from this thread, and reports its median frame. Blocks
/// the thread for as long as that takes, well under a second on a phone
/// whose driver works; a driver that crashes takes the process with it,
/// which is why the caller writes down what it is about to try first.
#[cfg(not(target_arch = "wasm32"))]
pub fn probe(gl: bool) -> Result<Probed, String> {
    let backends = if gl {
        wgpu::Backends::GL
    } else {
        wgpu::Backends::VULKAN
    };
    crate::gpu::force_on_this_thread(Some(backends));
    let probed = draw();
    crate::gpu::force_on_this_thread(None);
    probed
}

#[cfg(not(target_arch = "wasm32"))]
fn draw() -> Result<Probed, String> {
    let scene = Scene {
        name: "backend probe",
        about: "a grid of blocks on a floor",
        eye: [0.0, 40.0, 70.0],
        look_at: [0.0, 0.0, 0.0],
        fov: 70.0,
        lighting: Vec::new(),
        probes: Vec::new(),
        build: |builder| {
            builder.floor();
            for x in -6i32..6 {
                for z in -6i32..6 {
                    let tint = ((x + 6) * 20) as u8;
                    builder.part(
                        BLOCK,
                        [3.0, 2.0 + (x + z).rem_euclid(4) as f32, 3.0],
                        at([x as f32 * 5.0, 2.0, z as f32 * 5.0]),
                        [tint, 120, 255 - tint],
                        PLASTIC,
                    );
                }
            }
        },
    };
    let (place, _) = scene.place();
    let mut viewer = Headless::from_dom(&place, false)?;
    viewer.set_quality(QualityLevel::Level(QualityLevel::MIN));
    viewer.open_at(scene.eye, scene.look_at, scene.fov);
    let mut frames = Vec::with_capacity(TIMED);
    for drawn in 0..WARM_UP + TIMED {
        if let Some(rendered) = viewer.render_frame(SIZE.0, SIZE.1)? {
            if drawn > WARM_UP {
                frames.push(rendered.render + rendered.readback);
            }
        }
    }
    if let Some(rendered) = viewer.take_frame()? {
        frames.push(rendered.render + rendered.readback);
    }
    let frame = median(&mut frames).ok_or("no frame came back")?;
    Ok(Probed {
        frame,
        adapter: crate::chosen_adapter().unwrap_or_default(),
    })
}

fn median(frames: &mut [Duration]) -> Option<Duration> {
    frames.sort_unstable();
    frames.get(frames.len() / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_median_ignores_a_stall() {
        let ms = Duration::from_millis;
        assert_eq!(
            median(&mut [ms(9), ms(200), ms(8), ms(10), ms(9)]),
            Some(ms(9))
        );
        assert_eq!(median(&mut []), None);
    }
}
