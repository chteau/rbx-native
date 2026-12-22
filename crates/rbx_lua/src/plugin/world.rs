//! World-facing services (`TextService`, `TweenService`,
//! `MarketplaceService`) and the spatial queries on `Workspace`.

mod assets;
#[cfg(test)]
pub(crate) use assets::mock_models;
pub(crate) use assets::{game_member as asset_game_member, member as asset_member};
pub use assets::{
    set_avatar_builder, set_model_loader, set_model_reader, AvatarBuilder, ModelLoader, ModelReader,
};
mod legacy;
mod members;
pub(crate) mod raycast;
mod standin;
#[cfg(test)]
mod tests;
mod text;
pub(crate) use text::text_size;
mod tween;

use mlua::{Lua, MetaMethod, Result, UserData, UserDataFields, UserDataMethods, Value};
use rbx_dom::Ref;

use crate::ctx::Ctx;
use crate::unreleased::Caller;

struct Marketplace;

impl UserData for Marketplace {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Instance");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |lua, _, key: String| {
            if let Some(member) = crate::plugin::services::marketplace_member(lua, &key)? {
                return Ok(member);
            }
            // Purchases and prompts need a game session.
            Ok(Value::Function(lua.create_function(
                |_, _: mlua::MultiValue| -> Result<()> {
                    Err(mlua::Error::runtime(
                        "MarketplaceService is not available in rbx-native",
                    ))
                },
            )?))
        });
        methods.add_meta_method(MetaMethod::ToString, |_, _, ()| Ok("MarketplaceService"));
    }
}

/// Services the plugin host implements itself; the names it returns `None`
/// for are real instances of the place.
pub(crate) fn service(lua: &Lua, name: &str) -> Result<Option<Value>> {
    if !matches!(name, "TextService" | "TweenService" | "MarketplaceService") {
        return standin::service(lua, name);
    }
    let key = format!("rbxn.service.{name}");
    if let Some(cached) = lua.named_registry_value::<Option<Value>>(&key)? {
        return Ok(Some(cached));
    }
    let value = match name {
        "TextService" => Value::UserData(lua.create_userdata(text::TextService)?),
        "TweenService" => Value::UserData(lua.create_userdata(tween::TweenService)?),
        _ => Value::UserData(lua.create_userdata(Marketplace)?),
    };
    lua.set_named_registry_value(&key, value.clone())?;
    Ok(Some(value))
}

/// `Workspace:Raycast`, `FindPartsInRegion3`, `GetPartBoundsInBox` and
/// `GetPartsInPart`, on a `WorldModel` too; `None` for any other member.
pub(crate) fn class_member(
    lua: &Lua,
    ctx: &Ctx,
    referent: Ref,
    class: &str,
    key: &str,
) -> Result<Option<Value>> {
    use crate::plugin::api::StudioAction;
    let action = match (class, key) {
        ("Workspace", "ZoomToExtents") => Some(StudioAction::ZoomToExtents),
        ("SoundService", "OpenAttenuationCurveEditor" | "OpenDirectionalCurveEditor") => {
            Some(StudioAction::CurveEditor {
                directional: key == "OpenDirectionalCurveEditor",
                curves: Vec::new(),
            })
        }
        _ => None,
    };
    if let Some(action) = action {
        let f = lua.create_function(move |lua, args: mlua::MultiValue| {
            let mut action = action.clone();
            if let StudioAction::CurveEditor { curves, .. } = &mut action {
                if let Some(Value::Table(list)) = args.get(1) {
                    for item in list.sequence_values::<mlua::AnyUserData>() {
                        curves.push(item?.borrow::<crate::instance::LuaInstance>()?.referent());
                    }
                }
            }
            super::plugin_object::studio_action(lua, action);
            Ok(())
        })?;
        return Ok(Some(Value::Function(f)));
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
    if let Some(value) = legacy::member(lua, ctx, referent, class, key)? {
        return Ok(Some(value));
    }
    if let Some(value) = standin::member(lua, ctx, referent, class, key)? {
        return Ok(Some(value));
    }
    if let Some(value) = crate::engine::edit_physics::member(lua, ctx, referent, class, key)? {
        return Ok(Some(value));
    }
    if let Some(value) = members::member(lua, ctx, referent, class, key)? {
        return Ok(Some(value));
    }
    if let Some(value) = asset_member(lua, ctx, class, key)? {
        return Ok(Some(value));
    }
    if !matches!(class, "Workspace" | "WorldModel") {
        return Ok(None);
    }
    raycast::member(lua, ctx, referent, key)
}
