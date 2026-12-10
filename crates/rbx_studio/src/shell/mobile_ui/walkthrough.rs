//! The first-run walkthrough: five steps on the real controls, each one
//! spotlit, "Step N of 5" and Skip on a card. Move the camera, tap a part,
//! move it with the gizmo, change its Color in Properties, press Play.
//! Finished or skipped, it is written down (`Prefs::walkthrough_done`) and
//! doesn't come back by itself; Settings › About runs it again.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::mobile::layout::{Form, Pane, Prefs, Tab};
use crate::tokens;

use super::super::Shell;

/// A control a step points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::shell) enum Spot {
    Scene,
    Tab(Tab),
    /// A tool on the pill, by `Tool as usize`.
    Tool(usize),
    ColorRow,
    PlayButton,
}

/// The steps, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Camera,
    TapPart,
    Gizmo,
    Color,
    Play,
}

impl Step {
    const ALL: [Step; 5] = [
        Step::Camera,
        Step::TapPart,
        Step::Gizmo,
        Step::Color,
        Step::Play,
    ];

    fn number(self) -> usize {
        Step::ALL.iter().position(|step| *step == self).unwrap_or(0) + 1
    }

    fn next(self) -> Option<Step> {
        Step::ALL.get(self.number()).copied()
    }

    /// What finishes it.
    fn done_by(self) -> Event {
        match self {
            Step::Camera => Event::CameraMoved,
            Step::TapPart => Event::PartSelected,
            Step::Gizmo => Event::Moved,
            Step::Color => Event::ColorChanged,
            Step::Play => Event::Played,
        }
    }

    fn text(self) -> (&'static str, &'static str) {
        match self {
            Step::Camera => (t!("mobileui-walk-camera"), t!("mobileui-walk-camera-hint")),
            Step::TapPart => (t!("mobileui-walk-tap"), t!("mobileui-walk-tap-hint")),
            Step::Gizmo => (t!("mobileui-walk-gizmo"), t!("mobileui-walk-gizmo-hint")),
            Step::Color => (t!("mobileui-walk-color"), t!("mobileui-walk-color-hint")),
            Step::Play => (t!("mobileui-walk-play"), t!("mobileui-walk-play-hint")),
        }
    }

    /// The control to spotlight, given what the layout shows.
    fn spot(self, form: Form, prefs: &Prefs) -> Spot {
        let showing = |pane: Pane| match form {
            Form::Phone => prefs.tab == pane.tab(),
            Form::Wide => !prefs.is_folded() && prefs.open_on(pane.side()) == Some(pane),
        };
        match self {
            Step::Camera | Step::TapPart => match form {
                Form::Phone if prefs.tab != Tab::Scene => Spot::Tab(Tab::Scene),
                _ => Spot::Scene,
            },
            Step::Gizmo => match form {
                Form::Phone if prefs.tab != Tab::Scene => Spot::Tab(Tab::Scene),
                _ => Spot::Tool(crate::transform::Tool::Move as usize),
            },
            Step::Color if showing(Pane::Properties) => Spot::ColorRow,
            Step::Color => Spot::Tab(Tab::Properties),
            Step::Play if showing(Pane::Play) => Spot::PlayButton,
            Step::Play => Spot::Tab(Tab::Play),
        }
    }
}

/// Something the user did that a step may wait for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::shell) enum Event {
    CameraMoved,
    PartSelected,
    Moved,
    ColorChanged,
    Played,
}

pub(super) type Spots = Rc<RefCell<HashMap<Spot, Bounds<Pixels>>>>;

/// The walkthrough's state on the shell.
#[derive(Default)]
pub(super) struct Walk {
    step: Option<Step>,
    /// Whether this launch already looked at `Prefs::walkthrough_done`.
    checked: bool,
    /// The camera's move count when the camera step began.
    camera_from: u32,
    spots: Spots,
}

impl Walk {
    pub(super) fn spots(&self) -> Spots {
        self.spots.clone()
    }

    /// `event` happened: the step it finishes gives way to the next.
    /// `true` when that was the last one.
    pub(super) fn advance(&mut self, event: Event) -> bool {
        let Some(step) = self.step else {
            return false;
        };
        if step.done_by() != event {
            return false;
        }
        self.step = step.next();
        self.step.is_none()
    }

    fn start(&mut self) {
        self.step = Some(Step::Camera);
    }
}

/// Records where `spot` is laid out this frame.
pub(super) fn measure(spots: &Spots, spot: Spot) -> impl IntoElement {
    let spots = spots.clone();
    canvas(
        move |bounds, _, _| {
            spots.borrow_mut().insert(spot, bounds);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

impl Shell {
    /// Starts the walkthrough the first time the touch editor opens, and
    /// notices the camera step being done.
    pub(super) fn mobile_walk_tick(&mut self, cx: &mut Context<Self>) {
        if !self.mobile.walk.checked {
            self.mobile.walk.checked = true;
            if !self.mobile.prefs().walkthrough_done
                && std::env::var_os("RBXN_NO_WALKTHROUGH").is_none()
            {
                self.start_walkthrough(cx);
            }
        }
        let moves = self.viewport.read(cx).camera_moves();
        if self.mobile.walk.step == Some(Step::Camera) && moves > self.mobile.walk.camera_from {
            self.mobile_walk_event(Event::CameraMoved, cx);
        }
        if self.mobile.walk.step == Some(Step::TapPart)
            && self.selected().is_some_and(|part| {
                self.dom.get(part).is_some_and(|instance| {
                    self.database.is_subclass_of(instance.class(), "BasePart")
                })
            })
        {
            self.mobile_walk_event(Event::PartSelected, cx);
        }
    }

    /// From the start, on a place with something to move: a part is put in
    /// front of the camera when the place has none (one undo takes it out).
    pub(in crate::shell) fn start_walkthrough(&mut self, cx: &mut Context<Self>) {
        let mut stack = self.dom.root_refs().to_vec();
        let mut has_part = false;
        while let Some(reference) = stack.pop() {
            let Some(instance) = self.dom.get(reference) else {
                continue;
            };
            if self.database.is_subclass_of(instance.class(), "BasePart") {
                has_part = true;
                break;
            }
            stack.extend_from_slice(instance.children());
        }
        if !has_part {
            self.insert_part_in_view("Part", None, cx);
            self.deselect(cx);
        }
        self.mobile.walk.camera_from = self.viewport.read(cx).camera_moves();
        self.mobile.walk.start();
        self.mobile.settings = None;
        cx.notify();
    }

    pub(in crate::shell) fn mobile_walk_event(&mut self, event: Event, cx: &mut Context<Self>) {
        let was = self.mobile.walk.step;
        if self.mobile.walk.advance(event) {
            self.finish_walkthrough(cx);
            self.mobile_say(t!("mobileui-walk-done"), cx);
        } else if self.mobile.walk.step != was {
            cx.notify();
        }
    }

    fn finish_walkthrough(&mut self, cx: &mut Context<Self>) {
        self.mobile.walk.step = None;
        self.mobile.prefs().walkthrough_done = true;
        self.mobile.save();
        cx.notify();
    }

    /// The card and the spotlight while a step is up.
    pub(super) fn walkthrough_overlay(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let step = self.mobile.walk.step?;
        let form = self.mobile.form?;
        let spot = step.spot(form, self.mobile.prefs());
        let target = self.mobile.walk.spots.borrow().get(&spot).copied();
        // Laid out again next frame (a pane just opened, a rotation).
        self.mobile.walk.spots.borrow_mut().clear();
        if target.is_none() {
            window.request_animation_frame();
        }
        let (title, hint) = step.text();
        let screen = window.viewport_size();
        // Clear of the control: above it when it sits low, and above the
        // tool pill when it is the 3D view itself.
        let card_top =
            spot == Spot::Scene || target.is_some_and(|b| b.center().y > screen.height / 2.);
        Some(
            div()
                .absolute()
                .inset_0()
                .children(target.map(|b| ring(b.dilate(px(4.)))))
                .child(
                    div()
                        .absolute()
                        .left(px(12.))
                        .right(px(12.))
                        .map(|this| match card_top {
                            true => this.top(px(super::HEADER + 8.)),
                            false => this.bottom(px(super::TAB_BAR + 12.)),
                        })
                        .flex()
                        .justify_center()
                        .child(
                            v_flex()
                                .id("walk-card")
                                .occlude()
                                .max_w(px(420.))
                                .w_full()
                                .p(px(16.))
                                .gap(px(6.))
                                .rounded(tokens::radius_container())
                                .bg(tokens::field_select())
                                .shadow(tokens::elevation())
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(tokens::check_on())
                                        .child(t!(
                                            "mobileui-walk-step",
                                            n = step.number(),
                                            of = Step::ALL.len()
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(16.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(tokens::text_strong())
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .text_color(tokens::text2())
                                        .child(hint),
                                )
                                .child(
                                    h_flex().justify_end().child(
                                        div()
                                            .id("walk-skip")
                                            .h(px(super::TARGET))
                                            .px(px(16.))
                                            .flex()
                                            .items_center()
                                            .rounded(tokens::radius_container())
                                            .text_color(tokens::text2())
                                            .active(|this| this.bg(tokens::hover()))
                                            .child(t!("mobileui-walk-skip"))
                                            .on_click(cx.listener(|shell, _, _, cx| {
                                                shell.finish_walkthrough(cx)
                                            })),
                                    ),
                                ),
                        )
                        .with_animation(
                            ("walk-card-in", step.number()),
                            Animation::new(super::SLIDE).with_easing(tokens::easing_soft),
                            |this, delta| this.opacity(delta),
                        ),
                )
                .into_any_element(),
        )
    }
}

/// The spotlight: a pulsing accent ring round the control.
fn ring(bounds: Bounds<Pixels>) -> impl IntoElement {
    div()
        .absolute()
        .left(bounds.left())
        .top(bounds.top())
        .w(bounds.size.width)
        .h(bounds.size.height)
        .rounded(tokens::radius_container())
        .border_2()
        .border_color(tokens::check_on())
        .bg(tokens::accent_soft())
        .with_animation(
            "walk-pulse",
            Animation::new(std::time::Duration::from_millis(1200))
                .repeat()
                .with_easing(pulsating_between(0.35, 1.)),
            |this, delta| this.opacity(delta),
        )
}

#[cfg(test)]
mod tests {
    use super::{Event, Form, Prefs, Spot, Step, Tab, Walk};

    #[test]
    fn the_steps_go_in_order_and_only_their_own_action_counts() {
        let mut walk = Walk::default();
        walk.start();
        assert!(!walk.advance(Event::Played));
        assert_eq!(walk.step, Some(Step::Camera));
        for (event, last) in [
            (Event::CameraMoved, false),
            (Event::PartSelected, false),
            (Event::Moved, false),
            (Event::ColorChanged, false),
            (Event::Played, true),
        ] {
            assert_eq!(walk.advance(event), last);
        }
        assert_eq!(walk.step, None);
        assert_eq!(Step::Gizmo.number(), 3);
    }

    #[test]
    fn finishing_is_remembered() {
        let prefs = Prefs {
            walkthrough_done: true,
            ..Prefs::default()
        };
        let saved = serde_json::to_string(&prefs).unwrap();
        let read: Prefs = serde_json::from_str(&saved).unwrap();
        assert!(read.walkthrough_done);
        // A file from before the walkthrough existed starts it.
        let old: Prefs = serde_json::from_str("{}").unwrap();
        assert!(!old.walkthrough_done);
    }

    #[test]
    fn each_step_points_at_what_the_layout_shows() {
        let mut prefs = Prefs {
            tab: Tab::Explorer,
            ..Prefs::default()
        };
        assert_eq!(
            Step::Color.spot(Form::Phone, &prefs),
            Spot::Tab(Tab::Properties)
        );
        prefs.tab = Tab::Properties;
        assert_eq!(Step::Color.spot(Form::Phone, &prefs), Spot::ColorRow);
        assert_eq!(
            Step::Camera.spot(Form::Phone, &prefs),
            Spot::Tab(Tab::Scene)
        );
        // Wide: Properties is open on the right by default.
        assert_eq!(
            Step::Color.spot(Form::Wide, &Prefs::default()),
            Spot::ColorRow
        );
        assert_eq!(
            Step::Play.spot(Form::Wide, &Prefs::default()),
            Spot::Tab(Tab::Play)
        );
    }
}
