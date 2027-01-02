//! `GetMaterialSlot`, `SetMaterialSlot` and `ResetMaterialSlot`, worded and
//! ordered as Studio 0.751 answers them.

use mlua::{AnyUserData, IntoLua, Lua, MultiValue, Result, Value};
use rbx_dom::{Ref, Variant};
use rbx_terrain::{Look, Material};

use super::{material_item, Run, TerrainOp, TerrainReply};
use crate::ctx::Ctx;
use crate::datatypes::color3::LuaColor3;
use crate::lua_enum::LuaEnumItem;

fn refused<T>(why: impl Into<String>) -> Result<T> {
    Err(mlua::Error::runtime(why.into()))
}

/// The slot an argument names, rounded (1.5 is 2).
fn slot(index: Option<f64>) -> Result<Material> {
    let Some(index) = index else {
        return refused("Argument 1 missing or nil");
    };
    let index = index.round();
    let found = (0.0..Material::SLOTS as f64)
        .contains(&index)
        .then(|| Material::from_slot(index as u8));
    match found.flatten() {
        Some(slot) => Ok(slot),
        None => refused("slotIndex is out of range"),
    }
}

/// The base an argument names, as an `Enum.Material` or by its name.
fn base(value: &Value) -> Result<Material> {
    let name = match value {
        Value::Nil => return refused("Argument 2 missing or nil"),
        Value::String(name) => name.to_str()?.to_owned(),
        Value::UserData(item) => {
            let item = item.borrow::<LuaEnumItem>()?;
            if item.enum_name() != "Material" {
                return refused("Material expected");
            }
            item.item_name().to_owned()
        }
        _ => return refused("Material expected"),
    };
    match Material::from_name(&name) {
        Some(Material::Air | Material::Water) => {
            refused("Custom air and water slots cannot be set")
        }
        Some(material) => Ok(material),
        None => refused("baseMaterial is not a terrain material"),
    }
}

/// Whether the place has a `MaterialVariant` called `name` made for `base`.
fn has_variant(ctx: &Ctx, name: &str, base: Material) -> bool {
    let dom = ctx.dom();
    let service = |r: &Ref| dom.get(*r).is_some_and(|i| i.class() == "MaterialService");
    let mut next: Vec<Ref> = dom.root_refs().iter().copied().filter(service).collect();
    while let Some(instance) = next.pop().and_then(|r| dom.get(r)) {
        let made_for = match instance.properties().get("BaseMaterial") {
            Some(Variant::Enum(value)) => Some(*value),
            _ => None,
        };
        if instance.class() == "MaterialVariant"
            && instance.name() == name
            && made_for == Some(base.enum_value())
        {
            return true;
        }
        next.extend_from_slice(instance.children());
    }
    false
}

pub(super) fn method(lua: &Lua, ctx: Ctx, run: Run, key: &str) -> Result<mlua::Function> {
    match key {
        "GetMaterialSlot" => {
            lua.create_function(move |lua, (_, index): (Value, Option<f64>)| {
                let slot = slot(index)?;
                let (name, variant, color) = match slot {
                    Material::Air | Material::Water => {
                        (slot.name(), String::new(), LuaColor3::new(0.0, 0.0, 0.0))
                    }
                    _ => {
                        let TerrainReply::Slot(Some(look)) = run(lua, TerrainOp::GetSlot(slot))?
                        else {
                            return Ok(MultiValue::new());
                        };
                        // One whose variant is gone is its base.
                        let found = has_variant(&ctx, &look.variant, look.base);
                        let [r, g, b] = look.color.map(|c| f32::from(c) / 255.0);
                        (
                            look.base.name(),
                            if found { look.variant } else { String::new() },
                            LuaColor3::new(r, g, b),
                        )
                    }
                };
                Ok(MultiValue::from_iter([
                    material_item(lua, &ctx, name)?,
                    variant.into_lua(lua)?,
                    color.into_lua(lua)?,
                ]))
            })
        }
        "SetMaterialSlot" => lua.create_function(
            move |lua,
                  (_, index, material, variant, color): (
                Value,
                Option<f64>,
                Value,
                Option<String>,
                Option<AnyUserData>,
            )| {
                for (at, missing) in [
                    (1, index.is_none()),
                    (2, material.is_nil()),
                    (3, variant.is_none()),
                    (4, color.is_none()),
                ] {
                    if missing {
                        return refused(format!("Argument {at} missing or nil"));
                    }
                }
                let slot = slot(index)?;
                if !slot.is_solid() {
                    return refused("Air and water slots cannot be set");
                }
                let base = base(&material)?;
                let variant = variant.unwrap_or_default();
                if !variant.is_empty() && !has_variant(&ctx, &variant, base) {
                    return refused(format!(
                        "MaterialVariant '{variant}' not found for the specified base material"
                    ));
                }
                let Some(color) = color else {
                    return Ok(());
                };
                let c = color.borrow::<LuaColor3>()?.0;
                let color = [c.r, c.g, c.b].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                let look = Look {
                    base,
                    variant,
                    color,
                };
                run(lua, TerrainOp::SetSlot(slot, look)).map(drop)
            },
        ),
        _ => lua.create_function(move |lua, (_, index): (Value, Option<f64>)| {
            let slot = slot(index)?;
            if !slot.is_solid() {
                return refused("Air and water slots cannot be reset");
            }
            run(lua, TerrainOp::ResetSlot(slot)).map(drop)
        }),
    }
}
