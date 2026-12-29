//! The game services a Local Run server keeps beyond its scripts:
//! DataStoreService (a per-place store on disk), MemoryStoreService,
//! MessagingService (between every server of the run), HttpService's
//! requests, MarketplaceService's test purchases, TeleportService's
//! reloads, badges, the social and policy lookups, localization, text
//! filtering and measuring, and the prompts the editor answers with its
//! own dialogs.
//!
//! Each service's rules live in its own Luau module (`services/*.luau`,
//! our own, from the creator docs and the goldens); this file is their
//! host: the store, the message bus shared by a universe's servers, the
//! requests made off the script thread, and the purchase prompts handed to
//! the editor.

mod memory;
mod prompts;
mod shared;
pub(crate) mod shop;
pub(crate) mod snapshot;
mod store;
mod stream;
mod web;
mod writer;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};

use mlua::{AnyUserData, Function, IntoLua, Lua, MultiValue, Result, Table, Value};
use rbx_dom::{Ref, Variant};

use crate::ctx::Ctx;
use crate::engine::events::instance_key;
use crate::engine::scheduler::{self, AwaitId};
use crate::engine::signal::{self, LuaSignal};
use crate::engine::{engine, json};
use crate::instance::LuaInstance;
use crate::plugin::http::{self, HttpRequest};

use super::pathfinding::PathRequest;
pub use shared::{check_stores, save_stores, settle_stores, stores_mention};
use shared::{lock, universe, Universe};
pub use writer::{TextAnswer, TextAsk, TextModel};

type PathArgs = (f64, f64, f64, f64, f64, f64, f64, bool, f64, Table);

/// How a run's services are set up.
#[derive(Clone, Debug)]
pub struct Services {
    /// Servers with the same universe key share DataStores, ownership and
    /// MessagingService; `None` keeps them to this VM.
    pub universe: Option<String>,
    /// The place's DataStores on disk (a JSON file); `None` for memory
    /// only, empty every run.
    pub data_file: Option<PathBuf>,
    /// This is one of several rooms in a server program that runs for
    /// months: MemoryStores are shared like DataStores, both are written by
    /// [`save_stores`] instead of on every change, and old versions go as
    /// they do on Roblox.
    pub rooms: bool,
    /// Studio's "Enable Studio Access to API Services": DataStore calls
    /// fail as Studio's do when it's off.
    pub api_access: bool,
    /// Where `GetProductInfo` answers are kept for offline runs.
    pub cache_dir: Option<PathBuf>,
    /// Places a teleport reloads into besides the running place itself
    /// (local files the editor maps to place ids).
    pub teleport_places: Vec<i64>,
    pub teleports: Teleports,
    /// `game.JobId` and `game.PrivateServerId`, for a room of a server.
    pub job: (String, String),
    /// What each player arrived with from the teleport that started this
    /// run, by user id.
    pub arrivals: HashMap<i64, Arrival>,
    /// What the clients report themselves as.
    pub device: Device,
    /// `game.PlaceId` and `game.GameId`: the published place the run plays
    /// (0 for a file that isn't one, as in Studio), which scripts check to
    /// tell their own game from a copy.
    pub place_id: i64,
    pub game_id: i64,
    /// The experience's real DataStores, for a published place run online
    /// with API access on, as Studio's Play has them; `None` keeps them in
    /// `data_file`.
    pub live: Option<Arc<dyn LiveData>>,
    /// Group membership and inventory ownership are asked of the web for
    /// real users, as on Roblox; off, everyone is a guest owning nothing
    /// (headless tests stay hermetic).
    pub web_lookups: bool,
    /// Where `AssetService:LoadAssetAsync` and `InsertService:LoadAsset`
    /// download models from; `None` fails them as an offline run would.
    pub assets: Option<Arc<dyn AssetSource>>,
    /// The editor's Roblox web sign-in, for what only a signed-in user may
    /// read (their friends); `None` answers as Studio's test players do.
    pub web_session: Option<WebSession>,
    /// Studio's local secrets for `HttpService:GetSecret`: name → (value,
    /// the domain it may be sent to).
    pub secrets: HashMap<String, (String, String)>,
    /// Whose assets the place may open as editables; `None` skips the
    /// check.
    pub asset_owners: Option<Arc<dyn AssetOwners>>,
    /// Who answers `TextGenerator:GenerateTextAsync`; `None` fails it.
    pub text: Option<Arc<dyn TextModel>>,
    /// The shop of a game exported as an app, whose receipts come from
    /// whoever talks to the phone's store; `None` for Local Run's test
    /// purchases.
    pub shop: Option<Arc<shop::ShopFront>>,
}

/// The users and groups whose assets `CreateEditableMeshAsync` and
/// `CreateEditableImageAsync` may load.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Creators {
    pub users: Vec<u64>,
    pub groups: Vec<u64>,
}

/// Works out [`Creators`] for the experience `universe` (0 for a place
/// that isn't published). Called off the UI thread, from the script's
/// own async call; `Err` when they can't be known (offline with nothing
/// remembered).
pub trait AssetOwners: Send + Sync + std::fmt::Debug {
    fn owners(&self, universe: u64) -> std::result::Result<Creators, String>;

    /// Whether the signed-in user has asset `id` in their inventory, which
    /// lets the place load a model someone else made. `None` when it can't
    /// be known.
    fn owns(&self, _id: u64) -> Option<bool> {
        None
    }
}

impl AssetOwners for Creators {
    fn owners(&self, _universe: u64) -> std::result::Result<Creators, String> {
        Ok(self.clone())
    }
}

/// A model asset's file (binary or XML), by id. Called off the script
/// thread.
pub trait AssetSource: Send + Sync + std::fmt::Debug {
    fn fetch(&self, id: u64) -> std::result::Result<Vec<u8>, String>;

    /// Gets `content` (a content string) ready, as
    /// `ContentProvider:PreloadAsync` asks; the error says why it can't be.
    fn preload(&self, _content: &str) -> std::result::Result<(), String> {
        Ok(())
    }

    /// An `rbxthumb://` thumbnail's image (`spec` is the part after the
    /// scheme).
    fn fetch_thumb(&self, _spec: &str) -> std::result::Result<Vec<u8>, String> {
        Err("thumbnails aren't available here".to_owned())
    }

    /// Works out ahead what a `MeshPart` made from this mesh, at `size`,
    /// collides as, on the calling thread: the one that loaded it.
    fn warm_mesh(
        &self,
        _vertices: Vec<[f32; 3]>,
        _triangles: Vec<[u32; 3]>,
        _size: [f32; 3],
        _fidelity: &str,
    ) {
    }

    /// The same for the parts of a model about to be copied into the game.
    fn warm_model(&self, _model: &rbx_dom::WeakDom) {}
}

/// The editor's signed-in reads, done by the editor so a run never holds
/// the sign-in: the engine, its scripts and plugins only see answers.
pub trait SignedWeb: Send + Sync {
    /// `GET url` as the signed-in user: the status and the body.
    fn get(&self, url: &str) -> std::result::Result<(u16, String), String>;
}

/// The editor's sign-in as a run may use it, through [`SignedWeb`].
#[derive(Clone)]
pub struct WebSession(pub Arc<dyn SignedWeb>);

impl PartialEq for WebSession {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for WebSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WebSession(..)")
    }
}

/// A run's live web data: each `DataStoreService` storage call (`op` is
/// `get`, `put`, `remove`, `versions`, `version`, `version_at`,
/// `remove_version`, `keys`, `stores` or `entries`, with the local store's
/// arguments), each `MemoryStoreService` sorted map and queue call
/// (`map_get`, `map_set`, `map_remove`, `map_list`, `queue_add`,
/// `queue_read`, `queue_remove`) and MessagingService's `publish`,
/// answered as the local store answers it, as JSON, or with the error
/// message the script sees. Called off the script thread.
pub trait LiveData: Send + Sync + std::fmt::Debug {
    fn call(
        &self,
        op: &str,
        args: &[serde_json::Value],
    ) -> std::result::Result<serde_json::Value, String>;

    /// Writes stay in the run (the guard for games that must not change):
    /// queues and messages then stay local altogether.
    fn read_only(&self) -> bool {
        false
    }
}

/// Where a run's teleports can go, besides [`Services::teleport_places`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Teleports {
    /// Back into the running place: the editor starts it again.
    #[default]
    LocalRun,
    /// Into another room of the server program, which has the one place.
    Rooms,
    /// Nowhere: an exported game outside a server.
    Nowhere,
}

impl Teleports {
    /// Why there's no going to `place` from the place `here`.
    fn refuse(self, place: i64, here: i64) -> Option<String> {
        match self {
            Teleports::LocalRun if place == here => None,
            Teleports::LocalRun => Some(format!(
                "Local Run can only teleport into this place or a place file mapped to place \
                 {place} in its Local Run settings"
            )),
            Teleports::Rooms if place == here => None,
            Teleports::Rooms => Some(format!(
                "Place {place} isn't on this server: it runs one place, and teleports move \
                 players between the rooms of that one"
            )),
            Teleports::Nowhere => Some(
                "An exported game only teleports players when it runs on its own server".to_owned(),
            ),
        }
    }
}

/// A player's arrival from a teleport.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arrival {
    /// `TeleportData`, as JSON.
    pub data: Option<String>,
    /// The place they left.
    pub source_place: i64,
    /// The teleport GUI they brought, unparented in their client's
    /// DataModel.
    pub gui: Option<Ref>,
}

/// The player's own settings (`UserGameSettings`, and what the Escape
/// menu sets on `GuiService` and the player), as the editor keeps them.
#[derive(Clone, Debug, PartialEq)]
pub struct UserSettings {
    /// `Enum.ComputerCameraMovementMode`.
    pub camera_mode: u32,
    /// `Enum.ComputerMovementMode`.
    pub movement_mode: u32,
    /// Shift Lock Switch on: `ControlMode` MouseLockSwitch, else Classic.
    pub shift_lock_switch: bool,
    pub mouse_sensitivity: f32,
    pub camera_inverted: bool,
    /// `SavedQualityLevel`: 0 Automatic, else 1 to 10.
    pub saved_quality: u32,
    /// The level the renderer draws at, 1 to 10 (`GraphicsQualityLevel`).
    pub quality: u32,
    pub master_volume: f32,
    pub fullscreen: bool,
    pub performance_stats: bool,
    pub player_names: bool,
    pub badge_visible: bool,
    pub haptics: bool,
    /// `UiNavigationKeyBindEnabled`: `\` enters and leaves UI navigation.
    pub ui_navigation: bool,
    /// `Enum.PreferredTextSize`.
    pub text_size: u32,
    /// `GuiService.PreferredTransparency`.
    pub transparency: f32,
    pub reduced_motion: bool,
    /// The game's language for this player (`Player.LocaleId`); empty
    /// keeps the player's own.
    pub locale: String,
}

impl Default for UserSettings {
    /// A fresh install's.
    fn default() -> Self {
        UserSettings {
            camera_mode: 0,
            movement_mode: 0,
            shift_lock_switch: true,
            mouse_sensitivity: 0.2,
            camera_inverted: false,
            saved_quality: 0,
            quality: 5,
            master_volume: 0.8,
            fullscreen: false,
            performance_stats: false,
            player_names: true,
            badge_visible: true,
            haptics: true,
            ui_navigation: true,
            text_size: 1,
            transparency: 1.0,
            reduced_motion: false,
            locale: String::new(),
        }
    }
}

impl UserSettings {
    /// The `UserGameSettings` properties these set, as stored.
    pub fn game_settings(&self) -> Vec<(&'static str, rbx_dom::Variant)> {
        use rbx_dom::Variant;
        vec![
            (
                "ComputerCameraMovementMode",
                Variant::Enum(self.camera_mode),
            ),
            ("ComputerMovementMode", Variant::Enum(self.movement_mode)),
            (
                "ControlMode",
                Variant::Enum(u32::from(self.shift_lock_switch)),
            ),
            ("MouseSensitivity", Variant::Float32(self.mouse_sensitivity)),
            ("CameraYInverted", Variant::Bool(self.camera_inverted)),
            ("SavedQualityLevel", Variant::Enum(self.saved_quality)),
            ("GraphicsQualityLevel", Variant::Int32(self.quality as i32)),
            ("MasterVolume", Variant::Float32(self.master_volume)),
            ("Fullscreen", Variant::Bool(self.fullscreen)),
            (
                "PerformanceStatsVisible",
                Variant::Bool(self.performance_stats),
            ),
            ("PlayerNamesEnabled", Variant::Bool(self.player_names)),
            ("BadgeVisible", Variant::Bool(self.badge_visible)),
            (
                "UiNavigationKeyBindEnabled",
                Variant::Bool(self.ui_navigation),
            ),
        ]
    }

    /// The `GuiService` properties these set.
    pub fn gui_service(&self) -> Vec<(&'static str, rbx_dom::Variant)> {
        use rbx_dom::Variant;
        vec![
            ("PreferredTextSize", Variant::Enum(self.text_size)),
            ("PreferredTransparency", Variant::Float32(self.transparency)),
            ("ReducedMotionEnabled", Variant::Bool(self.reduced_motion)),
        ]
    }
}

/// The input a client has (`UserInputService.*Enabled`); touch also gives
/// ContextActionService its on-screen buttons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Device {
    pub touch: bool,
    pub keyboard: bool,
    pub mouse: bool,
    pub gamepad: bool,
}

impl Default for Device {
    /// A desktop's.
    fn default() -> Self {
        Device {
            touch: false,
            keyboard: true,
            mouse: true,
            gamepad: false,
        }
    }
}

/// `Player:RequestStreamAroundAsync(position)` on the server: the session
/// streams the area in for `player`'s client, then calls
/// [`crate::server::ServerVm::stream_request_done`] with `id`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamRequest {
    pub id: u64,
    pub player: Ref,
    pub position: [f32; 3],
}

/// The streaming state scripts reach: requests in flight, the players
/// each `PersistentPerPlayer` model is persistent for, and the parts each
/// player's `AddReplicationFocus` added.
#[derive(Default)]
struct Streaming {
    next: u64,
    requests: Vec<StreamRequest>,
    done: std::collections::HashSet<u64>,
    persistent: HashMap<Ref, Vec<Ref>>,
    foci: HashMap<Ref, Vec<Ref>>,
}

/// A teleport a script asked for into a place this run can reload into.
#[derive(Clone, Debug, PartialEq)]
pub struct TeleportRequest {
    pub players: Vec<Ref>,
    pub place: i64,
    /// `TeleportData`, as JSON.
    pub data: Option<String>,
    /// The reserved server's access code, for `TeleportToPrivateServer`
    /// and options with `ReservedServerAccessCode`.
    pub reserved: Option<String>,
    /// The teleport GUI (`SetTeleportGui`, or the call's own), in the
    /// asking peer's DataModel.
    pub gui: Option<Ref>,
}

/// A toast the core GUI shows: an awarded badge, a stand-in's word on a
/// prompt Local Run can't honour. `player` `None` for whoever's viewed.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub player: Option<Ref>,
    pub title: String,
    pub text: String,
}

/// Measures GUI text: (text, size, font, wrap width) to (width, height) in
/// pixels.
pub type TextMeasure = dyn Fn(&str, f32, TextFont, Option<f32>) -> [f32; 2] + Send + Sync;

/// A `Font`: its family's asset reference (empty for none), weight and
/// whether it's italic.
pub type TextFont<'a> = (&'a str, u16, bool);

static MEASURE: LazyLock<Mutex<Option<Arc<TextMeasure>>>> = LazyLock::new(Mutex::default);

/// What `TextService` measures with; until set, a coarse estimate.
pub fn set_text_measure(measure: Arc<TextMeasure>) {
    *MEASURE.lock().unwrap_or_else(|e| e.into_inner()) = Some(measure);
}

/// `text` measured with what [`set_text_measure`] set, or the coarse estimate.
pub fn measure_text(text: &str, size: f32, font: TextFont, width: Option<f32>) -> [f32; 2] {
    let measure = MEASURE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    match measure {
        Some(measure) => measure(text, size, font, width),
        None => crate::plugin::world::text_size(text, size, width.unwrap_or(0.0)),
    }
}

impl Default for Services {
    /// A live server's: API access on, memory only.
    fn default() -> Self {
        Services {
            universe: None,
            data_file: None,
            rooms: false,
            api_access: true,
            cache_dir: None,
            teleport_places: Vec::new(),
            teleports: Teleports::default(),
            job: Default::default(),
            arrivals: HashMap::new(),
            device: Device::default(),
            place_id: 0,
            game_id: 0,
            live: None,
            web_lookups: false,
            assets: None,
            web_session: None,
            secrets: HashMap::new(),
            asset_owners: None,
            text: None,
            shop: None,
        }
    }
}

/// A prompt a script asked for, for the editor to show its own dialog:
/// `kind` is a test purchase's `Asset`, `Product`, `GamePass`, `Bundle` or
/// `Subscription`, or `<Service>.<Method>` for the other prompts
/// (`AvatarEditorService.PromptSaveAvatar`, `GroupService.PromptJoinAsync`).
#[derive(Clone, Debug, PartialEq)]
pub struct PurchasePrompt {
    pub kind: String,
    pub player: Ref,
    pub id: i64,
    /// A subscription's id (`EXP-...`), empty for the rest.
    pub subscription: String,
}

/// Messages kept for servers that haven't polled yet.
const BUS_KEEP: usize = 1024;

type Finished = Arc<Mutex<Vec<(AwaitId, std::result::Result<serde_json::Value, String>)>>>;

/// One VM's side of the services.
pub(crate) struct Runtime {
    pub(crate) config: RefCell<Services>,
    universe: RefCell<Arc<Universe>>,
    /// The next message number this VM hasn't delivered.
    cursor: Cell<u64>,
    prompts: RefCell<Vec<PurchasePrompt>>,
    /// The shop's receipts the game's scripts granted.
    granted: RefCell<Vec<String>>,
    teleports: RefCell<Vec<TeleportRequest>>,
    notices: RefCell<Vec<Notice>>,
    streaming: RefCell<Streaming>,
    finished: Finished,
    /// What the run's web stream clients heard, and how to talk to them.
    streams: stream::Inbox,
    stream_out: RefCell<HashMap<u32, std::sync::mpsc::Sender<stream::Out>>>,
    client: Rc<Cell<bool>>,
    pub(super) physics: Rc<dyn super::Physics>,
    /// Web service requests made, by kind (see `ServerVm::web_requests`).
    pub(super) requests: RefCell<std::collections::BTreeMap<String, u64>>,
    /// For the drag packets a client sends its server.
    remotes: super::remote::Shared,
    /// The round trip to the server, seconds (`Player:GetNetworkPing()`).
    pub(crate) ping: Cell<f64>,
    /// The same per player, for those on machines of their own.
    pub(crate) pings: RefCell<HashMap<Ref, f64>>,
    /// The player's own settings (`UserSettings()`).
    pub(crate) user: RefCell<UserSettings>,
}

/// A model asset's file as read, or why it couldn't be.
type Downloaded = std::result::Result<rbx_dom::WeakDom, String>;

/// A model file as a DOM.
fn read_model(bytes: &[u8]) -> Downloaded {
    if bytes.starts_with(b"<roblox!") {
        return rbx_binary::deserialize(bytes).map_err(|e| e.to_string());
    }
    std::str::from_utf8(bytes)
        .map_err(|e| e.to_string())
        .and_then(|text| rbx_xml::deserialize(text).map_err(|e| e.to_string()))
}

/// Downloaded model assets waiting to be copied into the game.
static DOWNLOADS: LazyLock<Mutex<HashMap<u64, Downloaded>>> = LazyLock::new(Mutex::default);

static PRODUCT_INFO: LazyLock<Mutex<HashMap<String, serde_json::Value>>> =
    LazyLock::new(Mutex::default);

impl Runtime {
    pub(crate) fn new(
        client: Rc<Cell<bool>>,
        physics: Rc<dyn super::Physics>,
        remotes: super::remote::Shared,
    ) -> Rc<Runtime> {
        let config = Services::default();
        let universe = universe(&config);
        let cursor = universe.bus.lock().map(|b| b.next).unwrap_or(0);
        Rc::new(Runtime {
            config: RefCell::new(config),
            universe: RefCell::new(universe),
            cursor: Cell::new(cursor),
            prompts: RefCell::default(),
            granted: RefCell::default(),
            teleports: RefCell::default(),
            notices: RefCell::default(),
            streaming: RefCell::default(),
            finished: Arc::default(),
            streams: Arc::default(),
            stream_out: RefCell::default(),
            client,
            physics,
            requests: RefCell::default(),
            remotes,
            ping: Cell::new(0.0),
            pings: RefCell::default(),
            user: RefCell::default(),
        })
    }

    pub(crate) fn configure(&self, config: Services) {
        let universe = universe(&config);
        self.cursor
            .set(universe.bus.lock().map(|b| b.next).unwrap_or(0));
        *self.universe.borrow_mut() = universe;
        *self.config.borrow_mut() = config;
    }

    pub(crate) fn arrives(&self, user: i64, arrival: Option<Arrival>) {
        let arrivals = &mut self.config.borrow_mut().arrivals;
        match arrival {
            Some(arrival) => arrivals.insert(user, arrival),
            None => arrivals.remove(&user),
        };
    }

    pub(crate) fn take_prompts(&self) -> Vec<PurchasePrompt> {
        std::mem::take(&mut self.prompts.borrow_mut())
    }

    pub(crate) fn take_granted(&self) -> Vec<String> {
        std::mem::take(&mut self.granted.borrow_mut())
    }

    pub(crate) fn take_teleports(&self) -> Vec<TeleportRequest> {
        std::mem::take(&mut self.teleports.borrow_mut())
    }

    pub(crate) fn take_notices(&self) -> Vec<Notice> {
        std::mem::take(&mut self.notices.borrow_mut())
    }

    pub(crate) fn take_stream_requests(&self) -> Vec<StreamRequest> {
        std::mem::take(&mut self.streaming.borrow_mut().requests)
    }

    pub(crate) fn stream_request_done(&self, id: u64) {
        self.streaming.borrow_mut().done.insert(id);
    }

    pub(crate) fn replication_foci(&self, player: Ref) -> Vec<Ref> {
        self.streaming
            .borrow()
            .foci
            .get(&player)
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn persistent_players(&self, model: Ref) -> Vec<Ref> {
        self.streaming
            .borrow()
            .persistent
            .get(&model)
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn place(&self) -> (i64, i64) {
        let config = self.config.borrow();
        (config.place_id, config.game_id)
    }

    pub(crate) fn job(&self) -> (String, String) {
        self.config.borrow().job.clone()
    }

    pub(crate) fn device(&self) -> Device {
        self.config.borrow().device
    }

    fn data<R>(&self, f: impl FnOnce(&mut store::Data) -> R) -> R {
        let universe = self.universe.borrow().clone();
        let mut data = universe.data.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut data)
    }
}

const MODULES: &[(&str, &str)] = &[
    ("DataStoreService", include_str!("services/datastore.luau")),
    (
        "MemoryStoreService",
        include_str!("services/memorystore.luau"),
    ),
    ("MessagingService", include_str!("services/messaging.luau")),
    (
        "MarketplaceService",
        include_str!("services/marketplace.luau"),
    ),
    ("HttpService", include_str!("services/http.luau")),
    (
        "PathfindingService",
        include_str!("services/pathfinding.luau"),
    ),
    ("Helpers", include_str!("services/helpers.luau")),
    ("TeleportService", include_str!("services/teleport.luau")),
    ("BadgeService", include_str!("services/badges.luau")),
    ("Social", include_str!("services/social.luau")),
    ("Text", include_str!("services/text.luau")),
    (
        "LocalizationService",
        include_str!("services/localization.luau"),
    ),
    ("GuiService", include_str!("services/gui.luau")),
    ("Audio", include_str!("services/audio.luau")),
    ("Drag", include_str!("services/drag.luau")),
    ("InputActions", include_str!("services/input_actions.luau")),
    ("Prompts", include_str!("services/prompts.luau")),
    ("Web", include_str!("services/web.luau")),
    ("World", include_str!("services/world.luau")),
    ("Media", include_str!("services/media.luau")),
    ("GuiObjects", include_str!("services/gui_objects.luau")),
    ("Avatar", include_str!("services/avatar.luau")),
    ("Animation", include_str!("services/animation.luau")),
    ("Writer", include_str!("services/writer.luau")),
];

/// The module that answers `class`.
fn module_of(class: &str) -> Option<&'static str> {
    Some(match class {
        "DataStoreService"
        | "GlobalDataStore"
        | "DataStore"
        | "OrderedDataStore"
        | "DataStoreKeyInfo"
        | "DataStorePages"
        | "DataStoreKeyPages"
        | "DataStoreVersionPages"
        | "DataStoreListingPages"
        | "DataStoreKey"
        | "DataStoreObjectVersionInfo"
        | "DataStoreInfo"
        | "DataStoreSetOptions"
        | "DataStoreIncrementOptions"
        | "DataStoreOptions" => "DataStoreService",
        "MemoryStoreService"
        | "MemoryStoreSortedMap"
        | "MemoryStoreHashMap"
        | "MemoryStoreQueue"
        | "MemoryStoreHashMapPages" => "MemoryStoreService",
        "MessagingService" => "MessagingService",
        "MarketplaceService" => "MarketplaceService",
        "HttpService" => "HttpService",
        "PathfindingService" | "Path" => "PathfindingService",
        "Debris" | "EncodingService" | "Players" | "Player" | "RunService" | "ContentProvider"
        | "ReplicatedFirst" | "UserSettings" | "UserGameSettings" | "PlayerScripts"
        | "ScriptContext" => "Helpers",
        "TeleportService" | "TeleportOptions" | "TeleportAsyncResult" => "TeleportService",
        "WebStreamClient" => "HttpService",
        "BadgeService" => "BadgeService",
        "GroupService"
        | "UserService"
        | "SocialService"
        | "PolicyService"
        | "AvatarEditorService"
        | "VoiceChatService" => "Social",
        "TextService" | "TextFilterResult" | "Chat" => "Text",
        "LocalizationService" | "LocalizationTable" | "Translator" => "LocalizationService",
        "GuiService" => "GuiService",
        "TextGenerator" => "Writer",
        "AudioEmitter" | "AudioListener" | "AudioDeviceInput" | "AudioRecorder" => "Audio",
        "SoundService" | "VRService" | "HapticService" | "VideoService" | "VideoPlayer" => "Media",
        "UIPageLayout" => "GuiObjects",
        "DragDetector" | "UIDragDetector" | "ClickDetector" | "Camera" | "PlayerMouse" => "Drag",
        "InputAction" | "InputBinding" | "InputContext" => "InputActions",
        "ProximityPromptService" | "ProximityPrompt" => "Prompts",
        "AssetService"
        | "InsertService"
        | "AnalyticsService"
        | "ExperienceNotificationService"
        | "CommerceService"
        | "ConfigService"
        | "ConfigSnapshot"
        | "MatchmakingService"
        | "StandardPages"
        | "FriendPages"
        | "AudioPages" => "Web",
        "Humanoid"
        | "HumanoidDescription"
        | "AccessoryDescription"
        | "AvatarCreationService"
        | "Teams"
        | "BanHistoryPages"
        | "OutfitPages"
        | "InventoryPages"
        | "CatalogPages" => "Avatar",
        "KeyframeSequence"
        | "Keyframe"
        | "Pose"
        | "KeyframeSequenceProvider"
        | "AnimationClipProvider"
        | "Animator"
        | "AnimationTrack"
        | "HumanoidRigDescription"
        | "DigitsRigDescription"
        | "IKControl"
        | "AnimationNodeDefinition" => "Animation",
        _ => return None,
    })
}

/// The 3D world's members `services/world.luau` answers, by the class
/// that declares them.
const WORLD: &[(&str, &[&str])] = &[
    (
        "Workspace",
        &[
            "GetServerTimeNow",
            "GetRealPhysicsFPS",
            "GetPhysicsThrottling",
            "PGSIsEnabled",
            "JoinToOutsiders",
            "UnjoinFromOutsiders",
            "PersistentLoaded",
        ],
    ),
    ("WorldRoot", &["BulkMoveTo", "ArePartsTouchingOthers"]),
    (
        "BasePart",
        &[
            "GetClosestPointOnSurface",
            "Resize",
            "ResizeableFaces",
            "ResizeIncrement",
            "ExtentsSize",
            "ExtentsCFrame",
            "CurrentPhysicalProperties",
        ],
    ),
    (
        "Model",
        &[
            "GetScale",
            "ScaleTo",
            "TranslateBy",
            "SetPrimaryPartCFrame",
            "GetPrimaryPartCFrame",
            "AddPersistentPlayer",
            "RemovePersistentPlayer",
            "GetPersistentPlayers",
        ],
    ),
    (
        "Camera",
        &[
            "GetPartsObscuringTarget",
            "ZoomToExtents",
            "GetRenderCFrame",
        ],
    ),
    ("Beam", &["SetTextureOffset"]),
    (
        "Terrain",
        &["GetMaterialSlot", "SetMaterialSlot", "ResetMaterialSlot"],
    ),
    (
        "Path2D",
        &[
            "GetBoundingRect",
            "GetControlPoint",
            "GetControlPoints",
            "GetLength",
            "GetMaxControlPoints",
            "GetPositionOnCurve",
            "GetPositionOnCurveArcLength",
            "GetTangentOnCurve",
            "GetTangentOnCurveArcLength",
            "InsertControlPoint",
            "RemoveControlPoint",
            "SetControlPoints",
            "UpdateControlPoint",
            "ControlPointChanged",
        ],
    ),
];

/// `class.key` when `services/world.luau` answers it.
pub(crate) fn world(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    ctx: &Ctx,
    referent: Ref,
    class: &str,
    key: &str,
) -> Result<Option<Value>> {
    let db = ctx.database();
    let ours = WORLD
        .iter()
        .any(|(base, keys)| keys.contains(&key) && db.is_subclass_of(class, base));
    if !ours {
        return Ok(None);
    }
    let (value, found, _): (Value, bool, Option<String>) = module(lua, runtime, "World")?
        .get::<Function>("member")?
        .call((class, referent.value(), key))?;
    Ok(found.then_some(value))
}

/// The module asked first for a class another module answers the rest of:
/// the avatar members of Players, Player and AvatarEditorService.
fn overlay_of(class: &str) -> Option<&'static str> {
    matches!(class, "Players" | "Player" | "AvatarEditorService").then_some("Avatar")
}

/// Services only a server has.
const SERVER_ONLY: &[&str] = &["DataStoreService", "MemoryStoreService", "MessagingService"];

/// Members only a client's module answers; the server's read as the
/// engine's own (`GetGuiInset` on a server, say).
fn client_only(name: &str) -> bool {
    name == "GuiService"
}

fn now_ms(lua: &Lua) -> i64 {
    (crate::tape::clock(lua, crate::tape::epoch) * 1000.0) as i64
}

fn registry_key(name: &str) -> String {
    format!("rbxn.server.services.{name}")
}

fn loaded(lua: &Lua, name: &str) -> Result<Option<Table>> {
    lua.named_registry_value::<Option<Table>>(&registry_key(name))
}

pub(super) fn module(lua: &Lua, runtime: &Rc<Runtime>, name: &str) -> Result<Table> {
    if let Some(module) = loaded(lua, name)? {
        return Ok(module);
    }
    let source = MODULES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, s)| *s)
        .ok_or_else(|| mlua::Error::runtime(format!("no module {name}")))?;
    let module: Table = lua
        .load(source)
        .set_name(format!("={name}"))
        .call(host(lua, runtime)?)?;
    lua.set_named_registry_value(&registry_key(name), module.clone())?;
    Ok(module)
}

/// The GuiObject classes, for their legacy tween methods.
const GUI_OBJECTS: &[&str] = &[
    "Frame",
    "ScrollingFrame",
    "TextLabel",
    "TextButton",
    "TextBox",
    "ImageLabel",
    "ImageButton",
    "ViewportFrame",
    "CanvasGroup",
    "VideoFrame",
];

/// `class.key` for the services here, `None` for anything else.
pub(crate) fn member(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    referent: Ref,
    class: &str,
    key: &str,
) -> Result<Option<Value>> {
    // `Player:GetMouse()` belongs with the cursor's other readers.
    let name = if class == "Player" && key == "GetMouse" {
        Some("Drag")
    } else if GUI_OBJECTS.contains(&class)
        && matches!(key, "TweenPosition" | "TweenSize" | "TweenSizeAndPosition")
    {
        Some("GuiService")
    } else if class == "ScrollingFrame"
        && matches!(key, "GetScrollVelocity" | "ResetScrollVelocity")
    {
        Some("GuiObjects")
    } else {
        module_of(class)
    };
    if let Some(first) = overlay_of(class) {
        if let Some(value) = ask(lua, runtime, first, referent, class, key)? {
            return Ok(Some(value));
        }
    }
    let Some(name) = name else {
        return Ok(None);
    };
    if client_only(name) && !runtime.client.get() {
        return Ok(None);
    }
    if runtime.client.get() && SERVER_ONLY.contains(&name) && class == name {
        let message = format!("{name} can't be accessed from the client");
        let f = lua.create_function(move |_, _: MultiValue| -> Result<()> {
            Err(mlua::Error::runtime(message.clone()))
        })?;
        return Ok(Some(Value::Function(f)));
    }
    ask(lua, runtime, name, referent, class, key)
}

/// `class.key` as module `name` answers it.
fn ask(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    name: &str,
    referent: Ref,
    class: &str,
    key: &str,
) -> Result<Option<Value>> {
    let (value, found, error): (Value, bool, Option<String>) = module(lua, runtime, name)?
        .get::<Function>("member")?
        .call((class, referent.value(), key))?;
    if let Some(message) = error {
        return Err(mlua::Error::runtime(message));
    }
    Ok(found.then_some(value))
}

/// What the services make of a write.
pub(crate) enum Write {
    /// Taken whole: nothing more to store.
    Taken,
    /// Stored as written, or as this value (a clamped `MaxDragAngle`).
    Store(Option<Value>),
}

/// A write the services take (`MarketplaceService.ProcessReceipt`, a
/// `DragDetector.Axis` kept as its `Orientation`), watch before it's stored
/// (`GuiService.SelectedObject`), or clamp.
pub(crate) fn set(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    referent: Ref,
    class: &str,
    key: &str,
    value: &Value,
) -> Result<Write> {
    let watched = match (class, key) {
        ("MarketplaceService", "ProcessReceipt") => true,
        ("GuiService", "SelectedObject") => runtime.client.get(),
        ("DragDetector" | "UIDragDetector", _) => true,
        ("InputAction", "Type") => true,
        ("Camera", "ProjectionType" | "DiagonalFieldOfView" | "MaxAxisFieldOfView") => true,
        _ => false,
    };
    let Some(name) = module_of(class).filter(|_| watched) else {
        return Ok(Write::Store(None));
    };
    let (taken, replacement): (bool, Value) =
        module(lua, runtime, name)?.get::<Function>("set")?.call((
            class,
            referent.value(),
            key,
            value.clone(),
        ))?;
    Ok(if taken {
        Write::Taken
    } else {
        Write::Store((!replacement.is_nil()).then_some(replacement))
    })
}

/// A client's input after its own bindings had it: the Input Action
/// System's contexts and the drag detectors hear it.
/// `processed` when the GUI or a bound action took it.
pub(crate) fn client_input(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    input: Value,
    processed: bool,
) -> Result<()> {
    for name in ["InputActions", "Drag", "Prompts"] {
        module(lua, runtime, name)?
            .get::<Function>("input")?
            .call::<()>((input.clone(), processed))?;
    }
    Ok(())
}

/// The `UserSettings()` global.
pub(crate) fn user_settings(lua: &Lua, runtime: &Rc<Runtime>) -> Result<Value> {
    module(lua, runtime, "Helpers")?
        .get::<Function>("UserSettings")?
        .call(())
}

/// A client's drag arriving at the server.
pub(crate) fn receive_drag(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    from: Option<Ref>,
    packet: super::remote::Packet,
) -> Result<()> {
    let super::remote::Packet::Drag {
        phase,
        detector,
        part,
        numbers,
    } = packet
    else {
        return Ok(());
    };
    let ctx = engine(lua).ctx.clone();
    let instance = |r: Option<Ref>| -> Result<Value> {
        match r.filter(|r| ctx.dom().get(*r).is_some()) {
            Some(r) => LuaInstance::new(r, ctx.clone()).into_lua(lua),
            None => Ok(Value::Nil),
        }
    };
    let prompt = ctx
        .dom()
        .get(detector)
        .is_some_and(|i| i.class() == "ProximityPrompt");
    let (player, detector, part) = (instance(from)?, instance(Some(detector))?, instance(part)?);
    if player.is_nil() || detector.is_nil() {
        return Ok(());
    }
    module(lua, runtime, if prompt { "Prompts" } else { "Drag" })?
        .get::<Function>("remote")?
        .call((player, phase, detector, part, numbers))
}

/// Once a frame: requests that finished resume their scripts, messages
/// any server published reach this one's subscribers.
pub(crate) fn poll(lua: &Lua, runtime: &Rc<Runtime>) -> Result<()> {
    if runtime.client.get() {
        module(lua, runtime, "Prompts")?
            .get::<Function>("step")?
            .call::<()>(())?;
    }
    let mut done = std::mem::take(&mut *runtime.finished.lock().unwrap_or_else(|e| e.into_inner()));
    if let Some(tape) = crate::tape::of(lua) {
        done = tape.poll(done);
    }
    for (id, result) in done {
        let values = match result {
            Ok(json) => {
                MultiValue::from_vec(vec![Value::Boolean(true), json::from_json(lua, &json)?])
            }
            Err(message) => MultiValue::from_vec(vec![
                Value::Boolean(false),
                Value::String(lua.create_string(&message)?),
            ]),
        };
        scheduler::resolve(lua, id, Ok(values))?;
    }
    let fresh: Vec<(u64, String, String, f64)> = {
        let universe = runtime.universe.borrow().clone();
        let bus = universe.bus.lock().unwrap_or_else(|e| e.into_inner());
        bus.messages
            .iter()
            .filter(|m| m.0 >= runtime.cursor.get())
            .cloned()
            .collect()
    };
    if let Some(last) = fresh.last() {
        runtime.cursor.set(last.0 + 1);
    }
    let heard = std::mem::take(&mut *runtime.streams.lock().unwrap_or_else(|e| e.into_inner()));
    if !heard.is_empty() {
        let deliver: Function = module(lua, runtime, "HttpService")?.get("stream_event")?;
        for (id, event) in heard {
            let (kind, code, text) = match event {
                stream::Event::Opened(code, headers) => ("Opened", code, headers),
                stream::Event::Message(text) => ("MessageReceived", 0, text),
                stream::Event::Error(code, text) => ("Error", code, text),
                stream::Event::Closed => {
                    runtime.stream_out.borrow_mut().remove(&id);
                    ("Closed", 0, String::new())
                }
            };
            deliver.call::<()>((id, kind, code, text))?;
        }
    }
    if fresh.is_empty() || runtime.client.get() {
        return Ok(());
    }
    if let Some(messaging) = loaded(lua, "MessagingService")? {
        let deliver: Function = messaging.get("deliver")?;
        for (_, topic, text, sent) in fresh {
            deliver.call::<()>((topic, text, sent))?;
        }
    }
    Ok(())
}

/// The editor's dialog closed on `prompt`: `bought` when the player
/// confirmed.
pub(crate) fn finished(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    prompt: &PurchasePrompt,
    bought: bool,
) -> Result<()> {
    let name = match prompt.kind.split_once('.') {
        Some((service, _)) => module_of(service).unwrap_or("MarketplaceService"),
        None => "MarketplaceService",
    };
    if loaded(lua, name)?.is_none() {
        return Ok(());
    }
    let ctx = engine(lua).ctx.clone();
    if ctx.dom().get(prompt.player).is_none() {
        return Ok(());
    }
    let player = LuaInstance::new(prompt.player, ctx).into_lua(lua)?;
    module(lua, runtime, name)?
        .get::<Function>("finished")?
        .call::<()>((
            prompt.kind.as_str(),
            player,
            prompt.id,
            bought,
            prompt.subscription.as_str(),
        ))
}

/// The emotes menu's pick: `humanoid` plays the emote `name` of its
/// description, as `PlayEmoteAsync` would, on a thread of its own.
pub(crate) fn play_emote(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    humanoid: Ref,
    name: &str,
) -> Result<()> {
    let ctx = engine(lua).ctx.clone();
    if ctx.dom().get(humanoid).is_none() {
        return Ok(());
    }
    let humanoid = LuaInstance::new(humanoid, ctx).into_lua(lua)?;
    module(lua, runtime, "Avatar")?
        .get::<Function>("playEmote")?
        .call::<()>((humanoid, name))
}

fn json_args(args: &MultiValue) -> Result<Vec<serde_json::Value>> {
    args.iter()
        .map(|value| match value {
            Value::Nil => Ok(serde_json::Value::Null),
            other => serde_json::from_str(&json::encode(other)?)
                .map_err(|e| mlua::Error::runtime(e.to_string())),
        })
        .collect()
}

fn entry_table(lua: &Lua, entry: Option<store::Entry>) -> Result<Value> {
    let Some(entry) = entry else {
        return Ok(Value::Nil);
    };
    let t = lua.create_table()?;
    t.set("value", entry.version.value)?;
    t.set("version", entry.version.id)?;
    t.set("created", entry.created)?;
    t.set("updated", entry.version.created)?;
    t.set("users", entry.version.users)?;
    t.set("meta", entry.version.meta)?;
    t.set("deleted", entry.version.deleted)?;
    Ok(Value::Table(t))
}

/// A request run off the script thread; its answer resumes the script at
/// the next [`poll`] as `(true, value)` or `(false, message)`. A replay
/// never sends it: the tape has its answer.
fn in_background(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    work: impl FnOnce() -> std::result::Result<serde_json::Value, String> + Send + 'static,
) -> AwaitId {
    if crate::tape::of(lua).is_some_and(|t| t.replaying()) {
        return scheduler::new_await(lua);
    }
    spawn_request(lua, runtime, work)
}

/// [`in_background`] for work a replay redoes here (it reads only the
/// tape), its answer taking the kept one's place.
fn in_background_again(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    work: impl FnOnce() -> std::result::Result<serde_json::Value, String> + Send + 'static,
) -> AwaitId {
    match crate::tape::of(lua).filter(|t| t.replaying()) {
        Some(tape) => {
            let id = scheduler::new_await(lua);
            tape.answer_here(id, work());
            id
        }
        None => spawn_request(lua, runtime, work),
    }
}

/// Where the engine's own calls (see `editable::prepare`) do their work.
#[derive(Clone)]
pub(crate) struct Background(Rc<Runtime>);

impl Background {
    pub(super) fn of(runtime: &Rc<Runtime>) -> Background {
        Background(runtime.clone())
    }

    /// [`in_background_again`].
    pub(crate) fn again(
        &self,
        lua: &Lua,
        work: impl FnOnce() -> std::result::Result<serde_json::Value, String> + Send + 'static,
    ) -> AwaitId {
        in_background_again(lua, &self.0, work)
    }
}

fn spawn_request(
    lua: &Lua,
    runtime: &Rc<Runtime>,
    work: impl FnOnce() -> std::result::Result<serde_json::Value, String> + Send + 'static,
) -> AwaitId {
    let id = scheduler::new_await(lua);
    let finished = runtime.finished.clone();
    std::thread::spawn(move || {
        let result = work();
        finished
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((id, result));
    });
    id
}

fn instance_id(value: &Value) -> Result<u32> {
    value
        .as_userdata()
        .and_then(|u| u.borrow::<LuaInstance>().ok())
        .map(|i| i.referent().value())
        .ok_or_else(|| mlua::Error::runtime("Instance expected"))
}

/// The table every module gets: what the Luau side can't do itself.
fn host(lua: &Lua, runtime: &Rc<Runtime>) -> Result<Table> {
    let host = lua.create_table()?;
    host.set(
        "clock",
        lua.create_function(|lua, ()| Ok(engine(lua).host.now()))?,
    )?;
    host.set("now_ms", lua.create_function(|lua, ()| Ok(now_ms(lua)))?)?;
    host.set(
        "epoch",
        lua.create_function(|lua, ()| Ok(crate::tape::clock(lua, crate::tape::epoch)))?,
    )?;
    // A number the DOM keeps that scripts can't name (`Model.Scale`, saved
    // as `ScaleFactor`).
    host.set(
        "raw_get",
        lua.create_function(|lua, (id, name): (u32, String)| {
            let ctx = engine(lua).ctx.clone();
            let dom = ctx.dom();
            Ok(
                match dom
                    .get(Ref::new(id))
                    .and_then(|i| i.properties().get(name.as_str()))
                {
                    Some(Variant::Float32(v)) => Some(f64::from(*v)),
                    Some(Variant::Float64(v)) => Some(*v),
                    _ => None,
                },
            )
        })?,
    )?;
    host.set(
        "raw_set",
        lua.create_function(|lua, (id, name, value): (u32, String, f32)| {
            let ctx = engine(lua).ctx.clone();
            let _ = ctx
                .dom_mut()
                .set_property(Ref::new(id), &name, Variant::Float32(value));
            Ok(())
        })?,
    )?;
    // A part's `CFrame` written as the engine moves it, firing `CFrame`
    // alone (`BulkMoveTo` with `FireCFrameChanged`).
    host.set(
        "place",
        lua.create_function(
            |lua, (id, frame): (u32, mlua::UserDataRef<crate::datatypes::cframe::LuaCFrame>)| {
                let ctx = engine(lua).ctx.clone();
                let referent = Ref::new(id);
                ctx.check_write(referent)?;
                ctx.dom_mut()
                    .set_property(referent, "CFrame", Variant::CFrame(frame.0))
                    .map_err(|error| mlua::Error::runtime(error.to_string()))?;
                crate::hooks::wrote(lua)
            },
        )?,
    )?;
    let r = runtime.clone();
    host.set(
        "count_request",
        lua.create_function(move |_, kind: String| {
            *r.requests.borrow_mut().entry(kind).or_default() += 1;
            Ok(())
        })?,
    )?;
    host.set(
        "fault",
        lua.create_function(|lua, method: String| {
            Ok(match super::faults::take(lua, &method) {
                Some(fault) => {
                    let (kind, seconds) = fault.parts();
                    (Some(kind), seconds)
                }
                None => (None, None),
            })
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "api_access",
        lua.create_function(move |_, ()| Ok(r.config.borrow().api_access))?,
    )?;
    let r = runtime.clone();
    host.set(
        "web_lookups",
        lua.create_function(move |_, ()| Ok(r.config.borrow().web_lookups))?,
    )?;
    let r = runtime.clone();
    host.set(
        "live",
        lua.create_function(move |_, ()| Ok(r.config.borrow().live.is_some()))?,
    )?;
    let r = runtime.clone();
    host.set(
        "live_read_only",
        lua.create_function(move |_, ()| {
            Ok(r.config
                .borrow()
                .live
                .as_ref()
                .is_some_and(|l| l.read_only()))
        })?,
    )?;
    let r = runtime.clone();
    let live = lua.create_function(move |lua, (op, args): (String, MultiValue)| {
        let args = json_args(&args)?;
        let store = r.config.borrow().live.clone();
        Ok(in_background(lua, &r, move || match store {
            Some(store) => store.call(&op, &args),
            None => Err("DataStores are not live".into()),
        }))
    })?;
    host.set("ds_live", checked(lua, scheduler::yielding(lua, live)?)?)?;
    host.set(
        "chat_rule",
        lua.create_function(|lua, ()| super::own::chat_rule(lua))?,
    )?;
    host.set(
        "orthographic",
        lua.create_function(|_, ()| {
            Ok(crate::ORTHOGRAPHIC_CAMERA.load(std::sync::atomic::Ordering::Relaxed))
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "server",
        lua.create_function(move |_, ()| Ok(!r.client.get()))?,
    )?;
    host.set(
        "http_enabled",
        lua.create_function(|lua, ()| {
            let ctx = engine(lua).ctx.clone();
            let dom = ctx.dom();
            let enabled = dom
                .root_refs()
                .iter()
                .filter_map(|r| dom.get(*r))
                .find(|i| i.class() == "HttpService")
                .and_then(|i| i.properties().get("HttpEnabled").cloned());
            Ok(matches!(enabled, Some(Variant::Bool(true))))
        })?,
    )?;
    host.set(
        "new",
        lua.create_function(|lua, (class, name): (String, String)| {
            let ctx = engine(lua).ctx.clone();
            let referent = ctx.dom_mut().new_instance(&class, &name, None);
            // Parented to nothing, as Instance.new's: not a root of the place.
            ctx.dom_mut().unparent(referent);
            let object = LuaInstance::new(referent, ctx).into_lua(lua)?;
            Ok((object, referent.value()))
        })?,
    )?;
    host.set(
        "id",
        lua.create_function(|_, value: Value| instance_id(&value))?,
    )?;
    // ProximityPrompts that may be within reach of a point (see
    // `services/prompts.rs`).
    host.set(
        "prompts_near",
        lua.create_function(|lua, (ids, x, y, z): (Vec<u32>, f64, f64, f64)| {
            let ctx = engine(lua).ctx.clone();
            let dom = ctx.dom();
            Ok(prompts::near(&dom, ctx.database(), &ids, [x, y, z]))
        })?,
    )?;
    // A property only the engine writes (`UIPageLayout.CurrentPage`).
    host.set(
        "set_engine",
        lua.create_function(|lua, (id, name, value): (u32, String, Value)| {
            let ctx = engine(lua).ctx.clone();
            let referent = Ref::new(id);
            let kind = {
                let dom = ctx.dom();
                dom.get(referent).and_then(|i| {
                    ctx.database()
                        .resolve_property(i.class(), &name)
                        .map(|d| d.value_type.clone())
                })
            };
            let Some(kind) = kind else {
                return Err(mlua::Error::runtime(format!("no property {name}")));
            };
            if value.is_nil() {
                let _ = ctx.dom_mut().remove_property(referent, &name);
                return Ok(());
            }
            let variant = crate::property::from_lua::lua_to_variant(&ctx, &name, &kind, &value)?;
            let _ = ctx.dom_mut().set_property(referent, &name, variant);
            Ok(())
        })?,
    )?;
    host.set(
        "instance",
        lua.create_function(|lua, id: u32| {
            LuaInstance::new(Ref::new(id), engine(lua).ctx.clone()).into_lua(lua)
        })?,
    )?;
    host.set(
        "encode",
        lua.create_function(|_, value: Value| json::encode(&value))?,
    )?;
    host.set(
        "decode",
        lua.create_function(|lua, text: String| json::decode(lua, &text))?,
    )?;
    host.set(
        "guid",
        lua.create_function(|lua, ()| Ok(json::guid(lua, false)))?,
    )?;
    host.set(
        "bucket",
        lua.create_function(|_, (ordered, name, scope): (bool, String, String)| {
            Ok(store::bucket(ordered, &name, &scope))
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "ds_get",
        lua.create_function(move |lua, (bucket, key): (String, String)| {
            entry_table(lua, r.data(|d| d.get(&bucket, &key)))
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "ds_version",
        lua.create_function(move |lua, (bucket, key, id): (String, String, String)| {
            entry_table(lua, r.data(|d| d.version(&bucket, &key, &id)))
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "ds_version_at",
        lua.create_function(move |lua, (bucket, key, time): (String, String, i64)| {
            entry_table(lua, r.data(|d| d.version_at(&bucket, &key, time)))
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "ds_put",
        lua.create_function(
            move |lua, (bucket, key, value, users, meta): (String, String, String, String, String)| {
                let entry = r.data(|d| d.put(&bucket, &key, Some(value), users, meta, now_ms(lua)));
                entry_table(lua, Some(entry))
            },
        )?,
    )?;
    let r = runtime.clone();
    // A write only if the key is still at the version read (nil for none):
    // another room may have been there since.
    host.set(
        "ds_swap",
        lua.create_function(
            move |lua,
                  (bucket, key, value, users, meta, read): (
                String,
                String,
                String,
                String,
                String,
                Option<String>,
            )| {
                let entry = r.data(|d| {
                    let now = d.get(&bucket, &key).map(|entry| entry.version.id);
                    (now == read)
                        .then(|| d.put(&bucket, &key, Some(value), users, meta, now_ms(lua)))
                });
                entry_table(lua, entry)
            },
        )?,
    )?;
    let r = runtime.clone();
    host.set(
        "memory_shared",
        lua.create_function(move |_, ()| Ok(r.config.borrow().rooms))?,
    )?;
    let r = runtime.clone();
    host.set(
        "memory",
        lua.create_function(move |lua, (op, args): (String, MultiValue)| {
            let universe = r.universe.borrow().clone();
            let answer = lock(&universe.memory).call(&op, &json_args(&args)?);
            json::from_json(lua, &answer.map_err(mlua::Error::runtime)?)
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "ds_remove",
        lua.create_function(move |lua, (bucket, key): (String, String)| {
            let old = r.data(|d| {
                let old = d.get(&bucket, &key)?;
                d.put(&bucket, &key, None, "[]".into(), "{}".into(), now_ms(lua));
                Some(old)
            });
            entry_table(lua, old)
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "ds_versions",
        lua.create_function(move |lua, (bucket, key): (String, String)| {
            let list = lua.create_table()?;
            for (i, v) in r
                .data(|d| d.versions(&bucket, &key))
                .into_iter()
                .enumerate()
            {
                let t = lua.create_table()?;
                t.set("version", v.id)?;
                t.set("created", v.created)?;
                t.set("deleted", v.deleted)?;
                list.raw_set(i + 1, t)?;
            }
            Ok(list)
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "ds_remove_version",
        lua.create_function(move |_, (bucket, key, id): (String, String, String)| {
            Ok(r.data(|d| d.remove_version(&bucket, &key, &id)))
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "ds_keys",
        lua.create_function(
            move |lua, (name, scope, prefix, deleted): (String, Option<String>, String, bool)| {
                lua.create_sequence_from(
                    r.data(|d| d.keys(&name, scope.as_deref(), &prefix, deleted)),
                )
            },
        )?,
    )?;
    let r = runtime.clone();
    host.set(
        "ds_stores",
        lua.create_function(move |lua, prefix: String| {
            let list = lua.create_table()?;
            for (i, (name, created, updated)) in
                r.data(|d| d.stores(&prefix)).into_iter().enumerate()
            {
                let t = lua.create_table()?;
                t.set("name", name)?;
                t.set("created", created)?;
                t.set("updated", updated)?;
                list.raw_set(i + 1, t)?;
            }
            Ok(list)
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "ds_entries",
        lua.create_function(move |lua, bucket: String| {
            let list = lua.create_table()?;
            for (i, (key, value)) in r.data(|d| d.entries(&bucket)).into_iter().enumerate() {
                let t = lua.create_table()?;
                t.set("key", key)?;
                t.set("value", value)?;
                list.raw_set(i + 1, t)?;
            }
            Ok(list)
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "owns",
        lua.create_function(move |_, (user, item): (i64, String)| {
            Ok(r.data(|d| d.owns(user, &item)))
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "grant",
        lua.create_function(move |_, (user, item): (i64, String)| {
            r.data(|d| d.grant(user, &item));
            Ok(())
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "stream_open",
        lua.create_function(
            move |_,
                  (id, kind, url, method, headers, body): (
                u32,
                String,
                String,
                String,
                Table,
                Option<String>,
            )| {
                let kind = match kind.as_str() {
                    "SSE" => stream::Kind::Sse,
                    "WebSocket" => stream::Kind::WebSocket,
                    _ => stream::Kind::Raw,
                };
                let request = HttpRequest {
                    url,
                    method,
                    headers: headers
                        .pairs::<String, String>()
                        .collect::<Result<Vec<_>>>()?,
                    body,
                };
                let out = stream::open(id, kind, request, r.streams.clone());
                r.stream_out.borrow_mut().insert(id, out);
                Ok(())
            },
        )?,
    )?;
    let r = runtime.clone();
    host.set(
        "stream_send",
        lua.create_function(move |_, (id, text): (u32, Option<String>)| {
            let out = r.stream_out.borrow();
            let Some(out) = out.get(&id) else {
                return Ok(false);
            };
            let _ = out.send(match text {
                Some(text) => stream::Out::Send(text),
                None => stream::Out::Close,
            });
            Ok(true)
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "secret",
        lua.create_function(
            move |lua, name: String| match r.config.borrow().secrets.get(&name) {
                Some((value, domain)) => crate::datatypes::secret::LuaSecret {
                    value: value.clone(),
                    domain: domain.clone(),
                }
                .into_lua(lua),
                None => Ok(Value::Nil),
            },
        )?,
    )?;
    // A request part as sent: a Secret's value when `url` may carry it
    // (nil for anything else).
    host.set(
        "reveal",
        lua.create_function(|_, (value, url): (Value, Option<String>)| {
            let Some(secret) = value
                .as_userdata()
                .and_then(|u| u.borrow::<crate::datatypes::secret::LuaSecret>().ok())
                .map(|s| s.clone())
            else {
                return Ok(None);
            };
            // Without a URL the secret is the URL itself.
            let host = http::host_of(url.as_deref().unwrap_or(&secret.value)).unwrap_or_default();
            if !secret.allows(&host) {
                return Err(mlua::Error::runtime(
                    "Secret can't be used with this domain",
                ));
            }
            Ok(Some(secret.value))
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "analytics",
        lua.create_function(move |_, line: String| {
            let file = r
                .config
                .borrow()
                .data_file
                .as_ref()
                .and_then(|f| f.parent().map(|d| d.join("analytics.jsonl")));
            if let Some(file) = file {
                use std::io::Write;
                if let Ok(mut out) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(file)
                {
                    let _ = writeln!(out, "{line}");
                }
            }
            Ok(())
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "revoke",
        lua.create_function(move |_, (user, item): (i64, String)| {
            r.data(|d| d.revoke(user, &item));
            Ok(())
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "publish",
        lua.create_function(move |lua, (topic, text): (String, String)| {
            let sent = now_ms(lua) as f64 / 1000.0;
            let universe = r.universe.borrow().clone();
            let mut bus = universe.bus.lock().unwrap_or_else(|e| e.into_inner());
            let seq = bus.next;
            bus.next += 1;
            bus.messages.push((seq, topic, text, sent));
            let excess = bus.messages.len().saturating_sub(BUS_KEEP);
            bus.messages.drain(..excess);
            Ok(())
        })?,
    )?;
    host.set(
        "signal",
        lua.create_function(|_, (id, name): (u32, String)| {
            Ok(LuaSignal(instance_key(Ref::new(id), name)))
        })?,
    )?;
    host.set(
        "fire",
        lua.create_function(|lua, (id, name, args): (u32, String, MultiValue)| {
            signal::fire_values(lua, &instance_key(Ref::new(id), name), args)
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "prompt",
        lua.create_function(
            move |_, (kind, player, id, subscription): (String, AnyUserData, i64, Option<String>)| {
                let player = player.borrow::<LuaInstance>()?.referent();
                r.prompts.borrow_mut().push(PurchasePrompt {
                    kind,
                    player,
                    id,
                    subscription: subscription.unwrap_or_default(),
                });
                Ok(())
            },
        )?,
    )?;
    let r = runtime.clone();
    let request = lua.create_function(move |lua, options: Table| {
        let request = HttpRequest {
            url: options.get("Url")?,
            method: options.get("Method")?,
            headers: options
                .get::<Option<Table>>("Headers")?
                .map(|h| h.pairs::<String, String>().collect::<Result<Vec<_>>>())
                .transpose()?
                .unwrap_or_default(),
            body: options.get("Body")?,
        };
        Ok(in_background(lua, &r, move || {
            let response = http::send(&request).map_err(|e| failure(&e))?;
            let headers: serde_json::Map<String, serde_json::Value> = response
                .headers
                .into_iter()
                .map(|(k, v)| (k, serde_json::Value::String(v)))
                .collect();
            Ok(serde_json::json!({
                "Success": response.success,
                "StatusCode": response.status_code,
                "StatusMessage": response.status_message,
                "Headers": headers,
                "Body": response.body,
            }))
        }))
    })?;
    let r = runtime.clone();
    host.set(
        "find_path",
        lua.create_function(move |lua, args: PathArgs| {
            let (sx, sy, sz, gx, gy, gz, height, can_jump, spacing, costs) = args;
            let request = PathRequest {
                start: [sx, sy, sz],
                goal: [gx, gy, gz],
                height,
                can_jump,
                spacing,
                costs: costs.pairs::<String, f64>().collect::<Result<_>>()?,
            };
            let ctx = engine(lua).ctx.clone();
            let Some(found) = super::pathfinding::compute(r.physics.as_ref(), &ctx, &request)
            else {
                return Ok(Value::Nil);
            };
            let list = lua.create_table()?;
            for (i, w) in found.into_iter().enumerate() {
                let t = lua.create_table()?;
                t.set("x", w.position[0])?;
                t.set("y", w.position[1])?;
                t.set("z", w.position[2])?;
                t.set("action", w.action)?;
                t.set("label", w.label)?;
                list.raw_set(i + 1, t)?;
            }
            Ok(Value::Table(list))
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "occlusion",
        lua.create_function(move |lua, (flat, from, height): (Vec<f64>, f64, f64)| {
            let points: Vec<[f64; 3]> = flat.as_chunks::<3>().0.to_vec();
            let ctx = engine(lua).ctx.clone();
            Ok(super::pathfinding::occlusion(
                r.physics.as_ref(),
                &ctx,
                &points,
                from.max(1.0) as usize,
                height,
            ))
        })?,
    )?;
    let request = scheduler::yielding(lua, request)?;
    host.set("request", checked(lua, request)?)?;
    let r = runtime.clone();
    let info = lua.create_function(move |lua, (id, kind): (i64, String)| {
        let cache = r.config.borrow().cache_dir.clone();
        Ok(in_background(lua, &r, move || {
            product_info(id, &kind, cache)
        }))
    })?;
    let info = scheduler::yielding(lua, info)?;
    for (name, by_name) in [("user_name", false), ("user_id", true)] {
        let r = runtime.clone();
        let call = lua.create_function(move |lua, who: Value| {
            let cache = r.config.borrow().cache_dir.clone();
            let who = match who {
                Value::String(s) => s.to_str()?.to_owned(),
                other => format!("{}", other.as_i64().unwrap_or_default()),
            };
            Ok(in_background(lua, &r, move || {
                user_lookup(&who, by_name, cache)
            }))
        })?;
        host.set(name, checked(lua, scheduler::yielding(lua, call)?)?)?;
    }
    host.set("product_info", checked(lua, info)?)?;
    let r = runtime.clone();
    let web = lua.create_function(
        move |lua, (url, method, body, what): (String, String, Option<String>, String)| {
            let cache = r.config.borrow().cache_dir.clone();
            Ok(in_background(lua, &r, move || {
                web_cached(url, method, body, &what, cache)
            }))
        },
    )?;
    host.set("web", checked(lua, scheduler::yielding(lua, web)?)?)?;
    writer::host(lua, runtime, &host)?;
    // A GET as the editor's signed-in user, never kept on disk; fails as
    // a refused request without a sign-in.
    let r = runtime.clone();
    let signed = lua.create_function(move |lua, (url, what): (String, String)| {
        let session = r.config.borrow().web_session.clone();
        Ok(in_background(lua, &r, move || {
            let Some(WebSession(web)) = session else {
                return Err(format!("{what} failed because HTTP 401 (Unauthorized)"));
            };
            fetch_cached_with(format!("signed {url}"), &what, None, || {
                let (status, body) = web.get(&url)?;
                Ok(http::HttpResponse {
                    success: (200..300).contains(&status),
                    status_code: status,
                    status_message: reason(status).to_owned(),
                    headers: Vec::new(),
                    body,
                })
            })
        }))
    })?;
    host.set(
        "web_signed",
        checked(lua, scheduler::yielding(lua, signed)?)?,
    )?;
    host.set(
        "network_ping",
        lua.create_function({
            let r = runtime.clone();
            move |_, player: AnyUserData| {
                let player = player.borrow::<LuaInstance>()?.referent();
                let own = r.pings.borrow().get(&player).copied();
                Ok(own.unwrap_or_else(|| r.ping.get()))
            }
        })?,
    )?;
    host.set(
        "signed_in",
        lua.create_function({
            let r = runtime.clone();
            move |_, ()| Ok(r.config.borrow().web_session.is_some())
        })?,
    )?;
    // A model asset downloaded and read off the script thread (it waits in
    // `DOWNLOADS` under the answer's number), then copied into the game here.
    let r = runtime.clone();
    let download = lua.create_function(move |lua, id: i64| {
        let config = r.config.borrow();
        let source = config.assets.clone();
        let owners = config.asset_owners.clone();
        let (universe, cache_dir) = (config.game_id as u64, config.cache_dir.clone());
        drop(config);
        let tape = crate::tape::of(lua);
        Ok(in_background_again(lua, &r, move || {
            let source = source.ok_or_else(|| "HTTP 0 (offline)".to_owned())?;
            let id = id.max(0) as u64;
            let fetch = || {
                crate::editable::fetch_model(&*source, owners.as_deref(), universe, cache_dir, id)
            };
            let bytes = match tape {
                Some(tape) => tape.asset(id, fetch)?,
                None => fetch()?,
            };
            let model = read_model(&crate::editable::trusted_model(bytes)?);
            if let Ok(model) = &model {
                source.warm_model(model);
            }
            let mut downloads = DOWNLOADS.lock().unwrap_or_else(|e| e.into_inner());
            let token = downloads.keys().max().map_or(1, |k| k + 1);
            downloads.insert(token, model);
            Ok(serde_json::json!(token))
        }))
    })?;
    host.set(
        "download_asset",
        checked(lua, scheduler::yielding(lua, download)?)?,
    )?;
    // `ContentProvider:PreloadAsync`: one content string made ready off
    // the script thread. A run with no asset source (a headless test) has
    // everything.
    let r = runtime.clone();
    let preload = lua.create_function(move |lua, content: String| {
        let source = r.config.borrow().assets.clone();
        Ok(in_background(lua, &r, move || {
            if let Some(source) = source {
                source.preload(&content)?;
            }
            Ok(serde_json::json!(true))
        }))
    })?;
    host.set(
        "preload_asset",
        checked(lua, scheduler::yielding(lua, preload)?)?,
    )?;
    // The content strings an instance and its descendants use, for a
    // preload of instances.
    host.set(
        "contents_of",
        lua.create_function(|lua, value: Value| {
            let root = Ref::new(instance_id(&value)?);
            let ctx = engine(lua).ctx.clone();
            let dom = ctx.dom();
            Ok(rbx_assets::refs::in_subtree(&dom, root)
                .iter()
                .map(rbx_assets::AssetRef::uri)
                .collect::<Vec<_>>())
        })?,
    )?;
    host.set(
        "model_of_download",
        lua.create_function(|lua, (token, name): (u64, String)| {
            let model = DOWNLOADS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&token)
                .unwrap_or_else(|| read_model(&[]))
                .map_err(mlua::Error::runtime)?;
            let ctx = engine(lua).ctx.clone();
            let root = {
                let mut dom = ctx.dom_mut();
                let root = dom.new_instance("Model", &name, None);
                dom.unparent(root);
                for &child in model.root_refs() {
                    crate::plugin::loader::copy_tree(&model, child, &mut dom, Some(root));
                }
                root
            };
            LuaInstance::new(root, ctx).into_lua(lua)
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "pages",
        lua.create_function(move |lua, args: MultiValue| {
            module(lua, &r, "Web")?
                .get::<Function>("pages")?
                .call::<Value>(args)
        })?,
    )?;
    // What a real user owns, as the public inventory API says
    // (a private inventory or a failed request owns nothing). Test players
    // (ids below 1) are never asked about, nor anyone without `web_lookups`.
    let owns_live: Function = lua
        .load(
            r#"local host = ...
            local URLS = {
                badge = "https://inventory.roblox.com/v1/users/%d/items/Badge/%d",
                pass = "https://inventory.roblox.com/v1/users/%d/items/GamePass/%d",
                asset = "https://inventory.roblox.com/v1/users/%d/items/Asset/%d",
            }
            return function(user, kind, id)
                if user < 1 or not host.web_lookups() then
                    return false
                end
                local ok, found = pcall(host.web, string.format(URLS[kind], user, id), "GET", nil, "ownership")
                return ok and type(found) == "table" and type(found.data) == "table" and #found.data > 0
            end"#,
        )
        .set_name("=services")
        .call(host.clone())?;
    host.set("owns_live", owns_live)?;
    host_more(lua, runtime, &host)?;
    Ok(host)
}

/// The host calls of the services added after the stores: teleports,
/// notices, raw properties, text measuring, the arrival and the device.
fn host_more(lua: &Lua, runtime: &Rc<Runtime>, host: &Table) -> Result<()> {
    super::encoding::add(lua, host)?;
    shop::add(lua, runtime, host)?;
    let r = runtime.clone();
    host.set(
        "stream_request",
        lua.create_function(move |_, (player, x, y, z): (Value, f32, f32, f32)| {
            let player = Ref::new(instance_id(&player)?);
            let mut streaming = r.streaming.borrow_mut();
            streaming.next += 1;
            let id = streaming.next;
            streaming.requests.push(StreamRequest {
                id,
                player,
                position: [x, y, z],
            });
            Ok(id)
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "stream_done",
        lua.create_function(move |_, id: u64| Ok(r.streaming.borrow_mut().done.remove(&id)))?,
    )?;
    let r = runtime.clone();
    host.set(
        "persistent_players",
        lua.create_function(move |_, model: Value| {
            let model = Ref::new(instance_id(&model)?);
            Ok(r.persistent_players(model)
                .into_iter()
                .map(|p| p.value())
                .collect::<Vec<_>>())
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "set_replication_foci",
        lua.create_function(move |_, (player, parts): (Value, Vec<u32>)| {
            let player = Ref::new(instance_id(&player)?);
            let parts = parts.into_iter().map(Ref::new).collect();
            r.streaming.borrow_mut().foci.insert(player, parts);
            Ok(())
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "set_persistent_players",
        lua.create_function(move |_, (model, players): (Value, Vec<u32>)| {
            let model = Ref::new(instance_id(&model)?);
            let players = players.into_iter().map(Ref::new).collect();
            r.streaming.borrow_mut().persistent.insert(model, players);
            Ok(())
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "teleport_refused",
        lua.create_function(move |_, place: i64| {
            let config = r.config.borrow();
            Ok(match config.teleport_places.contains(&place) {
                true => None,
                false => config.teleports.refuse(place, config.place_id),
            })
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "teleport",
        lua.create_function(
            move |_,
                  (place, players, data, reserved, gui): (
                i64,
                Vec<Value>,
                Option<String>,
                Option<String>,
                Option<Value>,
            )| {
                let players = players
                    .iter()
                    .map(|p| instance_id(p).map(Ref::new))
                    .collect::<Result<_>>()?;
                let gui = gui.as_ref().map(instance_id).transpose()?.map(Ref::new);
                r.teleports.borrow_mut().push(TeleportRequest {
                    players,
                    place,
                    data,
                    reserved,
                    gui,
                });
                Ok(())
            },
        )?,
    )?;
    let r = runtime.clone();
    host.set(
        "arrival",
        lua.create_function(move |lua, user: i64| {
            let Some(arrival) = r.config.borrow().arrivals.get(&user).cloned() else {
                return Ok(Value::Nil);
            };
            let t = lua.create_table()?;
            t.set("data", arrival.data)?;
            t.set("source", arrival.source_place)?;
            if let Some(gui) = arrival.gui {
                let ctx = engine(lua).ctx.clone();
                if ctx.dom().get(gui).is_some() {
                    t.set("gui", LuaInstance::new(gui, ctx))?;
                }
            }
            Ok(Value::Table(t))
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "notify",
        lua.create_function(
            move |_, (player, title, text): (Option<Value>, String, String)| {
                let player = player.as_ref().map(instance_id).transpose()?.map(Ref::new);
                r.notices.borrow_mut().push(Notice {
                    player,
                    title,
                    text,
                });
                Ok(())
            },
        )?,
    )?;
    host.set(
        "raw",
        lua.create_function(|lua, (id, name): (u32, String)| {
            let ctx = engine(lua).ctx.clone();
            let dom = ctx.dom();
            Ok(dom
                .get(Ref::new(id))
                .and_then(|i| match i.properties().get(name.as_str()) {
                    Some(Variant::String(s)) => Some(s.clone()),
                    _ => None,
                }))
        })?,
    )?;
    host.set(
        "set_raw",
        lua.create_function(|lua, (id, name, text): (u32, String, String)| {
            let ctx = engine(lua).ctx.clone();
            let _ = ctx
                .dom_mut()
                .set_property(Ref::new(id), &name, Variant::String(text));
            Ok(())
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "send_drag",
        lua.create_function(
            move |lua, (phase, detector, part, numbers): (String, Value, Value, Vec<f64>)| {
                let detector = Ref::new(instance_id(&detector)?);
                let part = instance_id(&part).ok().map(Ref::new);
                let at = engine(lua).ctx.dom().mutations();
                r.remotes.borrow_mut().outbox.push(super::remote::Outgoing {
                    to: super::remote::To::Server,
                    packet: super::remote::Packet::Drag {
                        phase,
                        detector,
                        part,
                        numbers,
                    },
                    at,
                    caller: None,
                });
                Ok(())
            },
        )?,
    )?;
    host.set(
        "of_class",
        lua.create_function(|lua, class: String| {
            let ctx = engine(lua).ctx.clone();
            let found: Vec<Ref> = {
                let dom = ctx.dom();
                let mut stack: Vec<Ref> = dom.root_refs().to_vec();
                let mut found = Vec::new();
                while let Some(r) = stack.pop() {
                    let Some(instance) = dom.get(r) else { continue };
                    if instance.class() == class {
                        found.push(r);
                    }
                    stack.extend_from_slice(instance.children());
                }
                found
            };
            found
                .into_iter()
                .map(|r| LuaInstance::new(r, ctx.clone()).into_lua(lua))
                .collect::<Result<Vec<Value>>>()
        })?,
    )?;
    host.set(
        "text_size",
        lua.create_function(
            |_,
             (text, size, width, family, weight, italic): (
                String,
                f32,
                Option<f32>,
                String,
                u16,
                bool,
            )| {
                let font = (family.as_str(), weight, italic);
                let [w, h] = measure_text(&text, size, font, width.filter(|w| *w > 0.0));
                Ok((w, h))
            },
        )?,
    )?;
    let r = runtime.clone();
    host.set(
        "user_settings",
        lua.create_function(move |lua, id: u32| {
            let ctx = engine(lua).ctx.clone();
            let mut dom = ctx.dom_mut();
            for (name, value) in r.user.borrow().game_settings() {
                let _ = dom.set_property(Ref::new(id), name, value);
            }
            Ok(())
        })?,
    )?;
    let r = runtime.clone();
    host.set(
        "haptics",
        lua.create_function(move |_, ()| Ok(r.user.borrow().haptics))?,
    )?;
    // What `GetCameraYInvertValue` and `InFullScreen` answer: game scripts
    // can't read the properties themselves.
    let r = runtime.clone();
    host.set(
        "camera_inverted",
        lua.create_function(move |_, ()| Ok(r.user.borrow().camera_inverted))?,
    )?;
    let r = runtime.clone();
    host.set(
        "fullscreen",
        lua.create_function(move |_, ()| Ok(r.user.borrow().fullscreen))?,
    )?;
    let r = runtime.clone();
    host.set(
        "device",
        lua.create_function(move |lua, ()| {
            let d = r.device();
            let t = lua.create_table()?;
            t.set("touch", d.touch)?;
            t.set("keyboard", d.keyboard)?;
            t.set("mouse", d.mouse)?;
            t.set("gamepad", d.gamepad)?;
            Ok(t)
        })?,
    )?;
    Ok(())
}

/// The name a web answer is kept under (by its URL, method and body).
fn web_key(url: &str, method: &str, body: Option<&str>) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (url, method, body).hash(&mut hasher);
    format!("web-{:016x}", hasher.finish())
}

/// The file under `cache` (a [`Services::cache_dir`]) a web answer is kept
/// in, which an offline run answers from: seeding it lets a run answer a
/// request without the network.
pub fn web_cache_file(cache: &Path, url: &str, method: &str, body: Option<&str>) -> PathBuf {
    cache
        .join("web")
        .join(format!("{}.json", web_key(url, method, body)))
}

/// A JSON answer from one of Roblox's public web APIs, kept like product
/// info (by its URL and body) for offline runs.
fn web_cached(
    url: String,
    method: String,
    body: Option<String>,
    what: &str,
    cache: Option<PathBuf>,
) -> std::result::Result<serde_json::Value, String> {
    let key = web_key(&url, &method, body.as_deref());
    let file = cache.map(|dir| web_cache_file(&dir, &url, &method, body.as_deref()));
    let headers = match body {
        Some(_) => vec![("Content-Type".into(), "application/json".into())],
        None => Vec::new(),
    };
    fetch_cached(
        key,
        HttpRequest {
            url,
            method,
            headers,
            body,
        },
        what,
        file,
    )
}

/// A yielding host call that answers `(ok, value)` as its value, or an
/// error without a position (as an engine call's has none).
fn checked(lua: &Lua, call: Function) -> Result<Function> {
    lua.load(
        r#"local call = ...
        return function(...)
            local ok, value = call(...)
            if not ok then
                error(value, 0)
            end
            return value
        end"#,
    )
    .set_name("=services")
    .call(call)
}

/// A failed request as Roblox words it: offline and unreachable alike are
/// a connection failure.
fn failure(error: &str) -> String {
    if rbx_net::is_offline_message(error) || error.contains("onnect") || error.contains("resolve") {
        "HttpError: ConnectFail".to_owned()
    } else if error.to_ascii_lowercase().contains("timeout") || error.contains("timed out") {
        "HttpError: Timedout".to_owned()
    } else {
        format!("HttpError: {error}")
    }
}

/// `GetProductInfo` from Roblox's public catalog APIs, kept (in memory and
/// under `cache`) so a later offline run still has it.
pub(crate) fn product_info(
    id: i64,
    kind: &str,
    cache: Option<PathBuf>,
) -> std::result::Result<serde_json::Value, String> {
    let key = format!("{kind}-{id}");
    let file = cache.map(|dir| dir.join("product-info").join(format!("{key}.json")));
    let url = match kind {
        "GamePass" => {
            format!("https://apis.roblox.com/game-passes/v1/game-passes/{id}/product-info")
        }
        "Product" => format!(
            "https://apis.roblox.com/developer-products/v1/developer-products/{id}/product-info"
        ),
        _ => format!("https://economy.roblox.com/v2/assets/{id}/details"),
    };
    fetch_cached(
        key,
        HttpRequest {
            url,
            method: "GET".into(),
            headers: Vec::new(),
            body: None,
        },
        "MarketplaceService:GetProductInfo()",
        file,
    )
}

/// `Players:GetNameFromUserIdAsync` (`by_name: false`, `who` is the id) or
/// `GetUserIdFromNameAsync`, from Roblox's users API, kept like product
/// info.
fn user_lookup(
    who: &str,
    by_name: bool,
    cache: Option<PathBuf>,
) -> std::result::Result<serde_json::Value, String> {
    let kind = if by_name { "name" } else { "id" };
    let key = format!("user-{kind}-{}", who.to_lowercase());
    let file = cache.map(|dir| dir.join("users").join(format!("{key}.json")));
    let (request, what) = if by_name {
        let body = serde_json::json!({ "usernames": [who], "excludeBannedUsers": false });
        (
            HttpRequest {
                url: "https://users.roblox.com/v1/usernames/users".into(),
                method: "POST".into(),
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: Some(body.to_string()),
            },
            "Players:GetUserIdFromNameAsync()",
        )
    } else {
        (
            HttpRequest {
                url: format!("https://users.roblox.com/v1/users/{who}"),
                method: "GET".into(),
                headers: Vec::new(),
                body: None,
            },
            "Players:GetNameFromUserIdAsync()",
        )
    };
    let found = fetch_cached(key, request, what, file)?;
    let answer = if by_name {
        found["data"][0]["id"].clone()
    } else {
        found["name"].clone()
    };
    if answer.is_null() {
        return Err(format!("{what} failed: Unknown user"));
    }
    Ok(answer)
}

/// How long a request Roblox refused as bad (an unknown user, a missing
/// asset) answers from memory, so a game asking again and again doesn't
/// spend its budget on it.
const REFUSAL_KEPT: std::time::Duration = std::time::Duration::from_secs(60);

static REFUSED: LazyLock<Mutex<HashMap<String, (std::time::Instant, String)>>> =
    LazyLock::new(Mutex::default);

fn refused(key: &str) -> Option<String> {
    let map = REFUSED.lock().ok()?;
    map.get(key)
        .filter(|(at, _)| at.elapsed() < REFUSAL_KEPT)
        .map(|(_, message)| message.clone())
}

fn remember_refusal(key: String, message: &str) {
    if let Ok(mut map) = REFUSED.lock() {
        map.retain(|_, (at, _)| at.elapsed() < REFUSAL_KEPT);
        map.insert(key, (std::time::Instant::now(), message.to_owned()));
    }
}

/// A JSON answer from Roblox's web APIs, kept in memory and in `file`; the
/// kept copy answers when the request fails. `what` names the call in the
/// errors.
fn fetch_cached(
    key: String,
    request: HttpRequest,
    what: &str,
    file: Option<PathBuf>,
) -> std::result::Result<serde_json::Value, String> {
    fetch_cached_with(key, what, file, || web::send(&request))
}

/// A status code's reason phrase, for the messages scripts see.
fn reason(status: u16) -> &'static str {
    match status {
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "",
    }
}

fn fetch_cached_with(
    key: String,
    what: &str,
    file: Option<PathBuf>,
    send: impl FnOnce() -> std::result::Result<http::HttpResponse, String>,
) -> std::result::Result<serde_json::Value, String> {
    if let Some(found) = PRODUCT_INFO.lock().ok().and_then(|m| m.get(&key).cloned()) {
        return Ok(found);
    }
    if let Some(message) = refused(&key) {
        return Err(message);
    }
    let fetched = send();

    let from_disk = || {
        file.as_ref()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
    };
    let value = match fetched {
        Ok(response) if response.success => {
            serde_json::from_str::<serde_json::Value>(&response.body)
                .map_err(|_| format!("{what} failed: the answer wasn't JSON"))?
        }
        Ok(response) => {
            return from_disk().ok_or_else(|| {
                let message = format!(
                    "{what} failed because HTTP {} ({})",
                    response.status_code, response.status_message
                );
                if matches!(response.status_code, 400 | 404) {
                    remember_refusal(key, &message);
                }
                message
            })
        }
        Err(error) => {
            return from_disk().ok_or_else(|| {
                if rbx_net::is_offline_message(&error) {
                    format!("{what} failed because the app is offline and it isn't cached")
                } else {
                    format!("{what} failed because {}", failure(&error))
                }
            })
        }
    };
    if let Some(file) = &file {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, value.to_string());
    }
    if let Ok(mut map) = PRODUCT_INFO.lock() {
        map.insert(key, value.clone());
    }
    Ok(value)
}
