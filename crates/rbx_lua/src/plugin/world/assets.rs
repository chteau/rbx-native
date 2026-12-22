//! `InsertService:LoadAsset`, `game:GetObjects` and the avatars `Players`
//! builds in Edit, the Command Bar's and a plugin's. What they make lands
//! parented to nil, as on Roblox. `LoadAsset` downloads and refuses what a
//! run's does (see `editable::assets`); `GetObjects` goes through the model
//! download the editor's Toolbox inserts with (see [`set_model_loader`]).
//! The download blocks the call, as an editable's does in Edit.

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

/// Sets where Edit's `GetObjects` downloads models from.
pub fn set_model_loader(loader: ModelLoader) {
    let _ = MODELS.set(loader);
}

/// Reads a downloaded model file the way the editor loads one into a place.
pub type ModelReader = Arc<dyn Fn(&[u8]) -> std::result::Result<WeakDom, String> + Send + Sync>;

static READER: OnceLock<ModelReader> = OnceLock::new();

/// Sets how Edit's `LoadAsset` reads the model file it downloaded.
pub fn set_model_reader(reader: ModelReader) {
    let _ = READER.set(reader);
}

/// Where Edit's `Players` gets avatars from.
pub struct AvatarBuilder {
    /// The `HumanoidDescription` (the DOM's one root) of user `id`.
    pub describe: Box<dyn Fn(i64) -> std::result::Result<WeakDom, String> + Send + Sync>,
    /// Builds a character model (the DOM's one root) dressed as the
    /// `HumanoidDescription` that is the first DOM's one root, for the place
    /// that is the second; an R6 one if the last is true.
    pub build: Box<BuildAvatar>,
}

type BuildAvatar =
    dyn Fn(&WeakDom, &WeakDom, bool) -> std::result::Result<WeakDom, String> + Send + Sync;

static AVATARS: OnceLock<AvatarBuilder> = OnceLock::new();

/// Sets how Edit's `Players:CreateHumanoidModelFromDescription` and the
/// calls that look a user's avatar up build theirs.
pub fn set_avatar_builder(builder: AvatarBuilder) {
    let _ = AVATARS.set(builder);
}

fn avatars(method: &str) -> Result<&'static AvatarBuilder> {
    AVATARS.get().ok_or_else(|| {
        mlua::Error::runtime(format!("{method} failed: avatars can't be built here"))
    })
}

/// The description a script passed, copied into a DOM of its own.
fn description_arg(ctx: &Ctx, description: &Value) -> Result<WeakDom> {
    let description = crate::instance::instance_arg(description)?
        .filter(|&d| {
            ctx.dom()
                .get(d)
                .is_some_and(|i| i.class() == "HumanoidDescription")
        })
        .ok_or_else(|| mlua::Error::runtime("Argument 1 missing or nil"))?;
    let mut alone = WeakDom::new();
    crate::plugin::loader::copy_tree(&ctx.dom(), description, &mut alone, None);
    Ok(alone)
}

/// A user id as a run's `Players` takes it: a number, or a string of one.
fn user_id(value: &Value) -> Result<i64> {
    let number = match value {
        Value::Integer(id) => Some(*id as f64),
        Value::Number(id) => Some(*id),
        Value::String(text) => text.to_str().ok().and_then(|t| t.trim().parse().ok()),
        _ => None,
    };
    number.map(|id| id as i64).ok_or_else(|| {
        mlua::Error::runtime(format!(
            "Unable to cast {} to int64",
            crate::datatypes::typeof_name(value)
        ))
    })
}

/// The avatar of user `id` as a `HumanoidDescription` alone in a DOM.
fn describe(lua: &Lua, method: &str, id: &Value) -> Result<WeakDom> {
    let id = user_id(id)?;
    let avatars = avatars(method)?;
    off_budget(lua, || (avatars.describe)(id)).map_err(mlua::Error::runtime)
}

/// The one root of `from` copied into the place's DOM, parented to nil.
fn place_root(ctx: &Ctx, from: &WeakDom) -> Result<Ref> {
    let root = *from
        .root_refs()
        .first()
        .ok_or_else(|| mlua::Error::runtime("no character was built"))?;
    let mut dom = ctx.dom_mut();
    let copy = crate::plugin::loader::copy_tree(from, root, &mut dom, None);
    dom.unparent(copy);
    Ok(copy)
}

/// `Players:CreateHumanoidModelFromDescription` in Edit: the editor's
/// avatar builder dresses a model, parented to nil, with a copy of the
/// description (`alone`'s one root) under its `Humanoid`, as Studio's
/// command bar gets.
fn build_avatar(lua: &Lua, ctx: &Ctx, method: &str, alone: &WeakDom, r6: bool) -> Result<Ref> {
    let avatars = avatars(method)?;
    let built =
        off_budget(lua, || (avatars.build)(alone, &ctx.dom(), r6)).map_err(mlua::Error::runtime)?;
    let model = place_root(ctx, &built)?;
    let mut dom = ctx.dom_mut();
    let child = |dom: &WeakDom, of: Ref, class: &str| {
        dom.get(of)?
            .children()
            .iter()
            .copied()
            .find(|&c| dom.get(c).is_some_and(|i| i.class() == class))
    };
    if let (Some(humanoid), Some(&root)) =
        (child(&dom, model, "Humanoid"), alone.root_refs().first())
    {
        if let Some(old) = child(&dom, humanoid, "HumanoidDescription") {
            dom.remove(old);
        }
        crate::plugin::loader::copy_tree(alone, root, &mut dom, Some(humanoid));
    }
    Ok(model)
}

/// Runs `wait`, off the script's time budget: Roblox's calls yield while
/// they wait, and a yield doesn't count toward the timeout, so a run that
/// loads many assets in a row isn't killed for the network's time.
fn off_budget<T>(lua: &Lua, wait: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let got = wait();
    let waited = started.elapsed();
    crate::engine::scheduler::Deadline::extend(lua, waited);
    if let Some(env) = lua.app_data_ref::<Rc<crate::plugin::env::Env>>() {
        if let Ok(mut shared) = env.shared.try_borrow_mut() {
            if let Some(deadline) = &mut shared.deadline {
                *deadline += waited;
            }
        }
    }
    got
}

fn failed(method: &str, why: &str) -> mlua::Error {
    mlua::Error::runtime(format!("{method} failed because {why}"))
}

/// `GetObjects`' model, from the editor's own download.
fn download(lua: &Lua, method: &str, id: u64) -> Result<WeakDom> {
    let loader = MODELS
        .get()
        .ok_or_else(|| failed(method, "assets can't be downloaded here"))?;
    off_budget(lua, || loader(id)).map_err(|why| failed(method, &why))
}

/// `LoadAsset`'s model, under the same permission check and with the same
/// refusals as in a run (see `editable::assets`).
fn load(lua: &Lua, ctx: &Ctx, method: &str, id: i64) -> Result<WeakDom> {
    let env = crate::editable::Env::edit(lua, ctx)?;
    let bytes = off_budget(lua, || env.model(id)).map_err(|why| {
        if crate::editable::REFUSALS.contains(&why.as_str()) {
            return mlua::Error::runtime(why);
        }
        failed(method, &why)
    })?;
    let reader = READER
        .get()
        .ok_or_else(|| failed(method, "assets can't be read here"))?;
    reader(&bytes).map_err(|why| failed(method, &why))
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
                let model = load(lua, &ctx, "InsertService:LoadAsset()", id)?;
                let holder = graft(&ctx, &model, true)[0];
                LuaInstance::new(holder, ctx.clone()).into_lua(lua)
            })?
        }
        (
            "Players",
            "CreateHumanoidModelFromDescription" | "CreateHumanoidModelFromDescriptionAsync",
        ) => lua.create_function(move |lua, (_, description, rig): (Value, Value, Value)| {
            let r6 = match &rig {
                Value::UserData(rig) => rig
                    .borrow::<crate::lua_enum::LuaEnumItem>()
                    .is_ok_and(|rig| rig.enum_name() == "HumanoidRigType" && rig.value() == 0),
                _ => false,
            };
            let alone = description_arg(&ctx, &description)?;
            let method = "CreateHumanoidModelFromDescription";
            let model = build_avatar(lua, &ctx, method, &alone, r6)?;
            LuaInstance::new(model, ctx.clone()).into_lua(lua)
        })?,
        ("Players", "CreateHumanoidModelFromUserId" | "CreateHumanoidModelFromUserIdAsync") => lua
            .create_function(move |lua, (_, id): (Value, Value)| {
                let method = "CreateHumanoidModelFromUserId";
                let alone = describe(lua, method, &id)?;
                let model = build_avatar(lua, &ctx, method, &alone, false)?;
                LuaInstance::new(model, ctx.clone()).into_lua(lua)
            })?,
        (
            "Players",
            "GetHumanoidDescriptionFromUserId" | "GetHumanoidDescriptionFromUserIdAsync",
        ) => lua.create_function(move |lua, (_, id): (Value, Value)| {
            let alone = describe(lua, "GetHumanoidDescriptionFromUserId", &id)?;
            LuaInstance::new(place_root(&ctx, &alone)?, ctx.clone()).into_lua(lua)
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
/// asset 3 the same after a 50 ms download, asset 4 an image; any other id
/// is missing, as asset delivery answers.
#[cfg(test)]
pub(crate) fn mock_models() {
    #[derive(Debug)]
    struct Mock;

    impl crate::server::AssetSource for Mock {
        fn fetch(&self, id: u64) -> std::result::Result<Vec<u8>, String> {
            match id {
                4 => return Ok(b"\x89PNG\r\n\x1a\n".to_vec()),
                3 => std::thread::sleep(std::time::Duration::from_millis(50)),
                1 => {}
                _ => return Err("HTTP 404 (Not Found)".to_owned()),
            }
            let mut model = WeakDom::new();
            let part = model.new_instance("Part", "Crate", None);
            model.new_instance("Decal", "Face", Some(part));
            rbx_binary::serialize(&model).map_err(|e| e.to_string())
        }
    }

    use crate::server::AssetSource as _;
    let read = |bytes: &[u8]| rbx_binary::deserialize(bytes).map_err(|e| e.to_string());
    set_model_loader(Arc::new(move |id| read(&Mock.fetch(id)?)));
    set_model_reader(Arc::new(read));
    crate::set_asset_source(Arc::new(Mock));
}
