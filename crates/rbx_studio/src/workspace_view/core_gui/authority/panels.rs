//! The visualizer's three panels, as Studio lays them out: monospace,
//! numbers paired in two columns, the key hints in green.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_sim::AuthorityStats;

use super::{AuthorityViz, HINT, PANEL, PREDICTED, SERVER, TEXT};

fn panel() -> Div {
    div()
        .flex()
        .flex_col()
        .min_w(px(320.))
        .whitespace_nowrap()
        .p(px(4.))
        .bg(rgba(PANEL))
        .font_family(crate::tokens::font_mono())
        .text_size(px(10.))
        .line_height(px(13.))
        .text_color(rgb(TEXT))
}

/// A panel's name, a little apart from its numbers as in Studio.
fn title(text: &'static str) -> Div {
    div().mb(px(5.)).child(text)
}

/// Two columns, as Studio pairs its numbers. The left one is as wide as
/// Studio's and grows with a longer translation instead of running under
/// the right one.
fn pairs<const N: usize>(rows: [(String, String); N]) -> Div {
    let (left, right): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
    div()
        .flex()
        .gap(px(8.))
        .child(div().min_w(px(162.)).flex_none().children(left))
        .child(div().flex_none().children(right))
}

fn hint(text: &'static str) -> Div {
    div().text_color(rgb(HINT)).child(text)
}

fn percent(share: f64) -> String {
    format!("{:.1}", share * 100.0)
}

fn swatch(colour: u32, text: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .child(div().size(px(9.)).bg(rgb(colour)))
        .child(text)
}

pub(super) fn main_panel(viz: &AuthorityViz) -> Div {
    let s = viz.stats.clone().unwrap_or_default();
    let on = viz.stats.is_some();
    panel()
        .child(title(t!("authorityviz-title")))
        .when(!on, |p| p.child(t!("authorityviz-off")))
        .when(on, |p| {
            p.child(pairs([
                (
                    t!("authorityviz-prediction", rate = percent(s.prediction)),
                    t!("authorityviz-input-accept", rate = percent(s.input_accept)),
                ),
                (
                    t!("authorityviz-step-offset", n = s.step_offset),
                    t!("authorityviz-resim", n = s.resim_steps),
                ),
                (
                    t!("authorityviz-input-latency", n = s.input_latency),
                    t!("authorityviz-max-resim", n = s.max_resim_steps),
                ),
                (
                    t!("authorityviz-predicted", n = s.predicted),
                    t!("authorityviz-fps", fps = format!("{:.1}", viz.fps)),
                ),
            ]))
            .child(t!(
                "authorityviz-radius",
                studs = format!("{:.0}", s.radius)
            ))
            .child(t!(
                "authorityviz-drops",
                old = s.drops[0],
                order = s.drops[1],
                full = s.drops[2]
            ))
        })
        .child(hint(t!("authorityviz-hint-panel")))
        .child(hint(t!("authorityviz-hint-panels")))
}

pub(super) fn timeline_panel(viz: &AuthorityViz) -> Div {
    let state = if viz.paused {
        t!("authorityviz-paused")
    } else {
        t!("authorityviz-recording")
    };
    let head = match viz.frame() {
        None => format!("{}  {state}", t!("authorityviz-waiting")),
        Some(frame) => format!(
            "{}  {state}",
            t!(
                "authorityviz-frame",
                at = viz.frames.len() - viz.back,
                of = viz.frames.len(),
                n = frame.instances.len()
            )
        ),
    };
    panel()
        .child(title(t!("authorityviz-timeline")))
        .child(head)
        .children(viz.frame().map(|frame| {
            t!(
                "authorityviz-steps",
                server = frame.server_step,
                client = frame.client_step
            )
        }))
        .child(format!(
            "{}  {}",
            if viz.boxes {
                t!("authorityviz-boxes-on")
            } else {
                t!("authorityviz-boxes-off")
            },
            if viz.labels {
                t!("authorityviz-labels-names")
            } else {
                t!("authorityviz-labels-off")
            },
        ))
        .child(hint(t!("authorityviz-hint-timeline")))
        .child(
            div()
                .flex()
                .gap(px(10.))
                .child(swatch(PREDICTED, t!("authorityviz-legend-predicted")))
                .child(swatch(SERVER, t!("authorityviz-legend-server"))),
        )
}

pub(super) fn stitch_panel(stats: Option<&AuthorityStats>) -> Div {
    let s = stats.cloned().unwrap_or_default();
    panel()
        .child(title(t!("authorityviz-stitch")))
        .child(t!(
            "authorityviz-stitch-counts",
            stitched = s.stitched,
            expired = s.expired,
            server = s.server_only,
            remote = s.collisions[0],
            local = s.collisions[1]
        ))
        .child(t!("authorityviz-stitch-live", live = s.live))
}
