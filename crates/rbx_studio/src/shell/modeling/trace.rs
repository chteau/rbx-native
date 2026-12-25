//! A picture laid over the 3D view, to build over: concept art or a photo,
//! see-through and out of the mouse's way.

use std::path::PathBuf;

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use crate::shell::chrome;
use crate::tokens;

pub(super) struct Trace {
    path: PathBuf,
    /// Over the whole view, to trace; otherwise small in a corner, to look
    /// at.
    over: bool,
    strength: f32,
}

impl Trace {
    pub(super) fn over(self) -> Trace {
        Trace { over: true, ..self }
    }
}

impl Shell {
    pub(super) fn pick_trace(&mut self, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("modeling-trace-prompt").into()),
        });
        cx.spawn(async move |shell, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else {
                return;
            };
            if let Some(path) = paths.into_iter().next() {
                let _ = shell.update(cx, |shell, cx| shell.show_trace(path, cx));
            }
        })
        .detach();
    }

    pub(super) fn show_trace(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.modeling.trace = Some(Trace {
            path,
            over: false,
            strength: 0.45,
        });
        cx.notify();
    }

    pub(super) fn modeling_trace(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let trace = self.modeling.trace.as_ref()?;
        let over = trace.over;
        let picture = img(trace.path.clone())
            .size_full()
            .object_fit(ObjectFit::Contain);
        let button = |id: &'static str, name: &'static str| {
            chrome::button(id, name, false).text_size(tokens::text_sm())
        };
        let fade = |by: f32| {
            cx.listener(move |shell: &mut Shell, _: &ClickEvent, _, cx| {
                if let Some(trace) = &mut shell.modeling.trace {
                    trace.strength = (trace.strength + by).clamp(0.1, 1.0);
                }
                cx.notify();
            })
        };
        let bar = h_flex()
            .absolute()
            .left(px(8.))
            .bottom(px(8.))
            .gap(px(4.))
            .occlude()
            .child(
                button(
                    "modeling-trace-over",
                    match over {
                        true => t!("modeling-trace-corner"),
                        false => t!("modeling-trace-over"),
                    },
                )
                .on_click(cx.listener(|shell, _, _, cx| {
                    if let Some(trace) = &mut shell.modeling.trace {
                        trace.over = !trace.over;
                    }
                    cx.notify();
                })),
            )
            .when(over, |this| {
                this.child(button("modeling-trace-less", "−").on_click(fade(-0.15)))
                    .child(button("modeling-trace-more", "+").on_click(fade(0.15)))
            })
            .child(
                button("modeling-trace-close", t!("modeling-trace-close")).on_click(cx.listener(
                    |shell, _, _, cx| {
                        shell.modeling.trace = None;
                        cx.notify();
                    },
                )),
            );
        let picture = match over {
            true => div()
                .absolute()
                .inset_0()
                .opacity(trace.strength)
                .child(picture),
            false => div()
                .absolute()
                .left(px(8.))
                .bottom(px(40.))
                .w(relative(0.32))
                .h(relative(0.36))
                .rounded(px(6.))
                .overflow_hidden()
                .bg(tokens::dock())
                .border(px(1.))
                .border_color(tokens::border())
                .child(picture),
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .child(picture)
                .child(bar)
                .into_any_element(),
        )
    }
}
