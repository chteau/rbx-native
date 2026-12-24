//! The strip along the loading screen's bottom and the glint running
//! along it.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// The strip along the bottom, and its glint: a peak fading out
/// `GLINT_HALF` of the screen's width either side, crossing in `GLINT_RUN`
/// seconds once every `GLINT_PERIOD`, the first starting `GLINT_AFTER` in.
const STRIP: f32 = 4.;
const STRIP_COLOR: u32 = 0x282a30;
const GLINT_COLOR: u32 = 0xefeff1;
const GLINT_HALF: f32 = 0.295;
const GLINT_RUN: f32 = 1.13;
const GLINT_PERIOD: f32 = 1.43;
const GLINT_AFTER: f32 = 0.3;
const GLINT_STEPS: usize = 6;

/// Where the glint's peak is, as a share of the screen's width, `t`
/// seconds in; `None` between crossings.
pub(super) fn glint(t: f32) -> Option<f32> {
    let t = t - GLINT_AFTER;
    if t < 0. {
        return None;
    }
    let run = t % GLINT_PERIOD / GLINT_RUN;
    (run < 1.).then_some(-GLINT_HALF + run * (1. + 2. * GLINT_HALF))
}

/// The strip along the bottom of a `width` screen, with the glint at
/// `peak` (a share of the width) when one is crossing.
pub(super) fn strip(width: f32, peak: Option<f32>) -> Div {
    let half = GLINT_HALF * width;
    let step = half / GLINT_STEPS as f32;
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(STRIP))
        .overflow_hidden()
        .bg(rgb(STRIP_COLOR))
        .when_some(peak, |this, peak| {
            let at = peak * width;
            this.children((0..2 * GLINT_STEPS).map(|i| {
                // Out from the peak on either side, one step per piece.
                let (out, left) = if i < GLINT_STEPS {
                    (GLINT_STEPS - i, at - half + i as f32 * step)
                } else {
                    (i - GLINT_STEPS + 1, at + (i - GLINT_STEPS) as f32 * step)
                };
                let (near, far) = (glint_shade(out - 1), glint_shade(out));
                let (from, to) = if i < GLINT_STEPS {
                    (far, near)
                } else {
                    (near, far)
                };
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(left))
                    .w(px(step))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(from, 0.),
                        linear_color_stop(to, 1.),
                    ))
            }))
        })
}

/// The glint `steps` of [`GLINT_STEPS`] out from its peak. The recorded
/// glint fades evenly in the screen's own values, and GPUI blends a
/// gradient in light values, so it is drawn in pieces that each blend
/// little.
fn glint_shade(steps: usize) -> Rgba {
    let (near, far) = (rgb(GLINT_COLOR), rgb(STRIP_COLOR));
    let f = steps as f32 / GLINT_STEPS as f32;
    let mix = |a: f32, b: f32| a + (b - a) * f;
    Rgba {
        r: mix(near.r, far.r),
        g: mix(near.g, far.g),
        b: mix(near.b, far.b),
        a: 1.,
    }
}
