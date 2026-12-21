//! `Vector3` datatype.

use mlua::{
    Lua, MetaMethod, Result, Table, UserData, UserDataFields, UserDataMethods, Value, Variadic,
};
use rbx_dom::Vector3Data;

use super::{from_userdata, located, number_arg, typeof_name};
use crate::lua_enum::LuaEnumItem;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LuaVector3(pub(crate) Vector3Data);

impl LuaVector3 {
    pub(crate) fn new(x: f32, y: f32, z: f32) -> Self {
        LuaVector3(Vector3Data { x, y, z })
    }

    fn magnitude(&self) -> f32 {
        (self.0.x * self.0.x + self.0.y * self.0.y + self.0.z * self.0.z).sqrt()
    }

    // A zero vector's unit is NaN on every axis, as in Roblox (Studio
    // 0.751): `(a - a).Unit` shows the bug it is rather than hiding it.
    fn unit(&self) -> LuaVector3 {
        let magnitude = self.magnitude();
        LuaVector3::new(
            self.0.x / magnitude,
            self.0.y / magnitude,
            self.0.z / magnitude,
        )
    }
}

/// `a + b`, `a - b`: only between two Vector3s. Anything else is the VM's
/// own refusal (`attempt to perform arithmetic (add) on Vector3 and number`).
fn vector_pair(
    lua: &Lua,
    a: &Value,
    b: &Value,
    op: fn(f32, f32) -> f32,
    what: &str,
) -> Result<LuaVector3> {
    let vector = |v: &Value| match v {
        Value::UserData(data) => data.borrow::<LuaVector3>().ok().map(|v| *v),
        _ => None,
    };
    match (vector(a), vector(b)) {
        (Some(l), Some(r)) => Ok(LuaVector3::new(
            op(l.0.x, r.0.x),
            op(l.0.y, r.0.y),
            op(l.0.z, r.0.z),
        )),
        _ => Err(located(
            lua,
            &format!(
                "attempt to perform arithmetic ({what}) on {} and {}",
                typeof_name(a),
                typeof_name(b)
            ),
        )),
    }
}

type Operand = std::result::Result<LuaVector3, f32>;

fn operand(value: &Value) -> Option<Operand> {
    if let Value::UserData(data) = value {
        if let Ok(v) = data.borrow::<LuaVector3>() {
            return Some(Ok(*v));
        }
    }
    number_arg(value).map(Err)
}

// Either side may be the scalar, so `2 * v` and `2 / v` work.
fn binary(a: &Value, b: &Value, op: fn(f32, f32) -> f32, what: &str) -> Result<LuaVector3> {
    let bad = || mlua::Error::runtime(format!("Vector3 expected a Vector3 or a number to {what}"));
    let (a, b) = (operand(a).ok_or_else(bad)?, operand(b).ok_or_else(bad)?);
    let parts = |v: &Operand| match v {
        Ok(v) => [v.0.x, v.0.y, v.0.z],
        Err(s) => [*s; 3],
    };
    if let (Err(_), Err(_)) = (&a, &b) {
        return Err(bad());
    }
    let (l, r) = (parts(&a), parts(&b));
    Ok(LuaVector3::new(
        op(l[0], r[0]),
        op(l[1], r[1]),
        op(l[2], r[2]),
    ))
}

impl LuaVector3 {
    fn map(&self, f: fn(f32) -> f32) -> LuaVector3 {
        LuaVector3::new(f(self.0.x), f(self.0.y), f(self.0.z))
    }
}

impl UserData for LuaVector3 {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Vector3");
        // Roblox still answers to the deprecated lowercase spellings.
        for (upper, lower) in [("X", "x"), ("Y", "y"), ("Z", "z")] {
            let axis = |v: &LuaVector3, name: &str| match name {
                "X" => v.0.x,
                "Y" => v.0.y,
                _ => v.0.z,
            };
            fields.add_field_method_get(upper, move |_, this| Ok(axis(this, upper)));
            fields.add_field_method_get(lower, move |_, this| Ok(axis(this, upper)));
        }
        for name in ["Magnitude", "magnitude"] {
            fields.add_field_method_get(name, |_, this| Ok(this.magnitude()));
        }
        for name in ["Unit", "unit"] {
            fields.add_field_method_get(name, |_, this| Ok(this.unit()));
        }
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        // `c:lerp(…)`, `cf:inverse()`: the deprecated lowercase methods.
        methods.add_meta_function(MetaMethod::Index, |lua, (this, key): (Value, String)| {
            match crate::compat::datatype_method(lua, &key)? {
                Some(method) => Ok(method),
                None => Err(mlua::Error::runtime(format!(
                    "{key} is not a valid member of {}",
                    this.type_name()
                ))),
            }
        });
        methods.add_method("Dot", |_, this, other: LuaVector3| {
            Ok(this.0.x * other.0.x + this.0.y * other.0.y + this.0.z * other.0.z)
        });
        methods.add_method("Cross", |_, this, other: LuaVector3| {
            Ok(LuaVector3::new(
                this.0.y * other.0.z - this.0.z * other.0.y,
                this.0.z * other.0.x - this.0.x * other.0.z,
                this.0.x * other.0.y - this.0.y * other.0.x,
            ))
        });
        methods.add_meta_function(MetaMethod::Add, |lua, (a, b): (Value, Value)| {
            vector_pair(lua, &a, &b, |x, y| x + y, "add")
        });
        methods.add_meta_function(MetaMethod::Sub, |lua, (a, b): (Value, Value)| {
            vector_pair(lua, &a, &b, |x, y| x - y, "sub")
        });
        methods.add_meta_function(MetaMethod::Mul, |_, (a, b): (Value, Value)| {
            binary(&a, &b, |x, y| x * y, "multiply")
        });
        methods.add_meta_function(MetaMethod::Div, |_, (a, b): (Value, Value)| {
            binary(&a, &b, |x, y| x / y, "divide")
        });
        methods.add_meta_function(MetaMethod::IDiv, |_, (a, b): (Value, Value)| {
            binary(&a, &b, |x, y| (x / y).floor(), "divide")
        });
        methods.add_method("Lerp", |_, this, (goal, alpha): (LuaVector3, f32)| {
            Ok(LuaVector3::new(
                this.0.x + (goal.0.x - this.0.x) * alpha,
                this.0.y + (goal.0.y - this.0.y) * alpha,
                this.0.z + (goal.0.z - this.0.z) * alpha,
            ))
        });
        methods.add_method("Abs", |_, this, ()| Ok(this.map(f32::abs)));
        methods.add_method("Floor", |_, this, ()| Ok(this.map(f32::floor)));
        methods.add_method("Ceil", |_, this, ()| Ok(this.map(f32::ceil)));
        methods.add_method("Sign", |_, this, ()| {
            Ok(this.map(|v| {
                if v > 0.0 {
                    1.0
                } else if v < 0.0 {
                    -1.0
                } else {
                    0.0
                }
            }))
        });
        methods.add_method("Min", |_, this, others: Variadic<LuaVector3>| {
            Ok(others.iter().fold(*this, |acc, o| {
                LuaVector3::new(acc.0.x.min(o.0.x), acc.0.y.min(o.0.y), acc.0.z.min(o.0.z))
            }))
        });
        methods.add_method("Max", |_, this, others: Variadic<LuaVector3>| {
            Ok(others.iter().fold(*this, |acc, o| {
                LuaVector3::new(acc.0.x.max(o.0.x), acc.0.y.max(o.0.y), acc.0.z.max(o.0.z))
            }))
        });
        methods.add_method(
            "FuzzyEq",
            |_, this, (other, eps): (LuaVector3, Option<f32>)| {
                let eps = eps.unwrap_or(1e-5);
                let close = |a: f32, b: f32| (a - b).abs() <= eps * (1.0 + a.abs().max(b.abs()));
                Ok(close(this.0.x, other.0.x)
                    && close(this.0.y, other.0.y)
                    && close(this.0.z, other.0.z))
            },
        );
        methods.add_method(
            "Angle",
            |_, this, (other, axis): (LuaVector3, Option<LuaVector3>)| {
                let cross = LuaVector3::new(
                    this.0.y * other.0.z - this.0.z * other.0.y,
                    this.0.z * other.0.x - this.0.x * other.0.z,
                    this.0.x * other.0.y - this.0.y * other.0.x,
                );
                let dot = this.0.x * other.0.x + this.0.y * other.0.y + this.0.z * other.0.z;
                let angle = cross.magnitude().atan2(dot);
                match axis {
                    Some(axis)
                        if cross.0.x * axis.0.x + cross.0.y * axis.0.y + cross.0.z * axis.0.z
                            < 0.0 =>
                    {
                        Ok(-angle)
                    }
                    _ => Ok(angle),
                }
            },
        );
        methods.add_meta_method(MetaMethod::Unm, |_, this, ()| {
            Ok(LuaVector3::new(-this.0.x, -this.0.y, -this.0.z))
        });
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: LuaVector3| {
            Ok(*this == other)
        });
        // Roblox's Vector3 is Luau's native vector, which prints each
        // component as Luau prints a number: the float32 widened to a double
        // (`0.10000000149011612`), unlike the other datatypes.
        methods.add_meta_method(MetaMethod::ToString, |lua, this, ()| {
            let text = |n: f32| -> Result<String> {
                Ok(lua
                    .coerce_string(Value::Number(f64::from(n)))?
                    .map(|s| s.to_string_lossy())
                    .unwrap_or_default())
            };
            Ok(format!(
                "{}, {}, {}",
                text(this.0.x)?,
                text(this.0.y)?,
                text(this.0.z)?
            ))
        });
    }
}

impl mlua::FromLua for LuaVector3 {
    fn from_lua(value: Value, _: &Lua) -> Result<Self> {
        from_userdata(&value, "Vector3")
    }
}

pub(crate) fn constructors(lua: &Lua) -> Result<Table> {
    let table = lua.create_table()?;
    table.set(
        "new",
        lua.create_function(|_, (x, y, z): (Value, Value, Value)| {
            // Anything that isn't a number counts as 0 (`Vector3.new("a")`
            // is `0, 0, 0` in Roblox).
            let axis = |value: &Value| match value {
                Value::Integer(n) => *n as f32,
                Value::Number(n) => *n as f32,
                Value::String(text) => text
                    .to_str()
                    .ok()
                    .and_then(|text| text.trim().parse().ok())
                    .unwrap_or(0.0),
                _ => 0.0,
            };
            Ok(LuaVector3::new(axis(&x), axis(&y), axis(&z)))
        })?,
    )?;
    table.set("zero", LuaVector3::new(0.0, 0.0, 0.0))?;
    table.set("one", LuaVector3::new(1.0, 1.0, 1.0))?;
    table.set("xAxis", LuaVector3::new(1.0, 0.0, 0.0))?;
    table.set("yAxis", LuaVector3::new(0.0, 1.0, 0.0))?;
    table.set("zAxis", LuaVector3::new(0.0, 0.0, 1.0))?;
    table.set(
        "FromNormalId",
        lua.create_function(|_, item: Value| {
            // Right, Top, Back, Left, Bottom, Front, `Enum.NormalId`'s order.
            let [x, y, z] = match enum_value(&item, "NormalId")? {
                0 => [1.0, 0.0, 0.0],
                1 => [0.0, 1.0, 0.0],
                2 => [0.0, 0.0, 1.0],
                3 => [-1.0, 0.0, 0.0],
                4 => [0.0, -1.0, 0.0],
                _ => [0.0, 0.0, -1.0],
            };
            Ok(LuaVector3::new(x, y, z))
        })?,
    )?;
    table.set(
        "FromAxis",
        lua.create_function(|_, item: Value| {
            let [x, y, z] = match enum_value(&item, "Axis")? {
                0 => [1.0, 0.0, 0.0],
                1 => [0.0, 1.0, 0.0],
                _ => [0.0, 0.0, 1.0],
            };
            Ok(LuaVector3::new(x, y, z))
        })?,
    )?;
    Ok(table)
}

/// The value of an `Enum.<expected>` item, or the error Roblox gives for
/// anything else.
fn enum_value(item: &Value, expected: &str) -> Result<u32> {
    if let Value::UserData(data) = item {
        if let Ok(item) = data.borrow::<LuaEnumItem>() {
            if item.enum_name() == expected {
                return Ok(item.value());
            }
        }
    }
    // Roblox also takes an item's name or value where an enum is expected.
    let names: &[&str] = match expected {
        "NormalId" => &["Right", "Top", "Back", "Left", "Bottom", "Front"],
        _ => &["X", "Y", "Z"],
    };
    match item {
        Value::String(name) => {
            let name = name.to_str()?;
            if let Some(index) = names.iter().position(|n| *n == &*name) {
                return Ok(index as u32);
            }
        }
        Value::Integer(n) if (0..names.len() as i64).contains(n) => return Ok(*n as u32),
        Value::Number(n) if (0.0..names.len() as f64).contains(n) => return Ok(*n as u32),
        _ => {}
    }
    Err(mlua::Error::runtime(format!(
        "invalid argument #1 (Enum.{expected} expected, got {})",
        item.type_name()
    )))
}
