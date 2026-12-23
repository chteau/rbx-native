//! The `AssetService` calls that load an asset by id or thumbnail, in a
//! running game: the permission lookup, the download and the reading
//! happen on a thread of their own while the script waits, so a map that
//! streams its meshes in never holds the simulation up. An editable's copy
//! is made at once, as is everything in Edit, whose command bar can't wait.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use mlua::{Function, Lua, Result, Table, Value};
use rbx_assets::AssetRef;

use super::assets::{decode, download, not_a_model, Failure, Reach};
use super::mesh::MeshData;
use super::{target, Env, Target};
use crate::server::Background;
use crate::tape::Tape;

/// An asset as a thread left it for the script that asked: `Ok(None)` when
/// it came down but isn't what was asked for.
pub(super) enum Prepared {
    Mesh(std::result::Result<Option<Box<MeshData>>, Failure>),
    Image(std::result::Result<Option<(u32, u32, Vec<u8>)>, Failure>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Call {
    Image,
    Mesh,
    MeshPart,
}

/// Gets `uri` ready for `call`. `CreateMeshPartAsync` may use any mesh, an
/// editable only what the place has permission for.
pub(super) fn prepare(reach: &Reach, call: Call, uri: &str, tape: Option<&Tape>) -> Prepared {
    let check = call != Call::MeshPart;
    let bytes = match tape {
        Some(tape) => tape
            .asset(tape_key(uri, check), || {
                download(reach, uri, check).map_err(|f| f.code().to_owned())
            })
            .map_err(|code| Failure::of_code(&code)),
        None => download(reach, uri, check),
    };
    let bytes = match check {
        true => bytes.and_then(not_a_model),
        false => bytes,
    };
    match call {
        Call::Image => Prepared::Image(bytes.map(decode)),
        Call::Mesh | Call::MeshPart => {
            Prepared::Mesh(bytes.map(|bytes| super::mesh::load::from_file(&bytes).map(Box::new)))
        }
    }
}

/// Where a recording keeps `uri`'s bytes: apart from `LoadAsset`'s, which
/// may be refused the same asset, and by whether permission was asked for.
fn tape_key(uri: &str, check: bool) -> u64 {
    let base = match AssetRef::parse(uri) {
        Ok(AssetRef::Id(id)) => (1 << 61) | id,
        _ => {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            uri.hash(&mut hasher);
            (1 << 60) | (hasher.finish() >> 4)
        }
    };
    base | u64::from(check) << 62
}

type Shelf = Arc<Mutex<HashMap<u64, Prepared>>>;

/// `finish(this, content, options, prepared)` as a script calls it: with a
/// URI, once the asset is ready.
pub(super) fn yielding(
    lua: &Lua,
    env: &Rc<Env>,
    background: Option<&Background>,
    call: Call,
    finish: impl Fn(&Lua, Value, Option<Table>, Option<Prepared>) -> Result<Value> + 'static,
) -> Result<Function> {
    let Some(background) = background.filter(|_| env.assets.is_some()) else {
        return lua.create_function(
            move |lua, (_this, content, options): (Value, Value, Option<Table>)| {
                finish(lua, content, options, None)
            },
        );
    };
    let shelf = Shelf::default();
    // What fails on its arguments fails at once, before any download.
    let waits = lua.create_function(move |_, (content, options): (Value, Option<Table>)| {
        match target(&content) {
            Ok(Target::Uri(uri)) => Ok((call.accepts(&options)).then_some(uri)),
            _ => Ok(None),
        }
    })?;
    let start = {
        let (shelf, reach, background) = (shelf.clone(), env.reach(), background.clone());
        lua.create_function(move |lua, (uri, options): (String, Option<Table>)| {
            let (shelf, reach) = (shelf.clone(), reach.clone());
            let tape = crate::tape::of(lua);
            let fidelity = super::parts::fidelity_name(&options);
            Ok(background.again(lua, move || {
                let ready = prepare(&reach, call, &uri, tape.as_ref());
                if let (Call::MeshPart, Prepared::Mesh(Ok(Some(data)))) = (call, &ready) {
                    super::parts::warm(&reach, data, &fidelity);
                }
                let mut shelf = shelf.lock().unwrap_or_else(|e| e.into_inner());
                let token = shelf.keys().max().map_or(1, |k| k + 1);
                shelf.insert(token, ready);
                Ok(serde_json::json!(token))
            }))
        })?
    };
    let start = crate::engine::scheduler::yielding(lua, start)?;
    let finish = lua.create_function(
        move |lua, (content, options, token): (Value, Option<Table>, Option<u64>)| {
            let ready = token.and_then(|token| {
                let mut shelf = shelf.lock().unwrap_or_else(|e| e.into_inner());
                shelf.remove(&token)
            });
            finish(lua, content, options, ready)
        },
    )?;
    lua.load(
        r#"local waits, start, finish = ...
        return function(_, content, options)
            local uri = waits(content, options)
            local token
            if uri then
                local ok, made = start(uri, options)
                token = if ok then made else nil
            end
            return finish(content, options, token)
        end"#,
    )
    .set_name("=services")
    .call((waits, start, finish))
}

impl Call {
    fn accepts(self, options: &Option<Table>) -> bool {
        match self {
            Call::Image => true,
            Call::Mesh => super::fixed_option(options).is_ok(),
            Call::MeshPart => super::parts::options(options).is_ok(),
        }
    }
}
