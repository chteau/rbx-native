//! Class and property descriptors from the Roblox API dump.

/// Metadata for a single property on a class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyDescriptor {
    pub name: String,
    pub value_type: String,
    /// The dump's category for that type (`Class`, `Enum`, `Primitive`).
    pub type_category: String,
    /// The dump's `Category` field (e.g. `"Data"`, `"Appearance"`,
    /// `"Part"`), used to group properties the way Studio's own Properties
    /// panel does. Always present in the dump, no `Option` needed.
    pub category: String,
    /// The dump's per-property `Tags` (e.g. `Hidden`, `Deprecated`,
    /// `ReadOnly`, `NotReplicated`). Empty when the property carries none.
    pub tags: Vec<String>,
    /// The dump's `Serialization.CanLoad`/`CanSave`: whether Studio can
    /// read/write this property to a file. Always present for a Property
    /// member in the dump, no `Option` needed.
    pub can_load: bool,
    pub can_save: bool,
    /// False when the dump's write security is `NotAccessibleSecurity`
    /// (`MeshPart.MeshId`): no script, plugin or command bar may set it.
    pub script_writable: bool,
    /// True when the dump's write security is `RobloxScriptSecurity`
    /// (`Highlight.LineThickness`): game scripts may not set it.
    pub roblox_write: bool,
    /// Only the engine itself writes it (`Player.Presence`).
    pub engine_write: bool,
    /// The same for reading (`AvatarCollisionRules.LegacyCollisionMode`).
    pub roblox_read: bool,
    /// The capability a game script lacks to read this, when the dump
    /// keeps it for plugins, Open Cloud, the local user or Roblox's tests
    /// (`Model.LevelOfDetail`: `PluginOrOpenCloud`).
    pub game_read_lacks: Option<String>,
    /// The same for writing (`Workspace.FilteringEnabled`: `Plugin`).
    pub game_write_lacks: Option<String>,
    /// What a fresh instance reads, as the dump spells it (`"Stereo"`,
    /// `"0 1 0 1 1 0 "`), from Roblox's `Full-API-Dump.json`; the plain dump has
    /// none unless `rbx_studio::live_dump` copied them in.
    pub dump_default: Option<String>,
    /// The dump's `SimulationAccess`: Server Authority predicts it, and a
    /// `RunService:BindToSimulation` function may touch it.
    pub simulation: bool,
}

impl PropertyDescriptor {
    /// Whether Studio's own Properties panel never lists this property at
    /// all, e.g. `BasePart.Position`/`Orientation`: exposed only through the
    /// dedicated Position/Orientation UI, never as a raw property row.
    pub fn is_hidden(&self) -> bool {
        self.tags.iter().any(|tag| tag == "Hidden")
    }

    /// Whether the dump tags the property `Deprecated`: an old spelling of
    /// a property kept under a newer name (`className`, `Fire.size`), or one
    /// superseded or inert (`Sound.Pitch`, `FormFactorPart.FormFactor`).
    pub fn is_deprecated(&self) -> bool {
        self.tags.iter().any(|tag| tag == "Deprecated")
    }

    /// Whether the property should render with no edit affordance. The dump
    /// sets `ReadOnly` and `Serialization.CanSave: false` independently,
    /// many `ReadOnly` properties still report `CanSave: true`: so both
    /// signals feed the one read-only treatment rather than two separate
    /// checks in callers.
    pub fn is_read_only(&self) -> bool {
        !self.can_save || self.tags.iter().any(|tag| tag == "ReadOnly")
    }
}

/// Metadata for a Roblox class, including its superclass and properties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassDescriptor {
    pub name: String,
    pub superclass: Option<String>,
    pub properties: Vec<PropertyDescriptor>,
    /// The class's own `Function` members (`FindPartOnRay`, `isA`), each
    /// with whether the dump tags it `Deprecated`.
    pub functions: Vec<FunctionDescriptor>,
    /// The class's own `Event` members (`Touched`, `Changed`).
    pub events: Vec<MemberDescriptor>,
    /// The class's own `Callback` members (`OnInvoke`), set, never read.
    pub callbacks: Vec<MemberDescriptor>,
    /// Class tags from the API dump (e.g. `Service`, `NotCreatable`,
    /// `NotBrowsable`). Empty when the class carries none.
    pub tags: Vec<String>,
}

/// A `Function` member of a class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionDescriptor {
    pub name: String,
    pub deprecated: bool,
    /// The dump's `ReturnType` name (`void`, `Array`, `Instance`), `Tuple`
    /// for a list of several.
    pub return_type: String,
    /// The dump's category for that type (`Class`, `Enum`, `Primitive`).
    pub return_category: String,
    pub parameters: Vec<ParameterDescriptor>,
    /// See [`MemberDescriptor::scriptable`].
    pub scriptable: bool,
    /// See [`PropertyDescriptor::simulation`].
    pub simulation: bool,
    /// Whether an Actor's script may call it in parallel.
    pub parallel: bool,
    /// The capabilities a sandboxed script needs to call it.
    pub capabilities: Vec<String>,
}

/// One argument of a function or an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParameterDescriptor {
    pub name: String,
    pub value_type: String,
    pub category: String,
    /// What leaving it out means, as the dump spells it (`false`, `nil`).
    pub default: Option<String>,
}

impl FunctionDescriptor {
    /// Whether the method hands back a table: an `Array`, `Dictionary`,
    /// `Map` or `Objects`, never an optional one (`Dictionary?`).
    pub fn returns_table(&self) -> bool {
        matches!(
            self.return_type.as_str(),
            "Array" | "Dictionary" | "Map" | "Objects"
        )
    }
}

/// An `Event` or `Callback` member of a class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberDescriptor {
    pub name: String,
    /// Whether a game script or plugin may touch it at all: false for a
    /// member the dump tags `NotScriptable` or keeps to Roblox's own code
    /// (`RobloxScriptSecurity`, `RobloxSecurity`, `LocalUserSecurity`).
    pub scriptable: bool,
    /// See [`PropertyDescriptor::simulation`].
    pub simulation: bool,
    pub parameters: Vec<ParameterDescriptor>,
}
