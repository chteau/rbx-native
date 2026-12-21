//! The loading screen over Play (local) while the player joins: the real
//! desktop client's default one, laid out and timed off screen recordings
//! of it (Roséline, the macOS client, at 1000 × 665, 1280 × 720 and
//! 1600 × 900, Text size Medium). The experience's icon tilted on a black
//! screen with a thin frame swinging behind it, the name and creator under
//! it, the status at the bottom over a strip with a glint running along
//! it, and a close button once it has been up a while. Drawn with our own
//! shapes and the experience's own icon; where the real client would show
//! Roblox's placeholder icon (or the place has no icon at all) RbxNative's
//! logo stands in. Nothing here comes from Roblox's scripts or images.
//!
//! Every part eases in on its own clock after the screen shows (`1 -
//! e^(-t/τ)`, which the recorded frames follow within a frame), and back
//! out from wherever it got to once the player is in; then the black lifts
//! off the game.

mod card;
mod strip;

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub(crate) use card::Card;
use strip::{glint, strip};

use super::icons::{icon, Glyph};
use super::{tpx, WHITE};

/// The icon's side, its corners' radius and how far it rests turned
/// clockwise, in degrees.
const ICON: f32 = 156.;
const ICON_RADIUS: f32 = 4.;
const TILT: f32 = 15.;
/// The icon's middle sits this far above the screen's.
const ICON_RAISE: f32 = 58.;
/// The frame behind the icon: as big, turned the other way and swinging
/// between `FRAME_TILT ± FRAME_SWING` degrees, a half swing taking
/// `SWING` seconds.
const FRAME_TILT: f32 = -15.;
const FRAME_SWING: f32 = 3.5;
const SWING: f32 = 1.8;
/// The frame's 1 px line: white over the black at about 3/4.
const FRAME_LINE: u32 = 0xffffffbf;

/// The parts' delays after the screen shows, in seconds, and how quickly
/// they ease in and (from the join) out.
const FRAME_AFTER: f32 = 0.32;
const TITLE_AFTER: f32 = 0.57;
const CREATOR_AFTER: f32 = 0.67;
const STATUS_AFTER: f32 = 0.12;
const EASE_IN: f32 = 0.19;
const EASE_OUT: f32 = 0.1;
/// The icon and frame grow from half their size as they come in; the
/// name and creator rise this far.
const RISE: f32 = 8.;
/// The black lifts off the game this long after the join, over `LIFT`
/// more.
const LIFT_AFTER: f32 = 0.45;
const LIFT: f32 = 0.4;

/// The name's and creator's text sizes, and the status's.
const TITLE: f32 = 28.;
const CREATOR: f32 = 14.5;
const STATUS: f32 = 12.5;
/// The name's capitals start this far under the icon's middle, the
/// creator's this far under the name's; the status's lowest ink (a g's
/// tail) sits this far over the bottom.
const TITLE_DROP: f32 = 115.;
const CREATOR_DROP: f32 = 37.;
const STATUS_LIFT: f32 = 26.;
const BADGE: f32 = 14.;
const BADGE_GAP: f32 = 7.;

/// The close button shows after the screen has been up this long.
const CLOSE_AFTER: Duration = Duration::from_secs(5);
const CLOSE: f32 = 48.;
const CLOSE_INSET: f32 = 20.;
const CLOSE_FILL: u32 = 0x202226;

const BACKGROUND: u32 = 0x090909;
const SUBTLE: u32 = 0x85868a;

/// The loading screen's state while it shows.
pub(crate) struct LoadingScreen {
    card: Arc<Card>,
    /// When it was first drawn: the parts' clocks start there, not when
    /// Play made it, since starting the session can hold the first frame
    /// up for a good part of a second.
    shown: Cell<Option<Instant>>,
    /// When the player got in: everything eases out.
    joined: Option<Instant>,
}

/// The card the window last drew a loading screen from. GPUI keeps every
/// picture it drew in the window's sprite atlas until told to drop it, and
/// a card is 16 of them, made anew for each Play.
#[derive(Default)]
pub(crate) struct Drawn(Option<Arc<Card>>);

impl Drawn {
    /// Takes note of the card `showing` now (`None`: no loading screen is
    /// up). Returns the pictures of the one before it once it is gone,
    /// for the caller to drop from the atlas.
    pub(crate) fn retire(&mut self, showing: Option<&Arc<Card>>) -> Vec<Arc<RenderImage>> {
        let same = match (&self.0, showing) {
            (Some(was), Some(now)) => Arc::ptr_eq(was, now),
            (None, None) => true,
            _ => false,
        };
        if same {
            return Vec::new();
        }
        let gone = std::mem::replace(&mut self.0, showing.cloned());
        gone.map_or_else(Vec::new, |card| card.images().to_vec())
    }
}

impl LoadingScreen {
    pub(crate) fn card(&self) -> &Arc<Card> {
        &self.card
    }

    pub(crate) fn new(card: Arc<Card>) -> Self {
        LoadingScreen {
            card,
            shown: Cell::new(None),
            joined: None,
        }
    }

    pub(crate) fn joined(&mut self, at: Instant) {
        self.joined.get_or_insert(at);
    }

    /// The black has lifted: the game shows.
    pub(crate) fn done(&self, now: Instant) -> bool {
        self.since_join(now).is_some_and(|t| t >= LIFT_AFTER + LIFT)
    }

    fn since_join(&self, now: Instant) -> Option<f32> {
        self.joined
            .map(|at| now.saturating_duration_since(at).as_secs_f32())
    }

    fn age(&self, at: Instant) -> f32 {
        self.shown.get().map_or(0., |shown| {
            at.saturating_duration_since(shown).as_secs_f32()
        })
    }

    /// 1 until the join, then falling away to 0.
    fn leaving(&self, now: Instant) -> f32 {
        self.since_join(now).map_or(1., |t| (-t / EASE_OUT).exp())
    }

    /// How far in the part that starts `after` seconds in is at `now`,
    /// 0 to 1: easing in, then back out from the join.
    fn progress(&self, now: Instant, after: f32) -> f32 {
        let until = self.joined.unwrap_or(now).min(now);
        let t = (self.age(until) - after).max(0.);
        (1. - (-t / EASE_IN).exp()) * self.leaving(now)
    }

    /// The black, the status, the strip and the close button's opacity.
    fn veil(&self, now: Instant) -> f32 {
        match self.since_join(now) {
            Some(t) if t >= LIFT_AFTER + LIFT => 0.,
            Some(t) if t >= LIFT_AFTER => (-(t - LIFT_AFTER) / EASE_OUT).exp(),
            _ => 1.,
        }
    }

    fn close_shown(&self, now: Instant) -> bool {
        self.age(now) >= CLOSE_AFTER.as_secs_f32()
    }

    /// Starts the clocks at `now` if this is the first frame drawn.
    fn start(&self, now: Instant) -> Instant {
        let shown = self.shown.get().unwrap_or(now);
        self.shown.set(Some(shown));
        shown
    }

    /// The frame's turn in degrees at `now`: swinging from its nearest
    /// point once it starts, wound up and down with its `progress`.
    fn frame_tilt(&self, now: Instant, progress: f32) -> f32 {
        let t = (self.age(now) - FRAME_AFTER).max(0.);
        progress * (FRAME_TILT + FRAME_SWING * (std::f32::consts::PI * t / SWING).cos())
    }
}

/// The middle of the icon on a `size` screen.
fn icon_middle(size: Size<Pixels>) -> (f32, f32) {
    (
        f32::from(size.width) / 2.,
        f32::from(size.height) / 2. - ICON_RAISE,
    )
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
    screen.start(now);
    let age = screen.age(now);
    let veil = screen.veil(now);
    let (cx, cy) = icon_middle(size);
    let (width, height) = (f32::from(size.width), f32::from(size.height));
    let shown_icon = screen.progress(now, 0.);
    let shown_frame = screen.progress(now, FRAME_AFTER);
    let shown_title = screen.progress(now, TITLE_AFTER);
    let shown_creator = screen.progress(now, CREATOR_AFTER);
    let grow = |p: f32| 0.5 + 0.5 * p;
    let (title, creator, status) = (tpx(TITLE), tpx(CREATOR), tpx(STATUS));
    // A text box is a line tall: Builder Sans' capitals start 0.13 (0.165
    // in bold) of the size under its top, a g's tail ends 1.1 under it.
    let title_top = cy + TITLE_DROP - 0.165 * f32::from(title);
    let creator_top = cy + TITLE_DROP + CREATOR_DROP - 0.13 * f32::from(creator);
    let text_width = px(width - 2. * (CLOSE_INSET + CLOSE));
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .child(div().absolute().inset_0().bg(rgb(BACKGROUND)).opacity(veil))
        .when(shown_frame > 0., |this| {
            this.child(frame(
                (cx, cy),
                ICON * grow(shown_frame) + 1.,
                screen.frame_tilt(now, shown_frame),
                screen.leaving(now),
            ))
        })
        .when_some(
            card.tilt(TILT * shown_icon).filter(|_| shown_icon > 0.),
            |this, image| {
                let side = card::CANVAS * grow(shown_icon);
                this.child(
                    img(image)
                        .absolute()
                        .left(px(cx - side / 2.))
                        .top(px(cy - side / 2.))
                        .size(px(side))
                        .opacity(shown_icon),
                )
            },
        )
        .child(
            line(title_top + RISE * (1. - shown_title), title)
                .opacity(shown_title)
                .child(
                    div()
                        .max_w(text_width)
                        .truncate()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(WHITE))
                        .child(card.name.clone()),
                ),
        )
        .when_some(card.creator.clone(), |this, (name, verified)| {
            this.child(
                line(creator_top + RISE * (1. - shown_creator), creator)
                    .opacity(shown_creator)
                    .child(
                        div()
                            .max_w(text_width)
                            .flex()
                            .items_center()
                            .gap(px(BADGE_GAP))
                            .text_color(rgb(SUBTLE))
                            .child(div().truncate().child(name))
                            // The badge's tile is 3/4 of the glyph's canvas.
                            .when(verified, |this| {
                                let glyph = BADGE * 4. / 3.;
                                this.child(
                                    div()
                                        .m(px(-(glyph - BADGE) / 2.))
                                        .relative()
                                        .top(px(1.))
                                        .child(icon(Glyph::LoadingVerified, glyph)),
                                )
                            }),
                    ),
            )
        })
        .when(age >= STATUS_AFTER, |this| {
            let status_top = height - STATUS_LIFT - 1.1 * f32::from(status);
            this.child(
                line(status_top, status)
                    .opacity(veil)
                    .text_color(rgb(WHITE))
                    .child(t!("coregui-joining-server")),
            )
            .child(strip(width, glint(age)).opacity(veil))
        })
        .when(screen.close_shown(now), |this| {
            let button = div()
                .id("loading-close")
                .absolute()
                .left(px(CLOSE_INSET))
                .top(px(CLOSE_INSET))
                .size(px(CLOSE))
                .rounded_full()
                .bg(rgb(CLOSE_FILL))
                .opacity(veil)
                .flex()
                .items_center()
                .justify_center()
                // The cross spans 16 px of the 48.
                .child(icon(Glyph::Close, 28.));
            this.child(if screen.joined.is_none() {
                button
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, close)
            } else {
                button
            })
        })
}

/// A full-width line of `size` text with its box's top at `top`, centred.
fn line(top: f32, size: Pixels) -> Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .top(px(top))
        .h(size)
        .line_height(size)
        .text_size(size)
        .flex()
        .justify_center()
}

/// The frame behind the icon: a `side` square's 1 px outline around
/// `middle`, turned `degrees` clockwise, at `opacity`.
fn frame(middle: (f32, f32), side: f32, degrees: f32, opacity: f32) -> impl IntoElement {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let half = side / 2.;
    let corners = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, y): (f32, f32)| {
        let (x, y) = (x * half, y * half);
        (middle.0 + x * cos - y * sin, middle.1 + x * sin + y * cos)
    });
    let mut color = rgba(FRAME_LINE);
    color.a *= opacity;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let points = corners.map(|(x, y)| bounds.origin + point(px(x), px(y)));
            let mut outline = PathBuilder::stroke(px(1.));
            outline.add_polygon(&points, true);
            if let Ok(path) = outline.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .size_full()
}

#[cfg(test)]
mod tests;
