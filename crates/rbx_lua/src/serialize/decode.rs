//! Bytes -> Luau value, reading what Studio reads and refusing what it
//! refuses, in its words (most of them carry no method prefix there).
//!
//! Studio is lenient in places, and so is this: an enum item it doesn't
//! know reads as nil, a BrickColor number as "Medium stone grey", an easing
//! value as the `TweenInfo` default, and a number or colour sequence that
//! breaks its rules as the default sequence. Physical properties are
//! clamped to their ranges.

use mlua::{IntoLua, Lua, Result, Value};
use rbx_dom::{
    CFrameData, Color3Data, ColorSequence, ColorSequenceKeypoint, Font, FontStyle, NumberRange,
    NumberSequence, NumberSequenceKeypoint, PhysicalProperties, Rect, UDim, UDim2, Vector2Data,
    Vector3Data,
};

use super::{tag, MAX_DEPTH, MAX_ENTRIES};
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
use crate::datatypes::physical_properties::{clamped, LuaPhysicalProperties};
use crate::datatypes::rect::LuaRect;
use crate::datatypes::sequence::{
    LuaColorSequence, LuaColorSequenceKeypoint, LuaNumberSequence, LuaNumberSequenceKeypoint,
};
use crate::datatypes::vector3::LuaVector3;
use crate::lua_enum::LuaEnumItem;

fn fail(message: &str) -> mlua::Error {
    mlua::Error::runtime(message)
}

pub(super) fn decode(lua: &Lua, ctx: &Ctx, bytes: &[u8]) -> Result<Value> {
    let mut reader = Reader {
        lua,
        ctx,
        bytes,
        at: 0,
        entries: 0,
    };
    let value = reader.value(0)?;
    if reader.at != bytes.len() {
        return Err(fail(
            "SerializationService:DeserializeValue: buffer has data after the serialized value",
        ));
    }
    Ok(value)
}

struct Reader<'a> {
    lua: &'a Lua,
    ctx: &'a Ctx,
    bytes: &'a [u8],
    at: usize,
    entries: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        if self.bytes.len() - self.at < n {
            return Err(fail("Unexpected end of file while reading bytes"));
        }
        self.at += n;
        Ok(&self.bytes[self.at - n..self.at])
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into().expect("took N bytes"))
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    fn i16(&mut self) -> Result<i16> {
        Ok(i16::from_le_bytes(self.array()?))
    }

    fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_le_bytes(self.array()?))
    }

    fn f32s<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut out = [0.0; N];
        for v in &mut out {
            *v = self.f32()?;
        }
        Ok(out)
    }

    /// A count or length, refused once it claims more than is left.
    fn length(&mut self) -> Result<usize> {
        let n = self.u32()? as usize;
        if n > self.bytes.len() - self.at {
            return Err(fail("VariantSerializer length exceeds remaining data"));
        }
        Ok(n)
    }

    fn bytes(&mut self) -> Result<Vec<u8>> {
        let n = self.length()?;
        Ok(self.take(n)?.to_vec())
    }

    fn text(&mut self) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.bytes()?).into_owned())
    }

    fn vector3(&mut self) -> Result<Vector3Data> {
        let [x, y, z] = self.f32s()?;
        Ok(Vector3Data { x, y, z })
    }

    fn udim(&mut self) -> Result<UDim> {
        Ok(UDim {
            scale: self.f32()?,
            offset: self.i32()?,
        })
    }

    fn udim2(&mut self) -> Result<UDim2> {
        Ok(UDim2 {
            x: self.udim()?,
            y: self.udim()?,
        })
    }

    fn count(&mut self) -> Result<usize> {
        let n = self.length()?;
        self.entries += n;
        if self.entries > MAX_ENTRIES {
            return Err(fail("VariantSerializer element count exceeds the maximum"));
        }
        Ok(n)
    }

    fn value(&mut self, depth: usize) -> Result<Value> {
        let lua = self.lua;
        Ok(match self.u8()? {
            tag::NIL => Value::Nil,
            tag::STRING => Value::String(lua.create_string(self.bytes()?)?),
            tag::BOOL => match self.u8()? {
                0 => Value::Boolean(false),
                1 => Value::Boolean(true),
                _ => return Err(fail("VariantSerializer bool is not 0 or 1")),
            },
            tag::INT32 => Value::Number(self.i32()?.into()),
            tag::FLOAT32 => Value::Number(self.f32()?.into()),
            tag::FLOAT64 => Value::Number(f64::from_le_bytes(self.array()?)),
            tag::INT64 => Value::Number(i64::from_le_bytes(self.array()?) as f64),
            tag::ARRAY | tag::DICTIONARY if depth >= MAX_DEPTH => {
                return Err(fail("VariantSerializer nesting exceeds the maximum depth"))
            }
            tag::ARRAY => {
                let n = self.count()?;
                let table = lua.create_table_with_capacity(n, 0)?;
                for index in 1..=n {
                    table.raw_set(index, self.value(depth + 1)?)?;
                }
                Value::Table(table)
            }
            tag::DICTIONARY => {
                let n = self.count()?;
                let table = lua.create_table_with_capacity(0, n)?;
                for _ in 0..n {
                    let key = lua.create_string(self.bytes()?)?;
                    table.raw_set(key, self.value(depth + 1)?)?;
                }
                Value::Table(table)
            }
            tag::BUFFER => Value::Buffer(lua.create_buffer(self.bytes()?)?),
            other => self.datatype(other)?,
        })
    }

    /// Everything that can't hold a table, kept out of [`Self::value`] so
    /// the frame that recurses a hundred tables deep stays small.
    #[inline(never)]
    fn datatype(&mut self, tag: u8) -> Result<Value> {
        let lua = self.lua;
        Ok(match tag {
            tag::UDIM => LuaUDim(self.udim()?).into_lua(lua)?,
            tag::UDIM2 => LuaUDim2(self.udim2()?).into_lua(lua)?,
            tag::RAY => LuaRay {
                origin: self.vector3()?,
                direction: self.vector3()?,
            }
            .into_lua(lua)?,
            tag::FACES => {
                let mask = self.u32()?;
                LuaFaces {
                    flags: std::array::from_fn(|bit| mask & 1 << bit != 0),
                }
                .into_lua(lua)?
            }
            tag::AXES => {
                let mask = self.u32()?;
                LuaAxes {
                    flags: std::array::from_fn(|bit| mask & 1 << bit != 0),
                }
                .into_lua(lua)?
            }
            tag::BRICK_COLOR => LuaBrickColor::from_number(self.u32()?).into_lua(lua)?,
            tag::COLOR3 => {
                let [r, g, b] = self.f32s()?;
                LuaColor3(Color3Data { r, g, b }).into_lua(lua)?
            }
            tag::VECTOR2 => {
                let [x, y] = self.f32s()?;
                LuaVector2(Vector2Data { x, y }).into_lua(lua)?
            }
            tag::VECTOR3 => LuaVector3(self.vector3()?).into_lua(lua)?,
            tag::VECTOR2_INT16 => LuaVector2int16([self.i16()?, self.i16()?]).into_lua(lua)?,
            tag::VECTOR3_INT16 => {
                LuaVector3int16([self.i16()?, self.i16()?, self.i16()?]).into_lua(lua)?
            }
            tag::CFRAME => {
                let position = self.vector3()?;
                let rotation = match self.u8()? {
                    0 => self.f32s()?,
                    id => rbx_dom::rotation::basic_rotation(id)
                        .ok_or_else(|| fail("VariantSerializer CFrame orientation is invalid"))?,
                };
                LuaCFrame(CFrameData { position, rotation }).into_lua(lua)?
            }
            tag::ENUM_ITEM => self.enum_item()?,
            tag::INSTANCE => {
                return Err(fail(
                    "VariantSerializer Instance values cannot be deserialized",
                ))
            }
            tag::INSTANCE_REF => {
                return Err(fail(
                    "InstanceRef deserialization requires an ExpandedSerializer",
                ))
            }
            tag::NUMBER_SEQUENCE => {
                let n = self.length()?;
                let mut keypoints = Vec::with_capacity(n);
                for _ in 0..n {
                    keypoints.push(self.number_keypoint()?);
                }
                LuaNumberSequence(number_sequence(keypoints)).into_lua(lua)?
            }
            tag::NUMBER_SEQUENCE_KEYPOINT => {
                LuaNumberSequenceKeypoint(self.number_keypoint()?).into_lua(lua)?
            }
            tag::COLOR_SEQUENCE => {
                let n = self.length()?;
                let mut keypoints = Vec::with_capacity(n);
                for _ in 0..n {
                    keypoints.push(self.color_keypoint()?);
                }
                LuaColorSequence(color_sequence(keypoints)).into_lua(lua)?
            }
            tag::COLOR_SEQUENCE_KEYPOINT => {
                LuaColorSequenceKeypoint(self.color_keypoint()?).into_lua(lua)?
            }
            tag::NUMBER_RANGE => {
                let [min, max] = self.f32s()?;
                LuaNumberRange(NumberRange { min, max }).into_lua(lua)?
            }
            tag::RECT => {
                // Read back corner by corner, the smaller one first
                // (measured: 1, 0, 0, 0 reads as 0, 0, 1, 0).
                let [x0, y0, x1, y1] = self.f32s()?;
                LuaRect(Rect {
                    min: Vector2Data {
                        x: x0.min(x1),
                        y: y0.min(y1),
                    },
                    max: Vector2Data {
                        x: x0.max(x1),
                        y: y0.max(y1),
                    },
                })
                .into_lua(lua)?
            }
            tag::PHYSICAL_PROPERTIES => self.physical_properties()?,
            tag::THREE_BYTES => {
                self.take(3)?;
                Value::Nil
            }
            tag::REGION3 => LuaRegion3 {
                min: self.vector3()?,
                max: self.vector3()?,
            }
            .into_lua(lua)?,
            tag::REGION3_INT16 => LuaRegion3int16 {
                min: [self.i16()?, self.i16()?, self.i16()?],
                max: [self.i16()?, self.i16()?, self.i16()?],
            }
            .into_lua(lua)?,
            tag::FONT => self.font()?,
            // `SecurityCapabilities` isn't a datatype here yet.
            tag::SECURITY_CAPABILITIES => {
                self.take(8)?;
                Value::Nil
            }
            tag::PATH2D_CONTROL_POINT => LuaPath2DControlPoint {
                position: self.udim2()?,
                left: self.udim2()?,
                right: self.udim2()?,
            }
            .into_lua(lua)?,
            tag::TWEEN_INFO | tag::TWEEN_INFO_ALT => self.tween_info()?,
            tag::BLOB => {
                self.bytes()?;
                Value::Nil
            }
            _ => return Err(fail("Unknown serialization type")),
        })
    }

    fn number_keypoint(&mut self) -> Result<NumberSequenceKeypoint> {
        let [envelope, time, value] = self.f32s()?;
        Ok(NumberSequenceKeypoint {
            time,
            value,
            envelope,
        })
    }

    fn color_keypoint(&mut self) -> Result<ColorSequenceKeypoint> {
        let [envelope, time, r, g, b] = self.f32s()?;
        Ok(ColorSequenceKeypoint {
            time,
            color: Color3Data { r, g, b },
            envelope,
        })
    }

    fn enum_item(&mut self) -> Result<Value> {
        let enum_name = self.text()?;
        let value = self.u32()?;
        let item = self
            .ctx
            .database()
            .enum_items(&enum_name)
            .and_then(|items| items.iter().find(|(_, v)| *v == value))
            .map(|(name, _)| name.clone());
        match item {
            Some(name) => {
                LuaEnumItem::new(enum_name, name, value, self.ctx.clone()).interned(self.lua)
            }
            None => Ok(Value::Nil),
        }
    }

    fn physical_properties(&mut self) -> Result<Value> {
        if self.u8()? == 0 {
            return LuaPhysicalProperties(PhysicalProperties::Default, 1.0).into_lua(self.lua);
        }
        let [density, friction, elasticity, friction_weight, elasticity_weight, acoustic] =
            self.f32s()?;
        LuaPhysicalProperties(
            clamped([
                density,
                friction,
                elasticity,
                friction_weight,
                elasticity_weight,
            ]),
            acoustic,
        )
        .into_lua(self.lua)
    }

    fn font(&mut self) -> Result<Value> {
        let weight = u16::from_le_bytes(self.array()?);
        let style = self.u8()?;
        let family = self.text()?;
        let cached = self.text()?;
        if !(100..=900).contains(&weight) || weight % 100 != 0 || style > 1 {
            return Err(fail(
                "VariantSerializer Font has an invalid weight or style",
            ));
        }
        LuaFont(Font {
            family,
            weight,
            style: FontStyle::from(style),
            cached_face_id: (!cached.is_empty()).then_some(cached),
        })
        .into_lua(self.lua)
    }

    fn tween_info(&mut self) -> Result<Value> {
        let [time, delay] = self.f32s()?;
        let repeat_count = self.i32()?;
        let style = self.u32()?;
        let direction = self.u32()?;
        let reverses = self.u8()? != 0;
        let name = |enum_name: &str, value: u32, default: &str| {
            self.ctx
                .database()
                .enum_items(enum_name)
                .and_then(|items| items.iter().find(|(_, v)| *v == value))
                .map_or(default.to_owned(), |(name, _)| name.clone())
        };
        LuaTweenInfo {
            time,
            delay,
            repeat_count,
            reverses,
            style: name("EasingStyle", style, "Quad"),
            direction: name("EasingDirection", direction, "Out"),
        }
        .into_lua(self.lua)
    }
}

/// Studio's rules for a keyframed sequence read back: 2 to 20 keypoints,
/// starting at 0, ending at 1, in order. Anything else is the default.
fn ordered<T>(keypoints: &[T], time: impl Fn(&T) -> f32) -> bool {
    (2..=20).contains(&keypoints.len())
        && keypoints.first().is_some_and(|k| time(k) == 0.0)
        && keypoints.last().is_some_and(|k| time(k) == 1.0)
        && keypoints.windows(2).all(|w| time(&w[0]) <= time(&w[1]))
}

fn number_sequence(keypoints: Vec<NumberSequenceKeypoint>) -> NumberSequence {
    if ordered(&keypoints, |k| k.time) {
        return NumberSequence { keypoints };
    }
    let point = |time| NumberSequenceKeypoint {
        time,
        value: 0.0,
        envelope: 0.0,
    };
    NumberSequence {
        keypoints: vec![point(0.0), point(1.0)],
    }
}

fn color_sequence(keypoints: Vec<ColorSequenceKeypoint>) -> ColorSequence {
    let in_range = |c: &Color3Data| [c.r, c.g, c.b].iter().all(|v| (0.0..=1.0).contains(v));
    if ordered(&keypoints, |k| k.time) && keypoints.iter().all(|k| in_range(&k.color)) {
        return ColorSequence { keypoints };
    }
    let white = Color3Data {
        r: 1.0,
        g: 1.0,
        b: 1.0,
    };
    let point = |time| ColorSequenceKeypoint {
        time,
        color: white,
        envelope: 0.0,
    };
    ColorSequence {
        keypoints: vec![point(0.0), point(1.0)],
    }
}
