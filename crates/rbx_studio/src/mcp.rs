//! An MCP server over the live editor session, shaped after the one built
//! into Roblox Studio (`studio/mcp.md`): an AI client reads and edits the
//! open place through tools named as Studio names them.
//!
//! An MCP client speaks to a server it launches, over that process's stdin
//! and stdout. The editor is not that process: it is already running, with
//! the place open, and there may be several of them. So `rbxstudio --mcp` is
//! a small [`bridge`] the client launches, which hands each line to a
//! [`broker`] that knows every running editor. Each editor's side
//! ([`endpoint`]) listens on a port the system picks and writes it, with a
//! random token and the editor's `studio_id`, to its own file under
//! `<config>/mcp/`, which only its owner can read; a connection that does not
//! open with that token is closed unread, so another user on the same machine
//! cannot reach the session through the port alone.
//!
//! As in Studio, every tool call names the editor it is for by `studio_id`
//! (`list_roblox_studios` lists them); with one editor running the id may be
//! left out.
//!
//! Every message is answered on the UI thread ([`protocol::handle`]), with
//! the DOM exactly as the Explorer shows it at that moment. An edit is only
//! planned there ([`Session::planned`]); the shell applies it through the
//! same DOM write and undo history a script tab's own edits take. Only a
//! grep, whose Luau pattern has no bound on how long it takes, runs off that
//! thread, over a copy of the scripts ([`Session::deferred`]). An
//! `insert_asset` downloads off that thread too ([`Session::inserting`]), and
//! the shell then writes what came back into the place like any other insert.

pub(crate) mod bridge;
pub(crate) mod broker;
pub(crate) mod connect;
pub(crate) mod endpoint;
pub(crate) mod protocol;
mod tools;

use std::path::PathBuf;

use rbx_dom::WeakDom;

use crate::properties::Properties;

pub(crate) use tools::{
    apply_edit, image_content, inserted, read_model, text_content, toolbox_fetch, Insertion,
    ScriptEdit,
};

/// The command-line flag that turns `rbxstudio` into the [`bridge`].
pub(crate) const BRIDGE_FLAG: &str = "--mcp";

/// What a tool works on: the place as it stands, the Properties panel's own
/// formatting (so a value reads the same to the client as in the panel),
/// and which editor this is.
pub(crate) struct Session<'a> {
    pub(crate) dom: &'a WeakDom,
    pub(crate) properties: &'a Properties,
    pub(crate) studio: &'a Studio,
    /// The edit a `multi_edit` call asked for, for the shell to apply once
    /// the call has been answered. Tools never write to `dom` themselves.
    pub(crate) planned: Option<ScriptEdit>,
    /// The work a tool with no bound on how long it takes (`script_grep`)
    /// left to run off the UI thread; what it returns is the tool's answer.
    pub(crate) deferred: Option<Deferred>,
    /// A running playtest's client tree, only while one runs.
    pub(crate) client: Option<&'a WeakDom>,
    /// A running playtest's server tree, only while one runs.
    pub(crate) server: Option<&'a WeakDom>,
    /// Work only the shell can do, asked for by the call just made.
    pub(crate) job: Option<Job>,
    /// The running playtest the input tools act on; `None` outside Play.
    pub(crate) play: Option<PlayInput>,
    /// The download an `insert_asset` call started, which the shell runs off
    /// the UI thread and then grafts into the place as one undo step.
    pub(crate) inserting: Option<Inserting>,
    /// The Explorer selection in the edited place, which a tool whose
    /// `instance_path` is left out works on, as Studio's do.
    pub(crate) selection: Vec<rbx_dom::Ref>,
    /// What MCP clients may do (Settings › Permissions). The shell always
    /// sets it; `None` (a unit test of one tool) checks nothing.
    pub(crate) permissions: Option<&'a rbx_permissions::Policy>,
}

/// A running playtest as the input tools reach it, from any thread.
#[derive(Clone)]
pub(crate) enum PlayInput {
    /// The legacy Roblox client.
    Client(ClientInput),
    /// A Local Run in this editor.
    LocalRun(LocalProbe),
}

/// A Local Run's player as the input tools reach it from their thread:
/// each step goes to the editor's UI thread (`shell::local_run::mcp`),
/// which answers it.
#[derive(Clone)]
pub(crate) struct LocalProbe(pub(crate) std::sync::mpsc::Sender<LocalAsk>);

/// One step for a Local Run's player and where its answer goes.
pub(crate) struct LocalAsk {
    pub(crate) step: LocalStep,
    pub(crate) answer: std::sync::mpsc::Sender<Result<String, String>>,
}

/// What the input tools ask of a Local Run's player: the probe's questions
/// (run by the client's own scripts) and the player's mouse and keys, fed
/// to the game as the 3D view feeds a person's.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LocalStep {
    Ask(rbx_play::protocol::CommandBody),
    /// The game view's size in the pixels its mouse is measured in.
    Size,
    Move(i32, i32),
    /// Mouse button 1 (left) or 2 (right).
    Button(u8, bool),
    Scroll(bool),
    /// A key by its `Enum.KeyCode` name.
    Key(&'static str, bool),
    /// Typed text, for the chat bar.
    Type(String),
}

/// The legacy client as the input tools reach it.
#[derive(Clone)]
pub(crate) struct ClientInput {
    /// The client's probe: where a GuiObject is, walking the character,
    /// typing into a TextBox.
    pub(crate) probe: rbx_play::channel::Requester,
    /// The embedded client's window, for real mouse and key events; `None`
    /// while it is not embedded or another document hides the 3D view.
    #[cfg(any(target_os = "linux", windows))]
    pub(crate) window: Option<rbx_play::embed::WindowId>,
}

/// One of the trees a tool can reach, named as Studio's `datamodel_type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DataModel {
    Edit,
    Client,
    Server,
}

impl DataModel {
    pub(crate) fn parse(text: &str) -> Option<DataModel> {
        match text {
            "Edit" => Some(DataModel::Edit),
            "Client" => Some(DataModel::Client),
            "Server" => Some(DataModel::Server),
            _ => None,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            DataModel::Edit => "Edit",
            DataModel::Client => "Client",
            DataModel::Server => "Server",
        }
    }
}

/// Work only the shell can do; the call is answered once it is done.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Job {
    /// `execute_luau`.
    Luau { code: String, datamodel: DataModel },
    /// `start_stop_play`.
    Play { start: bool },
    /// `get_console_output`.
    Console,
    /// `save_place`, ours: Save, or Save As to the path given.
    Save { path: Option<PathBuf> },
    /// `screen_capture`: an eye and the point it looks at, in studs.
    Capture {
        camera: Option<([f32; 3], [f32; 3])>,
    },
    /// `snapshot`, `restore`, `list_snapshots`, `delete_snapshot`, ours.
    Snapshot(SnapshotJob),
    /// `publish_new_experience`, ours: a new experience made from
    /// `details`, its group looked up by `group_name` when given, and the
    /// place uploaded to it in `mode`.
    PublishNew {
        details: rbx_cloud::NewExperience,
        group_name: Option<String>,
        mode: rbx_cloud::PublishMode,
    },
    /// `ui_check`, ours: the `ScreenGui` named, or every one under
    /// `StarterGui`; `per_device` answers an image per device, not a sheet.
    UiCheck {
        screen: Option<String>,
        per_device: bool,
    },
    /// `render_effect`, ours.
    RenderEffect(EffectShot),
    /// `render_sheet`, ours: the instance at this path from every side.
    RenderSheet { path: String },
    /// `edit_model`, ours.
    EditModel(Box<ModelEdit>),
    /// `edit_effect`, ours.
    EditEffect(Box<EffectEdit>),
    /// `edit_animation`, ours.
    EditAnimation(Box<AnimationEdit>),
}

/// What `edit_model` was asked. With nothing to change it is a look.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ModelEdit {
    /// A union made this way, by its path or its name in `Workspace`; the
    /// one the tab shows without. The name of a new one with a recipe.
    pub model: Option<String>,
    pub recipe: Option<serde_json::Value>,
    pub add_steps: Vec<serde_json::Value>,
    pub step_changes: Vec<serde_json::Value>,
    pub smooth: Option<f64>,
    pub shade: Option<f64>,
    pub position: Option<[f32; 3]>,
    pub save: bool,
    pub show_recipe: bool,
}

/// An `edit_effect` call: where the effect comes from (a recipe, a starter,
/// or the one `effect` names), what is changed, and what is done with it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct EffectEdit {
    pub effect: Option<String>,
    pub recipe: Option<serde_json::Value>,
    pub starter: Option<String>,
    pub changes: Option<serde_json::Value>,
    pub save: bool,
    pub show_recipe: bool,
    /// Empty: moments picked over the effect's length.
    pub times: Vec<f32>,
    pub camera: Option<([f32; 3], [f32; 3])>,
}

/// An `edit_animation` call: the rig, the animation and what changes in it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct AnimationEdit {
    /// The rig the Animation Editor shows without.
    pub rig: Option<String>,
    pub name: Option<String>,
    pub motion: Option<serde_json::Value>,
    pub settings: Option<serde_json::Value>,
    pub pose_changes: Vec<serde_json::Value>,
    pub save: bool,
    /// Also what a game needs to play it with nothing uploaded.
    pub playable: bool,
    pub show_motion: bool,
    /// Empty: moments picked over its length.
    pub times: Vec<f32>,
    pub view: Option<String>,
}

/// What `render_effect` films: `code` run on the client of a scratch copy
/// of the place, a picture at each of `times` (seconds, in order).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EffectShot {
    pub code: String,
    pub times: Vec<f32>,
    /// An eye and the point it looks at; the player's own camera without.
    pub camera: Option<([f32; 3], [f32; 3])>,
    /// A plain floor in place of everything in `Workspace`.
    pub empty: bool,
}

/// What a snapshot tool asks the shell for. A snapshot is named by its id
/// or its name.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SnapshotJob {
    Take { name: Option<String> },
    Restore(String),
    List,
    Delete(String),
}

/// MCP `content` blocks, or the error text (answered with `isError: true`).
pub(crate) type JobOutcome = Result<Vec<serde_json::Value>, String>;

/// Runs over a copy of what it reads, so the editor stays responsive however
/// long it takes, and the place can change meanwhile.
pub(crate) type Deferred = Box<dyn FnOnce() -> Result<serde_json::Value, String> + Send>;

/// Fetches what an `insert_asset` call adds; nothing in the place changes
/// until the shell grafts its [`Insertion`] on the UI thread.
pub(crate) type Inserting = Box<dyn FnOnce() -> Result<Insertion, String> + Send>;

impl<'a> Session<'a> {
    pub(crate) fn new(dom: &'a WeakDom, properties: &'a Properties, studio: &'a Studio) -> Self {
        Session {
            dom,
            properties,
            studio,
            planned: None,
            deferred: None,
            client: None,
            server: None,
            job: None,
            play: None,
            inserting: None,
            selection: Vec::new(),
            permissions: None,
        }
    }
}

/// One running editor, as `list_roblox_studios` and `get_studio_state`
/// describe it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Studio {
    pub(crate) id: String,
    /// The place file's name, such as `Lobby.rbxl`, as the window title
    /// shows it.
    pub(crate) name: String,
    /// Only a place linked to Roblox has one.
    pub(crate) place_id: Option<u64>,
    pub(crate) play: PlayState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlayState {
    Edit,
    Starting,
    Playing,
    /// A running playtest's own tree is shown in the editor. Tools still read
    /// the edited place, but nothing may write to it until the view returns.
    ShowingLive,
    /// Run: the server alone runs, shown in the editor, no player.
    Run,
}

impl PlayState {
    pub(crate) fn label(self) -> &'static str {
        match self {
            PlayState::Edit => "Edit",
            PlayState::Starting => "Starting",
            PlayState::Playing | PlayState::ShowingLive => "Play",
            PlayState::Run => "Run",
        }
    }

    /// The editor shows the running game's own tree, so nothing may write
    /// to the edited place.
    pub(crate) fn shows_live(self) -> bool {
        matches!(self, PlayState::ShowingLive | PlayState::Run)
    }
}

/// How many tools `tools/list` answers with.
#[cfg(test)]
pub(crate) fn tool_count() -> usize {
    tools::list().as_array().map_or(0, Vec::len)
}

/// Where every running editor says how to reach it, one file each.
pub(crate) fn endpoint_dir() -> Option<PathBuf> {
    crate::settings::default_config_dir().map(|dir| dir.join("mcp"))
}
