//! `PhysicalProperties` datatype.

use mlua::{Lua, MetaMethod, Result, Table, UserData, UserDataFields, UserDataMethods, Value};
use rbx_dom::PhysicalProperties;

use super::{from_userdata, g9};
use crate::lua_enum::LuaEnumItem;

/// The properties plus `AcousticAbsorption`, which the file's
/// `PhysicalProperties` doesn't carry: 1 unless a material says otherwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LuaPhysicalProperties(pub(crate) PhysicalProperties, pub(crate) f32);

/// `AcousticAbsorption` of the materials Studio was measured on; the rest
/// read 1 until measured.
fn material_absorption(material: &str) -> f32 {
    match material {
        "Plastic" => 0.3,
        "Wood" => 0.25,
        "Ice" => 0.2,
        _ => 1.0,
    }
}

impl LuaPhysicalProperties {
    /// What `material` gives a part with no properties of its own.
    pub(crate) fn of_material(material: &str) -> Self {
        let [density, friction, elasticity, friction_weight, elasticity_weight] =
            rbx_materials::physics::PHYSICS
                .iter()
                .find(|(name, _)| *name == material)
                .map_or([0.7, 0.3, 0.5, 1.0, 1.0], |(_, values)| *values);
        LuaPhysicalProperties(
            PhysicalProperties::Custom {
                density,
                friction,
                elasticity,
                friction_weight,
                elasticity_weight,
            },
            material_absorption(material),
        )
    }

    fn fields(&self) -> (f32, f32, f32, f32, f32) {
        match self.0 {
            PhysicalProperties::Custom {
                density,
                friction,
                elasticity,
                friction_weight,
                elasticity_weight,
            } => (
                density,
                friction,
                elasticity,
                friction_weight,
                elasticity_weight,
            ),
            // `.new` always builds `Custom`, and `to_lua` maps `Default` to `nil`
            // before it can reach a script, but this keeps the accessor total.
            PhysicalProperties::Default => (0.0, 0.0, 0.0, 0.0, 0.0),
        }
    }
}

impl UserData for LuaPhysicalProperties {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "PhysicalProperties");
        fields.add_field_method_get("Density", |_, this| Ok(this.fields().0));
        fields.add_field_method_get("Friction", |_, this| Ok(this.fields().1));
        fields.add_field_method_get("Elasticity", |_, this| Ok(this.fields().2));
        fields.add_field_method_get("FrictionWeight", |_, this| Ok(this.fields().3));
        fields.add_field_method_get("ElasticityWeight", |_, this| Ok(this.fields().4));
        fields.add_field_method_get("AcousticAbsorption", |_, this| Ok(this.1));
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: LuaPhysicalProperties| {
            Ok(*this == other)
        });
        // Studio's `%.9g` floats: `0.699999988, 0.300000012, 0.5, 1, 1, 0.300000012`.
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| {
            let (d, f, e, fw, ew) = this.fields();
            Ok([d, f, e, fw, ew, this.1].map(g9).join(", "))
        });
    }
}

impl mlua::FromLua for LuaPhysicalProperties {
    fn from_lua(value: Value, _: &Lua) -> Result<Self> {
        from_userdata(&value, "PhysicalProperties")
    }
}

pub(crate) fn constructors(lua: &Lua) -> Result<Table> {
    let table = lua.create_table()?;
    table.set(
        "new",
        lua.create_function(|_, args: mlua::MultiValue| {
            // `PhysicalProperties.new(material)`: that material's values.
            if let Some(Value::UserData(data)) = args.front() {
                let item = data.borrow::<LuaEnumItem>().map_err(|_| {
                    mlua::Error::runtime("bad argument #1 to 'new' (Material expected)")
                })?;
                return Ok(LuaPhysicalProperties::of_material(item.name()));
            }
            let number = |i: usize| -> Result<Option<f32>> {
                match args.get(i) {
                    None | Some(Value::Nil) => Ok(None),
                    Some(Value::Integer(n)) => Ok(Some(*n as f32)),
                    Some(Value::Number(n)) => Ok(Some(*n as f32)),
                    Some(_) => Err(mlua::Error::runtime(format!(
                        "bad argument #{} to 'new' (number expected)",
                        i + 1
                    ))),
                }
            };
            let required = |i: usize| {
                number(i)?.ok_or_else(|| {
                    mlua::Error::runtime(format!(
                        "bad argument #{} to 'new' (number expected)",
                        i + 1
                    ))
                })
            };
            Ok(LuaPhysicalProperties(
                clamped([
                    required(0)?,
                    required(1)?,
                    required(2)?,
                    number(3)?.unwrap_or(1.0),
                    number(4)?.unwrap_or(1.0),
                ]),
                number(5)?.unwrap_or(1.0),
            ))
        })?,
    )?;
    Ok(table)
}

/// Custom physical properties held to the ranges Studio keeps them in, both
/// when a script builds them and when `DeserializeValue` reads them back.
pub(crate) fn clamped(
    [density, friction, elasticity, friction_weight, elasticity_weight]: [f32; 5],
) -> PhysicalProperties {
    PhysicalProperties::Custom {
        density: density.clamp(0.0001, 100.0),
        friction: friction.clamp(0.0, 2.0),
        elasticity: elasticity.clamp(0.0, 1.0),
        friction_weight: friction_weight.clamp(0.0, 100.0),
        elasticity_weight: elasticity_weight.clamp(0.0, 100.0),
    }
}
