//! Resolution, caching and decoding of assets referenced by Roblox place
//! files (`rbxassetid://`, `rbxasset://`, legacy `roblox.com` URLs, ...).
//!
//! Entry points: [`AssetRef::parse`], [`sniff`], [`AssetCache`] and
//! [`AssetResolver`]. This crate never talks to the Roblox asset API itself,
//! [`AssetFetcher`] is the seam a real network client (elsewhere, backed by
//! `rbx_cloud`) plugs into.

mod asset_ref;
pub mod beside;
pub mod builtin;
mod cache;
mod dds;
mod decode;
mod error;
mod legacy;
mod local_install;
mod native;
pub mod refs;
mod resolver;
pub mod sealed;
mod sniff;
mod sober;

pub use asset_ref::AssetRef;
pub use cache::{cache_root, may_be_had, out_of_reach, AssetCache};
pub use decode::{decode_image, image_dimensions, wrapped_image};
pub use error::{AssetError, AssetRefError, CacheError, FetchError};
pub use native::NativeContent;
pub use resolver::{is_roblox_upload, Asset, AssetFetcher, AssetResolver, MemoryFetcher};
pub use sniff::{sniff, AssetKind};
pub use sober::{Sober, SoberError};
