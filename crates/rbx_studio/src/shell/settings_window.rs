//! Studio Settings (`File › Studio Settings…`, `Alt+S`): every preference
//! the editor keeps, on thirteen pages behind a nav, the way real Studio's own
//! `File > Studio Settings` gathers its preferences into one dialog.
//! Keyboard shortcuts stay a window of their own, as real Studio's
//! `File > Customize Shortcuts` is.
//!
//! **This window holds no copy of any setting.** Each row reads the value
//! off [`Shell`] and writes it through the same setter the View menu, the
//! Viewport dock or the Snap popover calls, so they all show one value and
//! `settings.json` is written by the one path that already writes it.
//! Settings apply as they change; there is no Save.

use std::rc::Rc;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::tokens;

use super::toolbar::snap::NumberField;
use super::Shell;

mod about;
mod ai;
mod appearance;
mod argon;
mod beta;
mod dragger;
mod files_account;
mod key_remove;
pub(super) mod kit;
mod nav;
pub(super) mod open;
mod page;
mod panels;
mod performance;
mod permissions;
mod search;
mod setters;
mod viewport;

pub(super) use appearance::Install as ThemeInstall;
use kit::{OnPick, Section};
pub(super) use nav::tilde;
use nav::Page;

const WIDTH: f32 = 1040.;
const HEIGHT: f32 = 720.;
const MIN_WIDTH: f32 = 760.;
const MIN_HEIGHT: f32 = 560.;

/// `RBX_STUDIO_SETTINGS_PAGE=<page>`: the page the window opens on, for a
/// capture. `RBX_STUDIO_SETTINGS=1` opens the window with the editor.
const PAGE_VARIABLE: &str = "RBX_STUDIO_SETTINGS_PAGE";
pub(super) const OPEN_VARIABLE: &str = "RBX_STUDIO_SETTINGS";
/// `RBX_STUDIO_SETTINGS_ADVANCED=1` opens Viewport › Advanced, and
/// `RBX_STUDIO_SETTINGS_SCROLL=<px>` scrolls the page that far down.
const ADVANCED_VARIABLE: &str = "RBX_STUDIO_SETTINGS_ADVANCED";
const SCROLL_VARIABLE: &str = "RBX_STUDIO_SETTINGS_SCROLL";
/// `RBX_STUDIO_SETTINGS_SEARCH=<query>` opens with that search typed.
const SEARCH_VARIABLE: &str = "RBX_STUDIO_SETTINGS_SEARCH";

pub(crate) struct SettingsWindow {
    shell: Entity<Shell>,
    page: Page,
    search: Entity<InputState>,
    /// Layout's name field for a new named layout.
    layout_name: Entity<InputState>,
    /// The saved layout being renamed in place, and its name field.
    renaming_layout: Option<String>,
    layout_rename: Entity<InputState>,
    sliders: viewport::Sliders,
    /// Viewport › Advanced's calibration fields.
    calibration: viewport::CalibrationFields,
    /// Matching rows per page while a search is typed, for the nav.
    search_counts: Vec<(Page, usize)>,
    increments: dragger::Increments,
    argon: argon::ArgonControls,
    appearance: appearance::AppearanceControls,
    recovery: files_account::RecoveryControls,
    ai: ai::AiControls,
    permissions: permissions::PermissionsView,
    /// The colour popover, while open.
    picker: Option<appearance::Picker>,
    /// Where the Custom accent swatch was laid out, to open the popover
    /// under it.
    custom_swatch: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// `RBX_STUDIO_SETTINGS_PICKER=#RRGGBB`: the custom accent popover
    /// opens on this colour once the swatch has been laid out, for a
    /// capture.
    pending_picker: Option<Rgba>,
    /// Account's key check, started the first time that page is shown.
    key: Option<Entity<crate::launcher::KeyCheck>>,
    /// Whether the app was offline when last looked, to notice it coming
    /// back.
    offline: bool,
    /// Viewport › Advanced's disclosure.
    advanced_open: bool,
    page_scroll: ScrollHandle,
    /// The window's own focus, so its keys (`Ctrl F`, `Esc`) reach it
    /// before anything inside it has been clicked.
    focus: FocusHandle,
    /// The capture scroll, applied once the page has been laid out (before
    /// that it would be clamped to nothing).
    pending_scroll: Option<f32>,
    /// The language the window title and placeholders were set in.
    lang: usize,
    _subscriptions: Vec<Subscription>,
}

/// Where the Settings window last was, so the next one opens there rather
/// than centred again.
struct LastBounds(Bounds<Pixels>);

impl Global for LastBounds {}

/// `last`, when it still lies on one of `displays` (one may have been
/// unplugged since), else nothing.
fn on_a_display(last: Bounds<Pixels>, displays: &[Bounds<Pixels>]) -> Option<Bounds<Pixels>> {
    displays
        .iter()
        .any(|display| display.contains(&last.center()))
        .then_some(last)
}

impl SettingsWindow {
    fn options(cx: &App) -> WindowOptions {
        let displays: Vec<Bounds<Pixels>> = cx.displays().iter().map(|d| d.bounds()).collect();
        let bounds = cx
            .try_global::<LastBounds>()
            .and_then(|last| on_a_display(last.0, &displays))
            .unwrap_or_else(|| {
                Bounds::centered(
                    None,
                    size(tokens::scaled_width(WIDTH), tokens::scaled_width(HEIGHT)),
                    cx,
                )
            });
        WindowOptions {
            app_id: Some(crate::APP_ID.to_owned()),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            is_resizable: true,
            window_min_size: Some(size(px(MIN_WIDTH), px(MIN_HEIGHT))),
            app_owns_titlebar_drag: true,
            titlebar: Some(TitlebarOptions {
                title: Some(t!("settingswindow-title").into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_decorations: Some(WindowDecorations::Client),
            window_background: crate::theme::active().effects.window,
            ..Default::default()
        }
    }

    fn build(shell: Entity<Shell>, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let view = cx.new(|cx| SettingsWindow::new(shell, window, cx));
        view.update(cx, |this, cx| {
            this._subscriptions
                .push(cx.observe_window_bounds(window, |_, window, cx| {
                    cx.set_global(LastBounds(window.window_bounds().get_bounds()));
                }));
        });
        let closing = view.downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            closing.update(cx, |this, cx| this.commit_typed(cx)).ok();
            true
        });
        view
    }

    /// The number fields with their settings' values.
    fn numbers(&self, cx: &App) -> Vec<(&NumberField, f32)> {
        use crate::transform::SnapKind;
        let shell = self.shell.read(cx);
        let calibration = shell.calibration();
        let bands = self
            .calibration
            .bands
            .iter()
            .zip(calibration.quality_bands)
            .map(|(field, end)| (field, f32::from(end)));
        let mut fields = vec![
            (&self.appearance.script_font, shell.script_font_size()),
            (
                &self.appearance.viewport_font,
                crate::tokens::viewport_font_size(),
            ),
            (&self.calibration.sun_base, calibration.sun_base),
            (
                &self.calibration.atmosphere,
                calibration.atmosphere_density_scale,
            ),
            (&self.calibration.plastic, calibration.plastic_spec_strength),
            (
                &self.increments.translate,
                shell.snap_increment(SnapKind::Translate),
            ),
            (
                &self.increments.rotate,
                shell.snap_increment(SnapKind::Rotate),
            ),
        ];
        fields.extend(bands);
        fields.push((&self.sliders.quality_field, self.sliders.manual_level(cx)));
        fields
    }

    /// Commits what a number field holds typed but not yet committed:
    /// closing a window blurs nothing (see `NumberField::commit_typed`).
    fn commit_typed(&self, cx: &mut App) {
        for (field, _) in self.numbers(cx) {
            field.commit_typed(cx);
        }
    }

    fn new(shell: Entity<Shell>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (sliders, mut subscriptions) = viewport::Sliders::new(&shell, window, cx);
        let (increments, typed) = dragger::Increments::new(&shell, window, cx);
        subscriptions.extend(typed);
        let (calibration, calibrated) = viewport::CalibrationFields::new(&shell, window, cx);
        subscriptions.extend(calibrated);
        let (argon, picked) = argon::ArgonControls::new(window, cx);
        // However it closes (title bar, Escape, the OS), Home's hidden
        // host goes with it.
        let host = shell.clone();
        subscriptions.push(cx.on_release(move |_, cx| crate::close_settings_host(&host, cx)));
        subscriptions.extend(picked);
        let (appearance, chosen) = appearance::AppearanceControls::new(&shell, window, cx);
        subscriptions.extend(chosen);
        let (recovery, moved) = files_account::RecoveryControls::new(&shell, window, cx);
        subscriptions.push(moved);
        let search = cx.new(|cx| {
            // The box clears itself: it eats Esc before the window's handler.
            let mut state = InputState::new(window, cx)
                .placeholder(t!("settingswindow-search-placeholder"))
                .clean_on_escape();
            if let Ok(query) = std::env::var(SEARCH_VARIABLE) {
                state = state.default_value(query);
            }
            state
        });
        let layout_name = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("settingswindow-layout-name-placeholder"))
        });
        subscriptions.push(cx.subscribe_in(
            &layout_name,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.save_named_layout(window, cx);
                }
            },
        ));
        let layout_rename = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(cx.subscribe_in(
            &layout_rename,
            window,
            |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_layout_rename(cx);
                }
            },
        ));
        // Anything that changes a setting elsewhere, the dock, a menu,
        // notifies the shell; this window has nothing of its own to redraw
        // from. A menu item naming a page (Help › About RbxNative) while
        // the window is open switches it there.
        subscriptions.push(cx.observe(&shell, |this, shell, cx| {
            let requested = shell.update(cx, |shell, _| shell.settings_open_on.take());
            if let Some(page) = requested.and_then(Page::from_key) {
                this.page = page;
            }
            // Back online: a key check that couldn't reach Roblox runs
            // again, instead of saying so until the window is reopened.
            let offline = rbx_net::is_offline();
            let back = std::mem::replace(&mut this.offline, offline) && !offline;
            if back
                && this
                    .key
                    .as_ref()
                    .is_some_and(|key| key.read(cx).unreached())
            {
                this.key = None;
            }
            cx.notify();
        }));
        subscriptions.push(cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        let requested = shell.update(cx, |shell, _| shell.settings_open_on.take());
        let page = std::env::var(PAGE_VARIABLE)
            .ok()
            .and_then(|name| Page::from_key(&name))
            .or_else(|| requested.and_then(Page::from_key))
            .unwrap_or(Page::Appearance);
        SettingsWindow {
            shell,
            page,
            search,
            layout_name,
            renaming_layout: None,
            layout_rename,
            sliders,
            calibration,
            search_counts: Vec::new(),
            increments,
            argon,
            appearance,
            recovery,
            ai: ai::AiControls::new(),
            permissions: permissions::PermissionsView::default(),
            picker: None,
            custom_swatch: Default::default(),
            pending_picker: std::env::var("RBX_STUDIO_SETTINGS_PICKER")
                .ok()
                .and_then(|hex| crate::accent::parse_hex(&hex)),
            key: None,
            offline: rbx_net::is_offline(),
            advanced_open: std::env::var(ADVANCED_VARIABLE).is_ok(),
            page_scroll: ScrollHandle::new(),
            focus: {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                focus
            },
            pending_scroll: std::env::var(SCROLL_VARIABLE)
                .ok()
                .and_then(|y| y.parse::<f32>().ok()),
            lang: crate::i18n::generation(),
            _subscriptions: subscriptions,
        }
    }

    /// Runs `f` on the shell when clicked.
    fn set(
        &self,
        f: impl Fn(&mut Shell, &mut Context<Shell>) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let shell = self.shell.clone();
        move |_, _, cx| shell.update(cx, |shell, cx| f(shell, cx))
    }

    /// Like [`SettingsWindow::set`], for a control that isn't clicked
    /// through a `ClickEvent` of its own (a segment).
    fn shell_fn(&self, f: impl Fn(&mut Shell, &mut Context<Shell>) + 'static) -> OnPick {
        let shell = self.shell.clone();
        Rc::new(move |_, cx| shell.update(cx, |shell, cx| f(shell, cx)))
    }

    fn sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Section> {
        match self.page {
            Page::Viewport => self.viewport(window, cx),
            Page::Dragger => self.dragger_page(window, cx),
            Page::ExplorerOutput => self.explorer_output_page(cx),
            Page::Layout => self.layout_page(cx),
            Page::Accessibility => self.accessibility_page(cx),
            Page::Files => self.files_page(window, cx),
            Page::Argon => self.argon_page(window, cx),
            Page::Appearance => self.appearance_page(window, cx),
            Page::Account => self.account_page(cx),
            Page::Ai => self.ai_page(cx),
            Page::About => self.about_page(),
            Page::Beta | Page::Permissions => Vec::new(),
        }
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if crate::i18n::changed(&mut self.lang) {
            window.set_window_title(t!("settingswindow-title"));
            self.search.update(cx, |state, cx| {
                state.set_placeholder(t!("settingswindow-search-placeholder"), window, cx)
            });
            self.layout_name.update(cx, |state, cx| {
                state.set_placeholder(t!("settingswindow-layout-name-placeholder"), window, cx)
            });
        }
        let page = if self.query(cx).is_empty() {
            self.search_counts.clear();
            self.page_view(window, cx).into_any_element()
        } else {
            self.search_view(window, cx)
        };
        if let Some(y) = self.pending_scroll {
            let max = self.page_scroll.max_offset().y;
            if max > px(0.) {
                self.page_scroll.set_offset(point(px(0.), -px(y).min(max)));
                self.pending_scroll = None;
            } else {
                window.request_animation_frame();
            }
        }
        let swatch = self.custom_swatch.get();
        if swatch.size.width > px(0.) {
            if let Some(start) = self.pending_picker.take() {
                let right = window.viewport_size().width - px(40.);
                let anchor = point(right - px(280.), swatch.bottom() + px(3.));
                self.open_picker(appearance::Target::Accent, start, anchor, window, cx);
            }
        }
        // Every render, whichever page is shown, so a field left by
        // switching pages still commits.
        for (field, value) in self.numbers(cx) {
            field.sync(value, window, cx);
        }
        let picker = self.picker_popover(cx);
        let closing = cx.entity().downgrade();
        v_flex()
            .id("settings-window")
            .track_focus(&self.focus)
            .size_full()
            .bg(tokens::dock())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let keystroke = &event.keystroke;
                if keystroke.key == "escape" {
                    if this.picker.take().is_none() {
                        // Esc clears a search before anything else.
                        if this.query(cx).is_empty() {
                            return;
                        }
                        this.search
                            .update(cx, |state, cx| state.set_value("", window, cx));
                    }
                    cx.stop_propagation();
                    cx.notify();
                } else if keystroke.key == "f" && keystroke.modifiers.secondary() {
                    this.search.update(cx, |state, cx| state.focus(window, cx));
                    cx.stop_propagation();
                } else if keystroke.key == "w"
                    && keystroke.modifiers.secondary()
                    && !keystroke.modifiers.shift
                {
                    // Cmd+W (Ctrl+W) closes Settings like its close button.
                    this.commit_typed(cx);
                    window.defer(cx, |window, _| window.remove_window());
                    cx.stop_propagation();
                }
            }))
            .font_family(tokens::font_ui())
            .text_size(px(13.))
            .text_color(tokens::text())
            .child(super::chrome::window_topbar(
                t!("settingswindow-title").into(),
                true,
                move |window, cx| {
                    closing.update(cx, |this, cx| this.commit_typed(cx)).ok();
                    // After the commits: they write the field back, which
                    // needs the window still open.
                    window.defer(cx, |window, _| window.remove_window());
                },
            ))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(self.nav(cx))
                    .child(page),
            )
            .children(picker)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{point, px, size, Bounds};

    use super::on_a_display;

    #[test]
    fn settings_reopens_where_it_was_unless_that_display_is_gone() {
        let laptop = Bounds::new(point(px(0.), px(0.)), size(px(1536.), px(864.)));
        let moved = Bounds::new(point(px(40.), px(30.)), size(px(900.), px(640.)));
        assert_eq!(on_a_display(moved, &[laptop]), Some(moved));
        let on_unplugged = Bounds::new(point(px(2000.), px(30.)), size(px(900.), px(640.)));
        assert_eq!(on_a_display(on_unplugged, &[laptop]), None);
    }
}
