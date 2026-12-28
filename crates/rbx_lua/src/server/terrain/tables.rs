//! The `[x][y][z]` arrays `Terrain`'s voxel methods take and give.

use mlua::{Function, Lua, Result, Table, Value};

use super::{material, material_item, vector};
use crate::ctx::Ctx;

/// The `Enum.Material` items of `names`, each distinct one looked up once: a
/// region has millions of cells of a handful of materials.
pub(super) struct Items(Vec<(&'static str, Value)>);

impl Items {
    pub(super) fn of(lua: &Lua, ctx: &Ctx, names: &[&'static str]) -> Result<Items> {
        let mut items = Items(Vec::new());
        let mut last = "";
        for &name in names {
            if name != last && items.at(name).is_none() {
                items.0.push((name, material_item(lua, ctx, name)?));
            }
            last = name;
        }
        Ok(items)
    }

    fn at(&self, name: &str) -> Option<&Value> {
        self.0.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
    }

    pub(super) fn get(&self, name: &str) -> Value {
        self.at(name).cloned().unwrap_or(Value::Nil)
    }
}

/// A `[x][y][z]` array of `size`, from cells X fastest.
pub(super) fn grid_table(
    lua: &Lua,
    size: [usize; 3],
    value: impl Fn(usize) -> Result<Value>,
) -> Result<Table> {
    let out = lua.create_table_with_capacity(size[0], 1)?;
    for x in 0..size[0] {
        let tx = lua.create_table_with_capacity(size[1], 0)?;
        for y in 0..size[1] {
            let ty = lua.create_table_with_capacity(size[2], 0)?;
            for z in 0..size[2] {
                ty.raw_set(z + 1, value(x + size[0] * (y + size[1] * z))?)?;
            }
            tx.raw_set(y + 1, ty)?;
        }
        out.raw_set(x + 1, tx)?;
    }
    Ok(out)
}

/// `ReadVoxels`' two arrays, indexed `[x][y][z]`, each with a `Size`.
pub(super) fn voxel_tables(
    lua: &Lua,
    ctx: &Ctx,
    size: [usize; 3],
    materials: &[&'static str],
    occupancies: &[f64],
) -> Result<(Table, Table)> {
    let items = Items::of(lua, ctx, materials)?;
    let mats = grid_table(lua, size, |i| Ok(items.get(materials[i])))?;
    let occs = grid_table(lua, size, |i| Ok(Value::Number(occupancies[i])))?;
    let dims = size.map(|n| n as f64);
    mats.raw_set("Size", vector(lua, dims)?)?;
    occs.raw_set("Size", vector(lua, dims)?)?;
    Ok((mats, occs))
}

/// `typeof(value)`, for an argument error.
fn type_of(lua: &Lua, value: &Value) -> Result<String> {
    lua.globals()
        .get::<Function>("typeof")?
        .call::<String>(value.clone())
}

/// A `[x][y][z]` array of `size`, flattened X fastest. `shape` words the
/// error for a dimension of the wrong length (the dimension, its expected
/// length and the 1-based indices above it), `item` the error for an entry
/// `read` refuses.
fn flat<T>(
    lua: &Lua,
    table: &Table,
    size: [usize; 3],
    shape: impl Fn(usize, &[usize]) -> String,
    item: impl Fn(&[usize], String) -> String,
    read: impl Fn(&Value) -> Option<T>,
) -> Result<Vec<T>> {
    let [nx, ny, nz] = size;
    let fail = |message: String| Err(mlua::Error::runtime(message));
    let length = |t: &Option<Table>, n: usize| t.as_ref().is_some_and(|t| t.raw_len() == n);
    if table.raw_len() != nx {
        return fail(shape(0, &[]));
    }
    let mut slots: Vec<Option<T>> = (0..nx * ny * nz).map(|_| None).collect();
    for x in 0..nx {
        let tx: Option<Table> = table.raw_get(x + 1).ok();
        if !length(&tx, ny) {
            return fail(shape(1, &[x + 1]));
        }
        let tx = tx.expect("checked");
        for y in 0..ny {
            let ty: Option<Table> = tx.raw_get(y + 1).ok();
            if !length(&ty, nz) {
                return fail(shape(2, &[x + 1, y + 1]));
            }
            let ty = ty.expect("checked");
            for z in 0..nz {
                let value: Value = ty.raw_get(z + 1)?;
                match read(&value) {
                    Some(v) => slots[x + nx * (y + ny * z)] = Some(v),
                    None => return fail(item(&[x + 1, y + 1, z + 1], type_of(lua, &value)?)),
                }
            }
        }
    }
    Ok(slots.into_iter().map(|v| v.expect("filled")).collect())
}

/// A number, as an array entry.
pub(super) fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => Some(*n),
        Value::Integer(n) => Some(*n as f64),
        _ => None,
    }
}

/// An `Enum.Material` item's name, as an array entry.
pub(super) fn material_name(value: &Value) -> Option<String> {
    match value {
        Value::UserData(u) => material(u).ok(),
        _ => None,
    }
}

/// One of `WriteVoxels`' arrays (`name` is `materials` or `occupancy`),
/// with Studio 0.751's errors (TerrainEdit `err_write_size`, `wv_*`,
/// `write_*_type`).
pub(super) fn write_array<T>(
    lua: &Lua,
    table: &Table,
    name: &str,
    size: [usize; 3],
    expected: &str,
    read: impl Fn(&Value) -> Option<T>,
) -> Result<Vec<T>> {
    let at = |indices: &[usize]| indices.iter().map(|i| format!("[{i}]")).collect::<String>();
    let shape = |dimension: usize, indices: &[usize]| {
        let what = match dimension {
            0 => format!("{}x{}x{} array", size[0], size[1], size[2]),
            1 => format!("{}x{} array", size[1], size[2]),
            _ => format!("{}-element array", size[2]),
        };
        format!(
            "Bad argument {name}{} to 'WriteVoxels' ({what} expected)",
            at(indices)
        )
    };
    let item = |indices: &[usize], got: String| {
        format!(
            "Bad argument {name}{} to 'WriteVoxels' ({expected} expected, got {got})",
            at(indices)
        )
    };
    flat(lua, table, size, shape, item, read)
}

/// One of `WriteVoxelChannels`' arrays, with Studio 0.751's errors: each
/// names a length one more than the region's (TerrainEdit `wc_*`: a 3-cell
/// wide region asks for "size 4" along X, though 3 is what it takes).
pub(super) fn channel_array<T>(
    lua: &Lua,
    table: &Table,
    size: [usize; 3],
    expected: &str,
    read: impl Fn(&Value) -> Option<T>,
) -> Result<Vec<T>> {
    let shape = |dimension: usize, indices: &[usize]| {
        let n = size[dimension] + 1;
        match indices {
            [] => format!("Array of size {n} expected for X dimension"),
            [x] => format!("Array of size {n} expected for Y dimension at x={x}"),
            [x, y, ..] => format!("Array of size {n} expected for Z dimension at x={x}, y={y}"),
        }
    };
    // A number's error is worded as Luau's own (TerrainEdit `wc_type`).
    let item = |_: &[usize], got: String| match expected {
        "number" => format!("invalid argument #-1 (number expected, got {got})"),
        _ => format!("{expected} expected, got {got}"),
    };
    flat(lua, table, size, shape, item, read)
}
