//! Every setting the window shows, and where each one lives. Real Studio's
//! Experience Settings (creator-docs: `projects/index.md` names the tabs,
//! `chat/voice-chat.md`, `cloud-services/http-service.md`,
//! `studio/avatar-settings.md` and the place guides name their fields)
//! writes them to Roblox as the signed-in user, and so does this one, on
//! the same routes (see `rbx_cloud::experience_settings`). Each field is
//! one of three kinds, and the window says which:
//!
//! - [`CloudField`]: read from and saved to the live experience. The
//!   lists (languages, passes and products) are the same kind, kept in
//!   `lists` because they aren't single values.
//! - [`LocalField`]: an instance property in the open place file, saved
//!   with the file, Studio's dialog writes the same property, but here it
//!   reaches Roblox only when the place is published.
//! - [`Unreachable`]: listed with the reason, never pretended to.

/// The window's pages, in the order `projects/index.md` lists them, then
/// the two the dialog also has (Security, Places).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Tab {
    BasicInfo,
    Communication,
    Permissions,
    Monetization,
    Localization,
    Avatar,
    Security,
    Places,
}

impl Tab {
    pub(super) const ALL: [Tab; 8] = [
        Tab::BasicInfo,
        Tab::Communication,
        Tab::Permissions,
        Tab::Monetization,
        Tab::Localization,
        Tab::Avatar,
        Tab::Security,
        Tab::Places,
    ];

    pub(super) fn title(self) -> &'static str {
        match self {
            Tab::BasicInfo => t!("gamesettings-tab-basic-info"),
            Tab::Communication => t!("gamesettings-tab-communication"),
            Tab::Permissions => t!("gamesettings-tab-permissions"),
            Tab::Monetization => t!("gamesettings-tab-monetization"),
            Tab::Localization => t!("gamesettings-tab-localization"),
            Tab::Avatar => t!("gamesettings-tab-avatar"),
            Tab::Security => t!("gamesettings-tab-security"),
            Tab::Places => t!("gamesettings-tab-places"),
        }
    }

    /// A Lucide glyph's file name, for the sidebar.
    pub(super) fn glyph(self) -> &'static str {
        match self {
            Tab::BasicInfo => "info",
            Tab::Communication => "mic",
            Tab::Permissions => "users",
            Tab::Monetization => "coins",
            Tab::Localization => "languages",
            Tab::Avatar => "person-standing",
            Tab::Security => "shield",
            Tab::Places => "map",
        }
    }

    pub(super) fn subtitle(self) -> &'static str {
        match self {
            Tab::BasicInfo => t!("gamesettings-tab-basic-info-subtitle"),
            Tab::Communication => t!("gamesettings-tab-communication-subtitle"),
            Tab::Permissions => t!("gamesettings-tab-permissions-subtitle"),
            Tab::Monetization => t!("gamesettings-tab-monetization-subtitle"),
            Tab::Localization => t!("gamesettings-tab-localization-subtitle"),
            Tab::Avatar => t!("gamesettings-tab-avatar-subtitle"),
            Tab::Security => t!("gamesettings-tab-security-subtitle"),
            Tab::Places => t!("gamesettings-tab-places-subtitle"),
        }
    }
}

/// A setting on the live experience, through the Roblox sign-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum CloudField {
    /// The root place's `displayName`, which Roblox mirrors as the
    /// experience's.
    Name,
    /// The root place's `description`, mirrored the same way.
    Description,
    AgeRating,
    Desktop,
    Mobile,
    Tablet,
    Console,
    Vr,
    VoiceChat,
    Camera,
    ChatGroups,
    Visibility,
    PrivateServers,
    PaidAccess,
    /// The experience's copy of Avatar Settings.
    LiveAvatar,
    ThirdPartySales,
    ThirdPartyTeleports,
    PlaceName,
    PlaceDescription,
    ServerSize,
    ServerFill,
    AllowCopying,
}

impl CloudField {
    pub(super) const ALL: [CloudField; 22] = [
        CloudField::Name,
        CloudField::Description,
        CloudField::AgeRating,
        CloudField::Desktop,
        CloudField::Mobile,
        CloudField::Tablet,
        CloudField::Console,
        CloudField::Vr,
        CloudField::VoiceChat,
        CloudField::Camera,
        CloudField::ChatGroups,
        CloudField::Visibility,
        CloudField::PrivateServers,
        CloudField::PaidAccess,
        CloudField::LiveAvatar,
        CloudField::ThirdPartySales,
        CloudField::ThirdPartyTeleports,
        CloudField::PlaceName,
        CloudField::PlaceDescription,
        CloudField::ServerSize,
        CloudField::ServerFill,
        CloudField::AllowCopying,
    ];

    pub(super) fn tab(self) -> Tab {
        match self {
            CloudField::Name
            | CloudField::Description
            | CloudField::AgeRating
            | CloudField::Desktop
            | CloudField::Mobile
            | CloudField::Tablet
            | CloudField::Console
            | CloudField::Vr => Tab::BasicInfo,
            CloudField::VoiceChat | CloudField::Camera | CloudField::ChatGroups => {
                Tab::Communication
            }
            CloudField::Visibility => Tab::Permissions,
            CloudField::PrivateServers | CloudField::PaidAccess => Tab::Monetization,
            CloudField::LiveAvatar => Tab::Avatar,
            CloudField::ThirdPartySales | CloudField::ThirdPartyTeleports => Tab::Security,
            CloudField::PlaceName
            | CloudField::PlaceDescription
            | CloudField::ServerSize
            | CloudField::ServerFill
            | CloudField::AllowCopying => Tab::Places,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            CloudField::Name => t!("gamesettings-field-name"),
            CloudField::Description => t!("gamesettings-field-description"),
            CloudField::AgeRating => t!("gamesettings-field-age-rating"),
            CloudField::Desktop => t!("gamesettings-field-desktop"),
            CloudField::Mobile => t!("gamesettings-field-mobile"),
            CloudField::Tablet => t!("gamesettings-field-tablet"),
            CloudField::Console => t!("gamesettings-field-console"),
            CloudField::Vr => t!("gamesettings-field-vr"),
            CloudField::VoiceChat => t!("gamesettings-field-voice-chat"),
            CloudField::Camera => t!("gamesettings5-camera"),
            CloudField::ChatGroups => t!("gamesettings5-chat-groups"),
            CloudField::Visibility => t!("gamesettings-field-visibility"),
            CloudField::PrivateServers => t!("gamesettings-field-private-servers"),
            CloudField::PaidAccess => t!("gamesettings5-paid-access"),
            CloudField::LiveAvatar => t!("gamesettings5-live-avatar"),
            CloudField::ThirdPartySales => t!("gamesettings5-third-party-sales"),
            CloudField::ThirdPartyTeleports => t!("gamesettings5-third-party-teleports"),
            CloudField::ServerFill => t!("gamesettings5-server-fill"),
            CloudField::AllowCopying => t!("gamesettings5-allow-copying"),
            CloudField::PlaceName => t!("gamesettings-field-place-name"),
            CloudField::PlaceDescription => t!("gamesettings-field-place-description"),
            CloudField::ServerSize => t!("gamesettings-field-server-size"),
        }
    }

    pub(super) fn description(self) -> &'static str {
        match self {
            CloudField::Name | CloudField::Description => t!("gamesettings-field-name-describe"),
            CloudField::AgeRating => t!("gamesettings-field-age-rating-describe"),
            CloudField::Desktop
            | CloudField::Mobile
            | CloudField::Tablet
            | CloudField::Console
            | CloudField::Vr => t!("gamesettings-field-device-describe"),
            CloudField::VoiceChat => t!("gamesettings-field-voice-chat-describe"),
            CloudField::Camera => t!("gamesettings5-camera-describe"),
            CloudField::ChatGroups => t!("gamesettings5-chat-groups-describe"),
            CloudField::Visibility => t!("gamesettings-field-visibility-describe"),
            CloudField::PrivateServers => t!("gamesettings-field-private-servers-describe"),
            CloudField::PaidAccess => t!("gamesettings5-paid-access-describe"),
            CloudField::LiveAvatar => t!("gamesettings5-live-avatar-describe"),
            CloudField::ThirdPartySales => t!("gamesettings5-third-party-sales-describe"),
            CloudField::ThirdPartyTeleports => t!("gamesettings5-third-party-teleports-describe"),
            CloudField::ServerFill => t!("gamesettings5-server-fill-describe"),
            CloudField::AllowCopying => t!("gamesettings5-allow-copying-describe"),
            CloudField::PlaceName | CloudField::PlaceDescription => {
                t!("gamesettings-field-place-text-describe")
            }
            CloudField::ServerSize => t!("gamesettings-field-server-size-describe"),
        }
    }

    /// Shown, never edited: the maturity label comes from the Creator Hub's
    /// questionnaire, and signed in, Playability's switch edits visibility.
    pub(super) fn read_only(self) -> bool {
        matches!(self, CloudField::AgeRating | CloudField::Visibility)
    }
}

mod place;

pub(super) use place::{LocalField, LocalKind, LOCAL_FIELDS, UNREACHABLE};
