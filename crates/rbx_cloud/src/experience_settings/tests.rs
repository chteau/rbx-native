//! Parsing and request tests over payloads seen live on the Play sandbox
//! (2026-12-11).

use super::body::*;
use super::*;
use crate::heartbeats::SessionCookie;
use crate::universes::Visibility;
use serde_json::json;

fn universe() -> crate::Universe {
    crate::Universe {
        display_name: "Obby".into(),
        description: "Jump around".into(),
        visibility: Visibility::Public,
        owner: crate::Owner::Group(5),
        root_place_id: 34,
    }
}

fn config(text: &str) -> ConfigurationRaw {
    serde_json::from_str(text).unwrap()
}

const CONFIG: &str = r#"{"allowPrivateServers":true,"privateServerPrice":25,"id":12,"name":"Obby","playableDevices":["Computer","Tablet","VR"],"isStudioAccessToApisAllowed":true,"privacyType":"Public"}"#;

#[test]
fn parses_every_field() {
    let voice = json!({"isUniverseEnabledForVoice": true});
    let rated = json!({"ageRecommendationDetails":{"summary":{"ageRecommendation":{"minimumAge":9,"contentMaturity":"mild"}}}});
    let s = parse_experience(universe(), config(CONFIG), &voice, &rated);
    assert_eq!(s.display_name, "Obby");
    assert_eq!(s.description, "Jump around");
    assert_eq!(s.visibility, Visibility::Public);
    assert_eq!(s.age_rating.as_deref(), Some("9_PLUS"));
    assert!(s.voice_chat_enabled);
    assert_eq!(s.private_server_price_robux, Some(25));
    assert!(s.desktop_enabled && !s.mobile_enabled && s.tablet_enabled);
    assert!(!s.console_enabled && s.vr_enabled);
    assert_eq!(s.root_place_id, 34);
}

#[test]
fn private_servers_off_keep_no_price() {
    let off =
        config(r#"{"allowPrivateServers":false,"privateServerPrice":100,"playableDevices":[]}"#);
    let s = parse_experience(universe(), off, &Value::Null, &Value::Null);
    assert_eq!(s.private_server_price_robux, None);
    assert!(!s.voice_chat_enabled);
    assert_eq!(s.age_rating, None);
}

#[test]
fn age_rating_mapping() {
    let rating = |age: u64, maturity: &str| {
        age_rating(
            &json!({"ageRecommendationDetails":{"summary":{"ageRecommendation":{"minimumAge":age,"contentMaturity":maturity}}}}),
        )
    };
    assert_eq!(rating(13, "unrated"), None);
    assert_eq!(rating(5, "minimal").as_deref(), Some("ALL"));
    assert_eq!(rating(13, "moderate").as_deref(), Some("13_PLUS"));
    assert_eq!(rating(17, "restricted").as_deref(), Some("17_PLUS"));
}

#[test]
fn parses_place() {
    let p = parse_place(json!({"maxPlayerCount":50,"id":91999266447328_u64,"universeId":10776694308_u64,"name":"Lobby","description":"Start here","isRootPlace":true})).unwrap();
    assert_eq!(p.display_name, "Lobby");
    assert_eq!(p.description, "Start here");
    assert_eq!(p.server_size, 50);
    assert!(p.root);
}

#[test]
fn place_defaults_missing_fields() {
    let p = parse_place(json!({"description": null})).unwrap();
    assert_eq!(p.display_name, "");
    assert_eq!(p.server_size, 0);
    assert!(!p.root);
}

#[test]
fn a_device_change_sends_the_whole_list() {
    let current = parse_experience(universe(), config(CONFIG), &Value::Null, &Value::Null);
    let update = ExperienceUpdate {
        mobile_enabled: Some(true),
        vr_enabled: Some(false),
        ..Default::default()
    };
    let body = update.configuration(&current).unwrap();
    assert_eq!(
        Value::Object(body),
        json!({"playableDevices": ["Computer", "Phone", "Tablet"]})
    );
}

#[test]
fn private_servers_on_and_off() {
    let current = parse_experience(universe(), config(CONFIG), &Value::Null, &Value::Null);
    let on = ExperienceUpdate {
        private_server_price_robux: Some(Some(10)),
        ..Default::default()
    };
    assert_eq!(
        Value::Object(on.configuration(&current).unwrap()),
        json!({"allowPrivateServers": true, "privateServerPrice": 10})
    );
    let off = ExperienceUpdate {
        private_server_price_robux: Some(None),
        ..Default::default()
    };
    assert_eq!(
        Value::Object(off.configuration(&current).unwrap()),
        json!({"allowPrivateServers": false})
    );
    let voice_only = ExperienceUpdate {
        voice_chat_enabled: Some(true),
        ..Default::default()
    };
    assert!(voice_only.configuration(&current).is_none());
    assert!(!voice_only.is_empty());
}

#[test]
fn a_place_update_names_develop_fields() {
    let update = PlaceUpdate {
        display_name: Some("Lobby".into()),
        server_size: Some(30),
        ..Default::default()
    };
    assert_eq!(
        Value::Object(update.body()),
        json!({"name": "Lobby", "maxPlayerCount": 30})
    );
    assert!(PlaceUpdate::default().is_empty());
}

#[test]
fn a_place_update_patches_develop_and_reads_the_answer() {
    let (root, served) = crate::web::serve::serve(vec![(
        200,
        "",
        r#"{"maxPlayerCount":30,"name":"Lobby","description":"","isRootPlace":false}"#,
    )]);
    let client = Client::with_session(SessionCookie::mock()).with_web_root(&root);
    let update = PlaceUpdate {
        server_size: Some(30),
        ..Default::default()
    };
    let place = client.update_place_settings(1, 2, &update).unwrap();
    assert_eq!(place.server_size, 30);
    let request = served.join().unwrap().remove(0);
    assert!(
        request.starts_with("PATCH /develop/v2/places/2 "),
        "{request}"
    );
    assert!(request.ends_with(r#"{"maxPlayerCount":30}"#), "{request}");
}

const CONFIG_V2: &str = r#"{"allowPrivateServers":false,"isForSale":true,"price":25,"isFriendsOnly":false,"permissions":{"IsThirdPartyTeleportAllowed":true,"IsThirdPartyPurchaseAllowed":false},"engineAvatarSettings":"{ }","playableDevices":["Computer"]}"#;

#[test]
fn parses_the_v2_fields_and_voice_switches() {
    let voice = json!({"isUniverseEnabledForVoice": false, "isUniverseEnabledForAvatarVideo": true, "isChatGroupsApiEnabled": true});
    let s = parse_experience(universe(), config(CONFIG_V2), &voice, &Value::Null);
    assert!(!s.voice_chat_enabled && s.camera_enabled && s.chat_groups_api_enabled);
    assert_eq!(s.paid_access_price_robux, Some(25));
    assert!(s.third_party_teleports && !s.third_party_sales);
    assert_eq!(s.avatar_settings, "{ }");
    assert!(!s.friends_only);
}

#[test]
fn one_third_party_switch_sends_the_pair() {
    let current = parse_experience(universe(), config(CONFIG_V2), &Value::Null, &Value::Null);
    let update = ExperienceUpdate {
        third_party_sales: Some(true),
        ..Default::default()
    };
    assert_eq!(
        Value::Object(update.configuration(&current).unwrap()),
        json!({"permissions": {"IsThirdPartyTeleportAllowed": true, "IsThirdPartyPurchaseAllowed": true}})
    );
}

#[test]
fn paid_access_and_avatar_settings_bodies() {
    let current = parse_experience(universe(), config(CONFIG_V2), &Value::Null, &Value::Null);
    let free = ExperienceUpdate {
        paid_access_price_robux: Some(None),
        avatar_settings: Some(r#"{"version":3}"#.into()),
        ..Default::default()
    };
    assert_eq!(
        Value::Object(free.configuration(&current).unwrap()),
        json!({"isForSale": false, "engineAvatarSettings": "{\"version\":3}"})
    );
    let paid = ExperienceUpdate {
        paid_access_price_robux: Some(Some(100)),
        ..Default::default()
    };
    assert_eq!(
        Value::Object(paid.configuration(&current).unwrap()),
        json!({"isForSale": true, "price": 100})
    );
}

#[test]
fn camera_and_chat_groups_have_their_own_routes() {
    let update = ExperienceUpdate {
        camera_enabled: Some(false),
        chat_groups_api_enabled: Some(true),
        ..Default::default()
    };
    assert_eq!(
        update.voice_switches(),
        [("avatarvideo/", false), ("chat-group-api/", true)]
    );
}

#[test]
fn server_fill_and_copying_bodies() {
    let body = |fill| {
        Value::Object(
            PlaceUpdate {
                server_fill: Some(fill),
                ..Default::default()
            }
            .body(),
        )
    };
    assert_eq!(
        body(ServerFill::Automatic),
        json!({"socialSlotType": "Automatic"})
    );
    assert_eq!(
        body(ServerFill::Maximum),
        json!({"socialSlotType": "Empty"})
    );
    assert_eq!(
        body(ServerFill::Reserve(7)),
        json!({"socialSlotType": "Custom", "customSocialSlotsCount": 7})
    );
    let copy = PlaceUpdate {
        allow_copying: Some(true),
        ..Default::default()
    };
    assert_eq!(Value::Object(copy.body()), json!({"allowCopying": true}));
    let place = parse_place(json!({"name":"P","description":"","maxPlayerCount":30,"socialSlotType":"Custom","customSocialSlotsCount":4,"allowCopying":true,"isRootPlace":true})).unwrap();
    assert_eq!(place.server_fill, ServerFill::Reserve(4));
    assert!(place.allow_copying);
}
