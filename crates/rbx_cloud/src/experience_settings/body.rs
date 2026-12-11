//! The settings' shapes, what Roblox's replies turn into, and the bodies
//! an update sends.

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::error::CloudError;
use crate::universes::Visibility;

/// An experience's settings.
/// `display_name` and `description` are read-only here: Roblox mirrors them
/// from the root place, which is where they are written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExperienceSettings {
    pub display_name: String,
    pub description: String,
    pub visibility: Visibility,
    /// The maturity label as Open Cloud names it (`ALL`, `9_PLUS`, …);
    /// `None` while the experience is unrated.
    pub age_rating: Option<String>,
    pub voice_chat_enabled: bool,
    /// Communication's Enable Camera (voice's "avatar video").
    pub camera_enabled: bool,
    /// Communication's Text & Voice Chat group APIs.
    pub chat_groups_api_enabled: bool,
    /// `None` when private servers are off.
    pub private_server_price_robux: Option<u32>,
    /// Paid access: `None` when the experience is free to join.
    pub paid_access_price_robux: Option<u32>,
    pub friends_only: bool,
    pub third_party_sales: bool,
    pub third_party_teleports: bool,
    /// The experience's copy of Avatar Settings, the JSON text Studio's
    /// Avatar Settings dock saves (`engineAvatarSettings`); `"{ }"` or empty
    /// while nobody has.
    pub avatar_settings: String,
    pub desktop_enabled: bool,
    pub mobile_enabled: bool,
    pub tablet_enabled: bool,
    pub console_enabled: bool,
    pub vr_enabled: bool,
    pub root_place_id: u64,
}

/// How full Roblox packs a place's servers before starting another
/// (develop's `socialSlotType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerFill {
    /// Roblox keeps some slots free for friends joining.
    Automatic,
    /// Every slot fills.
    Maximum,
    /// This many slots stay free for friends.
    Reserve(u32),
}

/// A place's settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceSettings {
    pub display_name: String,
    pub description: String,
    pub server_size: u32,
    pub server_fill: ServerFill,
    pub allow_copying: bool,
    pub root: bool,
}

/// The experience fields to change; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExperienceUpdate {
    pub voice_chat_enabled: Option<bool>,
    pub camera_enabled: Option<bool>,
    pub chat_groups_api_enabled: Option<bool>,
    /// `Some(None)` turns private servers off.
    pub private_server_price_robux: Option<Option<u32>>,
    /// `Some(None)` makes the experience free.
    pub paid_access_price_robux: Option<Option<u32>>,
    pub friends_only: Option<bool>,
    pub third_party_sales: Option<bool>,
    pub third_party_teleports: Option<bool>,
    pub avatar_settings: Option<String>,
    pub desktop_enabled: Option<bool>,
    pub mobile_enabled: Option<bool>,
    pub tablet_enabled: Option<bool>,
    pub console_enabled: Option<bool>,
    pub vr_enabled: Option<bool>,
}

/// The place fields to change; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaceUpdate {
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub server_size: Option<u32>,
    pub server_fill: Option<ServerFill>,
    pub allow_copying: Option<bool>,
}

/// `develop` `GET v2/universes/{id}/configuration`, the fields used here.
/// Studio reads this version: unlike v1 it carries the third party
/// switches and the avatar settings.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ConfigurationRaw {
    #[serde(default)]
    allow_private_servers: bool,
    #[serde(default)]
    private_server_price: Option<u32>,
    #[serde(default)]
    playable_devices: Vec<String>,
    #[serde(default)]
    is_friends_only: bool,
    #[serde(default)]
    is_for_sale: bool,
    #[serde(default)]
    price: Option<u32>,
    #[serde(default)]
    permissions: PermissionsRaw,
    #[serde(default)]
    engine_avatar_settings: Option<String>,
}

#[derive(Deserialize, Default)]
struct PermissionsRaw {
    #[serde(rename = "IsThirdPartyPurchaseAllowed", default)]
    sales: bool,
    #[serde(rename = "IsThirdPartyTeleportAllowed", default)]
    teleports: bool,
}

/// `develop` `GET v2/places/{id}`, the fields used here.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlaceRaw {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    max_player_count: Option<u32>,
    #[serde(default)]
    social_slot_type: Option<String>,
    #[serde(default)]
    custom_social_slots_count: Option<u32>,
    #[serde(default)]
    allow_copying: bool,
    #[serde(default)]
    is_root_place: bool,
}

/// develop's device names, in the order Roblox lists them.
const DEVICES: [&str; 5] = ["Computer", "Phone", "Tablet", "Console", "VR"];

/// The experience guidelines API's maturity as Open Cloud's rating name.
pub(super) fn age_rating(answer: &Value) -> Option<String> {
    let rating = answer.pointer("/ageRecommendationDetails/summary/ageRecommendation")?;
    if rating.get("contentMaturity").and_then(Value::as_str) == Some("unrated") {
        return None;
    }
    Some(match rating.get("minimumAge").and_then(Value::as_u64)? {
        0..=8 => "ALL".to_owned(),
        age => format!("{age}_PLUS"),
    })
}

pub(super) fn parse_experience(
    universe: crate::Universe,
    config: ConfigurationRaw,
    voice: &Value,
    guidelines: &Value,
) -> ExperienceSettings {
    let on = |device: &str| config.playable_devices.iter().any(|d| d == device);
    let voice_on = |field: &str| voice.get(field).and_then(Value::as_bool).unwrap_or(false);
    ExperienceSettings {
        display_name: universe.display_name,
        description: universe.description,
        visibility: universe.visibility,
        age_rating: age_rating(guidelines),
        voice_chat_enabled: voice_on("isUniverseEnabledForVoice"),
        camera_enabled: voice_on("isUniverseEnabledForAvatarVideo"),
        chat_groups_api_enabled: voice_on("isChatGroupsApiEnabled"),
        private_server_price_robux: config
            .allow_private_servers
            .then_some(config.private_server_price)
            .flatten(),
        paid_access_price_robux: config.is_for_sale.then_some(config.price).flatten(),
        friends_only: config.is_friends_only,
        third_party_sales: config.permissions.sales,
        third_party_teleports: config.permissions.teleports,
        avatar_settings: config.engine_avatar_settings.unwrap_or_default(),
        desktop_enabled: on("Computer"),
        mobile_enabled: on("Phone"),
        tablet_enabled: on("Tablet"),
        console_enabled: on("Console"),
        vr_enabled: on("VR"),
        root_place_id: universe.root_place_id,
    }
}

pub(super) fn parse_place(value: Value) -> Result<PlaceSettings, CloudError> {
    let raw: PlaceRaw = serde_json::from_value(value)?;
    let server_fill = match raw.social_slot_type.as_deref() {
        Some("Empty") => ServerFill::Maximum,
        Some("Custom") => ServerFill::Reserve(raw.custom_social_slots_count.unwrap_or(0)),
        _ => ServerFill::Automatic,
    };
    Ok(PlaceSettings {
        display_name: raw.name,
        description: raw.description.unwrap_or_default(),
        server_size: raw.max_player_count.unwrap_or(0),
        server_fill,
        allow_copying: raw.allow_copying,
        root: raw.is_root_place,
    })
}

impl ExperienceUpdate {
    pub fn is_empty(&self) -> bool {
        *self == ExperienceUpdate::default()
    }

    /// The `PATCH v2/universes/{id}/configuration` body, `current` being the
    /// settings it changes (the device list and the third party pair go
    /// whole, as Studio sends them). `None` when only voice's switches
    /// change, which have their own routes.
    pub(crate) fn configuration(&self, current: &ExperienceSettings) -> Option<Map<String, Value>> {
        let mut body = Map::new();
        if let Some(price) = self.private_server_price_robux {
            body.insert("allowPrivateServers".into(), Value::Bool(price.is_some()));
            if let Some(price) = price {
                body.insert("privateServerPrice".into(), Value::from(price));
            }
        }
        if let Some(price) = self.paid_access_price_robux {
            body.insert("isForSale".into(), Value::Bool(price.is_some()));
            if let Some(price) = price {
                body.insert("price".into(), Value::from(price));
            }
        }
        if let Some(on) = self.friends_only {
            body.insert("isFriendsOnly".into(), Value::Bool(on));
        }
        if self.third_party_sales.is_some() || self.third_party_teleports.is_some() {
            body.insert(
                "permissions".into(),
                serde_json::json!({
                    "IsThirdPartyTeleportAllowed":
                        self.third_party_teleports.unwrap_or(current.third_party_teleports),
                    "IsThirdPartyPurchaseAllowed":
                        self.third_party_sales.unwrap_or(current.third_party_sales),
                }),
            );
        }
        if let Some(text) = &self.avatar_settings {
            body.insert("engineAvatarSettings".into(), Value::from(text.as_str()));
        }
        let devices = [
            (self.desktop_enabled, current.desktop_enabled),
            (self.mobile_enabled, current.mobile_enabled),
            (self.tablet_enabled, current.tablet_enabled),
            (self.console_enabled, current.console_enabled),
            (self.vr_enabled, current.vr_enabled),
        ];
        if devices.iter().any(|(wanted, _)| wanted.is_some()) {
            let list = DEVICES
                .iter()
                .zip(devices)
                .filter(|(_, (wanted, now))| wanted.unwrap_or(*now))
                .map(|(name, _)| Value::from(*name))
                .collect();
            body.insert("playableDevices".into(), Value::Array(list));
        }
        (!body.is_empty()).then_some(body)
    }

    /// voice.roblox.com's switches, each its own `POST {"optIn": …}`: the
    /// path after `/v1/settings/universe/` (before the id) and the value.
    pub(crate) fn voice_switches(&self) -> Vec<(&'static str, bool)> {
        [
            ("", self.voice_chat_enabled),
            ("avatarvideo/", self.camera_enabled),
            ("chat-group-api/", self.chat_groups_api_enabled),
        ]
        .into_iter()
        .filter_map(|(path, on)| Some((path, on?)))
        .collect()
    }
}

impl PlaceUpdate {
    pub fn is_empty(&self) -> bool {
        *self == PlaceUpdate::default()
    }

    /// The `PATCH v2/places/{id}` body.
    pub(crate) fn body(&self) -> Map<String, Value> {
        let mut body = Map::new();
        if let Some(v) = &self.display_name {
            body.insert("name".into(), Value::from(v.as_str()));
        }
        if let Some(v) = &self.description {
            body.insert("description".into(), Value::from(v.as_str()));
        }
        if let Some(v) = self.server_size {
            body.insert("maxPlayerCount".into(), Value::from(v));
        }
        if let Some(fill) = self.server_fill {
            let kind = match fill {
                ServerFill::Automatic => "Automatic",
                ServerFill::Maximum => "Empty",
                ServerFill::Reserve(n) => {
                    body.insert("customSocialSlotsCount".into(), Value::from(n));
                    "Custom"
                }
            };
            body.insert("socialSlotType".into(), Value::from(kind));
        }
        if let Some(on) = self.allow_copying {
            body.insert("allowCopying".into(), Value::Bool(on));
        }
        body
    }
}
