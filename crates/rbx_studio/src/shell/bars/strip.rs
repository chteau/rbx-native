//! A custom toolbar: its grip, then one button per command, an icon where
//! the command has one and its name where it doesn't, greyed with the
//! reason when it can't run, its name and shortcut on hover as a ribbon
//! tile's are. Docked toolbars share one strip per edge; a floating one is
//! a card of its own.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::layout::{BarPlace, Toolbar};
use super::super::palette::Command;
use super::super::{tooltip, Shell};
use super::{commands, grip, BarId, MenuTarget};
use crate::tokens;

/// Why a button is greyed, or nothing when it can run.
fn refusal(command: Option<&Command>) -> Option<&'static str> {
    match command {
        None => Some(t!("bars-strip-unavailable")),
        Some(command) if command.cut_off() => Some(crate::offline::TIP),
        Some(_) => None,
    }
}

/// A button's hover text: `Edit: Undo (Ctrl+Z)`, or why it is greyed.
pub(super) fn tip(label: &str, command: Option<&Command>) -> String {
    let label = command.map_or(label, |command| command.label.as_ref());
    match (refusal(command), command.and_then(|c| c.hint.as_deref())) {
        (Some(reason), _) => format!("{label} \u{2014} {reason}"),
        (None, Some(keys)) => format!("{label} ({keys})"),
        (None, None) => label.to_owned(),
    }
}

impl Shell {
    fn toolbar_button(
        &self,
        toolbar: &str,
        index: usize,
        label: &str,
        registry: &[Command],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let command = self.saved_command(registry, label);
        let icon = command.and_then(|command| commands::icon(&command.run));
        let enabled = refusal(command).is_none();
        let text = command.map_or_else(
            || label.rsplit(": ").next().unwrap_or(label).to_owned(),
            |command| command.name.to_string(),
        );
        let hover = tip(label, command);
        let size = tokens::hit_target().max(tokens::scaled_width(28.));
        let (owner, run) = (toolbar.to_owned(), label.to_owned());
        h_flex()
            .id(SharedString::from(format!("toolbar-{toolbar}-{index}")))
            .flex_none()
            .h(size)
            .min_w(size)
            .items_center()
            .justify_center()
            .gap(px(5.))
            .rounded(tokens::radius())
            .text_size(tokens::text_xs())
            .line_height(tokens::line_xs())
            .role(Role::Button)
            .aria_label(SharedString::from(text.clone()))
            .when_some(command.and_then(|c| c.hint.clone()), |this, keys| {
                this.aria_keyshortcuts(keys)
            })
            .map(|this| match icon {
                Some(icon) => this.child(Icon::new(icon).size(tokens::scaled_width(16.))),
                None => this.px(px(8.)).child(div().whitespace_nowrap().child(text)),
            })
            .map(|this| match enabled {
                true => this
                    .cursor_pointer()
                    .text_color(tokens::text_label())
                    .hover(|this| {
                        tokens::hover_fx(this)
                            .bg(tokens::hover())
                            .text_color(tokens::text_full())
                    })
                    .active(|this| this.bg(tokens::ribbon_tab_active()))
                    .on_click(cx.listener(move |shell, _, window, cx| {
                        shell.run_toolbar_command(&run, window, cx);
                    })),
                false => this
                    .cursor_not_allowed()
                    .text_color(tokens::text_disabled()),
            })
            .tooltip(move |window, cx| tooltip::text(hover.clone(), window, cx))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                    let target = MenuTarget::Toolbar(owner.clone(), Some(index));
                    shell.open_bar_menu(event.position, target, window, cx);
                }),
            )
            .into_any_element()
    }

    /// One toolbar's grip and buttons, across or (`side`) down. An empty
    /// one shows the way to fill it rather than a bare grip.
    fn toolbar(
        &self,
        toolbar: &Toolbar,
        side: bool,
        registry: &[Command],
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = toolbar.name.clone();
        let buttons: Vec<AnyElement> = toolbar
            .commands
            .iter()
            .enumerate()
            .map(|(index, label)| self.toolbar_button(&toolbar.name, index, label, registry, cx))
            .collect();
        let empty = buttons.is_empty().then(|| {
            let edit = name.clone();
            h_flex()
                .id(SharedString::from(format!("toolbar-{name}-empty")))
                .h(tokens::hit_target())
                .px(px(8.))
                .gap(px(5.))
                .items_center()
                .rounded(tokens::radius())
                .border_1()
                .border_dashed()
                .border_color(tokens::border2())
                .cursor_pointer()
                .text_size(tokens::text_xs())
                .text_color(tokens::text_muted())
                .hover(|this| tokens::hover_fx(this).text_color(tokens::text_full()))
                .child(Icon::new(IconName::Plus).size(px(11.)))
                .when(!side, |this| this.child(t!("bars-strip-add-commands")))
                .tooltip(|window, cx| {
                    tooltip::text(t!("bars-strip-add-commands-tooltip"), window, cx)
                })
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.open_toolbar_editor(Some(edit.clone()), cx);
                }))
        });
        let frame = match side {
            true => v_flex(),
            false => h_flex(),
        };
        frame
            .id(SharedString::from(format!("toolbar-{name}")))
            .flex_none()
            .items_center()
            .gap(px(2.))
            .p(px(2.))
            .rounded(tokens::radius())
            .when_some(
                tokens::on_surface(tokens::tile(), tokens::chrome()),
                |this, bg| this.bg(bg),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                    let target = MenuTarget::Toolbar(name.clone(), None);
                    shell.open_bar_menu(event.position, target, window, cx);
                }),
            )
            .child(grip(BarId::Toolbar(toolbar.name.clone()), side, cx))
            .children(buttons)
            .children(empty)
    }

    /// Runs a toolbar button's command, resolved again at the click so it
    /// runs what the palette would run now.
    fn run_toolbar_command(&mut self, label: &str, window: &mut Window, cx: &mut Context<Self>) {
        let mut registry = crate::i18n::in_source(|| self.command_registry());
        let Some(index) = registry.iter().position(|command| command.label == label) else {
            return;
        };
        let command = registry.swap_remove(index);
        if command.cut_off() {
            return;
        }
        crate::activity::info(format_args!("toolbar: {label}"));
        self.run_registry_command(command.run, window, cx);
    }

    /// The strip holding every toolbar docked at the top or bottom.
    pub(super) fn toolbar_row(
        &self,
        place: BarPlace,
        registry: &[Command],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let toolbars: Vec<Stateful<Div>> = self
            .layout
            .bars()
            .at(place)
            .map(|toolbar| self.toolbar(toolbar, false, registry, cx))
            .collect();
        (!toolbars.is_empty()).then(|| {
            h_flex()
                .w_full()
                .flex_none()
                .flex_wrap()
                .gap(px(8.))
                .px(px(8.))
                .py(px(4.))
                .bg(tokens::chrome())
                .map(|this| match place {
                    BarPlace::Bottom => this.border_t(px(1.)),
                    _ => this.border_b(px(1.)),
                })
                .border_color(tokens::border())
                .children(toolbars)
                .into_any_element()
        })
    }

    /// The column holding every toolbar docked down one side.
    pub(super) fn toolbar_column(
        &self,
        place: BarPlace,
        registry: &[Command],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let toolbars: Vec<Stateful<Div>> = self
            .layout
            .bars()
            .at(place)
            .map(|toolbar| self.toolbar(toolbar, true, registry, cx))
            .collect();
        (!toolbars.is_empty()).then(|| {
            v_flex()
                .id(SharedString::from(format!("toolbars-{}", place.key())))
                .h_full()
                .flex_none()
                .gap(px(8.))
                .px(px(4.))
                .py(px(6.))
                .overflow_y_scroll()
                .bg(tokens::chrome())
                .map(|this| match place {
                    BarPlace::Right => this.border_l(px(1.)),
                    _ => this.border_r(px(1.)),
                })
                .border_color(tokens::border())
                .children(toolbars)
                .into_any_element()
        })
    }

    /// Every floating toolbar, each a card at its own corner.
    pub(in crate::shell) fn floating_toolbars(
        &self,
        registry: &[Command],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        self.layout
            .bars()
            .at(BarPlace::Floating)
            .map(|toolbar| {
                let bar = BarId::Toolbar(toolbar.name.clone());
                let corner = self.float_corner(&bar, toolbar.at, window);
                self.toolbar(toolbar, false, registry, cx)
                    .child(self.measure_float(&bar, cx))
                    .absolute()
                    .left(corner.x)
                    .top(corner.y)
                    .p(px(4.))
                    .bg(tokens::chrome())
                    .border_1()
                    .border_color(tokens::border2())
                    .shadow(tokens::elevation())
                    .occlude()
                    .into_any_element()
            })
            .collect()
    }
}
