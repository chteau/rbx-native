//! `CatalogSearchParams`, what `AvatarEditorService:SearchCatalogAsync`
//! takes: a bag of filter fields with the creator docs' defaults; a field
//! it doesn't have is an error, as a live server words it.

use std::collections::BTreeMap;

use mlua::{
    Lua, MetaMethod, ObjectLike, Result, Table, UserData, UserDataFields, UserDataMethods, Value,
};

use super::tween_info::enum_item;

#[derive(Clone, Debug)]
pub(crate) struct LuaCatalogParams {
    fields: BTreeMap<&'static str, Value>,
}

const FIELDS: &[&str] = &[
    "SearchKeyword",
    "MinPrice",
    "MaxPrice",
    "SortType",
    "SortAggregation",
    "CategoryFilter",
    "SalesTypeFilter",
    "BundleTypes",
    "AssetTypes",
    "IncludeOffSale",
    "CreatorName",
    "CreatorType",
    "CreatorId",
    "Limit",
];

fn defaults(lua: &Lua) -> Result<BTreeMap<&'static str, Value>> {
    let mut f = BTreeMap::new();
    f.insert("SearchKeyword", Value::String(lua.create_string("")?));
    f.insert("MinPrice", Value::Integer(0));
    f.insert("MaxPrice", Value::Integer(2_147_483_647));
    f.insert("SortType", enum_item(lua, "CatalogSortType", "Relevance")?);
    f.insert(
        "SortAggregation",
        enum_item(lua, "CatalogSortAggregation", "AllTime")?,
    );
    f.insert(
        "CategoryFilter",
        enum_item(lua, "CatalogCategoryFilter", "None")?,
    );
    f.insert("SalesTypeFilter", enum_item(lua, "SalesTypeFilter", "All")?);
    f.insert("BundleTypes", Value::Table(lua.create_table()?));
    f.insert("AssetTypes", Value::Table(lua.create_table()?));
    f.insert("IncludeOffSale", Value::Boolean(false));
    f.insert("CreatorName", Value::String(lua.create_string("")?));
    f.insert("CreatorType", enum_item(lua, "CreatorTypeFilter", "All")?);
    f.insert("CreatorId", Value::Integer(0));
    f.insert("Limit", Value::Integer(30));
    Ok(f)
}

/// A field's value in `tostring`: an enum item by its bare name, a list by
/// its items.
fn text(value: Option<&Value>) -> Result<String> {
    match value {
        None | Some(Value::Nil) => Ok(String::new()),
        Some(Value::UserData(item)) => item.get("Name"),
        Some(Value::Table(list)) => {
            let items: Result<Vec<String>> = list
                .sequence_values::<Value>()
                .map(|item| text(Some(&item?)))
                .collect();
            Ok(items?.join(", "))
        }
        Some(other) => other.to_string(),
    }
}

fn field(key: &str) -> Result<&'static str> {
    FIELDS.iter().copied().find(|f| *f == key).ok_or_else(|| {
        mlua::Error::runtime(format!(
            "{key} is not a valid member of CatalogSearchParams"
        ))
    })
}

impl UserData for LuaCatalogParams {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "CatalogSearchParams");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |_, this, key: String| {
            Ok(this.fields.get(field(&key)?).cloned().unwrap_or(Value::Nil))
        });
        methods.add_meta_method_mut(
            MetaMethod::NewIndex,
            |_, this, (key, value): (String, Value)| {
                this.fields.insert(field(&key)?, value);
                Ok(())
            },
        );
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| {
            // Studio 0.751's order; the price range and creator id are left
            // out of it.
            let mut shown = Vec::new();
            for key in [
                "SearchKeyword",
                "CategoryFilter",
                "SortType",
                "SortAggregation",
                "SalesTypeFilter",
                "CreatorName",
                "Limit",
                "CreatorType",
                "BundleTypes",
                "AssetTypes",
                "IncludeOffSale",
            ] {
                shown.push(format!("{key}={}", text(this.fields.get(key))?));
            }
            Ok(format!("CatalogSearchParams{{{}}}", shown.join(", ")))
        });
    }
}

pub(super) fn register(lua: &Lua) -> Result<()> {
    let table: Table = lua.create_table()?;
    table.set(
        "new",
        lua.create_function(|lua, ()| {
            Ok(LuaCatalogParams {
                fields: defaults(lua)?,
            })
        })?,
    )?;
    lua.globals().set("CatalogSearchParams", table)
}
