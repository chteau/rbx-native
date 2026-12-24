//! Euler angles in any `Enum.RotationOrder`, and the turn between two
//! directions.

use mlua::{Lua, Result, Table, UserDataMethods, Value};
use rbx_dom::Vector3Data;

use super::ops::{cross, dot, quat_to_matrix, scale, unit, v3};
use super::LuaCFrame;
use crate::datatypes::typeof_name;
use crate::datatypes::vector3::LuaVector3;
use crate::lua_enum::LuaEnumItem;

/// The axes of a `RotationOrder`, outermost turn first (`XYZ` is
/// `Rx * Ry * Rz`).
fn axes(order: Option<Value>) -> Result<[usize; 3]> {
    let name = match &order {
        None | Some(Value::Nil) => "XYZ".to_owned(),
        Some(Value::String(name)) => name.to_str()?.to_string(),
        Some(Value::UserData(data)) if data.is::<LuaEnumItem>() => {
            data.borrow::<LuaEnumItem>()?.item_name().to_owned()
        }
        Some(other) => {
            return Err(mlua::Error::runtime(format!(
                "RotationOrder expected, got {}",
                typeof_name(other)
            )))
        }
    };
    Ok(match name.as_str() {
        "XYZ" => [0, 1, 2],
        "XZY" => [0, 2, 1],
        "YZX" => [1, 2, 0],
        "YXZ" => [1, 0, 2],
        "ZXY" => [2, 0, 1],
        "ZYX" => [2, 1, 0],
        _ => {
            return Err(mlua::Error::runtime(
                "Invalid value for enum 'RotationOrder'",
            ))
        }
    })
}

fn from_euler(angles: [f32; 3], order: [usize; 3]) -> LuaCFrame {
    let turn = |axis: usize| {
        let mut only = [0.0; 3];
        only[axis] = angles[axis];
        LuaCFrame::angles(only[0], only[1], only[2])
    };
    turn(order[0])
        .compose(&turn(order[1]))
        .compose(&turn(order[2]))
}

/// The inverse of [`from_euler`]: with `R = A * B * C` over the axes `i`,
/// `j`, `k`, `R[i][k]` holds the sine of the middle angle, signed by whether
/// the order is an even one.
fn to_euler(frame: &LuaCFrame, [i, j, k]: [usize; 3]) -> [f32; 3] {
    let m = |row: usize, col: usize| frame.0.rotation[row * 3 + col];
    let sign = if (i + 1) % 3 == j { 1.0 } else { -1.0 };
    let sine = (sign * m(i, k)).clamp(-1.0, 1.0);
    let mut angles = [0.0; 3];
    angles[j] = sine.asin();
    if sine.abs() < 0.999_99 {
        angles[i] = (-sign * m(j, k)).atan2(m(k, k));
        angles[k] = (-sign * m(i, j)).atan2(m(i, i));
    } else {
        // Gimbal lock: the outer two turn about one axis, so the last is 0.
        angles[i] = (sign * m(k, j)).atan2(m(j, j));
    }
    angles
}

/// The shortest turn that takes direction `from` onto `to`.
fn between(from: Vector3Data, to: Vector3Data) -> LuaCFrame {
    let origin = v3(0.0, 0.0, 0.0);
    let (Some(from), Some(to)) = (unit(from), unit(to)) else {
        return LuaCFrame::at(origin);
    };
    let cosine = dot(from, to);
    if cosine < -0.999_999 {
        // Opposite: a half turn about whatever is square to them.
        let axis = unit(cross(from, v3(0.0, 1.0, 0.0)))
            .or_else(|| unit(cross(from, v3(1.0, 0.0, 0.0))))
            .unwrap_or(v3(0.0, 0.0, 1.0));
        return quat_to_matrix([axis.x, axis.y, axis.z, 0.0], origin);
    }
    let axis = cross(from, to);
    let half = scale(axis, 1.0);
    quat_to_matrix([half.x, half.y, half.z, 1.0 + cosine], origin)
}

/// The angle of the turn from `a` to `b`.
fn angle_between(a: &LuaCFrame, b: &LuaCFrame) -> f32 {
    let turn = a.inverse().compose(b).0.rotation;
    ((turn[0] + turn[4] + turn[8] - 1.0) / 2.0)
        .clamp(-1.0, 1.0)
        .acos()
}

pub(super) fn register(lua: &Lua, table: &Table) -> Result<()> {
    table.set(
        "fromEulerAngles",
        lua.create_function(|_, (x, y, z, order): (f32, f32, f32, Option<Value>)| {
            Ok(from_euler([x, y, z], axes(order)?))
        })?,
    )?;
    table.set(
        "fromRotationBetweenVectors",
        lua.create_function(|_, (from, to): (LuaVector3, LuaVector3)| Ok(between(from.0, to.0)))?,
    )
}

pub(super) fn add_methods<M: UserDataMethods<LuaCFrame>>(methods: &mut M) {
    methods.add_method("ToEulerAngles", |_, this, order: Option<Value>| {
        let [x, y, z] = to_euler(this, axes(order)?);
        Ok((x, y, z))
    });
    methods.add_method("AngleBetween", |_, this, other: LuaCFrame| {
        Ok(angle_between(this, &other))
    });
}
