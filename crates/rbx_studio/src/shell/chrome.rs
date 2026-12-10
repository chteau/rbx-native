//! The window's own furniture, top to bottom: the title bar this editor
//! draws instead of the one the window manager would (`topbar`), the
//! document tab strip (`document_tabs`), the tab strip every dock wears
//! (`dock_tabs`), and the handles that resize the columns.
//!
//! Everything here reads [`crate::tokens`] and nothing here invents a
//! colour, radius or size: the geometry is the `RbxNative - Studio App`
//! frame's, measured rather than guessed.
//!
//! Chrome icons are Lucide, straight out of the toolkit's bundled catalog,
//! the same set the design is drawn with. The Explorer is the exception and
//! keeps this project's own class icons, because there the icon *is* the
//! class (see [`crate::class_icons`]).

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon, Selectable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::tokens;

use super::layout::Edge;
use super::Shell;

/// Room a scroll area with no right padding of its own keeps clear for
/// [`ScrollbarY`]'s thumb (the kit's 6px thumb, 4px in from the edge, plus
/// air), so the thumb never lands on a row's trailing control.
pub(crate) const SCROLLBAR_GUTTER: Pixels = px(12.);

/// A vertical scrollbar for a scroll area, added as the area's own child,
/// in place of the kit's `vertical_scrollbar`, which measures its track
/// from its own layout box. Inside the area that box is shifted by the
/// scroll offset like any other child, so scrolling down slid the whole
/// track up and the thumb with it: the thumb ran the wrong way and left
/// the viewport. This one takes its track from the scroll handle's
/// viewport bounds, which stay put.
pub(crate) trait ScrollbarY: ParentElement + Sized {
    #[track_caller]
    fn scrollbar_y<H: base::ScrollbarHandle + Clone>(self, handle: &H) -> Self {
        let id = ElementId::CodeLocation(*std::panic::Location::caller());
        self.child(
            div()
                .absolute()
                .inset_0()
                .child(base::Scrollbar::new(handle).id(id).axis(Axis::Vertical)),
        )
    }
}

impl<E: ParentElement> ScrollbarY for E {}

/// The mark at the top-left, exported from the same Figma file as the rest
/// of this frame. GPUI paints an SVG as a mask, so this renders as a white
/// silhouette of the logo rather than with its own fills, which is what
/// the frame shows anyway.
const LOGO: &[u8] = include_bytes!("../../../../assets/icons/brand/rbxnative-logo.svg");

/// The logo at `height`, keeping its 23.8 x 17 shape.
pub(crate) fn logo(height: f32) -> Icon {
    Icon::empty().data(LOGO).w(px(height * 1.4)).h(px(height))
}

/// Which editor the centre column is showing. Row A owns this, so that
/// Explorer, Properties and Output stay mounted no matter which document is
/// open (see `UX_GUIDELINES.md`'s independence rule).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Document {
    #[default]
    Viewport,
    Scripts,
    /// The 2D canvas and the style sheets, see `shell::ui_editor`.
    UiEditor,
    /// The dope sheet and the Animation Graph, see `shell::animation`.
    Animation,
}

impl Document {
    pub(super) const ALL: [Document; 4] = [
        Document::Viewport,
        Document::Scripts,
        Document::UiEditor,
        Document::Animation,
    ];

    /// The tab's title: the place's own name on its tab, since that tab
    /// *is* the place.
    fn label(self, place: &SharedString) -> SharedString {
        match self {
            Document::Viewport => place.clone(),
            _ => self.name().into(),
        }
    }

    /// What the document is, wherever the place's file name would say
    /// nothing: the palette, the "+" menu, a close button's label.
    pub(super) fn name(self) -> &'static str {
        match self {
            Document::Viewport => t!("misc4-document-viewport"),
            Document::Scripts => t!("misc4-document-scripts"),
            Document::UiEditor => t!("misc4-document-ui-editor"),
            Document::Animation => t!("misc4-document-animation"),
        }
    }

    pub(super) fn icon(self) -> IconName {
        match self {
            Document::Viewport => IconName::Globe,
            Document::Scripts => IconName::Code,
            Document::UiEditor => IconName::LayoutDashboard,
            Document::Animation => IconName::Film,
        }
    }
}

/// A drag in progress: which edge, where the pointer went down, and how
/// big that edge was at that moment. The last two are both needed,
/// tracking only the delta since the previous move accumulates rounding
/// drift over a long drag.
///
/// The edge is a `layout::Edge` rather than a variant per handle: a handle
/// is now "the seam beside this edge", and which panel is behind it is a
/// question for the layout.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Drag {
    pub(crate) edge: Edge,
    pub(crate) origin: Pixels,
    pub(crate) size: Pixels,
}

/// The draggable width of a resize handle. The frame draws no divider at
/// all between a dock and what it sits beside, so this one is invisible
/// until pointed at, but it is still four pixels wide, because an edge you
/// have to hit to the pixel is an edge you miss.
pub(super) const HANDLE_HIT: Pixels = px(4.);
/// The window buttons, and the logo block mirroring them on the other side
/// so that what sits between the two is centred on the *window* rather than
/// on whatever is left over.
const WINDOW_ACTIONS_WIDTH: Pixels = px(136.);

/// Hides macOS's own close/minimise/zoom buttons, which AppKit keeps
/// drawing in the top-left corner of a transparent title bar, right over
/// the logo. Our bar's buttons are the ones wired to what closing a window
/// means (asking to save, re-docking a panel, finishing the wizard), so
/// AppKit's are hidden rather than ours. A zero-size child of every title
/// bar, so it runs for each window this app opens, and again after AppKit
/// rebuilds the title bar (leaving full screen).
fn native_buttons_hider() -> impl IntoElement {
    canvas(
        |_, window, _| hide_native_window_buttons(window),
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}

#[cfg(target_os = "macos")]
fn hide_native_window_buttons(window: &Window) {
    use objc2_app_kit::{NSView, NSWindowButton};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    // SAFETY: GPUI hands out the content view of a window it keeps open for
    // as long as `window` is borrowed, and this runs on the main thread.
    let view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let Some(ns_window) = view.window() else {
        return;
    };
    for kind in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        if let Some(button) = ns_window.standardWindowButton(kind) {
            if !button.isHidden() {
                button.setHidden(true);
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn hide_native_window_buttons(_window: &Window) {}

impl Shell {
    /// The title bar. This editor asks for client-side decorations (see
    /// `main::window_options`), so this row *is* the window's title bar:
    /// dragging it moves the window, and the three buttons on the right are
    /// the only minimize/maximize/close there are.
    pub(super) fn topbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.title.clone();
        // Collaborators' faces sit just left of the window buttons, outside
        // the block the title is centred against, so the title stays put.
        let presence = self.presence_strip(cx);
        let offline = offline_indicator(cx);
        let strip = (presence.is_some() || offline.is_some()).then(|| {
            h_flex()
                .absolute()
                .top_0()
                .bottom_0()
                .right(WINDOW_ACTIONS_WIDTH + px(8.))
                .gap(px(8.))
                .items_center()
                .children(offline)
                .children(presence)
        });

        topbar_frame(title).child(
            h_flex()
                .relative()
                .flex_none()
                .w(WINDOW_ACTIONS_WIDTH)
                .h_full()
                .justify_end()
                .children(strip)
                .when(WINDOW_BUTTONS, |this| {
                    this.child(window_button(
                        &self.tab_order.claim(cx),
                        "window-minimize",
                        IconName::Minus,
                        t!("misc4-window-minimize"),
                        false,
                        |window| window.minimize_window(),
                    ))
                    .child(window_button(
                        &self.tab_order.claim(cx),
                        "window-maximize",
                        IconName::Square,
                        t!("misc4-window-maximize"),
                        false,
                        |window| window.zoom_window(),
                    ))
                    .child(titlebar_button(
                        Some(&self.tab_order.claim(cx)),
                        "window-close",
                        IconName::X,
                        t!("misc4-close"),
                        true,
                        cx.listener(|shell, _, window, cx| {
                            // Server & Clients' window closes with the session;
                            // a peer popped out of it closes as its tab does.
                            if shell.local_run_close_apart(cx) {
                            } else if shell.play.live.local.peer.is_some() {
                                shell.local_run_stop(cx);
                            } else if shell.request_quit(cx) {
                                window.remove_window();
                            }
                        }),
                    ))
                }),
        )
    }
}

/// The editor's [`offline_pill`]: a click opens Settings › Account, where
/// the switch is.
fn offline_indicator(cx: &mut Context<Shell>) -> Option<AnyElement> {
    let shell = cx.entity().downgrade();
    offline_pill(move |_, cx| {
        let _ = shell.update(cx, |shell, cx| shell.open_settings_on("account", cx));
    })
}

/// The "Offline" pill in a title bar while nothing reaches Roblox: why, on
/// hover, and `on_click` to get to the switch.
pub(crate) fn offline_pill(
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Option<AnyElement> {
    let status = rbx_net::status();
    if !status.offline() {
        return None;
    }
    let reason = SharedString::from(status.reason());
    Some(
        h_flex()
            .id("offline-indicator")
            .flex_none()
            .h(px(22.))
            .px(px(8.))
            .gap(px(5.))
            .items_center()
            .rounded_full()
            .border_1()
            .border_color(tokens::border2())
            .text_size(tokens::text_xs())
            .text_color(tokens::text2())
            .cursor_pointer()
            .hover(|this| this.bg(tokens::hover()))
            // It sits over the title bar's drag stretch: without blocking
            // the hit test there, Windows answers the press as the caption
            // and moves the window instead of delivering the click.
            .occlude()
            .tooltip(move |window, cx| crate::shell::tooltip::text(reason.clone(), window, cx))
            .on_click(move |_, window, cx| on_click(window, cx))
            .child(crate::launcher::ui::icon("wifi-off", 12.))
            .child(t!("misc4-offline"))
            .into_any_element(),
    )
}

impl Shell {
    /// **Row A**: which document the centre column shows.
    ///
    /// One Tab stop for the whole strip, arrows within it, Enter/Space to
    /// switch: the APG Tabs pattern with *manual* activation, so browsing
    /// the strip with the arrows doesn't tear down and rebuild an editor on
    /// the way past (see `shell::roving`). Delete closes the focused editor,
    /// the same pattern's answer to a closable tab.
    /// In a Server & Clients test window, the peers' tabs take its place.
    pub(super) fn document_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(tabs) = self.local_run_peer_tabs(cx) {
            return tabs;
        }
        let active = self.document;
        let place = self.title.clone();
        let tabs = self.documents.tabs();
        let count = tabs.len();
        self.document_nav.begin(&self.tab_order, Some(count), cx);

        h_flex()
            .w_full()
            .h(tokens::tabs_height())
            .flex_none()
            .items_end()
            .gap(px(2.))
            .pt(px(8.))
            .px(px(12.))
            .when_some(tokens::on_ground(tokens::black()), |this, bg| this.bg(bg))
            .border_b_1()
            .border_color(tokens::border())
            .id("document-tabs")
            .role(Role::TabList)
            .aria_label(t!("misc4-documents"))
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                if shell.document_nav.key(&event.keystroke, window, cx) {
                    cx.stop_propagation();
                    cx.notify();
                } else if event.keystroke.key == "delete" && shell.document_nav.holds_focus(window)
                {
                    let tabs = shell.documents.tabs();
                    let index = shell.document_nav.current();
                    if let Some(document) = tabs.get(index).filter(|tab| tab.closable()) {
                        shell.close_document(*document, cx);
                        // The tab that slid into its place, or the new last.
                        shell
                            .document_nav
                            .focus(index.min(tabs.len() - 2), window, cx);
                        cx.stop_propagation();
                    }
                }
            }))
            .children(tabs.into_iter().enumerate().map(|(index, document)| {
                self.document_nav.item(
                    index,
                    document_tab(
                        document,
                        document.label(&place),
                        document == active,
                        (index, count),
                        cx,
                    ),
                    cx,
                )
            }))
            // The frame's "+": another place, a new Baseplate or a file,
            // the same as File › New and Open…, and below that whichever
            // editors were closed.
            .child(super::menu::dropdown(
                self,
                super::menu::MenuId::DocumentAdd,
                Trigger::new(
                    h_flex()
                        .id("document-tab-add")
                        .flex_none()
                        .w(tokens::tab_add_width())
                        // A fixed height, not `h_full`: the menu's wrapper
                        // divs have no height of their own, so a full-height
                        // trigger collapsed to the icon and the strip's
                        // `items_end` sat it below the tab labels.
                        .h(tokens::tabs_height() - px(8.))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_color(tokens::text3())
                        .hover(|this| this.text_color(tokens::text()))
                        .child(Icon::new(IconName::Plus).size(px(10.))),
                )
                .tooltip(t!("misc4-document-add")),
                self.document_add_items(),
                cx,
            ))
            .into_any_element()
    }

    /// **Row B**: the ribbon's category tabs, in the black strip above it,
    /// the grip the whole ribbon is dragged by at its left end, and the
    /// dock layout switcher at its right end. A right-click anywhere on it
    /// is the ribbon's own menu (where it sits, the toolbars).
    pub(super) fn ribbon_tabs(&self, floating: bool, cx: &mut Context<Self>) -> AnyElement {
        self.ribbon_tabs_nav
            .begin(&self.tab_order, Some(super::ribbon::Tab::ALL.len()), cx);

        h_flex()
            .id("ribbon-tabs")
            .w_full()
            .h(tokens::ribbon_tabs_height())
            .flex_none()
            .items_center()
            .gap(tokens::ribbon_tab_gap())
            .pl(px(4.))
            .pr(px(if floating { 8. } else { 16. }))
            .when(!floating, |this| {
                this.when_some(tokens::on_ground(tokens::black()), |this, bg| this.bg(bg))
            })
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                if shell.ribbon_tabs_nav.key(&event.keystroke, window, cx) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|shell, event: &MouseDownEvent, window, cx| {
                    shell.open_ribbon_menu(event.position, window, cx);
                }),
            )
            .child(super::bars::grip(super::bars::BarId::Ribbon, false, cx))
            .children(self.ribbon_tab_buttons(false, cx))
            .child(div().flex_1())
            .child(self.layout_switcher(Anchor::TopRight, cx))
            .into_any_element()
    }

    /// The category tabs, as Row B's words or (`cells`) as a side
    /// ribbon's grid cells, one roving group either way.
    pub(super) fn ribbon_tab_buttons(
        &self,
        cells: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let active = self.ribbon_tab;
        super::ribbon::Tab::ALL
            .into_iter()
            .enumerate()
            .map(|(index, ribbon_tab)| {
                let tab = h_flex()
                    .id(("ribbon-tab", ribbon_tab as usize))
                    .flex_none()
                    .cursor_pointer()
                    .focus_visible(|this| this.shadow(tokens::focus_ring_inset()))
                    .text_size(if cells {
                        tokens::text_sm()
                    } else {
                        tokens::text_md()
                    })
                    .line_height(if cells {
                        tokens::line_sm()
                    } else {
                        tokens::line_md()
                    })
                    .when(cells, |this| {
                        this.flex_1()
                            .min_w_0()
                            .h(px(24.))
                            .justify_center()
                            .rounded(tokens::radius())
                            .when(ribbon_tab == active, |this| {
                                this.bg(tokens::ribbon_tab_active())
                            })
                    })
                    .when(!cells && tokens::ribbon_tab_width() > px(0.), |this| {
                        this.min_w(tokens::ribbon_tab_width()).justify_center()
                    })
                    .when(!cells && tokens::ribbon_tab_height() > px(0.), |this| {
                        this.h(tokens::ribbon_tab_height())
                            .rounded(tokens::radius())
                    })
                    .map(|this| {
                        if ribbon_tab == active {
                            this.text_color(tokens::ribbon_tab_text_active())
                                .font_weight(tokens::ribbon_tab_weight())
                                .when(!cells, |this| this.bg(tokens::ribbon_tab_pill()))
                        } else {
                            this.text_color(tokens::text_tab_idle(tokens::ribbon_tab_text()))
                                .hover(move |this| {
                                    let this =
                                        tokens::hover_fx(this).text_color(tokens::text_full());
                                    match cells {
                                        true => this.bg(tokens::hover()),
                                        false => this,
                                    }
                                })
                        }
                    })
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.ribbon_tab = ribbon_tab;
                        cx.notify();
                    }))
                    .child(ribbon_tab.label());

                self.ribbon_tabs_nav.item(index, tab, cx).into_any_element()
            })
            .collect()
    }
}

/// One document tab: icon, title, and on an editor a close mark. Sized to
/// its own content, not to a fixed slot: the reference floats each tab's
/// label at its own width.
///
/// Every editor's tab wears its ×, open or not, as Studio's script tabs
/// do, and a middle click closes it too.
fn document_tab(
    document: Document,
    label: SharedString,
    active: bool,
    (index, count): (usize, usize),
    cx: &mut Context<Shell>,
) -> Stateful<Div> {
    let closable = document.closable();
    h_flex()
        .id(("document-tab", document as usize))
        .flex_none()
        .items_center()
        .gap(px(7.))
        .pl(px(16.))
        .pr(if closable { px(8.) } else { px(16.) })
        .py(px(8.))
        .rounded_t(tokens::radius_tile())
        .relative()
        .cursor_pointer()
        .focus_visible(|this| this.shadow(tokens::focus_ring_inset()))
        .role(Role::Tab)
        .aria_label(label.clone())
        .aria_selected(active)
        .aria_position_in_set(index + 1)
        .aria_size_of_set(count)
        .when(closable, |this| this.aria_keyshortcuts("Delete"))
        .text_size(tokens::text_sm())
        .line_height(tokens::line_sm())
        .text_color(if active {
            tokens::text_full()
        } else {
            tokens::text_tab_idle(tokens::text_placeholder())
        })
        .when(active, |this| {
            this.bg(tokens::dock())
                .font_weight(tokens::WEIGHT_SEMIBOLD)
                .child(
                    div()
                        .absolute()
                        .left(px(10.))
                        .right(px(10.))
                        .bottom(px(-1.))
                        .h(px(2.))
                        .bg(tokens::tab_active_bar()),
                )
        })
        .when(!active, |this| {
            this.hover(|this| tokens::hover_fx(this).bg(tokens::hover_subtle()))
        })
        .on_click(cx.listener(move |shell, _, _, cx| shell.set_document(document, cx)))
        .when(closable, |this| {
            this.on_mouse_up(
                MouseButton::Middle,
                cx.listener(move |shell, _, _, cx| shell.close_document(document, cx)),
            )
        })
        .child(Icon::new(document.icon()).size(px(13.)))
        .child(div().truncate().child(label))
        .when(closable, |this| this.child(document_close(document, cx)))
}

/// A document tab's ×: Studio's 16px square hover box, sharp-cornered,
/// with the glyph's colour left alone. Its own click stops there: the tab
/// under it would otherwise take the same click and open the editor
/// straight back up.
fn document_close(document: Document, cx: &mut Context<Shell>) -> impl IntoElement {
    let label = SharedString::from(t!("misc4-document-close", name = document.name()));
    h_flex()
        .id(("document-close", document as usize))
        .flex_none()
        .size(px(16.))
        .items_center()
        .justify_center()
        .role(Role::Button)
        .aria_label(label.clone())
        .aria_keyshortcuts("Delete")
        .text_color(tokens::text_label())
        .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
        .tooltip(move |window, cx| super::tooltip::text(label.clone(), window, cx))
        .on_click(cx.listener(move |shell, _, _, cx| {
            cx.stop_propagation();
            shell.close_document(document, cx);
        }))
        .child(Icon::new(IconName::X).size(px(8.)))
}

/// The title bar every window of this app wears: logo, "RbxNative | title"
/// centred on the window, and the drag stretch that moves it (double-click
/// maximises). The caller adds the window buttons at the right.
pub(crate) fn topbar_frame(title: SharedString) -> Div {
    h_flex()
        .w_full()
        .h(tokens::topbar_height())
        .flex_none()
        .items_center()
        .when_some(tokens::on_ground(tokens::black()), |this, bg| this.bg(bg))
        .border_b(px(1.))
        .border_color(tokens::border())
        .child(native_buttons_hider())
        .child(super::tooltip::rehover_on_scroll())
        .child(
            h_flex()
                .flex_none()
                .w(WINDOW_ACTIONS_WIDTH)
                .items_center()
                .pl(px(12.))
                .child(
                    Icon::empty()
                        .data(LOGO)
                        .w(px(23.8))
                        .h(px(17.))
                        .text_color(tokens::text_full()),
                ),
        )
        // Only this middle stretch moves the window: the logo block and
        // the buttons flanking it are not drag targets, so a click that
        // lands on a button can never also nudge the window.
        .child(
            h_flex()
                .id("window-drag")
                .flex_1()
                .h_full()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .text_size(tokens::text_md())
                .line_height(tokens::line_md())
                .text_color(tokens::text2())
                .gap(px(10.))
                // The move starts on a *drag*, not on a press. Handing
                // `start_window_move` to mouse-down grabs the pointer at
                // the compositor on the first press of every double
                // click, and the second press is then never delivered,
                // which is exactly why double-clicking to maximize did
                // nothing until the second attempt. Waiting for actual
                // motion costs nothing (a drag always moves) and leaves
                // a stationary double click intact.
                //
                // `zoom_window` is the platform's own call
                // (`PlatformWindow::zoom`), so this is macOS's zoom and
                // Linux's maximize rather than one convention forced on
                // both. Windows' double click is the system's own, below.
                .on_mouse_move(|event: &MouseMoveEvent, window, _| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        window.start_window_move();
                    }
                })
                // Windows has no `start_window_move` (GPUI leaves it a
                // no-op there): the stretch answers the hit test as the
                // caption instead, and the system moves the window, snaps
                // it and maximizes or restores it on a double click.
                .window_control_area(WindowControlArea::Drag)
                .when(cfg!(not(target_os = "windows")), |this| {
                    this.on_click(|event, window, _| {
                        if event.click_count() >= 2 {
                            window.zoom_window();
                        }
                    })
                })
                .child(
                    div()
                        .font_weight(tokens::WEIGHT_SEMIBOLD)
                        .child("RbxNative"),
                )
                .child(div().w(px(1.)).h(px(12.)).bg(tokens::border2()))
                .child(div().truncate().child(title)),
        )
}

/// [`topbar_frame`] with minimise, maximise and close, for a window with
/// no tab order of its own (the launcher's). A fixed-size window leaves
/// maximise out (`resizable`); `on_close` decides what closing means.
pub(crate) fn window_topbar(
    title: SharedString,
    resizable: bool,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    window_topbar_with(title, resizable, None, on_close)
}

/// [`window_topbar`] with `status` just left of the buttons, where the
/// editor's Offline pill sits.
pub(crate) fn window_topbar_with(
    title: SharedString,
    resizable: bool,
    status: Option<AnyElement>,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    topbar_frame(title).child(
        h_flex()
            .relative()
            .flex_none()
            .w(WINDOW_ACTIONS_WIDTH)
            .h_full()
            .justify_end()
            .children(status.map(|status| {
                h_flex()
                    .items_center()
                    // With no window buttons (Android) the status takes
                    // their place, clear of the title on a narrow screen.
                    .map(|this| {
                        if WINDOW_BUTTONS {
                            this.absolute()
                                .top_0()
                                .bottom_0()
                                .right(WINDOW_ACTIONS_WIDTH + px(8.))
                        } else {
                            this.pr(px(8.))
                        }
                    })
                    .child(status)
            }))
            .when(WINDOW_BUTTONS, |this| {
                this.child(titlebar_button(
                    None,
                    "window-minimize",
                    IconName::Minus,
                    t!("misc4-window-minimize"),
                    false,
                    |_, window, _| window.minimize_window(),
                ))
            })
            .when(WINDOW_BUTTONS && resizable, |this| {
                this.child(titlebar_button(
                    None,
                    "window-maximize",
                    IconName::Square,
                    t!("misc4-window-maximize"),
                    false,
                    |_, window, _| window.zoom_window(),
                ))
            })
            .when(WINDOW_BUTTONS, |this| {
                this.child(titlebar_button(
                    None,
                    "window-close",
                    IconName::X,
                    t!("misc4-close"),
                    true,
                    move |_, window, cx| on_close(window, cx),
                ))
            }),
    )
}

/// Whether windows draw their minimize, maximize and close buttons: not on
/// Android, where the app is the one full-screen window and the system's own
/// navigation leaves it.
const WINDOW_BUTTONS: bool = !cfg!(target_os = "android");

/// One window button. Three of these fill the block the title is centred
/// against, so each is exactly a third of it.
fn window_button(
    focus: &FocusHandle,
    id: &'static str,
    icon: IconName,
    label: &'static str,
    danger: bool,
    action: fn(&mut Window),
) -> impl IntoElement {
    titlebar_button(Some(focus), id, icon, label, danger, move |_, window, _| {
        action(window)
    })
}

fn titlebar_button(
    focus: Option<&FocusHandle>,
    id: &'static str,
    icon: IconName,
    label: &'static str,
    danger: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = if danger {
        tokens::danger_hover()
    } else {
        tokens::hover()
    };
    h_flex()
        .id(id)
        .flex_none()
        .w(WINDOW_ACTIONS_WIDTH / 3.)
        .h_full()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when_some(focus, |this, focus| this.track_focus(focus))
        .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::black())))
        .text_color(tokens::text_label())
        .hover(move |this| {
            tokens::hover_fx(this)
                .bg(hover_bg)
                .text_color(tokens::text_full())
        })
        .active(|this| this.bg(tokens::ribbon_tab_active()))
        .tooltip(move |window, cx| super::tooltip::text(label, window, cx))
        .on_click(on_click)
        .child(Icon::new(icon).size(tokens::text_md()))
}

/// The title bar a **secondary window** wears, today the sequence graph
/// (`crate::sequence_window`), which is its own fixed-size floating window
/// rather than a dock.
///
/// Built from the same pieces [`Shell::topbar`] is rather than a dialog
/// header of its own: same height, same ground, the same logo block, the
/// same button treatment and the same drag-to-move stretch, so a second
/// window of this application reads as one. The difference is what such a
/// window actually has, one button, because it only closes, where the main
/// window also minimizes and zooms.
/// `grab` is how the bar tells a *move* it started from a press that
/// started *here*. GPUI hands a mouse-move to whatever the pointer is over,
/// not to whatever took the press, so without it a keypoint dragged up out
/// of the plot crosses this bar and takes the window with it.
pub(crate) fn panel_topbar(
    title: SharedString,
    grab: Rc<Cell<bool>>,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    h_flex()
        .w_full()
        .h(tokens::topbar_height())
        .flex_none()
        .items_center()
        .when_some(tokens::on_ground(tokens::black()), |this, bg| this.bg(bg))
        .child(native_buttons_hider())
        .child(super::tooltip::rehover_on_scroll())
        .child(
            h_flex()
                .flex_none()
                .w(WINDOW_ACTIONS_WIDTH / 3.)
                .items_center()
                .pl(px(12.))
                .child(
                    Icon::empty()
                        .data(LOGO)
                        .w(px(23.8))
                        .h(px(17.))
                        .text_color(tokens::text_full()),
                ),
        )
        .child(
            h_flex()
                .id("panel-drag")
                .flex_1()
                .h_full()
                .items_center()
                .overflow_hidden()
                .text_size(tokens::text_md())
                .line_height(tokens::line_md())
                .text_color(tokens::text_full())
                .on_mouse_down(MouseButton::Left, {
                    let grab = grab.clone();
                    move |_, _, _| grab.set(true)
                })
                // Dragged, not pressed, for the reason `Shell::topbar`'s
                // own stretch spells out: grabbing the pointer on mouse-down
                // eats the second press of a double click.
                .on_mouse_move(move |event: &MouseMoveEvent, window, _| {
                    if grab.get() && event.pressed_button == Some(MouseButton::Left) {
                        window.start_window_move();
                    }
                })
                // Windows moves it as a caption, see `topbar_frame`.
                .window_control_area(WindowControlArea::Drag)
                .child(div().truncate().child(title)),
        )
        .child(
            h_flex()
                .flex_none()
                .w(WINDOW_ACTIONS_WIDTH / 3.)
                .h_full()
                .justify_end()
                .child(titlebar_button(
                    None,
                    "panel-close",
                    IconName::X,
                    t!("misc4-close"),
                    true,
                    on_close,
                )),
        )
}

/// One tab in a dock's strip: the frame's pill, dimmed when it is not the
/// one showing.
///
/// Unwired on purpose, the caller adds the id, the click that shows it and
/// the drag that moves it (see `shell::workspace`), because a tab is the
/// grab handle for its whole panel and only the caller knows which panel
/// that is.
pub(super) fn dock_tab(
    id: &'static str,
    title: SharedString,
    selected: bool,
    solo: bool,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    tab_pill(id, title, selected, solo).child(
        // Only on the tab that is showing: a strip of two tabs with a
        // cross on each reads as two buttons rather than as one dock,
        // and the tab you are looking at is the one you would close.
        div()
            .id(SharedString::from(format!("dock-close-{id}")))
            .flex_none()
            .when(!selected, |this| this.invisible())
            .cursor_pointer()
            .text_color(tokens::text_label())
            .hover(|this| tokens::hover_fx(this).text_color(tokens::text_full()))
            .on_click(on_close)
            .child(Icon::new(IconName::X).size(tokens::text_xs())),
    )
}

/// A dock tab's pill alone, with no close mark: what a panel's own sub-tabs
/// wear (see `shell::ui_editor`), which switch a view rather than shut one.
///
/// `solo` is the only tab its strip has, Properties and Explorer, almost
/// always, and reads the way the reference's plain `DockHeader` does: bold
/// title text on the dock's own ground, no pill fill, nothing to say
/// "selected" because there is nothing beside it to be selected over. A
/// real choice (Output/Argon/Wally) keeps the pill so the active one is
/// still findable at a glance.
pub(super) fn tab_pill(
    id: &'static str,
    title: SharedString,
    selected: bool,
    solo: bool,
) -> Stateful<Div> {
    h_flex()
        // Keyed by the panel rather than by its label: the Properties tab
        // is named after the selected instance, and an element whose id
        // changes on every selection is a new element every time.
        .id(SharedString::from(format!("dock-tab-{id}")))
        // Hugs its own title rather than filling the strip: the frame's
        // tab is a pill on the dock's black ground, and a full-width bar
        // would read as a header instead.
        .flex_none()
        .max_w(px(tokens::dock_width() - 60.))
        .items_center()
        .gap(px(7.))
        .px(px(14.))
        .py(px(6.))
        .rounded_t(tokens::radius())
        .text_size(tokens::text_sm())
        .line_height(tokens::line_sm())
        .cursor_pointer()
        .map(|this| {
            if solo {
                this.text_color(tokens::text_strong())
                    .font_weight(tokens::WEIGHT_BOLD)
                    .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
            } else if selected {
                this.bg(tokens::field_select())
                    .text_color(tokens::text_strong())
                    .font_weight(tokens::WEIGHT_SEMIBOLD)
            } else {
                // An unselected tab keeps the dock's own ground rather than
                // a second fill: two pills side by side in different greys
                // read as two docks, not as one dock's two tabs.
                this.text_color(tokens::text_tab_idle(tokens::text_muted()))
                    .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
            }
        })
        .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::dock())))
        .child(div().truncate().child(title))
}

/// The strip a dock's tabs sit in, with its own trailing cell for an
/// overflow menu, or, with `toolbar`, for a row of controls that takes the
/// rest of the strip (see [`super::layout::Panel::has_toolbar`]).
pub(super) fn dock_strip(
    tabs: Vec<AnyElement>,
    trailing: Option<AnyElement>,
    toolbar: bool,
) -> impl IntoElement {
    h_flex()
        .w_full()
        .h(tokens::dock_tabs_height())
        .flex_none()
        .items_center()
        .p(px(5.))
        .gap(px(4.))
        // The reference's Output toolbar row closes with a hairline; a strip
        // that is only tabs draws none, the same as its Properties header.
        .when(toolbar, |this| {
            this.border_b_1().border_color(tokens::border())
        })
        .children(tabs)
        .when_some(trailing, |this, trailing| {
            this.child(
                h_flex()
                    // The frame's cell is a fixed 32px around one "+", so
                    // a lone button sits centred in that floor. A toolbar
                    // (Output's filter row) takes the rest of the strip
                    // instead, never shrinking below what it holds, so its
                    // tools can push themselves to the far end; the divider
                    // lands where the design puts it either way.
                    .map(|this| {
                        if toolbar {
                            this.flex_grow_1().flex_shrink_0()
                        } else {
                            this.flex_none().justify_center()
                        }
                    })
                    .min_w(tokens::dock_tab_add_width())
                    .items_center()
                    .gap(px(4.))
                    .pl(px(4.))
                    .border_l(px(1.))
                    .border_color(tokens::border())
                    .child(trailing),
            )
        })
}

/// A dock's body: the frame's 5px inset around whatever the panel draws.
pub(super) fn dock_content(content: impl IntoElement) -> Div {
    v_flex()
        .flex_1()
        .overflow_hidden()
        .p(px(5.))
        .gap(px(10.))
        .child(content)
}

/// A dock's tab-row overflow: 28×28, square-bottomed so it sits in the
/// strip like a tab, `icon` at `icon_size` in `text3`.
pub(super) fn dock_options_trigger(
    id: impl Into<ElementId>,
    icon: IconName,
    icon_size: f32,
    label: &'static str,
) -> Trigger {
    let button = div()
        .id(id)
        .flex_none()
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_t(tokens::radius())
        .cursor_pointer()
        .text_color(tokens::text3())
        .hover(|this| {
            tokens::hover_fx(this)
                .bg(tokens::hover())
                .text_color(tokens::text())
        })
        .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::dock())))
        .child(Icon::new(icon).size(px(icon_size)));
    Trigger::new(button).tooltip(label)
}

/// A small icon button for panel chrome: an overflow "…", a collapse
/// chevron. Icon-only, so it carries a tooltip, which doubles as the
/// control's accessible label.
pub(super) fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: &'static str,
) -> Stateful<Div> {
    icon_glyph_button(id, icon, false)
        .tooltip(move |window, cx| super::tooltip::text(label, window, cx))
}

/// [`icon_button`] for a removal, red under the pointer.
pub(super) fn danger_icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: &'static str,
) -> Stateful<Div> {
    icon_glyph_button(id, icon, true)
        .tooltip(move |window, cx| super::tooltip::text(label, window, cx))
}

/// [`icon_button`] opening a menu: its tooltip rides on the [`Trigger`],
/// which drops it while the menu is open.
pub(super) fn icon_trigger(
    id: impl Into<ElementId>,
    icon: IconName,
    label: &'static str,
) -> Trigger {
    Trigger::new(icon_glyph_button(id, icon, false)).tooltip(label)
}

fn icon_glyph_button(id: impl Into<ElementId>, icon: IconName, danger: bool) -> Stateful<Div> {
    // GPUI takes one hover style per element, so the danger colours are
    // chosen here rather than laid over the plain ones.
    let (hover_bg, hover_text) = match danger {
        true => (tokens::diff_remove_pill(), tokens::text_error()),
        false => (tokens::hover(), tokens::text_full()),
    };
    div()
        .id(id.into())
        .flex_none()
        // WCAG 2.5.8's 24x24 floor. The glyph inside is smaller; the
        // *target* is not, which is the distinction the criterion draws.
        .size(tokens::hit_target())
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::radius())
        .cursor_pointer()
        .text_color(tokens::text_label())
        .hover(move |this| tokens::hover_fx(this).bg(hover_bg).text_color(hover_text))
        .active(|this| this.bg(tokens::ribbon_tab_active()))
        .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::black())))
        .child(Icon::new(icon).size(tokens::text_md()))
}

/// A text button, in the same language as the editor's fields: a filled
/// surface, the one radius, no border.
///
/// This replaces the toolkit's own `Button`, whose outline style put a
/// 1px-bordered pill next to a row of borderless filled fields and made the
/// Output strip look like it came from a different application. A selected
/// button lights up the way an active ribbon tab does.
pub(super) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
) -> Stateful<Div> {
    h_flex()
        .id(id.into())
        .flex_none()
        .h(tokens::hit_target())
        .items_center()
        .justify_center()
        .px(tokens::input_padding())
        .rounded(tokens::radius())
        .cursor_pointer()
        .text_size(tokens::text_md())
        .line_height(tokens::line_md())
        .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::dock())))
        .map(|this| {
            if selected {
                this.bg(tokens::accent_soft())
                    .text_color(tokens::check_on())
            } else {
                this.bg(tokens::field_select())
                    .text_color(tokens::text_label())
                    .hover(|this| {
                        tokens::hover_fx(this)
                            .bg(tokens::hover())
                            .text_color(tokens::text_full())
                    })
            }
        })
        .active(|this| this.bg(tokens::ribbon_tab_active()))
        .child(label.into())
}

/// A resize handle. The frame has none, its docks are fixed at 228px, so
/// this draws nothing until it is pointed at, and then only a hairline.
pub(super) fn resize_handle(
    edge: Edge,
    on_down: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let id = match edge {
        Edge::Left => "handle-left",
        Edge::Right => "handle-right",
        Edge::Bottom => "handle-bottom",
    };
    // The handle carries the dock's own surface rather than letting the
    // window's black ground show through. A 4px black slot between a dock
    // and the viewport reads as a crack, not as an edge, the hairline the
    // dock already draws is the edge.
    seam_handle(id, edge.is_vertical(), Some(tokens::dock()), on_down)
}

/// The resize handle's look for any seam: [`HANDLE_HIT`] across, a hairline
/// on hover. `vertical` is a seam running top to bottom (dragged sideways).
/// `bg: None` leaves it transparent, for a handle laid over content.
pub(super) fn seam_handle(
    id: impl Into<ElementId>,
    vertical: bool,
    bg: Option<Rgba>,
    on_down: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .map(|this| {
            if vertical {
                this.w(HANDLE_HIT).h_full().cursor_col_resize()
            } else {
                this.h(HANDLE_HIT).w_full().cursor_row_resize()
            }
        })
        .flex()
        .items_center()
        .justify_center()
        .when_some(bg, |this, bg| this.bg(bg))
        .group("resize-handle")
        .on_mouse_down(MouseButton::Left, on_down)
        .child(
            div()
                // An id keeps the hover's fade between frames (see
                // `HoverTransition`).
                .id("resize-hairline")
                .map(|this| {
                    if vertical {
                        this.w(px(1.)).h_full()
                    } else {
                        this.h(px(1.)).w_full()
                    }
                })
                .group_hover("resize-handle", |this| this.bg(tokens::border())),
        )
}

/// Wraps any element so it can be a [`Popover`](gpui_kit::component::popover::Popover)
/// trigger.
///
/// The toolkit hands a trigger its own open state through `Selectable`: a
/// trigger whose menu is showing stays visibly held down for as long as
/// what it opened is on screen.
#[derive(IntoElement)]
pub(super) struct Trigger {
    build: Box<dyn FnOnce(bool) -> Stateful<Div>>,
    /// Whether `render` paints the open state itself. A trigger built with
    /// [`Trigger::with_open`] draws its own instead.
    styled: bool,
    open: bool,
    accent: Option<Rgba>,
    tooltip: Option<SharedString>,
}

impl Trigger {
    pub(super) fn new(element: Stateful<Div>) -> Self {
        Self {
            build: Box::new(move |_| element),
            styled: true,
            open: false,
            accent: None,
            tooltip: None,
        }
    }

    /// A trigger whose children depend on whether its popover is open,
    /// the snap pills, which each take an accent border while the popover
    /// shows. `build` gets the open state and draws everything itself;
    /// `render` adds no styling of its own.
    pub(super) fn with_open(build: impl FnOnce(bool) -> Stateful<Div> + 'static) -> Self {
        Self {
            build: Box::new(build),
            styled: false,
            open: false,
            accent: None,
            tooltip: None,
        }
    }

    /// Paints this trigger with a transform tool's own pastel while its
    /// popover is showing, wash-border-and-icon exactly as an active tool
    /// button, for the ribbon buttons that *are* tools but whose state
    /// lives in a popover rather than in `Transform::tool`.
    pub(super) fn accent(mut self, accent: Rgba) -> Self {
        self.accent = Some(accent);
        self
    }

    /// The trigger's hover label. Given here rather than on the element so
    /// it can be left off while the menu is open: GPUI cancels a pending or
    /// showing tooltip once its element stops registering one, and nothing
    /// else does, a label queued by the hover before a quick click would
    /// otherwise pop up over the menu's first row.
    pub(super) fn tooltip(mut self, label: impl Into<SharedString>) -> Self {
        self.tooltip = Some(label.into());
        self
    }
}

impl Selectable for Trigger {
    fn selected(mut self, selected: bool) -> Self {
        self.open = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.open
    }
}

impl RenderOnce for Trigger {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let accent = self.accent;
        let tooltip = self.tooltip.filter(|_| !self.open);
        (self.build)(self.open)
            .when(self.open && self.styled, |this| match accent {
                Some(accent) => super::ribbon::selected(this, accent),
                None => this
                    .bg(tokens::accent_soft())
                    .text_color(tokens::check_on()),
            })
            .when_some(tooltip, |this, label| {
                this.tooltip(move |window, cx| super::tooltip::text(label.clone(), window, cx))
            })
    }
}
