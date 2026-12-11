//! The experience and place settings Game Settings reads and writes, as the
//! signed-in user, through the routes Creator Hub uses: develop.roblox.com's
//! universe configuration (`GET v1`, `PATCH v2`) and place (`v2/places`),
//! voice.roblox.com's universe voice switch, and the experience guidelines
//! API's maturity label. An update sends only the fields it changes, so a
//! value nobody touched is never written back; the device list is the one
//! exception, sent whole as Roblox stores it.

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::client::{Auth, Client};
use crate::create_asset;
use crate::error::CloudError;
use crate::universes::Visibility;

#[cfg(test)]
mod tests;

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
    /// `None` when private servers are off.
    pub private_server_price_robux: Option<u32>,
    pub desktop_enabled: bool,
    pub mobile_enabled: bool,
    pub tablet_enabled: bool,
    pub console_enabled: bool,
    pub vr_enabled: bool,
    pub root_place_id: u64,
}

/// A place's settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceSettings {
    pub display_name: String,
    pub description: String,
    pub server_size: u32,
    pub root: bool,
}

/// The experience fields to change; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExperienceUpdate {
    pub voice_chat_enabled: Option<bool>,
    /// `Some(None)` turns private servers off.
    pub private_server_price_robux: Option<Option<u32>>,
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
}

/// `develop` `GET v1/universes/{id}/configuration`, the fields used here.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConfigurationRaw {
    #[serde(default)]
    allow_private_servers: bool,
    #[serde(default)]
    private_server_price: Option<u32>,
    #[serde(default)]
    playable_devices: Vec<String>,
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
    is_root_place: bool,
}

/// develop's device names, in the order Roblox lists them.
const DEVICES: [&str; 5] = ["Computer", "Phone", "Tablet", "Console", "VR"];

/// The experience guidelines API's maturity as Open Cloud's rating name.
fn age_rating(answer: &Value) -> Option<String> {
    let rating = answer.pointer("/ageRecommendationDetails/summary/ageRecommendation")?;
    if rating.get("contentMaturity").and_then(Value::as_str) == Some("unrated") {
        return None;
    }
    Some(match rating.get("minimumAge").and_then(Value::as_u64)? {
        0..=8 => "ALL".to_owned(),
        age => format!("{age}_PLUS"),
    })
}

pub(crate) fn parse_experience(
    universe: crate::Universe,
    config: ConfigurationRaw,
    voice: &Value,
    guidelines: &Value,
) -> ExperienceSettings {
    let on = |device: &str| config.playable_devices.iter().any(|d| d == device);
    ExperienceSettings {
        display_name: universe.display_name,
        description: universe.description,
        visibility: universe.visibility,
        age_rating: age_rating(guidelines),
        voice_chat_enabled: voice
            .get("isUniverseEnabledForVoice")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        private_server_price_robux: config
            .allow_private_servers
            .then_some(config.private_server_price)
            .flatten(),
        desktop_enabled: on("Computer"),
        mobile_enabled: on("Phone"),
        tablet_enabled: on("Tablet"),
        console_enabled: on("Console"),
        vr_enabled: on("VR"),
        root_place_id: universe.root_place_id,
    }
}

fn parse_place(value: Value) -> Result<PlaceSettings, CloudError> {
    let raw: PlaceRaw = serde_json::from_value(value)?;
    Ok(PlaceSettings {
        display_name: raw.name,
        description: raw.description.unwrap_or_default(),
        server_size: raw.max_player_count.unwrap_or(0),
        root: raw.is_root_place,
    })
}

impl ExperienceUpdate {
    pub fn is_empty(&self) -> bool {
        *self == ExperienceUpdate::default()
    }

    /// The `PATCH v2/universes/{id}/configuration` body, `current` being the
    /// settings it changes (the device list goes whole). `None` when only
    /// voice changes, which has its own route.
    pub(crate) fn configuration(&self, current: &ExperienceSettings) -> Option<Map<String, Value>> {
        let mut body = Map::new();
        if let Some(price) = self.private_server_price_robux {
            body.insert("allowPrivateServers".into(), Value::Bool(price.is_some()));
            if let Some(price) = price {
                body.insert("privateServerPrice".into(), Value::from(price));
            }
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
        body
    }
}

impl Client {
    fn get_json(&self, url: &str) -> Result<Value, CloudError> {
        let response = self.get_raw(url, Auth::Session, true)?;
        create_asset::answer(url, response)
    }

    fn configuration_url(&self, universe_id: u64, version: u8) -> String {
        let path = format!("/v{version}/universes/{universe_id}/configuration");
        self.web_url("develop", &path)
    }

    fn voice_url(&self, universe_id: u64) -> String {
        self.web_url("voice", &format!("/v1/settings/universe/{universe_id}"))
    }

    fn place_url(&self, place_id: u64) -> String {
        self.web_url("develop", &format!("/v2/places/{place_id}"))
    }

    pub fn experience_settings(&self, universe_id: u64) -> Result<ExperienceSettings, CloudError> {
        let universe = self.universe(universe_id)?;
        let config =
            serde_json::from_value(self.get_json(&self.configuration_url(universe_id, 1))?)?;
        let voice = self.get_json(&self.voice_url(universe_id))?;
        // The maturity label is an extra: an experience it can't be read
        // for still opens its settings.
        let url = self.apis_url(GUIDELINES_PATH);
        let guidelines = self
            .post_json_raw(
                &url,
                Auth::Session,
                &serde_json::json!({ "universeId": universe_id.to_string() }),
            )
            .and_then(|response| create_asset::answer(&url, response))
            .unwrap_or(Value::Null);
        Ok(parse_experience(universe, config, &voice, &guidelines))
    }

    /// Writes `update` and returns the settings as Roblox now has them. An
    /// empty update is not sent: it reads instead.
    pub fn update_experience_settings(
        &self,
        universe_id: u64,
        update: &ExperienceUpdate,
    ) -> Result<ExperienceSettings, CloudError> {
        let current = self.experience_settings(universe_id)?;
        if let Some(body) = update.configuration(&current) {
            let url = self.configuration_url(universe_id, 2);
            create_asset::answer(&url, self.patch_json_raw(&url, Auth::Session, &body)?)?;
        }
        if let Some(on) = update.voice_chat_enabled {
            let url = self.voice_url(universe_id);
            let body = serde_json::json!({ "optIn": on });
            create_asset::answer(&url, self.post_json_raw(&url, Auth::Session, &body)?)?;
        }
        if update.is_empty() {
            return Ok(current);
        }
        self.experience_settings(universe_id)
    }

    pub fn place_settings(
        &self,
        _universe_id: u64,
        place_id: u64,
    ) -> Result<PlaceSettings, CloudError> {
        parse_place(self.get_json(&self.place_url(place_id))?)
    }

    /// Writes `update` and returns the place as Roblox now has it (the
    /// PATCH answers with the whole place). An empty update is not sent: it
    /// reads instead.
    pub fn update_place_settings(
        &self,
        universe_id: u64,
        place_id: u64,
        update: &PlaceUpdate,
    ) -> Result<PlaceSettings, CloudError> {
        if update.is_empty() {
            return self.place_settings(universe_id, place_id);
        }
        let url = self.place_url(place_id);
        let response = self.patch_json_raw(&url, Auth::Session, &update.body())?;
        parse_place(create_asset::answer(&url, response)?)
    }
}

const GUIDELINES_PATH: &str =
    "/experience-guidelines-api/experience-guidelines/get-age-recommendation";
