//! The frame-time overlay (Viewport › Performance › Frame-time overlay):
//! what one second of frames cost, split where a slow device loses its
//! time, so a tester on a phone can read the numbers off and send them.
//!
//! - UI: GPUI's layout and paint, and its present (building the GPU
//!   commands, waiting for the next swapchain image, presenting), from the
//!   counters the vendored GPUI keeps (`gpui::take_frame_timing`).
//! - 3D: the viewport's render thread, as `workspace_view::stats` times it.
//! - The UI's adapter (GPUI's own `gpu_specs`), the 3D view's, the API the
//!   Android app picked and why, memory, and on Android the thermal status.
//!
//! Refreshed once a second by a timer that only runs while it is on.

use std::time::{Duration, Instant};

use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::tokens;
use crate::workspace_view::ViewNumbers;

use super::Shell;

const EVERY: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct Overlay {
    lines: Vec<String>,
    sampled: Option<Instant>,
    ticking: Option<Task<()>>,
}

/// One second of the UI's frames, as rates and averages.
#[derive(Debug, Clone, Copy, PartialEq)]
struct UiSecond {
    fps: f32,
    draw_ms: f32,
    present_ms: f32,
}

impl UiSecond {
    fn of(timing: FrameTiming, elapsed: Duration) -> UiSecond {
        let average = |total: Duration, count: u64| {
            if count == 0 {
                0.
            } else {
                total.as_secs_f32() * 1000. / count as f32
            }
        };
        UiSecond {
            fps: timing.presents as f32 / elapsed.as_secs_f32().max(1e-3),
            draw_ms: average(timing.draw, timing.draws),
            present_ms: average(timing.present, timing.presents),
        }
    }
}

/// Memory, in MB, of the process and the device.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Memory {
    app_mb: f64,
    available_mb: u64,
    total_mb: u64,
}

fn memory() -> Memory {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    Memory {
        app_mb: rbx_lua::profiler::resident_mb(),
        available_mb: system.available_memory() >> 20,
        total_mb: system.total_memory() >> 20,
    }
}

fn ms(value: f32) -> String {
    format!("{value:.1}")
}

fn heat(status: i32) -> &'static str {
    match status {
        0 => t!("mobileperf-heat-none"),
        1 => t!("mobileperf-heat-light"),
        2 => t!("mobileperf-heat-moderate"),
        3 => t!("mobileperf-heat-severe"),
        4 => t!("mobileperf-heat-critical"),
        5 => t!("mobileperf-heat-emergency"),
        _ => t!("mobileperf-heat-shutdown"),
    }
}

fn lines(
    ui: UiSecond,
    view: Option<&ViewNumbers>,
    gpus: (Option<String>, Option<String>),
    memory: Memory,
) -> Vec<String> {
    let mut lines = vec![
        t!("mobileperf-overlay-fps", fps = format!("{:.0}", ui.fps)),
        t!(
            "mobileperf-overlay-ui",
            draw = ms(ui.draw_ms),
            present = ms(ui.present_ms)
        ),
    ];
    if let Some(view) = view {
        let [render, readback, upload] = view.costs.map(|cost| cost.as_secs_f32() * 1000.);
        lines.push(if view.resting {
            t!("mobileperf-overlay-view-idle").to_owned()
        } else {
            t!(
                "mobileperf-overlay-view",
                fps = format!("{:.0}", view.fps),
                render = ms(render),
                readback = ms(readback),
                upload = ms(upload)
            )
        });
        let effective = view.effective;
        lines.push(t!(
            "mobileperf-overlay-scale",
            scale = format!("{:.0}", effective.map_or(100., |e| e.render_scale * 100.)),
            cap = effective.and_then(|e| e.fps).map_or_else(
                || t!("mobileperf-overlay-no-cap").to_owned(),
                |fps| fps.to_string()
            ),
            level = view.level
        ));
        if cfg!(target_os = "android") {
            lines.push(t!("mobileperf-overlay-heat", status = heat(view.thermal)));
        }
    }
    let (ui_gpu, view_gpu) = gpus;
    if let Some(name) = ui_gpu {
        lines.push(t!("mobileperf-overlay-gpu-ui", name = name));
    }
    if let Some(name) = view_gpu {
        lines.push(t!("mobileperf-overlay-gpu-view", name = name));
    }
    if let Some(choice) = crate::mobile::gpu_choice::launched() {
        lines.push(t!(
            "mobileperf-overlay-api",
            api = format!("{:?}", choice.api),
            why = format!("{:?}", choice.reason)
        ));
    }
    lines.push(t!(
        "mobileperf-overlay-ram",
        app = format!("{:.0}", memory.app_mb),
        free = format!("{:.1}", memory.available_mb as f64 / 1024.),
        total = format!("{:.1}", memory.total_mb as f64 / 1024.)
    ));
    lines
}

impl Shell {
    /// Starts or stops the second-by-second refresh, with the overlay.
    fn sync_perf_overlay(&mut self, cx: &mut Context<Self>) {
        self.sync_stats(cx);
        let on = self.performance().overlay;
        if !on {
            self.perf_overlay = Overlay::default();
            return;
        }
        if self.perf_overlay.ticking.is_some() {
            return;
        }
        // Counted from now: whatever piled up while it was off is dropped.
        take_frame_timing();
        self.perf_overlay.sampled = Some(Instant::now());
        self.perf_overlay.ticking = Some(cx.spawn(async move |shell, cx| loop {
            cx.background_executor().timer(EVERY).await;
            if shell.update(cx, |_, cx| cx.notify()).is_err() {
                return;
            }
        }));
    }

    pub(super) fn perf_overlay(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.performance().overlay != self.perf_overlay.ticking.is_some() {
            self.sync_perf_overlay(cx);
        }
        self.perf_overlay.ticking.as_ref()?;
        let now = Instant::now();
        let elapsed = self
            .perf_overlay
            .sampled
            .map_or(EVERY, |at| now.duration_since(at));
        if elapsed >= EVERY || self.perf_overlay.lines.is_empty() {
            let ui = UiSecond::of(take_frame_timing(), elapsed);
            let view = self.viewport.read(cx).overlay_numbers();
            let ui_gpu = window.gpu_specs().map(|specs| {
                format!(
                    "{} ({}, {})",
                    specs.device_name, specs.driver_name, specs.driver_info
                )
            });
            self.perf_overlay.lines = lines(
                ui,
                Some(&view),
                (ui_gpu, rbx_viewer::chosen_adapter()),
                memory(),
            );
            self.perf_overlay.sampled = Some(now);
        }
        Some(
            v_flex()
                .absolute()
                .top(px(44.))
                .right(px(8.))
                .max_w(px(520.))
                .p(px(6.))
                .gap(px(1.))
                .rounded(px(4.))
                // Fixed colours, not the theme's: the readout has to stay
                // legible over any theme and any picture in the viewport.
                .bg(rgba(0x101010c8))
                .font_family(tokens::font_mono())
                .text_size(px(11.))
                .line_height(px(14.))
                .text_color(rgb(0xe8e8e8))
                .children(self.perf_overlay.lines.iter().cloned())
                // Touch: nothing to select the text with, so a button copies
                // it, with the device it came from, for a bug report.
                .when(crate::mobile::layout::enabled(), |this| {
                    let report = self.perf_overlay.lines.join("\n");
                    this.top(px(64.)).child(
                        div()
                            .id("perf-copy")
                            .mt(px(6.))
                            .h(px(40.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .bg(rgba(0xffffff22))
                            .font_family(tokens::font_ui())
                            .text_size(px(13.))
                            .child(t!("mobileui-copy-report"))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                let full = format!(
                                    "{report}\nrbx-native {}\n{}",
                                    env!("CARGO_PKG_VERSION"),
                                    std::env::consts::ARCH
                                );
                                cx.write_to_clipboard(ClipboardItem::new_string(full));
                                shell.mobile_say(t!("mobileui-copied"), cx);
                            })),
                    )
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_kit::FrameTiming;

    use super::{lines, Memory, UiSecond, ViewNumbers};

    #[test]
    fn a_second_of_ui_frames_reads_as_a_rate_and_two_averages() {
        let second = UiSecond::of(
            FrameTiming {
                draws: 50,
                draw: Duration::from_millis(150),
                presents: 40,
                present: Duration::from_millis(200),
            },
            Duration::from_secs(2),
        );
        assert_eq!(
            second,
            UiSecond {
                fps: 20.,
                draw_ms: 3.,
                present_ms: 5.
            }
        );
        // Nothing drawn reads as zeros, not as NaN.
        let idle = UiSecond::of(FrameTiming::default(), Duration::from_secs(1));
        assert_eq!((idle.fps, idle.draw_ms, idle.present_ms), (0., 0., 0.));
    }

    #[test]
    fn the_lines_carry_every_number() {
        let view = ViewNumbers {
            fps: 29.6,
            resting: false,
            costs: [
                Duration::from_micros(8_400),
                Duration::from_micros(3_000),
                Duration::from_micros(1_300),
            ],
            effective: Some(crate::settings::Effective {
                render_scale: 0.75,
                fps: Some(30),
            }),
            level: 1,
            thermal: 0,
        };
        let shown = lines(
            UiSecond {
                fps: 30.,
                draw_ms: 4.3,
                present_ms: 9.,
            },
            Some(&view),
            (
                Some("Mali-G52 (Mali, v1)".to_owned()),
                Some("Mali-G52 (Vulkan)".to_owned()),
            ),
            Memory {
                app_mb: 412.4,
                available_mb: 1126,
                total_mb: 3686,
            },
        )
        .join("\n");
        for expected in [
            "30",
            "4.3",
            "9.0",
            "8.4",
            "3.0",
            "1.3",
            "75",
            "Mali-G52 (Mali, v1)",
            "412",
            "1.1",
            "3.6",
        ] {
            assert!(shown.contains(expected), "{expected} missing from\n{shown}");
        }
    }
}
