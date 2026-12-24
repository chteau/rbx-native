//! `Font` datatype: the family/weight/style triple behind `FontFace`-style
//! properties (e.g. `TextLabel.FontFace`).
//!
//! Roblox also has a legacy `Enum.Font` (e.g. `TextLabel.Font`) that shares this
//! type name in the reflection database; that ambiguity is resolved where
//! properties are written (`property/from_lua.rs`), not here.

use mlua::{Lua, MetaMethod, Result, Table, UserData, UserDataFields, UserDataMethods, Value};
use rbx_dom::{Font, FontStyle};

use crate::lua_enum::LuaEnumItem;

/// The lightest weight `Font.Bold` is true for.
const SEMI_BOLD: u16 = 600;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LuaFont(pub(crate) Font);

fn style_name(style: FontStyle) -> String {
    match style {
        FontStyle::Normal => "Normal".to_string(),
        FontStyle::Italic => "Italic".to_string(),
        FontStyle::Other(ordinal) => format!("Other({ordinal})"),
    }
}

fn style_from_value(value: &Value) -> Result<FontStyle> {
    match value {
        Value::String(text) => match text.to_str()?.as_ref() {
            "Normal" => Ok(FontStyle::Normal),
            "Italic" => Ok(FontStyle::Italic),
            other => Err(mlua::Error::runtime(format!(
                "Font.new: unknown style \"{other}\", expected \"Normal\" or \"Italic\""
            ))),
        },
        Value::Integer(ordinal) => Ok(FontStyle::from(*ordinal as u8)),
        Value::Number(ordinal) => Ok(FontStyle::from(*ordinal as u8)),
        Value::UserData(data) if data.borrow::<LuaEnumItem>().is_ok() => {
            let item = data.borrow::<LuaEnumItem>()?;
            Ok(FontStyle::from(item.value() as u8))
        }
        other => Err(mlua::Error::runtime(format!(
            "Font.new expected a style string or number, got {}",
            other.type_name()
        ))),
    }
}

impl UserData for LuaFont {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Font");
        fields.add_field_method_get("Family", |_, this| Ok(this.0.family.clone()));
        fields.add_field_method_get("Bold", |_, this| Ok(this.0.weight >= SEMI_BOLD));
        // Enum items, as Roblox hands them back (the number when the dump
        // has no item for it).
        fields.add_field_method_get("Weight", |lua, this| {
            let item: Value = lua
                .load("local v = ... return Enum.FontWeight:FromValue(v) or v")
                .call(i32::from(this.0.weight))?;
            Ok(item)
        });
        fields.add_field_method_get("Style", |lua, this| {
            let item: Value = lua
                .load("local n = ... return Enum.FontStyle:FromName(n) or n")
                .call(style_name(this.0.style))?;
            Ok(item)
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        // The cached face is a resolution detail: a face from `fromEnum`
        // equals the same family, weight and style from `new`.
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: LuaFont| {
            let (a, b) = (&this.0, &other.0);
            Ok(a.family == b.family && a.weight == b.weight && a.style == b.style)
        });
        // Studio 0.751: `Font { Family = <uri>, Weight = Bold, Style = Normal }`.
        methods.add_meta_method(MetaMethod::ToString, |lua, this, ()| {
            let weight: String = lua
                .load("local v = ... local item = Enum.FontWeight:FromValue(v) return item and item.Name or tostring(v)")
                .call(i32::from(this.0.weight))?;
            Ok(format!(
                "Font {{ Family = {}, Weight = {weight}, Style = {} }}",
                this.0.family,
                style_name(this.0.style)
            ))
        });
    }
}

impl mlua::FromLua for LuaFont {
    fn from_lua(value: Value, _: &Lua) -> Result<Self> {
        if let Value::UserData(data) = &value {
            if let Ok(inner) = data.borrow::<Self>() {
                return Ok(inner.clone());
            }
        }
        Err(mlua::Error::runtime(format!(
            "Font expected, got {}",
            value.type_name()
        )))
    }
}

/// `Font.new`'s weight: an `Enum.FontWeight` item (whose value is the CSS
/// weight, 100–900) or the number itself.
fn weight_from_value(value: &Value) -> Result<u16> {
    match value {
        Value::Integer(weight) => Ok(*weight as u16),
        Value::Number(weight) => Ok(*weight as u16),
        Value::UserData(data) if data.borrow::<LuaEnumItem>().is_ok() => {
            Ok(data.borrow::<LuaEnumItem>()?.value() as u16)
        }
        other => Err(mlua::Error::runtime(format!(
            "Font.new expected an Enum.FontWeight or number, got {}",
            other.type_name()
        ))),
    }
}

pub(crate) fn constructors(lua: &Lua) -> Result<Table> {
    let table = lua.create_table()?;
    table.set(
        "new",
        lua.create_function(
            |_, (family, weight, style): (String, Option<Value>, Option<Value>)| {
                let weight = match weight {
                    None | Some(Value::Nil) => 400,
                    Some(value) => weight_from_value(&value)?,
                };
                let style = match style {
                    Some(value) => style_from_value(&value)?,
                    None => FontStyle::Normal,
                };
                Ok(LuaFont(Font {
                    family,
                    weight,
                    style,
                    cached_face_id: None,
                }))
            },
        )?,
    )?;
    // `fromName`/`fromId` build the family URI `new` takes.
    let more: Table = lua
        .load(
            r#"
            local new = ...
            local function family(name) return "rbxasset://fonts/families/" .. name .. ".json" end
            return {
                fromName = function(name, weight, style) return new(family(name), weight, style) end,
                fromId = function(id, weight, style) return new("rbxassetid://" .. tostring(id), weight, style) end,
            }
            "#,
        )
        .set_name("=Font")
        .call(table.get::<mlua::Function>("new")?)?;
    for pair in more.pairs::<String, Value>() {
        let (key, value) = pair?;
        table.set(key, value)?;
    }
    table.set(
        "fromEnum",
        lua.create_function(|lua, item: Value| from_enum(lua, &item))?,
    )?;
    Ok(table)
}

/// The face file each legacy `Enum.Font` resolves to, by enum value, read
/// off Studio 0.750 (`Font.fromEnum` carries it as the cached face id).
const LEGACY_FACES: [&str; 52] = [
    "Arimo-Regular.ttf",
    "Arimo-Regular.ttf",
    "Arimo-Bold.ttf",
    "SourceSansPro-Regular.ttf",
    "SourceSansPro-Bold.ttf",
    "SourceSansPro-Light.ttf",
    "SourceSansPro-It.ttf",
    "AccanthisADFStd-Regular.otf",
    "Guru-Regular.otf",
    "ComicNeue-Angular-Bold.ttf",
    "Inconsolata-Regular.ttf",
    "HWYGOTH.ttf",
    "zekton_rg.ttf",
    "PressStart2P-Regular.ttf",
    "Balthazar-Regular.ttf",
    "RomanAntique.otf",
    "SourceSansPro-Semibold.ttf",
    "Montserrat-Regular.ttf",
    "Montserrat-Medium.ttf",
    "Montserrat-Bold.ttf",
    "Montserrat-Black.ttf",
    "AmaticSC-Regular.ttf",
    "Bangers-Regular.ttf",
    "Creepster-Regular.ttf",
    "DenkOne-Regular.ttf",
    "Fondamento-Regular.ttf",
    "FredokaOne-Regular.ttf",
    "GrenzeGotisch-Regular.ttf",
    "IndieFlower-Regular.ttf",
    "JosefinSans-Regular.ttf",
    "Jura-Regular.ttf",
    "Kalam-Regular.ttf",
    "LuckiestGuy-Regular.ttf",
    "Merriweather-Regular.ttf",
    "Michroma-Regular.ttf",
    "Nunito-Regular.ttf",
    "Oswald-Regular.ttf",
    "PatrickHand-Regular.ttf",
    "PermanentMarker-Regular.ttf",
    "Roboto-Regular.ttf",
    "RobotoCondensed-Regular.ttf",
    "RobotoMono-Regular.ttf",
    "Sarpanch-Regular.ttf",
    "SpecialElite-Regular.ttf",
    "TitilliumWeb-Regular.ttf",
    "Ubuntu-Regular.ttf",
    "BuilderSans-Regular.otf",
    "BuilderSans-Medium.otf",
    "BuilderSans-Bold.otf",
    "BuilderSans-ExtraBold.otf",
    "Arimo-Regular.ttf",
    "Arimo-Bold.ttf",
];

/// `Font.fromEnum`: the legacy font's family, weight and style, and the
/// face file it already resolved to, as Studio hands it back.
fn from_enum(lua: &Lua, item: &Value) -> Result<LuaFont> {
    let item = match item {
        Value::UserData(data) if data.is::<LuaEnumItem>() => data.borrow::<LuaEnumItem>()?,
        _ => return Err(mlua::Error::runtime("Invalid value for enum 'Font'")),
    };
    let font = (item.enum_name() == "Font")
        .then(|| Font::from_legacy(item.value()))
        .flatten()
        .ok_or_else(|| {
            let message = format!(
                "Enum.{}.{} can't be passed to Font.fromEnum",
                item.enum_name(),
                item.item_name()
            );
            super::located(lua, &message)
        })?;
    let face = LEGACY_FACES.get(item.value() as usize);
    Ok(LuaFont(Font {
        cached_face_id: face.map(|face| format!("rbxasset://fonts/{face}")),
        ..font
    }))
}
