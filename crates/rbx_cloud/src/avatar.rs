//! `GET avatar.roblox.com/v1/users/{id}/avatar`: what a user wears and how
//! their body is scaled. Public and anonymous, so it needs no key and no
//! cookie, only the user id.

use serde::{Deserialize, Serialize};

use crate::client::{Auth, Client};
use crate::error::{self, CloudError};

/// One worn asset; `asset_type_id` is Roblox's `AssetType` number (8 Hat,
/// 11 Shirt, 12 Pants, 27-31 body parts, 41-47 accessories, 79 DynamicHead).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct AvatarAsset {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "assetType")]
    pub asset_type: AssetType,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct AssetType {
    pub id: u32,
    #[serde(default)]
    pub name: String,
}

/// The six avatar scale sliders, as Roblox stores them.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct AvatarScales {
    pub height: f64,
    pub width: f64,
    pub head: f64,
    pub depth: f64,
    pub proportion: f64,
    #[serde(rename = "bodyType")]
    pub body_type: f64,
}

/// BrickColor numbers per body part.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct AvatarBodyColors {
    #[serde(rename = "headColorId")]
    pub head: u32,
    #[serde(rename = "torsoColorId")]
    pub torso: u32,
    #[serde(rename = "rightArmColorId")]
    pub right_arm: u32,
    #[serde(rename = "leftArmColorId")]
    pub left_arm: u32,
    #[serde(rename = "rightLegColorId")]
    pub right_leg: u32,
    #[serde(rename = "leftLegColorId")]
    pub left_leg: u32,
}

/// An emote equipped in one of the emotes menu's eight slots.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct AvatarEmote {
    #[serde(rename = "assetId")]
    pub asset_id: u64,
    #[serde(rename = "assetName", default)]
    pub name: String,
    /// The slot, 1 to 8.
    pub position: u32,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Avatar {
    /// `scale` in an outfit's details.
    #[serde(alias = "scale")]
    pub scales: AvatarScales,
    /// "R15" or "R6".
    #[serde(rename = "playerAvatarType")]
    pub avatar_type: String,
    #[serde(rename = "bodyColors")]
    pub body_colors: AvatarBodyColors,
    #[serde(default)]
    pub assets: Vec<AvatarAsset>,
    /// The equipped emotes (an outfit has none).
    #[serde(default)]
    pub emotes: Vec<AvatarEmote>,
}

impl Avatar {
    /// Parses the endpoint's JSON body (also the mock file's format).
    pub fn from_json(body: &[u8]) -> Result<Avatar, CloudError> {
        Ok(serde_json::from_slice(body)?)
    }
}

impl Client {
    pub fn avatar(&self, user_id: u64) -> Result<Avatar, CloudError> {
        self.avatar_at(&format!(
            "https://avatar.roblox.com/v1/users/{user_id}/avatar"
        ))
    }

    /// A saved outfit's (or a bundle's) avatar.
    pub fn outfit(&self, outfit_id: u64) -> Result<Avatar, CloudError> {
        self.avatar_at(&format!(
            "https://avatar.roblox.com/v1/outfits/{outfit_id}/details"
        ))
    }

    fn avatar_at(&self, url: &str) -> Result<Avatar, CloudError> {
        let url = url.to_owned();
        let response = self.get_raw(&url, Auth::Anonymous, true)?;
        if !(200..300).contains(&response.status) {
            return Err(error::error_for_status(
                &url,
                response.status,
                &response.headers,
            ));
        }
        Avatar::from_json(&response.body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &[u8] = br#"{"scales":{"height":1.0,"width":1.0,"head":1.0,"depth":0.9,"proportion":0.0,"bodyType":0.0},"playerAvatarType":"R15","bodyColors":{"headColorId":24,"torsoColorId":23,"rightArmColorId":24,"leftArmColorId":24,"rightLegColorId":119,"leftLegColorId":119},"assets":[{"id":1028606,"name":"Red Baseball Cap","assetType":{"id":8,"name":"Hat"},"currentVersionId":1},{"id":144076358,"name":"Shirt","assetType":{"id":11,"name":"Shirt"},"currentVersionId":2}],"defaultShirtApplied":false,"emotes":[]}"#;

    #[test]
    fn parses_a_real_shaped_response() {
        let avatar = Avatar::from_json(BODY).unwrap();
        assert_eq!(avatar.avatar_type, "R15");
        assert_eq!(avatar.scales.depth, 0.9);
        assert_eq!(avatar.body_colors.right_leg, 119);
        assert_eq!(avatar.assets.len(), 2);
        assert_eq!(avatar.assets[0].asset_type.id, 8);
        assert!(avatar.emotes.is_empty());
    }

    #[test]
    fn reads_the_equipped_emotes() {
        let body = br#"{"scales":{"height":1.0,"width":1.0,"head":1.0,"depth":1.0,"proportion":0.0,"bodyType":0.0},"playerAvatarType":"R15","bodyColors":{"headColorId":24,"torsoColorId":23,"rightArmColorId":24,"leftArmColorId":24,"rightLegColorId":119,"leftLegColorId":119},"assets":[],"emotes":[{"assetId":82026568595380,"assetName":"Tyranno","position":1},{"assetId":76976190923828,"assetName":"HAKKEN","position":2}]}"#;
        let avatar = Avatar::from_json(body).unwrap();
        assert_eq!(avatar.emotes.len(), 2);
        assert_eq!(avatar.emotes[1].name, "HAKKEN");
        assert_eq!(avatar.emotes[1].position, 2);
        assert_eq!(avatar.emotes[0].asset_id, 82026568595380);
    }

    #[test]
    fn rejects_a_body_without_scales() {
        assert!(Avatar::from_json(br#"{"playerAvatarType":"R6"}"#).is_err());
    }
}
