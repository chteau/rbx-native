//! "My Avatar" and "Player": a Roblox user's body scales, colours and worn
//! assets, laid over a rig `build_rig` makes of them.
//!
//! The public avatar endpoint and the asset delivery service need neither
//! cookie nor key, only a user id, so any player can be imported with no
//! stored API key. "My Avatar" uses the key just to learn whose id that is.
//!
//! What is applied:
//! - hats, hair, face and layered accessories (asset types 8, 41-47, 64-72),
//!   welded on at the rig's matching attachment as Studio's `AccessoryWeld`
//!   does (a layered one keeps its `WrapLayer`);
//! - shirts, pants and T-shirts, onto the rig's own `Shirt`/`Pants`;
//! - R15 body-part packages (27-31) and the dynamic head (79), which replace
//!   the stock meshes, cages, textures and attachments;
//! - R6 body-part packages, as their `CharacterMesh`es;
//! - animation packages (48, 50-55, 61) and the mood (78), into the
//!   `Animate` script.
//!
//! `RBX_STUDIO_RIG_AVATAR_MOCK` stands in for the network. Pointing it at a
//! file uses that avatar JSON for every import. Pointing it at a directory
//! reads `<UserId>.json` (`me.json` for My Avatar) from it; a
//! `<UserId>.status` file holding `404`, `429` or `network` makes that import
//! fail that way instead. Each worn asset is `<id>.rbxm`/`.rbxmx` beside it.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use rbx_cloud::{AssetRefusal, Avatar, AvatarAsset, Client, CloudError};
use rbx_dom::{BrickColor, Content, Ref, Variant, WeakDom, DEFAULT_BRICK_COLOR};

use crate::shell::clipboard;
use crate::shell::freeze::{authorize, describe, read_model};

use super::bundle::{self, Family, Piece};
use super::cframe::{Cf, V3};
use super::{animate, r15};
use super::{BodyColors, BodyScale, BodyShape, JointStyle, RigOptions, RigType, Scales};

pub(crate) const MOCK_VARIABLE: &str = "RBX_STUDIO_RIG_AVATAR_MOCK";
/// With a mock avatar, an asset that has no file beside the mock is downloaded
/// for real, through the same anonymous-then-keyed route as a live import.
/// That puts a real garment on a mock avatar that does not wear it.
pub(crate) const MOCK_LIVE_VARIABLE: &str = "RBX_STUDIO_RIG_AVATAR_MOCK_LIVE";

const TSHIRT: u32 = 2;
const SHIRT: u32 = 11;
const PANTS: u32 = 12;
const FACE: u32 = 18;
const DYNAMIC_HEAD: u32 = 79;
const MOOD: u32 = 78;

/// One worn asset and the model downloaded for it.
pub(crate) struct Worn {
    pub(crate) asset: AvatarAsset,
    pub(crate) dom: Result<WeakDom, String>,
}

pub(crate) struct Fetched {
    pub(crate) avatar: Avatar,
    pub(crate) worn: Vec<Worn>,
    /// Which route served each download, for the Output panel.
    pub(crate) log: Vec<String>,
}

fn is_accessory(kind: u32) -> bool {
    kind == 8 || (41..=47).contains(&kind) || (64..=72).contains(&kind) || matches!(kind, 76 | 77)
}

fn is_clothing(kind: u32) -> bool {
    matches!(kind, TSHIRT | SHIRT | PANTS)
}

/// Face, lip and eye makeup: decals in the head's own UVs.
fn is_makeup(kind: u32) -> bool {
    (88..=90).contains(&kind)
}

fn is_body_part(kind: u32) -> bool {
    (27..=31).contains(&kind)
}

/// Animation packages, and the mood: a folder of `StringValue`s named for
/// the `Animate` states they replace (the mood's is `mood`).
fn is_animation(kind: u32) -> bool {
    matches!(kind, 48 | 50..=55 | 61 | MOOD)
}

fn is_used(kind: u32) -> bool {
    is_accessory(kind)
        || is_clothing(kind)
        || is_body_part(kind)
        || is_animation(kind)
        || is_makeup(kind)
        || matches!(kind, FACE | DYNAMIC_HEAD)
}

/// What became of one worn asset.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Fate {
    Used,
    /// Worn, but not as Roblox draws it: the line says how it differs.
    Approximated(String),
    Left(String),
    /// Not this step's business: another one decides.
    Elsewhere,
}

impl Fate {
    fn used(ok: bool, why: &str) -> Fate {
        if ok {
            Fate::Used
        } else {
            Fate::Left(why.into())
        }
    }
}

/// The rig this avatar's scales and colours call for, of its own type or of
/// `rig_type` when the caller overrides it (its items are then built onto
/// the other body).
pub(crate) fn options_for(
    avatar: &Avatar,
    joints: JointStyle,
    feet: V3,
    rig_type: Option<RigType>,
) -> RigOptions {
    let rig_type = rig_type.unwrap_or_else(|| own_type(avatar));
    let mut options = RigOptions::new(rig_type, BodyShape::Masculine, BodyScale::Classic, joints);
    options.wear_block_body();
    let s = &avatar.scales;
    options.set_scales(Scales {
        height: s.height as f32,
        width: s.width as f32,
        depth: s.depth as f32,
        head: s.head as f32,
        body_type: s.body_type as f32,
        proportion: s.proportion as f32,
    });
    let c = &avatar.body_colors;
    let color = |id: u32| {
        BrickColor::from_number(id)
            .or_else(|| BrickColor::from_number(DEFAULT_BRICK_COLOR))
            .map_or([163, 162, 165], |b| b.rgb)
    };
    options.colors = BodyColors {
        head: color(c.head),
        torso: color(c.torso),
        left_arm: color(c.left_arm),
        right_arm: color(c.right_arm),
        left_leg: color(c.left_leg),
        right_leg: color(c.right_leg),
    };
    options.feet = feet;
    options
}

/// The rig type the avatar itself uses.
pub(crate) fn own_type(avatar: &Avatar) -> RigType {
    if avatar.avatar_type.eq_ignore_ascii_case("R6") {
        RigType::R6
    } else {
        RigType::R15
    }
}

/// Blocking: the avatar of `user` (`None` is the signed-in user) and every
/// asset it wears that [`dress`] and [`apply_packages`] can use.
pub(crate) fn fetch(user: Option<u64>) -> Result<Fetched, String> {
    if let Ok(mock) = std::env::var(MOCK_VARIABLE) {
        return mock_fetch(&mock, user);
    }
    // The avatar and most assets are public, but an asset the anonymous
    // route refuses (HTTP 401) is tried signed in ([`Client::asset`] falls
    // back to it), for Player as for My Avatar.
    let (client, id) = match user {
        Some(id) => (Client::signed_in(), id),
        None => authorize()?,
    };
    let signed = client.is_signed_in();
    let avatar = client.avatar(id).map_err(|err| user_error(&err, id))?;
    let log = Mutex::new(vec![route_header(signed)]);
    let r15 = own_type(&avatar) == RigType::R15;
    let fetched = ready(avatar, id, |asset| {
        download(&client, asset, r15, signed, &log)
    })?;
    Ok(Fetched {
        log: log.into_inner().unwrap_or_else(|e| e.into_inner()),
        ..fetched
    })
}

/// The Output line that opens an import's download log.
pub(crate) fn route_header(signed: bool) -> String {
    if signed {
        t!("rig2-route-signed").to_string()
    } else {
        t!("rig2-route-anonymous").to_string()
    }
}

/// The Output line for one asset that downloaded.
pub(crate) fn served_line(id: u64, signed: bool) -> String {
    if signed {
        t!("rig2-served-signed", id = id)
    } else {
        t!("rig2-served-anonymous", id = id)
    }
}

const DOWNLOAD_ATTEMPTS: u32 = 3;

/// One asset's bytes, in the form Studio loads it (see
/// [`rbx_cloud::avatar_format`]). Only a failure that may pass (network,
/// rate limit, server error) is retried: a 401 or 404 will answer the same
/// next time.
fn download(
    client: &Client,
    asset: &AvatarAsset,
    r15: bool,
    signed: bool,
    log: &Mutex<Vec<String>>,
) -> Result<Vec<u8>, String> {
    let id = asset.id;
    let format = rbx_cloud::avatar_format(asset.asset_type.id, r15);
    let mut attempt = 1;
    loop {
        match client.asset_as(id, format) {
            Ok(content) => {
                log.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(served_line(id, content.signed));
                return Ok(content.bytes);
            }
            Err(err) if attempt < DOWNLOAD_ATTEMPTS && is_transient(&err) => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            Err(err) => {
                let why = download_error(&err, signed);
                log.lock().unwrap_or_else(|e| e.into_inner()).push(t!(
                    "rig2-asset-failed",
                    id = id,
                    why = &why
                ));
                return Err(why);
            }
        }
    }
}

fn is_transient(err: &CloudError) -> bool {
    matches!(
        err,
        CloudError::Transport(_)
            | CloudError::RateLimited { .. }
            | CloudError::Http { status: 500.., .. }
    )
}

/// Why `err` ended a download, in words that say what to change.
fn download_error(err: &CloudError, signed: bool) -> String {
    match err {
        CloudError::AuthRequired { .. } => t!("rig2-download-auth").to_string(),
        CloudError::AssetRefused {
            why: AssetRefusal::SignedOut,
            ..
        } => t!("rig2-download-signed-out").to_string(),
        CloudError::AssetRefused { status, detail, .. } => {
            t!("rig2-download-no-access", status = status, detail = detail)
        }
        CloudError::Http {
            status: status @ (401 | 403),
            ..
        } if signed => t!("rig2-download-forbidden", status = status),
        CloudError::Http { status: 404, .. } => t!("rig2-download-gone").into(),
        CloudError::RateLimited { .. } => t!("rig2-download-rate-limited").into(),
        other => other.to_string(),
    }
}

fn mock_fetch(mock: &str, user: Option<u64>) -> Result<Fetched, String> {
    let path = Path::new(mock);
    let id = user.unwrap_or(0);
    let (file, dir) = if path.is_dir() {
        let key = user.map_or_else(|| "me".to_string(), |id| id.to_string());
        if let Ok(status) = std::fs::read_to_string(path.join(format!("{key}.status"))) {
            return Err(user_error(&simulated(status.trim()), id));
        }
        (path.join(format!("{key}.json")), path)
    } else {
        (path.to_path_buf(), path.parent().unwrap_or(Path::new(".")))
    };
    let body = std::fs::read(&file).map_err(|err| {
        if path.is_dir() {
            user_error(&simulated("404"), id)
        } else {
            format!("{mock}: {err}")
        }
    })?;
    let avatar = Avatar::from_json(&body).map_err(|err| user_error(&err, id))?;
    ready(avatar, id, |worn| {
        let asset = worn.id;
        // `<asset>.status` fails that one download as the client would.
        if let Ok(status) = std::fs::read_to_string(dir.join(format!("{asset}.status"))) {
            // The anonymous route's 401 is `AuthRequired`, not a plain `Http`.
            let failure = match status.trim() {
                "401" => CloudError::AuthRequired { asset_id: asset },
                other => simulated(other),
            };
            return Err(download_error(&failure, false));
        }
        let local = ["rbxm", "rbxmx"]
            .iter()
            .find_map(|ext| std::fs::read(dir.join(format!("{asset}.{ext}"))).ok());
        match local {
            Some(bytes) => Ok(bytes),
            None if std::env::var_os(MOCK_LIVE_VARIABLE).is_some() => {
                let client = Client::signed_in();
                let signed = client.is_signed_in();
                download(&client, worn, true, signed, &Mutex::new(Vec::new()))
            }
            None => Err(format!("asset {asset}: no {asset}.rbxm beside {mock}")),
        }
    })
}

/// The failure a `<UserId>.status` mock file asks for.
fn simulated(status: &str) -> CloudError {
    match status {
        "429" => CloudError::RateLimited {
            retry_after: Some(30),
        },
        "network" => CloudError::Transport("simulated network failure".into()),
        other => CloudError::Http {
            status: other.parse().unwrap_or(404),
            url: "mock".into(),
        },
    }
}

/// An avatar worth inserting: one that wears something. An empty one is a
/// private or never-dressed account, and a rig of defaults would pass for it.
fn ready(
    avatar: Avatar,
    user: u64,
    download: impl Fn(&AvatarAsset) -> Result<Vec<u8>, String> + Sync,
) -> Result<Fetched, String> {
    if avatar.assets.is_empty() {
        return Err(if user == 0 {
            t!("rig2-empty-this-avatar").to_string()
        } else {
            t!("rig2-empty-user-avatar", user = user)
        });
    }
    Ok(gather(avatar, download))
}

/// How many of an avatar's assets are asked for at the same time.
const DOWNLOADS_AT_ONCE: usize = 6;

/// `avatar` with what `download` gives for each asset it wears, a few side by
/// side: a look is a dozen small downloads, and one after another they take
/// seconds.
pub(crate) fn gather(
    avatar: Avatar,
    download: impl Fn(&AvatarAsset) -> Result<Vec<u8>, String> + Sync,
) -> Fetched {
    let used: Vec<&AvatarAsset> = avatar
        .assets
        .iter()
        .filter(|a| is_used(a.asset_type.id))
        .collect();
    let mut worn = Vec::with_capacity(used.len());
    for some in used.chunks(DOWNLOADS_AT_ONCE) {
        let downloads: Vec<_> = std::thread::scope(|scope| {
            let running: Vec<_> = some
                .iter()
                .map(|asset| scope.spawn(|| download(asset)))
                .collect();
            running.into_iter().map(|d| d.join()).collect()
        });
        for (asset, bytes) in some.iter().zip(downloads) {
            let bytes = bytes.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            worn.push(Worn {
                asset: (*asset).clone(),
                dom: bytes.and_then(|bytes| {
                    read_model(&bytes).map_err(|e| t!("rig2-unreadable-model-error", error = e))
                }),
            });
        }
    }
    Fetched {
        avatar,
        worn,
        log: Vec::new(),
    }
}

/// The message for a failed avatar request.
fn user_error(err: &CloudError, user: u64) -> String {
    match err {
        CloudError::Http {
            status: 400 | 404, ..
        }
        | CloudError::Refused {
            status: 400 | 404, ..
        } => t!("rig2-user-unknown", user = user),
        CloudError::Http {
            status: status @ 500..,
            ..
        } => t!("rig2-user-no-avatar", user = user, status = status),
        CloudError::RateLimited { retry_after } => match retry_after {
            Some(seconds) => t!("rig2-user-rate-limited-retry", seconds = seconds),
            None => t!("rig2-user-rate-limited").to_string(),
        },
        CloudError::Transport(message) => t!("rig2-user-unreachable", message = message),
        CloudError::Json(_) | CloudError::UnexpectedShape(_) => {
            t!("rig2-user-unreadable", user = user, error = err)
        }
        other => describe(other),
    }
}

/// How many worn items were used, and one line for every avatar asset that
/// was not (name, id, type, reason), so nothing is dropped silently. `fates`
/// is [`merge`]d from [`apply_packages`] and [`dress`], one per `worn` entry.
pub(crate) fn settle(avatar: &Avatar, worn: &[Worn], fates: &[Fate]) -> (usize, Vec<String>) {
    let (mut used, mut notes, mut next) = (0, Vec::new(), 0);
    for asset in &avatar.assets {
        let kind = asset.asset_type.id;
        let why = if is_used(kind) {
            next += 1;
            match (&worn[next - 1].dom, &fates[next - 1]) {
                (Err(err), _) if kind == DYNAMIC_HEAD => {
                    Some(t!("rig2-keeps-stock-head", error = err))
                }
                (Err(err), _) => Some(err.clone()),
                (_, Fate::Left(why)) => Some(why.clone()),
                (_, Fate::Elsewhere) => Some(t!("rig2-no-step").into()),
                (_, Fate::Used) => None,
                (_, Fate::Approximated(how)) => {
                    notes.push(asset_note(asset, how));
                    None
                }
            }
        } else {
            Some(t!("rig2-no-place", kind = &asset.asset_type.name))
        };
        match why {
            None => used += 1,
            Some(why) => notes.push(asset_note(asset, &why)),
        }
    }
    (used, notes)
}

fn asset_note(asset: &AvatarAsset, why: &str) -> String {
    t!(
        "rig2-asset-note",
        name = &asset.name,
        id = asset.id,
        kind = &asset.asset_type.name,
        why = why
    )
}

/// The step that took each asset, from the two that may.
pub(crate) fn merge(early: Vec<Fate>, late: Vec<Fate>) -> Vec<Fate> {
    early
        .into_iter()
        .zip(late)
        .map(|(a, b)| if a == Fate::Elsewhere { b } else { a })
        .collect()
}

/// Swaps the stock R15 meshes for the avatar's own body-part packages and
/// dynamic head. An R6 rig has none, and leaves them to [`dress`].
pub(crate) fn apply_packages(options: &mut RigOptions, worn: &[Worn]) -> Vec<Fate> {
    worn.iter()
        .map(|w| {
            let (kind, Ok(dom)) = (w.asset.asset_type.id, &w.dom) else {
                return Fate::Elsewhere;
            };
            if options.rig_type != RigType::R15 {
                Fate::Elsewhere
            } else if is_body_part(kind) {
                let pieces = pieces_in(dom);
                let why = if has_class(dom, "CharacterMesh") {
                    t!("rig2-r6-package")
                } else {
                    t!("rig2-no-complete-part")
                };
                let ok = !pieces.is_empty();
                options.pieces.extend(pieces);
                Fate::used(ok, why)
            } else if kind == DYNAMIC_HEAD {
                Fate::used(dynamic_head(options, dom), t!("rig2-no-head-mesh"))
            } else {
                Fate::Elsewhere
            }
        })
        .collect()
}

fn has_class(dom: &WeakDom, class: &str) -> bool {
    find_of(dom, dom.root_refs(), &[class]).is_some()
}

/// Every R15 part a package supplies whole: its mesh and every rig attachment
/// the stock part has, or the joints would not meet.
fn pieces_in(dom: &WeakDom) -> BTreeMap<String, Piece> {
    let mut found: BTreeMap<String, (bool, Piece)> = BTreeMap::new();
    for root in dom.root_refs() {
        for node in descendants(dom, *root) {
            let Some(piece) = piece_of(dom, node) else {
                continue;
            };
            let Some(stock) = bundle::piece(Family::Classic, BodyShape::Masculine, &piece.name)
            else {
                continue;
            };
            if !stock
                .rig
                .iter()
                .all(|(n, _)| piece.rig.iter().any(|(p, _)| p == n))
            {
                continue;
            }
            // Packages carry an artist-intent and a "fixed" copy of each part.
            let fixed = ancestor_named(dom, node, "R15Fixed");
            if found.get(&piece.name).is_none_or(|(was, _)| fixed && !was) {
                found.insert(piece.name.clone(), (fixed, piece));
            }
        }
    }
    found.into_iter().map(|(k, (_, p))| (k, p)).collect()
}

fn piece_of(dom: &WeakDom, part: Ref) -> Option<Piece> {
    let node = dom.get(part)?;
    if node.class() != "MeshPart" || !r15::PARTS.contains(&node.name()) {
        return None;
    }
    let init = match node
        .properties()
        .get("InitialSize")
        .or_else(|| node.properties().get("size"))
    {
        Some(Variant::Vector3(v)) if v.x > 0. && v.y > 0. && v.z > 0. => [v.x, v.y, v.z],
        _ => return None,
    };
    let (mut rig, mut extra) = (Vec::new(), Vec::new());
    let (mut cage, mut hsr) = (None, Vec::new());
    for &child in node.children() {
        let Some(c) = dom.get(child) else { continue };
        match c.class() {
            "Attachment" => {
                let entry = (c.name().to_owned(), cframe_of(dom, child).p);
                if c.name().ends_with("RigAttachment") {
                    rig.push(entry);
                } else {
                    extra.push(entry);
                }
            }
            "WrapTarget" => {
                cage = content_id(dom, child, "CageMeshId")
                    .map(|id| (id, cframe_of_property(dom, child, "CageOrigin").p));
                hsr = super::hidden_surfaces::of(c);
            }
            _ => {}
        }
    }
    Some(Piece {
        name: node.name().to_owned(),
        mesh: content_id(dom, part, "MeshId")?,
        local: None,
        texture: content_id(dom, part, "TextureID"),
        surface: None,
        face: true,
        original: init,
        family: bundle::Family::Classic,
        init,
        cage,
        hsr,
        rig,
        extra,
    })
}

/// Points the Head at the dynamic head's mesh and texture.
fn dynamic_head(options: &mut RigOptions, dom: &WeakDom) -> bool {
    let Some((_, mesh)) = find_of(dom, dom.root_refs(), &["SpecialMesh", "MeshPart"]) else {
        return false;
    };
    let (Some(id), Some(head)) = (
        content_id(dom, mesh, "MeshId"),
        options.pieces.get_mut("Head"),
    ) else {
        return false;
    };
    head.mesh = id;
    head.face = false;
    head.texture =
        content_id(dom, mesh, "TextureId").or_else(|| content_id(dom, mesh, "TextureID"));
    // A head textured by a `SurfaceAppearance` (most of the Dynamic Heads
    // store's) brings its maps; one without drops the stock head's.
    head.surface = find_of(dom, &[mesh], &["SurfaceAppearance"]).map(|(_, maps)| {
        [
            "ColorMap",
            "MetalnessMap",
            "NormalMap",
            "RoughnessMap",
            "TexturePack",
        ]
        .map(|key| uri_text(dom.get(maps).and_then(|m| m.properties().get(key))?))
        .map(|text| text.and_then(asset_id).unwrap_or(0))
    });
    true
}

/// The asset number in `rbxassetid://N` and `…/asset/?id=N` alike.
fn asset_id(text: &str) -> Option<u64> {
    text.split(|c: char| !c.is_ascii_digit())
        .rfind(|t| !t.is_empty())?
        .parse()
        .ok()
        .filter(|&id| id != 0)
}

/// `key`'s asset id. Places Studio saves now hold a `FooId` property as the
/// `FooContent` that replaced it (`CageMeshContent`), so that is read when
/// `key` is missing.
pub(super) fn content_id(dom: &WeakDom, node: Ref, key: &str) -> Option<u64> {
    let props = dom.get(node)?.properties();
    let renamed = key.strip_suffix("Id").map(|stem| format!("{stem}Content"));
    asset_id(uri_text(
        props.get(key).or_else(|| props.get(renamed.as_deref()?))?,
    )?)
}

/// A content property's text. Models saved by older clients (the Headless
/// Head's mesh among them) store it as a plain string.
fn uri_text(value: &Variant) -> Option<&str> {
    match value {
        Variant::Content(Content::Uri(uri)) | Variant::String(uri) => Some(uri),
        _ => None,
    }
}

fn ancestor_named(dom: &WeakDom, node: Ref, name: &str) -> bool {
    let mut at = dom.parent(node);
    while let Some(parent) = at {
        if dom.get(parent).is_some_and(|i| i.name() == name) {
            return true;
        }
        at = dom.parent(parent);
    }
    false
}

/// Puts every downloaded accessory, piece of clothing, face, R6 body part and
/// animation on `rig`. R15 packages and heads are [`apply_packages`]'
/// business, done before the rig is built.
pub(crate) fn dress(dom: &mut WeakDom, rig: Ref, worn: &[Worn]) -> Vec<Fate> {
    let r15 = child_named(dom, rig, "UpperTorso").is_some();
    worn.iter()
        .map(|w| {
            let (kind, Ok(source)) = (w.asset.asset_type.id, &w.dom) else {
                return Fate::Elsewhere;
            };
            let result = if is_accessory(kind) {
                wear_accessory(dom, rig, source, kind, r15)
            } else if is_clothing(kind) {
                wear_clothing(dom, rig, source).map(|()| None)
            } else if kind == FACE {
                wear_face(dom, rig, source).map(|()| None)
            } else if is_makeup(kind) {
                wear_makeup(dom, rig, source, r15).map(|()| None)
            } else if is_animation(kind) {
                if animate::replace(dom, rig, source) > 0 {
                    Ok(None)
                } else {
                    Err(t!("rig2-no-animation").into())
                }
            } else if is_body_part(kind) && !r15 {
                wear_character_meshes(dom, rig, source).map(|()| None)
            } else if kind == DYNAMIC_HEAD && !r15 {
                Err(t!("rig2-dynamic-head-r15").into())
            } else if kind == DYNAMIC_HEAD {
                neutral_face(dom, rig).map(|()| None)
            } else {
                return Fate::Elsewhere;
            };
            match result {
                Ok(None) => Fate::Used,
                Ok(Some(how)) => Fate::Approximated(how),
                Err(why) => Fate::Left(why),
            }
        })
        .collect()
}

pub(super) fn descendants(dom: &WeakDom, root: Ref) -> Vec<Ref> {
    let mut found = Vec::new();
    let mut pending = vec![root];
    while let Some(next) = pending.pop() {
        let Some(instance) = dom.get(next) else {
            continue;
        };
        found.push(next);
        pending.extend(instance.children());
    }
    found
}

fn find_of(dom: &WeakDom, roots: &[Ref], class: &[&str]) -> Option<(Ref, Ref)> {
    roots.iter().find_map(|&root| {
        descendants(dom, root)
            .into_iter()
            .find(|&r| dom.get(r).is_some_and(|i| class.contains(&i.class())))
            .map(|found| (root, found))
    })
}

fn cframe_of(dom: &WeakDom, node: Ref) -> Cf {
    cframe_of_property(dom, node, "CFrame")
}

fn cframe_of_property(dom: &WeakDom, node: Ref, key: &str) -> Cf {
    match dom.get(node).and_then(|i| i.properties().get(key)) {
        Some(Variant::CFrame(data)) => Cf::from_data(data),
        _ => Cf::at([0.; 3]),
    }
}

/// Shirts and pants go into the rig's own `Shirt` and `Pants`; a T-shirt is
/// a `ShirtGraphic` the rig does not have, so it is copied in.
fn wear_clothing(rig_dom: &mut WeakDom, rig: Ref, source: &WeakDom) -> Result<(), String> {
    let (_, item) = find_of(
        source,
        source.root_refs(),
        &["Shirt", "Pants", "ShirtGraphic"],
    )
    .ok_or(t!("rig2-no-clothing"))?;
    let instance = source.get(item).ok_or(t!("rig2-unreadable-model"))?;
    let template = match instance.class() {
        "Shirt" => "ShirtTemplate",
        "Pants" => "PantsTemplate",
        _ => "Graphic",
    };
    let value = instance
        .properties()
        .get(template)
        .ok_or(t!("rig2-clothing-no-texture"))?;
    let value = normalised_template(value)?;
    let own = child_of_class(rig_dom, rig, instance.class())
        .unwrap_or_else(|| rig_dom.new_instance(instance.class(), instance.class(), Some(rig)));
    set(rig_dom, own, template, value);
    Ok(())
}

/// Clothing carries the legacy `http://www.roblox.com/asset/?id=N ` form
/// (sometimes with a trailing space); the rig stores `rbxassetid://N`.
fn normalised_template(value: &Variant) -> Result<Variant, String> {
    let Some(text) = uri_text(value) else {
        return Ok(value.clone());
    };
    match rbx_assets::AssetRef::parse(text) {
        Ok(rbx_assets::AssetRef::Id(id)) => {
            Ok(Variant::Content(Content::Uri(format!("rbxassetid://{id}"))))
        }
        Ok(rbx_assets::AssetRef::Empty) => Err(t!("rig2-clothing-empty-texture").into()),
        _ => Ok(value.clone()),
    }
}

/// A classic face is a `Decal`; it replaces the texture of the Head's own.
/// A dynamic head, built with no `Decal`, has its face in its mesh and
/// wears none (Studio 0.751: an R15 character from a description with the
/// Smile face has no `Decal`, an R6 one wears Smile's).
fn wear_face(dom: &mut WeakDom, rig: Ref, source: &WeakDom) -> Result<(), String> {
    let (_, decal) = find_of(source, source.root_refs(), &["Decal"]).ok_or(t!("rig2-no-decal"))?;
    let texture = source
        .get(decal)
        .and_then(|d| d.properties().get("Texture"))
        .ok_or(t!("rig2-face-no-texture"))?
        .clone();
    let head = child_named(dom, rig, "Head").ok_or(t!("rig2-no-head"))?;
    let own = child_named(dom, head, "face")
        .filter(|f| dom.get(*f).is_some_and(|f| f.class() == "Decal"));
    if let Some(own) = own {
        set(dom, own, "Texture", texture);
    }
    Ok(())
}

/// A dynamic head is posed by a `FaceControls` on the Head; every FACS
/// property left unset is its neutral 0, which is the face the head ships with.
fn neutral_face(dom: &mut WeakDom, rig: Ref) -> Result<(), String> {
    let head = child_named(dom, rig, "Head").ok_or(t!("rig2-no-head"))?;
    if child_of_class(dom, head, "FaceControls").is_none() {
        dom.new_instance("FaceControls", "FaceControls", Some(head));
    }
    Ok(())
}

/// An R6 body-part package is a set of `CharacterMesh`es.
fn wear_character_meshes(dom: &mut WeakDom, rig: Ref, source: &WeakDom) -> Result<(), String> {
    let meshes: Vec<Ref> = source
        .root_refs()
        .iter()
        .flat_map(|&root| descendants(source, root))
        .filter(|&r| source.get(r).is_some_and(|i| i.class() == "CharacterMesh"))
        .collect();
    let worn = meshes
        .iter()
        .filter(|&&mesh| clipboard::graft(dom, source, mesh, rig).is_some())
        .count();
    if worn > 0 {
        Ok(())
    } else {
        Err(t!("rig2-r15-package").into())
    }
}

/// Layered clothing (asset types 64 to 72) carries a `WrapLayer` its mesh is
/// fitted by; every other accessory is rigid.
const LAYERED: std::ops::RangeInclusive<u32> = 64..=72;

fn wear_accessory(
    dom: &mut WeakDom,
    rig: Ref,
    source: &WeakDom,
    kind: u32,
    r15: bool,
) -> Result<Option<String>, String> {
    let layered = LAYERED.contains(&kind);
    if layered && !r15 {
        return Err(t!("rig2-layered-r15").into());
    }
    let (_, accessory) = find_of(source, source.root_refs(), &["Accessory", "Hat"])
        .ok_or(t!("rig2-no-accessory"))?;
    let worn = clipboard::graft(dom, source, accessory, rig).ok_or(t!("rig2-copy-failed"))?;
    // Roblox sets it from the asset's type on every accessory it builds,
    // whatever the file said (old ones say Unknown).
    if let Some(accessory_type) = accessory_type(kind) {
        if dom.get(worn).is_some_and(|i| i.class() == "Accessory") {
            set(dom, worn, "AccessoryType", Variant::Enum(accessory_type));
        }
    }
    let wrap = child_named(dom, worn, "Handle")
        .and_then(|handle| child_of_class(dom, handle, "WrapLayer"));
    let welded = match wrap {
        Some(_) => weld_layered(dom, rig, worn, kind),
        None => weld_accessory(dom, rig, worn),
    };
    welded
        .inspect_err(|_| {
            dom.remove(worn);
        })
        .map(|()| layered.then(|| t!("rig2-layered-note").to_owned()))
}

/// The body part a layered garment is cut for.
fn layered_part(kind: u32) -> &'static str {
    match kind {
        66 | 69 | 72 => "LowerTorso",
        70 => "LeftFoot",
        71 => "RightFoot",
        _ => "UpperTorso",
    }
}

/// Welds a layered garment the way Roblox seats it: its mesh is modelled in
/// the body part's own frame (the cage is the part's shape), so the handle
/// sits on the part with no offset. Its attachments are for the rigid fallback
/// and would seat it a torso-length off.
fn weld_layered(dom: &mut WeakDom, rig: Ref, worn: Ref, kind: u32) -> Result<(), String> {
    let handle = child_named(dom, worn, "Handle").ok_or(t!("rig2-no-handle"))?;
    // An upgraded rig holds it by its attachment like any other accessory
    // (Studio 0.751); the fit draws it on the body wherever the handle is.
    let by_attachment = child_of_class(dom, handle, "Attachment").is_some();
    if by_attachment && is_upgraded(dom, rig) && weld_accessory(dom, rig, worn).is_ok() {
        return Ok(());
    }
    let name = layered_part(kind);
    let part = child_named(dom, rig, name).ok_or_else(|| t!("rig2-no-part", part = name))?;
    let at = cframe_of(dom, part);
    set(dom, handle, "CFrame", Variant::CFrame(at.data()));
    let weld = dom.new_instance("Weld", "AccessoryWeld", Some(handle));
    set(dom, weld, "Part0", Variant::Ref(handle));
    set(dom, weld, "Part1", Variant::Ref(part));
    set(dom, weld, "C0", Variant::CFrame(Cf::at([0.; 3]).data()));
    set(dom, weld, "C1", Variant::CFrame(Cf::at([0.; 3]).data()));
    Ok(())
}

/// Lays makeup over the rig's head: the image is in the head's UVs, so the
/// `Decal` keeps its `WrapTextureTransfer` child and the viewer paints it into
/// the head's colour map rather than projecting it.
fn wear_makeup(dom: &mut WeakDom, rig: Ref, source: &WeakDom, r15: bool) -> Result<(), String> {
    if !r15 {
        return Err(t!("rig2-makeup-r15").into());
    }
    let decal = descendants(source, source.root_refs()[0])
        .into_iter()
        .chain(source.root_refs().iter().copied())
        .find(|&r| {
            source.get(r).is_some_and(|i| {
                i.class() == "Decal"
                    && i.children().iter().any(|&c| {
                        source
                            .get(c)
                            .is_some_and(|c| c.class() == "WrapTextureTransfer")
                    })
            })
        })
        .ok_or(t!("rig2-no-makeup-decal"))?;
    let head = child_named(dom, rig, "Head").ok_or(t!("rig2-no-head"))?;
    clipboard::graft(dom, source, decal, head).ok_or(t!("rig2-copy-failed"))?;
    Ok(())
}

/// Whether `rig`'s joints are the upgraded ones, whose accessories are held
/// by a `RigidConstraint` between the two attachments.
fn is_upgraded(dom: &WeakDom, rig: Ref) -> bool {
    child_named(dom, rig, "UpperTorso")
        .is_some_and(|torso| child_of_class(dom, torso, "AnimationConstraint").is_some())
}

/// The attachment called `name` on `rig`'s own body: the first hat's is
/// called the same, and a second one hung on it went where the first did.
fn seat(dom: &WeakDom, rig: Ref, name: &str) -> Option<Ref> {
    let parts = dom.get(rig)?.children().iter();
    parts
        .filter(|&&part| {
            dom.get(part)
                .is_some_and(|i| !matches!(i.class(), "Accessory" | "Hat"))
        })
        .flat_map(|&part| dom.get(part).map(|i| i.children()).unwrap_or_default())
        .copied()
        .find(|&a| {
            dom.get(a)
                .is_some_and(|i| i.class() == "Attachment" && i.name() == name)
        })
}

/// Holds the grafted accessory to the rig attachment named like its own.
fn weld_accessory(dom: &mut WeakDom, rig: Ref, worn: Ref) -> Result<(), String> {
    let handle = child_named(dom, worn, "Handle").ok_or(t!("rig2-no-handle"))?;
    // A legacy hat has no attachment of its own and sits on the head.
    let own = child_of_class(dom, handle, "Attachment");
    let wanted = own
        .and_then(|a| dom.get(a).map(|i| i.name().to_owned()))
        .unwrap_or_else(|| "HatAttachment".into());
    let body =
        seat(dom, rig, &wanted).ok_or_else(|| t!("rig2-no-attachment", attachment = &wanted))?;
    let part = dom.parent(body).ok_or(t!("rig2-attachment-no-part"))?;
    let db = rbx_reflection::ReflectionDatabase::shared();
    rbx_sim::accessories::fit(dom, db, handle, Some(part));
    let c0 = own.map_or(Cf::at([0.; 3]), |a| cframe_of(dom, a));
    let c1 = cframe_of(dom, body);
    let at = cframe_of(dom, part).joined(&c1, &c0);
    set(dom, handle, "CFrame", Variant::CFrame(at.data()));
    // What a character wears collides with nothing.
    set(dom, handle, "CanCollide", Variant::Bool(false));
    if let Some(own) = own.filter(|_| is_upgraded(dom, rig)) {
        let rigid = dom.new_instance("RigidConstraint", "AccessoryRigidConstraint", Some(handle));
        set(dom, rigid, "Attachment0", Variant::Ref(own));
        set(dom, rigid, "Attachment1", Variant::Ref(body));
        return Ok(());
    }
    let weld = dom.new_instance("Weld", "AccessoryWeld", Some(handle));
    set(dom, weld, "Part0", Variant::Ref(handle));
    set(dom, weld, "Part1", Variant::Ref(part));
    set(dom, weld, "C0", Variant::CFrame(c0.data()));
    set(dom, weld, "C1", Variant::CFrame(c1.data()));
    Ok(())
}

fn set(dom: &mut WeakDom, node: Ref, key: &str, value: Variant) {
    if let Some(instance) = dom.get_mut(node) {
        instance.properties_mut().insert(key.into(), value);
    }
}

fn child_named(dom: &WeakDom, parent: Ref, name: &str) -> Option<Ref> {
    dom.get(parent)?
        .children()
        .iter()
        .copied()
        .find(|&c| dom.get(c).is_some_and(|i| i.name() == name))
}

fn child_of_class(dom: &WeakDom, parent: Ref, class: &str) -> Option<Ref> {
    dom.get(parent)?
        .children()
        .iter()
        .copied()
        .find(|&c| dom.get(c).is_some_and(|i| i.class() == class))
}

#[cfg(test)]
mod tests;

/// Fills the rig's `HumanoidDescription` with the ids and colours of the
/// avatar's JSON, as Studio's own character import records them.
pub(crate) fn describe_avatar(dom: &mut WeakDom, rig: Ref, avatar: &Avatar) {
    let Some(description) = child_named(dom, rig, "Humanoid")
        .and_then(|humanoid| child_named(dom, humanoid, "HumanoidDescription"))
    else {
        return;
    };
    let id_of = |kind: u32| {
        avatar
            .assets
            .iter()
            .find(|a| a.asset_type.id == kind)
            .map(|a| a.id as i64)
    };
    let mut set = |property: &str, value: Variant| {
        let _ = dom.set_property(description, property, value);
    };
    for (kind, property) in [
        (FACE, "Face"),
        (TSHIRT, "GraphicTShirt"),
        (SHIRT, "Shirt"),
        (PANTS, "Pants"),
        (48, "ClimbAnimation"),
        (50, "FallAnimation"),
        (51, "IdleAnimation"),
        (52, "JumpAnimation"),
        (MOOD, "MoodAnimation"),
        (53, "RunAnimation"),
        (54, "SwimAnimation"),
        (55, "WalkAnimation"),
    ] {
        if let Some(id) = id_of(kind) {
            set(property, Variant::Int64(id));
        }
    }
    if let Some(mood) = id_of(MOOD) {
        let controls = child_named(dom, rig, "Head")
            .and_then(|head| child_of_class(dom, head, "FaceControls"));
        if let Some(controls) = controls {
            let note = dom.new_instance("StringValue", "MoodAnimationId", Some(controls));
            let _ = dom.set_property(
                note,
                "Value",
                Variant::String(format!("rbxassetid://{mood}")),
            );
        }
    }
    // The emotes menu's: only the equipped ones are public, so they're the
    // emotes it has too.
    if !avatar.emotes.is_empty() {
        let equipped: Vec<(u32, &str, u64)> = avatar
            .emotes
            .iter()
            .map(|e| (e.position, e.name.as_str(), e.asset_id))
            .collect();
        let values = rbx_sim::emotes::raw_values(&equipped);
        for (key, value) in rbx_sim::emotes::RAW.iter().zip(values) {
            let _ = dom.set_property(description, key, Variant::String(value));
        }
    }
    let c = &avatar.body_colors;
    let slots = [
        (0, id_of(DYNAMIC_HEAD).or_else(|| id_of(17)), c.head),
        (1, id_of(27), c.torso),
        (2, id_of(29), c.left_arm),
        (3, id_of(28), c.right_arm),
        (4, id_of(30), c.left_leg),
        (5, id_of(31), c.right_leg),
    ];
    let parts: Vec<Ref> = dom
        .get(description)
        .map(|d| d.children().to_vec())
        .unwrap_or_default();
    for part in parts {
        let Some(slot) = dom
            .get(part)
            .and_then(|p| match p.properties().get("BodyPart") {
                Some(&Variant::Enum(e)) => Some(e as usize),
                _ => None,
            })
        else {
            continue;
        };
        let Some(&(_, id, color)) = slots.get(slot) else {
            continue;
        };
        let rgb = BrickColor::from_number(color)
            .or_else(|| BrickColor::from_number(DEFAULT_BRICK_COLOR))
            .map_or([163, 162, 165], |b| b.rgb);
        let _ = dom.set_property(
            part,
            "Color",
            Variant::Color3(rbx_dom::Color3Data {
                r: f32::from(rgb[0]) / 255.,
                g: f32::from(rgb[1]) / 255.,
                b: f32::from(rgb[2]) / 255.,
            }),
        );
        if let Some(id) = id {
            let _ = dom.set_property(part, "AssetId", Variant::Int64(id));
        }
    }
    let mut order: BTreeMap<u32, i32> = BTreeMap::new();
    for asset in &avatar.assets {
        let kind = asset.asset_type.id;
        let Some(accessory) = accessory_type(kind) else {
            continue;
        };
        let slot = order.entry(accessory).or_insert(0);
        *slot += 1;
        let node = dom.new_instance(
            "AccessoryDescription",
            "AccessoryDescription",
            Some(description),
        );
        let zero = rbx_dom::Vector3Data {
            x: 0.,
            y: 0.,
            z: 0.,
        };
        for (property, value) in [
            ("AccessoryType", Variant::Enum(accessory)),
            ("AssetId", Variant::Int64(asset.id as i64)),
            ("IsLayered", Variant::Bool((64..=72).contains(&kind))),
            ("Order", Variant::Int32(*slot)),
            ("Position", Variant::Vector3(zero)),
            ("Rotation", Variant::Vector3(zero)),
            ("Puffiness", Variant::Float32(1.)),
            (
                "Scale",
                Variant::Vector3(rbx_dom::Vector3Data {
                    x: 1.,
                    y: 1.,
                    z: 1.,
                }),
            ),
        ] {
            let _ = dom.set_property(node, property, value);
        }
    }
    rbx_lua::description::settle(dom, description);
}

/// `Enum.AccessoryType` of an accessory asset type.
fn accessory_type(kind: u32) -> Option<u32> {
    Some(match kind {
        8 => 1,
        41 => 2,
        42 => 3,
        43 => 4,
        44 => 5,
        45 => 6,
        46 => 7,
        47 => 8,
        64 => 9,
        65 => 10,
        66 => 11,
        67 => 12,
        68 => 13,
        69 => 14,
        70 => 15,
        71 => 16,
        72 => 17,
        _ => return None,
    })
}
