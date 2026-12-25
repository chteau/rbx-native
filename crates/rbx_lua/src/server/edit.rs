//! What Edit shares with a Local Run: the services and members that answer
//! the same in Studio's edit DataModel as in a running game (`TweenService`,
//! `Debris`, `PhysicsService`'s groups, `PathfindingService`, Workspace's
//! queries, a part's joints, a `Humanoid`'s states). The command bar and
//! plugins ask here, so both sides have the one implementation; only what
//! needs a running simulation is left out.
//!
//! The simulation itself is `rbx_sim`'s, which this crate can't reach: the
//! editor lends it ([`set_edit_world`]). Without one the services still
//! answer, and what only the simulation knows is left to the caller.

mod own;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;

use mlua::{Lua, MultiValue, Result, Value};
use rbx_dom::{Ref, WeakDom};

use super::hooks::{self, ServerHooks};
use super::{CollisionGroups, Physics};
use crate::ctx::Ctx;

/// Makes the [`Physics`] an edited place's scripts ask, over that place and
/// its collision groups.
pub type EditWorld = fn(Rc<RefCell<WeakDom>>, Rc<RefCell<CollisionGroups>>) -> Rc<dyn Physics>;

static WORLD: OnceLock<EditWorld> = OnceLock::new();

/// Lets Edit scripts ask the simulation. The first call wins.
pub fn set_edit_world(world: EditWorld) {
    let _ = WORLD.set(world);
}

struct NoWorld;

impl Physics for NoWorld {
    fn mass(&self, _: Ref) -> Option<f64> {
        None
    }
    fn assembly_mass(&self, _: Ref) -> Option<f64> {
        None
    }
    fn apply_impulse(&self, _: Ref, _: [f64; 3], _: bool) {}
}

/// A VM's [`ServerHooks`] for Edit, as its app data.
struct Shared(Rc<ServerHooks>);

fn shared(lua: &Lua, ctx: &Ctx) -> Rc<ServerHooks> {
    if let Some(shared) = lua.app_data_ref::<Shared>() {
        return shared.0.clone();
    }
    let groups = Rc::new(RefCell::new(CollisionGroups::default()));
    let physics: Rc<dyn Physics> = match WORLD.get() {
        Some(world) => world(ctx.dom_cell(), groups.clone()),
        None => Rc::new(NoWorld),
    };
    let client = Rc::new(Cell::new(false));
    let remotes = super::remote::Shared::default();
    let made = Rc::new(ServerHooks {
        services: super::services::Runtime::new(client.clone(), physics.clone(), remotes.clone()),
        physics,
        groups,
        fired: Rc::default(),
        mark: Cell::new(usize::MAX),
        client: client.clone(),
        remotes: remotes.clone(),
        chat: super::chat::Chat {
            remotes,
            client,
            log: Rc::default(),
        },
        loaded: Rc::new(Cell::new(true)),
        styles: Default::default(),
    });
    lua.set_app_data(Shared(made.clone()));
    made
}

/// Members the simulation answers, by the class that declares them.
const SIMULATED: &[(&str, &[&str])] = &[
    (
        "BasePart",
        &[
            "GetJoints",
            "GetConnectedParts",
            "GetRootPart",
            "GetNoCollisionConstraints",
            "GetTouchingParts",
            "GetVelocityAtPosition",
            "IsGrounded",
            "AngularAccelerationToTorque",
            "TorqueToAngularAcceleration",
            "AssemblyRootPart",
            "AssemblyCenterOfMass",
            "CenterOfMass",
            "CanCollideWith",
            "CanSetNetworkOwnership",
            "SetNetworkOwner",
            "SetNetworkOwnershipAuto",
            "GetNetworkOwner",
            "GetNetworkOwnershipAuto",
            "ApplyImpulse",
            "ApplyAngularImpulse",
            "BreakJoints",
            "MakeJoints",
        ],
    ),
    ("Attachment", &["GetConstraints"]),
    ("Model", &["BreakJoints", "MoveTo"]),
    (
        "Humanoid",
        &[
            "TakeDamage",
            "GetState",
            "SetStateEnabled",
            "GetStateEnabled",
            "LoadAnimation",
        ],
    ),
    ("Team", &["GetPlayers"]),
    ("TextBox", &["IsFocused"]),
    ("Players", &["GetPlayerByUserId"]),
    ("Workspace", &["GetNumAwakeParts"]),
];

/// Joining and breaking surfaces is the editor's own, and so is scaling
/// (it saves an undo step's worth of writes at once).
const EDITORS_OWN: &[&str] = &[
    "JoinToOutsiders",
    "UnjoinFromOutsiders",
    "GetScale",
    "ScaleTo",
    "CurrentPhysicalProperties",
];

/// `class.key` in Edit when it answers as in a run.
pub(crate) fn member(
    lua: &Lua,
    ctx: &Ctx,
    referent: Ref,
    class: &str,
    key: &str,
) -> Result<Option<Value>> {
    let db = ctx.database();
    let is = |base: &str| db.is_subclass_of(class, base);
    match class {
        // Loaded and played by the run's own code, properties included.
        "AnimationTrack" if WORLD.get().is_some() => {
            use crate::hooks::Hooks;
            return shared(lua, ctx).index(lua, ctx, referent, class, key);
        }
        "Sound" if key == "IsPlaying" || key == "IsPaused" => {
            let playing = matches!(
                ctx.dom()
                    .get(referent)
                    .and_then(|i| i.properties().get("Playing")),
                Some(rbx_dom::Variant::Bool(true))
            );
            return Ok(Some(Value::Boolean(playing == (key == "IsPlaying"))));
        }
        "ReflectionService" => return super::reflection::member(lua, ctx, key),
        "ContextActionService" => {
            // Kept for `GetBoundActionInfo`: the editor's keys stay the
            // editor's, so none is ever triggered.
            return super::input::member(lua, None, class, key, super::Device::default());
        }
        "TweenService" | "Tween" => return super::tween::member(lua, referent, class, key),
        "PhysicsService" => return shared(lua, ctx).physics_service(lua, key),
        "Debris" | "EncodingService" | "PathfindingService" | "Path" => {
            let runtime = shared(lua, ctx).services.clone();
            return super::services::member(lua, &runtime, referent, class, key);
        }
        "TextService" if matches!(key, "GetTextSize" | "GetTextBoundsAsync") => {
            let runtime = shared(lua, ctx).services.clone();
            return super::services::member(lua, &runtime, referent, class, key);
        }
        "UserInputService" if key.starts_with(|c: char| c.is_ascii_uppercase()) => {
            // What is held down, not the input events: the editor's keys
            // stay the editor's.
            if matches!(
                key,
                "IsKeyDown"
                    | "IsMouseButtonPressed"
                    | "GetKeysPressed"
                    | "GetMouseButtonsPressed"
                    | "GetMouseDelta"
                    | "GetConnectedGamepads"
                    | "GetGamepadConnected"
                    | "GetNavigationGamepads"
                    | "GetSupportedGamepadKeyCodes"
                    | "IsGamepadButtonDown"
                    | "GetFocusedTextBox"
                    | "GetStringForKeyCode"
                    | "GetLastInputType"
                    | "GetGamepadState"
                    | "GamepadSupports"
                    | "IsNavigationGamepad"
                    | "SetNavigationGamepad"
                    | "GetDeviceAcceleration"
                    | "GetDeviceGravity"
                    | "GetDeviceRotation"
                    | "GetImageForKeyCode"
                    | "RecenterUserHeadCFrame"
            ) {
                let device = super::Device::default();
                return super::input::member(lua, None, class, key, device);
            }
        }
        "GuiService" if key == "GetGuiInset" => {
            // Studio's edit view has no top bar.
            let f = lua.create_function(|lua, _: MultiValue| {
                let zero = || {
                    lua.create_userdata(crate::datatypes::misc::LuaVector2(rbx_dom::Vector2Data {
                        x: 0.0,
                        y: 0.0,
                    }))
                };
                Ok((zero()?, zero()?))
            })?;
            return Ok(Some(Value::Function(f)));
        }
        "Humanoid" if key == "GetAppliedDescription" => {
            let f = lua
                .load("return Instance.new('HumanoidDescription')")
                .set_name("=Humanoid")
                .into_function()?;
            return Ok(Some(Value::Function(f)));
        }
        "Teams" if key == "GetTeams" => {
            let f = lua
                .load(
                    "local self = ... local teams = {} for _, t in self:GetChildren() do \
                     if t:IsA('Team') then table.insert(teams, t) end end return teams",
                )
                .set_name("=Teams")
                .into_function()?;
            return Ok(Some(Value::Function(f)));
        }
        _ => {}
    }
    if hooks::WORLD_ROOT_GROUPS.contains(&key) && is("WorldRoot") {
        return shared(lua, ctx).physics_service(lua, key);
    }
    if !EDITORS_OWN.contains(&key) {
        let runtime = &shared(lua, ctx).services;
        if let Some(value) = super::services::world(lua, runtime, ctx, referent, class, key)? {
            return Ok(Some(value));
        }
    }
    if WORLD.get().is_none() {
        return Ok(None);
    }
    if class == "Workspace" {
        let physics = &shared(lua, ctx).physics;
        if let Some(value) = super::query::member(lua, ctx, physics, key)? {
            return Ok(Some(value));
        }
    }
    let simulated = SIMULATED
        .iter()
        .any(|(base, keys)| keys.contains(&key) && is(base));
    if !simulated {
        return Ok(None);
    }
    shared(lua, ctx).simulated(lua, ctx, referent, class, key)
}

/// Classes whose methods only read and write the place itself, so a run's
/// answer is Edit's too. Nothing here goes online, prompts, saves data or
/// waits for a player; what does stays a game's business.
const PLAIN: &[&str] = &[
    "AnimationNodeDefinition",
    "AudioListener",
    "AudioEmitter",
    "AudioEqualizer",
    "AudioFilter",
    "Camera",
    "CompositeValueCurve",
    "ControlState",
    "CustomEvent",
    "CustomEventReceiver",
    "DataStoreIncrementOptions",
    "DataStoreOptions",
    "DataStoreSetOptions",
    "EulerRotationCurve",
    "FloatCurve",
    "GeometryService",
    "HapticEffect",
    "HumanoidDescription",
    "HumanoidRigDescription",
    "IKControl",
    "JointsService",
    "Keyframe",
    "KeyframeSequence",
    "LocalizationTable",
    "MarkerCurve",
    "Motor",
    "HapticService",
    "VRService",
    "GuiService",
    "DragDetector",
    "UIDragDetector",
    "InputAction",
    "InputBinding",
    "Pose",
    "RotationCurve",
    "SharedTableRegistry",
    "StyleQuery",
    "StyleRule",
    "StyleSheet",
    "TeleportOptions",
    "UIPageLayout",
    "ValueCurve",
    "Vector3Curve",
];

const ANIMATOR: &[&str] = &[
    "GetPlayingAnimationTracks",
    "GetTrackByAnimationId",
    "LoadAnimation",
];

/// The same for single methods of classes that aren't plain throughout.
const PLAIN_MEMBERS: &[(&str, &[&str])] = &[
    (
        "Humanoid",
        &[
            "AddAccessory",
            "BuildRigFromAttachments",
            "EquipTool",
            "GetAccessories",
            "GetBodyPartR15",
            "GetLimb",
            "GetMoveVelocity",
            "RemoveAccessories",
            "ReplaceBodyPartR15",
            "UnequipTools",
            "GetRelativeVelocityAtFloor",
            "PlayEmote",
            "PlayEmoteAsync",
        ],
    ),
    ("Animator", ANIMATOR),
    ("AnimationController", ANIMATOR),
    ("AudioPlayer", &["Play", "Stop"]),
    ("VideoFrame", &["Play", "Pause"]),
    ("RocketPropulsion", &["Fire", "Abort"]),
    (
        "RunService",
        &["BindToSimulation", "GetPredictionStatus", "IsResimulating"],
    ),
    ("ContentProvider", &["GetAssetFetchStatus"]),
    (
        "TeleportService",
        &["GetTeleportSetting", "SetTeleportSetting"],
    ),
    ("BasePart", &["ApplyImpulseAtPosition"]),
    ("Players", &["GetPlayerFromCharacter"]),
    ("StarterGui", &["GetCoreGuiEnabled", "SetCoreGuiEnabled"]),
    ("SoundService", &["GetListener", "SetListener"]),
    (
        "ScrollingFrame",
        &["GetScrollVelocity", "ResetScrollVelocity"],
    ),
    ("Workspace", &["JoinToOutsiders", "UnjoinFromOutsiders"]),
];

/// `class.key` as a run answers it, for what nothing of the editor's own
/// did: asked last, before the member counts as one nobody implements.
pub(crate) fn fallback(
    lua: &Lua,
    ctx: &Ctx,
    referent: Ref,
    class: &str,
    key: &str,
) -> Result<Option<Value>> {
    use crate::hooks::Hooks;
    let own: Value = own::module(lua, ctx)?
        .get::<mlua::Function>("member")?
        .call((class, key))?;
    if !own.is_nil() {
        return Ok(Some(own));
    }
    let db = ctx.database();
    let function = db
        .resolve_member(class, key)
        .is_some_and(|(_, member)| matches!(member, rbx_reflection::Member::Function(_)));
    let wires = matches!(key, "GetConnectedWires" | "GetInputPins" | "GetOutputPins");
    let plain = PLAIN.iter().any(|base| db.is_subclass_of(class, base))
        || (PLAIN_MEMBERS.iter())
            .any(|(base, keys)| keys.contains(&key) && db.is_subclass_of(class, base));
    // `ApplyDescription#apply`: a service module's own call to the simulation.
    let inner = class == "Humanoid" && key.contains('#');
    if !inner && (!function || !(plain || wires)) {
        return Ok(None);
    }
    shared(lua, ctx).index(lua, ctx, referent, class, key)
}

/// One frame of the edited place, `dt` seconds after the last: what plays
/// without a run (tweens).
pub(crate) fn frame(lua: &Lua, dt: f64) -> Result<()> {
    super::tween::step(lua, dt)
}

/// Tells `LogService.MessageOut` what was printed since the last time.
pub(crate) fn tell(lua: &Lua) -> Result<()> {
    let (Some(history), Some(seen)) = (
        crate::engine::engine(lua).host.log_history(),
        lua.app_data_ref::<LogsSeen>().map(|seen| seen.0.clone()),
    ) else {
        return Ok(());
    };
    super::log_out::fire(lua, &history, &seen)
}

/// How many of the Output's lines Edit's `MessageOut` has gone through.
struct LogsSeen(std::rc::Rc<std::cell::Cell<u64>>);

/// Edit's `MessageOut` tells of what `history` gets from now on.
pub(crate) fn hear(lua: &Lua, history: &crate::LogHistory) {
    let seen = std::cell::Cell::new(history.pushed());
    lua.set_app_data(LogsSeen(std::rc::Rc::new(seen)));
}
