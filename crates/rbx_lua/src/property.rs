//! Generic property bridge: one `__index`/`__newindex` pair for all 2459
//! reflected properties, validated against the reflection database.

mod aliases;
pub mod clock;
pub(crate) mod from_lua;
mod limits;
pub(crate) mod pseudo;
pub(crate) mod to_lua;
mod unset;

use mlua::{Lua, Result, Value};
use rbx_dom::{Content, Ref, Variant};

use crate::ctx::Ctx;
use crate::description;
use unset::{engine_default, zero_of};

pub(crate) fn missing_instance() -> mlua::Error {
    mlua::Error::runtime("instance has been destroyed")
}

/// Reads a property, returning `Ok(None)` when the class has no such member, so
/// the caller can fall back to a child lookup before erroring out.
pub(crate) fn get(lua: &Lua, ctx: &Ctx, referent: Ref, name: &str) -> Result<Option<Value>> {
    if let Some(value) = pseudo::get(lua, ctx, referent, name)? {
        return Ok(Some(value));
    }

    let (value_type, stored) = {
        let dom = ctx.dom();
        // A destroyed instance still reads as it was when it went.
        let instance = dom
            .get_or_destroyed(referent)
            .ok_or_else(missing_instance)?;
        let Some(descriptor) = ctx.database().resolve_property(instance.class(), name) else {
            return Ok(None);
        };
        // Not there for any script (`HumanoidDescription.AccessoryBlob`):
        // Studio's Command Bar says it is not a valid member, as for a typo.
        if descriptor.tags.iter().any(|tag| tag == "NotScriptable") {
            return Ok(None);
        }
        if descriptor.roblox_read {
            return Err(mlua::Error::runtime(format!(
                "The current thread cannot read '{}' (lacking capability RobloxScript)",
                descriptor.name
            )));
        }
        // Whichever name the file stored it under, or the class default:
        // `part.Transparency` on a part a hand-written file left it off of
        // reads `0`, as it would in Roblox.
        // An unset asset id (`Instance.new("Decal").Texture`) has no
        // recorded default of its own: Roblox reads its `Content` twin's
        // default, or "".
        let stored = crate::csg::saved_property(instance, name)
            .or_else(|| {
                let stored = ctx.database().stored_or_default(instance, name);
                stored.map(|(_, value)| value.clone())
            })
            .or_else(|| ctx.database().content_id_default(instance.class(), name))
            .or_else(|| engine_default(ctx, instance.class(), &descriptor.name));
        (descriptor.value_type.clone(), stored)
    };

    // Neither stored nor recorded: a value only a running engine computes
    // (`AbsoluteSize` before anything laid the object out). Roblox never
    // hands such a property back as nil, so it reads as its type's zero.
    // An enum the engine fills in (`Player.CameraMode`) reads as its item
    // numbered 0, where every such enum starts (`Classic`, `UserChoice`).
    let enum_zero = || {
        ctx.database()
            .enum_name(&value_type, 0)
            .map(|_| Variant::Enum(0))
    };
    // A model whose `PrimaryPart` was moved out of it has none.
    if name == "PrimaryPart" {
        if let Some(Variant::Ref(part)) = &stored {
            if !crate::instance::tree::is_ancestor_of(&ctx.dom(), referent, *part) {
                return Ok(Some(Value::Nil));
            }
        }
    }
    if stored.is_none() && ctx.holds_game(referent, name) {
        return crate::game::LuaGame::shared(lua, ctx).map(Some);
    }
    let Some(stored) = stored.or_else(|| zero_of(&value_type)).or_else(enum_zero) else {
        return Ok(Some(Value::Nil));
    };
    to_lua::variant_to_lua(lua, ctx, name, &value_type, &stored).map(Some)
}

/// `Instance:ResetPropertyToDefault`: drops what the instance stores for
/// `name`, so it reads as the class default again. `Ok(false)` when the class
/// has no such property.
pub(crate) fn reset(ctx: &Ctx, referent: Ref, name: &str) -> Result<bool> {
    ctx.check_write(referent)?;
    let keys: Vec<String> = {
        let dom = ctx.dom();
        let instance = dom
            .get_or_destroyed(referent)
            .ok_or_else(missing_instance)?;
        let database = ctx.database();
        if database.resolve_property(instance.class(), name).is_none() {
            return Ok(false);
        }
        database
            .stored_names(instance.class(), name)
            .into_iter()
            .map(str::to_owned)
            .filter(|key| instance.properties().contains_key(key.as_str()))
            .collect()
    };
    for key in keys {
        ctx.dom_mut()
            .remove_property(referent, &key)
            .map_err(|error| mlua::Error::runtime(error.to_string()))?;
    }
    Ok(true)
}

/// Refuses a script's write to a property the dump tags `ReadOnly`
/// (`part.Mass = 5`), in Roblox's words. The engine's own writes don't come
/// through here.
pub(crate) fn refuse_read_only(ctx: &Ctx, class: &str, name: &str) -> Result<()> {
    match ctx.database().resolve_property(class, name) {
        Some(found) if found.tags.iter().any(|tag| tag == "ReadOnly") => {
            Err(mlua::Error::runtime(format!(
                "Unable to assign property {}. Property is read only",
                found.name
            )))
        }
        _ => Ok(()),
    }
}

/// Writes a property, returning `Ok(false)` when the class has no such member.
pub(crate) fn set(ctx: &Ctx, referent: Ref, name: &str, value: &Value) -> Result<bool> {
    let (before, piece) = {
        let dom = ctx.dom();
        let piece = description::property(&dom, referent, name);
        (description::link(&dom, referent), piece)
    };
    let done = ctx.script_write(referent, name, || write(ctx, referent, name, value))?;
    if let Some(piece) = piece {
        let mut dom = ctx.dom_mut();
        description::property_wrote(&mut dom, piece, &mut |dom, r| ctx.remove(dom, r));
    }
    if let Some(before) = before {
        let mut dom = ctx.dom_mut();
        // Its `BodyPart` may be another now: both follow.
        let after = description::link(&dom, referent);
        description::child_changed(&mut dom, before);
        if let Some(after) = after.filter(|after| *after != before) {
            description::child_changed(&mut dom, after);
        }
    }
    Ok(done)
}

fn write(ctx: &Ctx, referent: Ref, name: &str, value: &Value) -> Result<bool> {
    ctx.check_write(referent)?;
    if pseudo::set(ctx, referent, name, value)? {
        return Ok(true);
    }

    let (value_type, key, existing) = {
        let dom = ctx.dom();
        // A destroyed instance still reads as it was when it went.
        let instance = dom
            .get_or_destroyed(referent)
            .ok_or_else(missing_instance)?;
        let Some(descriptor) = ctx.database().resolve_property(instance.class(), name) else {
            return Ok(false);
        };
        // Hidden from scripts both ways, as `get` has it.
        if descriptor.tags.iter().any(|tag| tag == "NotScriptable") {
            return Ok(false);
        }
        if !descriptor.script_writable {
            return Err(mlua::Error::runtime(format!(
                "The current thread cannot write '{}' (lacking capability NotAccessible)",
                descriptor.name
            )));
        }
        if descriptor.roblox_write || descriptor.engine_write {
            let lacks = match descriptor.engine_write {
                true => "RobloxEngine",
                false => "RobloxScript",
            };
            return Err(mlua::Error::runtime(format!(
                "The current thread cannot write '{}' (lacking capability {lacks})",
                descriptor.name
            )));
        }
        // Under the name the file stored it as, or else the one Roblox saves
        // it under, `size`, `Color3uint8`, which is what the renderer and
        // the save path read. The default, when there is one, says which
        // representation that name holds.
        let database = ctx.database();
        let (key, existing) = match database.stored_or_default(instance, name) {
            Some((key, value)) => (key.to_owned(), Some(value.clone())),
            None => (
                database.stored_names(instance.class(), name)[0].to_owned(),
                None,
            ),
        };
        (descriptor.value_type.clone(), key, existing)
    };

    // `game` is no DOM node a `Variant` could name (`ObjectValue.Value =
    // game`): the context remembers who points at it.
    let is_class = ctx.database().class(&value_type).is_some();
    let to_game = value_type == "Instance"
        && matches!(value, Value::UserData(data) if data.is::<crate::game::LuaGame>());
    if is_class {
        ctx.point_at_game(referent, name, to_game);
    }
    let cleared = to_game || value.is_nil();

    // `Variant` has no null reference: clearing an object property (`Adornee
    // = nil`, `PrimaryPart = nil`) erases the entry, which reads back as nil.
    if cleared && is_class {
        if existing.is_some() {
            ctx.dom_mut()
                .remove_property(referent, &key)
                .map_err(|error| mlua::Error::runtime(error.to_string()))?;
        }
        return Ok(true);
    }
    let variant = from_lua::lua_to_variant(ctx, name, &value_type, value)?;
    limits::refuse(ctx, referent, name, &variant)?;
    let variant = keep_representation(
        existing.as_ref(),
        limits::settle(ctx, referent, name, variant),
    );
    // Writing the default an instance doesn't store (`part.Anchored =
    // part.Anchored` on a fresh part) changes nothing either, but storing it
    // would log a change and mark the place unsaved.
    if existing.as_ref() == Some(&variant) {
        return Ok(true);
    }
    let twin = twin_write(ctx, referent, name, &variant);
    ctx.dom_mut()
        .set_property(referent, &key, variant)
        .map_err(|error| mlua::Error::runtime(error.to_string()))?;
    if let Some((twin, value)) = twin {
        ctx.dom_mut()
            .set_property(referent, &twin, value)
            .map_err(|error| mlua::Error::runtime(error.to_string()))?;
    }
    Ok(true)
}

/// A ContentId and its `Content` twin (`TextureID` and `TextureContent`)
/// are one property in Roblox: a write to either reads back through the
/// other. What the twin then holds, when `name` has one.
fn twin_write(
    ctx: &Ctx,
    referent: Ref,
    name: &str,
    variant: &Variant,
) -> Option<(String, Variant)> {
    let dom = ctx.dom();
    let class = dom.get_or_destroyed(referent)?.class().to_owned();
    let database = ctx.database();
    let text = |s: &str| match s {
        "" => Content::None,
        uri => Content::Uri(uri.to_owned()),
    };
    match variant {
        Variant::String(id) => database
            .content_twin(&class, name)
            .map(|twin| (twin, Variant::Content(text(id)))),
        Variant::Content(content) => {
            let id = database.content_id_of_twin(&class, name)?;
            let uri = match content {
                Content::Uri(uri) => uri.clone(),
                Content::None | Content::Object(_) => String::new(),
            };
            let key = database.stored_names(&class, &id)[0].to_owned();
            Some((key, Variant::String(uri)))
        }
        _ => None,
    }
}

/// Narrows a freshly built `Variant` to the representation the file already used
/// for that property, so an edited place re-serializes byte-compatibly instead of
/// switching a `Color3uint8` column to `Color3` or a float's width.
fn keep_representation(existing: Option<&Variant>, value: Variant) -> Variant {
    match (existing, &value) {
        (Some(Variant::Color3uint8 { .. }), Variant::Color3(color)) => {
            let [r, g, b] = limits::part_color(color);
            Variant::Color3uint8 { r, g, b }
        }
        (Some(Variant::Float64(_)), Variant::Float32(v)) => Variant::Float64(*v as f64),
        (Some(Variant::Float32(_)), Variant::Float64(v)) => Variant::Float32(*v as f32),
        (Some(Variant::Int64(_)), Variant::Int32(v)) => Variant::Int64(i64::from(*v)),
        (Some(Variant::Int32(_)), Variant::Int64(v)) => Variant::Int32(*v as i32),
        // A ContentId the file held as a `Content` URI (see
        // `rbx_xml::value::content`) stays one.
        (Some(Variant::Content(_)), Variant::String(uri)) => {
            Variant::Content(rbx_dom::Content::Uri(uri.clone()))
        }
        _ => value,
    }
}
