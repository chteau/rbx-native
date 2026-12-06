//! The loading screen over Play (local) while the player joins: the real
//! client's default one, laid out and timed off screen recordings of it
//! (Sober, 800 × 600, Text size Medium). The experience's icon on a frosted
//! card with its name and creator, the icon blurred and drifting behind,
//! "Joining server" at the bottom, a close button once it has been up a
//! while. Drawn with our own shapes and the experience's own icon; nothing
//! here comes from Roblox's CoreScripts or images.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::icons::{icon, Glyph};
use super::{tpx, WHITE};

/// The icon and the text under it fade in over this long as the screen
/// opens, and out once the player is in; then the screen goes at once.
const FADE: Duration = Duration::from_millis(500);
/// The close button shows after the screen has been up this long.
const CLOSE_AFTER: Duration = Duration::from_millis(4700);
/// The icon's shine crosses it once in this long, then starts over.
const SHINE_PERIOD: f32 = 2.0;
/// The blurred icon behind goes once around its path in this long.
const DRIFT_PERIOD: f32 = 20.0;

const ICON: f32 = 150.;
const ICON_RADIUS: f32 = 8.;
/// The card: as wide whatever the name, its top edge through the icon's
/// middle, centred on the screen.
const CARD_WIDTH: f32 = 428.;
const CARD_PAD: f32 = 24.;
const TITLE_GAP: f32 = 14.;
const CREATOR_GAP: f32 = 16.;
const CARD_BOTTOM: f32 = 14.;
const TITLE: f32 = 16.;
const CREATOR: f32 = 16.;
const STATUS: f32 = 11.;
const STATUS_BOTTOM: f32 = 18.;
const BADGE_GAP: f32 = 7.;

const BACKGROUND: u32 = 0x17181f;
const CARD: u32 = 0x212226c4;
const SUBTLE: u32 = 0xd6d7dd;
/// The pale cast on the icon, and the tile shown while there is none.
const ICON_CAST: u32 = 0xffffff21;
const NO_ICON: u32 = 0xffffff3d;

/// What the screen says of the experience, and its pictures.
pub(crate) struct Card {
    pub(crate) name: String,
    /// The creator's name and whether they carry the verified badge.
    pub(crate) creator: Option<(String, bool)>,
    icon: Option<Arc<RenderImage>>,
    /// The icon blurred, for behind the card.
    backdrop: Option<Arc<RenderImage>>,
}

impl Card {
    /// `icon` is the experience icon's encoded bytes, when it has one.
    pub(crate) fn new(name: String, creator: Option<(String, bool)>, icon: Option<&[u8]>) -> Self {
        let decoded = icon.and_then(|bytes| image::load_from_memory(bytes).ok());
        let to_image = |image: image::RgbaImage| {
            let (w, h) = image.dimensions();
            crate::render_image::to_render_image(image.into_raw(), w, h)
        };
        Card {
            name,
            creator,
            backdrop: decoded.as_ref().and_then(|i| to_image(backdrop(i))),
            icon: decoded.and_then(|i| to_image(i.to_rgba8())),
        }
    }
}

/// The icon small and blurred, on a clear margin so its edges blur away
/// too: the icon is drawn about 4.4 times its card size, and the blur of
/// the recorded screen (edges spread over some 40 px) is this at 96 px.
const BACKDROP_ICON: u32 = 96;
const BACKDROP_SIZE: u32 = 128;

fn backdrop(icon: &image::DynamicImage) -> image::RgbaImage {
    let small = icon.resize_exact(
        BACKDROP_ICON,
        BACKDROP_ICON,
        image::imageops::FilterType::Triangle,
    );
    let mut canvas = image::RgbaImage::new(BACKDROP_SIZE, BACKDROP_SIZE);
    let margin = i64::from((BACKDROP_SIZE - BACKDROP_ICON) / 2);
    image::imageops::overlay(&mut canvas, &small.to_rgba8(), margin, margin);
    image::imageops::blur(&canvas, 2.2)
}

/// The loading screen's state while it shows.
pub(crate) struct LoadingScreen {
    card: Arc<Card>,
    shown: Instant,
    /// When the player got in: the fade out starts.
    joined: Option<Instant>,
}

impl LoadingScreen {
    pub(crate) fn new(card: Arc<Card>) -> Self {
        LoadingScreen {
            card,
            shown: Instant::now(),
            joined: None,
        }
    }

    pub(crate) fn joined(&mut self, at: Instant) {
        self.joined.get_or_insert(at);
    }

    /// The fade out is over: the game shows.
    pub(crate) fn done(&self, now: Instant) -> bool {
        self.joined.is_some_and(|at| now.duration_since(at) >= FADE)
    }

    /// How far into the fade out `now` is, 0 to 1.
    fn closing(&self, now: Instant) -> f32 {
        self.joined.map_or(0., |at| {
            (now.duration_since(at).as_secs_f32() / FADE.as_secs_f32()).min(1.)
        })
    }

    /// The icon and its text's opacity at `now`.
    fn content_opacity(&self, now: Instant) -> f32 {
        let opening = now.duration_since(self.shown).as_secs_f32() / FADE.as_secs_f32();
        (opening.min(1.) - self.closing(now)).clamp(0., 1.)
    }

    /// The icon and its text shrink as they fade out, each about its own
    /// middle: to 0.6 of their size by the end (0.65 measured on the last
    /// frame before the screen went, 0.45 s in).
    fn content_scale(&self, now: Instant) -> f32 {
        1. - 0.4 * self.closing(now)
    }

    fn close_shown(&self, now: Instant) -> bool {
        self.joined.is_none() && now.duration_since(self.shown) >= CLOSE_AFTER
    }
}

/// Where the blurred icon's centre is, `t` seconds in, on a `size` screen:
/// a slow loop, right and up first, back along the bottom.
fn drift(t: f32, size: Size<Pixels>) -> (f32, f32) {
    let angle = std::f32::consts::TAU * t / DRIFT_PERIOD + 0.31;
    let (w, h) = (f32::from(size.width), f32::from(size.height));
    (
        w / 2. + 0.30 * w * angle.sin(),
        0.6 * h - 0.075 * h * angle.cos(),
    )
}

/// The shine over the icon: a white band leaning like `/`, 0.65 opaque at
/// its middle, fading out 90 px either side, crossing left to right at
/// 160 px a second. One frame per 1/30 s of [`SHINE_PERIOD`], made once.
const SHINE_FRAMES: usize = 60;
const SHINE_SIZE: u32 = 96;

fn shine_alpha(x: f32, y: f32, t: f32) -> f32 {
    let along = x + 0.49 * y - (-46. + 160. * t);
    0.65 * (1. - along.abs() / 90.).max(0.)
}

fn shine_frames() -> &'static [Arc<RenderImage>] {
    static FRAMES: OnceLock<Vec<Arc<RenderImage>>> = OnceLock::new();
    FRAMES.get_or_init(|| {
        let scale = ICON / SHINE_SIZE as f32;
        (0..SHINE_FRAMES)
            .filter_map(|frame| {
                let t = frame as f32 * SHINE_PERIOD / SHINE_FRAMES as f32;
                let mut pixels = Vec::with_capacity((SHINE_SIZE * SHINE_SIZE * 4) as usize);
                for y in 0..SHINE_SIZE {
                    for x in 0..SHINE_SIZE {
                        let a = shine_alpha((x as f32 + 0.5) * scale, (y as f32 + 0.5) * scale, t);
                        pixels.extend([255, 255, 255, (a * 255.).round() as u8]);
                    }
                }
                crate::render_image::to_render_image(pixels, SHINE_SIZE, SHINE_SIZE)
            })
            .collect()
    })
}

/// The screen on a `size` view at `now`; `close` is the close button's
/// click.
pub(super) fn loading_screen(
    screen: &LoadingScreen,
    size: Size<Pixels>,
    now: Instant,
    close: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let card = &screen.card;
    let t = now.duration_since(screen.shown).as_secs_f32();
    let height = f32::from(size.height);
    let lines = f32::from(tpx(TITLE))
        + card
            .creator
            .as_ref()
            .map_or(0., |_| CREATOR_GAP + f32::from(tpx(CREATOR)));
    let card_height = ICON / 2. + TITLE_GAP + lines + CARD_BOTTOM;
    let card_top = ((height - card_height) / 2.).ceil();
    let side = 0.825 * f32::from(size.width.max(size.height)) * BACKDROP_SIZE as f32
        / BACKDROP_ICON as f32;
    let (cx, cy) = drift(t, size);
    let scale = screen.content_scale(now);
    let (title, creator) = (f32::from(tpx(TITLE)), f32::from(tpx(CREATOR)));
    let title_middle = card_top + ICON / 2. + TITLE_GAP + title / 2.;
    let creator_middle = title_middle + title / 2. + CREATOR_GAP + creator / 2.;
    let shine = shine_frames()
        .get((t % SHINE_PERIOD / SHINE_PERIOD * SHINE_FRAMES as f32) as usize % SHINE_FRAMES)
        .cloned();
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .bg(rgb(BACKGROUND))
        .when_some(card.backdrop.clone(), |this, backdrop| {
            // Its outermost texel left out: stretched this far, sampling
            // there picks up the atlas's next image as a bright seam.
            let texel = side / BACKDROP_SIZE as f32;
            this.child(
                div()
                    .absolute()
                    .left(px(cx - side / 2. + texel))
                    .top(px(cy - side / 2. + texel))
                    .size(px(side - 2. * texel))
                    .overflow_hidden()
                    .child(
                        img(backdrop)
                            .absolute()
                            .left(px(-texel))
                            .top(px(-texel))
                            .size(px(side)),
                    ),
            )
        })
        .child(div().absolute().inset_0().bg(linear_gradient(
            180.,
            linear_color_stop(rgba(0x00000000), 0.55),
            linear_color_stop(rgba(0x00000073), 1.),
        )))
        .child(
            row(card_top, card_height)
                .opacity(1. - screen.closing(now))
                .child(
                    div()
                        .w(px(CARD_WIDTH))
                        .h_full()
                        .rounded(px(8.))
                        .bg(rgba(CARD)),
                ),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .opacity(screen.content_opacity(now))
                .child(
                    row(card_top - ICON / 2. * scale, ICON * scale).child(experience_icon(
                        card,
                        shine,
                        ICON * scale,
                    )),
                )
                .child(
                    row(title_middle - title / 2. * scale, title * scale).child(
                        div()
                            .max_w(px(CARD_WIDTH - 2. * CARD_PAD))
                            .truncate()
                            .line_height(px(title * scale))
                            .text_size(px(title * scale))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(WHITE))
                            .child(card.name.clone()),
                    ),
                )
                .when_some(card.creator.clone(), |this, (name, verified)| {
                    this.child(
                        row(creator_middle - creator / 2. * scale, creator * scale).child(
                            div()
                                .max_w(px(CARD_WIDTH - 2. * CARD_PAD))
                                .flex()
                                .items_center()
                                .gap(px(BADGE_GAP * scale))
                                .line_height(px(creator * scale))
                                .text_size(px(creator * scale))
                                .text_color(rgb(SUBTLE))
                                .child(div().truncate().child(name))
                                // The tile is 3/4 of the glyph's canvas: a
                                // badge as tall as the name's capitals.
                                .when(verified, |this| {
                                    this.child(
                                        div()
                                            .m(px(-2.7 * scale))
                                            .child(icon(Glyph::Verified, 21.3 * scale)),
                                    )
                                }),
                        ),
                    )
                }),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(STATUS_BOTTOM))
                .flex()
                .justify_center()
                .h(tpx(STATUS))
                .line_height(tpx(STATUS))
                .text_size(tpx(STATUS))
                .text_color(rgb(SUBTLE))
                .child(t!("coregui-joining-server")),
        )
        .when(screen.close_shown(now), |this| {
            this.child(
                div()
                    .id("loading-close")
                    .absolute()
                    .left(px(35.))
                    .top(px(13.))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, close)
                    .child(icon(Glyph::Dismiss, 54.)),
            )
        })
}

/// A full-width strip `height` tall at `top`, its content centred.
fn row(top: f32, height: f32) -> Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .top(px(top))
        .h(px(height))
        .flex()
        .items_center()
        .justify_center()
}

fn experience_icon(card: &Card, shine: Option<Arc<RenderImage>>, size: f32) -> Div {
    let radius = ICON_RADIUS * size / ICON;
    let tile = || div().absolute().inset_0().rounded(px(radius));
    let picture =
        |image: Arc<RenderImage>| img(image).absolute().size(px(size)).rounded(px(radius));
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .map(|this| match card.icon.clone() {
            Some(image) => this.child(picture(image)).child(tile().bg(rgba(ICON_CAST))),
            None => this.child(tile().bg(rgba(NO_ICON))),
        })
        .when_some(shine, |this, shine| this.child(picture(shine)))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use gpui_kit::{px, Size};

    use super::{
        drift, shine_alpha, shine_frames, Card, LoadingScreen, CLOSE_AFTER, DRIFT_PERIOD, FADE,
        ICON, SHINE_FRAMES,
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
    fn a_card_without_an_icon_has_no_pictures() {
        let card = Card::new(
            "Place".into(),
            Some(("Builder".into(), false)),
            Some(b"not a png"),
        );
        assert!(card.icon.is_none() && card.backdrop.is_none());
    }
}
