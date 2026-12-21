//! Editables made from content: another editable's copy, an opaque
//! snapshot's, or an asset's download. Opening an asset as an editable
//! takes permission, as on Roblox: the asset's creator has to be one the
//! place may use (the EditableAssets golden's `roblox_mesh`), while
//! `CreateMeshPartAsync` may use any mesh.

use std::path::PathBuf;

use mlua::{Lua, Result, Value};
use rbx_assets::AssetRef;
use rbx_dom::editable::lock;

use super::image::{self, LuaEditableImage};
use super::mesh::{self, MeshData};
use super::{target, Env, Target};
use crate::server::AssetOwners;

pub(super) fn error(message: impl Into<String>) -> mlua::Error {
    mlua::Error::runtime(message.into())
}

/// Who made asset `id`: one of the place's owners, or someone else (their
/// id). `None` when that can't be told: an unknown asset, which the
/// download reports itself. Studio can't load an asset with no network at
/// all, so offline an asset whose creator was never looked up (nothing kept
/// under the cache) fails as a download would.
fn maker(
    owners: &dyn AssetOwners,
    universe: u64,
    cache_dir: Option<PathBuf>,
    id: u64,
) -> std::result::Result<Option<Maker>, Failure> {
    let info = match crate::server::product_info(id as i64, "Asset", cache_dir) {
        Ok(info) => info,
        Err(why) if rbx_net::is_offline_message(&why) => return Err(Failure::Other),
        Err(_) => return Ok(None),
    };
    let creator = &info["Creator"];
    let Some(creator_id) = creator["CreatorTargetId"]
        .as_u64()
        .or_else(|| creator["Id"].as_u64())
    else {
        return Ok(None);
    };
    let owners = owners.owners(universe).map_err(|_| Failure::Other)?;
    let group = creator["CreatorType"].as_str() == Some("Group");
    let allowed = if group { &owners.groups } else { &owners.users };
    Ok(Some(if allowed.contains(&creator_id) {
        Maker::Owner
    } else if !group && creator_id == ROBLOX {
        Maker::Roblox
    } else {
        Maker::Other
    }))
}

enum Maker {
    Owner,
    Roblox,
    Other,
}

/// Roblox's own user id, whose models every place may load.
const ROBLOX: u64 = 1;

/// Whether the place may open asset `id` as an editable: its creator has
/// to be one of the env's owners.
fn permitted(env: &Env, id: u64) -> std::result::Result<(), Failure> {
    let Some(owners) = &env.owners else {
        return Ok(());
    };
    match maker(&**owners, env.universe, env.cache_dir.clone(), id)? {
        Some(Maker::Roblox | Maker::Other) => Err(Failure::Denied),
        Some(Maker::Owner) | None => Ok(()),
    }
}

/// Whether `LoadAsset` may load model `id`: made by one of the place's
/// owners or by Roblox, or in their inventory. Anyone else's fails in
/// Studio however public it is; what can't be looked up is left to the
/// download.
pub(crate) fn loadable(
    owners: &dyn AssetOwners,
    universe: u64,
    cache_dir: Option<PathBuf>,
    id: u64,
) -> bool {
    match maker(owners, universe, cache_dir, id) {
        Ok(Some(Maker::Other)) => owners.owns(id) != Some(false),
        _ => true,
    }
}

/// Why a download failed, as Roblox words it: `None` for a missing asset.
pub(super) enum Failure {
    Missing,
    Denied,
    Other,
}

/// `uri`'s bytes; `method` names the call for a permission error, `None`
/// skipping the check.
pub(super) fn download(env: &Env, uri: &str, check: bool) -> std::result::Result<Vec<u8>, Failure> {
    let source = env.assets().ok_or(Failure::Other)?;
    match AssetRef::parse(uri) {
        Ok(AssetRef::Id(id)) => {
            if check {
                permitted(env, id)?;
            }
            source.fetch(id).map_err(|e| {
                match e.contains("404") || e.to_lowercase().contains("not found") {
                    true => Failure::Missing,
                    false => Failure::Other,
                }
            })
        }
        Ok(AssetRef::Thumb(spec)) => source.fetch_thumb(&spec).map_err(|_| Failure::Other),
        _ => Err(Failure::Other),
    }
}

/// An id that names a model (a Model, a Decal) rather than an image or a
/// mesh: Roblox looks the asset up by the type it wants, so it says
/// `AssetNotFound` (recorded: `CreateEditableImageAsync` and
/// `CreateEditableMeshAsync` on id 1, a Model, both answer that).
fn not_a_model(bytes: Vec<u8>) -> std::result::Result<Vec<u8>, Failure> {
    match rbx_assets::sniff(&bytes) {
        rbx_assets::AssetKind::RobloxBinaryModel | rbx_assets::AssetKind::RobloxXmlModel => {
            Err(Failure::Missing)
        }
        _ => Ok(bytes),
    }
}

fn failure(method: &str, what: &str, uri: &str, failure: Failure) -> mlua::Error {
    match failure {
        Failure::Missing => error("AssetNotFound"),
        Failure::Denied => error(format!(
            "AssetService::{method} failed because no permission to load asset"
        )),
        Failure::Other => error(format!("Failed to load {what} {uri}")),
    }
}

/// The mesh `CreateEditableMeshAsync` copies or loads.
pub(super) fn mesh_data(env: &Env, content: &Value) -> Result<MeshData> {
    match target(content)? {
        Target::Object(object) => match super::as_mesh(&object) {
            Some(mesh) => mesh.read(|m| Ok(m.clone())),
            None => Err(error(
                "AssetService:CreateEditableMeshAsync: Object is expected to be an EditableMesh.",
            )),
        },
        Target::Opaque(referent) => snapshot_mesh(referent).ok_or_else(|| {
            error("AssetService:CreateEditableMeshAsync: Object is expected to be an EditableMesh.")
        }),
        Target::None => Err(error("Failed to load mesh ")),
        Target::Uri(uri) => {
            let bytes = download(env, &uri, true)
                .and_then(not_a_model)
                .map_err(|f| failure("CreateEditableMeshAsync", "mesh", &uri, f))?;
            mesh::load::from_file(&bytes).ok_or_else(|| error(format!("Failed to load mesh {uri}")))
        }
    }
}

/// An opaque snapshot's mesh.
pub(super) fn snapshot_mesh(referent: rbx_dom::Ref) -> Option<MeshData> {
    match rbx_dom::editable::get(referent)? {
        rbx_dom::editable::Editable::Mesh(source) => {
            let shared = source.into_any().downcast::<mesh::SharedMesh>().ok()?;
            let data = lock(&shared.0).clone();
            Some(data)
        }
        _ => None,
    }
}

fn decode(bytes: Vec<u8>) -> Option<(u32, u32, Vec<u8>)> {
    let kind = rbx_assets::sniff(&bytes);
    let decoded = rbx_assets::decode_image(&rbx_assets::Asset { bytes, kind }).ok()?;
    Some((decoded.width(), decoded.height(), decoded.into_raw()))
}

pub(super) fn image_async(
    lua: &Lua,
    env: &Env,
    content: &Value,
) -> Result<Option<LuaEditableImage>> {
    const WRONG: &str =
        "AssetService:CreateEditableImageAsync: Object is expected to be an EditableImage";
    let pixels = match target(content)? {
        Target::Object(object) => match object.borrow::<LuaEditableImage>() {
            Ok(image) => {
                let pixels = lock(&image.pixels);
                (pixels.width, pixels.height, pixels.rgba.clone())
            }
            Err(_) => return Err(error(WRONG)),
        },
        Target::Opaque(referent) => match rbx_dom::editable::get(referent) {
            Some(rbx_dom::editable::Editable::Image(pixels)) => {
                let pixels = lock(&pixels);
                (pixels.width, pixels.height, pixels.rgba.clone())
            }
            _ => return Err(error(WRONG)),
        },
        Target::None => return Err(error("Failed to load texture ")),
        Target::Uri(uri) => {
            let bytes = download(env, &uri, true)
                .and_then(not_a_model)
                .map_err(|f| failure("CreateEditableImageAsync", "texture", &uri, f))?;
            decode(bytes).ok_or_else(|| error(format!("Failed to load texture {uri}")))?
        }
    };
    image::from_rgba(lua, env, pixels)
}
