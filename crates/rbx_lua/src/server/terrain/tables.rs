//! The `[x][y][z]` arrays `Terrain`'s voxel methods take and give.

use mlua::{AnyUserData, Lua, Result, Table, Value};

use super::{material, vector};
use crate::ctx::Ctx;
use crate::plugin::api::Arg;

/// A `[x][y][z]` array of `size`, from cells X fastest.
pub(super) fn grid_table(
    lua: &Lua,
    size: [usize; 3],
    value: impl Fn(usize) -> Result<Value>,
) -> Result<Table> {
    let out = lua.create_table()?;
    for x in 0..size[0] {
        let tx = lua.create_table()?;
        for y in 0..size[1] {
            let ty = lua.create_table()?;
            for z in 0..size[2] {
                ty.raw_set(z + 1, value(x + size[0] * (y + size[1] * z))?)?;
            }
            tx.raw_set(y + 1, ty)?;
        }
        out.raw_set(x + 1, tx)?;
    }
    Ok(out)
}

/// A `[x][y][z]` array flattened X fastest, and its size.
pub(super) fn flat<T>(
    table: &Table,
    mut read: impl FnMut(Value) -> Result<T>,
) -> Result<([usize; 3], Vec<T>)> {
    let nx = table.raw_len();
    let first: Option<Table> = table.raw_get(1)?;
    let ny = first.as_ref().map_or(0, |t| t.raw_len());
    let nz = match first
        .as_ref()
        .map(|t| t.raw_get::<Option<Table>>(1))
        .transpose()?
    {
        Some(Some(t)) => t.raw_len(),
        _ => 0,
    };
    let mut cells = Vec::with_capacity(nx * ny * nz);
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let column: Table = table.raw_get::<Table>(x + 1)?.raw_get(y + 1)?;
                cells.push(read(column.raw_get(z + 1)?)?);
            }
        }
    }
    Ok(([nx, ny, nz], cells))
}

/// `ReadVoxels`' two arrays, indexed `[x][y][z]`, each with a `Size`.
pub(super) fn voxel_tables(
    lua: &Lua,
    ctx: &Ctx,
    size: [usize; 3],
    materials: &[String],
    occupancies: &[f64],
) -> Result<(Table, Table)> {
    let mats = lua.create_table()?;
    let occs = lua.create_table()?;
    for x in 0..size[0] {
        let (mx, ox) = (lua.create_table()?, lua.create_table()?);
        for y in 0..size[1] {
            let (my, oy) = (lua.create_table()?, lua.create_table()?);
            for z in 0..size[2] {
                let i = x + size[0] * (y + size[1] * z);
                let item = Arg::Enum {
                    enum_name: "Material".into(),
                    item: materials[i].clone(),
                };
                my.raw_set(z + 1, crate::plugin::arg::to_lua(lua, ctx, &item)?)?;
                oy.raw_set(z + 1, occupancies[i])?;
            }
            mx.raw_set(y + 1, my)?;
            ox.raw_set(y + 1, oy)?;
        }
        mats.raw_set(x + 1, mx)?;
        occs.raw_set(x + 1, ox)?;
    }
    let dims = size.map(|n| n as f64);
    mats.raw_set("Size", vector(lua, dims)?)?;
    occs.raw_set("Size", vector(lua, dims)?)?;
    Ok((mats, occs))
}

/// `WriteVoxels`' arrays flattened X fastest, and their size.
pub(super) fn flatten(
    materials: &Table,
    occupancies: &Table,
) -> Result<([usize; 3], Vec<String>, Vec<f64>)> {
    let nx = materials.raw_len();
    let first: Option<Table> = materials.raw_get(1)?;
    let ny = first.as_ref().map_or(0, |t| t.raw_len());
    let nz = match first
        .as_ref()
        .map(|t| t.raw_get::<Option<Table>>(1))
        .transpose()?
    {
        Some(Some(t)) => t.raw_len(),
        _ => 0,
    };
    let size = [nx, ny, nz];
    let count = nx * ny * nz;
    let mut mats = vec![String::new(); count];
    let mut occs = vec![0.0; count];
    for x in 0..nx {
        let (mx, ox): (Table, Table) = (materials.raw_get(x + 1)?, occupancies.raw_get(x + 1)?);
        for y in 0..ny {
            let (my, oy): (Table, Table) = (mx.raw_get(y + 1)?, ox.raw_get(y + 1)?);
            for z in 0..nz {
                let i = x + nx * (y + ny * z);
                mats[i] = material(&my.raw_get::<AnyUserData>(z + 1)?)?;
                occs[i] = oy.raw_get::<f64>(z + 1)?;
            }
        }
    }
    Ok((size, mats, occs))
}
