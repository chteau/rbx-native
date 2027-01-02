//! `Terrain`'s methods on a server: the voxel edits and reads go to
//! [`Physics::terrain`], the cell conversions are answered here.

use std::rc::Rc;

use mlua::{AnyUserData, IntoLua, Lua, Result, Table, Value};

use super::Physics;

mod edit;
mod op;
mod shape;
mod slots;
mod tables;
pub mod voxels;

pub use edit::{read_palette, write_palette};
pub use op::{ChannelMaterials, TerrainOp, TerrainReply};
use tables::{channel_array, grid_table, material_name, number, voxel_tables, write_array};

/// Carries out one `Terrain` method: on a server's physics, or on the
/// place in Edit.
type Run = Rc<dyn Fn(&Lua, TerrainOp) -> Result<TerrainReply>>;
use crate::ctx::Ctx;
use crate::datatypes::cframe::LuaCFrame;
use crate::datatypes::color3::LuaColor3;
use crate::datatypes::int16::{LuaRegion3int16, LuaVector3int16};
use crate::datatypes::params::LuaRegion3;
use crate::datatypes::vector3::LuaVector3;
use crate::lua_enum::LuaEnumItem;
use crate::plugin::api::Arg;

/// Studs along a voxel edge.
const CELL: f64 = 4.0;

/// The channels `ReadVoxelChannels`/`WriteVoxelChannels` know.
/// `SolidMaterialIndex` is the material's slot in the voxel file (TerrainEdit
/// `idx_*`: Grass 2, Brick 5, Sand 6, Rock 8, Snow 10, Pavement 22).
const CHANNELS: [&str; 4] = [
    "SolidMaterial",
    "SolidMaterialIndex",
    "SolidOccupancy",
    "LiquidOccupancy",
];

/// The slot a `SolidMaterialIndex` names.
fn slot_material(index: f64) -> Result<rbx_terrain::Material> {
    u8::try_from(index as i64)
        .ok()
        .and_then(rbx_terrain::Material::from_slot)
        .ok_or_else(|| mlua::Error::runtime("Out-of-bounds slot index can not be written"))
}

/// Roblox's terrain bounds, `Terrain.MaxExtents`, in cells.
const MAX_CELLS: i16 = 32000;

fn material_item(lua: &Lua, ctx: &Ctx, name: &str) -> Result<Value> {
    crate::plugin::arg::to_lua(
        lua,
        ctx,
        &Arg::Enum {
            enum_name: "Material".into(),
            item: name.to_owned(),
        },
    )
}

/// The cells a `CopyRegion` took, X fastest.
#[derive(Clone)]
struct Copied {
    size: [usize; 3],
    cells: Vec<rbx_terrain::Cell>,
}

/// What each `TerrainRegion` copied, by referent, for this Lua state.
#[derive(Default)]
struct Regions(std::collections::HashMap<rbx_dom::Ref, Copied>);

fn regions(lua: &Lua) -> Result<mlua::AppDataRefMut<'_, Regions>> {
    if lua.app_data_ref::<Regions>().is_none() {
        lua.set_app_data(Regions::default());
    }
    lua.app_data_mut::<Regions>()
        .ok_or_else(|| mlua::Error::runtime("terrain regions are borrowed"))
}

fn array(v: rbx_dom::Vector3Data) -> [f64; 3] {
    [v.x, v.y, v.z].map(f64::from)
}

/// A material argument at position `n` (`self` not counted), worded as
/// Studio 0.751 refuses a nil one (TerrainEdit `err_nil_mat`).
fn material_arg(value: Value, n: usize) -> Result<String> {
    match value {
        Value::UserData(u) => material(&u),
        Value::Nil => Err(mlua::Error::runtime(format!("Argument {n} missing or nil"))),
        _ => Err(mlua::Error::runtime("Material expected")),
    }
}

fn material(value: &AnyUserData) -> Result<String> {
    let item = value.borrow::<LuaEnumItem>()?;
    if item.enum_name() != "Material" {
        return Err(mlua::Error::runtime("Material expected"));
    }
    Ok(item.item_name().to_owned())
}

/// The cells a region covers, from `min` (inclusive) to `max`
/// (exclusive). Studio 0.751 refuses no unaligned region: each corner is
/// divided by 4 and truncated toward zero, so (1, 0, 0)-(5, 4, 4) is cell 0
/// and (-3, 0, 0)-(1, 4, 4) no cell at all; an inverted one is "too large"
/// (TerrainEdit `read_unaligned_*`, `fillregion_unaligned_*`).
fn cells(region: &LuaRegion3, resolution: &Value) -> Result<([i32; 3], [i32; 3])> {
    let resolution = match resolution {
        Value::Number(n) => *n,
        Value::Integer(n) => *n as f64,
        // A string is not taken for a number here (TerrainEdit
        // `read_res_string`).
        _ => return Err(mlua::Error::runtime("Argument 2 missing or nil")),
    };
    if resolution != CELL {
        return Err(mlua::Error::runtime("Resolution has to be 4"));
    }
    let (min, max) = region.bounds();
    let (min, max) = (
        array(min).map(|v| (v / CELL) as i32),
        array(max).map(|v| (v / CELL) as i32),
    );
    if (0..3).any(|a| max[a] < min[a]) {
        return Err(mlua::Error::runtime(TOO_LARGE));
    }
    Ok((min, max))
}

const TOO_LARGE: &str = "Region is too large";

/// The most cells one read or write of voxel arrays may cover (Terrain's
/// API reference; TerrainEdit `limit_*`: 128 x 128 x 256 reads, one more
/// layer does not). Fills and `ReplaceMaterial` have no such limit.
const MAX_VOXELS: i64 = 4_194_304;

/// [`cells`] for the methods that take or give voxel arrays.
fn array_cells(region: &LuaRegion3, resolution: &Value) -> Result<([i32; 3], [i32; 3])> {
    let (min, max) = cells(region, resolution)?;
    let count: i64 = (0..3).map(|a| i64::from(max[a] - min[a])).product();
    if count > MAX_VOXELS {
        return Err(mlua::Error::runtime(TOO_LARGE));
    }
    Ok((min, max))
}

fn vector(lua: &Lua, v: [f64; 3]) -> Result<Value> {
    LuaVector3::new(v[0] as f32, v[1] as f32, v[2] as f32).into_lua(lua)
}

/// Whether cell `c` holds anything.
fn occupied(lua: &Lua, run: &Run, c: [i32; 3]) -> Result<bool> {
    let max = c.map(|v| v + 1);
    Ok(match run(lua, TerrainOp::Read { min: c, max })? {
        TerrainReply::Voxels { materials, .. } => materials.first().is_some_and(|m| *m != "Air"),
        _ => false,
    })
}

/// The cell holding `p`. On a cell boundary that is the upper one, unless
/// `prefer` names what to look for (`true` solid, `false` empty) and only
/// the lower one is that (TerrainFill `world_cell_*`).
fn cell_of(lua: &Lua, run: &Run, p: [f64; 3], prefer: Option<bool>) -> Result<[f64; 3]> {
    let mut cell = p.map(|v| (v / CELL).floor() as i32);
    if let Some(want) = prefer {
        for axis in 0..3 {
            if (p[axis] / CELL).fract() != 0.0 {
                continue;
            }
            let mut lower = cell;
            lower[axis] -= 1;
            if occupied(lua, run, lower)? == want && occupied(lua, run, cell)? != want {
                cell = lower;
            }
        }
    }
    Ok(cell.map(f64::from))
}

/// A running server's `Terrain` member `key`.
pub(super) fn member(
    lua: &Lua,
    ctx: &Ctx,
    physics: &Rc<dyn Physics>,
    key: &str,
) -> Result<Option<Value>> {
    let physics = physics.clone();
    let run: Run = Rc::new(move |_, op| physics.terrain(op).map_err(mlua::Error::runtime));
    methods(lua, ctx, run, key)
}

/// Edit's `Terrain` member `key`: the command bar's and plugins'.
pub(crate) fn edit_member(lua: &Lua, ctx: &Ctx, key: &str) -> Result<Option<Value>> {
    let place = ctx.clone();
    let run: Run = Rc::new(move |lua, op| edit::run(lua, &place, op));
    methods(lua, ctx, run, key)
}

fn methods(lua: &Lua, ctx: &Ctx, run: Run, key: &str) -> Result<Option<Value>> {
    let ctx = ctx.clone();
    if key == "MaxExtents" {
        return LuaRegion3int16 {
            min: [-MAX_CELLS; 3],
            max: [MAX_CELLS; 3],
        }
        .into_lua(lua)
        .map(Some);
    }
    let function = match key {
        "FillBlock" => lua.create_function(
            move |lua, (_, cframe, size, m): (Value, LuaCFrame, LuaVector3, Value)| {
                run(
                    lua,
                    TerrainOp::FillBlock {
                        cframe: cframe.0,
                        size: array(size.0),
                        material: material_arg(m, 3)?,
                    },
                )
                .map(drop)
            },
        )?,
        "FillBall" => lua.create_function(
            move |lua, (_, center, radius, m): (Value, LuaVector3, f64, Value)| {
                run(
                    lua,
                    TerrainOp::FillBall {
                        center: array(center.0),
                        radius,
                        material: material_arg(m, 3)?,
                    },
                )
                .map(drop)
            },
        )?,
        "FillCylinder" => lua.create_function(
            move |lua, (_, cframe, height, radius, m): (Value, LuaCFrame, f64, f64, Value)| {
                run(
                    lua,
                    TerrainOp::FillCylinder {
                        cframe: cframe.0,
                        height,
                        radius,
                        material: material_arg(m, 4)?,
                    },
                )
                .map(drop)
            },
        )?,
        "FillWedge" => lua.create_function(
            move |lua, (_, cframe, size, m): (Value, LuaCFrame, LuaVector3, Value)| {
                run(
                    lua,
                    TerrainOp::FillWedge {
                        cframe: cframe.0,
                        size: array(size.0),
                        material: material_arg(m, 3)?,
                    },
                )
                .map(drop)
            },
        )?,
        "FillRegion" => lua.create_function(
            move |lua, (_, region, resolution, m): (Value, LuaRegion3, Value, Value)| {
                let (min, max) = cells(&region, &resolution)?;
                run(
                    lua,
                    TerrainOp::FillRegion {
                        min,
                        max,
                        material: material_arg(m, 3)?,
                    },
                )
                .map(drop)
            },
        )?,
        "ReplaceMaterial" => {
            lua.create_function(
                move |lua,
                      (_, region, resolution, from, to): (
                    Value,
                    LuaRegion3,
                    Value,
                    Value,
                    Value,
                )| {
                    let (min, max) = cells(&region, &resolution)?;
                    run(
                        lua,
                        TerrainOp::ReplaceMaterial {
                            min,
                            max,
                            from: material_arg(from, 3)?,
                            to: material_arg(to, 4)?,
                        },
                    )
                    .map(drop)
                },
            )?
        }
        "ReadVoxels" => lua.create_function(
            move |lua, (_, region, resolution): (Value, LuaRegion3, Value)| {
                let (min, max) = array_cells(&region, &resolution)?;
                match run(lua, TerrainOp::Read { min, max })? {
                    TerrainReply::Voxels {
                        size,
                        materials,
                        occupancies,
                    } => voxel_tables(lua, &ctx, size, &materials, &occupancies),
                    _ => Err(mlua::Error::runtime("ReadVoxels failed")),
                }
            },
        )?,
        "WriteVoxels" => lua.create_function(
            move |lua,
                  (_, region, resolution, materials, occupancies): (
                Value,
                LuaRegion3,
                Value,
                Table,
                Table,
            )| {
                let (min, max) = array_cells(&region, &resolution)?;
                let size = [0, 1, 2].map(|i| (max[i] - min[i]) as usize);
                let materials = write_array(
                    lua,
                    &materials,
                    "materials",
                    size,
                    "Enum.Material",
                    material_name,
                )?;
                let occupancies =
                    write_array(lua, &occupancies, "occupancy", size, "number", number)?;
                run(
                    lua,
                    TerrainOp::Write {
                        min,
                        size,
                        materials,
                        occupancies,
                    },
                )
                .map(drop)
            },
        )?,
        "Clear" => {
            lua.create_function(move |lua, _: Value| run(lua, TerrainOp::Clear).map(drop))?
        }
        "CountCells" => {
            lua.create_function(move |lua, _: Value| match run(lua, TerrainOp::Count)? {
                TerrainReply::Count(n) => Ok(n),
                _ => Err(mlua::Error::runtime("CountCells failed")),
            })?
        }
        "ReadVoxelChannels" => lua.create_function(
            move |lua, (_, region, resolution, wanted): (Value, LuaRegion3, Value, Table)| {
                let wanted: Vec<String> = wanted.sequence_values().collect::<Result<_>>()?;
                if let Some(bad) = wanted.iter().find(|w| !CHANNELS.contains(&w.as_str())) {
                    return Err(mlua::Error::runtime(format!("Unknown channel id '{bad}'")));
                }
                let (min, max) = array_cells(&region, &resolution)?;
                let TerrainReply::Channels {
                    size,
                    materials,
                    solid,
                    liquid,
                } = run(lua, TerrainOp::ReadChannels { min, max })?
                else {
                    return Err(mlua::Error::runtime("ReadVoxelChannels failed"));
                };
                let out = lua.create_table()?;
                for name in wanted {
                    let table = match name.as_str() {
                        "SolidMaterial" => {
                            let names: Vec<_> = materials.iter().map(|m| m.name()).collect();
                            let items = tables::Items::of(lua, &ctx, &names)?;
                            grid_table(lua, size, |i| Ok(items.get(names[i])))?
                        }
                        "SolidMaterialIndex" => {
                            let slot = |i: usize| f64::from(materials[i].slot());
                            grid_table(lua, size, |i| Ok(Value::Number(slot(i))))?
                        }
                        "SolidOccupancy" => grid_table(lua, size, |i| Ok(Value::Number(solid[i])))?,
                        _ => grid_table(lua, size, |i| Ok(Value::Number(liquid[i])))?,
                    };
                    out.raw_set(name, table)?;
                }
                out.raw_set("Size", vector(lua, size.map(|n| n as f64))?)?;
                Ok(out)
            },
        )?,
        "WriteVoxelChannels" => lua.create_function(
            move |lua, (_, region, resolution, channels): (Value, LuaRegion3, Value, Table)| {
                let (min, max) = array_cells(&region, &resolution)?;
                let size = [0, 1, 2].map(|i| (max[i] - min[i]) as usize);
                let mut materials = None;
                let both = ["SolidMaterial", "SolidMaterialIndex"];
                if both.map(|n| channels.contains_key(n).unwrap_or(false)) == [true; 2] {
                    return Err(mlua::Error::runtime(
                        "Cannot specify both SolidMaterial and SolidMaterialIndex in the same write",
                    ));
                }
                let mut solid = None;
                let mut liquid = None;
                for pair in channels.pairs::<String, Table>() {
                    let (name, table) = pair?;
                    match name.as_str() {
                        "SolidMaterial" => {
                            let named =
                                channel_array(lua, &table, size, "Enum.Material", material_name)?;
                            materials = Some(ChannelMaterials::Named(named));
                        }
                        "SolidMaterialIndex" => {
                            let list = channel_array(lua, &table, size, "number", number)?;
                            let slots = list.into_iter().map(slot_material).collect::<Result<_>>()?;
                            materials = Some(ChannelMaterials::Slots(slots));
                        }
                        "SolidOccupancy" => {
                            solid = Some(channel_array(lua, &table, size, "number", number)?);
                        }
                        "LiquidOccupancy" => {
                            liquid = Some(channel_array(lua, &table, size, "number", number)?);
                        }
                        _ => {
                            return Err(mlua::Error::runtime(format!(
                                "Unknown channel id '{name}'"
                            )))
                        }
                    }
                }
                run(
                    lua,
                    TerrainOp::WriteChannels {
                        min,
                        size,
                        materials,
                        solid,
                        liquid,
                    },
                )
                .map(drop)
            },
        )?,
        "CopyRegion" => lua.create_function(move |lua, (_, region): (Value, AnyUserData)| {
            let region = *region.borrow::<LuaRegion3int16>()?;
            let min = region.min.map(i32::from);
            let max = region.max.map(|v| i32::from(v) + 1);
            if (0..3).any(|a| max[a] <= min[a]) {
                return Err(mlua::Error::runtime(
                    "The region can not be empty or inverted.",
                ));
            }
            let TerrainReply::Cells { size, cells } = run(lua, TerrainOp::Copy { min, max })?
            else {
                return Err(mlua::Error::runtime("CopyRegion failed"));
            };
            let referent = ctx
                .dom_mut()
                .new_instance("TerrainRegion", "TerrainRegion", None);
            ctx.dom_mut().unparent(referent);
            let dims = size.map(|n| n as f32);
            let _ = ctx.dom_mut().set_property(
                referent,
                "SizeInCells",
                rbx_dom::Variant::Vector3(rbx_dom::Vector3Data {
                    x: dims[0],
                    y: dims[1],
                    z: dims[2],
                }),
            );
            let _ = ctx
                .dom_mut()
                .set_property(referent, "IsSmooth", rbx_dom::Variant::Bool(true));
            regions(lua)?.0.insert(referent, Copied { size, cells });
            crate::instance::LuaInstance::new(referent, ctx.clone()).into_lua(lua)
        })?,
        "PasteRegion" => lua.create_function(
            move |lua, (_, region, corner, empty): (Value, Value, AnyUserData, bool)| {
                let not_region = || mlua::Error::runtime("region has to be a TerrainRegion");
                let Value::UserData(region) = region else {
                    return Err(not_region());
                };
                let referent = region
                    .borrow::<crate::instance::LuaInstance>()
                    .map_err(|_| not_region())?
                    .referent();
                let corner = corner.borrow::<LuaVector3int16>()?.0;
                let Some(Copied { size, cells }) = regions(lua)?.0.get(&referent).cloned() else {
                    return Ok(());
                };
                run(
                    lua,
                    TerrainOp::Paste {
                        min: corner.map(i32::from),
                        size,
                        cells,
                        empty,
                    },
                )
                .map(drop)
            },
        )?,
        "GetMaterialSlot" | "SetMaterialSlot" | "ResetMaterialSlot" => {
            slots::method(lua, ctx, run, key)?
        }
        "GetMaterialColor" => lua.create_function(move |lua, (_, m): (Value, AnyUserData)| {
            match run(lua, TerrainOp::GetColor(material(&m)?))? {
                TerrainReply::Color([r, g, b]) => Ok(LuaColor3::new(r, g, b)),
                _ => Err(mlua::Error::runtime("GetMaterialColor failed")),
            }
        })?,
        "SetMaterialColor" => {
            lua.create_function(move |lua, (_, m, color): (Value, AnyUserData, LuaColor3)| {
                let c = color.0;
                run(lua, TerrainOp::SetColor(material(&m)?, [c.r, c.g, c.b])).map(drop)
            })?
        }
        // Both take whole cells, rounding half away from zero
        // (TerrainEdit `cellcenter_frac`: 0.5, -1.5, 2 is 6, -6, 10).
        "CellCenterToWorld" => {
            lua.create_function(|lua, (_, x, y, z): (Value, f64, f64, f64)| {
                vector(lua, [x, y, z].map(|c| c.round() * CELL + CELL / 2.0))
            })?
        }
        "CellCornerToWorld" => {
            lua.create_function(|lua, (_, x, y, z): (Value, f64, f64, f64)| {
                vector(lua, [x, y, z].map(|c| c.round() * CELL))
            })?
        }
        // Studio 0.751 has it, for its own scripts only: the Command Bar
        // and plugins are refused (TerrainEdit `rmit_cap`).
        "ReplaceMaterialInTransform" => lua.create_function(|_, _: mlua::MultiValue| {
            Err::<(), _>(mlua::Error::runtime(
                "The current thread cannot call 'ReplaceMaterialInTransform' \
                     (lacking capability RobloxScript)",
            ))
        })?,
        "WorldToCell" | "WorldToCellPreferSolid" | "WorldToCellPreferEmpty" => {
            let prefer = match key {
                "WorldToCellPreferSolid" => Some(true),
                "WorldToCellPreferEmpty" => Some(false),
                _ => None,
            };
            lua.create_function(move |lua, (_, p): (Value, LuaVector3)| {
                vector(lua, cell_of(lua, &run, array(p.0), prefer)?)
            })?
        }
        _ => return Ok(None),
    };
    Ok(Some(Value::Function(function)))
}
