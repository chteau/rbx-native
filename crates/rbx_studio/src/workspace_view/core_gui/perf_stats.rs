//! Performance Stats, the real client's strip under the top bar: six cells
//! (memory, CPU and GPU time, data sent and received, ping), each its
//! newest value and a small history graph; a click opens the cell's detail
//! panel at the top right with its current, target and average.

use std::collections::VecDeque;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{solid, tpx, WHITE};
use crate::workspace_view::WorkspaceView;

/// Samples kept: the graphs' width.
const KEPT: usize = 80;
/// The strip's top and height, under the 58 px top bar.
pub(super) const TOP: f32 = 58.;
pub(super) const HEIGHT: f32 = 42.;
const STRIP: u32 = 0x191f2485;
const SEAM: u32 = 0x2d424e;
const GRAPH: u32 = 0xd1d321;
const GOOD: u32 = 0x7ed321;
const PICKED: u32 = 0x32b5ff;
const AVERAGE: u32 = 0xd0021b;
const TOP_LABEL: u32 = 0x8a8f93;
/// The frame time the CPU and GPU cells are held against, as the real
/// client's detail panel shows it.
const TARGET_MS: f32 = 33.;

/// One reading of the run, as the strip shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PerfSample {
    /// Resident memory, MB.
    pub(crate) mem: f32,
    /// The frame's simulation time and the editor's render time, ms.
    pub(crate) cpu: f32,
    pub(crate) gpu: f32,
    /// Replication, KB/s.
    pub(crate) sent: f32,
    pub(crate) recv: f32,
    /// The round trip to the server, ms.
    pub(crate) ping: f32,
}

/// The strip's history.
#[derive(Default)]
pub(crate) struct PerfStats {
    samples: VecDeque<PerfSample>,
    /// The cell whose detail panel is open.
    pub(crate) open: Option<usize>,
}

impl PerfStats {
    pub(crate) fn push(&mut self, sample: PerfSample) {
        if self.samples.len() == KEPT {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    fn values(&self, cell: usize) -> Vec<f32> {
        self.samples.iter().map(|s| value(s, cell)).collect()
    }
}

fn value(s: &PerfSample, cell: usize) -> f32 {
    match cell {
        0 => s.mem,
        1 => s.cpu,
        2 => s.gpu,
        3 => s.sent,
        4 => s.recv,
        _ => s.ping,
    }
}

fn label(cell: usize) -> &'static str {
    match cell {
        0 => t!("coreperf-mem"),
        1 => t!("coreperf-cpu"),
        2 => t!("coreperf-gpu"),
        3 => t!("coreperf-sent"),
        4 => t!("coreperf-recv"),
        _ => t!("coreperf-ping"),
    }
}

/// A cell's value with its unit, as the real client prints it.
pub(crate) fn shown(cell: usize, v: f32) -> String {
    match cell {
        0 => format!("{v:.2} MB"),
        1 | 2 => format!("{v:.2} ms"),
        3 | 4 => format!("{v:.2} KB/s"),
        _ => format!("{v:.0} ms"),
    }
}

/// The graph's top: the largest value, rounded up to a ten.
fn scale(values: &[f32]) -> f32 {
    let most = values.iter().copied().fold(0., f32::max);
    ((most / 10.).ceil() * 10.).max(10.)
}

/// The history as bars, newest on the right: a pixel each in the strip,
/// spread over the width in the detail panel.
fn bars(values: &[f32], top: f32, height: f32, colour: u32, spread: bool) -> Div {
    div()
        .h(px(height))
        .flex()
        .items_end()
        .justify_end()
        .children(values.iter().map(|v| {
            div()
                .when(spread, |this| this.flex_1())
                .when(!spread, |this| this.w(px(1.)))
                .h(px((v / top).clamp(0., 1.) * height))
                .bg(rgb(colour))
        }))
}

/// The detail panel's graph: where it sits in the panel, measured off the
/// real client's.
const GRAPH_LEFT: f32 = 138.;
const GRAPH_TOP: f32 = 8.;
const GRAPH_W: f32 = 128.;
const GRAPH_H: f32 = 125.;

impl WorkspaceView {
    /// The strip, while Performance Stats is on.
    pub(super) fn perf_strip(&self, cx: &mut Context<Self>) -> Div {
        let perf = &self.core_gui.perf;
        let newest = perf.samples.back().copied().unwrap_or_default();
        div()
            .absolute()
            .top(px(TOP))
            .left_0()
            .right_0()
            .h(px(HEIGHT))
            .flex()
            .bg(solid(STRIP))
            .text_color(rgb(WHITE))
            .font_weight(FontWeight::BOLD)
            .children((0..6).map(|cell| {
                let values = perf.values(cell);
                let colour = if cell == 5 { GOOD } else { GRAPH };
                div()
                    .id(("core-perf", cell))
                    .relative()
                    .flex_1()
                    .h_full()
                    .px(px(10.))
                    .pt(px(8.))
                    .cursor_pointer()
                    .when(cell < 5, |this| this.border_r_1().border_color(rgb(SEAM)))
                    .child(
                        div()
                            .text_size(tpx(10.))
                            .line_height(tpx(12.))
                            .child(label(cell)),
                    )
                    .child(
                        div()
                            .text_size(tpx(9.))
                            .line_height(tpx(12.))
                            .child(shown(cell, value(&newest, cell))),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(17.))
                            .right(px(10.))
                            .w(px(KEPT as f32))
                            .child(bars(&values, scale(&values), 8., colour, false)),
                    )
                    .when(perf.open == Some(cell), |this| {
                        this.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left_0()
                                .right_0()
                                .h(px(4.))
                                .bg(rgb(PICKED)),
                        )
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            let open = &mut view.core_gui.perf.open;
                            *open = if *open == Some(cell) {
                                None
                            } else {
                                Some(cell)
                            };
                            cx.notify();
                        }),
                    )
            }))
    }

    /// The open cell's detail panel, at the top right under the strip.
    pub(super) fn perf_detail(&self) -> Option<Div> {
        let perf = &self.core_gui.perf;
        let cell = perf.open?;
        let values = perf.values(cell);
        let current = values.last().copied().unwrap_or_default();
        let average = values.iter().sum::<f32>() / values.len().max(1) as f32;
        let target = matches!(cell, 1 | 2).then_some(TARGET_MS);
        let top = scale(&values).max(target.map_or(0., |t| scale(&[t * 2.])));
        let colour = if cell == 5 { GOOD } else { GRAPH };
        let legend = |mark: Div, text: String| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().w(px(12.)).flex().justify_center().child(mark))
                .child(text)
        };
        let line_at = |v: f32, colour: u32, dotted: bool| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px((v / top).clamp(0., 1.) * GRAPH_H))
                .h(px(2.))
                .when(dotted, |this| {
                    this.border_t_2().border_dashed().border_color(rgb(WHITE))
                })
                .when(!dotted, |this| this.bg(rgb(colour)))
        };
        Some(
            div()
                .absolute()
                .top(px(TOP + HEIGHT + 10.))
                .right(px(0.))
                .w(px(306.))
                .h(px(143.))
                .p(px(10.))
                .rounded_l(px(6.))
                .bg(solid(STRIP))
                .text_color(rgb(WHITE))
                .font_weight(FontWeight::BOLD)
                .child(div().text_size(tpx(18.)).child(label(cell)))
                .child(
                    div()
                        .absolute()
                        .left(px(10.))
                        .top(px(62.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .text_size(tpx(10.))
                        .child(legend(
                            div().size(px(8.)).rounded_full().bg(rgb(colour)),
                            t!("coreperf-current", value = shown(cell, current)),
                        ))
                        .when_some(target, |this, target| {
                            this.child(legend(
                                div()
                                    .w(px(12.))
                                    .border_t_2()
                                    .border_dashed()
                                    .border_color(rgb(WHITE)),
                                t!("coreperf-target", value = shown(cell, target)),
                            ))
                        })
                        .child(legend(
                            div()
                                .w(px(12.))
                                .h(px(4.))
                                .bg(rgb(AVERAGE))
                                .border_1()
                                .border_color(rgb(WHITE)),
                            t!("coreperf-average", value = shown(cell, average)),
                        )),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(18.))
                        .top(px(10.))
                        .text_size(tpx(8.))
                        .text_color(rgb(TOP_LABEL))
                        .child(format!("{top:.2}")),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(GRAPH_LEFT))
                        .top(px(GRAPH_TOP))
                        .w(px(GRAPH_W))
                        .h(px(GRAPH_H))
                        .child(bars(&values, top, GRAPH_H, colour, true))
                        .when_some(target, |this, t| this.child(line_at(t, WHITE, true)))
                        .child(line_at(average, AVERAGE, false)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(GRAPH_LEFT + GRAPH_W + 1.))
                        .top(px(GRAPH_TOP + GRAPH_H - 7.))
                        .text_size(tpx(8.))
                        .child("0.00"),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{scale, shown, PerfSample, PerfStats, KEPT};

    #[test]
    fn values_print_with_the_real_clients_units() {
        assert_eq!(shown(0, 898.04), "898.04 MB");
        assert_eq!(shown(1, 30.523), "30.52 ms");
        assert_eq!(shown(3, 3.93), "3.93 KB/s");
        assert_eq!(shown(5, 19.4), "19 ms");
    }

    #[test]
    fn the_history_keeps_its_width_and_scales_to_a_ten() {
        let mut perf = PerfStats::default();
        for i in 0..100 {
            perf.push(PerfSample {
                cpu: i as f32 / 4.,
                ..PerfSample::default()
            });
        }
        let cpu = perf.values(1);
        assert_eq!(cpu.len(), KEPT);
        assert_eq!(scale(&cpu), 30.);
    }
}
