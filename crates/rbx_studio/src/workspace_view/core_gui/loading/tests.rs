use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{px, Size};

use super::card::{logo, tilted, CANVAS};
use super::{
    glint, icon_middle, Card, LoadingScreen, CLOSE_AFTER, CREATOR_AFTER, FRAME_AFTER, LIFT,
    LIFT_AFTER, SWING, TILT, TITLE_AFTER,
};

fn screen() -> LoadingScreen {
    LoadingScreen::new(Arc::new(Card::new("Obby".into(), None, None)))
}

/// The screen and the moment it was first drawn.
fn drawn() -> (LoadingScreen, Instant) {
    let screen = screen();
    let start = screen.start(Instant::now());
    (screen, start)
}

fn secs(s: f32) -> Duration {
    Duration::from_secs_f32(s)
}

#[test]
fn each_part_eases_in_on_its_own_clock() {
    let (screen, start) = drawn();
    for after in [0., FRAME_AFTER, TITLE_AFTER, CREATOR_AFTER] {
        assert_eq!(screen.progress(start + secs(after), after), 0.);
    }
    // The icon as recorded: about 0.43 of the way 0.12 s in, 0.9 by 0.45 s.
    assert!((screen.progress(start + secs(0.12), 0.) - 0.47).abs() < 0.05);
    assert!((screen.progress(start + secs(0.45), 0.) - 0.9).abs() < 0.03);
    assert!(screen.progress(start + secs(1.5), CREATOR_AFTER) > 0.98);
}

#[test]
fn everything_eases_out_from_where_it_got_then_the_black_lifts() {
    let (mut screen, start) = drawn();
    // Joined before the name came in: it never shows.
    let joined = start + secs(0.3);
    screen.joined(joined);
    // A second report of the join changes nothing.
    screen.joined(joined + secs(0.2));
    assert_eq!(screen.progress(joined + secs(0.1), TITLE_AFTER), 0.);
    let icon = screen.progress(joined, 0.);
    let later = screen.progress(joined + secs(0.1), 0.);
    assert!((later - icon / std::f32::consts::E).abs() < 1e-3);
    assert_eq!(screen.veil(joined + secs(LIFT_AFTER)), 1.);
    assert!(screen.veil(joined + secs(LIFT_AFTER + 0.1)) < 0.4);
    assert!(!screen.done(joined + secs(LIFT_AFTER)));
    assert!(screen.done(joined + secs(LIFT_AFTER + LIFT)));
    assert_eq!(screen.veil(joined + secs(LIFT_AFTER + LIFT)), 0.);
}

#[test]
fn the_clocks_start_on_the_first_frame_drawn() {
    let screen = screen();
    let made = Instant::now();
    // Play held the first frame up for a while: nothing has run yet.
    let first = made + secs(0.6);
    assert_eq!(screen.start(first), first);
    assert_eq!(screen.start(first + secs(1.)), first);
    assert_eq!(screen.progress(first, 0.), 0.);
    assert!(!screen.close_shown(made + CLOSE_AFTER));
    assert!(screen.close_shown(first + CLOSE_AFTER));
}

#[test]
fn the_frame_swings_between_its_ends() {
    let (screen, start) = drawn();
    // Settled, it starts nearest the icon's own turn and swings the other
    // way in one half swing.
    let at = |t: f32| screen.frame_tilt(start + secs(FRAME_AFTER + t), 1.);
    assert!((at(0.) + 11.5).abs() < 1e-3);
    assert!((at(SWING) + 18.5).abs() < 1e-3);
    assert!((at(SWING / 2.) + 15.).abs() < 1e-3);
    assert!((at(2. * SWING) + 11.5).abs() < 1e-3);
    // Coming in it is wound with its progress, as recorded (-7 at 0.6).
    assert!((screen.frame_tilt(start + secs(FRAME_AFTER), 0.608) + 7.).abs() < 0.05);
}

#[test]
fn the_glint_crosses_then_rests() {
    assert_eq!(glint(0.29), None);
    assert!((glint(0.3).unwrap() + 0.295).abs() < 1e-4);
    // Halfway across, the peak is in the middle.
    assert!((glint(0.3 + 1.13 / 2.).unwrap() - 0.5).abs() < 1e-3);
    assert_eq!(glint(0.3 + 1.2), None);
    assert!(glint(0.3 + 1.43 + 0.01).unwrap() < -0.28);
}

#[test]
fn the_icon_sits_above_the_middle_as_recorded() {
    for (w, h, y) in [
        (1000., 665., 274.5),
        (1280., 720., 302.),
        (1600., 900., 392.),
    ] {
        let (cx, cy) = icon_middle(Size::new(px(w), px(h)));
        assert_eq!((cx, cy), (w / 2., y));
    }
}

#[test]
fn the_close_button_waits() {
    let (mut screen, start) = drawn();
    assert!(!screen.close_shown(start + CLOSE_AFTER - Duration::from_millis(1)));
    assert!(screen.close_shown(start + CLOSE_AFTER));
    screen.joined(start + CLOSE_AFTER);
    assert!(screen.veil(start + CLOSE_AFTER) > 0.);
}

#[test]
fn the_icon_is_turned_with_soft_edges_and_clear_corners() {
    let red = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        64,
        64,
        image::Rgba([200, 0, 0, 255]),
    ));
    let flat = tilted(&red, 0., 1);
    let side = CANVAS as u32;
    assert_eq!(flat.dimensions(), (side, side));
    let middle = side / 2;
    assert_eq!(flat.get_pixel(middle, middle).0, [200, 0, 0, 255]);
    assert_eq!(flat.get_pixel(0, 0).0[3], 0);
    // Upright, the tile ends 78 px either side of the middle.
    assert_eq!(flat.get_pixel(middle + 77, middle).0[3], 255);
    assert_eq!(flat.get_pixel(middle + 79, middle).0[3], 0);
    let turned = tilted(&red, TILT, 2);
    assert_eq!(turned.dimensions(), (2 * side, 2 * side));
    // Turned, it reaches past where the upright edge was (78 / cos 15° =
    // 80.75 px out along the middle row, at twice the size)...
    assert_eq!(turned.get_pixel(side + 159, side).0[3], 255);
    assert_eq!(turned.get_pixel(side + 163, side).0[3], 0);
    // ...and has a partly covered edge.
    let row: Vec<u8> = (0..2 * side)
        .map(|x| turned.get_pixel(x, side + 40).0[3])
        .collect();
    assert!(row.iter().any(|&a| a > 0 && a < 255));
}

#[test]
fn the_logo_stands_in_for_a_missing_or_broken_icon() {
    let logo = logo().expect("the logo rasterizes");
    assert_eq!(logo.get_pixel(0, 0).0, [0x12, 0x12, 0x13, 255]);
    for icon in [None, Some(&b"not a png"[..])] {
        let card = Card::new("Place".into(), None, icon);
        let rest = card.tilt(TILT).expect("the logo, turned");
        assert_eq!(rest.size(0).width.0, 2 * CANVAS as i32);
        assert_eq!(card.tilt(0.).unwrap().size(0).width.0, CANVAS as i32);
    }
}

#[test]
fn an_icon_of_its_own_is_kept() {
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(64, 64, image::Rgba([200, 0, 0, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let own = Card::new("Place".into(), None, Some(&png));
    let logo = Card::new("Place".into(), None, None);
    let middle = |card: &Card| {
        let image = card.tilt(0.).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        let at = ((CANVAS as usize / 2) * CANVAS as usize + CANVAS as usize / 2) * 4;
        bytes[at..at + 4].to_vec()
    };
    assert_ne!(middle(&own), middle(&logo));
}

/// A view that draws every picture of its loading screen's card, and
/// drops a card's pictures once its screen is gone, as the viewport does.
struct Host {
    loading: Option<LoadingScreen>,
    drawn: super::Drawn,
}

impl gpui_kit::Render for Host {
    fn render(
        &mut self,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::{ParentElement as _, Styled as _};
        for image in self.drawn.retire(self.loading.as_ref().map(|l| l.card())) {
            cx.drop_image(image, Some(window));
        }
        let images = self.loading.iter().flat_map(|l| l.card().images().to_vec());
        gpui_kit::div()
            .size_full()
            .children(images.map(|image| gpui_kit::img(image).size(px(CANVAS))))
    }
}

/// The card's pictures leave the window's sprite atlas when the loading
/// screen goes: every Play left its card's 16 there, about 3 MB of GPU
/// memory a playtest.
#[gpui_kit::test]
fn the_cards_pictures_leave_the_atlas_with_the_screen(cx: &mut gpui_kit::TestAppContext) {
    let card = Arc::new(Card::new("Obby".into(), None, None));
    let bytes: usize = (card.images().iter())
        .map(|image| image.as_bytes(0).map_or(0, <[u8]>::len))
        .sum();
    assert_eq!(card.images().len(), TILT as usize + 1);
    assert!(bytes > 2_500_000, "{bytes}");
    let shown = card.clone();
    let (host, cx) = cx.add_window_view(move |_, _| Host {
        loading: Some(LoadingScreen::new(shown)),
        drawn: super::Drawn::default(),
    });
    let held = |cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.update(|window, _| {
            (card.images().iter())
                .filter(|image| window.has_image_atlas_entry(image))
                .count()
        })
    };
    assert_eq!(held(cx), card.images().len());
    // The player is in and the screen has lifted, or the run stopped.
    host.update(cx, |host, cx| {
        host.loading = None;
        cx.notify();
    });
    assert_eq!(held(cx), 0);
}
