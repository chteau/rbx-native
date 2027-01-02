//! JSON parsing for Roblox API dump format.

use serde::Deserialize;

use crate::class::{
    ClassDescriptor, FunctionDescriptor, MemberDescriptor, ParameterDescriptor, PropertyDescriptor,
};
use crate::enums::EnumDescriptor;

// The dump marks classes with no parent (e.g. `Instance`) with this sentinel
// instead of omitting the field; treat it the same as "no superclass".
const ROOT_SUPERCLASS: &str = "<<<ROOT>>>";

#[derive(Deserialize)]
struct RawDump {
    #[serde(rename = "Classes")]
    classes: Vec<RawClass>,
    #[serde(rename = "Enums")]
    enums: Vec<RawEnum>,
}

#[derive(Deserialize)]
struct RawClass {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Superclass")]
    superclass: Option<String>,
    #[serde(rename = "Members")]
    members: Vec<RawMember>,
    #[serde(rename = "Tags", default)]
    tags: Vec<String>,
}

#[derive(Deserialize)]
struct RawMember {
    #[serde(rename = "MemberType")]
    member_type: String,
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "ValueType")]
    value_type: Option<RawValueType>,
    // A function's: one `{Name}`, or a list of them for a tuple.
    #[serde(rename = "ReturnType", default)]
    return_type: serde_json::Value,
    // Only Property members carry this; Function/Event/Callback members
    // share the same struct but have no Category, so it must default rather
    // than fail deserialization for them.
    #[serde(rename = "Category", default)]
    category: String,
    #[serde(rename = "Tags", default)]
    tags: Vec<String>,
    // Same story as Category: only Property members carry a Serialization
    // object, so a Function/Event/Callback member falls back to the default
    // (both flags false, never read since those members are filtered out
    // before a PropertyDescriptor is built).
    #[serde(rename = "Serialization", default)]
    serialization: RawSerialization,
    // `{Read, Write}` on a property, a plain string on other members.
    #[serde(rename = "Security", default)]
    security: serde_json::Value,
    // `{Read, Write}` lists on a property, one list on other members.
    #[serde(rename = "Capabilities", default)]
    capabilities: serde_json::Value,
    // `Full-API-Dump.json` only: a property's value on a fresh instance.
    #[serde(rename = "Default", default)]
    default: Option<String>,
    #[serde(rename = "SimulationAccess", default)]
    simulation: bool,
    #[serde(rename = "Parameters", default)]
    parameters: Vec<RawParameter>,
    #[serde(rename = "ThreadSafety", default)]
    thread_safety: String,
}

#[derive(Deserialize)]
struct RawParameter {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Type")]
    value_type: RawValueType,
    #[serde(rename = "Default", default)]
    default: Option<String>,
}

#[derive(Deserialize)]
struct RawValueType {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Category", default)]
    category: String,
}

#[derive(Deserialize, Default)]
struct RawSerialization {
    #[serde(rename = "CanLoad", default)]
    can_load: bool,
    #[serde(rename = "CanSave", default)]
    can_save: bool,
}

#[derive(Deserialize)]
struct RawEnum {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Items")]
    items: Vec<RawEnumItem>,
}

#[derive(Deserialize)]
struct RawEnumItem {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Value")]
    value: u32,
    #[serde(rename = "LegacyNames", default)]
    legacy_names: Vec<String>,
}

/// Parses a Roblox API dump JSON into class and enum descriptors.
pub(crate) fn parse_dump(
    json: &str,
) -> Result<(Vec<ClassDescriptor>, Vec<EnumDescriptor>), serde_json::Error> {
    let raw: RawDump = serde_json::from_str(json)?;

    let classes = raw.classes.into_iter().map(convert_class).collect();
    let enums = raw.enums.into_iter().map(convert_enum).collect();

    Ok((classes, enums))
}

impl RawMember {
    /// See [`MemberDescriptor::scriptable`].
    fn scriptable(&self) -> bool {
        let roblox_only = matches!(
            self.security.as_str(),
            Some("RobloxScriptSecurity" | "RobloxSecurity" | "LocalUserSecurity")
        );
        !roblox_only && !self.tags.iter().any(|tag| tag == "NotScriptable")
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        let one = |raw: &RawParameter| ParameterDescriptor {
            name: raw.name.clone(),
            value_type: raw.value_type.name.clone(),
            category: raw.value_type.category.clone(),
            default: raw.default.clone(),
        };
        self.parameters.iter().map(one).collect()
    }
}

fn convert_class(raw: RawClass) -> ClassDescriptor {
    let superclass = raw.superclass.filter(|name| name != ROOT_SUPERCLASS);

    let functions = raw
        .members
        .iter()
        .filter(|member| member.member_type == "Function")
        .map(|member| FunctionDescriptor {
            name: member.name.clone(),
            deprecated: member.tags.iter().any(|tag| tag == "Deprecated"),
            return_type: match &member.return_type {
                serde_json::Value::Array(_) => "Tuple".to_owned(),
                single => single["Name"].as_str().unwrap_or("void").to_owned(),
            },
            return_category: member.return_type["Category"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            parameters: member.parameters(),
            scriptable: member.scriptable(),
            simulation: member.simulation,
            parallel: member.thread_safety == "Safe",
            capabilities: (member.capabilities.as_array().into_iter().flatten())
                .filter_map(|name| name.as_str().map(str::to_owned))
                .collect(),
        })
        .collect();
    let members_of = |kind: &str| {
        raw.members
            .iter()
            .filter(|member| member.member_type == kind)
            .map(|member| MemberDescriptor {
                name: member.name.clone(),
                scriptable: member.scriptable(),
                simulation: member.simulation,
                parameters: member.parameters(),
            })
            .collect()
    };
    let events = members_of("Event");
    let callbacks = members_of("Callback");
    // Function/Event/Callback members share the same list; only properties
    // carry a ValueType and matter for serialized instance data.
    let properties = raw
        .members
        .into_iter()
        .filter(|member| member.member_type == "Property")
        .filter_map(|member| {
            member.value_type.map(|value_type| PropertyDescriptor {
                name: member.name,
                value_type: value_type.name,
                type_category: value_type.category,
                category: member.category,
                tags: member.tags,
                can_load: member.serialization.can_load,
                can_save: member.serialization.can_save,
                script_writable: member.security["Write"] != "NotAccessibleSecurity",
                roblox_write: member.security["Write"] == "RobloxScriptSecurity",
                engine_write: member.security["Write"] == "RobloxSecurity",
                roblox_read: member.security["Read"] == "RobloxScriptSecurity",
                game_read_lacks: game_lacks(&member.security["Read"], &member.capabilities["Read"]),
                game_write_lacks: game_lacks(
                    &member.security["Write"],
                    &member.capabilities["Write"],
                ),
                dump_default: member.default,
                simulation: member.simulation,
            })
        })
        .collect();

    ClassDescriptor {
        name: raw.name,
        superclass,
        properties,
        functions,
        events,
        callbacks,
        tags: raw.tags,
    }
}

/// The first capability a game script lacks for a member with this
/// security and capability list: the plugin and local-user securities, or
/// any capability game scripts never hold. A list that mixes one in with
/// ordinary ones is refused too (`ScreenGui.InputSinkEnabled`, `UI` +
/// `PluginOrOpenCloud`, errors in a Studio game script).
fn game_lacks(security: &serde_json::Value, capabilities: &serde_json::Value) -> Option<String> {
    const KEPT: [&str; 5] = [
        "PluginOrOpenCloud",
        "Plugin",
        "LocalUser",
        "InternalTest",
        "RobloxScript",
    ];
    match security.as_str() {
        Some("PluginSecurity") => return Some("Plugin".to_owned()),
        Some("LocalUserSecurity") => return Some("LocalUser".to_owned()),
        Some("None") => {}
        _ => return None,
    }
    let list: Vec<&str> = capabilities
        .as_array()?
        .iter()
        .filter_map(|c| c.as_str())
        .collect();
    list.into_iter()
        .find(|c| KEPT.contains(c))
        .map(str::to_owned)
}

fn convert_enum(raw: RawEnum) -> EnumDescriptor {
    let legacy = raw
        .items
        .iter()
        .flat_map(|item| item.legacy_names.iter().map(|n| (n.clone(), item.value)))
        .collect();
    EnumDescriptor {
        name: raw.name,
        items: raw
            .items
            .into_iter()
            .map(|item| (item.name, item.value))
            .collect(),
        legacy,
    }
}
