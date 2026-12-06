use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{px, Size};

use super::{
    backdrop, dim_to, drift, logo, shine_alpha, shine_frames, Card, LoadingScreen, BACKDROP_SIZE,
    CLOSE_AFTER, DRIFT_PERIOD, FADE, ICON, PLACEHOLDER_MEAN, SHINE_FRAMES,
};

fn screen() -> LoadingScreen {
    LoadingScreen::new(Arc::new(Card::new("Obby".into(), None, None)))
}

#[test]
fn the_content_fades_in_then_out_once_joined() {
    let mut screen = screen();
    let start = screen.shown;
    assert_eq!(screen.content_opacity(start), 0.);
    assert!((screen.content_opacity(start + FADE / 2) - 0.5).abs() < 1e-3);
    assert_eq!(screen.content_opacity(start + FADE * 4), 1.);
    let joined = start + Duration::from_secs(2);
    screen.joined(joined);
    // A second report of the join doesn't restart the fade.
    screen.joined(joined + FADE / 2);
    assert!((screen.content_opacity(joined + FADE / 4) - 0.75).abs() < 1e-3);
    assert!(!screen.done(joined + FADE / 2));
    assert!(screen.done(joined + FADE));
    assert_eq!(screen.content_scale(joined), 1.);
    assert!((screen.content_scale(joined + FADE) - 0.6).abs() < 1e-3);
}

#[test]
fn the_close_button_waits_and_goes_once_joined() {
    let mut screen = screen();
    let start = screen.shown;
    assert!(!screen.close_shown(start + CLOSE_AFTER - Duration::from_millis(1)));
    assert!(screen.close_shown(start + CLOSE_AFTER));
    screen.joined(start + CLOSE_AFTER);
    assert!(!screen.close_shown(start + CLOSE_AFTER));
}

#[test]
fn the_shine_crosses_the_icon_as_recorded() {
    // 0.33 s in, the band's middle crosses x = 2 on the icon's 14th row.
    assert!((shine_alpha(2., 14., 0.33) - 0.65).abs() < 0.03);
    // Its tail is still on the bottom right corner as it starts over...
    assert!(shine_alpha(ICON, ICON, 1.99) > 0.1);
    // ...and nothing of it is on the icon at the start.
    assert_eq!(shine_alpha(ICON, 0., 0.), 0.);
    assert_eq!(shine_frames().len(), SHINE_FRAMES);
}

#[test]
fn the_backdrop_loops_every_twenty_seconds() {
    let size = Size::new(px(800.), px(600.));
    let (x, y) = drift(0., size);
    assert!((x - 473.).abs() < 2. && (y - 317.).abs() < 2.);
    let (x2, y2) = drift(DRIFT_PERIOD, size);
    assert!((x - x2).abs() < 1e-2 && (y - y2).abs() < 1e-2);
    // Furthest right about 4 s in.
    assert!(drift(4., size).0 > 635.);
}

#[test]
fn the_logo_stands_in_for_a_missing_or_broken_icon() {
    let logo = logo().expect("the logo rasterizes");
    // The dark tile out to the corners, the white mark on it.
    assert_eq!(logo.get_pixel(0, 0).0, [0x12, 0x12, 0x13, 255]);
    let white = logo.pixels().filter(|p| p.0 == [255; 4]).count();
    assert!(white > 512 * 512 / 10, "{white} white pixels");
    for icon in [None, Some(&b"not a png"[..])] {
        let card = Card::new("Place".into(), None, icon);
        let (shown, blurred) = (card.icon.unwrap(), card.backdrop.unwrap());
        assert_eq!(shown.size(0).width.0, 512);
        assert_eq!(blurred.size(0).width.0, BACKDROP_SIZE as i32);
    }
}

#[test]
fn an_icon_of_its_own_is_kept() {
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(64, 64, image::Rgba([200, 0, 0, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let card = Card::new("Place".into(), None, Some(&png));
    assert_eq!(card.icon.unwrap().size(0).width.0, 64);
}

#[test]
fn the_logo_backdrop_is_dimmed_to_the_placeholder_brightness() {
    let mut blurred = backdrop(&image::DynamicImage::ImageRgba8(logo().unwrap().clone()));
    dim_to(&mut blurred, PLACEHOLDER_MEAN);
    let (sum, weight) = blurred.pixels().fold((0f32, 0f32), |(s, w), p| {
        let a = f32::from(p[3]) / 255.;
        let luma =
            (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])) / 255.;
        (s + luma * a, w + a)
    });
    assert!(
        (sum / weight - PLACEHOLDER_MEAN).abs() < 0.01,
        "mean {}",
        sum / weight
    );
}
