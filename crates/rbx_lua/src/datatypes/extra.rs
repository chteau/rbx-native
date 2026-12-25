//! `TweenInfo`, `Ray`, `Random` and `DateTime`.

pub(crate) mod catalog_params;
pub(crate) mod curve_key;
mod date_time;
pub(crate) mod path2d;
pub(crate) mod path_waypoint;
mod random;
pub(crate) mod tween_info;

use mlua::{
    Lua, MetaMethod, Result, Table, UserData, UserDataFields, UserDataMethods, UserDataRef,
};
use rbx_dom::Vector3Data;

use super::g9;
use super::vector3::LuaVector3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LuaRay {
    pub(crate) origin: Vector3Data,
    pub(crate) direction: Vector3Data,
}

fn dot(a: Vector3Data, b: Vector3Data) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

impl LuaRay {
    fn closest_point(&self, point: Vector3Data) -> Vector3Data {
        let d = self.direction;
        let len_sq = dot(d, d);
        let t = if len_sq == 0.0 {
            0.0
        } else {
            let rel = Vector3Data {
                x: point.x - self.origin.x,
                y: point.y - self.origin.y,
                z: point.z - self.origin.z,
            };
            // Studio runs it past the end: the ray is a half-line, not a segment.
            (dot(rel, d) / len_sq).max(0.0)
        };
        Vector3Data {
            x: self.origin.x + d.x * t,
            y: self.origin.y + d.y * t,
            z: self.origin.z + d.z * t,
        }
    }
}

impl UserData for LuaRay {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Ray");
        fields.add_field_method_get("Origin", |_, this| Ok(LuaVector3(this.origin)));
        fields.add_field_method_get("Direction", |_, this| Ok(LuaVector3(this.direction)));
        fields.add_field_method_get("Unit", |_, this| {
            let d = this.direction;
            let len = dot(d, d).sqrt();
            let direction = if len == 0.0 {
                d
            } else {
                Vector3Data {
                    x: d.x / len,
                    y: d.y / len,
                    z: d.z / len,
                }
            };
            Ok(LuaRay {
                origin: this.origin,
                direction,
            })
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("ClosestPoint", |_, this, point: LuaVector3| {
            Ok(LuaVector3(this.closest_point(point.0)))
        });
        methods.add_method("Distance", |_, this, point: LuaVector3| {
            let c = this.closest_point(point.0);
            let d = Vector3Data {
                x: point.0.x - c.x,
                y: point.0.y - c.y,
                z: point.0.z - c.z,
            };
            Ok(dot(d, d).sqrt())
        });
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: UserDataRef<Self>| {
            Ok(*this == *other)
        });
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| {
            let (o, d) = (this.origin, this.direction);
            Ok(format!(
                "{{{}, {}, {}}}, {{{}, {}, {}}}",
                g9(o.x),
                g9(o.y),
                g9(o.z),
                g9(d.x),
                g9(d.y),
                g9(d.z)
            ))
        });
    }
}

fn ray(lua: &Lua) -> Result<Table> {
    let table = lua.create_table()?;
    table.set(
        "new",
        lua.create_function(
            |_, (origin, direction): (Option<LuaVector3>, Option<LuaVector3>)| {
                let zero = LuaVector3::new(0.0, 0.0, 0.0);
                Ok(LuaRay {
                    origin: origin.unwrap_or(zero).0,
                    direction: direction.unwrap_or(zero).0,
                })
            },
        )?,
    )?;
    Ok(table)
}

pub(crate) fn register(lua: &Lua) -> Result<()> {
    let globals = lua.globals();
    globals.set("TweenInfo", tween_info::constructors(lua)?)?;
    globals.set("PathWaypoint", path_waypoint::constructors(lua)?)?;
    globals.set("Path2DControlPoint", path2d::constructors(lua)?)?;
    globals.set("Random", random::constructors(lua)?)?;
    globals.set("Ray", ray(lua)?)?;
    globals.set("DateTime", date_time::constructors(lua)?)?;
    curve_key::register(lua)?;
    catalog_params::register(lua)?;
    Ok(())
}
