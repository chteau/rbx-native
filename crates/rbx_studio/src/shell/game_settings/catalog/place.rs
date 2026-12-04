//! The settings that aren't on the live experience: the instance
//! properties of the open place file ([`LocalField`]) and the ones Open
//! Cloud can't reach at all ([`Unreachable`]), each with the reason.

use super::Tab;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::shell::game_settings) enum LocalKind {
    Bool,
    Float {
        min: f32,
        max: f32,
    },
    /// The reflection database's enum of that name.
    Enum(&'static str),
}

/// An instance property of a service in the open place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::shell::game_settings) struct LocalField {
    pub(in crate::shell::game_settings) tab: Tab,
    pub(in crate::shell::game_settings) class: &'static str,
    pub(in crate::shell::game_settings) property: &'static str,
    pub(in crate::shell::game_settings) label: &'static str,
    pub(in crate::shell::game_settings) description: &'static str,
    pub(in crate::shell::game_settings) kind: LocalKind,
}

const fn local(
    tab: Tab,
    class: &'static str,
    property: &'static str,
    label: &'static str,
    description: &'static str,
    kind: LocalKind,
) -> LocalField {
    LocalField {
        tab,
        class,
        property,
        label,
        description,
        kind,
    }
}

pub(in crate::shell::game_settings) const LOCAL_FIELDS: &[LocalField] = &[
    local(
        Tab::Communication,
        "VoiceChatService",
        "EnableDefaultVoice",
        key!("gamesettings2-default-voice"),
        key!("gamesettings2-default-voice-describe"),
        LocalKind::Bool,
    ),
    local(
        Tab::Communication,
        "VoiceChatService",
        "UseAudioApi",
        key!("gamesettings2-audio-api"),
        key!("gamesettings2-audio-api-describe"),
        LocalKind::Enum("AudioApiRollout"),
    ),
    local(
        Tab::Communication,
        "VoiceChatService",
        "DefaultDistanceAttenuation",
        key!("gamesettings2-attenuation"),
        key!("gamesettings2-attenuation-describe"),
        LocalKind::Enum("VoiceChatDistanceAttenuationType"),
    ),
    local(
        Tab::Permissions,
        "Players",
        "BanningEnabled",
        key!("gamesettings2-ban-api"),
        key!("gamesettings2-ban-api-describe"),
        LocalKind::Bool,
    ),
    local(
        Tab::Avatar,
        "StarterPlayer",
        "GameSettingsAvatar",
        key!("gamesettings2-avatar-type"),
        key!("gamesettings2-avatar-type-describe"),
        LocalKind::Enum("GameAvatarType"),
    ),
    local(
        Tab::Avatar,
        "StarterPlayer",
        "GameSettingsR15Collision",
        key!("gamesettings2-collision"),
        key!("gamesettings2-collision-describe"),
        LocalKind::Enum("R15CollisionType"),
    ),
    local(
        Tab::Avatar,
        "StarterPlayer",
        "LoadCharacterAppearance",
        key!("gamesettings2-appearance"),
        key!("gamesettings2-appearance-describe"),
        LocalKind::Bool,
    ),
    local(
        Tab::Avatar,
        "StarterPlayer",
        "LoadCharacterLayeredClothing",
        key!("gamesettings2-layered-clothing"),
        key!("gamesettings2-layered-clothing-describe"),
        LocalKind::Enum("LoadCharacterLayeredClothing"),
    ),
    local(
        Tab::Avatar,
        "StarterPlayer",
        "EnableDynamicHeads",
        key!("gamesettings2-dynamic-heads"),
        key!("gamesettings2-dynamic-heads-describe"),
        LocalKind::Enum("LoadDynamicHeads"),
    ),
    local(
        Tab::Avatar,
        "StarterPlayer",
        "UserEmotesEnabled",
        key!("gamesettings2-emotes"),
        key!("gamesettings2-emotes-describe"),
        LocalKind::Bool,
    ),
    local(
        Tab::Avatar,
        "Players",
        "CharacterAutoLoads",
        key!("gamesettings2-auto-load"),
        key!("gamesettings2-auto-load-describe"),
        LocalKind::Bool,
    ),
    local(
        Tab::Avatar,
        "Players",
        "RespawnTime",
        key!("gamesettings2-respawn-time"),
        key!("gamesettings2-respawn-time-describe"),
        LocalKind::Float {
            min: 0.,
            max: 3600.,
        },
    ),
    local(
        Tab::Security,
        "HttpService",
        "HttpEnabled",
        key!("gamesettings2-http"),
        key!("gamesettings2-http-describe"),
        LocalKind::Bool,
    ),
    local(
        Tab::Security,
        "AssetService",
        "AllowInsertFreeAssets",
        key!("gamesettings2-third-party-assets"),
        key!("gamesettings2-third-party-assets-describe"),
        LocalKind::Bool,
    ),
];

/// A setting the real dialog has that this one can't reach, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::shell::game_settings) struct Unreachable {
    pub(in crate::shell::game_settings) tab: Tab,
    pub(in crate::shell::game_settings) label: &'static str,
    pub(in crate::shell::game_settings) reason: &'static str,
}

const NO_FIELD: &str = key!("gamesettings2-reason-no-field");
const COOKIE_ONLY: &str = key!("gamesettings2-reason-cookie-only");

pub(in crate::shell::game_settings) const UNREACHABLE: &[Unreachable] = &[
    Unreachable {
        tab: Tab::Communication,
        label: key!("gamesettings2-camera"),
        reason: NO_FIELD,
    },
    Unreachable {
        tab: Tab::Communication,
        label: key!("gamesettings2-microphone"),
        reason: NO_FIELD,
    },
    Unreachable {
        tab: Tab::Communication,
        label: key!("gamesettings2-groups-apis"),
        reason: NO_FIELD,
    },
    Unreachable {
        tab: Tab::Permissions,
        label: key!("gamesettings2-collaborators"),
        reason: key!("gamesettings2-collaborators-reason"),
    },
    Unreachable {
        tab: Tab::Permissions,
        label: key!("gamesettings2-friends-only"),
        reason: COOKIE_ONLY,
    },
    Unreachable {
        tab: Tab::Monetization,
        label: key!("gamesettings2-paid-access"),
        reason: COOKIE_ONLY,
    },
    Unreachable {
        tab: Tab::Monetization,
        label: key!("gamesettings2-passes"),
        reason: key!("gamesettings2-passes-reason"),
    },
    Unreachable {
        tab: Tab::Localization,
        label: key!("gamesettings2-languages"),
        reason: key!("gamesettings2-languages-reason"),
    },
    Unreachable {
        tab: Tab::Localization,
        label: key!("gamesettings2-translation"),
        reason: key!("gamesettings2-translation-reason"),
    },
    Unreachable {
        tab: Tab::Avatar,
        label: key!("gamesettings2-live-avatar"),
        reason: key!("gamesettings2-live-avatar-reason"),
    },
    Unreachable {
        tab: Tab::Security,
        label: key!("gamesettings2-third-party-sales"),
        reason: NO_FIELD,
    },
    Unreachable {
        tab: Tab::Places,
        label: key!("gamesettings2-server-fill"),
        reason: COOKIE_ONLY,
    },
];
