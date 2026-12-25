//! What the command bar plugs into the shared engine: its clock, output
//! and failure capture ([`CommandBar`]), the instance members it adds
//! ([`CommandBarHooks`]) and its `require`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::{FromLua, Function, Lua, Result, Table, Thread, Value};
use rbx_dom::{Ref, Variant};

use crate::ctx::Ctx;
use crate::engine::require::Requirer;
use crate::engine::{collection, edit, engine, events, json, require, Host};
use crate::hooks::Hooks;
use crate::instance::tree::full_name;
use crate::instance::LuaInstance;
use crate::output::{LineKind, Output};
use crate::unreleased::Caller;
use crate::LuaError;

pub(super) struct CommandBar {
    output: Rc<RefCell<Output>>,
    clock: RefCell<Box<dyn Fn() -> Duration>>,
    next_id: Cell<u32>,
    /// Each pending run's main thread: an error there ends the run (it is
    /// the script's own error) rather than going to the output.
    pub(super) mains: RefCell<Vec<Thread>>,
    /// The first main-thread error since the last resume reported one.
    pub(super) failure: RefCell<Option<LuaError>>,
    pub(super) history: RefCell<crate::LogHistory>,
}

impl CommandBar {
    pub(super) fn new(output: Rc<RefCell<Output>>) -> Self {
        let started = Instant::now();
        CommandBar {
            output,
            clock: RefCell::new(Box::new(move || started.elapsed())),
            next_id: Cell::new(0),
            mains: RefCell::default(),
            failure: RefCell::default(),
            history: RefCell::default(),
        }
    }

    pub(super) fn set_clock(&self, clock: Box<dyn Fn() -> Duration>) {
        *self.clock.borrow_mut() = clock;
    }

    /// The run's own error, which the editor prints, so it is the history's
    /// too.
    pub(super) fn fail(&self, error: LuaError) {
        let mut failure = self.failure.borrow_mut();
        if failure.is_none() {
            let text = error.to_string();
            self.history.borrow().push(crate::MessageType::Error, text);
            *failure = Some(error);
        }
    }
}

impl Host for CommandBar {
    fn now(&self) -> f64 {
        (self.clock.borrow())().as_secs_f64()
    }

    fn next_id(&self) -> u32 {
        self.next_id.set(self.next_id.get() + 1);
        self.next_id.get()
    }

    fn output(&self, kind: LineKind, text: String) {
        self.history.borrow().push(kind.into(), text.clone());
        self.output.borrow_mut().push_text(kind, text);
    }

    fn log_history(&self) -> Option<crate::LogHistory> {
        Some(self.history.borrow().clone())
    }

    fn thread_failed(&self, thread: &Thread, error: LuaError) {
        if self.mains.borrow().contains(thread) {
            self.fail(error);
        } else {
            self.output(LineKind::Error, error.to_string());
        }
    }
}

/// The members the command bar adds to instances: those both VMs share
/// (`engine::events`), `HttpService`'s offline half and
/// `CollectionService`. `game:GetService` finds or creates real services,
/// so these hang off real instances.
pub(super) struct CommandBarHooks;

/// The services Studio's edit DataModel holds from the start (Studio 0.748,
/// `game:GetChildren()` from its command bar), which `game.<Name>` reaches
/// there without a `GetService` first.
pub(crate) const STUDIO_EDIT_SERVICES: [&str; 112] = [
    "AnalyticsService",
    "AnimationClipProvider",
    "AssetService",
    "AvatarCreationService",
    "BadgeService",
    "BrowserService",
    "CaptureService",
    "ChangeHistoryService",
    "Chat",
    "CollectionService",
    "ContentProvider",
    "ContextActionService",
    "ControllerService",
    "CookiesService",
    "CoreGui",
    "Debris",
    "DebuggerManager",
    "DraftsService",
    "DraggerService",
    "EncodingService",
    "FriendService",
    "GamePassService",
    "GamepadService",
    "GenerationService",
    "GroupService",
    "GuiService",
    "GuidRegistryService",
    "HSRDataContentProvider",
    "HapticService",
    "HttpRbxApiService",
    "HttpService",
    "InsertService",
    "InstanceExtensionsService",
    "InstanceFileSyncService",
    "JointsService",
    "KeyboardService",
    "KeyframeSequenceProvider",
    "Lighting",
    "LocalizationService",
    "LogService",
    "LuaWebService",
    "MarketplaceService",
    "MaterialService",
    "MemStorageService",
    "MeshContentProvider",
    "MicroProfilerService",
    "MouseService",
    "NotificationService",
    "PackageService",
    "Packages",
    "PathfindingService",
    "PermissionsService",
    "PhysicsService",
    "PlacesService",
    "Players",
    "PluginDebugService",
    "PluginGuiService",
    "PluginManagementService",
    "PointsService",
    "PolicyService",
    "ProcessInstancePhysicsService",
    "PublishService",
    "ReflectionService",
    "RemoteCommandService",
    "RemoteDebuggerServer",
    "ReplicatedFirst",
    "ReplicatedStorage",
    "RunService",
    "ScriptContext",
    "ScriptDebuggerService",
    "ScriptEditorService",
    "ScriptService",
    "Selection",
    "SelectionHighlightManager",
    "SerializationService",
    "ServerScriptService",
    "ServerStorage",
    "ServiceVisibilityService",
    "SharedTableRegistry",
    "SlimContentProvider",
    "SolidModelContentProvider",
    "SoundService",
    "SpawnerService",
    "StarterGui",
    "StarterPack",
    "StarterPlayer",
    "Stats",
    "StudioCaptureService",
    "StudioDeviceSimulatorService",
    "StudioService",
    "StudioTestService",
    "StylingService",
    "TeamCreateService",
    "TeleportService",
    "TestService",
    "TextBoxService",
    "TextChatService",
    "TextService",
    "TimerService",
    "TouchInputService",
    "TweenService",
    "UGCValidationService",
    "UniqueIdLookupService",
    "UserInputService",
    "UserService",
    "VRService",
    "VideoCaptureService",
    "VideoScreenCaptureService",
    "VideoService",
    "VirtualInputManager",
    "VisualizationModeService",
    "Workspace",
];

impl Hooks for CommandBarHooks {
    fn index(
        &self,
        lua: &Lua,
        ctx: &Ctx,
        referent: Ref,
        class: &str,
        key: &str,
    ) -> Result<Option<Value>> {
        if let Some(value) = events::index(lua, ctx, referent, class, key)? {
            return Ok(Some(value));
        }
        if let Some(value) = crate::studio::local_user::member(lua, ctx, referent, class, key)? {
            return Ok(Some(value));
        }
        if let Some(value) = edit::member(lua, class, key)? {
            return Ok(Some(value));
        }
        if let Some(value) = crate::server::edit::member(lua, ctx, referent, class, key)? {
            return Ok(Some(value));
        }
        if let Some(value) = crate::engine::edit_physics::member(lua, ctx, referent, class, key)? {
            return Ok(Some(value));
        }
        // `Raycast`, `GetPartBoundsInBox` and the rest answer in Edit too.
        if matches!(class, "Workspace" | "WorldModel") {
            if let Some(value) = crate::plugin::world::raycast::member(lua, ctx, referent, key)? {
                return Ok(Some(value));
            }
        }
        if let Some(value) = crate::serialize::member(lua, ctx, class, key, Caller::Plugin)? {
            return Ok(Some(value));
        }
        if let Some(value) = crate::unreleased::member(lua, referent, class, key, Caller::Plugin)? {
            return Ok(Some(value));
        }
        if let Some(value) = crate::studio::member(lua, ctx, referent, class, key)? {
            return Ok(Some(value));
        }
        // The game's own: the child, or a wait for it (the bar can yield).
        if key == "WaitForChild" {
            return crate::server::wait_for_child(lua).map(|f| Some(Value::Function(f)));
        }
        match class {
            "Terrain" => crate::server::terrain::edit_member(lua, ctx, key),
            "HttpService" => http_member(lua, key),
            "CollectionService" => collection::member(lua, key),
            "Selection" => super::selection::member(lua, ctx, key),
            "ChangeHistoryService" => super::change_history::member(lua, key),
            "InsertService" | "Players" => crate::plugin::world::asset_member(lua, ctx, class, key),
            "AssetService" => crate::editable::member(
                lua,
                &std::rc::Rc::new(crate::editable::Env::edit(lua, ctx)?),
                None,
                key,
            ),
            "MeshPart" => {
                let env = std::rc::Rc::new(crate::editable::Env::edit(lua, ctx)?);
                crate::editable::mesh_part_member(lua, &env, referent, key)
            }
            _ => Ok(None),
        }
    }

    fn new_index(
        &self,
        lua: &Lua,
        ctx: &Ctx,
        referent: Ref,
        class: &str,
        key: &str,
        value: &Value,
    ) -> Result<bool> {
        crate::property::refuse_read_only(ctx, class, key)?;
        events::new_index(lua, ctx, referent, class, key, value)
    }

    /// Studio's edit DataModel has no `IXPService`: `GetService` gives nil.
    fn service(&self, _lua: &Lua, _ctx: &Ctx, name: &str) -> Result<Option<Value>> {
        Ok((name == "IXPService").then_some(Value::Nil))
    }

    fn implicit_service(&self, name: &str) -> bool {
        STUDIO_EDIT_SERVICES.contains(&name)
    }

    fn fallback(
        &self,
        lua: &Lua,
        ctx: &Ctx,
        referent: Ref,
        class: &str,
        key: &str,
    ) -> Result<Option<Value>> {
        crate::server::edit::fallback(lua, ctx, referent, class, key)
    }

    fn game_member(&self, lua: &Lua, key: &str) -> Result<Option<Value>> {
        // Loaded is something a game does; Studio's edit DataModel never.
        if key == "IsLoaded" {
            let f = lua.create_function(|_, _: mlua::MultiValue| Ok(false))?;
            return Ok(Some(Value::Function(f)));
        }
        if let Some(value) = crate::studio::game_member(lua, key)? {
            return Ok(Some(value));
        }
        if let Some(value) = crate::studio::local_user::game_member(lua, key)? {
            return Ok(Some(value));
        }
        if let Some(value) = crate::plugin::world::asset_game_member(lua, key)? {
            return Ok(Some(value));
        }
        events::game_member(lua, key)
    }
}

/// JSON, GUIDs and `UrlEncode` work; the command bar has no network, so
/// the request methods fail saying so rather than pretending to send.
fn http_member(lua: &Lua, key: &str) -> Result<Option<Value>> {
    if let Some(member) = json::member(lua, key)? {
        return Ok(Some(member));
    }
    if !matches!(key, "GetAsync" | "PostAsync" | "RequestAsync") {
        return Ok(None);
    }
    let message = format!(
        "HttpService:{key} is not available from the command bar: it has no network access"
    );
    let f = lua.create_function(move |_, _: mlua::MultiValue| -> Result<()> {
        Err(mlua::Error::runtime(message.clone()))
    })?;
    Ok(Some(Value::Function(f)))
}

/// Installs the command bar's `require` (see `engine::require`): a
/// `ModuleScript` runs with its own `script` and `require`, and a string
/// path resolves against the requiring module (`require::by_string`). The
/// global one is the command bar's; code run over MCP gets its own (see
/// `report`).
pub(crate) fn install_require(lua: &Lua) -> Result<()> {
    let resolve = lua.create_function(|lua, (script, target): (Value, Value)| {
        let module = match &target {
            Value::String(path) => {
                let path = path.to_str()?.to_string();
                require::by_string(&engine(lua).ctx.dom(), Requirer::of(&script), &path)?
            }
            Value::Integer(_) | Value::Number(_) => {
                let id = f64::from_lua(target.clone(), lua)?;
                let found = crate::hooks::hooks(lua)
                    .ok_or_else(|| mlua::Error::runtime("Unable to require an asset id here"))?
                    .require_asset(id)
                    .map_err(mlua::Error::runtime)?;
                match found {
                    Some(module) => module,
                    None => return Ok(None),
                }
            }
            other => require::module_ref(lua, other)?,
        };
        Ok(Some(LuaInstance::new(module, engine(lua).ctx.clone())))
    })?;
    let compile = lua.create_function(|lua, module: Value| compile(lua, &module))?;
    require::install(lua, resolve, compile)?;
    let global = require::require_for(lua, require::COMMAND_BAR)?;
    lua.globals().set("require", global)
}

/// A module's `Source` as a function, named after the module's full name,
/// in an environment whose `script` is the module and whose `require`
/// resolves from it; other names fall through to the globals.
fn compile(lua: &Lua, module: &Value) -> Result<Function> {
    compile_in(lua, module, lua.globals())
}

/// [`compile`] with `fallback` in place of the globals: the test runner
/// puts `describe`, `it` and `expect` in front of them for a spec.
pub(crate) fn compile_in(lua: &Lua, module: &Value, fallback: Table) -> Result<Function> {
    let referent = require::module_ref(lua, module)?;
    let ctx = engine(lua).ctx.clone();
    let (source, name) = {
        let dom = ctx.dom();
        let instance = dom
            .get_or_destroyed(referent)
            .ok_or_else(crate::property::missing_instance)?;
        let source = match instance.properties().get("Source") {
            Some(Variant::String(text)) => text.clone(),
            _ => String::new(),
        };
        let name = full_name(&dom, referent).unwrap_or_else(|| instance.name().to_string());
        (source, name)
    };
    let scope: Table = lua.create_table()?;
    scope.set("script", module.clone())?;
    scope.set("require", require::require_for(lua, module.clone())?)?;
    let meta = lua.create_table()?;
    meta.set("__index", fallback)?;
    scope.set_metatable(Some(meta))?;
    crate::luau::load_scoped(lua, source, format!("={name}"), scope)
}
