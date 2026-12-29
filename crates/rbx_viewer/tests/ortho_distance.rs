//! A place camera that is orthographic draws the same picture wherever a
//! script puts it along its view axis: a camera pulled back 57 studs (the
//! player's zoom) or 400 shows the character exactly as one 12 studs away,
//! at the place's `OrthographicSize`.
//!
//! Needs a GPU. Without one the test says so and passes, the same way
//! `isolation.rs` does.

use rbx_dom::{CFrameData, Instance, Ref, Variant, Vector3Data, WeakDom};
use rbx_viewer::{Headless, OrthoAxis, QualityLevel};

const SIZE: (u32, u32) = (200, 150);
const DRAIN: usize = 8;

fn part(dom: &mut WeakDom, id: u32, size: [f32; 3], at: [f32; 3], rgb: [u8; 3]) {
    let mut part = Instance::new(Ref::new(id), "Part", "Part");
    let properties = part.properties_mut();
    let [x, y, z] = size;
    properties.insert("size".into(), Variant::Vector3(Vector3Data { x, y, z }));
    let [x, y, z] = at;
    properties.insert(
        "CFrame".into(),
        Variant::CFrame(CFrameData {
            position: Vector3Data { x, y, z },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
    );
    let [r, g, b] = rgb;
    properties.insert("Color3uint8".into(), Variant::Color3uint8 { r, g, b });
    properties.insert("Anchored".into(), Variant::Bool(true));
    dom.insert(part);
    dom.set_parent(Ref::new(id), Some(Ref::new(1)));
}

/// A baseplate and a red "character" standing on it at the origin.
fn place() -> WeakDom {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(1), "Workspace", "Workspace"));
    dom.set_parent(Ref::new(1), None);
    part(
        &mut dom,
        2,
        [2048.0, 16.0, 2048.0],
        [0.0, -8.0, 0.0],
        [99, 95, 98],
    );
    part(&mut dom, 3, [2.0, 5.0, 1.0], [0.0, 2.5, 0.0], [220, 30, 30]);
    dom.take_changes();
    dom
}

fn frame(headless: &mut Headless) -> Vec<u8> {
    for _ in 0..DRAIN {
        headless.render_frame(SIZE.0, SIZE.1).expect("a frame");
    }
    headless.take_frame().expect("the last frame");
    headless.render_frame(SIZE.0, SIZE.1).expect("a frame");
    headless
        .take_frame()
        .expect("the compared frame")
        .expect("one frame in flight")
        .pixels
}

/// Whether a pixel shows the block, half covered ones on its edge included:
/// those are 40 or more redder than they are green, the ground at most 25.
fn red(pixels: &[u8], x: u32, y: u32) -> bool {
    let at = ((y * SIZE.0 + x) * 4) as usize;
    let [r, g, b] = [pixels[at], pixels[at + 1], pixels[at + 2]].map(i16::from);
    r > 100 && r > g + 32 && r > b + 32
}

/// How many pixels are the red block's, and their bounding box.
fn red_box(pixels: &[u8]) -> (usize, [u32; 4]) {
    let mut count = 0;
    let mut bounds = [u32::MAX, u32::MAX, 0, 0];
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            if red(pixels, x, y) {
                count += 1;
                bounds = [
                    bounds[0].min(x),
                    bounds[1].min(y),
                    bounds[2].max(x),
                    bounds[3].max(y),
                ];
            }
        }
    }
    (count, bounds)
}

#[test]
fn an_orthographic_camera_draws_the_same_at_any_distance() {
    let dom = place();
    let mut headless = match Headless::from_dom(&dom, false) {
        Ok(headless) => headless,
        Err(why) => {
            println!("skipped: no GPU to render with ({why})");
            return;
        }
    };
    let head = [0.0, 4.5, 0.0];
    // The default player camera's angle, looking down at the head.
    let back = [0.0f32, 0.42, 0.91];
    let eye = |distance: f32| [0, 1, 2].map(|i| head[i] + back[i] * distance);
    headless.open_at(eye(12.5), head, 70.0);
    headless.set_orthographic(true);
    headless.set_place_orthographic(true);
    headless.set_ortho_span(35.0, OrthoAxis::Vertical);

    for level in [1, 5, 9, 16, QualityLevel::MAX] {
        headless.set_quality(QualityLevel::Level(level));
        let mut first = None;
        for distance in [12.5, 57.0, 200.0, 400.0] {
            headless.open_at(eye(distance), head, 70.0);
            let pixels = frame(&mut headless);
            let (count, bounds) = red_box(&pixels);
            println!("Q{level} {distance}: {count} {bounds:?}");
            assert!(count > 0, "no character at {distance} studs");
            let ground = {
                let at = (((SIZE.1 - 4) * SIZE.0 + SIZE.0 / 2) * 4) as usize;
                pixels[at..at + 3].iter().all(|&c| c > 30)
            };
            // Close in, the bottom of the picture is ground behind the
            // camera, which a place camera leaves out like Studio does.
            assert!(
                ground || distance < 50.0,
                "no baseplate under the character at {distance} studs"
            );
            match first {
                None => first = Some((count, bounds)),
                Some((count0, bounds0)) => {
                    // Where edges are smoothed, far off rounding moves some of
                    // a sixty pixel outline over the red threshold.
                    let slack = if level >= 16 { count0 / 5 } else { count0 / 20 };
                    assert!(
                        count.abs_diff(count0) <= slack,
                        "{count} red pixels at {distance} studs, {count0} at 12.5"
                    );
                    // A pixel of slack: shading at the box's edge can tip
                    // one row over the red threshold on another GPU.
                    let moved = bounds
                        .iter()
                        .zip(bounds0.iter())
                        .any(|(a, b)| a.abs_diff(*b) > 1);
                    assert!(
                        !moved,
                        "the character moved at {distance} studs: {bounds:?} vs {bounds0:?}"
                    );
                }
            }
        }
    }
}

/// Looking up at the character from 57 studs, eye just above the ground:
/// the baseplate behind the camera is out of the picture, as it is in
/// Studio, rather than drawn over the character.
#[test]
fn an_orthographic_camera_leaves_out_what_is_behind_it() {
    let dom = place();
    let mut headless = match Headless::from_dom(&dom, false) {
        Ok(headless) => headless,
        Err(why) => {
            println!("skipped: no GPU to render with ({why})");
            return;
        }
    };
    let head = [0.0f32, 4.5, 0.0];
    let up = 3.0f32.to_radians();
    let eye = [0.0, head[1] - 57.0 * up.sin(), 57.0 * up.cos()];
    headless.open_at(eye, head, 70.0);
    headless.set_orthographic(true);
    headless.set_place_orthographic(true);
    headless.set_ortho_span(35.0, OrthoAxis::Vertical);
    headless.open_at(eye, head, 70.0);
    let (count, _) = red_box(&frame(&mut headless));
    assert!(count > 100, "the character is hidden: {count} red pixels");
}

fn rgb(pixels: &[u8], x: u32, y: u32) -> [i16; 3] {
    let at = ((y * SIZE.0 + x) * 4) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2]].map(i16::from)
}

fn close(a: [i16; 3], b: [i16; 3], within: i16) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= within)
}

/// Ticks until the place's assets (the default skybox here) have landed,
/// or a few seconds pass.
fn settle(headless: &mut Headless) {
    let mut quiet = 0;
    for _ in 0..300 {
        if headless.tick(std::time::Duration::from_millis(16)) {
            quiet = 0;
        } else {
            quiet += 1;
            if quiet > 20 {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
}

/// What a place camera's orthographic view shows where nothing is in front
/// of it: the sky along its look vector, one colour from edge to edge, as
/// Studio 0.748 draws it (Play and Edit read the same: 141,143,142 under a
/// camera 12.5 studs out looking 25 degrees down, 161 to 168 red top to
/// bottom looking 3 degrees up), not black.
#[test]
fn an_orthographic_camera_shows_the_sky_ahead_of_it_where_nothing_is() {
    let dom = place();
    let mut headless = match Headless::from_dom(&dom, true) {
        Ok(headless) => headless,
        Err(why) => {
            println!("skipped: no GPU to render with ({why})");
            return;
        }
    };
    let head = [0.0f32, 5.5, 0.0];
    let at = |pitch: f32, distance: f32| {
        let pitch = pitch.to_radians();
        [
            0.0,
            head[1] - distance * pitch.sin(),
            distance * pitch.cos(),
        ]
    };
    headless.set_orthographic(true);
    headless.set_ortho_span(35.0, OrthoAxis::Vertical);
    // The editor's own orthographic view, looking up: all sky, once the
    // default skybox is in.
    headless.open_at(at(3.0, 57.0), head, 70.0);
    settle(&mut headless);
    let editor = frame(&mut headless);
    if rgb(&editor, 3, 3).iter().all(|&c| c < 10) {
        println!("skipped: the default skybox never arrived");
        return;
    }
    headless.set_place_orthographic(true);

    // Looking up, the sky fills the picture, nearly flat top to bottom.
    headless.open_at(at(3.0, 57.0), head, 70.0);
    let up = frame(&mut headless);
    let (top, low) = (rgb(&up, 3, 3), rgb(&up, 3, SIZE.1 - 4));
    println!("looking up: {top:?} {low:?}");
    assert!(top.iter().any(|&c| c > 40), "black sky: {top:?}");
    assert!(
        close(top, low, 12),
        "{top:?} at the top, {low:?} at the bottom"
    );

    // Close in and looking down, the near plane cuts the ground away at the
    // bottom of the picture, and the sky shows there instead.
    headless.open_at(at(-25.0, 12.5), head, 70.0);
    let down = frame(&mut headless);
    let bottom = SIZE.1 - 3;
    let (left, right) = (rgb(&down, 3, bottom), rgb(&down, SIZE.0 - 4, bottom));
    println!("looking down: {left:?} {right:?}");
    assert!(
        left.iter().any(|&c| c > 40),
        "black under the ground: {left:?}"
    );
    assert!(close(left, right, 3), "{left:?} and {right:?}");
}
