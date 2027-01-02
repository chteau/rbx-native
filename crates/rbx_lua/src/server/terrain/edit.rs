//! `Terrain`'s methods in Edit (the command bar, plugins, MCP's
//! `execute_luau`): the voxel edits a running server makes, on the place's
//! own `Workspace.Terrain`. An edit is written straight back as `SmoothGrid`
//! and `PhysicsGrid` (or `MaterialColors`) through the ordinary checked
//! property write, so the host files it under the run's or the plugin's undo
//! step, the viewport and the Terrain Editor see the new bytes, and a save
//! keeps them, as Studio does.

use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use mlua::{Function, Lua, Result, Table};
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_terrain::{physics_grid, smooth_grid, MaterialColors, Palette, VoxelGrid};

use super::{voxels, TerrainOp, TerrainReply};
use crate::ctx::Ctx;

/// The decoded voxels of a burst of calls, so a script filling a thousand
/// balls decodes the place once rather than a thousand times. Let go at
/// the next resumption point (`task.defer`), so a map stays decoded only
/// while a script is busy editing it.
struct Working {
    terrain: Ref,
    grid: VoxelGrid,
    smooth: smooth_grid::Encoder,
    physics: physics_grid::Encoder,
    /// A hash of the `SmoothGrid` bytes `grid` matches; anything else in
    /// the DOM (an undo, the Terrain Editor) means decoding again.
    bytes: u64,
}

#[derive(Clone, Default)]
struct Cache(Rc<RefCell<Option<Working>>>);

fn blob(value: Option<&Variant>) -> &[u8] {
    match value {
        Some(Variant::String(text)) => text.as_bytes(),
        Some(Variant::Unknown { raw, .. }) => raw,
        _ => &[],
    }
}

/// Bytes as the binary format's `BinaryString` (type 1), which keeps them
/// one in a `.rbxlx` save too.
fn binary(bytes: Vec<u8>) -> Variant {
    Variant::Unknown {
        type_id: 1,
        raw: bytes.into(),
    }
}

/// What `terrain`'s slots are, from `MaterialColors` and `Materials`.
pub fn read_palette(dom: &WeakDom, terrain: Ref) -> Palette {
    let properties = dom.get(terrain).map(|i| i.properties());
    let bytes = |name| blob(properties.and_then(|p| p.get(name)));
    let colors =
        MaterialColors::decode(bytes("MaterialColors")).unwrap_or_else(voxels::engine_colors);
    Palette::new(colors, bytes("Materials"))
}

/// The reverse: `Materials`, a shared string, only in a place that has a use
/// for it.
pub fn write_palette(
    dom: &mut WeakDom,
    terrain: Ref,
    palette: &Palette,
) -> std::result::Result<(), rbx_dom::DomError> {
    dom.set_property(terrain, "MaterialColors", binary(palette.colors().encode()))?;
    if let Some(bytes) = palette.encode() {
        let shared = Variant::Unknown {
            type_id: 0x1C,
            raw: bytes.into(),
        };
        dom.set_property(terrain, "Materials", shared)?;
    }
    Ok(())
}

fn hash(bytes: &[u8]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// The workspace's `Terrain`.
fn find(dom: &WeakDom) -> Option<Ref> {
    let workspace = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))?;
    dom.get(workspace)?
        .children()
        .iter()
        .copied()
        .find(|c| dom.get(*c).is_some_and(|i| i.class() == "Terrain"))
}

fn cache(lua: &Lua) -> Cache {
    if let Some(cache) = lua.app_data_ref::<Cache>() {
        return cache.clone();
    }
    let cache = Cache::default();
    lua.set_app_data(cache.clone());
    cache
}

/// Forgets the decoded voxels once the running script yields or ends.
fn release_later(lua: &Lua, cache: Cache) -> Result<()> {
    let Ok(task) = lua.globals().get::<Table>("task") else {
        return Ok(());
    };
    let defer: Function = task.get("defer")?;
    let release = lua.create_function(move |_, ()| {
        cache.0.borrow_mut().take();
        Ok(())
    })?;
    defer.call::<()>(release)
}

/// `terrain`'s voxels as the DOM holds them now.
fn working(lua: &Lua, ctx: &Ctx, cache: &Cache, terrain: Ref) -> Result<Working> {
    let dom = ctx.dom();
    let bytes = blob(
        dom.get(terrain)
            .and_then(|i| i.properties().get("SmoothGrid")),
    );
    let fingerprint = hash(bytes);
    let kept = cache.0.borrow_mut().take();
    if let Some(kept) = kept.filter(|w| w.terrain == terrain && w.bytes == fingerprint) {
        return Ok(kept);
    }
    // No bytes at all is a place that never had terrain.
    let grid = match bytes {
        [] => VoxelGrid::new(),
        bytes => smooth_grid::decode(bytes).map_err(|e| {
            mlua::Error::runtime(format!("Terrain's voxels could not be read: {e}"))
        })?,
    };
    drop(dom);
    release_later(lua, cache.clone())?;
    Ok(Working {
        terrain,
        grid,
        smooth: smooth_grid::Encoder::default(),
        physics: physics_grid::Encoder::default(),
        bytes: fingerprint,
    })
}

/// One `Terrain` method on the place in Edit.
pub(super) fn run(lua: &Lua, ctx: &Ctx, op: TerrainOp) -> Result<TerrainReply> {
    let terrain =
        find(&ctx.dom()).ok_or_else(|| mlua::Error::runtime("Workspace has no Terrain"))?;
    let mut palette = {
        let dom = ctx.dom();
        read_palette(&dom, terrain)
    };
    if op.is_palette() {
        let (reply, changed) =
            voxels::apply(&mut VoxelGrid::new(), &mut palette, op).map_err(mlua::Error::runtime)?;
        if changed {
            ctx.check_write(terrain)?;
            let written = write_palette(&mut ctx.dom_mut(), terrain, &palette);
            written.map_err(|e| mlua::Error::runtime(e.to_string()))?;
            crate::hooks::wrote(lua)?;
        }
        return Ok(reply);
    }
    let cache = cache(lua);
    let mut working = working(lua, ctx, &cache, terrain)?;
    let applied = voxels::apply(&mut working.grid, &mut palette, op);
    let changed = match &applied {
        Ok((_, changed)) => *changed,
        Err(_) => false,
    };
    if changed {
        // Refused, the edited grid is dropped: the next call decodes again.
        ctx.check_write(terrain)?;
        let smooth = working.smooth.encode(&working.grid);
        let physics = working.physics.encode(&working.grid);
        working.grid.take_dirty();
        working.bytes = hash(&smooth);
        {
            let mut dom = ctx.dom_mut();
            let written = dom
                .set_property(terrain, "SmoothGrid", binary(smooth))
                .and_then(|_| dom.set_property(terrain, "PhysicsGrid", binary(physics)));
            written.map_err(|e| mlua::Error::runtime(e.to_string()))?;
        }
    }
    *cache.0.borrow_mut() = Some(working);
    if changed {
        crate::hooks::wrote(lua)?;
    }
    applied
        .map(|(reply, _)| reply)
        .map_err(mlua::Error::runtime)
}

#[cfg(test)]
mod tests;
