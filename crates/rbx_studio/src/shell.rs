//! Window layout: a Studio-style `DockArea` (see `shell::dock`) whose default
//! arrangement is the tabbed 3D view over the Output log on the left, the
//! Explorer and Properties stacked on the right, but any of the four can be
//! dragged to another edge or stacked as tabs.

mod align;
mod animation;
mod app_window;
mod argon_diff_window;
mod argon_sync;
mod asset_manager;
mod asset_place;
mod attributes_panel;
mod avatar_dock;
mod bars;
mod brick_color;
mod bytecode_dock;
mod change_class;
pub(crate) mod chrome;
mod clipboard;
mod close_place;
mod coedit;
mod command;
mod command_run;
mod constraint_tool;
mod controller_emulator;
mod credential_watch;
mod debugging;
mod device_sim;
mod discord;
mod dock_drag;
mod docks;
mod documents;
mod drag;
mod dragger_modes;
mod edit;
mod explorer_edit;
mod explorer_icons;
mod explorer_lag;
mod export;
mod folder_color;
mod format;
mod freeze;
pub(crate) mod game;
mod group;
mod guides;
mod history;
mod image_size;
pub(crate) mod import3d;
mod input_panel;
mod insert_file;
mod keys;
mod layers;
mod layers_panel;
mod layout;
pub(super) mod layout_switcher;
mod light_guides;
mod localization;
mod loren_dupes;
mod loren_panel;
mod luau_lsp;
mod mcp;
#[cfg(test)]
pub(crate) use mcp::VIEWS;
mod menu;
mod menu_commands;
mod modeling;
mod native_tc;
mod open_place;
mod output;
mod palette;
mod panel_window;
mod panels;
mod part_view;
mod perf_view;
mod permissions;
mod pivot;
mod place_merge;
mod play;
mod play_bar;
mod play_sandbox;
mod playtests;
mod plugins;
pub(crate) mod project;
mod property_clipboard;
mod property_element;
mod quality;
mod query_select;
mod recovery;
mod ref_pick;
mod reimport;
mod reparent;
mod reveal;
mod ribbon;
pub(crate) mod rig;
mod roblox_login;
mod roblox_publish;
mod roving;
mod script_sync;
mod solid_modeling;
mod studio_presence;
mod team_presence;
mod texture_tile;

pub(crate) use chrome::panel_topbar;
pub(crate) use coedit::BETA_ID as COEDIT_BETA_ID;
pub(crate) use export::Export;
pub(crate) use find_in_place::OpenFindInPlace;
pub(crate) use layout::{
    edge_from_key, edge_key, BarPlace, Bars, Edge, Panel, SavedEdge, SavedGroup, SavedLayout,
    Toolbar, FLOAT_START,
};
pub(crate) use modeling::BETA_ID as MODELING_BETA_ID;
pub(crate) use play::copy_name::DEFAULT as PLAY_COPY_NAME_DEFAULT;
pub(crate) use play::PlayClient;
pub(crate) use playtests::DEFAULT_RATE_HZ as PLAYTEST_RATE_DEFAULT;
pub(crate) use plugins::install_text_box_keys;
pub(crate) use profiler_dock::OpenMicroProfiler;
pub(crate) use reimport::BETA_ID as AUTO_REIMPORT_BETA_ID;
pub(crate) use roving::install as install_key_bindings;
pub(crate) use script_folds::FoldMemory;
pub(crate) use settings_window::open::{
    bring_forward as bring_settings_forward, fill_loading as fill_loading_settings,
    open_loading as open_loading_settings,
};
pub(crate) use team_presence::key_arrived;
pub(crate) use ugc::VISUAL_BETA_ID as UGC_VISUAL_BETA_ID;
pub(crate) use vfx::BETA_ID as VFX_BETA_ID;
pub(crate) use video_upload::{enabled as video_upload_enabled, BETA_ID as VIDEO_UPLOADS_BETA_ID};
pub(crate) use view_snap::PresetView;
mod toolbox;
mod tree_keys;

mod argon_dock;
mod datastores;
mod find_in_place;
mod game_settings;
mod leak_finder;
mod loadtest_dock;
pub(crate) mod local_run;
mod prepublish;
mod profiler_dock;
mod remote_inspector;
mod require_graph;
mod rows;
mod save;
mod save_template;
mod script_analysis;
mod script_finder;
mod script_folds;
mod script_graph;
mod script_panel;
mod script_toolbar;
mod scripts;
mod scroll;
mod scrub;
mod security_audit;
mod selection;
mod settings_window;
mod shortcuts_window;
mod sound_preview;
mod style_panel;
mod sun;
mod templates_live;
mod templates_window;
mod terrain;
mod tests_dock;
mod theme_live;
mod toolbar;
pub(crate) mod tooltip;
mod ugc;
mod ui_editor;
mod update_planning;
mod vfx;
mod video_upload;
mod view_snap;
mod viewport_dock;
mod viewport_strip;
mod wally_dock;
mod wally_sync;
mod workspace;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::input::{Enter, InputEvent, InputState};
use gpui_kit::component::select::{SearchableVec, SelectEvent, SelectState};
use gpui_kit::component::tree::TreeState;
use gpui_kit::component::{h_flex, v_flex, IndexPath};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;
use rbx_viewer::pick::Selected;
use rbx_viewer::QualityLevel;

use crate::align::Options as AlignOptions;
use crate::class_icons::IconPack;
use crate::cli::Launch;
use crate::command_bar::CommandBar;
use crate::explorer::Explorer;
use crate::folder_colors::FolderColors;
use crate::history::{History, DEFAULT_CAP};
use crate::menu_bar::MenuBar;
use crate::pacing::UnfocusedFps;
use crate::properties::{self, Properties};
use crate::save::Format;
use crate::script_editor::ScriptEditor;
use crate::settings::{DraggerSettings, Settings};
use crate::tokens;
use crate::transform::{Targets, Transform};
use crate::workspace_view::{
    AssetWarnings, CanvasUpdated, Opened, PoseSynced, ViewportAction, WorkspaceView,
};
use crate::Place;
use chrome::{Document, Drag};
use menu::MenuId;
use quality::{quality_labels, quality_row};
use selection::{outlined, Selection};
use toolbar::snap::SnapFields;

/// The graphics quality dropdown's list: plain labels, since the mode a label
/// stands for is read back out of the label itself.
type QualityOptions = SearchableVec<SharedString>;

pub(crate) struct Shell {
    /// The top menu bar (File/Edit/Model/View); see `crate::menu_bar`. Kept
    /// as a field so `Render for Shell` has an entity to mount, and so the
    /// window-level F10/Alt handlers below have something to reach into,
    /// which title is current and which menu is open lives entirely inside it.
    menu_bar: Entity<MenuBar>,
    title: SharedString,
    /// Set when `title` changes after the window opened (File › Save to
    /// File As…), so the next render tells the window manager too.
    retitle: bool,
    viewport: Entity<WorkspaceView>,
    explorer: Rc<Explorer>,
    tree: Entity<TreeState>,
    /// Whether the Explorer lists every root the file has rather than just
    /// Studio's default service set. Persisted (see `settings`); every write
    /// goes through [`Shell::save_settings`].
    show_all_services: bool,
    /// See `explorer::ServiceOverrides`; persisted.
    service_overrides: crate::explorer::ServiceOverrides,
    /// The dropdown's current pick, kept alongside the `Select` entity itself
    /// so a settings write never has to reach into GPUI state to read it back.
    quality_choice: QualityLevel,
    /// The window went fullscreen for a game's Fullscreen setting (and goes
    /// back when the game stops or the setting goes off).
    play_fullscreen: bool,
    /// Whether the viewport's main camera is orthographic rather than
    /// perspective. Persisted (see `settings`); every write goes through
    /// [`Shell::save_settings`].
    orthographic: bool,
    /// The viewport's Fullbright view (see `WorkspaceView::set_fullbright`):
    /// flat light for working in a dark place. A view aid, so not persisted.
    fullbright: bool,
    /// Whether the viewport's top-right orientation indicator draws at all.
    /// Persisted the same way `orthographic` is, for the same reason: it's
    /// meant to be a durable preference, not a per-session debug switch.
    axis_indicator: bool,
    /// Whether a part in front of the selection hides its outline box.
    /// Persisted the same way `orthographic` is (see `settings`).
    selection_occluded: bool,
    /// The Performance view, while it is on, see [`perf_view`].
    perf: Option<perf_view::PerfView>,
    /// Whether the viewport draws its `ScreenGui`s: the ribbon's Show UI.
    /// Per session, not persisted, as Studio's View > UI is.
    show_screen_gui: bool,
    /// Whether a selected light draws its guide, Studio's `Show Light
    /// Guides`. Persisted the same way `orthographic` is (see `settings`).
    light_guides: bool,
    /// The guide segments last sent to the viewport, so an edit that leaves
    /// them as they were sends nothing, see `shell::light_guides`.
    light_guides_sent: Vec<rbx_viewer::Segment>,
    /// Which of the class icon kit's two variants the Explorer draws.
    /// Persisted (see `settings`); every write goes through
    /// [`Shell::save_settings`].
    icon_pack: IconPack,
    /// The user chose `icon_pack`, so a theme switch leaves it alone.
    icon_pack_picked: bool,
    /// Which installed icon pack (see `crate::packs`) is drawn over the kit,
    /// and every pack found at startup for the Explorer menu to list,
    /// listed once because the menu is rebuilt every frame.
    appearance: crate::packs::Appearance,
    installed_icon_packs: Vec<String>,
    /// The theme on screen, for its icons, which the Explorer's own icon
    /// pack choice is layered over, and what tells the editor it changed
    /// (see `shell::theme_live`).
    theme: crate::theme::ThemePack,
    theme_watch: crate::theme::Watch,
    /// A checked video waiting on its price (see `shell::video_upload`).
    pending_video: Option<video_upload::PendingVideo>,
    /// Auto-Reimport's watched instances and reimports in flight (see
    /// `shell::reimport`).
    reimports: reimport::Reimports,
    /// The render loop's frame rate cap while the window is unfocused (see
    /// `pacing::FocusPacing`). Persisted (see `settings`); every write goes
    /// through [`Shell::save_settings`].
    unfocused_fps: UnfocusedFps,
    /// The dragger guides' switches (see `shell::guides`). Persisted.
    dragger: DraggerSettings,
    /// The free camera's feel (see `settings::Controls`). Persisted, with
    /// the snap increments, which live in [`Shell::transform`].
    camera_feel: rbx_viewer::CameraFeel,
    /// See `Settings::calibration`; persisted.
    calibration: rbx_viewer::Calibration,
    /// The three composite widgets that are one Tab stop each: the
    /// document tab strip, the ribbon's category tabs, and the ribbon's own
    /// controls. See `shell::roving`.
    document_nav: roving::Roving,
    ribbon_tabs_nav: roving::Roving,
    ribbon_nav: roving::Roving,
    /// The ribbon strip's scroll position, for its overflow chevrons.
    ribbon_scroll: ribbon::RibbonScroll,
    /// The Properties panel's own group. Without it every section header
    /// and every checkbox is its own Tab stop, measured at 32 presses to
    /// get from the panel back to the ribbon, which defeats the entire
    /// point of Tab moving between regions.
    properties_nav: roving::Roving,
    /// The Viewport dock's settings, one Tab stop for the lot, see
    /// `shell::viewport_dock`.
    viewport_nav: roving::Roving,
    /// The Script Editor's Code | Graph pills, see `shell::script_panel`.
    script_view_nav: roving::Roving,
    /// The window's Tab order, handed out afresh every render, see
    /// `shell::roving::TabOrder`.
    tab_order: roving::TabOrder,
    /// Each region's cached view, see `shell::part_view`.
    part_views: HashMap<part_view::Part, Entity<part_view::PartView>>,
    /// The Explorer tree's keyboard door: the wrapper that holds the
    /// Explorer's place in the Tab order and hands focus on to the tree
    /// itself, whose own handle the toolkit keeps private.
    tree_focus_handle: FocusHandle,
    /// The window's own focus target, where focus lands when whatever held
    /// it leaves the tree (see `Shell::new`'s `focus_lost`).
    root_focus: FocusHandle,
    /// An explicit reduce-motion choice, or `None` to follow the desktop.
    reduce_motion: Option<bool>,
    /// A numeric field being dragged, see `shell::scrub`.
    scrub: Option<scrub::Scrub>,
    /// The open `NumberSequence`/`ColorSequence` graph, if any: a window of
    /// its own (see `crate::sequence_window`, which owns everything about
    /// it), kept only so opening a second one replaces the first.
    sequence: Option<WindowHandle<gpui_kit::component::Root>>,
    /// The open Argon review Diff window, if any, see
    /// `shell::argon_diff_window`, the same one-window-of-its-own shape as
    /// [`Self::sequence`] above.
    argon_diff: Option<WindowHandle<gpui_kit::component::Root>>,
    /// Studio Settings, while open, see `settings_window`.
    settings_window: Option<WindowHandle<gpui_kit::component::Root>>,
    /// Settings is opening: its window opens a frame later (see
    /// `Shell::open_settings`).
    settings_opening: bool,
    /// Script Templates, while open, see `templates_window`.
    templates_window: Option<WindowHandle<gpui_kit::component::Root>>,
    /// Customize Shortcuts, while open, see `shortcuts_window`.
    shortcuts_window: Option<WindowHandle<gpui_kit::component::Root>>,
    /// The Require Graph, while open, see `require_graph`.
    require_graph_window: Option<WindowHandle<gpui_kit::component::Root>>,
    /// The Controller Emulator, while open, see `controller_emulator`.
    controller_window: Option<WindowHandle<gpui_kit::component::Root>>,
    /// What the Controller Emulator's pad reports while its window is
    /// open, for Play (local)'s client.
    controller_pad: std::rc::Rc<std::cell::Cell<Option<rbx_play::gamepad::PadState>>>,
    /// Version History, while open, see `roblox_publish::history`.
    version_history: Option<WindowHandle<gpui_kit::component::Root>>,
    /// Game Settings, while open, see `game_settings`.
    game_settings: Option<WindowHandle<gpui_kit::component::Root>>,
    /// Data Stores, while open, see `datastores`.
    data_stores: Option<WindowHandle<gpui_kit::component::Root>>,
    update_planning: Option<WindowHandle<gpui_kit::component::Root>>,
    /// Check Avatar Item and Upload Avatar Item, while open, see `ugc`.
    ugc_validator: Option<WindowHandle<gpui_kit::component::Root>>,
    ugc_face: Option<WindowHandle<gpui_kit::component::Root>>,
    ugc_upload: Option<WindowHandle<gpui_kit::component::Root>>,
    /// Export as App, while open, see `app_window`.
    app_export: Option<WindowHandle<gpui_kit::component::Root>>,
    /// The Accessory Fitting Tool, while open, see `ugc::fitting`.
    ugc_fitting: Option<WindowHandle<gpui_kit::component::Root>>,
    /// Undo and redo steps installed so far, for windows that keep instances
    /// of their own in the place and must rebuild them after one.
    history_installs: u64,
    /// Install from GitHub's progress, kept here so it outlives Settings.
    theme_install: settings_window::ThemeInstall,
    /// The Explorer's type-ahead buffer, see `shell::tree_keys`.
    typeahead: tree_keys::Typeahead,
    /// The Explorer's own editing affordances, the `+` picker, the
    /// right-click menu and the in-place name box. See
    /// `shell::explorer_edit`.
    explorer_edit: explorer_edit::ExplorerEdit,
    /// Whether a new instance whose name a sibling already carries is
    /// numbered, and whether inserting or selecting expands the tree to
    /// reveal the instance. Real Studio's two insertion preferences, both
    /// persisted, see `shell::explorer_edit::picker`.
    increment_names: bool,
    expand_on_select: bool,
    /// See `Settings::insert_anchored`; read by every insert path.
    insert_anchored: bool,
    /// See `Settings::strip_on_publish`.
    strip_on_publish: bool,
    /// See `Settings::prepublish_skip`.
    prepublish_skip: Vec<u64>,
    /// Editor layers and 3D notes; see `shell::layers`.
    layers: layers::LayerState,
    search: Entity<InputState>,
    /// What the Explorer's search field holds, trimmed; see
    /// `explorer::search`.
    explorer_query: String,
    /// The search field's query mode and what its query last matched; see
    /// `shell::query_select`.
    query: query_select::QuerySearch,
    filter: Entity<InputState>,
    properties: Properties,
    /// One open `Input` per Properties row currently being edited, keyed by
    /// property name; see `shell::edit`.
    edits: edit::Edits,
    image_sizes: image_size::ImageSizes,
    explorer_icons: explorer_icons::ExplorerIcons,
    /// What a running game has left the Explorer's rows behind by.
    explorer_lag: explorer_lag::ExplorerLag,
    /// What a handle drag can snap onto, read when one starts.
    snap_neighbours: drag::SnapNeighbours,
    sound_preview: sound_preview::SoundPreview,
    /// The Attributes/Tags section's own rename box and add-attribute/add-tag
    /// fields; see `shell::attributes_panel`.
    attribute_edits: attributes_panel::AttributeEdits,
    /// Mirrors the tree's selected row (see [`Shell::sync_selection`]).
    selection: Selection,
    /// Where a `Shift`-click's range starts in the Explorer: the row last
    /// clicked plainly or with `Ctrl`/`Cmd` (see [`Shell::select_range`]).
    range_anchor: Option<Ref>,
    /// This window's own copy/paste clipboard, replaced whole by every
    /// `Ctrl+C`: see `shell::clipboard`.
    clipboard: Vec<clipboard::Clipped>,
    /// The JSON the last Copy put on the system clipboard. While the system
    /// clipboard still holds it, Paste uses `clipboard` above; anything
    /// else there is pasted as JSON, see `shell::clipboard::json`.
    clipboard_text: Option<String>,
    /// The user's starter scripts, reloaded whenever their folder changes,
    /// see `crate::script_templates` and `shell::templates_live`.
    script_templates: crate::script_templates::ScriptTemplates,
    /// The templates folder's fingerprint as of the last load.
    templates_stamp: u64,
    /// The command palette, and what it has run this session.
    palette: palette::Palette,
    /// The `BasePart` the cursor was last resolved to be over, if any, see
    /// `shell::drag::hover_in_viewport`. Kept here, alongside `selection`
    /// above, purely to dedupe: the viewport reports cursor motion on every
    /// pixel, and only an actual change is worth a command down to the
    /// render thread.
    hovered: Vec<Selected>,
    /// Every part the selection covers, the selected parts and every part
    /// beneath a selected `Model`: exactly the referents a drag writes, kept
    /// so `shell::command::refresh_for` can tell a drag's own writes from
    /// an edit to something else without walking the tree per mouse move.
    /// Re-read whenever the draggers' targets are (see
    /// `Shell::sync_viewport_selection`, `Shell::reflect_changes`).
    covered: HashSet<Ref>,
    /// Every script open in the Script Editor panel; see `shell::scripts`.
    scripts: ScriptEditor,
    /// Each open tab's Graph side, once shown, see `shell::script_graph`.
    graphs: std::collections::HashMap<Ref, script_graph::GraphEditor>,
    /// Breakpoints and the debug run, if any, see `shell::debugging`.
    debug: debugging::Debugging,
    /// `luau-lsp` behind the script editor and Script Analysis; see
    /// `shell::luau_lsp`.
    lsp: luau_lsp::Session,
    /// The Tests dock's specs and last results; see `shell::tests_dock`.
    tests: tests_dock::TestsDock,
    /// The Bytecode dock's options and last listing; see `shell::bytecode_dock`.
    bytecode: bytecode_dock::BytecodeDock,
    /// The Toolbox dock's search and inserts; see `shell::toolbox`.
    toolbox: toolbox::ToolboxDock,
    asset_manager: asset_manager::AssetManager,
    /// The Find in Place dock's fields and results; see `shell::find_in_place`.
    find_place: find_in_place::FindInPlace,
    /// The MicroProfiler dock's held frames and ScriptProfiler view; see
    /// `shell::profiler_dock`.
    profiler: profiler_dock::ProfilerDock,
    /// The Remote inspector's filters and picked call; see
    /// `shell::remote_inspector`.
    remote_inspector: remote_inspector::RemoteInspectorDock,
    /// The Leak finder dock's snapshots; see `shell::leak_finder`.
    leaks: leak_finder::LeakDock,
    /// The Load test dock's settings and the run it shows; see
    /// `shell::loadtest_dock`.
    load_test: loadtest_dock::LoadTestDock,
    properties_scroll: ScrollHandle,
    /// The Style Editor panel's open fields and last error; see
    /// `shell::style_panel`.
    style_edits: style_panel::StyleEdits,
    input_edits: input_panel::InputEdits,
    /// The Security Audit dock's cached findings; see `shell::security_audit`.
    audit: security_audit::AuditState,
    /// The Pre-publish dock's cached check; see `shell::prepublish`.
    prepublish: prepublish::PrePublishState,
    /// The Localization dock's preview switch and strings; see
    /// `shell::localization`.
    localization: localization::LocalizationState,
    loren: loren_panel::LorenState,
    avatar: avatar_dock::AvatarDock,
    style_scroll: ScrollHandle,
    /// The UI Editor document's own state, its sub-tab, the screen on the
    /// canvas, the pan and zoom, the gesture in flight. See
    /// `shell::ui_editor`.
    ui: ui_editor::UiEditor,
    /// The Animation Editor document's own state; see `shell::animation`.
    anim: animation::Animation,
    /// The 3D Modeling tab, see `shell::modeling`.
    modeling: modeling::Modeling,
    /// The VFX tab, see `shell::vfx`.
    vfx: vfx::Vfx,
    /// Why the last Union, Intersect, Negate or Separate failed, over the 3D
    /// view; see `shell::solid_modeling`.
    solid_toast: Option<animation::toast::Toast>,
    quality: Entity<SelectState<QualityOptions>>,
    /// The canonical, mutable tree a Command Bar script runs against; see
    /// `Place::dom`.
    dom: WeakDom,
    /// Whole-DOM snapshots either side of `self.dom`; see `shell::history`.
    history: History,
    database: ReflectionDatabase,
    command_bar: CommandBar,
    /// The Command Bar's persistent runtime and its in-flight run; see
    /// `shell::command_run`.
    command_run: command_run::CommandRun,
    /// Every Command Bar run, success or failure; see `shell::output`.
    output: output::OutputLog,
    /// Which levels the Output panel currently shows; see `shell::output`.
    output_filter: output::OutputFilter,
    /// Whether Output rows print their `HH:MM:SS.SSS` timestamp; toggled from
    /// the panel's overflow menu (see `shell::dock`'s `dropdown_menu`) and
    /// Settings. Persisted.
    output_show_timestamps: bool,
    /// Whether Output rows draw their rich text tags (Settings › Explorer &
    /// Output › Rich text colours). Persisted.
    output_rich_text: bool,
    /// The Output panel's other display toggles (context, source, tables);
    /// persisted beside `output_show_timestamps`.
    output_display: crate::settings::OutputDisplay,
    /// Which context (Edit, Server, Client) the Output panel shows.
    output_context: output::ContextFilter,
    /// Whether opening a script's Graph side tidies it; persisted (see
    /// `settings`), written through `Shell::set_optimize_graph_on_open`.
    optimize_graph_on_open: bool,
    /// Whether the MCP server should listen; see `Settings::mcp_server`.
    mcp_enabled: bool,
    /// What MCP clients and plugins may do; see `permissions`.
    permissions: rbx_permissions::Shared,
    /// The Script Editor's text size at 1x; see `Settings::script_font_size`.
    script_font_size: f32,
    output_scroll: ScrollHandle,
    /// The Viewport dock's own, for when it is docked somewhere too short
    /// for its settings, see `shell::viewport_dock`.
    viewport_scroll: ScrollHandle,
    /// Where each of the dock's settings was laid out last frame, so a
    /// keyboard move can scroll the one it lands on into view.
    viewport_rows: Rc<std::cell::RefCell<Vec<Bounds<Pixels>>>>,
    /// The Output tab's free-text search box. Session-only and unpersisted,
    /// like `output_filter` beside it, a log you are still reading is not a
    /// setting.
    output_search: Entity<InputState>,
    /// The UI language the placeholders set in [`Shell::new`] are in.
    lang: usize,
    /// The Argon dock's own state: its fields, the level it edits, the
    /// bounds its last frame had, see `shell::argon_dock`.
    argon_ui: argon_dock::ArgonDock,
    /// The Wally dock's own state; see `shell::wally_dock`.
    wally_ui: wally_dock::WallyDock,
    /// The Viewport dock's own state; see `shell::viewport_dock`.
    viewport_ui: viewport_dock::ViewportDock,
    /// Recorded playtests and their replay; see `shell::playtests`.
    playtests: playtests::Playtests,
    /// The address `Settings::argon_address` should hold, a plain `String`
    /// rather than reading `argon_address` above back out, because
    /// `Shell::save_settings` takes no `cx` and an `Entity<InputState>`
    /// can't be read without one. Updated only on a successful connect
    /// (see `Shell::drain_argon_events`), not on every keystroke of a
    /// draft still being typed.
    argon_saved_address: String,
    /// The live connection to an `argon serve` instance, if any, see
    /// `shell::argon_sync`.
    argon: argon_sync::Sync,
    /// Studio's native Script Sync, see `shell::script_sync`.
    sync: script_sync::Sync,
    /// Argon's plugin settings, per level, see `settings::argon`. Written
    /// back through `Shell::save_settings` like every other preference.
    argon_settings: crate::settings::argon::ArgonSettings,
    /// The search field on the Wally dock (`shell::scripting_tools`),
    /// real, editable, local to this window; read by
    /// `Shell::wally_query_changed`.
    wally_query: Entity<InputState>,
    /// The Wally dock's search results and install state, see
    /// `shell::wally_sync`.
    wally: wally_sync::Search,
    /// File › Save as Template…'s prompt (see `shell::save_template`).
    save_template: save_template::SaveTemplate,
    /// The file `self.dom` was opened from and its on-disk format; see
    /// `shell::save`. Ctrl+S always writes back here, in this format,
    /// regardless of what the tree currently looks like.
    path: PathBuf,
    format: Format,
    /// File › Save/Publish to Roblox's dialogs and in-flight upload; see
    /// `shell::roblox_publish`.
    roblox: roblox_publish::RobloxPublish,
    /// File › Close Place's unsaved-changes prompt is up; see
    /// `shell::close_place`.
    close_prompt: bool,
    /// Where the close prompt above leads once answered, see
    /// `close_place`.
    after_close: close_place::AfterClose,
    /// Held by the prompt while it is up, so Escape reaches the window's
    /// key handler rather than whatever panel had focus.
    close_focus: FocusHandle,
    /// The Rig Builder dialog while it is up; see `shell::rig`.
    rig_dialog: Option<rig::RigDialog>,
    /// Held by the dialog like `close_focus`.
    rig_focus: FocusHandle,
    /// The Rig Builder's "Player" UserId field, and whether it is due the
    /// keyboard (set when Player is picked).
    rig_user: Entity<InputState>,
    rig_user_focus: bool,
    /// The layout switcher's "Save current as" name field, and whether its
    /// popover is open.
    layout_name: Entity<InputState>,
    layout_switcher_open: bool,
    /// The saved layout whose delete was pressed once: the next press
    /// deletes it.
    layout_delete_armed: Option<String>,
    /// The saved layout the switcher is renaming in place, and its field.
    layout_renaming: Option<String>,
    layout_rename: Entity<InputState>,
    /// This editor's window, which Close Place removes from outside it.
    window_handle: AnyWindowHandle,
    /// The game this place belongs to, when its window holds several (see
    /// `shell::game`): leaving and the Places bar go through it.
    game: Option<WeakEntity<game::GameWorkspace>>,
    /// This place's `Folder` colour tags; see `shell::folder_color`.
    folder_colors: FolderColors,
    /// Which transform tool the toolbar has active, and whether its draggers
    /// follow the part's own axes, see `crate::transform`. Owned here because
    /// the toolbar renders from it; pushed down to the viewport, which
    /// hit-tests against it, whenever it changes.
    transform: Transform,
    /// The model pivots a viewport drag carries with its parts, read once at
    /// the drag's first step, see `Shell::write_drag_after`.
    drag_followers: Vec<rbx_lua::pivot::Follower>,
    /// A drag's pre-gesture snapshot while no step has written anything yet,
    /// filed as the gesture's undo step by its first step that does.
    drag_unfiled: Option<WeakDom>,
    /// The two snap increment fields' live text, see `shell::toolbar::snap`.
    snap_fields: SnapFields,
    /// The Align tool's current toggles (axes, Min/Center/Max, World/Local,
    /// Selection Bounds/Active Object), see `crate::align`/`shell::align`.
    align: AlignOptions,
    /// Whether the Align popover is open, and so whether its live preview
    /// is being drawn, see `shell::align::Shell::refresh_align_preview`.
    align_open: bool,
    /// The Sun tool's body and gesture, and the drag under way, see
    /// `crate::sun`. Whether the tool is active at all is `transform.tool`.
    sun: crate::sun::SunTool,
    /// Model's Attachment, Constraint and Weld tools (see `constraint_tool`).
    constraint_tool: constraint_tool::ConstraintTool,
    /// Physical mode's welded parts carried by the drag in progress, at
    /// their grab placements (see `dragger_modes`).
    drag_mates: Vec<(Ref, glam::Mat4)>,
    /// The Terrain Editor's tool, settings and gesture in progress.
    terrain: terrain::TerrainEditor,
    /// Its panel's sliders and fields, built the first time it draws.
    terrain_fields: Option<terrain::TerrainFields>,
    terrain_scroll: ScrollHandle,
    /// Which of the ribbon's own category tabs is showing, see
    /// `shell::ribbon`. Session-only: real Studio's own ribbon always opens
    /// back on Home too, and there's nothing here worth writing to
    /// `settings` over.
    ribbon_tab: ribbon::Tab,
    /// Which editor the centre column shows (Row A). Switching it swaps
    /// *only* that column's contents, see `shell::workspace`.
    document: Document,
    /// Which editors have a tab in Row A, see `shell::documents`.
    documents: documents::OpenDocuments,
    /// Which dropdown is open, if any. Held here rather than inside each
    /// popover so that opening one closes the last, and so a menu item can
    /// close the menu it was clicked in (see `shell::menu`).
    open_menu: Option<MenuId>,
    /// Auto-Recovery's switch, interval and progress (see `shell::recovery`).
    recovery: recovery::Recovery,
    /// The open menu's keyboard focus and highlighted row (see `shell::menu`).
    menu_nav: menu::MenuNav,
    /// Which panel is on which edge and how big each edge is, the data
    /// that used to be the order of three `.child()` calls (see
    /// `shell::layout`). Persisted, along with the drag in progress if
    /// there is one.
    layout: layout::Layout,
    /// See `Settings::named_layouts`; persisted.
    /// The bars' right-click menu, the bar being dragged, the toolbar
    /// editor (see `shell::bars`).
    bars_ui: bars::BarsUi,
    named_layouts: Vec<crate::settings::NamedLayout>,
    /// The named layout most recently saved or applied, which is the one
    /// marked Active when several names hold the docks' arrangement.
    last_named_layout: Option<String>,
    /// The last unsaved arrangement switched away from, so the layout
    /// switcher can put it back instead of it being lost.
    custom_layout: Option<layout::SavedLayout>,
    /// The parts the ribbon's Part insert added in a row, the last still
    /// selected, which the next one aims past to stack on them (see
    /// `insert_part_in_view`).
    last_part_insert: Vec<Ref>,
    output_collapsed: bool,
    /// Settings › AI assistants › MCP server's listener; see `shell::mcp`.
    mcp: Option<crate::mcp::endpoint::Server>,
    /// MCP tool calls waiting on work only the shell can do.
    mcp_jobs: mcp::Jobs,
    discord: Option<crate::discord_presence::Presence>,
    discord_hide_names: bool,
    /// The Unix timestamp presence was started, keeps Discord's elapsed
    /// time stable across activity updates.
    discord_started: u64,
    /// No editor window has had focus for a while, shown as idling.
    discord_idle: bool,
    /// Polls for idleness while the main window is in the background.
    discord_idle_check: Option<Task<()>>,
    /// Play/Test without Studio, see `shell::play`.
    play: play::Play,
    /// Roblox Studio plugins and rbx-native's own, see `shell::plugins`.
    plugins: plugins::Plugins,
    /// "In Studio" on Roblox, see `shell::studio_presence`.
    studio_presence: studio_presence::StudioPresence,
    /// Collaborators through the presence relay, see `shell::team_presence`.
    team_presence: team_presence::TeamPresence,
    /// Team Create joined natively (`shell::native_tc`).
    native_tc: Option<native_tc::NativeTc>,
    native_tc_watch: Option<gpui_kit::Task<()>>,
    native_tc_offered: Option<u64>,
    native_tc_status: Option<native_tc::TcStatus>,
    /// The Test ribbon's Device menu, see `shell::device_sim`.
    device_sim: device_sim::DeviceSim,
    /// The code sign-in window, while open, see `shell::roblox_login`.
    roblox_login: Option<WindowHandle<gpui_kit::component::Root>>,
    /// An expired sign-in or key, and the notice offering setup again, see
    /// `shell::credential_watch`.
    credential_watch: credential_watch::CredentialWatch,
    /// The page the next Settings window opens on; see `open_settings_on`.
    pub(crate) settings_open_on: Option<&'static str>,
    drag: Option<Drag>,
    /// The dock currently being dragged by its tab, which is what puts the
    /// drop strips on screen (see `shell::dock_drag`). `None` the rest of
    /// the time, which is nearly always.
    dragging_panel: Option<layout::Panel>,
    /// One window per torn-out dock, kept in step with the layout by
    /// `shell::panel_window`.
    panel_windows: HashMap<layout::Panel, WindowHandle<gpui_kit::component::Root>>,
    /// Whether one of the editor's dialogs is showing, which puts the
    /// torn-out docks' windows away (`shell::panel_window`).
    dialog_up: bool,
    /// Where each window put away for a dialog was, to come back to.
    stowed_panel_windows: HashMap<layout::Panel, Bounds<Pixels>>,
    /// Whether the main window held focus last frame, so a torn-out dock
    /// is raised with it once rather than fought over every frame.
    window_was_active: bool,
    /// The editor's own window, which a torn-out dock docks back into and
    /// is raised with. Set by every render.
    editor_window: Option<AnyWindowHandle>,
    /// A dock just torn out by its tab and the screen point it was let go
    /// at, which its window opens under.
    torn_at: Option<(layout::Panel, Point<Pixels>)>,
    /// Kept only to stay subscribed: dropping these unregisters the listeners.
    _subscriptions: [Subscription; 21],
}

impl Shell {
    pub(crate) fn new(
        title: impl Into<SharedString>,
        place: Place,
        settings: Settings,
        launch: Launch,
        user: crate::packs::UserContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let Settings {
            quality,
            show_all_services,
            service_overrides,
            orthographic,
            axis_indicator,
            selection_occluded,
            light_guides,
            icon_pack,
            icon_pack_picked,
            unfocused_fps,
            font_scale,
            calibration,
            auto_recovery,
            recovery_minutes,
            script_font_size,
            viewport_font_size,
            large_targets,
            reduce_motion,
            docks,
            named_layouts,
            output_collapsed,
            output_timestamps,
            output_rich_text,
            output_display,
            asset_browser,
            optimize_graph_on_open,
            // The app-wide switch, applied once at launch (`main`): a window
            // opened later must not put back the value it was booted with.
            offline: _,
            mcp_server,
            increment_names,
            expand_on_select,
            insert_anchored,
            strip_on_publish,
            prepublish_skip,
            dragger,
            controls,
            argon_address: argon_address_setting,
            argon: argon_settings,
            discord_presence: discord_presence_enabled,
            discord_hide_names,
            studio_presence: studio_presence_enabled,
            team_presence: team_presence_settings,
            play_sandbox,
            play_copy_name,
            play_client,
            play_own_window,
            playtest_rate_hz,
            network_presets,
            anim_sheet_height,
            anim_names_width,
            device_custom,
            device_scaling,
            device_keyboard_layout,
            closed_documents,
            home_list: _,
            game,
        } = settings;
        crate::game_settings::set(game);
        // Before anything renders: every size token is read through these,
        // so a scale or target floor applied after the first frame would
        // flash.
        tokens::set_font_scale(font_scale);
        tokens::set_viewport_font_size(viewport_font_size);
        tokens::set_large_targets(large_targets);
        rbx_net::watch();
        if let Some(reduced) = reduce_motion {
            tokens::set_reduced_motion(reduced);
        }
        let Place {
            explorer,
            properties,
            selected,
            camera,
            viewer,
            dom,
            database,
            path,
            format,
            folder_colors,
            repaired,
        } = place;
        let items = explorer.items(show_all_services, &service_overrides);

        let selector = cx.new(|cx| {
            let row = IndexPath::new(quality_row(quality));
            SelectState::new(SearchableVec::new(quality_labels()), Some(row), window, cx)
        });
        let picked = cx.subscribe(&selector, |shell, _, event: &SelectEvent<_>, cx| {
            shell.pick_quality(event, cx);
        });

        // Tab lands on the Explorer's wrapper; this hands focus straight on
        // to the tree inside it, which is what activates the toolkit's
        // `Tree` key context and makes the arrow contract reachable at all.
        // The wrapper never keeps focus for more than an instant.
        let tree_focus_handle = cx.focus_handle();
        // An undo can remove the instance a field in Properties was open on,
        // and a key event is dispatched from the focused element up. With
        // that element gone nothing is on the path, so the window's shortcuts
        // (Ctrl+Y first of all) go dead until a click. Focus goes to the
        // nearest ancestor that survived, or the window itself.
        let root_focus = cx.focus_handle();
        let focus_lost = cx.on_focus_lost(window, |shell, window, cx| {
            // A Server & Clients tab not on show leaves the focus to the one
            // that is: it shares the window. One popped out into its own
            // window has that window's watch (`local_run::tabs`).
            if shell
                .play
                .live
                .local
                .peer
                .as_ref()
                .is_some_and(|p| !p.tab_shown || p.detached)
            {
                return;
            }
            let target = window
                .focus_lost_restore_target(cx)
                .unwrap_or_else(|| shell.root_focus.clone());
            window.focus(&target, cx);
        });
        let tree_focused = cx.on_focus_in(&tree_focus_handle, window, |shell, window, cx| {
            let tree = shell.tree.clone();
            tree.update(cx, |tree, cx| {
                tree.focus(window, cx);
                // The APG's "on focus" rule for a multi-select tree: with
                // nothing selected, focus goes to the first node, focus,
                // not selection, so arriving by Tab changes nothing the
                // Properties panel or the viewport show. Without it the
                // keys work but there is nothing to see them working on.
                if tree.focused_index().is_none() {
                    tree.set_focused_index(Some(0), cx);
                }
            });
        });

        let preselected = selected.and_then(|reference| explorer.item(reference));
        let tree = cx.new(|cx| {
            let mut tree = TreeState::new(cx).items(items);
            tree.set_selected_item(preselected.as_ref(), cx);
            tree
        });
        // The tree owns the click: it selects and notifies, and this is how
        // the selection travels back out of it (there is no selection event).
        let clicked = cx.observe(&tree, |shell, tree, cx| shell.sync_selection(&tree, cx));

        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(panels::filter_hint()));
        let filtered = cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });

        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(query_select::placeholder(false)));
        let searched = cx.subscribe(
            &search,
            |shell, input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    let query = input.read(cx).value().trim().to_owned();
                    shell.search_explorer(query, cx);
                }
                InputEvent::PressEnter { .. } => shell.select_query_matches(cx),
                _ => {}
            },
        );

        let wally_query =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("misc4-search-wally")));
        let wally_query_changed = cx.subscribe(&wally_query, |shell, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                shell.wally_query_changed(cx);
            }
        });

        let layout_name = cx
            .new(|cx| InputState::new(window, cx).placeholder(t!("misc4-layout-name-placeholder")));
        let layout_named = cx.subscribe_in(
            &layout_name,
            window,
            |shell, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    shell.save_layout_from_switcher(window, cx);
                }
            },
        );

        let layout_rename = cx.new(|cx| InputState::new(window, cx));
        let layout_renamed = cx.subscribe(&layout_rename, |shell, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                shell.commit_switcher_rename(cx);
            }
        });

        let rig_user =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("misc4-rig-user-placeholder")));
        let rig_user_entered = cx.subscribe(&rig_user, |shell, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                shell.confirm_rig_dialog(cx);
            }
        });

        let command_bar = CommandBar::new(window, cx);

        let initial_outline = outlined(&dom, &database, &Vec::from_iter(selected));
        let mut transform = Transform::default();
        transform.translate.increment = controls.move_increment;
        transform.rotate.increment = controls.rotate_increment;
        transform.pivot_snap = controls.pivot_snap;
        // With the Orthographic Camera beta the place camera decides, as in
        // Studio: a place saved looking orthographically opens that way.
        let orthographic = match crate::beta::enabled(crate::camera::ORTHOGRAPHIC_BETA_ID) {
            true => camera.is_some_and(|camera| camera.ortho.is_some()),
            false => orthographic,
        };
        let viewport = cx.new(|cx| {
            let opened = Opened {
                viewer,
                dom: dom.clone(),
            };
            let mut view = WorkspaceView::new(
                opened,
                camera,
                quality,
                orthographic,
                axis_indicator,
                selection_occluded,
                unfocused_fps,
                initial_outline,
                window,
                cx,
            );
            view.set_dragger(dragger);
            view.set_transform(transform);
            view.set_camera_feel(controls.camera);
            view.set_calibration(calibration);
            view
        });
        let camera_synced = cx.subscribe(&viewport, |shell, _, event: &PoseSynced, cx| {
            shell.sync_camera_pose(event.0, cx);
            shell.presence_pose(event.0);
        });
        // `subscribe_in` rather than `subscribe`: one viewport action (the
        // snap increment shortcut) moves the caret, and focus needs a window.
        let viewport_actions = cx.subscribe_in(
            &viewport,
            window,
            |shell, _, event: &ViewportAction, window, cx| {
                shell.handle_viewport_action(event, window, cx);
            },
        );
        let asset_warnings = cx.subscribe(&viewport, |shell, _, event: &AssetWarnings, cx| {
            // Offline, every uncached asset fails the same way: one line
            // says so instead of one per asset.
            let (offline, other): (Vec<_>, Vec<_>) =
                event.0.iter().partition(|w| rbx_net::is_offline_message(w));
            for warning in other {
                shell.output.push_warning(warning);
            }
            if !offline.is_empty() {
                shell.output.push_warning(&t!(
                    "misc4-assets-offline",
                    count = offline.len(),
                    reason = rbx_net::status().reason()
                ));
            }
            // Only the Output shows them. A place whose assets fail one
            // after the other as the camera moves through it rebuilt every
            // dock and bar for each; a running game's docks catch up by
            // themselves when the Output is behind another tab.
            let shown = shell.refresh_panels(&[layout::Panel::Output], cx);
            if !shown && shell.local_run_status().is_none() {
                cx.notify();
            }
        });
        // The UI editor's canvas is drawn on the viewport's render thread
        // but shown here, so a new frame of it is this entity's to repaint.
        let canvas_drawn = cx.subscribe(&viewport, |_, _, _: &CanvasUpdated, cx| cx.notify());

        // Built last of Shell::new's entities: its `Action` handlers close
        // over `cx.entity()`, so `Shell` must already be constructible,
        // valid as soon as `cx.new` starts building it.
        let menu_bar = crate::menu_bar::build(cx.entity(), user.script_templates.extras(), cx);
        if launch.settings_only {
            // Home has no editor for File or Edit to act on.
            crate::menu_bar::untarget(cx);
        }

        let (snap_fields, [translate_typed, rotate_typed, translate_stepped, rotate_stepped]) =
            SnapFields::new(transform, window, cx);

        let initial_targets = Targets::read(&dom, &database, &Vec::from_iter(selected));
        let ui = ui_editor::UiEditor::new(window, cx);
        let recovery = recovery::Recovery::new(auto_recovery, recovery_minutes, &path);
        let settings_only = launch.settings_only;
        if !settings_only {
            rbx_assets::beside::open(Some(&path));
        }
        let window_activated = cx.observe_window_activation(window, move |shell, window, cx| {
            let active = window.is_window_active();
            shell.discord_window_activation(active, cx);
            // The menu commands act on the editor in front: with two editor
            // windows, File › Close Place in either closes that one.
            if active && !settings_only && shell.fronts_its_window(cx) {
                crate::menu_bar::retarget(&cx.entity(), cx);
                shell.front_asset_place();
            }
        });
        let editor_closed = panel_window::close_with_editor(window, cx);
        // Every keystroke cancels a bare Alt tap, a bound one too: Alt+S runs
        // its action before any key listener sees the S, and without this
        // the Alt coming back up read as a tap and left the menu bar focused
        // behind the Settings window it had just opened.
        let alt_chorded = {
            let menu_bar = menu_bar.downgrade();
            cx.intercept_keystrokes(move |_, _, cx| {
                let _ = menu_bar.update(cx, |bar, _| bar.interrupt_alt_tap());
            })
        };

        let mut shell = Shell {
            menu_bar,
            title: title.into(),
            retitle: false,
            viewport,
            explorer: Rc::new(explorer),
            tree,
            show_all_services,
            service_overrides,
            quality_choice: quality,
            play_fullscreen: false,
            orthographic,
            fullbright: false,
            axis_indicator,
            selection_occluded,
            perf: None,
            show_screen_gui: true,
            light_guides,
            light_guides_sent: Vec::new(),
            icon_pack,
            icon_pack_picked: icon_pack_picked.unwrap_or(false),
            appearance: user.appearance,
            installed_icon_packs: user.icon_packs,
            theme_watch: crate::theme::Watch::new(user.theme.dir.clone()),
            pending_video: None,
            reimports: reimport::Reimports::default(),
            theme: user.theme,
            unfocused_fps,
            dragger,
            camera_feel: controls.camera,
            calibration,
            document_nav: roving::Roving::horizontal(),
            ribbon_tabs_nav: roving::Roving::horizontal(),
            ribbon_nav: roving::Roving::horizontal(),
            ribbon_scroll: Default::default(),
            properties_nav: roving::Roving::vertical(),
            viewport_nav: roving::Roving::vertical(),
            script_view_nav: roving::Roving::horizontal(),
            tab_order: roving::TabOrder::default(),
            part_views: HashMap::new(),
            reduce_motion,
            scrub: None,
            sequence: None,
            argon_diff: None,
            settings_window: None,
            settings_opening: false,
            templates_window: None,
            shortcuts_window: None,
            require_graph_window: None,
            controller_window: None,
            controller_pad: Default::default(),
            version_history: None,
            game_settings: None,
            data_stores: None,
            update_planning: None,
            ugc_validator: None,
            ugc_face: None,
            ugc_upload: None,
            app_export: None,
            ugc_fitting: None,
            history_installs: 0,
            theme_install: settings_window::ThemeInstall::Idle,
            tree_focus_handle,
            root_focus,
            typeahead: tree_keys::Typeahead::default(),
            explorer_edit: explorer_edit::ExplorerEdit::default(),
            increment_names,
            expand_on_select,
            insert_anchored,
            strip_on_publish,
            prepublish_skip,
            search,
            explorer_query: String::new(),
            query: query_select::QuerySearch::default(),
            filter,
            properties,
            edits: edit::Edits::default(),
            image_sizes: image_size::ImageSizes::default(),
            explorer_icons: explorer_icons::ExplorerIcons::default(),
            explorer_lag: explorer_lag::ExplorerLag::default(),
            snap_neighbours: drag::SnapNeighbours::default(),
            sound_preview: sound_preview::SoundPreview::default(),
            attribute_edits: attributes_panel::AttributeEdits::default(),
            selection: Selection::new(selected),
            range_anchor: None,
            clipboard: Vec::new(),
            clipboard_text: None,
            script_templates: user.script_templates,
            templates_stamp: 0,
            palette: palette::Palette::default(),
            hovered: Vec::new(),
            covered: HashSet::new(),
            scripts: ScriptEditor::default(),
            graphs: std::collections::HashMap::new(),
            debug: debugging::Debugging::default(),
            lsp: luau_lsp::Session::default(),
            tests: tests_dock::TestsDock::default(),
            bytecode: bytecode_dock::BytecodeDock::default(),
            toolbox: toolbox::ToolboxDock::default(),
            asset_manager: asset_manager::AssetManager::new(asset_browser),
            find_place: find_in_place::FindInPlace::default(),
            profiler: profiler_dock::ProfilerDock::default(),
            remote_inspector: Default::default(),
            leaks: leak_finder::LeakDock::default(),
            load_test: loadtest_dock::LoadTestDock::default(),
            properties_scroll: ScrollHandle::new(),
            style_edits: style_panel::StyleEdits::default(),
            input_edits: input_panel::InputEdits::default(),
            audit: Default::default(),
            prepublish: Default::default(),
            localization: Default::default(),
            layers: layers::LayerState::load(&path),
            loren: loren_panel::LorenState::default(),
            avatar: avatar_dock::AvatarDock::default(),
            style_scroll: ScrollHandle::new(),
            ui,
            anim: animation::Animation::new(cx).with_seams(anim_sheet_height, anim_names_width),
            modeling: modeling::Modeling::new(cx.focus_handle()),
            vfx: vfx::Vfx::new(cx),
            solid_toast: None,
            quality: selector,
            dom,
            history: History::new(DEFAULT_CAP),
            database,
            command_bar,
            command_run: command_run::CommandRun::default(),
            output: {
                let mut output = output::OutputLog::default();
                if let Some(warning) = &repaired {
                    output.push_warning(warning);
                }
                output
            },
            output_filter: output::OutputFilter::default(),
            output_show_timestamps: output_timestamps,
            output_rich_text,
            output_display,
            output_context: output::ContextFilter::default(),
            optimize_graph_on_open,
            mcp_enabled: mcp_server,
            permissions: permissions::open(),
            script_font_size,
            output_scroll: ScrollHandle::new(),
            viewport_scroll: ScrollHandle::new(),
            viewport_rows: Rc::default(),
            output_search: cx
                .new(|cx| InputState::new(window, cx).placeholder(t!("output-filter-placeholder"))),
            lang: crate::i18n::generation(),
            roblox: roblox_publish::RobloxPublish::new(cx),
            close_prompt: false,
            after_close: Default::default(),
            close_focus: cx.focus_handle(),
            rig_dialog: None,
            rig_focus: cx.focus_handle(),
            rig_user,
            rig_user_focus: false,
            layout_name,
            layout_switcher_open: false,
            layout_delete_armed: None,
            layout_renaming: None,
            layout_rename,
            window_handle: window.window_handle(),
            game: None,
            argon_ui: argon_dock::ArgonDock::new(&argon_address_setting, window, cx),
            wally_ui: wally_dock::WallyDock::new(cx),
            viewport_ui: viewport_dock::ViewportDock::new(),
            playtests: playtests::Playtests::new(playtest_rate_hz),
            argon_saved_address: argon_address_setting,
            argon: argon_sync::Sync::default(),
            sync: script_sync::Sync::default(),
            argon_settings,
            wally_query,
            wally: wally_sync::Search::default(),
            save_template: save_template::SaveTemplate::default(),
            path,
            format,
            folder_colors,
            transform,
            drag_followers: Vec::new(),
            drag_unfiled: None,
            snap_fields,
            align: AlignOptions::default(),
            align_open: false,
            sun: crate::sun::SunTool::default(),
            constraint_tool: constraint_tool::ConstraintTool::default(),
            drag_mates: Vec::new(),
            terrain: terrain::TerrainEditor::default(),
            terrain_fields: None,
            terrain_scroll: ScrollHandle::new(),
            ribbon_tab: ribbon::Tab::default(),
            document: Document::default(),
            documents: documents::OpenDocuments::restore(&closed_documents),
            open_menu: None,
            recovery,
            menu_nav: menu::MenuNav::new(cx),
            // A saved layout wins over the default, and is total over
            // whatever the file actually held (see `layout::Layout::restore`).
            layout: layout::Layout::restore(&docks),
            named_layouts,
            bars_ui: bars::BarsUi::default(),
            last_named_layout: None,
            custom_layout: None,
            last_part_insert: Vec::new(),
            dragging_panel: None,
            panel_windows: HashMap::new(),
            dialog_up: false,
            stowed_panel_windows: HashMap::new(),
            window_was_active: true,
            editor_window: None,
            torn_at: None,
            output_collapsed,
            mcp: None,
            mcp_jobs: mcp::Jobs::default(),
            discord: None,
            discord_hide_names,
            discord_started: 0,
            discord_idle: false,
            discord_idle_check: None,
            play: play::Play::new(
                play_sandbox,
                play_copy_name,
                play_client,
                play_own_window,
                network_presets,
            ),
            plugins: plugins::Plugins::default(),
            studio_presence: studio_presence::StudioPresence::new(studio_presence_enabled),
            team_presence: team_presence::TeamPresence::new(team_presence_settings, window, cx),
            native_tc: None,
            native_tc_watch: None,
            native_tc_offered: None,
            native_tc_status: None,
            device_sim: device_sim::DeviceSim::new(
                device_custom,
                device_scaling,
                device_keyboard_layout,
            ),
            roblox_login: None,
            credential_watch: Default::default(),
            settings_open_on: None,
            drag: None,
            _subscriptions: [
                tree_focused,
                focus_lost,
                picked,
                clicked,
                filtered,
                camera_synced,
                viewport_actions,
                asset_warnings,
                translate_typed,
                rotate_typed,
                translate_stepped,
                rotate_stepped,
                canvas_drawn,
                wally_query_changed,
                searched,
                rig_user_entered,
                layout_named,
                layout_renamed,
                window_activated,
                alt_chorded,
                editor_closed,
            ],
        };

        // Where the draggers go for whatever the place opened with selected.
        // `sync_selection` only runs on a selection *change*, so without this
        // an instance selected before the first frame would be outlined and
        // gizmoed but not draggable until it was selected again.
        shell.covered = initial_targets
            .iter()
            .map(|target| target.referent)
            .collect();
        shell
            .viewport
            .update(cx, |viewport, _| viewport.set_targets(initial_targets));
        shell.offer_snap_neighbours(cx);
        // Its light guides, for the same reason.
        shell.sync_light_guides(cx);
        shell.sync_layers(cx);
        // Any `ExplorerIconContent` images the place names.
        shell.refresh_explorer_icons(cx);
        // And the screen it sits in, for the UI editor's canvas.
        shell.ui_follow_selection();

        // Settings opened from Home: Account still reads the sign-in, but
        // nothing that acts on a place, or announces one, starts.
        let live = !launch.settings_only;
        if discord_presence_enabled && live && !launch.test_peer {
            shell.start_discord();
        }
        if launch.test_peer {
            return shell;
        }
        // Reads the stored Roblox sign-in, then starts the pulse if enabled.
        shell.restore_roblox_session(cx);
        shell.play_look_for_client(cx);
        if live {
            // Team presence: the mock feed, or the relay when turned on.
            shell.init_team_presence(cx);
            // Loads and starts the installed plugins (see `shell::plugins`).
            shell.plugins_start_soon(cx);
            // Settings › AI assistants › MCP server (see `shell::mcp`).
            shell.mcp_start(cx);
        }
        shell.start_credential_watch(cx);

        // `RBX_STUDIO_TOOL` (see `shell::toolbar`). Before the Command Bar
        // block below rather than after it: a script's reload rebuilds the
        // renderer, so setting the tool first is what makes a screenshot
        // taken afterwards prove the rebuild *kept* it (see
        // `rbx_viewer::view::View`) instead of only proving it was set last.
        shell.apply_debug_tool(cx);
        // `RBX_STUDIO_TERRAIN` (see `shell::terrain`), the same aid for the
        // Terrain Editor.
        shell.apply_debug_terrain(cx);
        // `RBX_STUDIO_LOCAL_RUN` (see `shell::local_run`): Play (local) or Run
        // at startup.
        shell.apply_debug_local_run(cx);

        // `--select` / `RBX_STUDIO_SELECT`: `main::load` already resolved a
        // single target into the initial `Place.selected` before the window
        // opened (too early for a comma list, it looks up one literal
        // target and finds nothing for one containing a comma), so this is
        // what actually applies a multi-instance selection, the only way to
        // put the outline/gizmo over more than one part, since nothing else
        // can send the viewport a `Shift`/`Ctrl`/`Cmd`-click on the editor's
        // behalf.
        //
        // What it could not resolve is held rather than reported here: a
        // target the `--run` block below is about to create is legitimately
        // missing at this point, so only that block's own second attempt
        // (or this one, when there is no script) says anything.
        let mut unresolved = Vec::new();
        if let Some(spec) = launch.select.as_deref() {
            unresolved = shell.apply_debug_select(spec, &launch, cx);
        }

        // `RBX_STUDIO_ALIGN` (see `shell::align`): applied right after
        // selection, so it aligns whatever the file itself or
        // `RBX_STUDIO_SELECT` just selected, a screenshot aid for the Align
        // tool, since nothing else can click its popover on the editor's
        // behalf.
        shell.apply_debug_align(cx);

        // `RBX_STUDIO_SYNC_START` (see `shell::script_sync`): starts Script
        // Sync on whatever was just selected, a screenshot aid since nothing
        // else can click the Explorer menu on the editor's behalf.
        shell.apply_debug_sync(cx);

        // `RBX_STUDIO_DRAG` (see `shell::drag::debug`): applied right after
        // selection, so it moves whatever the file itself or
        // `RBX_STUDIO_SELECT` just selected, a screenshot aid for a group
        // drag.
        shell.apply_debug_drag(cx);

        // `RBX_STUDIO_RESIZE` (same module): the same, for a Scale drag of
        // the selected part.
        shell.apply_debug_resize(cx);

        // `RBX_STUDIO_PERF=<density|triangles|textures|collision|draw>` (see
        // `shell::perf_view`): turns the Performance view on, a screenshot
        // aid, since its dropdown can't be clicked from outside.
        if let Ok(name) = std::env::var("RBX_STUDIO_PERF") {
            let metric = rbx_viewer::perf::Metric::ALL
                .into_iter()
                .chain(rbx_viewer::perf::Metric::BETA)
                .find(|metric| metric.label().to_lowercase().contains(&name.to_lowercase()));
            shell.set_perf_metric(metric, cx);
        }

        // `RBX_STUDIO_IMPORT=<file>` (see `shell::import3d`): the Import 3D
        // Model path for a screenshot, since a drop or file picker can't be
        // driven from outside.
        if let Ok(path) = std::env::var("RBX_STUDIO_IMPORT") {
            let kind = match std::env::var("RBX_STUDIO_IMPORT_KIND").as_deref() {
                Ok("mesh") => import3d::ImportKind::Mesh,
                _ => import3d::ImportKind::Model,
            };
            shell.import_as(vec![path.into()], kind, cx);
        }

        // `RBX_STUDIO_UGC=check|upload|fit` (`check:<file>` checks a source
        // file, `fit:<name>` fits the first instance of that name) opens the
        // avatar item window for a screenshot, as
        // `RBX_STUDIO_UGC_TYPE=<asset type label without spaces>` (Hat,
        // TShirt...) picks the type it is checked as. The Fitting Tool's own
        // knobs are in `ugc::fitting`.
        if let Ok(spec) = std::env::var("RBX_STUDIO_UGC") {
            let kind = std::env::var("RBX_STUDIO_UGC_TYPE").ok().and_then(|label| {
                rbx_ugc::AssetType::ALL
                    .iter()
                    .find(|t| {
                        let plain: String =
                            t.label().chars().filter(|c| c.is_alphanumeric()).collect();
                        plain.eq_ignore_ascii_case(&label)
                    })
                    .map(|&asset| ugc::ItemKind {
                        asset,
                        scale: rbx_ugc::BodyScale::Normal,
                    })
            });
            match spec.split_once(':') {
                Some(("check", file)) => {
                    let source = ugc::ItemSource::File(file.into());
                    shell.open_ugc_validator(Some(source), kind, cx);
                }
                Some(("fit", name)) => {
                    let source = crate::explorer::find_by_name(&shell.dom, name);
                    shell.open_ugc_fitting(source, kind.map(|k| k.asset), cx);
                }
                _ if spec == "fit" => shell.open_ugc_fitting(None, kind.map(|k| k.asset), cx),
                _ if spec == "upload" => shell.open_ugc_upload(None, None, cx),
                _ => shell.open_ugc_validator(None, kind, cx),
            }
        }

        // `RBX_STUDIO_APP_EXPORT=1` opens Export as App, for a screenshot.
        if std::env::var_os("RBX_STUDIO_APP_EXPORT").is_some() {
            shell.open_app_export(cx);
        }

        // `RBX_STUDIO_FACE=1` opens Face Preview on the selection, for a
        // screenshot.
        if std::env::var_os("RBX_STUDIO_FACE").is_some() {
            shell.open_face_preview(cx);
        }

        // `--run` / `RBX_STUDIO_RUN`: runs exactly the pipeline Enter would,
        // once, before the first frame, the way a scripted launch changes a
        // place without synthetic input.
        if let Some(source) = launch.run.as_deref() {
            shell.run_command(source, cx);
            launch.say(format!("--run: {}", shell.command_bar.feedback().label()));
            // Re-applied: too early above to name anything the script just
            // created. Trying it again here is what lets a screenshot show
            // that without a click nothing else can send.
            if let Some(spec) = launch.select.as_deref() {
                unresolved = shell.apply_debug_select(spec, &launch, cx);
            }
        }

        // Always on stderr, verbose or not: a `--select` that quietly does
        // nothing is exactly the failure a script driving this editor cannot
        // see for itself.
        for target in &unresolved {
            eprintln!("rbxstudio: --select: no instance matches {target:?}");
        }

        // A debugging aid for the Properties panel itself, documented in
        // `shell::edit`: applied last, so it edits whatever the two blocks
        // above selected.
        if let Ok(spec) = std::env::var(edit::EDIT_VARIABLE) {
            shell.apply_debug_edit(&spec, window, cx);
        }

        // `RBX_STUDIO_NETWORK` (see `shell::play::network`): a preset applied
        // and the Test ribbon shown, for a screenshot of the Network tile.
        if let Ok(spec) = std::env::var(play::network::NETWORK_VARIABLE) {
            shell.apply_debug_network(&spec, window, cx);
        }

        // `RBX_STUDIO_DEVICE` (see `shell::device_sim`): a device picked and
        // the Test ribbon shown, for a screenshot of the simulated screen.
        if let Ok(spec) = std::env::var(device_sim::DEVICE_VARIABLE) {
            shell.apply_debug_device(&spec, cx);
        }

        // Explorer delete/insert debug aids (see `shell::keys`): applied
        // last, so an insert can parent under whatever is already selected.
        shell.apply_debug_explorer_action(cx);

        // `RBX_STUDIO_GROUP` / `RBX_STUDIO_UNGROUP` (see `shell::group`):
        // applied right after, so a group can wrap whatever the blocks above
        // just selected or inserted.
        shell.apply_debug_group(cx);

        // `RBX_STUDIO_OPEN_SCRIPT` (see `shell::scripts`): after the Command
        // Bar block above, so a script that block just created can be opened.
        shell.apply_debug_open_script(window, cx);

        // `RBX_STUDIO_UNDO` (see `shell::history`): applied after every debug
        // mutation above, through the exact undo path a keypress would use,
        // a screenshot aid proving a just-applied mutation was reverted.
        shell.apply_debug_undo(cx);

        // `RBX_PLAY_EMBED_TEST` (see `shell::play`): embeds another program
        // over the 3D view, to check embedding without Roblox.
        #[cfg(windows)]
        shell.play_embed_test(window, cx);

        // `RBX_STUDIO_SETTINGS` (see `shell::settings_window`): opens Studio
        // Settings with the editor, for a capture.
        if std::env::var_os(settings_window::OPEN_VARIABLE).is_some() {
            shell.open_settings(cx);
        }
        // `RBX_STUDIO_TEMPLATES` (see `shell::templates_window`): the same,
        // for Script Templates.
        if std::env::var_os(templates_window::OPEN_VARIABLE).is_some() {
            shell.open_script_templates(cx);
        }
        // `RBX_STUDIO_SHORTCUTS` (see `shell::shortcuts_window`): the same,
        // for Customize Shortcuts.
        if std::env::var_os(shortcuts_window::OPEN_VARIABLE).is_some() {
            shell.open_shortcuts(cx);
        }
        // `RBX_STUDIO_REQUIRE_GRAPH` (see `shell::require_graph`): the same,
        // for the Require Graph, with its beta on.
        if std::env::var_os(require_graph::OPEN_VARIABLE).is_some() {
            shell.open_require_graph(cx);
        }
        // `RBX_STUDIO_CONTROLLER_EMULATOR`: the same, for the Controller
        // Emulator.
        if std::env::var_os(controller_emulator::OPEN_VARIABLE).is_some() {
            shell.open_controller_emulator(cx);
        }

        // `RBX_STUDIO_STYLE_EDITOR` (see `shell::style_panel`): after the
        // selection blocks above, so the edit it may carry lands on whatever
        // `StyleRule` they selected.
        shell.apply_debug_style_editor(cx);
        shell.apply_debug_input_actions(cx);
        shell.apply_debug_security_audit(cx);
        shell.apply_debug_prepublish(cx);
        shell.apply_debug_pseudo_locale(cx);
        if std::env::var_os(playtests::DEBUG_VARIABLE).is_some() {
            shell.set_panel_open(layout::Panel::Playtests, true, cx);
        }
        shell.apply_debug_tests(cx);
        shell.apply_debug_bytecode(cx);
        shell.apply_debug_layers(cx);
        shell.apply_debug_loren(cx);
        shell.apply_debug_avatar_settings(cx);

        // `RBX_STUDIO_UI_EDITOR` (see `shell::ui_editor`): after the selection
        // blocks, so the screen they selected into is the one on the canvas.
        // `set_document` inside it is what starts the 3D view following the
        // canvas's screen, see its own doc comment for why that no longer
        // happens unconditionally at startup.
        shell.apply_debug_ui_editor(cx);
        shell.apply_debug_figma(cx);
        // `RBX_STUDIO_FRAME_SHEET` (see `shell::ui_editor::frame_sheet`):
        // after the canvas is up, on the `ViewportFrame` selected above.
        shell.apply_debug_frame_sheet(window, cx);
        // `RBX_STUDIO_ANIMATION` (see `shell::animation::debug`): after the
        // selection blocks, so the rig they selected is the one it binds.
        shell.apply_debug_animation(cx);

        // `RBX_STUDIO_ARGON_CONNECT` (see `shell::argon_sync`): Connect is a
        // click, and nothing else can send one to the window on the
        // editor's behalf, the same reason every other debug var here
        // exists.
        shell.apply_argon_auto_connect(window, cx);

        // `RBX_STUDIO_ARGON_DIFF` (see `shell::argon_sync`): after Connect
        // above, so a real connection can still send a genuine batch, but
        // this seeds its own synthetic one either way, the only
        // deterministic way to screenshot the Diff window.
        shell.apply_debug_argon_diff(cx);

        // `RBX_STUDIO_WALLY_INSTALL` (see `shell::wally_sync`): a result
        // row is a dynamically-populated click target, the same reason
        // `RBX_STUDIO_ARGON_CONNECT` above exists.
        shell.apply_debug_wally_install(cx);

        // `RBX_STUDIO_MENU` (see `menu_bar::MenuBar::apply_debug_entry`):
        // the only way to put the keyboard in the menu bar without a
        // keystroke, and so the only way to screenshot it there.
        let menu_bar = shell.menu_bar.clone();
        menu_bar.update(cx, |bar, cx| bar.apply_debug_entry(window, cx));

        // `RBX_STUDIO_SAVE_AS` (see `shell::save`): applied last of all, so a
        // script can prove Ctrl+S round-trips whatever every block above just
        // mutated.
        shell.apply_debug_save(cx);
        shell.apply_debug_roblox(cx);
        if let Some(page) = launch.configure {
            shell.configure_game(page, cx);
        }

        // Home's Settings host and a repro's temporary copy have no place
        // worth recovering or merging.
        let scratch = launch.settings_only || launch.repro.is_some() || launch.replay.is_some();
        if !scratch {
            shell.offer_merge_sidecar(cx);
        }
        shell.watch_theme(cx);
        if !scratch {
            shell.watch_recovery(cx);
        }
        if let Some(repro) = launch.repro {
            shell.playtests_open_repro(repro, cx);
        }
        if let Some(replay) = launch.replay {
            shell.local_run_open_recording(replay, cx);
        }
        shell.watch_script_templates(cx);

        shell
    }

    /// The selection's anchor, see `shell::selection::Selection`'s own doc
    /// comment, for whatever still only understands one instance at a time
    /// (the Properties panel, a typed Command Bar `select`).
    pub(crate) fn selected(&self) -> Option<Ref> {
        self.selection.get()
    }

    /// Every selected instance, anchor first, what the Explorer highlights
    /// and the viewport outlines.
    pub(super) fn selected_all(&self) -> &[Ref] {
        self.selection.all()
    }

    /// Mirrors the render thread's latest free-camera pose into
    /// `Workspace.CurrentCamera.CFrame` (see `crate::camera::write_pose`) so
    /// Ctrl+S picks it up and a selected Camera's CFrame row stays live,
    /// subscribed to `WorkspaceView`'s throttled (≤5/s) `PoseSynced` event,
    /// never through [`Shell::push_history`]: flying the camera is not an
    /// edit, and a mouse-look frame landing on the undo stack every time this
    /// fires would blow its whole cap on nothing else. Nothing here may cost
    /// more than a re-render: this runs on the UI thread five times a second
    /// for as long as the camera moves, and every millisecond it takes is one
    /// the viewport's own frames wait behind (the Properties panel reads
    /// `self.dom` directly for that reason, no copy of the tree is kept). An
    /// open row editor is unaffected by the `cx.notify()` (see
    /// `shell::edit::edit_row`, which reuses its widget regardless of what a
    /// render recomputes), so a keystroke in Properties never gets clobbered
    /// by a pose update landing mid-edit.
    fn sync_camera_pose(&mut self, pose: rbx_viewer::Pose, cx: &mut Context<Self>) {
        crate::camera::write_pose(&mut self.dom, pose);
        if self.orthographic && crate::beta::enabled(crate::camera::ORTHOGRAPHIC_BETA_ID) {
            let aspect = self.viewport.read(cx).aspect();
            crate::camera::write_ortho_size(&mut self.dom, pose.ortho_scale, aspect);
        }
        // Not a `reflect_changes`, so the Properties cache is told here,
        // only when a camera is among the selection, or a flight would
        // rebuild a large selection's rows five times a second for nothing.
        let camera_shown = self.selected_all().iter().any(|&reference| {
            self.dom
                .get(reference)
                .is_some_and(|instance| instance.class() == "Camera")
        });
        // Nor is the shell notified otherwise: the viewport repaints itself,
        // and a notified shell would rebuild every dock with each frame of
        // an orbit (see `shell::part_view`) when nothing in one has moved.
        if camera_shown {
            self.properties.dom_changed(&[]);
            cx.notify();
        }
    }

    /// Reads the tree's selected row back into DOM terms. Called whenever the
    /// tree redraws, so it must stay quiet when nothing actually changed,
    /// including a redraw that leaves the anchor exactly where it was (a
    /// Command Bar script's own rebuild re-asserting the same row, say),
    /// which must not collapse a `Shift`/`Ctrl`/`Cmd`-click multi-selection
    /// down to just that one instance: nothing about the tree changing back
    /// to what it already showed means the user picked something else.
    fn sync_selection(&mut self, tree: &Entity<TreeState>, cx: &mut Context<Self>) {
        let selected = Selection::of_item(tree.read(cx).selected_item());
        if selected == self.selection.get() {
            return;
        }
        // A search, or a parent collapsed from its chevron, can leave the
        // selected instance without a row; the tree then has nothing
        // selected, which is the view's doing and not a deselect, a
        // multi-selection survives it whole. One that no longer exists (a
        // script destroyed it) is still let go.
        let hidden = selected.is_none()
            && self.selected().is_some_and(|reference| {
                self.dom.get(reference).is_some() && !has_row(tree.read(cx), reference)
            });
        if hidden {
            return;
        }
        self.range_anchor = selected;
        if self.selection.set(selected) {
            self.selection_changed(cx);
        }
    }

    /// Everything that has to stay in step with `self.selection` after it
    /// changes, whichever of `sync_selection`/`Shell::select`/
    /// `Shell::deselect`/`Shell::extend_selection` changed it: any open
    /// Properties editor belonged to the old selection, and the viewport's
    /// outline and draggers have to move to the new one.
    fn selection_changed(&mut self, cx: &mut Context<Self>) {
        self.plugins_selection_changed(cx);
        self.edits.clear();
        self.attribute_edits.clear();
        self.sync_viewport_pick(cx);
        self.sync_viewport_selection(cx);
        // A click on the very part the cursor was already hovering would
        // otherwise leave its hover box drawn right under the new selection
        // outline until the cursor happens to move again, `hover_in_viewport`
        // suppresses a hover on an already-selected referent, but only
        // resolves on the next mouse move, so the same suppression has to
        // apply here too, immediately.
        let stale_hover = self
            .hovered
            .iter()
            .any(|entry| entry.parts().iter().all(|part| self.covered.contains(part)));
        if stale_hover {
            self.viewport
                .update(cx, |viewport, _| viewport.set_hover(Vec::new()));
            self.hovered.clear();
        }
        // Whatever just stopped being selected becomes one of the neighbours
        // a drag can settle against, and whatever just started stops being
        // one.
        self.forget_snap_neighbours();
        self.ui_follow_selection();
        cx.notify();
    }

    /// Applies a pick from the dropdown. The labels are Roblox's own enum
    /// spelling, so the mode comes back out of them through the very parser the
    /// command line uses.
    fn pick_quality(&mut self, event: &SelectEvent<QualityOptions>, cx: &mut Context<Self>) {
        let SelectEvent::Confirm(picked) = event;
        let Some(mode) = picked
            .as_ref()
            .and_then(|label| label.parse::<QualityLevel>().ok())
        else {
            return;
        };

        self.set_quality(mode, cx);
    }

    /// A game's Fullscreen setting, while Play (local) plays in this
    /// window: the window goes fullscreen and shows the game alone; it
    /// comes back as it was once the game stops or the setting goes off.
    /// Whether the game fills the window.
    fn sync_play_fullscreen(&mut self, window: &mut Window) -> bool {
        let want = crate::game_settings::get().fullscreen && self.local_run_plays_here();
        if want != self.play_fullscreen {
            self.play_fullscreen = want;
            if window.is_fullscreen() != want {
                window.toggle_fullscreen();
            }
        }
        want
    }

    /// Switches the graphics quality mode. The dock's dropdown catches up
    /// on its next render (see `viewport_dock::rows`), since moving its
    /// selection needs that window.
    fn set_quality(&mut self, mode: QualityLevel, cx: &mut Context<Self>) {
        if mode == self.quality_choice {
            return;
        }
        // A place built from here on (a reopen, a plugin widget) starts
        // there too, not only the viewport already open.
        rbx_viewer::prefer_level(mode);
        self.viewport
            .update(cx, |viewport, cx| viewport.set_quality(mode, cx));
        self.quality_choice = mode;
        self.save_settings();
        cx.notify();
    }

    pub(super) fn calibration(&self) -> rbx_viewer::Calibration {
        self.calibration
    }

    /// Recalibrates the renderer's tuned constants, from Studio Settings ›
    /// Viewport › Advanced.
    pub(super) fn set_calibration(
        &mut self,
        calibration: rbx_viewer::Calibration,
        cx: &mut Context<Self>,
    ) {
        if calibration == self.calibration {
            return;
        }
        self.calibration = calibration;
        self.viewport
            .update(cx, |viewport, _| viewport.set_calibration(calibration));
        self.save_settings();
        cx.notify();
    }

    /// How the free camera turns, flies and eases.
    fn set_camera_feel(&mut self, feel: rbx_viewer::CameraFeel, cx: &mut Context<Self>) {
        if feel == self.camera_feel {
            return;
        }
        self.camera_feel = feel;
        self.viewport
            .update(cx, |viewport, _| viewport.set_camera_feel(feel));
        self.save_settings();
        cx.notify();
    }

    /// Whether the Explorer lists every root, for the dock's Explorer menu
    /// item (see `shell::dock`) to render its checked state.
    pub(super) fn show_all_services(&self) -> bool {
        self.show_all_services
    }

    /// Swaps the tree's rows for the other visibility set. The `TreeState`
    /// keeps its own copy, so the toggle has to push the new list into it
    /// rather than only flipping the flag this render reads.
    fn set_show_all_services(&mut self, show_all: bool, cx: &mut Context<Self>) {
        if show_all == self.show_all_services {
            return;
        }

        self.show_all_services = show_all;
        self.refresh_root_rows(cx);
    }

    /// Filters the Explorer by what its search field holds, as it is typed.
    fn search_explorer(&mut self, query: String, cx: &mut Context<Self>) {
        if query != self.explorer_query {
            self.explorer_query = query;
            self.push_root_rows(cx);
        }
    }

    /// Escape in the Explorer's search field: empties a typed search, as the
    /// Settings window's does, and leaves the field focused. Returns false,
    /// so the key goes on to the window, when there is nothing to clear or
    /// a menu is open and should be the one to close.
    pub(super) fn clear_explorer_search(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.explorer_query.is_empty() || self.open_menu.is_some() {
            return false;
        }
        // `set_value` emits no change event, so the rows are pushed here.
        self.search
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.search_explorer(String::new(), cx);
        true
    }

    /// Lists or hides one service in the Explorer's default view, from
    /// Studio Settings' Default services grid.
    pub(super) fn toggle_default_service(&mut self, class: &str, cx: &mut Context<Self>) {
        let overrides = std::mem::take(&mut self.service_overrides);
        self.service_overrides = crate::explorer::toggled(overrides, class);
        self.refresh_root_rows(cx);
    }

    pub(super) fn service_overrides(&self) -> &crate::explorer::ServiceOverrides {
        &self.service_overrides
    }

    /// Back to Studio's own default services.
    pub(super) fn reset_service_overrides(&mut self, cx: &mut Context<Self>) {
        if !self.service_overrides.is_empty() {
            self.service_overrides.clear();
            self.refresh_root_rows(cx);
        }
    }

    /// Pushes the root rows the visibility settings now call for into the
    /// tree, and saves the settings that chose them.
    fn refresh_root_rows(&mut self, cx: &mut Context<Self>) {
        self.push_root_rows(cx);
        self.save_settings();
    }

    /// Pushes the root rows the visibility settings and the search now call
    /// for into the tree.
    fn push_root_rows(&mut self, cx: &mut Context<Self>) {
        self.refresh_query();
        let items = self.explorer_items();
        // Replacing the rows drops the tree's selection; putting it back
        // before this shell's own update ends keeps the observer from ever
        // seeing the gap. A selected root the default set hides is genuinely
        // gone, and stays deselected.
        self.tree.update(cx, |tree, cx| tree.set_items(items, cx));
        self.point_tree_at(self.selected(), cx);
        cx.notify();
    }

    /// Suppresses or restores motion, and remembers the choice.
    ///
    /// An explicit answer replaces the desktop's, which is the point: the
    /// OS setting is a sensible default, not a verdict, and somebody who
    /// wants this editor calm on a machine that animates everything else
    /// needs somewhere to say so.
    pub(crate) fn toggle_reduce_motion(&mut self, cx: &mut Context<Self>) {
        self.set_reduce_motion(Some(!tokens::reduced_motion()), cx);
    }

    /// Suppresses or restores motion, `None` hands the choice back to the
    /// desktop, and remembers it.
    fn set_reduce_motion(&mut self, choice: Option<bool>, cx: &mut Context<Self>) {
        let reduced = choice.unwrap_or_else(crate::scale::detect_reduced_motion);
        self.reduce_motion = choice;
        tokens::set_reduced_motion(reduced);
        cx.set_reduce_motion(reduced);
        self.save_settings();
        cx.notify();
    }

    /// Raises every pointer target from WCAG 2.5.8's 24px floor to 2.5.5's
    /// 44px one, or lowers it back.
    pub(crate) fn toggle_large_targets(&mut self, cx: &mut Context<Self>) {
        tokens::set_large_targets(!tokens::large_targets());
        self.save_settings();
        cx.notify();
    }

    pub(super) fn named_layouts(&self) -> &[crate::settings::NamedLayout] {
        &self.named_layouts
    }

    /// The saved layout the docks are arranged as, if any. Matched after a
    /// restore rather than as saved: a layout that leaves panels out (a
    /// hand-edited one, or one saved before a panel existed) gets them back
    /// on their own edges when applied, and is still the layout in use.
    pub(super) fn active_named_layout(&self) -> Option<&str> {
        let current = self.layout.saved();
        let matching: Vec<&str> = self
            .named_layouts
            .iter()
            .filter(|named| layout::Layout::restore(&named.layout).saved() == current)
            .map(|named| named.name.as_str())
            .collect();
        layout::active_layout(&matching, self.last_named_layout.as_deref())
    }

    /// Saves the current dock arrangement as `name`, replacing a layout
    /// already saved under it. A blank name saves nothing.
    pub(super) fn save_named_layout(&mut self, name: &str, cx: &mut Context<Self>) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let layout = self.layout.saved();
        match self
            .named_layouts
            .iter_mut()
            .find(|named| named.name == name)
        {
            Some(named) => named.layout = layout,
            None => self.named_layouts.push(crate::settings::NamedLayout {
                name: name.to_owned(),
                layout,
            }),
        }
        self.last_named_layout = Some(name.to_owned());
        self.save_settings();
        cx.notify();
    }

    /// Arranges the docks as `name` was saved. Restored through the same
    /// `Layout::restore` a launch uses, so a panel the saved layout does not
    /// mention lands on its own edge, and a floating one gets its window
    /// from `sync_panel_windows` on the next render.
    pub(super) fn apply_named_layout(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(restored) = self
            .named_layouts
            .iter()
            .find(|named| named.name == name)
            .map(|named| layout::Layout::restore(&named.layout))
        else {
            return;
        };
        self.keep_custom_layout();
        self.layout = restored;
        self.last_named_layout = Some(name.to_owned());
        self.seat_plugin_docks();
        self.save_settings();
        cx.notify();
    }

    /// Remembers the docks before a switch when no saved layout holds them
    /// (and they aren't the default either), see `custom_layout`.
    fn keep_custom_layout(&mut self) {
        if self.active_named_layout().is_none()
            && self.layout.saved() != layout::Layout::default().saved()
        {
            self.custom_layout = Some(self.layout.saved());
        }
    }

    /// The kept unsaved arrangement, when the docks aren't in it now.
    pub(super) fn custom_layout_to_restore(&self) -> bool {
        self.custom_layout
            .as_ref()
            .is_some_and(|kept| layout::Layout::restore(kept).saved() != self.layout.saved())
    }

    /// Puts back the unsaved arrangement `keep_custom_layout` remembered,
    /// keeping the one it replaces if that is unsaved too.
    pub(super) fn restore_custom_layout(&mut self, cx: &mut Context<Self>) {
        let Some(kept) = self.custom_layout.take() else {
            return;
        };
        self.keep_custom_layout();
        self.layout = layout::Layout::restore(&kept);
        self.last_named_layout = None;
        self.seat_plugin_docks();
        self.save_settings();
        cx.notify();
    }

    /// Renames a saved layout. A blank name, or one another layout already
    /// has, leaves it as it was.
    pub(super) fn rename_named_layout(&mut self, from: &str, to: &str, cx: &mut Context<Self>) {
        let to = to.trim();
        if to.is_empty() || to == from || self.named_layouts.iter().any(|named| named.name == to) {
            return;
        }
        let Some(named) = self
            .named_layouts
            .iter_mut()
            .find(|named| named.name == from)
        else {
            return;
        };
        named.name = to.to_owned();
        if self.last_named_layout.as_deref() == Some(from) {
            self.last_named_layout = Some(to.to_owned());
        }
        self.save_settings();
        cx.notify();
    }

    /// A saved layout's delete button: the first press asks ("Delete?"),
    /// the second deletes, so a stray click loses nothing.
    pub(super) fn press_layout_delete(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.layout_delete_armed.as_deref() == Some(name) {
            self.layout_delete_armed = None;
            self.delete_named_layout(name, cx);
        } else {
            self.layout_delete_armed = Some(name.to_owned());
            cx.notify();
        }
    }

    pub(super) fn layout_delete_armed(&self, name: &str) -> bool {
        self.layout_delete_armed.as_deref() == Some(name)
    }

    pub(super) fn disarm_layout_delete(&mut self) {
        self.layout_delete_armed = None;
    }

    pub(super) fn delete_named_layout(&mut self, name: &str, cx: &mut Context<Self>) {
        let before = self.named_layouts.len();
        self.named_layouts.retain(|named| named.name != name);
        if self.named_layouts.len() != before {
            self.save_settings();
            cx.notify();
        }
    }

    /// Puts the docks back where they started.
    ///
    /// The companion every persisted layout needs: a dock dragged to a few
    /// pixels wide is saved that way, and without this the only way back is
    /// to find and delete the settings file.
    pub(crate) fn reset_layout(&mut self, cx: &mut Context<Self>) {
        self.keep_custom_layout();
        // The toolbars are the user's own work, not an arrangement: they
        // stay, wherever they were.
        let toolbars = std::mem::take(&mut self.layout.bars_mut().toolbars);
        self.layout = layout::Layout::default();
        self.layout.bars_mut().toolbars = toolbars;
        self.seat_plugin_docks();
        self.output_collapsed = false;
        self.save_settings();
        cx.notify();
    }

    /// Window › Command Bar and the Script tab's Command: shows or hides the
    /// strip under the docks.
    pub(crate) fn toggle_command_bar(&mut self, cx: &mut Context<Self>) {
        let hidden = self.layout.command_bar_hidden();
        self.layout.set_command_bar_hidden(!hidden);
        self.save_settings();
        cx.notify();
    }

    /// Docks one panel on one edge, from a drop, or from the dock menu's
    /// "Move to" entry.
    ///
    /// Both go through here rather than each transforming the layout
    /// themselves, so the two can never disagree about what a move means.
    /// The menu is not decoration: the accessibility guidance this project
    /// follows treats drag-only rearrangement as a failure, so the drag is
    /// the fast path and the menu is the one that has to exist.
    pub(super) fn land_panel(
        &mut self,
        panel: layout::Panel,
        landing: layout::Landing,
        cx: &mut Context<Self>,
    ) {
        self.dragging_panel = None;
        self.layout.apply(panel, landing);
        self.save_settings();
        cx.notify();
    }

    /// Shuts one panel, from its tab's own cross or its dock menu.
    pub(super) fn close_panel(&mut self, panel: layout::Panel, cx: &mut Context<Self>) {
        if let layout::Panel::Plugin(dock) = panel {
            return self.close_plugin_dock(dock, cx);
        }
        // Shut beside a document that sets it aside: it goes back to that,
        // and is still where it was in the others.
        if self.ui_rehide(panel) {
            cx.notify();
            return;
        }
        self.layout.close(panel);
        self.save_settings();
        cx.notify();
    }

    /// Opens (or brings forward) or shuts one, from the Window menu or a
    /// ribbon tile, the only two ways back, which is why both exist.
    pub(crate) fn set_panel_open(
        &mut self,
        panel: layout::Panel,
        open: bool,
        cx: &mut Context<Self>,
    ) {
        if let layout::Panel::Plugin(dock) = panel {
            return match open {
                true => self.open_plugin_dock(dock, cx),
                false => self.close_plugin_dock(dock, cx),
            };
        }
        // Asked for by name, so the canvas stops setting it aside.
        if !open {
            return self.close_panel(panel, cx);
        }
        self.ui_unhide(panel);
        self.layout.open(panel);
        self.save_settings();
        cx.notify();
    }

    /// Whether a panel is on screen, what a Window menu toggle and a ribbon
    /// tile read, so one hidden behind another tab is brought forward by
    /// them rather than shut.
    pub(crate) fn is_panel_showing(&self, panel: layout::Panel) -> bool {
        self.layout.is_showing(panel) && !self.hidden_panels().contains(&panel)
    }

    /// Shows one of a dock's tabs, from a click on it.
    pub(super) fn activate_panel(&mut self, panel: layout::Panel, cx: &mut Context<Self>) {
        self.layout.activate(panel);
        self.save_settings();
        cx.notify();
    }

    /// Tears one panel out into a window of its own, from a tab dragged
    /// past the window's edge, or from the dock menu's "Float".
    pub(super) fn float_panel(&mut self, panel: layout::Panel, cx: &mut Context<Self>) {
        self.layout.float(panel);
        self.save_settings();
        cx.notify();
    }

    /// Applies a new UI scale and persists it.
    ///
    /// Every size token is read through `tokens::font_scale`, so this one
    /// call re-lays-out the whole window, which is the point: WCAG 1.4.4
    /// asks for text at 200% *without loss of content or functionality*,
    /// and text that grew while its row didn't would lose exactly that.
    pub(super) fn set_font_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        if !tokens::set_font_scale(scale) {
            return;
        }
        // The docks are sized in state, not in tokens, so they have to be
        // re-derived or a 2x scale leaves a 300px dock holding 600px rows.
        self.layout.reset_sizes();
        self.save_settings();
        cx.notify();
    }

    pub(super) fn script_font_size(&self) -> f32 {
        self.script_font_size
    }

    /// Sets the Script Editor's text size, clamped to what the setting
    /// accepts, from Studio Settings' Script Font Size field.
    pub(super) fn set_script_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        let size = crate::settings::clamp_script_font_size(size);
        if size == self.script_font_size {
            return;
        }
        self.script_font_size = size;
        self.save_settings();
        cx.notify();
    }

    /// Sets the 3D view's own text size, clamped, from Studio Settings'
    /// Viewport Font Size field. Kept in `tokens` like the UI scale, because
    /// the overlays that read it are free functions with no `Shell` to ask.
    pub(super) fn set_viewport_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        if !tokens::set_viewport_font_size(crate::settings::clamp_viewport_font_size(size)) {
            return;
        }
        self.save_settings();
        // The shell's own notify below already re-renders the view (uncached,
        // in this same window); telling it directly keeps that true if it is
        // ever cached.
        self.viewport.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    /// Flips the viewport's main camera between perspective and orthographic
    /// projection, see `WorkspaceView::set_orthographic`.
    fn set_orthographic(&mut self, orthographic: bool, cx: &mut Context<Self>) {
        if orthographic == self.orthographic {
            return;
        }

        self.orthographic = orthographic;
        self.viewport.update(cx, |viewport, cx| {
            viewport.set_orthographic(orthographic, cx)
        });
        self.save_settings();
        cx.notify();
    }

    /// Turns the viewport's Fullbright view on or off, see
    /// `WorkspaceView::set_fullbright`.
    fn set_fullbright(&mut self, fullbright: bool, cx: &mut Context<Self>) {
        if fullbright == self.fullbright {
            return;
        }
        self.fullbright = fullbright;
        self.viewport
            .update(cx, |viewport, cx| viewport.set_fullbright(fullbright, cx));
        cx.notify();
    }

    /// Shows or hides the top-right orientation indicator, see
    /// `WorkspaceView::set_axis_indicator`.
    fn set_axis_indicator(&mut self, shown: bool, cx: &mut Context<Self>) {
        if shown == self.axis_indicator {
            return;
        }

        self.axis_indicator = shown;
        self.viewport
            .update(cx, |viewport, cx| viewport.set_axis_indicator(shown, cx));
        self.save_settings();
        cx.notify();
    }

    /// Shows or hides the `ScreenGui` overlay over the 3D view.
    fn set_screen_gui_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if shown == self.show_screen_gui {
            return;
        }

        self.show_screen_gui = shown;
        self.viewport
            .update(cx, |viewport, cx| viewport.set_screen_gui_shown(shown, cx));
        cx.notify();
    }

    /// Switches the selection outline between drawing through everything
    /// (off, the default) and being depth-tested against the scene, see
    /// `WorkspaceView::set_selection_occluded`.
    fn set_selection_occluded(&mut self, occluded: bool, cx: &mut Context<Self>) {
        if occluded == self.selection_occluded {
            return;
        }

        self.selection_occluded = occluded;
        self.viewport.update(cx, |viewport, cx| {
            viewport.set_selection_occluded(occluded, cx)
        });
        self.save_settings();
        cx.notify();
    }

    /// Which icon pack the Explorer draws, for the dock's Explorer menu item
    /// (see `shell::dock`) to render its checked state.
    pub(super) fn icon_pack(&self) -> IconPack {
        self.icon_pack
    }

    /// Re-resolves every Explorer row's icon for `pack` in place, the tree's
    /// rows and their expansion state are untouched, only which sprite each
    /// one points at changes (see `Explorer::set_icon_pack`).
    fn set_icon_pack(&mut self, pack: IconPack, cx: &mut Context<Self>) {
        self.icon_pack_picked = true;
        if pack == self.icon_pack {
            self.save_settings();
            return;
        }

        self.icon_pack = pack;
        self.explorer = Rc::new(
            self.explorer
                .set_icon_pack(pack, &self.folder_colors, &self.path),
        );
        cx.notify();
        self.save_settings();
    }

    /// The installed icon pack in use, if any, and every installed pack's
    /// name, for the Explorer menu (see `shell::workspace`).
    pub(super) fn installed_icon_packs(&self) -> (&[String], Option<&str>) {
        (
            &self.installed_icon_packs,
            self.appearance.icon_pack.as_deref(),
        )
    }

    /// Switches the user's icon pack over the kit (`None` for the kit alone)
    /// and re-resolves every Explorer row's icon. A pack that no longer
    /// loads, deleted since startup, say, is reported in the Output dock
    /// and changes nothing, rather than silently reverting to the kit.
    fn set_user_icon_pack(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        let overlay = match &name {
            Some(name) => match crate::packs::IconOverlay::load(name) {
                Some(overlay) => Some(overlay),
                None => {
                    self.output.push_warning(&t!(
                        "misc4-icon-pack-load-failed",
                        name = format!("{name:?}")
                    ));
                    cx.notify();
                    return;
                }
            },
            None => None,
        };
        crate::class_icons::set_user_pack(crate::packs::layered(self.theme.icons.clone(), overlay));
        self.appearance.icon_pack = name;
        if let Err(err) = self.appearance.save_icon_pack() {
            self.output
                .push_warning(&t!("misc4-icon-pack-save-failed", error = err));
        }
        self.explorer = Rc::new(self.explorer.set_icon_pack(
            self.icon_pack,
            &self.folder_colors,
            &self.path,
        ));
        cx.notify();
    }

    /// Switches the unfocused frame rate preset, see
    /// `WorkspaceView::set_unfocused_fps`.
    fn set_unfocused_fps(&mut self, unfocused_fps: UnfocusedFps, cx: &mut Context<Self>) {
        if unfocused_fps == self.unfocused_fps {
            return;
        }

        self.unfocused_fps = unfocused_fps;
        self.viewport
            .update(cx, |viewport, _| viewport.set_unfocused_fps(unfocused_fps));
        self.save_settings();
        cx.notify();
    }

    /// Writes the current quality pick, Explorer visibility, projection mode,
    /// orientation indicator toggle, icon pack, and unfocused frame rate
    /// preset to disk. Also saves the current dock layout. A settings file
    /// is tiny, so this runs synchronously on every change rather than
    /// debouncing; a write failure (e.g. no writable config directory) is
    /// not fatal: it lands in Output as a warning rather than interrupting
    /// the editor.
    fn save_settings(&mut self) {
        let settings = Settings {
            quality: self.quality_choice,
            show_all_services: self.show_all_services,
            service_overrides: self.service_overrides.clone(),
            orthographic: self.orthographic,
            axis_indicator: self.axis_indicator,
            selection_occluded: self.selection_occluded,
            light_guides: self.light_guides,
            icon_pack: self.icon_pack,
            icon_pack_picked: Some(self.icon_pack_picked),
            unfocused_fps: self.unfocused_fps,
            font_scale: tokens::font_scale(),
            calibration: self.calibration,
            auto_recovery: self.recovery.enabled(),
            recovery_minutes: self.recovery.minutes(),
            script_font_size: self.script_font_size,
            viewport_font_size: tokens::viewport_font_size(),
            large_targets: tokens::large_targets(),
            reduce_motion: self.reduce_motion,
            docks: self.layout.saved(),
            named_layouts: self.named_layouts.clone(),
            output_collapsed: self.output_collapsed,
            output_timestamps: self.output_show_timestamps,
            output_rich_text: self.output_rich_text,
            output_display: self.output_display,
            asset_browser: self.asset_manager.prefs(),
            optimize_graph_on_open: self.optimize_graph_on_open,
            offline: rbx_net::forced(),
            mcp_server: self.mcp_enabled,
            increment_names: self.increment_names,
            strip_on_publish: self.strip_on_publish,
            prepublish_skip: self.prepublish_skip.clone(),
            expand_on_select: self.expand_on_select,
            insert_anchored: self.insert_anchored,
            dragger: self.dragger,
            controls: crate::settings::Controls {
                camera: self.camera_feel,
                move_increment: self.transform.translate.increment,
                rotate_increment: self.transform.rotate.increment,
                pivot_snap: self.transform.pivot_snap,
            },
            argon_address: self.argon_saved_address.clone(),
            argon: self.argon_settings.clone(),
            discord_presence: self.discord.is_some(),
            discord_hide_names: self.discord_hide_names,
            studio_presence: self.studio_presence.enabled,
            team_presence: self.team_presence.settings.clone(),
            play_sandbox: self.play.sandbox,
            play_copy_name: self.play.copy_name.clone(),
            play_client: self.play.client,
            play_own_window: self.play.own_window,
            playtest_rate_hz: self.playtests.rate_hz,
            network_presets: self.play.network.saved.clone(),
            anim_sheet_height: self.anim.sheet_height,
            anim_names_width: Some(self.anim.names_width),
            device_custom: self.device_sim.custom,
            device_scaling: self.device_sim.scaling,
            device_keyboard_layout: self.device_sim.layout,
            closed_documents: self.documents.saved(),
            // Home's choice, which the editor never changes: keep the file's.
            home_list: Settings::load().home_list,
            game: crate::game_settings::get(),
        };
        if let Err(err) = settings.save() {
            self.output
                .push_warning(&t!("misc4-settings-save-failed", error = err));
        }

        // Save the current dock layout state
    }

    /// The 3D view itself. No border: Row D's panels are told apart from it
    /// by their own elevation and surface, not by a line (see
    /// `UX_GUIDELINES.md` §3).
    pub(super) fn viewport(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let bounds = self.plugins.view_bounds.clone();
        let measure = canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {})
            .absolute()
            .inset_0();
        let view = div().relative().size_full();
        self.takes_assets(view, cx)
            // A Server & Clients window's view is framed as Studio frames
            // it: green for the server's, blue for a client's.
            .when_some(self.local_run_frame(), |this, color| {
                this.border_2().border_color(color)
            })
            .child(self.viewport.clone())
            .child(measure)
            .children(self.plugin_viewport_overlays(cx))
            .children(self.toast_overlay(|shell| &mut shell.solid_toast, "solid-toast", cx))
            .children(self.play_veil(window, cx))
    }
}

impl Shell {
    /// Tab and Shift+Tab, walking this window's own order, see
    /// `roving::TabOrder::step` for why GPUI's cannot be used.
    fn step_focus(&self, backwards: bool, window: &mut Window, cx: &mut App) {
        self.tab_order.step(backwards, window, cx);
    }
}

impl Render for Shell {
    /// The shell, top to bottom: the title bar, the menu strip, the play
    /// bar with the ribbon's category tabs (Row B), the ribbon itself
    /// (Row C), document tabs (Row A), the three-column workspace (Row D),
    /// and the Command Bar.
    ///
    /// The resize drags are handled here rather than on the handles
    /// themselves: a pointer moving faster than the frame rate leaves the
    /// 4px handle between two frames, and a listener that only fires while
    /// the pointer is still over the handle would drop the drag. This
    /// container spans the window, so it can't be outrun.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Popups record where they paint during this frame; Play cuts those
        // areas out of the embedded game window once the frame is drawn.
        gpui_base::occlusion::begin_frame(window.window_handle().window_id());
        #[cfg(any(target_os = "linux", windows))]
        if self.play_embedding() {
            let shell = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = shell.update(cx, |shell, _| shell.play_update_holes());
            });
        }
        self.realize_animation_dialogs(window, cx);
        self.realize_save_template(window, cx);
        self.realize_toolbar_editor(window, cx);
        self.realize_remote_reveal(window, cx);
        // Deliberately no seeded focus. Seeding it *programmatically* is
        // what left a cold start with focus somewhere and no ring anywhere:
        // `focus_visible` only paints for keyboard-driven focus, so a
        // seeded one is invisible by construction and the first Tab becomes
        // a guess. With every stop numbered in reading order, the first Tab
        // is already predictable on its own, which is all the APG's
        // entry-point rule actually asks for.
        self.tab_order.restart();
        if std::mem::take(&mut self.retitle) {
            window.set_window_title(&self.title);
        }
        if crate::i18n::changed(&mut self.lang) {
            for (input, hint) in [
                (&self.output_search, t!("output-filter-placeholder")),
                (&self.wally_query, t!("misc4-search-wally")),
                (&self.layout_name, t!("misc4-layout-name-placeholder")),
                (&self.rig_user, t!("misc4-rig-user-placeholder")),
            ] {
                input.update(cx, |state, cx| state.set_placeholder(hint, window, cx));
            }
            // In query mode the field shows an example query, not words.
            let example = query_select::placeholder(true);
            if *self.search.read(cx).presentation().placeholder() != example {
                self.search.update(cx, |state, cx| {
                    state.set_placeholder(query_select::placeholder(false), window, cx)
                });
            }
        }
        // Before the tree is built, so the box this focuses is in the very
        // frame that hands it the caret, see `Shell::focus_explorer_edit`.
        self.focus_explorer_edit(window, cx);
        self.focus_roblox_dialog(window, cx);
        if self.close_prompt && !self.close_focus.is_focused(window) {
            self.close_focus.focus(window, cx);
        }
        if self.rig_dialog.is_some() {
            if std::mem::take(&mut self.rig_user_focus) {
                self.rig_user
                    .update(cx, |input, cx| input.focus(window, cx));
            } else if !self.rig_focus.contains_focused(window, cx) {
                self.rig_focus.focus(window, cx);
            }
        }
        self.open_requested_palette(window, cx);
        self.playtests_prepare_export(window, cx);
        // An increment set from Settings has to reach the popover's text.
        self.snap_fields.sync(self.transform, window, cx);
        self.sync_argon_fields(window, cx);
        // Built ahead of the workspace, which puts the torn-out docks'
        // windows away while any of these is showing.
        let dialogs: Vec<AnyElement> = [
            self.roblox_dialog(cx),
            self.play_dialog(cx),
            self.live_data_dialog(cx),
            self.tc_kicked_dialog(cx),
            self.close_place_dialog(cx),
            self.playtests_export_dialog(cx),
            self.toolbox_notice_dialog(cx),
            self.replace_asset_dialog(cx),
            self.upload_local_dialog(cx),
            self.video_upload_dialog(cx),
            self.rig_dialog_overlay(cx),
            self.animation_publish_overlay(cx),
            self.animation_id_prompt_overlay(cx),
            self.save_template_overlay(cx),
            self.publish_result_overlay(cx),
        ]
        .into_iter()
        .flatten()
        .collect();
        let plugin_dialogs = self.plugin_dialogs(window, cx);
        let registry = self.toolbar_registry();
        let left_bars = self.bars_down(BarPlace::Left, &registry, cx);
        let right_bars = self.bars_down(BarPlace::Right, &registry, cx);
        let floating_bars: Vec<AnyElement> = self
            .floating_ribbon(window, cx)
            .into_iter()
            .chain(self.floating_toolbars(&registry, window, cx))
            .collect();
        let toolbar_editor = self.toolbar_editor_overlay(&registry, cx);
        let fullscreen = self.sync_play_fullscreen(window);
        self.dialog_up =
            !dialogs.is_empty() || !plugin_dialogs.is_empty() || toolbar_editor.is_some();
        v_flex()
            .size_full()
            .when_some(tokens::on_ground(tokens::black()), |this, bg| this.bg(bg))
            .font_family(tokens::font_ui())
            .text_color(tokens::text_strong())
            .track_focus(&self.root_focus)
            // Ctrl+S here rather than on one panel (contrast `instance_tree`'s
            // own `on_key_down`): a key event bubbles up from whatever holds
            // focus, and every panel, Explorer, Properties, viewport,
            // Command Bar, sits below this container, so a save works no
            // matter which one is focused.
            // Tab and Shift+Tab, in the *capture* phase, before anything
            // else can eat them.
            //
            // The toolkit binds them on its own `Root`: but a focused text
            // input consumes Tab first, so focus starting in the Command
            // Bar (which is where it starts) could never leave it with the
            // keyboard. That is a keyboard trap (WCAG 2.1.2), not a
            // cosmetic problem: every region below is unreachable without a
            // mouse until this runs. None of this app's inputs is
            // multi-line, so Tab has nothing else it could usefully mean.
            .key_context(roving::CONTEXT)
            .on_action(cx.listener(|shell, _: &roving::FocusNext, window, cx| {
                shell.step_focus(false, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|shell, _: &roving::FocusPrev, window, cx| {
                shell.step_focus(true, window, cx);
                cx.notify();
            }))
            .on_drop(cx.listener(|shell, paths: &ExternalPaths, _, cx| {
                shell.drop_files(paths.paths(), cx);
            }))
            .on_drop(
                cx.listener(|shell, dragged: &bars::DraggedBar, window, cx| {
                    shell.drop_bar_anywhere(dragged, window, cx);
                }),
            )
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                shell.handle_shell_key(&event.keystroke, window, cx);
            }))
            .on_action(cx.listener(|shell, _: &OpenMicroProfiler, _, cx| {
                shell.open_micro_profiler(cx);
            }))
            .on_action(cx.listener(|shell, find: &OpenFindInPlace, window, cx| {
                shell.open_find_in_place(find.replace, window, cx);
            }))
            // A bare Alt tap is one of the two ways into the menu bar, so
            // the window has to see Alt going down and coming back up. Both
            // of the listeners below only exist to tell a tap apart from Alt
            // being used as the live modifier it also is here, see
            // `menu_bar::alt_tap`.
            .on_modifiers_changed(cx.listener(
                |shell, event: &ModifiersChangedEvent, window, cx| {
                    let menu_bar = shell.menu_bar.clone();
                    menu_bar.update(cx, |bar, cx| {
                        bar.modifiers_changed(event.modifiers, window, cx)
                    });
                },
            ))
            .capture_any_mouse_down(cx.listener(|shell, _: &MouseDownEvent, _, cx| {
                shell.menu_bar.update(cx, |bar, _| bar.interrupt_alt_tap());
            }))
            .on_mouse_move(cx.listener(|shell, event: &MouseMoveEvent, window, cx| {
                shell.note_pointer(event.position);
                shell.drag_resize(event.position, cx);
                shell.drag_scrub(event.position.x, event.modifiers, window, cx);
                shell.drag_inspector(event.position.x, event.modifiers, cx);
                shell.anim_seam_drag(event.position, cx);
                shell.vfx_drag(event, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|shell, event: &MouseUpEvent, window, cx| {
                    shell.end_resize(cx);
                    shell.scrub = None;
                    shell.end_inspector_drag();
                    shell.end_panel_drag(event.position, window, cx);
                    shell.end_peer_drag(event.position, window, cx);
                    shell.anim_seam_release(cx);
                    shell.vfx_release(cx);
                    shell.end_bar_drag(cx);
                }),
            )
            // The one that matters for tearing a dock out: a pointer
            // released *outside* the window is by definition not over any
            // element of ours, so no drop is ever reported for it and this
            // is the only place the gesture can be finished.
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|shell, event: &MouseUpEvent, window, cx| {
                    shell.end_resize(cx);
                    shell.scrub = None;
                    shell.end_inspector_drag();
                    shell.end_panel_drag(event.position, window, cx);
                    shell.end_peer_drag(event.position, window, cx);
                    shell.anim_seam_release(cx);
                    shell.vfx_release(cx);
                    shell.end_bar_drag(cx);
                }),
            )
            .children(self.theme_background(false))
            .when(fullscreen, |this| this.child(self.viewport(window, cx)))
            .when(!fullscreen, |this| {
                this.child(self.part(part_view::Part::Top, window, cx))
                    .child(
                        h_flex()
                            .w_full()
                            .flex_1()
                            .min_h_0()
                            .children(left_bars)
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .child(self.workspace(window, cx)),
                            )
                            .children(right_bars),
                    )
                    .child(self.part(part_view::Part::Bottom, window, cx))
            })
            // Painted at the window's root rather than inside the Explorer:
            // a popup nested in the tree's own scrolled, virtualised list
            // is clipped by it.
            .children(floating_bars)
            .children(self.explorer_popups(cx))
            .children(dialogs)
            .children(toolbar_editor)
            .children(self.bar_drop_zones(window, cx))
            .children(self.bar_menu(window, cx))
            .children(self.command_palette(cx))
            .children(self.floating_widget_overlays(window, cx))
            .children(plugin_dialogs)
            // App-wide notices stay in the editor, not in a test window.
            .when(self.play.live.local.peer.is_none(), |this| {
                this.children(crate::updater::toast(cx))
                    .children(crate::crash_log::notice(cx))
            })
            .children(self.theme_background(true))
    }
}

impl Shell {
    /// The title bar, the menu strip, the places, the play bar, the
    /// ribbon and toolbars docked on top, the document tabs and the replay
    /// bar, Studio's order: one cached region, see `shell::part_view`.
    fn top_region(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let registry = self.toolbar_registry();
        let top_bars = self.bars_across(BarPlace::Top, &registry, cx);
        v_flex()
            .w_full()
            .child(self.topbar(cx))
            .children(self.credential_notice(cx))
            .child(crate::menu_bar::bar(&self.menu_bar))
            .children(self.places_bar(cx))
            .child(self.play_bar(cx))
            .children(top_bars)
            .child(self.document_tabs(cx))
            .children(self.replay_bar(window, cx))
            .into_any_element()
    }

    /// The toolbars docked below the document and the Command Bar.
    fn bottom_region(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let registry = self.toolbar_registry();
        let bottom_bars = self.bars_across(BarPlace::Bottom, &registry, cx);
        v_flex()
            .w_full()
            .children(bottom_bars)
            .children((!self.layout.command_bar_hidden()).then(|| {
                div()
                    // Studio's keys (see `command_bar`), captured before the
                    // field's own: its Ctrl+Enter would insert a line first.
                    .capture_action(cx.listener(|shell, enter: &Enter, _, cx| {
                        if enter.secondary {
                            shell.run_typed_command(cx);
                            cx.stop_propagation();
                        }
                    }))
                    .capture_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                        if let Some(older) = crate::command_bar::history_key(&event.keystroke) {
                            shell.walk_command_history(older, window, cx);
                            cx.stop_propagation();
                        } else if crate::shortcuts::pressed(
                            crate::shortcuts::Command::FormatDocument,
                            &event.keystroke,
                        ) {
                            shell.format_command_bar(window, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .child(self.command_bar.render(
                        self.tab_order.next(),
                        self.output_collapsed,
                        self.command_bar_actions(cx),
                        cx,
                    ))
            }))
            .into_any_element()
    }
}

// ---------------------------------------------------------- sequence graph

impl Shell {
    /// Opens the `NumberSequence`/`ColorSequence` graph for the row named
    /// `row`, in a window of its own (`crate::sequence_window`). Whatever
    /// graph was already open closes first: two windows editing the same
    /// property would be two answers to the same question.
    pub(super) fn open_sequence_editor(
        &mut self,
        row: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((color, text)) = self.sequence_row(row) else {
            return;
        };
        let Some(value) = properties::edit::sequence_value(color, &text) else {
            return;
        };
        let Some(editor) = crate::sequence_editor::Editor::open(&value) else {
            return;
        };
        let title = self.sequence_title(row);
        let previous = self.sequence.take();
        let shell = cx.entity();
        let row = row.to_owned();

        // Deferred, because this runs inside the click handler's own `Shell`
        // update: opening a window renders it, and the first render reads
        // the very entity that borrow is holding, which is a panic rather
        // than something the compiler would have caught. `App::defer` puts
        // both the close and the open after that update ends.
        cx.defer(move |cx| {
            if let Some(previous) = previous {
                // An error here only means the window is already gone, which
                // is exactly the state this is trying to reach.
                let _ = previous.update(cx, |_, window, _| window.remove_window());
            }
            let opened = crate::sequence_window::SequenceWindow::open(
                shell.clone(),
                row,
                title,
                text,
                editor,
                cx,
            );
            shell.update(cx, |shell, _| shell.sequence = opened);
        });
    }

    /// The row's `EditKind`, found the same way the Properties panel itself
    /// finds a row rather than kept in a second place that could go stale.
    /// `None` once the row is gone, which is how the graph window knows to
    /// close itself.
    pub(crate) fn sequence_row(&self, row: &str) -> Option<(bool, String)> {
        let reference = self.selected()?;
        let kind = if let Some(attribute) = properties::attributes::attribute_of_row(row) {
            let value = properties::attributes::attributes(&self.dom, reference)
                .get(attribute)?
                .clone();
            let enums = properties::attributes::enum_types(&self.dom, reference);
            properties::attributes::edit_kind(
                &value,
                enums.get(attribute).map(String::as_str),
                &self.database,
            )?
        } else {
            let folder_color = self.folder_color(reference);
            self.properties
                .rows(&self.dom, self.selected_all(), folder_color)
                .into_iter()
                .find(|candidate| candidate.name == row)
                .and_then(|candidate| candidate.edit)?
        };
        match kind {
            properties::EditKind::Sequence { color, text } => Some((color, text)),
            _ => None,
        }
    }

    /// `ParticleEmitter.Size`: the instance's class and the property, the
    /// way Studio titles the same window. An attribute row drops its
    /// `Attribute:` prefix and reads as the attribute's name.
    pub(crate) fn sequence_title(&self, row: &str) -> String {
        let name = properties::attributes::attribute_of_row(row).unwrap_or(row);
        let class = self
            .selected()
            .and_then(|reference| self.dom.get(reference))
            .map(|instance| instance.class().to_owned());
        match class {
            Some(class) => format!("{class}.{name}"),
            None => name.to_owned(),
        }
    }
}

/// Whether `reference` has a row in the tree as it stands, not inside a
/// collapsed parent, and not filtered out by a search.
fn has_row(tree: &TreeState, reference: Ref) -> bool {
    (0..)
        .map_while(|index| tree.entry(index))
        .any(|entry| crate::explorer::item_ref(&entry.item().id) == Some(reference))
}

/// One number as this editor's fields read it back: three decimals with
/// trailing zeros trimmed, the same reading `shell::scrub` gives a dragged
/// value, so a number that arrived by drag and one that was typed look
/// alike. `pub(crate)` for `crate::sequence_window`, whose footer is a row
/// of exactly those fields in a window of its own.
pub(crate) fn format_scrubbed(value: f32) -> String {
    scrub::format(value, crate::properties::FieldKind::Decimal)
}
