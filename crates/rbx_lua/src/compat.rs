//! Spellings Roblox still answers to though they left its docs long ago:
//! lowercase method names (`part:findFirstChild`, `signal:connect`,
//! `children`), and an `Instance` method read off `game` as a plain value
//! (`local Clone = game.Clone`), which old plugins use to call it on other
//! instances.

use mlua::{Function, Lua, Result, Table, Value};
use rbx_reflection::{Member, ReflectionDatabase};

const CACHE: &str = "rbxn.method_aliases";

/// Instance methods a script may read off `game` and call on any instance.
const INSTANCE_METHODS: &[&str] = &[
    "ClearAllChildren",
    "Clone",
    "Destroy",
    "FindFirstAncestor",
    "FindFirstAncestorOfClass",
    "FindFirstAncestorWhichIsA",
    "FindFirstChild",
    "FindFirstChildOfClass",
    "FindFirstChildWhichIsA",
    "FindFirstDescendant",
    "GetAttribute",
    "GetAttributes",
    "GetChildren",
    "GetDescendants",
    "GetFullName",
    "GetPropertyChangedSignal",
    "IsA",
    "IsAncestorOf",
    "IsDescendantOf",
    "SetAttribute",
    "WaitForChild",
];

/// A function that calls `self[name](self, ...)`, made once per name.
fn forwarder(lua: &Lua, name: &str) -> Result<Function> {
    let cache = match lua.named_registry_value::<Option<Table>>(CACHE)? {
        Some(cache) => cache,
        None => {
            let cache = lua.create_table()?;
            lua.set_named_registry_value(CACHE, cache.clone())?;
            cache
        }
    };
    if let Some(found) = cache.get::<Option<Function>>(name)? {
        return Ok(found);
    }
    let made: Function = lua
        .load(
            r#"
            local name = ...
            local this
            this = function(self, ...)
                local method = self[name]
                -- Resolving back to this very forwarder: the object has no
                -- such method (`game:Clone()`), not a reason to recurse.
                if method == this then
                    error(name .. " is not a valid member of " .. tostring(self), 2)
                end
                return method(self, ...)
            end
            return this
            "#,
        )
        .set_name("=alias")
        .call(name)?;
    cache.set(name, made.clone())?;
    Ok(made)
}

/// The current name for a deprecated lowercase one: `children` is
/// `GetChildren`, anything else is capitalised. `None` when `key` does not
/// start lowercase.
fn current_name(key: &str) -> Option<String> {
    if key == "children" {
        return Some("GetChildren".to_string());
    }
    let mut chars = key.chars();
    let first = chars.next()?;
    first
        .is_ascii_lowercase()
        .then(|| first.to_ascii_uppercase().to_string() + chars.as_str())
}

/// For a lowercase `key`, a function forwarding to the current method;
/// `None` otherwise.
pub(crate) fn lowercase_method(lua: &Lua, key: &str) -> Result<Option<Value>> {
    match current_name(key) {
        Some(name) => Ok(Some(Value::Function(forwarder(lua, &name)?))),
        None => Ok(None),
    }
}

/// What a lowercase-first member of an instance stands for.
pub(crate) enum OldMember {
    /// A property or event, under the name it has today.
    Named(String),
    /// A method, forwarded to today's.
    Method(Function),
}

/// The member of `class` an old lowercase spelling still reaches
/// (`part.position`, `part.brickColor`, `folder:children()`). `None` for
/// one that is no member: Studio says so for `part.cframe`, which was never
/// spelled that way, and a child of that name is found instead.
pub(crate) fn old_member(
    lua: &Lua,
    db: &ReflectionDatabase,
    class: &str,
    key: &str,
) -> Result<Option<OldMember>> {
    let Some(name) = current_name(key) else {
        return Ok(None);
    };
    let name = match name.as_str() {
        "Cframe" => "CFrame".to_owned(),
        "Angularvelocity" => "AngularVelocity".to_owned(),
        _ => name,
    };
    // The dump lists most of the old names itself; these it leaves out.
    let unlisted = match key {
        "name" | "parent" => true,
        "position" | "size" => db.is_subclass_of(class, "BasePart"),
        _ => false,
    };
    let is_member = |name: &str| db.resolve_member(class, name);
    if unlisted
        || (db.resolve_property(class, key).is_some()
            && db.resolve_property(class, &name).is_some())
        || matches!(is_member(key), Some((_, Member::Event(_))))
            && matches!(is_member(&name), Some((_, Member::Event(_))))
    {
        return Ok(Some(OldMember::Named(name)));
    }
    if matches!(is_member(&name), Some((_, Member::Function(_)))) {
        return forwarder(lua, &name).map(|f| Some(OldMember::Method(f)));
    }
    Ok(None)
}

/// The deprecated lowercase methods of the datatypes (`cf:inverse()`,
/// `cf:components()`, `c:lerp(…)`), forwarded to the current ones.
pub(crate) fn datatype_method(lua: &Lua, key: &str) -> Result<Option<Value>> {
    let current = match key {
        "components" | "getComponents" => "GetComponents",
        "lerp"
        | "inverse"
        | "toWorldSpace"
        | "toObjectSpace"
        | "pointToWorldSpace"
        | "pointToObjectSpace"
        | "vectorToWorldSpace"
        | "vectorToObjectSpace"
        | "dot"
        | "cross"
        | "fuzzyEq"
        | "toEulerAnglesXYZ"
        | "toEulerAnglesYXZ"
        | "toAxisAngle"
        | "toOrientation"
        | "toHSV"
        | "toHex"
        | "angle"
        | "abs"
        | "floor"
        | "ceil"
        | "sign" => {
            return lowercase_method(lua, key);
        }
        _ => return Ok(None),
    };
    Ok(Some(Value::Function(forwarder(lua, current)?)))
}

/// `game.Clone` and the like: a forwarding function for an `Instance`
/// method, so it works on whatever instance it is called with.
pub(crate) fn instance_method(lua: &Lua, key: &str) -> Result<Option<Value>> {
    if INSTANCE_METHODS.contains(&key) {
        return Ok(Some(Value::Function(forwarder(lua, key)?)));
    }
    match current_name(key) {
        // `game:service("Players")`, `game:getService(…)`.
        Some(name) if name == "Service" => Ok(Some(Value::Function(forwarder(lua, "GetService")?))),
        Some(name)
            if INSTANCE_METHODS.contains(&name.as_str())
                || matches!(name.as_str(), "GetService" | "FindService" | "IsLoaded") =>
        {
            Ok(Some(Value::Function(forwarder(lua, &name)?)))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::current_name;

    #[test]
    fn lowercase_names_map_to_the_current_ones() {
        assert_eq!(
            current_name("findFirstChild").as_deref(),
            Some("FindFirstChild")
        );
        assert_eq!(current_name("connect").as_deref(), Some("Connect"));
        assert_eq!(current_name("children").as_deref(), Some("GetChildren"));
        assert_eq!(current_name("Name"), None);
    }
}
