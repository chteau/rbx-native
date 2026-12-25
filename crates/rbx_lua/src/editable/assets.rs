//! Editables made from content: another editable's copy, an opaque
//! snapshot's, or an asset's download. Opening an asset as an editable
//! takes permission, as on Roblox: the asset's creator has to be one the
//! place may use (the EditableAssets golden's `roblox_mesh`), while
//! `CreateMeshPartAsync` may use any mesh.

use std::path::PathBuf;
use std::sync::Arc;

use mlua::{Lua, Result, Value};
use rbx_assets::AssetRef;
use rbx_dom::editable::lock;

use super::image::{self, LuaEditableImage};
use super::mesh::{self, MeshData};
use super::prepare::{prepare, Call, Prepared};
use super::{target, Env, Target};
use crate::server::{AssetOwners, AssetSource};

/// What fetching an asset takes, for a thread of its own.
#[derive(Clone)]
pub(super) struct Reach {
    pub(super) assets: Option<Arc<dyn AssetSource>>,
    owners: Option<Arc<dyn AssetOwners>>,
    universe: u64,
    cache_dir: Option<PathBuf>,
}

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
/// to be one of the place's owners.
fn permitted(reach: &Reach, id: u64) -> std::result::Result<(), Failure> {
    let Some(owners) = &reach.owners else {
        return Ok(());
    };
    match maker(&**owners, reach.universe, reach.cache_dir.clone(), id)? {
        Some(Maker::Roblox | Maker::Other) => Err(Failure::Denied),
        Some(Maker::Owner) | None => Ok(()),
    }
}

/// Whether `LoadAsset` may load model `id`: made by one of the place's
/// owners or by Roblox, or in their inventory. Anyone else's fails in
/// Studio however public it is; what can't be looked up is left to the
/// download.
fn loadable(owners: &dyn AssetOwners, universe: u64, cache_dir: Option<PathBuf>, id: u64) -> bool {
    match maker(owners, universe, cache_dir, id) {
        Ok(Some(Maker::Other)) => owners.owns(id) != Some(false),
        _ => true,
    }
}

const NOT_FOUND: &str = "Request asset was not found";
const NO_PERMISSION: &str = "Requester does not have permission for Asset.";
const NOT_TRUSTED: &str = "Asset is not trusted for this place";

/// What Studio says for a model it won't load, with no method named.
pub(crate) const REFUSALS: [&str; 3] = [NOT_FOUND, NO_PERMISSION, NOT_TRUSTED];

/// Asset `id`'s bytes for `LoadAsset`, refused as Studio refuses them, in a
/// run and in Edit alike. What came down still has to be a model, see
/// [`trusted_model`].
pub(crate) fn fetch_model(
    source: &dyn AssetSource,
    owners: Option<&dyn AssetOwners>,
    universe: u64,
    cache_dir: Option<PathBuf>,
    id: u64,
) -> std::result::Result<Vec<u8>, String> {
    if !owners.is_none_or(|owners| loadable(owners, universe, cache_dir, id)) {
        return Err(NO_PERMISSION.to_owned());
    }
    source.fetch(id).map_err(|why| {
        if why.contains("HTTP 404") {
            return NOT_FOUND.to_owned();
        }
        why
    })
}

/// `bytes`, if they are a model file.
pub(crate) fn trusted_model(bytes: Vec<u8>) -> std::result::Result<Vec<u8>, String> {
    match rbx_assets::sniff(&bytes) {
        rbx_assets::AssetKind::RobloxBinaryModel | rbx_assets::AssetKind::RobloxXmlModel => {
            Ok(bytes)
        }
        _ => Err(NOT_TRUSTED.to_owned()),
    }
}

impl Env {
    pub(super) fn reach(&self) -> Reach {
        Reach {
            assets: self.assets(),
            owners: self.owners.clone(),
            universe: self.universe,
            cache_dir: self.cache_dir.clone(),
        }
    }

    /// Model `id`'s file for Edit's `LoadAsset`; an id below 1 is no asset.
    pub(crate) fn model(&self, id: i64) -> std::result::Result<Vec<u8>, String> {
        let id = u64::try_from(id)
            .ok()
            .filter(|&id| id > 0)
            .ok_or(NOT_FOUND)?;
        let source = self.assets().ok_or("HTTP 0 (offline)")?;
        let cache_dir = self.cache_dir.clone();
        fetch_model(
            &*source,
            self.owners.as_deref(),
            self.universe,
            cache_dir,
            id,
        )
        .and_then(trusted_model)
    }
}

/// Why a download failed, as Roblox words it: `None` for a missing asset.
pub(super) enum Failure {
    Missing,
    Denied,
    Other,
}

impl Failure {
    /// As a recording keeps it.
    pub(super) fn code(&self) -> &'static str {
        match self {
            Failure::Missing => "missing",
            Failure::Denied => "denied",
            Failure::Other => "other",
        }
    }

    pub(super) fn of_code(code: &str) -> Failure {
        match code {
            "missing" => Failure::Missing,
            "denied" => Failure::Denied,
            _ => Failure::Other,
        }
    }
}

/// `uri`'s bytes, the place's permission for it asked first with `check`.
pub(super) fn download(
    reach: &Reach,
    uri: &str,
    check: bool,
) -> std::result::Result<Vec<u8>, Failure> {
    let source = reach.assets.as_ref().ok_or(Failure::Other)?;
    match AssetRef::parse(uri) {
        Ok(AssetRef::Id(id)) => {
            if check {
                permitted(reach, id)?;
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
pub(super) fn not_a_model(bytes: Vec<u8>) -> std::result::Result<Vec<u8>, Failure> {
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
pub(super) fn mesh_data(env: &Env, content: &Value, ready: Option<Prepared>) -> Result<MeshData> {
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
            let ready = ready.unwrap_or_else(|| prepare(&env.reach(), Call::Mesh, &uri, None));
            let read = match ready {
                Prepared::Mesh(read) => read,
                Prepared::Image(_) => Ok(None),
            };
            read.map_err(|f| failure("CreateEditableMeshAsync", "mesh", &uri, f))?
                .map(|data| *data)
                .ok_or_else(|| error(format!("Failed to load mesh {uri}")))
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

pub(super) fn decode(bytes: Vec<u8>) -> Option<(u32, u32, Vec<u8>)> {
    let kind = rbx_assets::sniff(&bytes);
    let decoded = rbx_assets::decode_image(&rbx_assets::Asset { bytes, kind }).ok()?;
    Some((decoded.width(), decoded.height(), decoded.into_raw()))
}

pub(super) fn image_async(
    lua: &Lua,
    env: &Env,
    content: &Value,
    ready: Option<Prepared>,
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
            let ready = ready.unwrap_or_else(|| prepare(&env.reach(), Call::Image, &uri, None));
            let read = match ready {
                Prepared::Image(read) => read,
                Prepared::Mesh(_) => Ok(None),
            };
            read.map_err(|f| failure("CreateEditableImageAsync", "texture", &uri, f))?
                .ok_or_else(|| error(format!("Failed to load texture {uri}")))?
        }
    };
    image::from_rgba(lua, env, pixels)
}
