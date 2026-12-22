//! Who plays a Play (local) run, and what they look like.
//!
//! Signed in (the editor's Open Cloud key names its owner): their avatar,
//! from the public avatar endpoint, built the way Insert › Rig › Player
//! builds one, onto our own rig. Each run refreshes the cache under
//! `cache_root()/avatars/`: `<user>/avatar.json` as the endpoint sent it,
//! `<user>/user.json` with the name, and `last_user`, who played last;
//! every asset worn goes to the shared asset cache (`rbx_assets`). Offline
//! the cache stands in; with no key, or offline with no cache, the noob
//! plays. The same cache serves `GetHumanoidDescriptionFromUserId` and
//! `ApplyDescription` when Roblox can't be reached.
//!
//! `RBX_STUDIO_LOCAL_PLAYER=noob` plays as the noob whatever the key, for a
//! capture of the signed-out look.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use rbx_assets::AssetRef;
use rbx_cloud::{
    AssetType, Avatar, AvatarAsset, AvatarBodyColors, AvatarScales, Client, CloudError,
};
use rbx_dom::{Ref, Variant, WeakDom};
use serde::{Deserialize, Serialize};

use crate::shell::rig::{
    apply_packages, build_rig, describe_avatar, dress, gather, options_for, own_type, BodyColors,
    Fetched, JointStyle, RigOptions, RigType,
};

/// The player a run is played as.
#[derive(Clone)]
pub(super) struct Player {
    pub(super) user_id: i64,
    pub(super) name: String,
    /// Their character; `None` for the blocky last-resort noob.
    pub(super) character: Option<WeakDom>,
    /// Where the look came from, for the Output.
    pub(super) note: String,
}

#[derive(Serialize, Deserialize)]
struct User {
    id: u64,
    name: String,
}

fn root() -> Option<PathBuf> {
    rbx_assets::cache_root().map(|root| root.join("avatars"))
}

fn noob(joints: JointStyle, note: String) -> Player {
    Player {
        user_id: -1,
        name: "Player1".to_owned(),
        character: rig_builder_noob(joints),
        note,
    }
}

/// The noob: the rig Studio's Rig Builder makes (R15, Block) in the classic
/// colours (Bright yellow head and arms, Bright blue torso, Br. yellowish
/// green legs), its face its dynamic head's own (Studio 0.751 builds a blank
/// description's R15 head with no `Decal`), when its meshes can be had,
/// online or all in the asset cache. `None` otherwise, and the simulation's
/// own blocky noob plays.
fn rig_builder_noob(joints: JointStyle) -> Option<WeakDom> {
    let mut options = RigOptions::rig_builder_block();
    options.colors = BodyColors::default();
    options.joints = joints;
    if rbx_net::is_offline() {
        let cache = rbx_assets::AssetCache::new(None).ok()?;
        if !options
            .asset_ids()
            .into_iter()
            .all(|id| cache.get_id(id).is_some())
        {
            return None;
        }
    }
    let mut scratch = WeakDom::new();
    let folder = scratch.new_instance("Folder", "Folder", None);
    let rig = build_rig(&mut scratch, &options, folder);
    let mut model = WeakDom::new();
    rbx_sim::players::graft(&mut model, &scratch, rig, None);
    Some(model)
}

/// Works out the player; blocking (network), so off the UI thread.
/// The avatar lookups for a run that restarts (a teleport), its player
/// already resolved.
pub(super) fn lookups(joints: JointStyle) -> StudioAvatars {
    StudioAvatars::new(Client::signed_in(), joints)
}

/// Edit's avatars for `Players` (the command bar's, a plugin's): looked up
/// and built as a Local Run does, from the same caches.
pub(crate) fn edit_builder() -> rbx_lua::AvatarBuilder {
    use rbx_sim::Avatars as _;

    /// Each call looks up as whoever is signed in by then, so all that is
    /// kept between two is the asset types an avatar came with, for the
    /// model built from its description next.
    fn with<T>(joints: JointStyle, call: impl FnOnce(&StudioAvatars) -> T) -> T {
        static TYPES: Mutex<BTreeMap<u64, u32>> = Mutex::new(BTreeMap::new());
        let kept = || TYPES.lock().unwrap_or_else(|e| e.into_inner());
        let avatars = lookups(joints);
        if let Ok(mut types) = avatars.types.lock() {
            types.extend(kept().iter());
        }
        let got = call(&avatars);
        if let Ok(types) = avatars.types.lock() {
            kept().extend(types.iter());
        }
        got
    }

    rbx_lua::AvatarBuilder {
        describe: Box::new(|user| {
            with(JointStyle::AnimationConstraint, |avatars| {
                avatars.description(user)
            })
        }),
        build: Box::new(|description, place, r6| {
            with(JointStyle::of_place(place), |avatars| {
                avatars.character(description, r6)
            })
        }),
    }
}

pub(super) fn resolve(joints: JointStyle) -> (Player, StudioAvatars) {
    let avatars = StudioAvatars::new(Client::signed_in(), joints);
    if !avatars.client.is_signed_in()
        || std::env::var("RBX_STUDIO_LOCAL_PLAYER").is_ok_and(|v| v == "noob")
    {
        let note = t!("localrun2-noob-signed-out").to_owned();
        return (noob(joints, note), avatars);
    }
    let player = match avatars.client.whoami() {
        Ok(account) => {
            let user = account.id;
            match avatars.online(user) {
                Ok(fetched) => {
                    avatars.player(user, &fetched, &t!("localrun2-playing-as", name = "{name}"))
                }
                Err(why) => match avatars.cached(user) {
                    Some(fetched) => avatars.player(
                        user,
                        &fetched,
                        &t!("localrun2-fetch-failed-cached", why = why, name = "{name}"),
                    ),
                    None => noob(joints, t!("localrun2-fetch-failed-noob", why = why)),
                },
            }
        }
        Err(err @ (rbx_cloud::CloudError::Http { .. } | rbx_cloud::CloudError::Refused { .. })) => {
            noob(joints, t!("localrun2-sign-in-refused", err = err))
        }
        Err(_) => match last_user().and_then(|user| Some((user, avatars.cached(user)?))) {
            Some((user, fetched)) => avatars.player(
                user,
                &fetched,
                &t!("localrun2-offline-cached", name = "{name}"),
            ),
            None => noob(joints, t!("localrun2-offline-noob").to_owned()),
        },
    };
    (player, avatars)
}

/// What an offline pack keeps for Play (local)'s player: the Rig Builder
/// noob's meshes and, signed in and online, your avatar (refreshed into
/// the avatar cache, which an offline run plays from) with every asset it
/// wears, and what those carry (a dynamic head's own meshes, see
/// [`StudioAvatars::download`]). Blocking (network). The note says whose
/// avatar it is.
pub(super) fn pack_seeds() -> (Vec<AssetRef>, String) {
    let mut seeds: Vec<AssetRef> = (RigOptions::rig_builder_block().asset_ids())
        .into_iter()
        .map(AssetRef::Id)
        .collect();
    let avatars = StudioAvatars::new(Client::signed_in(), JointStyle::AnimationConstraint);
    if !avatars.client.is_signed_in() {
        return (seeds, t!("localrun2-pack-not-signed-in").to_owned());
    }
    let user = match avatars.client.whoami() {
        Ok(account) => account.id,
        Err(err) => return (seeds, t!("localrun2-pack-failed", why = err)),
    };
    let fetched = match avatars.online(user) {
        Ok(fetched) => fetched,
        Err(why) => return (seeds, t!("localrun2-pack-failed", why = why)),
    };
    seeds.extend(fetched.avatar.assets.iter().map(|a| AssetRef::Id(a.id)));
    for dom in fetched.worn.iter().filter_map(|w| w.dom.as_ref().ok()) {
        seeds.extend(rbx_assets::refs::in_dom(dom));
    }
    (seeds, t!("localrun2-pack-done").to_owned())
}

fn last_user() -> Option<u64> {
    fs::read_to_string(root()?.join("last_user"))
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn cached_name(user: u64) -> Option<String> {
    let text = fs::read(root()?.join(user.to_string()).join("user.json")).ok()?;
    serde_json::from_slice::<User>(&text).ok().map(|u| u.name)
}

/// Our rig dressed as `fetched` says: a DOM whose one root is the model,
/// feet at the origin. `colors` overrides the avatar's body colours.
fn build(fetched: &Fetched, joints: JointStyle, colors: Option<BodyColors>) -> WeakDom {
    let mut options = options_for(&fetched.avatar, joints, [0.0; 3], None);
    // What Studio calls a model built from a description, R6 or R15.
    options.name = "Player".into();
    apply_packages(&mut options, &fetched.worn);
    if let Some(colors) = colors {
        options.colors = colors;
    }
    let mut scratch = WeakDom::new();
    let folder = scratch.new_instance("Folder", "Folder", None);
    let rig = build_rig(&mut scratch, &options, folder);
    dress(&mut scratch, rig, &fetched.worn);
    describe_avatar(&mut scratch, rig, &fetched.avatar);
    let mut model = WeakDom::new();
    rbx_sim::players::graft(&mut model, &scratch, rig, None);
    model
}

/// The app's avatars for the simulation: Roblox's public endpoints, the
/// avatar cache when they can't be reached.
pub(super) struct StudioAvatars {
    client: Client,
    /// What the place's R15 characters are joined with.
    joints: JointStyle,
    /// Asset types seen on fetched avatars, so a description's ids are
    /// dressed as what they are.
    types: Mutex<HashMap<u64, u32>>,
    /// Assets Roblox won't hand to this account, and what it said: the answer
    /// stays the same for as long as a run lasts, and a game that dresses a
    /// crowd asks for the same body part over and over.
    refused: Mutex<HashMap<u64, String>>,
}

impl StudioAvatars {
    fn new(client: Client, joints: JointStyle) -> Self {
        StudioAvatars {
            client,
            joints,
            types: Mutex::new(HashMap::new()),
            refused: Mutex::new(HashMap::new()),
        }
    }

    fn player(&self, user: u64, fetched: &Fetched, note: &str) -> Player {
        let name = cached_name(user).unwrap_or_else(|| format!("Player{user}"));
        Player {
            user_id: user as i64,
            note: note.replace("{name}", &name),
            name,
            character: Some(build(fetched, self.joints, None)),
        }
    }

    fn learn(&self, avatar: &Avatar) {
        if let Ok(mut types) = self.types.lock() {
            types.extend(avatar.assets.iter().map(|a| (a.id, a.asset_type.id)));
        }
    }

    /// The avatar from Roblox, written to the cache on the way.
    fn online(&self, user: u64) -> Result<Fetched, String> {
        let avatar = self.client.avatar(user).map_err(|err| err.to_string())?;
        self.learn(&avatar);
        let dir = root().map(|root| root.join(user.to_string()));
        if let Some(dir) = &dir {
            let _ = fs::create_dir_all(dir);
            if let Ok(json) = serde_json::to_vec(&avatar) {
                let _ = fs::write(dir.join("avatar.json"), json);
            }
            if let Ok((name, _)) = self.client.user_names(user) {
                if let Ok(json) = serde_json::to_vec(&User { id: user, name }) {
                    let _ = fs::write(dir.join("user.json"), json);
                }
            }
            if let Some(root) = root() {
                let _ = fs::write(root.join("last_user"), user.to_string());
            }
        }
        let r15 = own_type(&avatar) == RigType::R15;
        Ok(gather(avatar, |asset| self.download(asset, r15)))
    }

    /// The avatar as the cache last saw it.
    fn cached(&self, user: u64) -> Option<Fetched> {
        let dir = root()?.join(user.to_string());
        let avatar = Avatar::from_json(&fs::read(dir.join("avatar.json")).ok()?).ok()?;
        self.learn(&avatar);
        let r15 = own_type(&avatar) == RigType::R15;
        Some(gather(avatar, |asset| self.download(asset, r15)))
    }

    /// An asset, in the form Studio loads it (see
    /// [`rbx_cloud::avatar_format`]): from the shared asset cache when it's
    /// there (an id's content doesn't change; older builds kept avatar
    /// assets under `avatars/assets/`, still read), else from Roblox, kept
    /// for next time.
    fn download(&self, asset: &AvatarAsset, r15: bool) -> Result<Vec<u8>, String> {
        let id = asset.id;
        let format = rbx_cloud::avatar_format(asset.asset_type.id, r15);
        let cache = rbx_assets::AssetCache::new(None).ok();
        if let Some(bytes) = cache.as_ref().and_then(|c| c.get_id_as(id, format)) {
            return Ok(bytes);
        }
        let legacy = root()
            .filter(|_| format.is_none())
            .map(|root| root.join("assets").join(format!("{id}.rbxm")));
        let bytes = match legacy.and_then(|file| fs::read(file).ok()) {
            Some(bytes) => bytes,
            None => match self.ask(id, format) {
                Ok(bytes) => bytes,
                // Offline with only the source kept: the head, if not its face.
                Err(_) if format.is_some() => {
                    return self.download(
                        &AvatarAsset {
                            asset_type: AssetType {
                                id: 0,
                                name: String::new(),
                            },
                            ..asset.clone()
                        },
                        r15,
                    )
                }
                Err(err) => return Err(err),
            },
        };
        if let Some(cache) = cache {
            let _ = cache.put_id_as(id, format, &bytes);
        }
        Ok(bytes)
    }

    /// An asset from Roblox, unless it already refused it.
    fn ask(&self, id: u64, format: Option<&str>) -> Result<Vec<u8>, String> {
        let refused = || self.refused.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(why) = refused().get(&id) {
            return Err(why.clone());
        }
        self.client
            .asset_as(id, format)
            .map(|content| content.bytes)
            .map_err(|err| {
                let why = format!("asset {id}: {err}");
                if matches!(
                    err,
                    CloudError::AuthRequired { .. } | CloudError::AssetRefused { .. }
                ) {
                    refused().insert(id, why.clone());
                }
                why
            })
    }

    /// What `description` asks for, as the avatar endpoint would say it.
    fn avatar_of(&self, dom: &WeakDom, description: Ref) -> Avatar {
        let types = self.types.lock().map(|t| t.clone()).unwrap_or_default();
        let get = |r: Ref, key: &str| dom.get(r).and_then(|i| i.properties().get(key)).cloned();
        let number = |key: &str, default: f64| match get(description, key) {
            Some(Variant::Float32(v)) => f64::from(v),
            Some(Variant::Float64(v)) => v,
            _ => default,
        };
        let mut assets = Vec::new();
        let mut add = |id: i64, kind: u32| {
            let id = id as u64;
            if id > 0 && !assets.iter().any(|a: &AvatarAsset| a.id == id) {
                let kind = types.get(&id).copied().unwrap_or(kind);
                assets.push(AvatarAsset {
                    id,
                    name: String::new(),
                    asset_type: AssetType {
                        id: kind,
                        name: String::new(),
                    },
                });
            }
        };
        let id_of = |value: Option<Variant>| match value {
            Some(Variant::Int64(v)) => v,
            Some(Variant::Int32(v)) => i64::from(v),
            Some(Variant::Float64(v)) => v as i64,
            _ => 0,
        };
        for (key, kind) in [
            ("Face", 18),
            ("GraphicTShirt", 2),
            ("Shirt", 11),
            ("Pants", 12),
            // An R15 head is a dynamic head (79); the classic head type
            // (17) has no R15 mesh and would be dropped for the stock one.
            ("Head", 79),
            ("Torso", 27),
            ("RightArm", 28),
            ("LeftArm", 29),
            ("LeftLeg", 30),
            ("RightLeg", 31),
            ("ClimbAnimation", 48),
            ("FallAnimation", 50),
            ("IdleAnimation", 51),
            ("JumpAnimation", 52),
            ("RunAnimation", 53),
            ("SwimAnimation", 54),
            ("WalkAnimation", 55),
            ("MoodAnimation", 78),
        ] {
            add(id_of(get(description, key)), kind);
        }
        for (key, kind) in [
            ("HatAccessory", 8),
            ("HairAccessory", 41),
            ("FaceAccessory", 42),
            ("NeckAccessory", 43),
            ("ShouldersAccessory", 44),
            ("FrontAccessory", 45),
            ("BackAccessory", 46),
            ("WaistAccessory", 47),
        ] {
            if let Some(Variant::String(list)) = get(description, key) {
                for id in list.split(',').filter_map(|s| s.trim().parse().ok()) {
                    add(id, kind);
                }
            }
        }
        // `SetAccessories` keeps layered clothing in `AccessoryBlob`, a JSON
        // list of `{ AssetId, AccessoryType }` (the type by name).
        if let Some(Variant::String(blob)) = get(description, "AccessoryBlob") {
            let list: Vec<serde_json::Value> = serde_json::from_str(&blob).unwrap_or_default();
            for entry in list {
                let kind = match entry["AccessoryType"].as_str() {
                    Some("Hat") => 8,
                    Some("Hair") => 41,
                    Some("Face") => 42,
                    Some("Neck") => 43,
                    Some("Shoulder") => 44,
                    Some("Front") => 45,
                    Some("Back") => 46,
                    Some("Waist") => 47,
                    Some("TShirt") => 64,
                    Some("Shirt") => 65,
                    Some("Pants") => 66,
                    Some("Jacket") => 67,
                    Some("Sweater") => 68,
                    Some("Shorts") => 69,
                    Some("LeftShoe") => 70,
                    Some("RightShoe") => 71,
                    Some("DressSkirt") => 72,
                    Some("Eyebrow") => 76,
                    Some("Eyelash") => 77,
                    _ => continue,
                };
                add(entry["AssetId"].as_f64().unwrap_or(0.0) as i64, kind);
            }
        }
        let children = dom
            .get(description)
            .map(|d| d.children().to_vec())
            .unwrap_or_default();
        for child in children {
            let slot = match get(child, "BodyPart").or_else(|| get(child, "AccessoryType")) {
                Some(Variant::Enum(e)) => e,
                _ => continue,
            };
            let class = dom
                .get(child)
                .map(|i| i.class().to_owned())
                .unwrap_or_default();
            let kind = match class.as_str() {
                "BodyPartDescription" => [79, 27, 29, 28, 30, 31].get(slot as usize).copied(),
                "AccessoryDescription" => {
                    let kinds = [
                        8, 41, 42, 43, 44, 45, 46, 47, 64, 65, 66, 67, 68, 69, 70, 71, 72,
                    ];
                    (slot as usize)
                        .checked_sub(1)
                        .and_then(|i| kinds.get(i))
                        .copied()
                }
                _ => None,
            };
            if let Some(kind) = kind {
                add(id_of(get(child, "AssetId")), kind);
            }
        }
        Avatar {
            scales: AvatarScales {
                height: number("HeightScale", 1.0),
                width: number("WidthScale", 1.0),
                head: number("HeadScale", 1.0),
                depth: number("DepthScale", 1.0),
                proportion: number("ProportionScale", 1.0),
                body_type: number("BodyTypeScale", 0.3),
            },
            avatar_type: "R15".to_owned(),
            body_colors: AvatarBodyColors {
                head: 194,
                torso: 194,
                right_arm: 194,
                left_arm: 194,
                right_leg: 194,
                left_leg: 194,
            },
            assets,
            emotes: Vec::new(),
        }
    }
}

/// The body colours a description names: its body parts' `Color`, else
/// the `HeadColor`-style properties.
fn colors_of(dom: &WeakDom, description: Ref) -> BodyColors {
    let rgb = |value: Option<&Variant>| match value {
        Some(Variant::Color3(c)) => Some([c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)),
        _ => None,
    };
    let mut slots: [Option<[u8; 3]>; 6] = [None; 6];
    for child in dom
        .get(description)
        .map(|d| d.children().to_vec())
        .unwrap_or_default()
    {
        let Some(part) = dom.get(child) else { continue };
        if let Some(Variant::Enum(slot)) = part.properties().get("BodyPart") {
            if let Some(entry) = slots.get_mut(*slot as usize) {
                *entry = rgb(part.properties().get("Color"));
            }
        }
    }
    let props = dom.get(description).map(|d| d.properties());
    let named = |key: &str| props.and_then(|p| rgb(p.get(key)));
    let base = BodyColors::default();
    BodyColors {
        head: slots[0].or_else(|| named("HeadColor")).unwrap_or(base.head),
        torso: slots[1]
            .or_else(|| named("TorsoColor"))
            .unwrap_or(base.torso),
        left_arm: slots[2]
            .or_else(|| named("LeftArmColor"))
            .unwrap_or(base.left_arm),
        right_arm: slots[3]
            .or_else(|| named("RightArmColor"))
            .unwrap_or(base.right_arm),
        left_leg: slots[4]
            .or_else(|| named("LeftLegColor"))
            .unwrap_or(base.left_leg),
        right_leg: slots[5]
            .or_else(|| named("RightLegColor"))
            .unwrap_or(base.right_leg),
    }
}

impl rbx_sim::Avatars for StudioAvatars {
    fn description(&self, user_id: i64) -> Result<WeakDom, String> {
        let user = u64::try_from(user_id).map_err(|_| format!("User {user_id} has no avatar"))?;
        let fetched = match self.online(user) {
            Ok(fetched) => fetched,
            Err(why) => self.cached(user).ok_or(why)?,
        };
        description_of(&fetched)
    }

    fn outfit(&self, outfit_id: i64) -> Result<WeakDom, String> {
        let id = u64::try_from(outfit_id).map_err(|_| format!("Outfit {outfit_id} not found"))?;
        let avatar = self.client.outfit(id).map_err(|err| err.to_string())?;
        self.learn(&avatar);
        let r15 = own_type(&avatar) == RigType::R15;
        description_of(&gather(avatar, |asset| self.download(asset, r15)))
    }

    fn character(&self, description: &WeakDom, r6: bool) -> Result<WeakDom, String> {
        let root = *description.root_refs().first().ok_or("no description")?;
        let mut avatar = self.avatar_of(description, root);
        if r6 {
            avatar.avatar_type = "R6".to_owned();
        }
        let r15 = own_type(&avatar) == RigType::R15;
        let fetched = gather(avatar, |asset| self.download(asset, r15));
        Ok(build(
            &fetched,
            self.joints,
            Some(colors_of(description, root)),
        ))
    }
}

/// The `HumanoidDescription` our rig dressed as `fetched` gets, alone in a
/// DOM.
fn description_of(fetched: &Fetched) -> Result<WeakDom, String> {
    let model = build(fetched, JointStyle::Motor6D, None);
    let rig = *model.root_refs().first().ok_or("no rig was built")?;
    let description = find(&model, rig, "Humanoid")
        .and_then(|humanoid| find(&model, humanoid, "HumanoidDescription"))
        .ok_or("the rig has no HumanoidDescription")?;
    let mut out = WeakDom::new();
    rbx_sim::players::graft(&mut out, &model, description, None);
    Ok(out)
}

fn find(dom: &WeakDom, parent: Ref, name: &str) -> Option<Ref> {
    dom.get(parent)?
        .children()
        .iter()
        .copied()
        .find(|c| dom.get(*c).is_some_and(|i| i.name() == name))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `SetAccessories` with layered clothing keeps it in `AccessoryBlob`:
    /// the character built from the description wears it.
    #[test]
    fn layered_accessories_from_set_accessories_are_worn() {
        let mut dom = WeakDom::new();
        let description = dom.new_instance("HumanoidDescription", "HumanoidDescription", None);
        let _ = dom.set_property(
            description,
            "AccessoryBlob",
            Variant::String(
                r#"[{"AssetId":7178736794,"AccessoryType":"TShirt"},{"AssetId":8516609675.0,"AccessoryType":"Jacket","Order":2}]"#
                    .into(),
            ),
        );
        let avatar = StudioAvatars::new(Client::anonymous(), JointStyle::AnimationConstraint)
            .avatar_of(&dom, description);
        let worn: Vec<(u64, u32)> = avatar
            .assets
            .iter()
            .map(|a| (a.id, a.asset_type.id))
            .collect();
        assert_eq!(worn, [(7178736794, 64), (8516609675, 67)]);
    }

    /// `HumanoidDescription.Head` (or a Head `BodyPartDescription`) asks
    /// for a dynamic head, which the R15 build swaps in; as the classic
    /// head type it was dropped and every model got the stock head.
    #[test]
    fn description_head_is_a_dynamic_head() {
        let mut dom = WeakDom::new();
        let description = dom.new_instance("HumanoidDescription", "HumanoidDescription", None);
        let _ = dom.set_property(description, "Head", Variant::Int64(128395669365885));
        let avatars = StudioAvatars::new(Client::anonymous(), JointStyle::AnimationConstraint);
        let avatar = avatars.avatar_of(&dom, description);
        let worn: Vec<(u64, u32)> = avatar
            .assets
            .iter()
            .map(|a| (a.id, a.asset_type.id))
            .collect();
        assert_eq!(worn, [(128395669365885, 79)]);

        let mut dom = WeakDom::new();
        let description = dom.new_instance("HumanoidDescription", "HumanoidDescription", None);
        let part = dom.new_instance(
            "BodyPartDescription",
            "BodyPartDescription",
            Some(description),
        );
        let _ = dom.set_property(part, "BodyPart", Variant::Enum(0));
        let _ = dom.set_property(part, "AssetId", Variant::Int64(137288379255043));
        let avatar = avatars.avatar_of(&dom, description);
        assert_eq!(avatar.assets[0].asset_type.id, 79);
    }

    /// A game that dresses a crowd asks for the same body part for every NPC:
    /// one Roblox refuses is asked for once in a run.
    #[test]
    fn a_refused_asset_is_asked_for_once() {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let root = format!("http://{}/", listener.local_addr().expect("its address"));
        let (asked, asks) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let _ = stream.read(&mut [0; 4096]);
                let _ = asked.send(());
                let _ = stream
                    .write_all(b"HTTP/1.1 401 X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
            }
        });
        let client = Client::anonymous().with_asset_delivery_roots(root.clone(), root);
        let avatars = StudioAvatars::new(client, JointStyle::AnimationConstraint);
        // An id no cache can hold.
        let id = 9_000_000_000_000_001;
        let first = avatars.ask(id, None).expect_err("refused");
        assert!(first.contains("needs signing in"), "{first}");
        assert_eq!(avatars.ask(id, None), Err(first));
        assert_eq!(asks.try_iter().count(), 1);
    }

    #[test]
    fn a_model_built_from_a_description_is_called_player() {
        let mut dom = WeakDom::new();
        let description = dom.new_instance("HumanoidDescription", "HumanoidDescription", None);
        let avatar = StudioAvatars::new(Client::anonymous(), JointStyle::AnimationConstraint)
            .avatar_of(&dom, description);
        let model = build(
            &gather(avatar, |_| Err("offline".into())),
            JointStyle::AnimationConstraint,
            None,
        );
        let root = model.root_refs()[0];
        assert_eq!(model.get(root).unwrap().name(), "Player");
    }
}
