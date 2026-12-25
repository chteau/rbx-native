//! What the editor sees of the plugin host: the inputs it feeds in, the
//! outcome of each dispatch, and the UI the plugins asked for.

use std::path::PathBuf;

use rbx_dom::{Change, Ref, WeakDom};
/// One `plugin.toml` permission (a capability, or HTTP to one host).
pub use rbx_permissions::Request as Permission;
pub use rbx_permissions::{Capability, PluginKind, PluginProfile};

/// One loaded plugin, stable for the host's lifetime.
pub type PluginId = u32;
/// A toolbar button, plugin action, widget, prompt or menu: ids share one
/// counter, so no two of anything are ever equal.
pub type UiId = u32;

/// Where a plugin came from and what it is made of.
pub struct PluginSource {
    /// Shown in the toolbar tooltip, the Output and the plugin manager;
    /// also the key `plugin:GetSetting` stores under.
    pub name: String,
    pub body: SourceBody,
    pub origin: Origin,
}

pub enum SourceBody {
    /// A lone `.lua`/`.luau` file: run as one `Script` named after the file.
    Luau(String),
    /// A parsed `.rbxm`/`.rbxmx`: every enabled `Script` in it runs
    /// (`LocalScript`s and `ModuleScript`s do not), and `require` resolves
    /// `ModuleScript`s inside it.
    Model(Box<WeakDom>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    /// A real Roblox Studio plugin (the user's Studio `Plugins` folder or
    /// rbx-native's own `plugins/roblox` folder).
    Roblox { path: PathBuf },
    /// One of rbx-native's own plugins, described by a `plugin.toml`.
    Native { path: PathBuf, manifest: Manifest },
}

/// A native plugin's `plugin.toml`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub description: String,
    /// Relative to the manifest: an `init.luau` or a `.wasm`/`.wat` module.
    pub entry: String,
    pub permissions: Vec<Permission>,
}

impl Manifest {
    /// The plugin's profile: what its permissions ask for. `kind` is Luau
    /// here; the editor's WASM loader reads the same manifest.
    pub fn profile(&self, name: &str, kind: PluginKind) -> PluginProfile {
        let mut profile = PluginProfile {
            name: name.to_owned(),
            kind,
            ..Default::default()
        };
        for request in &self.permissions {
            match request {
                Permission::Capability(capability) => profile.requested.push(*capability),
                Permission::Host(host) => profile.hosts.push(host.clone()),
            }
        }
        profile
    }
}

impl Origin {
    /// What the permission model needs to know about the plugin.
    pub fn profile(&self, name: &str) -> PluginProfile {
        match self {
            Origin::Roblox { .. } => PluginProfile::roblox(name),
            Origin::Native { manifest, .. } => manifest.profile(name, PluginKind::Luau),
        }
    }
}

/// A value handed to (or from) Luau without a VM at hand.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Nil,
    Bool(bool),
    Number(f64),
    String(String),
    Instance(Ref),
    /// A Luau array of instances.
    Instances(Vec<Ref>),
    Vector2([f32; 2]),
    Vector3([f32; 3]),
    Color3([f32; 3]),
    BrickColor(u32),
    /// `Enum.<enum_name>.<item>`.
    Enum {
        enum_name: String,
        item: String,
    },
    /// A Luau dictionary.
    Table(Vec<(String, Arg)>),
    /// A Luau array.
    List(Vec<Arg>),
}

/// Everything the editor knows that plugins can read, refreshed before
/// every dispatch.
#[derive(Clone, Debug, Default)]
pub struct Context {
    /// Seconds on a monotonic clock (only differences matter).
    pub now: f64,
    pub selection: Vec<Ref>,
    /// The debugger as the editor sees it (for `GetDebuggerManager`).
    pub debugger: DebuggerView,
    /// The 3D view's mouse, for `plugin:GetMouse()`: the instance under the
    /// cursor and the hit point, if any.
    pub mouse_target: Option<Ref>,
    pub mouse_hit: Option<[f32; 3]>,
    /// The 3D view's size in pixels, for `Camera.ViewportSize`.
    pub viewport_size: Option<[f32; 2]>,
    /// The cursor over the 3D view, in its logical pixels, while a plugin
    /// owns the mouse.
    pub mouse_position: Option<[f32; 2]>,
    /// The signed-in Roblox user, for `StudioService:GetUserId()` and
    /// `plugin:GetStudioUserId()` (0 when nobody is).
    pub user_id: Option<u64>,
    /// The editor's theme, "Light" or "Dark" (anything else reads as
    /// Dark), for `settings().Studio.Theme`.
    pub theme: String,
    /// The scripts open in the editor's tabs, in tab order.
    pub scripts: Vec<Ref>,
    /// The undo stack's step names, oldest first: the last is what
    /// `ChangeHistoryService:GetCanUndo()` names.
    pub undo: Vec<String>,
    /// The redo stack's, likewise: the last is the next redo.
    pub redo: Vec<String>,
    /// Plugin edits wait for a waypoint to become a step.
    pub step_open: bool,
}

impl Context {
    /// The 3D view's size in pixels, never zero: before the view is first
    /// laid out a plugin still reads a Studio-sized one, as Roblox's
    /// `Camera.ViewportSize` is never `(0, 0)`. A zero one turned F3X's
    /// studs-per-pixel infinite and its handle drags NaN.
    pub fn view_size(&self) -> [f32; 2] {
        match self.viewport_size {
            Some([width, height]) if width >= 1.0 && height >= 1.0 => [width, height],
            _ => [1280.0, 720.0],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebuggerView {
    /// Every breakpoint: script, 1-based line, condition.
    pub breakpoints: Vec<(Ref, u32, Option<String>)>,
    /// Watch expressions with their last value (`None` = not evaluated).
    pub watches: Vec<(String, Option<String>)>,
    /// Some while a run is paused.
    pub paused: Option<PausedAt>,
    /// A run is in progress (paused or not).
    pub running: bool,
}

/// Where a debugger run is paused: script, 1-based line, and the call
/// stack as (function, line), innermost first.
pub type PausedAt = (Ref, u32, Vec<(String, u32)>);

/// One thing that happened in the editor, for the plugins to react to.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// Run every plugin not yet started (after [`PluginHost::add`]).
    Start,
    /// Timers, deferred threads, finished HTTP requests, `Heartbeat`.
    Tick,
    ButtonClicked(UiId),
    ActionTriggered(UiId),
    /// `Context::selection` differs from the last dispatch's.
    SelectionChanged,
    /// The editor itself (Explorer, Properties, a drag, undo…) changed the
    /// place: fires `Changed`, `ChildAdded`, … connections.
    DomChanged(Vec<Change>),
    PromptAnswered(UiId, Answer),
    Gui(GuiEvent),
    Handle(HandleEvent),
    /// The user closed a widget's panel: `Enabled` goes false, `BindToClose`
    /// runs.
    WidgetClosed(UiId),
    /// The user reopened a closed dock widget from the editor: `Enabled`
    /// goes true, as if the plugin had set it.
    WidgetOpened(UiId),
    /// The debugger paused, resumed or its breakpoints/watches changed.
    DebuggerChanged,
    /// Where the editor drew each widget element, in widget pixels relative
    /// to the widget's own frame: `AbsolutePosition`/`AbsoluteSize`.
    Layout(Vec<LayoutBox>),
    /// Fires `plugin.Unloading`, then drops the plugin's VM and instances.
    Unload(PluginId),
    /// The 3D view's mouse while a plugin is activated (`plugin:Activate`):
    /// its `PluginMouse` fires the matching signal.
    Mouse(MouseInput),
    /// The editor undid or redid a step, or ran a recording of its own (the
    /// Command Bar's): every plugin's `ChangeHistoryService` hears it.
    History(HistorySignal),
}

/// A `ChangeHistoryService` signal, with the arguments Studio 0.751 passes.
#[derive(Clone, Debug, PartialEq)]
pub enum HistorySignal {
    /// `OnUndo(waypoint)`.
    Undo(String),
    /// `OnRedo(waypoint)`.
    Redo(String),
    /// `OnRecordingStarted(name, displayName)`: `nil` when none was given.
    RecordingStarted {
        name: String,
        display_name: Option<String>,
    },
    /// `OnRecordingFinished(name, displayName, identifier, operation,
    /// finalOptions)`: here the display name falls back to the name.
    RecordingFinished {
        name: String,
        display_name: Option<String>,
        id: String,
        /// `Enum.FinishRecordingOperation`'s item: `Commit`, `Cancel` or
        /// `Append`.
        operation: String,
        /// `nil` when `FinishRecording` got none.
        options: Arg,
    },
}

impl HistorySignal {
    pub(crate) fn event(&self) -> &'static str {
        match self {
            HistorySignal::Undo(_) => "OnUndo",
            HistorySignal::Redo(_) => "OnRedo",
            HistorySignal::RecordingStarted { .. } => "OnRecordingStarted",
            HistorySignal::RecordingFinished { .. } => "OnRecordingFinished",
        }
    }

    pub(crate) fn args(&self) -> Vec<Arg> {
        match self {
            HistorySignal::Undo(name) | HistorySignal::Redo(name) => {
                vec![Arg::String(name.clone())]
            }
            HistorySignal::RecordingStarted { name, display_name } => vec![
                Arg::String(name.clone()),
                display_name.clone().map_or(Arg::Nil, Arg::String),
            ],
            HistorySignal::RecordingFinished {
                name,
                display_name,
                id,
                operation,
                options,
            } => vec![
                Arg::String(name.clone()),
                Arg::String(display_name.clone().unwrap_or_else(|| name.clone())),
                Arg::String(id.clone()),
                Arg::Enum {
                    enum_name: "FinishRecordingOperation".into(),
                    item: operation.clone(),
                },
                options.clone(),
            ],
        }
    }
}

/// One drawn `GuiObject` rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutBox {
    pub referent: Ref,
    pub position: [f32; 2],
    pub size: [f32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// `None` = cancelled.
    Color3(Option<[f32; 3]>),
    BrickColor(Option<u32>),
    /// A permission prompt: allowed or not (remembered either way).
    Allow(bool),
    /// A `PluginMenu:ShowAsync`: the chosen action, `None` = dismissed.
    Menu(Option<UiId>),
    /// A file prompt: the paths picked, `None` = cancelled.
    Paths(Option<Vec<std::path::PathBuf>>),
}

/// A 3D-view mouse event for the activated plugin's `PluginMouse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseInput {
    /// `button`: 1 left, 2 right.
    Down(u8),
    Up(u8),
    Move,
    /// `1` forward (away from the user), `-1` backward.
    Wheel(i8),
}

/// Input on a widget's GUI, hit-tested by the editor on its own render.
#[derive(Clone, Debug, PartialEq)]
pub struct GuiEvent {
    pub referent: Ref,
    pub kind: GuiEventKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum GuiEventKind {
    /// Pointer position in widget pixels.
    Enter {
        x: f32,
        y: f32,
    },
    Leave {
        x: f32,
        y: f32,
    },
    Move {
        x: f32,
        y: f32,
    },
    /// `button`: 1 left, 2 right.
    Down {
        button: u8,
        x: f32,
        y: f32,
    },
    Up {
        button: u8,
        x: f32,
        y: f32,
    },
    /// A full press and release on the same element: `MouseButton1Click`
    /// (+ `Activated`) on a `GuiButton`.
    Click {
        button: u8,
        x: f32,
        y: f32,
    },
    /// A `TextBox` gained focus.
    Focused,
    /// A `TextBox`'s text was edited (sets `Text`, fires its change signals).
    TextChanged(String),
    /// A `TextBox` lost focus: `enter` when Return committed it.
    FocusLost {
        enter: bool,
    },
    /// Mouse wheel over a `ScrollingFrame` (pixels, positive = down).
    Scroll {
        dy: f32,
    },
    /// The editor scrolled a `ScrollingFrame`'s canvas, by wheel or by
    /// dragging its bar: `CanvasPosition` moves `by` pixels along `axis` (0
    /// across, 1 down), kept within `[0, range]`, the reach the frame was
    /// last laid out with. Relative, so notches that arrive before the next
    /// render add up instead of repeating the same step.
    ScrollCanvas {
        axis: usize,
        by: f32,
        range: f32,
    },
}

/// Input on a plugin's `Handles`/`ArcHandles`/`*HandleAdornment`, picked by
/// the editor in the 3D view.
#[derive(Clone, Debug, PartialEq)]
pub struct HandleEvent {
    pub referent: Ref,
    pub kind: HandleEventKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HandleEventKind {
    /// `face`: `Enum.NormalId` value (Right 0, Top 1, Back 2, Left 3,
    /// Bottom 4, Front 5).
    Down {
        face: u8,
    },
    /// `Handles.MouseDrag(face, distance)` in studs from the grab.
    Drag {
        face: u8,
        distance: f32,
    },
    Up {
        face: u8,
    },
    Enter {
        face: u8,
    },
    Leave {
        face: u8,
    },
    /// `ArcHandles`: `axis`: `Enum.Axis` value (X 0, Y 1, Z 2).
    ArcDown {
        axis: u8,
    },
    /// `ArcHandles.MouseDrag(axis, relativeAngle, deltaRadius)`, radians.
    ArcDrag {
        axis: u8,
        angle: f32,
        delta_radius: f32,
    },
    ArcUp {
        axis: u8,
    },
    ArcEnter {
        axis: u8,
    },
    ArcLeave {
        axis: u8,
    },
    /// A `HandleAdornment`'s own `MouseButton1Down`/`Up`/`MouseEnter`/`Leave`.
    AdornmentDown,
    AdornmentUp,
    AdornmentEnter,
    AdornmentLeave,
}

/// What one dispatch did, for the editor to apply.
#[derive(Debug, Default)]
pub struct Outcome {
    /// The place's change log as the editor should see it: the host's own
    /// instances filtered out, an instance a plugin parked (parented to
    /// `nil`) reported `Removed`, one it brought back reported `Added`.
    pub changes: Vec<Change>,
    /// Some when a plugin set the selection.
    pub selection: Option<Vec<Ref>>,
    pub output: Vec<OutputLine>,
    pub requests: Vec<Request>,
    /// Toolbars, buttons, widgets or a widget's GUI changed: re-read
    /// [`PluginHost::ui`] (and re-render widgets).
    pub ui_changed: bool,
    /// The plugins' `CoreGui`/widget adornments (`Handles`, `ArcHandles`,
    /// `*HandleAdornment`, `SelectionBox`…) changed: re-read
    /// [`PluginHost::adornments`].
    pub adornments_changed: bool,
    /// The place as it stood before the dispatch first wrote to it through
    /// a script (property, `Parent`, tags, `Destroy`…); `None` when no
    /// script write reached the place. The editor's undo step for edits no
    /// user input caused (timers, `Heartbeat`, change handlers).
    pub before: Option<WeakDom>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutputLine {
    /// The plugin's name.
    pub source: String,
    pub kind: OutputKind,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputKind {
    Print,
    Info,
    Warn,
    Error,
}

/// Something only the editor can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Undo,
    Redo,
    /// `ChangeHistoryService:SetWaypoint`: the edits so far are one step,
    /// named this.
    Waypoint(String),
    /// `FinishRecording(_, Cancel)`: the plugin edits not yet a step are
    /// put back.
    CancelRecording,
    /// Ask the user; answer with [`Input::PromptAnswered`].
    Prompt {
        id: UiId,
        plugin: PluginId,
        kind: PromptKind,
    },
    /// `plugin:OpenScript(script, line)`.
    OpenScript {
        script: Ref,
        line: Option<u32>,
    },
    Debugger(DebuggerRequest),
    /// `rbxnative.notify(text)`: a toast.
    Notify {
        plugin: PluginId,
        text: String,
    },
    /// `plugin:SetClipboard(text)`: put `text` on the system clipboard.
    SetClipboard(String),
    /// Something Studio does in its own windows.
    Studio(StudioAction),
    /// `ScriptDocument:CloseAsync()`: close the script's tab.
    CloseScript(Ref),
}

/// What a plugin asked Studio itself to do.
#[derive(Clone, Debug, PartialEq)]
pub enum StudioAction {
    /// `Workspace:ZoomToExtents`: frame the whole place.
    ZoomToExtents,
    /// `RunService:Run()`: start a Run (server only) session.
    Run,
    /// `RunService:Pause()`.
    Pause,
    /// `RunService:Stop()`: end the session.
    Stop,
    /// `plugin:SaveSelectedToRoblox()`: the upload dialog for the selection.
    SaveSelectedToRoblox,
    /// `PluginManager():ExportPlace(path)`/`ExportSelection(path)`: write
    /// the place or the selection there, or ask where when `path` is `None`.
    Export {
        selection: bool,
        path: Option<PathBuf>,
    },
    /// `SoundService:OpenAttenuationCurveEditor`/`OpenDirectionalCurveEditor`.
    CurveEditor { directional: bool, curves: Vec<Ref> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum PromptKind {
    Color3 {
        initial: Option<[f32; 3]>,
    },
    BrickColor {
        initial: Option<u32>,
    },
    /// The first time a plugin needs something the user is asked for:
    /// HTTP to a new host, or script injection.
    Permission(Permission),
    /// A `PluginMenu:ShowAsync` at the cursor.
    Menu {
        title: String,
        items: Vec<MenuItem>,
    },
    /// `StudioService:PromptImportFile[s]Async`: files to open, by extension
    /// (empty: any); answer with [`Answer::Paths`].
    OpenFiles {
        extensions: Vec<String>,
        multiple: bool,
    },
    /// `plugin:PromptSaveSelectionAsync`, `PluginManager():ExportPlace("")`:
    /// where to save; answer with [`Answer::Paths`].
    SaveFile {
        suggested: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuItem {
    Action {
        id: UiId,
        text: String,
        icon: String,
    },
    Separator,
    Submenu {
        title: String,
        items: Vec<MenuItem>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum DebuggerRequest {
    SetBreakpoint {
        script: Ref,
        line: u32,
        condition: Option<String>,
    },
    RemoveBreakpoint {
        script: Ref,
        line: u32,
    },
    AddWatch(String),
    RemoveWatch(String),
    /// Start debugging this script (opens it first).
    Run {
        script: Ref,
    },
    Resume,
    StepIn,
    StepOver,
    StepOut,
    Stop,
}

/// The UI the plugins asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ui {
    pub toolbars: Vec<Toolbar>,
    pub actions: Vec<Action>,
    pub widgets: Vec<Widget>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Toolbar {
    pub id: UiId,
    pub plugin: PluginId,
    pub name: String,
    pub buttons: Vec<Button>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub id: UiId,
    /// `CreateButton`'s first argument.
    pub key: String,
    pub tooltip: String,
    /// `rbxassetid://…`, `rbxasset://…`, a file path, or empty.
    pub icon: String,
    /// `CreateButton`'s fourth argument (or the key when absent).
    pub text: String,
    pub active: bool,
    pub enabled: bool,
    pub clickable_when_viewport_hidden: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub id: UiId,
    pub plugin: PluginId,
    pub key: String,
    pub text: String,
    pub tooltip: String,
    pub icon: String,
    pub allow_binding: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub id: UiId,
    pub plugin: PluginId,
    /// `CreateDockWidgetPluginGui`'s id argument.
    pub key: String,
    pub title: String,
    pub enabled: bool,
    /// The `DockWidgetPluginGui` (or floating widget) instance: its
    /// `GuiObject` children are what the editor draws.
    pub root: Ref,
    pub kind: WidgetKind,
    /// Bumped whenever anything under `root` changed.
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WidgetKind {
    Dock {
        /// `Enum.InitialDockState` value: Top 0, Bottom 1, Left 2, Right 3,
        /// Float 4.
        initial: u8,
        float_size: (f32, f32),
        min_size: (f32, f32),
    },
    /// rbx-native's `plugin:CreateFloatingWidget`: not dockable, drawn
    /// above the editor; dismissed by a click outside it when `light_dismiss`.
    Floating {
        /// `None` = at the cursor when it opens.
        position: Option<(f32, f32)>,
        size: (f32, f32),
        light_dismiss: bool,
    },
    /// A ScreenGui the plugin parented to CoreGui, drawn over the 3D view.
    Overlay { display_order: i32 },
}

/// One plugin as the plugin manager lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginInfo {
    pub id: PluginId,
    pub name: String,
    pub origin: Origin,
    /// Whether its scripts have run (`Input::Start`).
    pub started: bool,
    /// The last error that stopped one of its scripts from loading.
    pub error: Option<String>,
}
