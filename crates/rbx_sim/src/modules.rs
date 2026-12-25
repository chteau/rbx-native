//! `require(assetId)`: the asset is a model, and the `ModuleScript` named
//! `MainModule` in it is what's required, copied into the game with no
//! parent, as a live server loads it (the require page on the creator
//! docs). A require yields while the asset loads, on a thread of its own:
//! `require.rs` in `rbx_lua` asks again every frame until it's here.

use rbx_dom::{Ref, WeakDom};
use rbx_lua::server::{Arg, CallReply};

use crate::physics::Shared;

/// The engine call `require` makes for an asset id, nil while it loads.
pub(crate) const CLASS: &str = "require";
pub(crate) const METHOD: &str = "LoadModule";

pub(crate) fn load(
    shared: &mut Shared,
    dom: &mut WeakDom,
    args: &[Arg],
) -> Result<CallReply, String> {
    let Some(Arg::Number(id)) = args.first() else {
        return Err("Attempted to call require with invalid argument(s).".into());
    };
    // Roblox's words for an id that loads nothing (the ScriptLimits golden).
    let shown = if id.fract() == 0.0 {
        format!("{}", *id as i64)
    } else {
        id.to_string()
    };
    let failed = {
        format!(
            "Downloading asset failed for asset id {shown}.  Is the asset id correct and is \
             the asset type \"Model\"?"
        )
    };
    if *id < 1.0 {
        return Err(failed);
    }
    let id = *id as u64;
    if let Some(&module) = shared.modules.get(&id) {
        if dom.get(module).is_some() {
            return Ok(CallReply::value(Arg::Instance(module)));
        }
    }
    let (frame, fetcher) = (shared.players.frame, shared.sounds.fetcher.clone());
    let found = shared
        .fetches
        .poll("fetch", frame, format!("module:{id}"), move || {
            let bytes = match crate::replay::cached(fetcher.as_ref(), id) {
                Some(bytes) => bytes,
                None => {
                    let fetcher = fetcher.ok_or("offline")?;
                    let bytes = fetcher.fetch_id(id).map_err(|e| e.to_string())?;
                    crate::replay::keep_asset(&*fetcher, id, &bytes);
                    bytes
                }
            };
            crate::load::parse_place(&bytes)
        });
    let model = match found {
        Ok(Some(model)) => model,
        Ok(None) => return Ok(CallReply::value(Arg::Nil)),
        Err(_) => return Err(failed),
    };
    let main = main_module(&model).ok_or(failed)?;
    let module = crate::players::graft(dom, &model, main, None);
    shared.modules.insert(id, module);
    Ok(CallReply::value(Arg::Instance(module)))
}

/// The first `ModuleScript` named `MainModule` in the model, top level
/// first.
fn main_module(model: &WeakDom) -> Option<Ref> {
    let mut queue: std::collections::VecDeque<Ref> = model.root_refs().iter().copied().collect();
    while let Some(at) = queue.pop_front() {
        let instance = model.get(at)?;
        if instance.class() == "ModuleScript" && instance.name() == "MainModule" {
            return Some(at);
        }
        queue.extend(instance.children().iter().copied());
    }
    None
}
