//! Properties scripts read and write under one name while Roblox saves them
//! under another, measured in Studio 0.751's Command Bar and the files it
//! saves:
//!
//! - `UICorner.CornerRadius` is saved as the four `TopLeftRadius`..
//!   `BottomLeftRadius`; it reads back the top-left one and a write sets all
//!   four. Older files hold only `CornerRadius`.
//! - `GuiObject.Transparency` is `BackgroundTransparency`.
//! - `ScreenGui.IgnoreGuiInset` is saved as `ScreenInsets`: on is
//!   `DeviceSafeInsets`, off `CoreUISafeInsets`, and it reads on for every
//!   inset but `CoreUISafeInsets`.
//! - `WeldConstraint.Enabled` is saved as `State`, 3 on and 0 off.
//! - `Model.WorldPivot` is saved as `WorldPivotData`.

use mlua::{Lua, Result, Value};
use rbx_dom::{Ref, UDim, Variant};

use super::from_lua::lua_to_variant;
use super::missing_instance;
use super::to_lua::variant_to_lua;
use crate::ctx::Ctx;

const CORNERS: [&str; 4] = [
    "TopLeftRadius",
    "TopRightRadius",
    "BottomRightRadius",
    "BottomLeftRadius",
];
const DEVICE_SAFE_INSETS: u32 = 1;
const CORE_UI_SAFE_INSETS: u32 = 2;
const WELD_ON: i32 = 3;
const WELD_OFF: i32 = 0;

enum Alias {
    CornerRadius,
    Transparency,
    IgnoreGuiInset,
    WeldEnabled,
    WorldPivot,
}

fn alias(ctx: &Ctx, referent: Ref, name: &str) -> Result<Option<Alias>> {
    let dom = ctx.dom();
    let class = dom
        .get_or_destroyed(referent)
        .ok_or_else(missing_instance)?
        .class();
    let is = |base: &str| ctx.database().is_subclass_of(class, base);
    Ok(match name {
        "CornerRadius" if is("UICorner") => Some(Alias::CornerRadius),
        "Transparency" if is("GuiObject") => Some(Alias::Transparency),
        "IgnoreGuiInset" if is("ScreenGui") => Some(Alias::IgnoreGuiInset),
        "Enabled" if class == "WeldConstraint" => Some(Alias::WeldEnabled),
        "WorldPivot" if is("Model") => Some(Alias::WorldPivot),
        _ => None,
    })
}

fn stored(ctx: &Ctx, referent: Ref, key: &str) -> Option<Variant> {
    ctx.dom()
        .get_or_destroyed(referent)?
        .properties()
        .get(key)
        .cloned()
}

fn is_zero(radius: &Variant) -> bool {
    matches!(radius, Variant::UDim(UDim { scale, offset: 0 }) if *scale == 0.0)
}

/// Reads an aliased property, `Ok(None)` for any other.
pub(super) fn get(lua: &Lua, ctx: &Ctx, referent: Ref, name: &str) -> Result<Option<Value>> {
    let Some(alias) = alias(ctx, referent, name)? else {
        return Ok(None);
    };
    let variant = match alias {
        // As the renderer has it: corners all zero beside a real
        // `CornerRadius` come from a writer that didn't know them.
        Alias::CornerRadius => {
            let corners = CORNERS.map(|key| stored(ctx, referent, key));
            let old = stored(ctx, referent, "CornerRadius");
            match corners.iter().flatten().all(is_zero) {
                true => old.or_else(|| corners[0].clone()),
                false => corners[0].clone(),
            }
        }
        Alias::Transparency => return super::get(lua, ctx, referent, "BackgroundTransparency"),
        Alias::IgnoreGuiInset => Some(Variant::Bool(match stored(ctx, referent, "ScreenInsets") {
            Some(Variant::Enum(insets)) => insets != CORE_UI_SAFE_INSETS,
            _ => matches!(
                stored(ctx, referent, "IgnoreGuiInset"),
                Some(Variant::Bool(true))
            ),
        })),
        Alias::WeldEnabled => Some(Variant::Bool(match stored(ctx, referent, "State") {
            Some(Variant::Int32(state)) => state != WELD_OFF,
            _ => !matches!(stored(ctx, referent, "Enabled"), Some(Variant::Bool(false))),
        })),
        Alias::WorldPivot => {
            match stored(ctx, referent, "WorldPivot")
                .or_else(|| stored(ctx, referent, "WorldPivotData"))
            {
                Some(Variant::OptionalCFrame(Some(frame))) => Some(Variant::CFrame(frame)),
                // One a script built and never pivoted reads its parts'
                // bounding-box centre, as `GetPivot` does.
                None | Some(Variant::OptionalCFrame(None))
                    if stored(ctx, referent, "PrimaryPart").is_none() =>
                {
                    crate::pivot::pivot(&ctx.dom(), ctx.database(), referent).map(Variant::CFrame)
                }
                other => other,
            }
        }
    };
    match variant {
        Some(variant) => variant_to_lua(lua, ctx, name, "", &variant).map(Some),
        None => Ok(None),
    }
}

/// Writes an aliased property, `Ok(false)` for any other.
pub(super) fn set(ctx: &Ctx, referent: Ref, name: &str, value: &Value) -> Result<bool> {
    let Some(alias) = alias(ctx, referent, name)? else {
        return Ok(false);
    };
    let on = || -> Result<bool> {
        Ok(matches!(
            lua_to_variant(ctx, name, "bool", value)?,
            Variant::Bool(true)
        ))
    };
    // The name scripts use is kept in step where a file stored it too.
    let (key, variant, mut writes) = match alias {
        Alias::CornerRadius => {
            let radius = lua_to_variant(ctx, name, "UDim", value)?;
            let corners = CORNERS.map(|key| (key, radius.clone())).to_vec();
            ("CornerRadius", radius, corners)
        }
        Alias::Transparency => return super::set(ctx, referent, "BackgroundTransparency", value),
        Alias::IgnoreGuiInset => {
            let on = on()?;
            let insets = if on {
                DEVICE_SAFE_INSETS
            } else {
                CORE_UI_SAFE_INSETS
            };
            (
                "IgnoreGuiInset",
                Variant::Bool(on),
                vec![("ScreenInsets", Variant::Enum(insets))],
            )
        }
        Alias::WeldEnabled => {
            let on = on()?;
            let state = if on { WELD_ON } else { WELD_OFF };
            (
                "Enabled",
                Variant::Bool(on),
                vec![("State", Variant::Int32(state))],
            )
        }
        Alias::WorldPivot => return Ok(false),
    };
    if stored(ctx, referent, key).is_some() {
        writes.push((key, variant));
    }
    let mut dom = ctx.dom_mut();
    for (key, variant) in writes {
        dom.set_property(referent, key, variant)
            .map_err(|error| mlua::Error::runtime(error.to_string()))?;
    }
    Ok(true)
}
