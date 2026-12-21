//! Generic property bridge: one `__index`/`__newindex` pair for all 2459
//! reflected properties, validated against the reflection database.

mod aliases;
pub mod clock;
pub(crate) mod from_lua;
pub(crate) mod pseudo;
pub(crate) mod to_lua;

use mlua::{Lua, Result, Value};
use rbx_dom::{Content, Ref, Variant};

use crate::ctx::Ctx;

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
        let stored = ctx
            .database()
            .stored_or_default(instance, name)
            .map(|(_, value)| value.clone())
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
    let Some(stored) = stored.or_else(|| zero_of(&value_type)).or_else(enum_zero) else {
        return Ok(Some(Value::Nil));
    };
    to_lua::variant_to_lua(lua, ctx, name, &value_type, &stored).map(Some)
}

/// What real Studio 0.749 reads for a property a fresh instance has no
/// recorded default for, where that isn't its type's zero or its enum's
/// item 0 (measured in its Command Bar).
fn engine_default(ctx: &Ctx, class: &str, name: &str) -> Option<Variant> {
    use rbx_dom::UDim;
    let database = ctx.database();
    let is = |base: &str| database.is_subclass_of(class, base);
    let item =
        |enum_name: &str, item: &str| database.enum_value(enum_name, item).map(Variant::Enum);
    match name {
        // BrickColor 1, "White": a player on no team.
        "TeamColor" if is("Player") => Some(Variant::BrickColor(1)),
        "CollisionFidelity" if is("TriangleMeshPart") => item("CollisionFidelity", "Box"),
        "FloorMaterial" if is("Humanoid") => item("Material", "Air"),
        "CornerRadius" if is("UICorner") => Some(Variant::UDim(UDim {
            scale: 0.0,
            offset: 8,
        })),
        "SortType" if is("AudioSearchParams") => item("AudioSortType", "Relevance"),
        "AudioSubType" if is("AudioSearchParams") => item("AudioSubType", "Music"),
        "AvatarType" if is("AvatarBodyRules") => item("GameAvatarType", "R15"),
        "AdShape" if is("AdGui") => item("AdShape", "HorizontalRectangle"),
        "PreferredTextSize" if is("GuiService") => item("PreferredTextSize", "Medium"),
        // Not laid out yet (Studio 0.751, a fresh one): a screen or surface
        // reads its 800 by 600 canvas, a grid its 100 by 100 cell.
        "AbsoluteSize" if is("ScreenGui") || is("SurfaceGui") => Some(vector2(800.0, 600.0)),
        "AbsoluteCellSize" if is("UIGridLayout") => Some(vector2(100.0, 100.0)),
        _ => None,
    }
}

fn vector2(x: f32, y: f32) -> Variant {
    Variant::Vector2(rbx_dom::Vector2Data { x, y })
}

/// The zero value of a property type, where it has an obvious one.
fn zero_of(value_type: &str) -> Option<Variant> {
    use rbx_dom::{CFrameData, Vector2Data, Vector3Data};
    let origin = Vector3Data {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    Some(match value_type {
        "Vector2" => Variant::Vector2(Vector2Data { x: 0.0, y: 0.0 }),
        "Vector3" => Variant::Vector3(origin),
        "CFrame" => Variant::CFrame(CFrameData {
            position: origin,
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
        "float" => Variant::Float32(0.0),
        "double" => Variant::Float64(0.0),
        "int" => Variant::Int32(0),
        "int64" => Variant::Int64(0),
        "bool" => Variant::Bool(false),
        "string" => Variant::String(String::new()),
        // An asset nothing set (`Decal.ColorMapContent`): `Content.none`.
        "Content" => Variant::Content(rbx_dom::Content::None),
        // `Instance.Capabilities` of a fresh instance: the empty set.
        "SecurityCapabilities" => Variant::SecurityCapabilities(0),
        _ => return None,
    })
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

/// Writes a property, returning `Ok(false)` when the class has no such member.
pub(crate) fn set(ctx: &Ctx, referent: Ref, name: &str, value: &Value) -> Result<bool> {
    ctx.script_write(referent, name, || write(ctx, referent, name, value))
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
        if descriptor.roblox_write {
            return Err(mlua::Error::runtime(format!(
                "The current thread cannot write '{}' (lacking capability RobloxScript)",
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

    // `Variant` has no null reference: clearing an object property (`Adornee
    // = nil`, `PrimaryPart = nil`) erases the entry, which reads back as nil.
    if value.is_nil() && ctx.database().class(&value_type).is_some() {
        if existing.is_some() {
            ctx.dom_mut()
                .remove_property(referent, &key)
                .map_err(|error| mlua::Error::runtime(error.to_string()))?;
        }
        return Ok(true);
    }
    let variant = from_lua::lua_to_variant(ctx, name, &value_type, value)?;
    let variant = keep_representation(existing.as_ref(), clamp_size(ctx, referent, name, variant));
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

/// A part's `Size` as Roblox stores it: each axis within [0.001, 2048].
fn clamp_size(ctx: &Ctx, referent: Ref, name: &str, variant: Variant) -> Variant {
    let Variant::Vector3(size) = variant else {
        return variant;
    };
    let part = matches!(name, "Size" | "size")
        && ctx
            .dom()
            .get_or_destroyed(referent)
            .is_some_and(|i| ctx.database().is_subclass_of(i.class(), "BasePart"));
    if !part {
        return variant;
    }
    let axis = |v: f32| v.clamp(0.001, 2048.0);
    Variant::Vector3(rbx_dom::Vector3Data {
        x: axis(size.x),
        y: axis(size.y),
        z: axis(size.z),
    })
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
            let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            Variant::Color3uint8 {
                r: channel(color.r),
                g: channel(color.g),
                b: channel(color.b),
            }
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
