//! Viewport › Performance: one slider from Battery saver to Pretty, the
//! frame-time overlay, and under Advanced what the slider is made of (and,
//! on Android, the graphics API and the thermal step-down). See
//! `settings::Performance` and `settings::Tier`.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::settings::{FpsCap, GpuBackend, Performance, TextureCap, Tier};

use super::super::Shell;
use super::kit::{readout, segmented, slider, toggle, Row, Section};
use super::SettingsWindow;
use crate::tokens;

/// Every row sets one field over the shell's current settings.
fn update(shell: &mut Shell, cx: &mut Context<Shell>, change: impl FnOnce(&mut Performance)) {
    let mut performance = shell.performance();
    change(&mut performance);
    shell.set_performance(performance, cx);
}

fn fps_label(cap: FpsCap) -> &'static str {
    match cap {
        FpsCap::Display => t!("mobileperf-fps-display"),
        FpsCap::Fps60 => "60 fps",
        FpsCap::Fps30 => "30 fps",
    }
}

fn texture_label(cap: TextureCap) -> &'static str {
    match cap {
        TextureCap::Full => t!("mobileperf-texture-full"),
        TextureCap::Px512 => "512 px",
        TextureCap::Px256 => "256 px",
    }
}

fn backend_label(backend: GpuBackend) -> &'static str {
    match backend {
        GpuBackend::Auto => t!("mobileperf-api-auto"),
        GpuBackend::Vulkan => "Vulkan",
        GpuBackend::Gles => "OpenGL ES",
    }
}

impl SettingsWindow {
    pub(super) fn performance(&mut self, now: Performance, cx: &mut Context<Self>) -> Section {
        let defaults = Performance::default();
        let quality = self.shell.read(cx).quality_choice;
        let tier = Tier::of(now, quality);
        let scale = h_flex()
            .gap(px(10.))
            .items_center()
            .child(slider(&self.sliders.render_scale, cx))
            .child(readout(format!("{:.0}%", now.render_scale * 100.)));
        let picks = |id: &'static str, items: Vec<(&'static str, bool, super::kit::OnPick)>| {
            segmented(id, 26., items)
        };
        let fps = picks(
            "fps-cap",
            FpsCap::ALL
                .into_iter()
                .map(|cap| {
                    (
                        fps_label(cap),
                        now.fps_cap == cap,
                        self.shell_fn(move |shell, cx| update(shell, cx, |p| p.fps_cap = cap)),
                    )
                })
                .collect(),
        );
        let textures = picks(
            "texture-cap",
            TextureCap::ALL
                .into_iter()
                .map(|cap| {
                    (
                        texture_label(cap),
                        now.texture_cap == cap,
                        self.shell_fn(move |shell, cx| update(shell, cx, |p| p.texture_cap = cap)),
                    )
                })
                .collect(),
        );
        let flag = |id: &'static str, on: bool, field: fn(&mut Performance) -> &mut bool| {
            toggle(
                id,
                on,
                self.set(move |shell, cx| update(shell, cx, |p| *field(p) = !on)),
            )
        };
        let advanced = self.perf_advanced;
        let mut rows = vec![
            Row::new(t!("mobileui-perf-tier"), self.tier_slider(tier))
                .describe(t!("mobileui-perf-tier-describe")),
            Row::new(
                t!("mobileperf-overlay"),
                flag("perf-overlay", now.overlay, |p| &mut p.overlay),
            )
            .describe(t!("mobileui-perf-overlay-describe"))
            .changed(now.overlay, |shell, cx| {
                update(shell, cx, |p| p.overlay = false)
            }),
            Row::new(
                t!("mobileui-perf-advanced"),
                toggle(
                    "perf-advanced",
                    advanced,
                    cx.listener(move |this, _, _, cx| {
                        this.perf_advanced = !advanced;
                        cx.notify();
                    }),
                ),
            )
            .describe(t!("mobileui-perf-advanced-describe")),
        ];
        if !advanced {
            return Section::new(t!("mobileperf-section"), rows);
        }
        rows.extend([
            Row::new(t!("mobileperf-render-scale"), scale)
                .describe(t!("mobileperf-render-scale-describe"))
                .changed(
                    now.render_scale != defaults.render_scale,
                    move |shell, cx| update(shell, cx, |p| p.render_scale = defaults.render_scale),
                ),
            Row::new(t!("mobileperf-fps-cap"), fps)
                .describe(t!("mobileperf-fps-cap-describe"))
                .changed(now.fps_cap != defaults.fps_cap, move |shell, cx| {
                    update(shell, cx, |p| p.fps_cap = defaults.fps_cap)
                }),
            Row::new(t!("mobileperf-texture-cap"), textures)
                .describe(t!("mobileperf-texture-cap-describe"))
                .changed(now.texture_cap != defaults.texture_cap, move |shell, cx| {
                    update(shell, cx, |p| p.texture_cap = defaults.texture_cap)
                }),
            Row::new(
                t!("mobileperf-ui-effects"),
                flag("ui-effects", now.ui_effects, |p| &mut p.ui_effects),
            )
            .describe(t!("mobileperf-ui-effects-describe"))
            .changed(now.ui_effects != defaults.ui_effects, move |shell, cx| {
                update(shell, cx, |p| p.ui_effects = defaults.ui_effects)
            }),
        ]);
        if cfg!(target_os = "android") {
            rows.push(
                Row::new(
                    t!("mobileperf-thermal"),
                    flag("thermal", now.thermal, |p| &mut p.thermal),
                )
                .describe(t!("mobileperf-thermal-describe"))
                .changed(!now.thermal, |shell, cx| {
                    update(shell, cx, |p| p.thermal = true)
                }),
            );
            let backends = picks(
                "gpu-backend",
                GpuBackend::ALL
                    .into_iter()
                    .map(|backend| {
                        (
                            backend_label(backend),
                            now.gpu_backend == backend,
                            self.shell_fn(move |shell, cx| {
                                update(shell, cx, |p| p.gpu_backend = backend)
                            }),
                        )
                    })
                    .collect(),
            );
            rows.push(
                Row::new(t!("mobileperf-api"), backends)
                    .describe(t!("mobileperf-api-describe"))
                    .changed(now.gpu_backend != GpuBackend::Auto, |shell, cx| {
                        update(shell, cx, |p| p.gpu_backend = GpuBackend::Auto)
                    }),
            );
        }
        Section::new(t!("mobileperf-section"), rows)
    }

    /// Three stops on a rail, Battery saver, Balanced, Pretty; off every
    /// stop (a knob moved under Advanced) it reads Custom.
    fn tier_slider(&self, tier: Option<Tier>) -> impl IntoElement {
        let at = tier.and_then(|tier| Tier::ALL.iter().position(|t| *t == tier));
        let stops = Tier::ALL.into_iter().enumerate().map(|(index, stop)| {
            let on = at == Some(index);
            v_flex()
                .id(("perf-tier", index))
                .flex_1()
                .items_center()
                .gap(px(6.))
                .py(px(6.))
                .rounded(tokens::radius_container())
                .cursor_pointer()
                .hover(|this| this.bg(tokens::hover_subtle()))
                .child(
                    div()
                        .size(px(if on { 18. } else { 10. }))
                        .rounded_full()
                        .border_2()
                        .border_color(if on {
                            tokens::check_on()
                        } else {
                            tokens::border2()
                        })
                        .bg(if on { tokens::knob() } else { tokens::dock() }),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .when(on, |this| {
                            this.text_color(tokens::check_on())
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .child(tier_label(stop)),
                )
                .on_click(self.set(move |shell, cx| {
                    shell.set_performance(stop.apply(shell.performance()), cx);
                    shell.set_quality(stop.quality(), cx);
                }))
        });
        v_flex()
            .w(px(300.))
            .relative()
            .child(
                div()
                    .absolute()
                    .top(px(14.))
                    .left(px(50.))
                    .right(px(50.))
                    .h(px(2.))
                    .bg(tokens::border2()),
            )
            .child(h_flex().children(stops))
            .when(tier.is_none(), |this| {
                this.child(
                    div()
                        .text_size(px(11.))
                        .text_color(tokens::text3())
                        .child(t!("mobileui-perf-custom")),
                )
            })
    }
}

fn tier_label(tier: Tier) -> &'static str {
    match tier {
        Tier::Battery => t!("mobileui-perf-battery"),
        Tier::Balanced => t!("mobileui-perf-balanced"),
        Tier::Pretty => t!("mobileui-perf-pretty"),
    }
}
