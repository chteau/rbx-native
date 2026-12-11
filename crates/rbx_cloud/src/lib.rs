//! Blocking HTTP client for the Roblox APIs a native editor needs: API key
//! introspection, universe/place metadata, public game listings, asset
//! delivery (anonymous first, Open Cloud key as fallback), model uploads, place publishing,
//! place version history, experience and place settings, experience icons, and the scope check behind the API key setup wizard,
//! Team Create's on/off switch and who is in a session (with the web sign-in),
//! Open Cloud v2 data stores (standard, ordered, and memory store sorted maps
//! and queues), a local mock Open Cloud server for them, and the scope list
//! for them. See `Client` for the entry point.

mod api_key;
mod archive;
mod asset_metadata;
mod asset_owners;
mod assets;
mod avatar;
mod client;
mod create_asset;
pub mod datastore_mock;
mod datastores;
mod error;
mod experience_access;
mod experience_media;
mod experience_settings;
mod experiences;
pub mod expiry;
mod game_icon;
mod games;
pub mod heartbeats;
mod introspect;
mod inventory;
pub mod keyring;
mod new_experience;
mod parallel;
mod places;
mod publish;
pub mod quick_login;
mod retry;
mod scopes;
mod security;
mod shared;
mod store_items;
mod team_create;
mod thumbnails;
mod toolbox;
mod universes;
mod version_history;
pub mod video;
mod web;

pub use api_key::ApiKey;
pub use archive::{set_experience_archived, universe_facts, UniverseFacts};
pub use asset_metadata::AssetMetadata;
pub use asset_owners::AssetOwners;
pub use assets::{AssetContent, AssetPresence};
pub use avatar::{AssetType, Avatar, AvatarAsset, AvatarBodyColors, AvatarEmote, AvatarScales};
pub use client::Client;
pub use create_asset::{FileContent, ModelFile};
pub use datastores::{
    validate_entry, value_bytes, DataStoreInfo, Entry, EntryRef, EntryWrite, MapItem, MapItemWrite,
    OrderedEntry, OrderedQuery, Page, QueueItem, QueueRead, Revision, SortKey, StoreRef,
    ALL_SCOPES, MAX_ATTRIBUTES_CHARS, MAX_MEMORY_KEY_CHARS, MAX_MEMORY_TTL_SECONDS,
    MAX_MEMORY_VALUE_BYTES, MAX_NAME_CHARS, MAX_ORDERED_KEY_CHARS, MAX_VALUE_BYTES,
};
pub use error::{CloudError, KeyedRefusal};
pub use experience_access::{
    experience_genre, experience_public, public_eligibility, set_experience_public,
    set_studio_api_access, studio_api_access, PublicEligibility,
};
pub use experience_media::{
    delete_experience_thumbnail, experience_icon, experience_thumbnails, upload_experience_icon,
    upload_experience_thumbnail, ExperienceIcon, Thumbnail, MAX_THUMBNAILS,
};
pub use experience_settings::{ExperienceSettings, ExperienceUpdate, PlaceSettings, PlaceUpdate};
pub use experiences::{Experience, Experiences, Group};
pub use game_icon::{GameIcon, Moderation};
pub use games::{Creator, CreatorKind, GameSummary};
pub use introspect::{KeyInfo, Scope};
pub use inventory::{InventoryAsset, InventoryPage};
pub use new_experience::{
    create_experience, creator_groups, name_experience, own_experiences, CreatedExperience,
    CreatorGroup, OwnExperience,
};
pub use places::{
    place_id_from_link, remember_universe_of_place, ExperienceCard, PlaceSummary, UserInfo,
};
pub use publish::PublishMode;
pub use retry::rate_limit_waits;
pub use scopes::{
    check as check_scopes, explain_refusal, grant, Grant, KeyReport, Permission, ScopeCheck,
    DASHBOARD_API_KEYS_URL, PERMISSIONS,
};
pub use security::{mesh_image_apis, set_mesh_image_apis_allowed, MeshImageApis};
pub use shared::{shared_experiences, SharedExperience};
pub use store_items::StoreItem;
pub use team_create::{
    collaborators, grant_access, revoke_access, set_access, set_team_create_enabled,
    team_create_enabled, team_create_enabled_many, team_create_members, universe_root_place,
    user_by_name, Access, Collaborator, SessionMember,
};
pub use toolbox::{StoreAsset, StoreCategory, StoreCreator, StorePage, StoreSearch};
pub use universes::{Owner, Universe, Visibility};
pub use version_history::{PlaceVersion, VersionPage};
