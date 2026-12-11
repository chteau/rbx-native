//! Luau value -> bytes, with Studio's checks in Studio's order.
//!
//! The walk raises in the order Studio does: a cycle, a key or value of a
//! type it can't take, the stack running out, or the entry and byte limits,
//! as they're met; depth only once a table that's too deep is left (a
//! chain of dictionaries over the Luau stack hits that error first).

use std::collections::BTreeMap;
use std::ffi::c_void;

use mlua::{AnyUserData, Result, Table, Value};
use rbx_dom::PhysicalProperties;

use super::{tag, MAX_BYTES, MAX_DEPTH, MAX_ENTRIES};
use crate::ctx::Ctx;
use crate::datatypes::cframe::LuaCFrame;
use crate::datatypes::color3::LuaColor3;
use crate::datatypes::extra::path2d::LuaPath2DControlPoint;
use crate::datatypes::extra::tween_info::LuaTweenInfo;
use crate::datatypes::extra::LuaRay;
use crate::datatypes::font::LuaFont;
use crate::datatypes::int16::{LuaRegion3int16, LuaVector2int16, LuaVector3int16};
use crate::datatypes::misc::{LuaBrickColor, LuaNumberRange, LuaUDim, LuaUDim2, LuaVector2};
use crate::datatypes::params::{LuaAxes, LuaFaces, LuaRegion3};
use crate::datatypes::physical_properties::LuaPhysicalProperties;
use crate::datatypes::rect::LuaRect;
use crate::datatypes::sequence::{
    LuaColorSequence, LuaColorSequenceKeypoint, LuaNumberSequence, LuaNumberSequenceKeypoint,
};
use crate::datatypes::vector3::LuaVector3;
use crate::lua_enum::LuaEnumItem;
use rbx_dom::{UDim, UDim2, Vector3Data};

/// Luau stack slots a path of tables may take: an array holds one, a
/// dictionary two (its key and value). Measured: 298 arrays in a chain
/// serialize, 299 don't; 148 dictionaries and 2 arrays do, and 3 arrays
/// don't.
const STACK_SLOTS: usize = 299;

fn error(message: &str) -> mlua::Error {
    mlua::Error::runtime(format!("SerializationService:SerializeValue: {message}"))
}

fn unsupported() -> mlua::Error {
    error("value contains a type that cannot be serialized")
}

pub(super) fn encode(ctx: &Ctx, value: &Value) -> Result<Vec<u8>> {
    let mut walk = Walk {
        ctx,
        bytes: 0,
        entries: 0,
        slots: 0,
        path: Vec::new(),
    };
    let mut out = Vec::new();
    walk.value(&mut out, value, 0)?;
    Ok(out)
}

struct Walk<'a> {
    ctx: &'a Ctx,
    bytes: usize,
    entries: usize,
    slots: usize,
    path: Vec<*const c_void>,
}

impl Walk<'_> {
    fn count_bytes(&mut self, len: usize) -> Result<()> {
        self.bytes += len;
        if self.bytes > MAX_BYTES {
            return Err(error(&format!(
                "value has more than the maximum of {MAX_BYTES} bytes of strings, buffers and keys"
            )));
        }
        Ok(())
    }

    fn value(&mut self, out: &mut Vec<u8>, value: &Value, depth: usize) -> Result<()> {
        match value {
            Value::Nil | Value::Thread(_) | Value::LightUserData(_) => out.push(tag::NIL),
            Value::Boolean(flag) => out.extend([tag::BOOL, u8::from(*flag)]),
            Value::Integer(n) => number(out, *n as f64),
            Value::Number(n) => number(out, *n),
            Value::String(text) => {
                let bytes = text.as_bytes();
                self.count_bytes(bytes.len())?;
                out.push(tag::STRING);
                put_bytes(out, &bytes);
            }
            Value::Buffer(buffer) => {
                let bytes = buffer.to_vec();
                self.count_bytes(bytes.len())?;
                out.push(tag::BUFFER);
                put_bytes(out, &bytes);
            }
            Value::Vector(v) => {
                out.push(tag::VECTOR3);
                put_f32s(out, &[v.x(), v.y(), v.z()]);
            }
            Value::Table(table) => self.table(out, table, depth + 1)?,
            Value::UserData(data) => self.userdata(out, data)?,
            _ => return Err(unsupported()),
        }
        Ok(())
    }

    fn table(&mut self, out: &mut Vec<u8>, table: &Table, depth: usize) -> Result<()> {
        let pointer = table.to_pointer();
        if self.path.contains(&pointer) {
            return Err(mlua::Error::runtime("tables cannot be cyclic"));
        }
        let len = table.raw_len();
        let pairs = if len == 0 {
            table.pairs::<Value, Value>().collect::<Result<Vec<_>>>()?
        } else {
            Vec::new()
        };
        let dictionary = !pairs.is_empty();
        let cost = if dictionary { 2 } else { 1 };
        self.slots += cost;
        if self.slots >= STACK_SLOTS {
            return Err(mlua::Error::runtime("Max lua stack size reached"));
        }
        self.entries += if dictionary { pairs.len() } else { len };
        if self.entries > MAX_ENTRIES {
            return Err(error(&format!(
                "value has more than the maximum of {MAX_ENTRIES} table entries"
            )));
        }
        self.path.push(pointer);
        if dictionary {
            // Keys are written sorted; a number key is its integer text, so
            // two keys can land on one, and the later one in `next` order
            // wins (both measured: `{[1.5]=1,[1.2]=2}` keeps 1, `{["1"]=1,
            // [1.5]=2}` keeps 2).
            let mut entries = BTreeMap::new();
            for (key, value) in pairs {
                let key = key_text(&key)?;
                self.count_bytes(key.len())?;
                let mut encoded = Vec::new();
                self.value(&mut encoded, &value, depth)?;
                entries.insert(key, encoded);
            }
            out.push(tag::DICTIONARY);
            put_u32(out, entries.len() as u32);
            for (key, encoded) in entries {
                put_bytes(out, &key);
                out.extend(encoded);
            }
        } else {
            out.push(tag::ARRAY);
            put_u32(out, len as u32);
            for index in 1..=len {
                let item: Value = table.raw_get(index)?;
                self.value(out, &item, depth)?;
            }
        }
        self.path.pop();
        self.slots -= cost;
        if depth > MAX_DEPTH {
            return Err(error(&format!(
                "value has tables nested deeper than the maximum of {MAX_DEPTH}"
            )));
        }
        Ok(())
    }

    #[inline(never)]
    fn userdata(&mut self, out: &mut Vec<u8>, data: &AnyUserData) -> Result<()> {
        // A `newproxy` isn't one of ours: mlua can't even name it.
        let Ok(name) = data.type_name() else {
            out.push(tag::NIL);
            return Ok(());
        };
        match &*name.to_str()? {
            "Vector3" => {
                out.push(tag::VECTOR3);
                vector3(out, data.borrow::<LuaVector3>()?.0);
            }
            "Vector2" => {
                let v = data.borrow::<LuaVector2>()?.0;
                out.push(tag::VECTOR2);
                put_f32s(out, &[v.x, v.y]);
            }
            "CFrame" => {
                let frame = data.borrow::<LuaCFrame>()?.0;
                out.push(tag::CFRAME);
                vector3(out, frame.position);
                match rbx_dom::rotation::basic_rotation_id(&frame.rotation) {
                    Some(id) => out.push(id),
                    None => {
                        out.push(0);
                        put_f32s(out, &frame.rotation);
                    }
                }
            }
            "Color3" => {
                let c = data.borrow::<LuaColor3>()?.0;
                out.push(tag::COLOR3);
                put_f32s(out, &[c.r, c.g, c.b]);
            }
            "UDim" => {
                out.push(tag::UDIM);
                udim(out, data.borrow::<LuaUDim>()?.0);
            }
            "UDim2" => {
                out.push(tag::UDIM2);
                udim2(out, data.borrow::<LuaUDim2>()?.0);
            }
            "Ray" => {
                let ray = *data.borrow::<LuaRay>()?;
                out.push(tag::RAY);
                vector3(out, ray.origin);
                vector3(out, ray.direction);
            }
            "Faces" => {
                out.push(tag::FACES);
                put_u32(out, mask(&data.borrow::<LuaFaces>()?.flags));
            }
            "Axes" => {
                out.push(tag::AXES);
                put_u32(out, mask(&data.borrow::<LuaAxes>()?.flags));
            }
            "BrickColor" => {
                out.push(tag::BRICK_COLOR);
                put_u32(out, data.borrow::<LuaBrickColor>()?.number());
            }
            "EnumItem" => {
                let item = data.borrow::<LuaEnumItem>()?;
                out.push(tag::ENUM_ITEM);
                put_bytes(out, item.enum_name().as_bytes());
                put_u32(out, item.value());
            }
            "NumberSequence" => {
                let sequence = data.borrow::<LuaNumberSequence>()?;
                out.push(tag::NUMBER_SEQUENCE);
                put_u32(out, sequence.0.keypoints.len() as u32);
                for k in &sequence.0.keypoints {
                    put_f32s(out, &[k.envelope, k.time, k.value]);
                }
            }
            "NumberSequenceKeypoint" => {
                let k = data.borrow::<LuaNumberSequenceKeypoint>()?.0;
                out.push(tag::NUMBER_SEQUENCE_KEYPOINT);
                put_f32s(out, &[k.envelope, k.time, k.value]);
            }
            "ColorSequence" => {
                let sequence = data.borrow::<LuaColorSequence>()?;
                out.push(tag::COLOR_SEQUENCE);
                put_u32(out, sequence.0.keypoints.len() as u32);
                for k in &sequence.0.keypoints {
                    put_f32s(out, &[k.envelope, k.time, k.color.r, k.color.g, k.color.b]);
                }
            }
            "ColorSequenceKeypoint" => {
                let k = data.borrow::<LuaColorSequenceKeypoint>()?.0;
                out.push(tag::COLOR_SEQUENCE_KEYPOINT);
                put_f32s(out, &[k.envelope, k.time, k.color.r, k.color.g, k.color.b]);
            }
            "NumberRange" => {
                let range = data.borrow::<LuaNumberRange>()?.0;
                out.push(tag::NUMBER_RANGE);
                put_f32s(out, &[range.min, range.max]);
            }
            "Rect" => {
                let rect = data.borrow::<LuaRect>()?.0;
                out.push(tag::RECT);
                put_f32s(out, &[rect.min.x, rect.min.y, rect.max.x, rect.max.y]);
            }
            "PhysicalProperties" => {
                out.push(tag::PHYSICAL_PROPERTIES);
                match data.borrow::<LuaPhysicalProperties>()?.0 {
                    PhysicalProperties::Default => out.push(0),
                    PhysicalProperties::Custom {
                        density,
                        friction,
                        elasticity,
                        friction_weight,
                        elasticity_weight,
                    } => {
                        out.push(1);
                        // The sixth float is AcousticAbsorption, which this
                        // datatype doesn't carry yet: 1 is its default.
                        put_f32s(
                            out,
                            &[
                                density,
                                friction,
                                elasticity,
                                friction_weight,
                                elasticity_weight,
                                1.0,
                            ],
                        );
                    }
                }
            }
            "Region3" => {
                let (min, max) = data.borrow::<LuaRegion3>()?.bounds();
                out.push(tag::REGION3);
                vector3(out, min);
                vector3(out, max);
            }
            "Region3int16" => {
                let region = *data.borrow::<LuaRegion3int16>()?;
                out.push(tag::REGION3_INT16);
                put_i16s(out, &region.min);
                put_i16s(out, &region.max);
            }
            "Vector2int16" => {
                out.push(tag::VECTOR2_INT16);
                put_i16s(out, &data.borrow::<LuaVector2int16>()?.0);
            }
            "Vector3int16" => {
                out.push(tag::VECTOR3_INT16);
                put_i16s(out, &data.borrow::<LuaVector3int16>()?.0);
            }
            "Font" => {
                let font = data.borrow::<LuaFont>()?;
                out.push(tag::FONT);
                out.extend(font.0.weight.to_le_bytes());
                out.push(font.0.style.into());
                put_bytes(out, font.0.family.as_bytes());
                put_bytes(
                    out,
                    font.0.cached_face_id.as_deref().unwrap_or("").as_bytes(),
                );
            }
            "Path2DControlPoint" => {
                let point = *data.borrow::<LuaPath2DControlPoint>()?;
                out.push(tag::PATH2D_CONTROL_POINT);
                for u in [point.position, point.left, point.right] {
                    udim2(out, u);
                }
            }
            "TweenInfo" => {
                let info = data.borrow::<LuaTweenInfo>()?;
                out.push(tag::TWEEN_INFO);
                put_f32s(out, &[info.time, info.delay]);
                out.extend(info.repeat_count.to_le_bytes());
                put_u32(out, self.enum_value("EasingStyle", &info.style));
                put_u32(out, self.enum_value("EasingDirection", &info.direction));
                out.push(u8::from(info.reverses));
            }
            // An enum type, `Enum` itself, a `newproxy` and a rotation key
            // all come out as nil in Studio.
            "Enum" | "Enums" | "userdata" | "RotationCurveKey" => out.push(tag::NIL),
            _ => return Err(unsupported()),
        }
        Ok(())
    }

    fn enum_value(&self, enum_name: &str, item: &str) -> u32 {
        self.ctx
            .database()
            .enum_items(enum_name)
            .and_then(|items| items.iter().find(|(name, _)| name == item))
            .map_or(0, |(_, value)| *value)
    }
}

/// A dictionary key's bytes: a string as is, a number as its integer part
/// (out of range, the way x86 truncation saturates: `i64::MIN`).
fn key_text(key: &Value) -> Result<Vec<u8>> {
    let n = match key {
        Value::String(text) => return Ok(text.as_bytes().to_vec()),
        Value::Integer(n) => *n as f64,
        Value::Number(n) => *n,
        _ => return Err(mlua::Error::runtime("Invalid table key type used")),
    };
    const LIMIT: f64 = 9_223_372_036_854_775_808.0;
    let integer = if n > -LIMIT && n < LIMIT {
        n as i64
    } else {
        i64::MIN
    };
    Ok(integer.to_string().into_bytes())
}

fn mask(flags: &[bool]) -> u32 {
    flags
        .iter()
        .enumerate()
        .filter(|(_, on)| **on)
        .fold(0, |mask, (bit, _)| mask | 1 << bit)
}

fn number(out: &mut Vec<u8>, n: f64) {
    out.push(tag::FLOAT64);
    out.extend(n.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, n: u32) {
    out.extend(n.to_le_bytes());
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put_u32(out, bytes.len() as u32);
    out.extend_from_slice(bytes);
}

fn put_f32s(out: &mut Vec<u8>, values: &[f32]) {
    for v in values {
        out.extend(v.to_le_bytes());
    }
}

fn put_i16s(out: &mut Vec<u8>, values: &[i16]) {
    for v in values {
        out.extend(v.to_le_bytes());
    }
}

fn vector3(out: &mut Vec<u8>, v: Vector3Data) {
    put_f32s(out, &[v.x, v.y, v.z]);
}

fn udim(out: &mut Vec<u8>, u: UDim) {
    out.extend(u.scale.to_le_bytes());
    out.extend(u.offset.to_le_bytes());
}

fn udim2(out: &mut Vec<u8>, u: UDim2) {
    udim(out, u.x);
    udim(out, u.y);
}
