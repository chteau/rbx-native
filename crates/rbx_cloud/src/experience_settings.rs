//! The experience and place settings Game Settings reads and writes, as the
//! signed-in user, through the routes Studio's Experience Settings and the
//! Creator Hub use: develop.roblox.com's universe configuration (`v2`, GET
//! and PATCH) and place (`v2/places`), voice.roblox.com's universe switches
//! (voice, camera, chat group APIs), and the experience guidelines API's
//! maturity label. An update sends only the fields it changes, so a value
//! nobody touched is never written back; the device list and the third
//! party pair are the exceptions, sent whole as Studio sends them.

use serde_json::Value;

use crate::client::{Auth, Client};
use crate::create_asset;
use crate::error::CloudError;

mod body;
#[cfg(test)]
mod tests;

use body::{parse_experience, parse_place};
pub use body::{ExperienceSettings, ExperienceUpdate, PlaceSettings, PlaceUpdate, ServerFill};

impl Client {
    fn get_json(&self, url: &str) -> Result<Value, CloudError> {
        let response = self.get_raw(url, Auth::Session, true)?;
        create_asset::answer(url, response)
    }

    fn configuration_url(&self, universe_id: u64, version: u8) -> String {
        let path = format!("/v{version}/universes/{universe_id}/configuration");
        self.web_url("develop", &path)
    }

    /// `switch` is a [`ExperienceUpdate::voice_switches`] path: empty for
    /// the read and voice itself.
    fn voice_url(&self, universe_id: u64, switch: &str) -> String {
        self.web_url(
            "voice",
            &format!("/v1/settings/universe/{switch}{universe_id}"),
        )
    }

    fn place_url(&self, place_id: u64) -> String {
        self.web_url("develop", &format!("/v2/places/{place_id}"))
    }

    pub fn experience_settings(&self, universe_id: u64) -> Result<ExperienceSettings, CloudError> {
        let universe = self.universe(universe_id)?;
        // develop answers the v2 read "Not allowed" unless it names a place
        // of the experience, as Studio's own read does.
        let url = self.configuration_url(universe_id, 2);
        let place = universe.root_place_id.to_string();
        let response = self.get_with(&url, Auth::Session, true, |request| {
            request.header("Roblox-Place-Id", place.as_str())
        })?;
        let config = serde_json::from_value(create_asset::answer(&url, response)?)?;
        let voice = self.get_json(&self.voice_url(universe_id, ""))?;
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
        for (switch, on) in update.voice_switches() {
            let url = self.voice_url(universe_id, switch);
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
