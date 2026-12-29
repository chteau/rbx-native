//! Neon against Studio 0.748: a see-through part does not glow and blends
//! as Studio does (the same (255, 170, 0) part at Transparency 0 and 0.4 in
//! front of a black wall, Future, quality 21: a halo off the opaque one's
//! edge, none at all off the see-through one's, whose middle is
//! (238, 222, 0)), and an opaque part glows by the quality level.
//!
//! Needs a GPU. Without one the test says so and passes, the same way
//! `isolation.rs` does.

use rbx_dom::{CFrameData, Instance, Ref, Variant, Vector3Data, WeakDom};
use rbx_viewer::{Headless, QualityLevel};

const SIZE: (u32, u32) = (320, 160);
const DRAIN: usize = 8;
const NEON: u32 = 288;
const SMOOTH_PLASTIC: u32 = 272;

fn part(
    dom: &mut WeakDom,
    id: u32,
    x: f32,
    size: [f32; 3],
    color: [u8; 3],
    material: u32,
    transparency: f32,
) {
    let mut part = Instance::new(Ref::new(id), "Part", "Part");
    let properties = part.properties_mut();
    let [sx, sy, sz] = size;
    properties.insert(
        "size".into(),
        Variant::Vector3(Vector3Data {
            x: sx,
            y: sy,
            z: sz,
        }),
    );
    properties.insert(
        "CFrame".into(),
        Variant::CFrame(CFrameData {
            position: Vector3Data {
                x,
                y: 0.0,
                z: if material == NEON { 0.0 } else { -3.0 },
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
    );
    let [r, g, b] = color;
    properties.insert("Color3uint8".into(), Variant::Color3uint8 { r, g, b });
    properties.insert("Material".into(), Variant::Enum(material));
    properties.insert("Transparency".into(), Variant::Float32(transparency));
    dom.insert(part);
    dom.set_parent(Ref::new(id), Some(Ref::new(1)));
}

/// `Workspace { Wall, Opaque, SeeThrough }`: the two neon parts 6 studs
/// apart, the black wall behind both.
fn place() -> WeakDom {
    place_of(&[([255, 170, 0], 0.0), ([255, 170, 0], 0.4)])
}

/// The black wall with a 3-stud Neon part per `(colour, transparency)`, 6
/// studs apart and centred on the view.
fn place_of(parts: &[([u8; 3], f32)]) -> WeakDom {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(1), "Workspace", "Workspace"));
    dom.set_parent(Ref::new(1), None);
    part(
        &mut dom,
        2,
        0.0,
        [60.0, 40.0, 1.0],
        [0, 0, 0],
        SMOOTH_PLASTIC,
        0.0,
    );
    let left = -3.0 * (parts.len() as f32 - 1.0);
    for (i, (color, transparency)) in parts.iter().enumerate() {
        let x = left + 6.0 * i as f32;
        part(
            &mut dom,
            3 + i as u32,
            x,
            [3.0, 3.0, 1.0],
            *color,
            NEON,
            *transparency,
        );
    }
    dom.take_changes();
    dom
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 3] {
    let at = ((y * SIZE.0 + x) * 4) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

/// The first row above `x`'s middle that is no longer the part's own
/// saturated face, walking up from the centre: the edge.
fn top_edge(pixels: &[u8], x: u32) -> u32 {
    let cy = SIZE.1 / 2;
    let face = pixel(pixels, x, cy);
    (0..cy)
        .rev()
        .find(|&y| pixel(pixels, x, y) != face)
        .expect("an edge")
}

/// The frame `dom` draws at full quality, `None` without a GPU.
fn render(dom: &WeakDom) -> Option<Vec<u8>> {
    render_at(
        dom,
        SIZE,
        QualityLevel::MAX,
        [0.0, 0.0, 14.0],
        [0.0, 0.0, 0.0],
    )
}

fn render_at(
    dom: &WeakDom,
    size: (u32, u32),
    level: u8,
    eye: [f32; 3],
    look_at: [f32; 3],
) -> Option<Vec<u8>> {
    let mut headless = viewer(dom, eye, look_at)?;
    Some(frame_at(&mut headless, size, level))
}

fn viewer(dom: &WeakDom, eye: [f32; 3], look_at: [f32; 3]) -> Option<Headless> {
    match Headless::from_dom(dom, false) {
        Ok(mut headless) => {
            headless.open_at(eye, look_at, 70.0);
            Some(headless)
        }
        Err(why) => {
            println!("skipped: no GPU to render with ({why})");
            None
        }
    }
}

fn frame_at(headless: &mut Headless, (width, height): (u32, u32), level: u8) -> Vec<u8> {
    headless.set_quality(QualityLevel::Level(level));
    for _ in 0..DRAIN {
        headless.render_frame(width, height).expect("a frame");
    }
    headless.take_frame().expect("the last frame");
    headless.render_frame(width, height).expect("a frame");
    headless
        .take_frame()
        .expect("the compared frame")
        .expect("one frame in flight")
        .pixels
}

/// The Baseplate template's bloom, which the measurements were taken under.
fn with_template_bloom(mut dom: WeakDom) -> WeakDom {
    let lighting = Ref::new(20);
    dom.insert(Instance::new(lighting, "Lighting", "Lighting"));
    dom.set_parent(lighting, None);
    let mut bloom = Instance::new(Ref::new(21), "BloomEffect", "Bloom");
    let properties = bloom.properties_mut();
    properties.insert("Intensity".into(), Variant::Float32(1.0));
    properties.insert("Size".into(), Variant::Float32(24.0));
    properties.insert("Threshold".into(), Variant::Float32(2.0));
    dom.insert(bloom);
    dom.set_parent(Ref::new(21), Some(lighting));
    dom.take_changes();
    dom
}

#[test]
fn a_see_through_neon_part_draws_dimmer_and_does_not_glow() {
    let Some(pixels) = render(&place()) else {
        return;
    };

    // Left of centre the opaque one, right of it the see-through one.
    let (opaque, see_through) = (SIZE.0 / 2 - 24, SIZE.0 / 2 + 24);
    let cy = SIZE.1 / 2;
    let [r, g, b] = pixel(&pixels, see_through, cy);
    assert!(
        r.abs_diff(238) <= 6 && g.abs_diff(222) <= 8 && b <= 6,
        "see-through middle {:?}",
        [r, g, b]
    );
    let halo = |x: u32| pixel(&pixels, x, top_edge(&pixels, x).saturating_sub(2));
    assert!(
        halo(opaque)[0] > 60,
        "the opaque one glows: {:?}",
        halo(opaque)
    );
    assert!(
        halo(see_through)[0] < 12,
        "the see-through one doesn't: {:?}",
        halo(see_through)
    );
}

/// Opaque Neon squares its colour and glows past a line, as in Studio 0.748
/// (ShadowMap, quality 21): grey 64 reads 43 in the middle, Studio's own
/// (255, 140, 0) reads (255, 251, 33), grey 192 glows as white does and
/// grey 160 not at all. The camera here sits closer than Studio's did, so
/// the halo is only checked for being there.
#[test]
fn opaque_neon_squares_its_colour_and_glows_past_a_line() {
    let dom = with_template_bloom(place_of(&[
        ([64, 64, 64], 0.0),
        ([255, 140, 0], 0.0),
        ([160, 160, 160], 0.0),
        ([192, 192, 192], 0.0),
    ]));
    let Some(pixels) = render(&dom) else {
        return;
    };
    // 6 studs at 14 away under a 70 degree view, 160 px tall: 49 px apart.
    let column = |i: u32| SIZE.0 / 2 - 73 + 49 * i;
    let cy = SIZE.1 / 2;

    let grey = pixel(&pixels, column(0), cy);
    assert!(grey[0].abs_diff(43) <= 8, "grey 64 middle {grey:?}");
    let orange = pixel(&pixels, column(1), cy);
    assert!(
        orange[0] == 255 && orange[1] >= 230 && orange[2] <= 40,
        "orange middle {orange:?}"
    );
    // The glow is a couple of pixels wide at this size: read the row past the
    // face's smoothed edge.
    let halo = |x: u32| pixel(&pixels, x, top_edge(&pixels, x) - 1);
    assert!(
        halo(column(3))[0] > 25,
        "grey 192 glows: {:?}",
        halo(column(3))
    );
    assert!(
        halo(column(2))[0] < 12,
        "grey 160 doesn't: {:?}",
        halo(column(2))
    );
}

/// See-through Neon blends in the square root of radiance, as in Studio 0.748
/// (Future, quality 21, Transparency 0.4 over a black wall): grey 60 stays dark
/// at 14 rather than turning light grey, grey 128 reads 148 and (0, 85, 255)
/// reads (0, 47, 238) rather than cyan. The wall here is near-black and lit,
/// not black, hence the slack.
#[test]
fn a_see_through_neon_part_keeps_its_colour() {
    let Some(pixels) = render(&place_of(&[
        ([60, 60, 60], 0.4),
        ([128, 128, 128], 0.4),
        ([0, 85, 255], 0.4),
    ])) else {
        return;
    };
    let column = |i: u32| SIZE.0 / 2 - 49 + 49 * i;
    let cy = SIZE.1 / 2;
    let near = |got: [u8; 3], want: [u8; 3]| got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 12);

    let dark = pixel(&pixels, column(0), cy);
    assert!(near(dark, [14, 14, 14]), "grey 60 middle {dark:?}");
    let grey = pixel(&pixels, column(1), cy);
    assert!(near(grey, [148, 148, 148]), "grey 128 middle {grey:?}");
    let blue = pixel(&pixels, column(2), cy);
    assert!(near(blue, [0, 47, 238]), "blue middle {blue:?}");
}

/// Opaque Neon grey 60 and 128, (255, 140, 0) and (0, 85, 255) at every glow
/// Studio has, read in Studio 0.751 (24 studs off at 397, 720 and 1080 pixels
/// tall, `EditQualityLevel` 1, 6 and 21, averaged): the middle of each part
/// and the glow a hundredth of the frame, 4 pixels here, over its top edge. Without the
/// glow (levels 1 to 5) the middles are what Neon's colour alone gives; the
/// glow puts the weaker channels back, a little at 6 to 11 and more from 12.
#[test]
fn opaque_neon_glows_by_the_level_as_studio_does() {
    const VIEW: (u32, u32) = (759, 397);
    let mut dom = with_template_bloom(place_of(&[
        ([60, 60, 60], 0.0),
        ([128, 128, 128], 0.0),
        ([255, 140, 0], 0.0),
        ([0, 85, 255], 0.0),
    ]));
    // Future, as the place Studio was measured in.
    dom.get_mut(Ref::new(20))
        .expect("Lighting")
        .properties_mut()
        .insert("Technology".into(), Variant::Enum(4));
    dom.take_changes();
    // Studio's own framing: the parts 22, 16, 10 and 4 studs left of the eye
    // and 8 above it.
    let (eye, look_at) = ([13.0, -8.0, 24.0], [13.0, -8.0, 0.0]);
    let per_stud = 198.5 / (35.0f32.to_radians().tan() * 23.5);
    let column = |i: usize| (379.5 + per_stud * (-22.0 + 6.0 * i as f32)).round() as u32;
    let (middle, over) = (
        (198.5 - per_stud * 8.0).round() as u32,
        (198.5 - per_stud * 9.5 - 4.0).round() as u32,
    );
    let read = |pixels: &[u8], x: u32, y: u32| {
        let at = ((y * VIEW.0 + x) * 4) as usize;
        [pixels[at], pixels[at + 1], pixels[at + 2]]
    };
    let near = |got: [u8; 3], want: [u8; 3], slack: u8| {
        got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= slack)
    };

    // One viewer stepped through the levels, as the frame rate manager does:
    // the reduced glow builds a deeper bloom chain than the full one.
    let Some(mut headless) = viewer(&dom, eye, look_at) else {
        return;
    };
    let mut halos = Vec::new();
    for (level, middles) in [
        (1, [[31; 3], [215; 3], [253, 231, 0], [0, 99, 253]]),
        (6, [[31; 3], [215; 3], [255, 249, 0], [0, 151, 254]]),
        (21, [[31; 3], [215; 3], [254, 253, 1], [0, 180, 255]]),
        (12, [[31; 3], [215; 3], [254, 253, 1], [0, 180, 255]]),
    ] {
        let pixels = frame_at(&mut headless, VIEW, level);
        for (i, want) in middles.into_iter().enumerate() {
            let got = read(&pixels, column(i), middle);
            assert!(
                near(got, want, 8),
                "Q{level} part {i} middle {got:?}, Studio {want:?}"
            );
            // The tone curve tops out at 253, and only a glow lifts a
            // channel past it.
            if i == 2 {
                assert_eq!(got[0] > 253, level > 1, "Q{level} orange red {}", got[0]);
            }
        }
        halos.push([
            read(&pixels, column(2), over),
            read(&pixels, column(3), over),
        ]);
    }

    let [off, reduced, full] = [halos[0], halos[1], halos[2]];
    assert!(
        near(halos[3][0], full[0], 8),
        "Q12 glows as Q21 does: {halos:?}"
    );
    // The wall over the parts is grey under the sun's own highlight: a glow
    // would tint it.
    let grey = |[r, g, b]: [u8; 3]| r.abs_diff(g) <= 2 && g.abs_diff(b) <= 2 && r < 30;
    assert!(grey(off[0]) && grey(off[1]), "no glow at level 1: {off:?}");
    // Studio (199, 111, 1) and (1, 21, 196).
    assert!(
        near(full[0], [199, 111, 1], 30),
        "Q21 orange glow {:?}",
        full[0]
    );
    assert!(
        near(full[1], [1, 21, 196], 30),
        "Q21 blue glow {:?}",
        full[1]
    );
    // Studio (151, 108, 0) and (0, 21, 149): fainter than the full glow, and
    // more yellow.
    assert!(
        reduced[0][0] > 90 && reduced[0][0] < full[0][0],
        "Q6 orange glow {:?}",
        reduced[0]
    );
    assert!(
        reduced[1][2] > 90 && reduced[1][2] < full[1][2],
        "Q6 blue glow {:?}",
        reduced[1]
    );
    let yellow = |[r, g, _]: [u8; 3]| f32::from(g) / f32::from(r);
    assert!(
        yellow(reduced[0]) > yellow(full[0]),
        "{reduced:?} against {full:?}"
    );
}

/// The four Neon parts and the black wall in Future, as Studio was measured.
fn future(mut dom: WeakDom, exposure: f32, bloom: Option<bool>) -> WeakDom {
    let lighting = Ref::new(20);
    let mut instance = Instance::new(lighting, "Lighting", "Lighting");
    let properties = instance.properties_mut();
    properties.insert("Technology".into(), Variant::Enum(4));
    properties.insert("Brightness".into(), Variant::Float32(3.0));
    properties.insert("ClockTime".into(), Variant::Float32(14.5));
    properties.insert("GeographicLatitude".into(), Variant::Float32(0.0));
    properties.insert("ExposureCompensation".into(), Variant::Float32(exposure));
    dom.insert(instance);
    dom.set_parent(lighting, None);
    if let Some(enabled) = bloom {
        let mut effect = Instance::new(Ref::new(21), "BloomEffect", "Bloom");
        effect
            .properties_mut()
            .insert("Enabled".into(), Variant::Bool(enabled));
        dom.insert(effect);
        dom.set_parent(Ref::new(21), Some(lighting));
    }
    dom.take_changes();
    dom
}

/// A viewer with Roblox's default sky drawn: it is fetched, so offline with
/// nothing cached there is nothing to compare against Studio.
fn with_sky(dom: &WeakDom, eye: [f32; 3], look_at: [f32; 3]) -> Option<Headless> {
    let mut headless = match Headless::from_dom(dom, true) {
        Ok(headless) => headless,
        Err(why) => {
            println!("skipped: no GPU to render with ({why})");
            return None;
        }
    };
    headless.open_at(eye, look_at, 70.0);
    let started = std::time::Instant::now();
    // Quiet for a while, not just once: a panel can still be decoding when
    // nothing is in flight.
    let mut quiet = 0;
    while quiet < 10 {
        let busy = headless.swap_assets() | (headless.assets_in_flight() > 0);
        quiet = if busy { 0 } else { quiet + 1 };
        if started.elapsed().as_secs() > 60 {
            println!("skipped: the default sky never arrived");
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Some(headless)
}

/// See-through Neon over the wall shows none of the sky's reflection up to
/// level 5, as in Studio 0.748 (Future, Transparency 0.4): grey 60 reads 14
/// and grey 128 reads 148 at levels 1 to 5, where Studio drops the
/// environment's specular (it comes back from 6, grey 60 at 17, then 22 by
/// 21; the per-level shares are checked in `quality::tests`).
#[test]
fn see_through_neon_shows_no_sky_reflection_up_to_level_five() {
    let dom = future(
        place_of(&[([60, 60, 60], 0.4), ([128, 128, 128], 0.4)]),
        0.0,
        None,
    );
    let Some(mut headless) = with_sky(&dom, [0.0, 0.0, 14.0], [0.0, 0.0, 0.0]) else {
        return;
    };
    let column = |i: u32| SIZE.0 / 2 - 24 + 49 * i;
    let cy = SIZE.1 / 2;
    for level in [1, 5] {
        let pixels = frame_at(&mut headless, SIZE, level);
        let dark = pixel(&pixels, column(0), cy);
        assert!(
            dark.iter().all(|c| c.abs_diff(14) <= 3),
            "Q{level} grey 60 middle {dark:?}, Studio 14"
        );
        let light = pixel(&pixels, column(1), cy);
        assert!(
            light.iter().all(|c| c.abs_diff(148) <= 6),
            "Q{level} grey 128 middle {light:?}, Studio 148"
        );
    }
}

/// With no BloomEffect, or a disabled one, a place still glows as Studio's
/// does under Intensity 1, Size 24, Threshold 2, and that glow reaches plain
/// surfaces too: in Studio 0.748 a sky pushed up by ExposureCompensation 2
/// reads red 237 against 212 with the glow at Intensity 0.
#[test]
fn a_place_without_a_bloom_glows_its_bright_sky_as_studio_does() {
    // Only the sky is in the frame.
    let sky = |bloom| {
        let mut headless = with_sky(
            &future(place_of(&[]), 2.0, bloom),
            [0.0, 300.0, 0.0],
            [0.0, 300.0, -40.0],
        )?;
        Some(frame_at(&mut headless, SIZE, QualityLevel::MAX))
    };
    let (Some(none), Some(disabled)) = (sky(None), sky(Some(false))) else {
        return;
    };
    assert_eq!(none, disabled, "a disabled bloom is no bloom at all");
    let red = pixel(&none, 8, 8)[0];
    // Studio reads 237 or 238; Linux's software Vulkan gives 234, and the
    // Dx12 and Metal runners 230, from how each GPU rounds the bloom chain.
    assert!(red.abs_diff(237) <= 8, "sky red {red}, Studio 237");
}

/// How far the glow reaches is a share of the frame at every height: half of
/// what is off the edge is left a fiftieth of the frame out, and nothing past
/// a twentieth (Studio 0.751 at 360 to 1080 pixels tall). It used to be gone
/// before the fiftieth.
#[test]
fn the_glow_reaches_as_far_across_the_frame_at_every_height() {
    let dom = future(place_of(&[([0, 170, 255], 0.0)]), 0.0, None);
    let (eye, look_at) = ([0.0, 0.0, 24.0], [0.0, 0.0, 0.0]);
    for height in [540u32, 1080] {
        let view = (height * 16 / 9, height);
        let Some(mut headless) = viewer(&dom, eye, look_at) else {
            return;
        };
        let pixels = frame_at(&mut headless, view, 21);
        let per_stud = height as f32 / 2.0 / (35.0f32.to_radians().tan() * 23.5);
        let edge = height as f32 / 2.0 - per_stud * 1.5;
        let blue = |out: f32| {
            let y = (edge - out * height as f32) as u32;
            i32::from(pixels[((y * view.0 + view.0 / 2) * 4 + 2) as usize])
        };
        let wall = blue(0.12);
        let (near, far) = (blue(0.02) - wall, blue(0.06) - wall);
        assert!((50..130).contains(&near), "{height}: {near} a fiftieth out");
        assert!(far < 12, "{height}: {far} past a twentieth");
    }
}
