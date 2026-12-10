//! Viewport › Performance: the low-end preset and what it is made of, the
//! frame-time overlay and, on Android, the graphics API and the thermal
//! step-down (see `settings::Performance`).

use gpui_kit::component::h_flex;
use gpui_kit::*;
use rbx_viewer::QualityLevel;

use crate::settings::{FpsCap, GpuBackend, Performance, TextureCap};

use super::super::Shell;
use super::kit::{readout, secondary_button, segmented, slider, toggle, Row, Section};
use super::SettingsWindow;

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
        let low_end = now.is_low_end()
            && self.shell.read(cx).quality_choice == QualityLevel::Level(QualityLevel::MIN);
        let preset = h_flex()
            .gap(px(10.))
            .items_center()
            .child(readout(
                if low_end {
                    t!("mobileperf-preset-on")
                } else {
                    t!("mobileperf-preset-off")
                }
                .to_owned(),
            ))
            .child(
                secondary_button("low-end-preset", "gauge", t!("mobileperf-preset-apply"))
                    .on_click(self.set(|shell, cx| {
                        let preset = shell.performance().with_low_end();
                        shell.set_performance(preset, cx);
                        shell.set_quality(QualityLevel::Level(QualityLevel::MIN), cx);
                    })),
            );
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
        let mut rows = vec![
            Row::new(t!("mobileperf-preset"), preset).describe(t!("mobileperf-preset-describe")),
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
            Row::new(
                t!("mobileperf-overlay"),
                flag("perf-overlay", now.overlay, |p| &mut p.overlay),
            )
            .describe(t!("mobileperf-overlay-describe"))
            .changed(now.overlay, |shell, cx| {
                update(shell, cx, |p| p.overlay = false)
            }),
        ];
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
}
