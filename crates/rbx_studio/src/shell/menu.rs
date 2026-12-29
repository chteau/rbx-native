//! The editor's own dropdown menus: the container that floats under a
//! trigger, and the rows inside it.
//!
//! Hand-built rather than `gpui_component`'s stock `PopupMenu` because the
//! design pins the geometry, one 3px radius everywhere, 24px rows, 9px
//! labels, and none of that is reachable from outside that component.
//! What is reused is the stock [`Popover`], which already owns the hard
//! parts: anchoring, outside-click dismissal, and layering above everything
//! else in the window.
//!
//! Menus are *controlled*: which one is open lives on [`Shell::open_menu`],
//! not inside the popover. That is what lets an item close its own menu
//! when clicked, and guarantees two menus can never be open at once.
//!
//! The keyboard follows the WAI-ARIA menu pattern: an open menu holds focus,
//! Up and Down move a highlight through its rows and wrap, Home and End jump
//! to the ends (the same moves as a roving group, `shell::roving::Move`),
//! and Enter or Space runs the highlighted row the way a click would. A
//! disabled row can be highlighted but not run, which is what the pattern
//! asks of a disabled item. A menu opened from the keyboard starts on its
//! first row; one opened by the mouse shows no highlight until a key or the
//! pointer moves it, and Enter there just closes it. Escape closes it from anywhere (see `shell::save`), and the
//! popover hands focus back to the trigger.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::actions::Confirm;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::tokens;

use super::chrome::ScrollbarY as _;
use super::roving::{clamp, Move};
use super::Shell;

/// Every menu the shell can open. One value, one menu, `Shell::open_menu`
/// holds at most one, so opening any menu closes whichever was open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuId {
    ExplorerOverflow,
    PropertiesOverflow,
    ViewportOverflow,
    OutputOverflow,
    OutputContext,
    OutputLevel,
    /// The Command Bar's history button.
    CommandHistory,
    ArgonOverflow,
    ArgonSyncPriority,
    ArgonDisplayPrompts,
    ArgonLogLevel,
    WallyOverflow,
    ScriptAnalysisOverflow,
    FindInPlaceOverflow,
    MicroProfilerOverflow,
    RemoteInspectorOverflow,
    LeakFinderOverflow,
    LoadTestOverflow,
    WatchOverflow,
    CallStackOverflow,
    TerrainOverflow,
    CollaboratorsOverflow,
    PlaytestsOverflow,
    /// The n-th Playtests row's menu (its "…", or a right-click on the row).
    PlaytestsRow(usize),
    InputActionsOverflow,
    SecurityAuditOverflow,
    PrePublishOverflow,
    LocalizationOverflow,
    TestsOverflow,
    BytecodeOverflow,
    ToolboxOverflow,
    AssetManagerOverflow,
    /// The Asset Manager's folders, when it is too narrow for its tree.
    AssetFolder,
    AssetSort,
    AssetImport,
    /// A right-click on an asset.
    AssetContext,
    LayersOverflow,
    LorenOverflow,
    AvatarPreset,
    AvatarLimit,
    AvatarOverflow,
    /// The version picker on the n-th Wally search result.
    WallyVersion(usize),
    InsertPart,
    InsertScript,
    InsertGui,
    InsertEffect,
    ScriptFind,
    RibbonMaterial,
    RibbonImport,
    RibbonMore,
    RibbonAttachment,
    RibbonConstraint,
    RibbonWeld,
    RibbonDragger,
    RibbonTexture,
    InsertOptions,
    UiResolution,
    /// Test › Offline: update or remove the place's offline pack.
    OfflinePack,
    TestPlayers,
    TestData,
    TestMode,
    PauseOptions,
    Quality,
    UiInsert,
    UiConstraint,
    ViewportScreen,
    ViewportPerformance,
    Device,
    AnimPriority,
    AnimFps,
    AnimImport,
    AnimExport,
    AnimEasingStyle,
    AnimEasingDirection,
    AnimGraphLoad,
    AnimGraphAdd,
    AnimFaceRegion,
    AnimCurveStyle,
    AnimCurveDirection,
    AnimAutorigJoint,
    /// A state machine's n-th transition's From and To pickers.
    AnimTransitionFrom(usize),
    AnimTransitionTo(usize),
    /// The document strip's "+".
    DocumentAdd,
    /// One plugin dock widget's overflow menu.
    PluginDockOverflow(rbx_lua::plugin::UiId),
    /// A right-click on the ribbon or a custom toolbar, at the pointer.
    BarContext,
}

impl MenuId {
    fn id(self) -> &'static str {
        match self {
            MenuId::ExplorerOverflow => "menu-explorer",
            MenuId::PropertiesOverflow => "menu-properties",
            MenuId::ViewportOverflow => "menu-viewport",
            MenuId::OutputOverflow => "menu-output",
            MenuId::OutputContext => "menu-output-context",
            MenuId::OutputLevel => "menu-output-level",
            MenuId::CommandHistory => "menu-command-history",
            MenuId::ArgonOverflow => "menu-argon",
            MenuId::ArgonSyncPriority => "menu-argon-sync-priority",
            MenuId::ArgonDisplayPrompts => "menu-argon-display-prompts",
            MenuId::ArgonLogLevel => "menu-argon-log-level",
            MenuId::WallyOverflow => "menu-wally",
            MenuId::ScriptAnalysisOverflow => "menu-script-analysis",
            MenuId::FindInPlaceOverflow => "menu-find-in-place",
            MenuId::MicroProfilerOverflow => "menu-micro-profiler",
            MenuId::RemoteInspectorOverflow => "menu-remote-inspector",
            MenuId::LeakFinderOverflow => "menu-leak-finder",
            MenuId::LoadTestOverflow => "menu-load-test",
            MenuId::WatchOverflow => "menu-watch",
            MenuId::CallStackOverflow => "menu-call-stack",
            MenuId::TerrainOverflow => "menu-terrain",
            MenuId::CollaboratorsOverflow => "menu-collaborators",
            MenuId::PlaytestsOverflow => "menu-playtests",
            MenuId::PlaytestsRow(_) => "menu-playtests-row",
            MenuId::InputActionsOverflow => "menu-input-actions",
            MenuId::SecurityAuditOverflow => "menu-security-audit",
            MenuId::PrePublishOverflow => "menu-prepublish",
            MenuId::LocalizationOverflow => "menu-localization",
            MenuId::TestsOverflow => "menu-tests",
            MenuId::BytecodeOverflow => "menu-bytecode",
            MenuId::ToolboxOverflow => "menu-toolbox",
            MenuId::AssetManagerOverflow => "menu-asset-manager",
            MenuId::AssetFolder => "menu-asset-folder",
            MenuId::AssetSort => "menu-asset-sort",
            MenuId::AssetImport => "menu-asset-import",
            MenuId::AssetContext => "menu-asset-context",
            MenuId::LayersOverflow => "menu-layers",
            MenuId::LorenOverflow => "menu-loren",
            MenuId::AvatarPreset => "menu-avatar-preset",
            MenuId::AvatarLimit => "menu-avatar-limit",
            MenuId::AvatarOverflow => "menu-avatar-overflow",
            MenuId::WallyVersion(_) => "menu-wally-version",
            MenuId::PluginDockOverflow(_) => "menu-plugin-dock",
            MenuId::InsertPart => "menu-insert-part",
            MenuId::InsertScript => "menu-insert-script",
            MenuId::InsertGui => "menu-insert-gui",
            MenuId::InsertEffect => "menu-insert-effect",
            MenuId::ScriptFind => "menu-script-find",
            MenuId::RibbonMaterial => "menu-ribbon-material",
            MenuId::RibbonImport => "menu-ribbon-import",
            MenuId::RibbonMore => "menu-ribbon-more",
            MenuId::RibbonAttachment => "menu-ribbon-attachment",
            MenuId::RibbonConstraint => "menu-ribbon-constraint",
            MenuId::RibbonWeld => "menu-ribbon-weld",
            MenuId::RibbonDragger => "menu-ribbon-dragger",
            MenuId::RibbonTexture => "menu-ribbon-texture",
            MenuId::InsertOptions => "menu-insert-options",
            MenuId::UiResolution => "menu-ui-resolution",
            MenuId::OfflinePack => "menu-offline-pack",
            MenuId::TestPlayers => "menu-test-players",
            MenuId::TestData => "menu-test-data",
            MenuId::TestMode => "menu-test-mode",
            MenuId::PauseOptions => "menu-pause-options",
            MenuId::Quality => "menu-quality",
            MenuId::UiInsert => "menu-ui-insert",
            MenuId::UiConstraint => "menu-ui-constraint",
            MenuId::ViewportScreen => "menu-viewport-screen",
            MenuId::ViewportPerformance => "menu-viewport-performance",
            MenuId::Device => "menu-device",
            MenuId::AnimPriority => "menu-anim-priority",
            MenuId::AnimFps => "menu-anim-fps",
            MenuId::AnimImport => "menu-anim-import",
            MenuId::AnimExport => "menu-anim-export",
            MenuId::AnimEasingStyle => "menu-anim-easing-style",
            MenuId::AnimEasingDirection => "menu-anim-easing-direction",
            MenuId::AnimGraphLoad => "menu-anim-graph-load",
            MenuId::AnimGraphAdd => "menu-anim-graph-add",
            MenuId::AnimFaceRegion => "menu-anim-face-region",
            MenuId::AnimCurveStyle => "menu-anim-curve-style",
            MenuId::AnimCurveDirection => "menu-anim-curve-direction",
            MenuId::AnimAutorigJoint => "menu-anim-autorig-joint",
            MenuId::AnimTransitionFrom(_) => "menu-anim-transition-from",
            MenuId::AnimTransitionTo(_) => "menu-anim-transition-to",
            MenuId::DocumentAdd => "menu-document-add",
            MenuId::BarContext => "menu-bar-context",
        }
    }

    /// One popover id per menu; an indexed menu carries its index.
    fn element_id(self) -> ElementId {
        match self {
            MenuId::WallyVersion(index)
            | MenuId::PlaytestsRow(index)
            | MenuId::AnimTransitionFrom(index)
            | MenuId::AnimTransitionTo(index) => ElementId::from((self.id(), index)),
            _ => ElementId::from(self.id()),
        }
    }
}

type Action = Rc<dyn Fn(&mut Shell, &mut Context<Shell>)>;

/// The open menu's keyboard state. One of each is enough: at most one menu
/// is ever open.
pub(super) struct MenuNav {
    focus: FocusHandle,
    pub(super) cursor: Option<usize>,
    scroll: ScrollHandle,
}

impl MenuNav {
    pub(super) fn new(cx: &mut App) -> Self {
        MenuNav {
            focus: cx.focus_handle(),
            cursor: None,
            scroll: ScrollHandle::new(),
        }
    }
}

/// One row. Built with the `with_*` chain rather than a struct literal so a
/// plain item stays a one-liner at the call site.
pub(super) struct Item {
    icon: Option<IconName>,
    /// A class's own icon in place of `icon`, for a row that inserts one.
    class_icon: Option<crate::explorer::ClassIcon>,
    label: SharedString,
    enabled: bool,
    checked: bool,
    action: Option<Action>,
    separator: bool,
    /// What the row does, in a sentence, shown as its tooltip.
    hint: Option<SharedString>,
}

pub(super) fn item(label: impl Into<SharedString>) -> Item {
    Item {
        icon: None,
        class_icon: None,
        label: label.into(),
        enabled: true,
        checked: false,
        action: None,
        separator: false,
        hint: None,
    }
}

/// A hairline between groups of rows; Enter on it does nothing.
pub(super) fn separator() -> Item {
    Item {
        separator: true,
        ..item("")
    }
}

impl Item {
    fn is_enabled(&self) -> bool {
        self.enabled && self.action.is_some()
    }

    pub(super) fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// `class`'s Explorer icon, for a row that makes one.
    pub(super) fn class_icon(mut self, class: &str, pack: crate::class_icons::IconPack) -> Self {
        self.class_icon = Some(crate::explorer::resolve_icon(class, pack));
        self
    }

    /// A row with no real handler behind it yet. It still draws, seeing
    /// what Studio offers here, greyed, beats a menu that quietly omits it
    /// (the same rule `menu_bar`'s disabled items follow).
    pub(super) fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    /// A tooltip saying what the row does, where the label alone is terse.
    pub(super) fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub(super) fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub(super) fn on_click(
        mut self,
        action: impl Fn(&mut Shell, &mut Context<Shell>) + 'static,
    ) -> Self {
        let label = self.label.clone();
        self.action = Some(Rc::new(move |shell, cx| {
            crate::activity::info(format_args!("menu: {label}"));
            action(shell, cx)
        }));
        self
    }
}

/// A trigger wired to its menu. `trigger` is whatever the caller wants
/// clicked, a ribbon tile, an overflow "…", a panel header button.
pub(super) fn dropdown(
    shell: &Shell,
    menu: MenuId,
    trigger: super::chrome::Trigger,
    items: Vec<Item>,
    cx: &mut Context<Shell>,
) -> impl IntoElement + 'static {
    dropdown_at(shell, menu, trigger, items, Anchor::TopLeft, cx)
}

/// [`dropdown`] for a trigger that is already one item of a roving group
/// (a ribbon tile): the group is the Tab stop, so the trigger doesn't get
/// one of its own.
pub(super) fn dropdown_in_group(
    shell: &Shell,
    menu: MenuId,
    trigger: super::chrome::Trigger,
    items: Vec<Item>,
    cx: &mut Context<Shell>,
) -> impl IntoElement + 'static {
    popover(shell, menu, trigger, items, Anchor::TopLeft, None, cx)
}

/// [`dropdown`] with the menu's `anchor` corner on the trigger: a trigger
/// at a window's right edge opens its menu leftwards, one near the bottom
/// upwards.
///
/// The trigger is a Tab stop of its own: Enter or Space on it opens the
/// menu on its first row, the keyboard half of the menu-button pattern.
/// Toolkit triggers carry only a `tab_index`, which the window's own Tab
/// walk (`shell::roving::TabOrder`) never reads, so without this an
/// overflow "…" was mouse-only.
pub(super) fn dropdown_at(
    shell: &Shell,
    menu: MenuId,
    trigger: super::chrome::Trigger,
    items: Vec<Item>,
    anchor: Anchor,
    cx: &mut Context<Shell>,
) -> impl IntoElement + 'static {
    let stop = shell.tab_order.claim(cx);
    let len = items.len();
    let handle = cx.entity();
    let focus = shell.menu_nav.focus.clone();
    div()
        .id(SharedString::from(format!("{menu:?}-stop")))
        .track_focus(&stop)
        .rounded(tokens::radius())
        .focus_visible(|this| this.shadow(tokens::focus_ring(tokens::dock())))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if !matches!(event.keystroke.key.as_str(), "enter" | "space") {
                return;
            }
            cx.stop_propagation();
            focus.focus(window, cx);
            handle.update(cx, |shell, cx| {
                shell.open_menu = Some(menu);
                shell.menu_nav.cursor = Move::First.from(None, len);
                cx.notify();
            });
        })
        .child(popover(
            shell,
            menu,
            trigger,
            items,
            anchor,
            Some(stop.clone()),
            cx,
        ))
}

fn popover(
    shell: &Shell,
    menu: MenuId,
    trigger: super::chrome::Trigger,
    items: Vec<Item>,
    anchor: Anchor,
    // Where focus goes back to once the menu closes: the trigger's own Tab
    // stop, so the keyboard picks up where it left off.
    back: Option<FocusHandle>,
    cx: &mut Context<Shell>,
) -> impl IntoElement + 'static {
    let handle = cx.entity();
    let open = shell.open_menu == Some(menu);
    let closed_back = back.clone();
    let len = items.len();
    let focus = shell.menu_nav.focus.clone();
    let cursor = clamp(shell.menu_nav.cursor.filter(|_| open), len);
    let scroll = shell.menu_nav.scroll.clone();

    Popover::new(menu.element_id())
        .anchor(anchor)
        .open(open)
        .track_focus(&focus)
        // The popover draws no chrome of its own: §5.4's container *is* the
        // chrome, and two stacked backgrounds would double the border.
        .appearance(false)
        .on_open_change({
            let handle = handle.clone();
            move |open, window, cx| {
                let open = *open;
                let keyboard = window.last_input_was_keyboard();
                if let Some(back) = closed_back.as_ref().filter(|_| !open && keyboard) {
                    back.focus(window, cx);
                }
                handle.update(cx, |shell, cx| {
                    if open {
                        shell.menu_nav.scroll.set_offset(Point::default());
                    }
                    shell.open_menu = open.then_some(menu);
                    shell.menu_nav.cursor = (open && keyboard)
                        .then(|| Move::First.from(None, len))
                        .flatten();
                    cx.notify();
                });
            }
        })
        .trigger(trigger)
        .content(move |_, window, _| {
            let back = back.clone();
            let max_height = window.viewport_size().height - WINDOW_MARGIN * 2.;
            let actions: Rc<[Option<Action>]> = items
                .iter()
                .map(|item| item.is_enabled().then(|| item.action.clone()).flatten())
                .collect();
            let key_shell = handle.clone();
            let confirm_shell = handle.clone();
            div()
                .track_focus(&focus)
                .on_key_down(move |event: &KeyDownEvent, _, cx| {
                    let Some(movement) = Move::of(&event.keystroke, true) else {
                        return;
                    };
                    cx.stop_propagation();
                    key_shell.update(cx, |shell, cx| {
                        shell.menu_nav.cursor = movement.from(shell.menu_nav.cursor, len);
                        if let Some(index) = shell.menu_nav.cursor {
                            shell.menu_nav.scroll.scroll_to_item(index);
                        }
                        cx.notify();
                    });
                })
                // Enter and Space reach the popover as its `Confirm`: taken
                // here first, so they run the row rather than only close.
                // With nothing highlighted (a mouse-opened menu) they go on
                // to the popover, which closes it as before.
                .on_action(move |_: &Confirm, window, cx| {
                    let Some(index) = clamp(confirm_shell.read(cx).menu_nav.cursor, len) else {
                        cx.propagate();
                        return;
                    };
                    let Some(Some(action)) = actions.get(index).cloned() else {
                        return;
                    };
                    if let Some(back) = &back {
                        back.focus(window, cx);
                    }
                    confirm_shell.update(cx, |shell, cx| {
                        shell.open_menu = None;
                        action(shell, cx);
                        cx.notify();
                    });
                })
                .child(container(
                    handle.clone(),
                    &items,
                    cursor,
                    &scroll,
                    max_height,
                ))
        })
}

/// `menu`'s rows at `position` (window coordinates) rather than under a
/// trigger: a context menu. Open while [`Shell::open_menu`] names `menu`,
/// closed by a click outside it, Escape, or running a row, and walked by
/// the keyboard like every other menu once [`MenuNav`]'s focus is given to
/// it (see [`focus_for_pointer_menu`]).
pub(super) fn at_pointer(
    shell: &Shell,
    menu: MenuId,
    position: Point<Pixels>,
    items: Vec<Item>,
    window: &Window,
    cx: &mut Context<Shell>,
) -> Option<AnyElement> {
    if shell.open_menu != Some(menu) {
        return None;
    }
    let len = items.len();
    let cursor = clamp(shell.menu_nav.cursor, len);
    let actions: Rc<[Option<Action>]> = items
        .iter()
        .map(|item| item.is_enabled().then(|| item.action.clone()).flatten())
        .collect();
    let max_height = window.viewport_size().height - WINDOW_MARGIN * 2.;
    let surface = div()
        .id(menu.element_id())
        .track_focus(&shell.menu_nav.focus)
        .occlude()
        .on_key_down(cx.listener(move |shell, event: &KeyDownEvent, _, cx| {
            let keystroke = &event.keystroke;
            if matches!(keystroke.key.as_str(), "enter" | "space") {
                let run = clamp(shell.menu_nav.cursor, len)
                    .and_then(|index| actions.get(index).cloned().flatten());
                if let Some(action) = run {
                    shell.open_menu = None;
                    action(shell, cx);
                }
            } else if let Some(movement) = Move::of(keystroke, true) {
                shell.menu_nav.cursor = movement.from(shell.menu_nav.cursor, len);
            } else {
                return;
            }
            cx.stop_propagation();
            cx.notify();
        }))
        .on_mouse_down_out(cx.listener(|shell, _: &MouseDownEvent, _, cx| {
            shell.open_menu = None;
            cx.notify();
        }))
        .child(container(
            cx.entity(),
            &items,
            cursor,
            &shell.menu_nav.scroll,
            max_height,
        ))
        .child(gpui_base::occlusion::probe());
    Some(
        deferred(
            anchored()
                .position(position)
                .snap_to_window_with_margin(WINDOW_MARGIN)
                .child(surface),
        )
        .with_priority(1)
        .into_any_element(),
    )
}

/// Opens `menu` as a pointer menu and hands it the keyboard.
pub(super) fn focus_for_pointer_menu(
    shell: &mut Shell,
    menu: MenuId,
    window: &mut Window,
    cx: &mut App,
) {
    shell.open_menu = Some(menu);
    shell.menu_nav.cursor = None;
    shell.menu_nav.scroll.set_offset(Point::default());
    shell.menu_nav.focus.focus(window, cx);
}

/// The gap `gpui_base`'s popup keeps from each window edge when it clamps a
/// surface into the window. A menu taller than the window less both gaps
/// scrolls instead, or its last rows (the Device menu's headsets) end up
/// below the window where no pointer reaches them.
const WINDOW_MARGIN: Pixels = px(8.);

/// The menu arrives rather than appearing: a short fade with a 4px settle,
/// on the ease-out every other motion in the editor uses. GPUI has no
/// element transform, so this is a translation only (see
/// `UX_GUIDELINES.md`'s deviation list).
fn container(
    shell: Entity<Shell>,
    items: &[Item],
    cursor: Option<usize>,
    scroll: &ScrollHandle,
    max_height: Pixels,
) -> impl IntoElement {
    menu_surface(shell, items, cursor)
        .id("menu-scroll")
        .max_h(max_height)
        .overflow_y_scroll()
        .track_scroll(scroll)
        .scrollbar_y(scroll)
        .with_animation(
            "menu-open",
            Animation::new(tokens::DURATION_MENU).with_easing(tokens::easing_soft),
            |this, delta| this.opacity(delta).mt(px(-4. + 4. * delta)),
        )
}

fn menu_surface(shell: Entity<Shell>, items: &[Item], cursor: Option<usize>) -> Div {
    surface().children(items.iter().enumerate().map(|(index, item)| {
        match item.separator {
            true => div()
                .h(px(1.))
                .my(px(3.))
                .bg(tokens::border())
                .into_any_element(),
            false => row(shell.clone(), index, item, cursor == Some(index)).into_any_element(),
        }
    }))
}

/// §9's menu container, without its rows: `chrome`, the one radius, 4px of
/// padding and the elevation its hairline carries. Shared with the
/// Explorer's context menu, which builds its own rows because its actions
/// need a `Window` the controlled dropdown's [`Action`] cannot carry.
pub(super) fn surface() -> Div {
    v_flex()
        .min_w(px(180.))
        .p(px(4.))
        .gap(px(1.))
        .bg(tokens::chrome())
        .rounded(tokens::radius())
        .shadow(tokens::elevation())
}

/// One menu row, in every state it has.
///
/// The selection "flash" is the pressed style rather than a fixed 100ms
/// timer: holding the button paints `accent-soft-bg`, releasing runs the
/// action and closes the menu. A real click holds for roughly that long
/// anyway, and tying the flash to the press means it can never outlive the
/// menu it is confirming.
fn row(shell: Entity<Shell>, index: usize, item: &Item, highlighted: bool) -> impl IntoElement {
    let enabled = item.is_enabled();
    let action = item.action.clone();

    row_chrome_with(
        ("menu-item", index),
        match item.class_icon.clone() {
            Some(icon) => Some(super::rows::class_icon(icon)),
            None => item
                .icon
                .map(|icon| Icon::new(icon).size(px(12.)).into_any_element()),
        },
        item.label.clone(),
        enabled,
        item.checked,
    )
    // The keyboard's highlight wears the hover's surface, and the pointer
    // moves it: one row is "the one Enter runs", however it got there.
    .when(highlighted, |this| this.bg(tokens::hover()))
    .when_some(item.hint.clone(), |this, hint| {
        this.tooltip(move |window, cx| super::tooltip::text(hint.clone(), window, cx))
    })
    .on_hover({
        let shell = shell.clone();
        move |hovered, _, cx| {
            if *hovered {
                shell.update(cx, |shell, cx| {
                    shell.menu_nav.cursor = Some(index);
                    cx.notify();
                });
            }
        }
    })
    .when(enabled, |this| {
        this.on_click(move |_, _, cx| {
            let action = action.clone();
            shell.update(cx, |shell, cx| {
                shell.open_menu = None;
                if let Some(action) = action {
                    action(shell, cx);
                }
                cx.notify();
            });
        })
    })
}

/// One menu row's chrome, without a handler on it. Shared with the
/// Explorer's context menu (see [`surface`]).
pub(super) fn row_chrome(
    id: impl Into<ElementId>,
    icon: Option<IconName>,
    label: SharedString,
    enabled: bool,
    checked: bool,
) -> Stateful<Div> {
    let icon = icon.map(|icon| Icon::new(icon).size(px(12.)).into_any_element());
    row_chrome_with(id, icon, label, enabled, checked)
}

/// [`row_chrome`] with any leading element, a class's sprite as much as a
/// Lucide glyph.
fn row_chrome_with(
    id: impl Into<ElementId>,
    icon: Option<AnyElement>,
    label: SharedString,
    enabled: bool,
    checked: bool,
) -> Stateful<Div> {
    h_flex()
        .id(id.into())
        .w_full()
        .h(px(24.))
        .flex_none()
        .items_center()
        .gap(px(6.))
        .px(px(8.))
        .rounded(tokens::radius())
        .text_size(tokens::text_sm())
        .line_height(tokens::line_sm())
        .map(|this| {
            if enabled {
                this.cursor_pointer()
                    .text_color(tokens::text_strong())
                    .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                    .active(|this| this.bg(tokens::selection()))
            } else {
                // `text-disabled` alone, not the spec's further 40% opacity
                // on top of it: the token is already the dim end of the
                // ramp, and dimming it again lands at 1.3:1, which is not
                // "unavailable" so much as "invisible".
                this.cursor_not_allowed()
                    .text_color(tokens::text_disabled())
            }
        })
        .when_some(icon, |this, icon| this.child(icon))
        .child(div().flex_1().child(label))
        .when(checked, |this| {
            this.child(Icon::new(IconName::Check).size(px(10.)))
        })
}
