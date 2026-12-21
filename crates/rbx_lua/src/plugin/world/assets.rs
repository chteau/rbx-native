//! `InsertService:LoadAsset` and `game:GetObjects` in Edit, the Command
//! Bar's and a plugin's: the asset comes down through the editor's own
//! model download (see [`set_model_loader`]), the one its Toolbox inserts
//! with, and lands parented to nil, as on Roblox. The download blocks the
//! call, as an editable's does in Edit (see `editable::assets`).

use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use mlua::{IntoLua, Lua, Result, Value};
use rbx_assets::AssetRef;
use rbx_dom::{Ref, WeakDom};

use crate::ctx::Ctx;
use crate::instance::LuaInstance;

/// Downloads asset `id` as the instances it holds, or says why it can't.
pub type ModelLoader = Arc<dyn Fn(u64) -> std::result::Result<WeakDom, String> + Send + Sync>;

static MODELS: OnceLock<ModelLoader> = OnceLock::new();

/// Sets where Edit's `LoadAsset` and `GetObjects` download models from.
pub fn set_model_loader(loader: ModelLoader) {
    let _ = MODELS.set(loader);
}

/// Builds a character model (the DOM's one root) dressed as the
/// `HumanoidDescription` that is the given DOM's one root.
pub type AvatarBuilder =
    Arc<dyn Fn(&WeakDom) -> std::result::Result<WeakDom, String> + Send + Sync>;

static AVATARS: OnceLock<AvatarBuilder> = OnceLock::new();

/// Sets how Edit's `Players:CreateHumanoidModelFromDescription` builds.
pub fn set_avatar_builder(builder: AvatarBuilder) {
    let _ = AVATARS.set(builder);
}

/// `Players:CreateHumanoidModelFromDescription` in Edit: the editor's
/// avatar builder dresses a model, parented to nil, with a copy of the
/// description under its `Humanoid`, as Studio's command bar gets.
fn build_avatar(ctx: &Ctx, description: &Value) -> Result<Ref> {
    let description = crate::instance::instance_arg(description)?
        .filter(|&d| {
            ctx.dom()
                .get(d)
                .is_some_and(|i| i.class() == "HumanoidDescription")
        })
        .ok_or_else(|| mlua::Error::runtime("Argument 1 missing or nil"))?;
    let builder = AVATARS.get().ok_or_else(|| {
        mlua::Error::runtime(
            "CreateHumanoidModelFromDescription failed: avatars can't be built here",
        )
    })?;
    let mut alone = WeakDom::new();
    crate::plugin::loader::copy_tree(&ctx.dom(), description, &mut alone, None);
    let built = builder(&alone).map_err(mlua::Error::runtime)?;
    let model = *built
        .root_refs()
        .first()
        .ok_or_else(|| mlua::Error::runtime("no character was built"))?;
    let mut dom = ctx.dom_mut();
    let model = crate::plugin::loader::copy_tree(&built, model, &mut dom, None);
    dom.unparent(model);
    let child = |dom: &WeakDom, of: Ref, class: &str| {
        dom.get(of)?
            .children()
            .iter()
            .copied()
            .find(|&c| dom.get(c).is_some_and(|i| i.class() == class))
    };
    if let Some(humanoid) = child(&dom, model, "Humanoid") {
        if let Some(old) = child(&dom, humanoid, "HumanoidDescription") {
            dom.remove(old);
        }
        let root = *alone.root_refs().first().expect("copied above");
        crate::plugin::loader::copy_tree(&alone, root, &mut dom, Some(humanoid));
    }
    Ok(model)
}

/// The download is off the script's time budget: Roblox's call yields
/// while it waits, and a yield doesn't count toward the timeout, so a run
/// that loads many assets in a row isn't killed for the network's time.
fn download(lua: &Lua, method: &str, id: u64) -> Result<WeakDom> {
    let fail = |why: &str| mlua::Error::runtime(format!("{method} failed because {why}"));
    let loader = MODELS
        .get()
        .ok_or_else(|| fail("assets can't be downloaded here"))?;
    let started = Instant::now();
    let model = loader(id);
    let waited = started.elapsed();
    crate::engine::scheduler::Deadline::extend(lua, waited);
    if let Some(env) = lua.app_data_ref::<Rc<crate::plugin::env::Env>>() {
        if let Ok(mut shared) = env.shared.try_borrow_mut() {
            if let Some(deadline) = &mut shared.deadline {
                *deadline += waited;
            }
        }
    }
    model.map_err(|why| fail(&why))
}

/// The id an asset URL names: `rbxassetid://`, a roblox.com `asset/?id=`
/// URL, or bare digits.
fn asset_id(url: &str) -> Option<u64> {
    match AssetRef::parse(url) {
        Ok(AssetRef::Id(id)) => Some(id),
        _ => url.trim().parse().ok(),
    }
}

/// Copies `model`'s roots into the place's DOM parented to nil, under a
/// fresh `Model` when `wrap` says so; the new tops.
fn graft(ctx: &Ctx, model: &WeakDom, wrap: bool) -> Vec<Ref> {
    let mut dom = ctx.dom_mut();
    let holder = wrap.then(|| {
        let holder = dom.new_instance("Model", "Model", None);
        dom.unparent(holder);
        holder
    });
    let copied: Vec<Ref> = model
        .root_refs()
        .iter()
        .map(|&child| crate::plugin::loader::copy_tree(model, child, &mut dom, holder))
        .collect();
    match holder {
        Some(holder) => vec![holder],
        None => {
            for &top in &copied {
                dom.unparent(top);
            }
            copied
        }
    }
}

/// `InsertService:LoadAsset` and Edit's avatar building, or `None` for any
/// other member.
pub(crate) fn member(lua: &Lua, ctx: &Ctx, class: &str, key: &str) -> Result<Option<Value>> {
    let ctx = ctx.clone();
    let f = match (class, key) {
        ("InsertService", "LoadAsset") => {
            lua.create_function(move |lua, (_, id): (Value, i64)| {
                let model = download(lua, "InsertService:LoadAsset()", id.max(0) as u64)?;
                let holder = graft(&ctx, &model, true)[0];
                LuaInstance::new(holder, ctx.clone()).into_lua(lua)
            })?
        }
        (
            "Players",
            "CreateHumanoidModelFromDescription" | "CreateHumanoidModelFromDescriptionAsync",
        ) => lua.create_function(move |lua, (_, description): (Value, Value)| {
            let model = build_avatar(&ctx, &description)?;
            LuaInstance::new(model, ctx.clone()).into_lua(lua)
        })?,
        ("DataModel", "GetObjects") => {
            lua.create_function(move |lua, (_, url): (Value, String)| {
                let id = asset_id(&url).ok_or_else(|| {
                    mlua::Error::runtime(format!("GetObjects: \"{url}\" is not an asset URL"))
                })?;
                let model = download(lua, "DataModel:GetObjects()", id)?;
                let list = lua.create_table()?;
                for top in graft(&ctx, &model, false) {
                    list.push(LuaInstance::new(top, ctx.clone()))?;
                }
                Ok(list)
            })?
        }
        _ => return Ok(None),
    };
    Ok(Some(Value::Function(f)))
}

/// `game:GetObjects`, or `None` for any other member of `game`.
pub(crate) fn game_member(lua: &Lua, key: &str) -> Result<Option<Value>> {
    let ctx = crate::engine::engine(lua).ctx.clone();
    member(lua, &ctx, "DataModel", key)
}

/// Asset 1 is a model holding one `Part` named `Crate` with a `Decal`,
/// asset 3 the same after a 50 ms download; any other id is missing, as
/// asset delivery answers.
#[cfg(test)]
pub(crate) fn mock_models() {
    set_model_loader(Arc::new(|id| {
        if id == 3 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        } else if id != 1 {
            return Err("HTTP 404 (Not Found)".to_owned());
        }
        let mut model = WeakDom::new();
        let part = model.new_instance("Part", "Crate", None);
        model.new_instance("Decal", "Face", Some(part));
        Ok(model)
    }));
}
