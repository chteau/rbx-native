//! What a part weighs in Edit, for the command bar and plugins: Studio
//! answers `Mass`, `GetMass`, `AssemblyMass` and `CurrentPhysicalProperties`
//! there as it does in a run. The masses are the simulation's, which this
//! crate can't reach, so the editor lends them.

use std::sync::OnceLock;

use mlua::{IntoLua, Lua, MultiValue, Result, Value};
use rbx_dom::{PhysicalProperties, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::ctx::Ctx;
use crate::datatypes::physical_properties::LuaPhysicalProperties;

type Weigh = fn(&WeakDom, &ReflectionDatabase, Ref) -> Option<f64>;

/// A part's own mass and its assembly's, as the DOM stands.
pub struct EditMasses {
    pub part: Weigh,
    pub assembly: Weigh,
}

static MASSES: OnceLock<EditMasses> = OnceLock::new();

/// Lets Edit scripts read masses. The first call wins.
pub fn set_edit_masses(masses: EditMasses) {
    let _ = MASSES.set(masses);
}

/// `part[key]`, or `None` for any other member or class.
pub(crate) fn member(
    lua: &Lua,
    ctx: &Ctx,
    referent: Ref,
    class: &str,
    key: &str,
) -> Result<Option<Value>> {
    if !matches!(
        key,
        "Mass" | "GetMass" | "AssemblyMass" | "CurrentPhysicalProperties"
    ) || !ctx.database().is_subclass_of(class, "BasePart")
    {
        return Ok(None);
    }
    if key == "CurrentPhysicalProperties" {
        return current(ctx, referent).into_lua(lua).map(Some);
    }
    let Some(masses) = MASSES.get() else {
        return Ok(None);
    };
    let weigh = if key == "AssemblyMass" {
        masses.assembly
    } else {
        masses.part
    };
    let ctx = ctx.clone();
    let mass = move || weigh(&ctx.dom(), ctx.database(), referent).unwrap_or(0.0) as f32;
    if key == "GetMass" {
        let f = lua.create_function(move |_, _: MultiValue| Ok(mass()))?;
        return Ok(Some(Value::Function(f)));
    }
    Ok(Some(Value::Number(f64::from(mass()))))
}

/// The part's `CustomPhysicalProperties` when set, else its material
/// variant's, else its material's.
fn current(ctx: &Ctx, referent: Ref) -> LuaPhysicalProperties {
    let dom = ctx.dom();
    let db = ctx.database();
    let read = |name| Some(db.stored_or_default(dom.get(referent)?, name)?.1);
    if let Some(Variant::PhysicalProperties(custom @ PhysicalProperties::Custom { .. })) =
        read("CustomPhysicalProperties")
    {
        return LuaPhysicalProperties(*custom, 1.0);
    }
    if let Some(custom) = super::variant_physics::variant_physics(&dom, db, referent) {
        return LuaPhysicalProperties(custom, 1.0);
    }
    let material = match read("Material") {
        Some(Variant::Enum(raw)) => db.enum_name("Material", *raw),
        _ => None,
    };
    LuaPhysicalProperties::of_material(material.unwrap_or("Plastic"))
}
