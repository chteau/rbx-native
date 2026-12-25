//! Roblox class and property metadata.
//!
//! Provides reflection information about Roblox classes, properties, and enums,
//! parsed from embedded JSON schema.

mod class;
mod content_id;
mod database;
mod defaults;
#[cfg(feature = "embedded-dump")]
mod embedded;
mod enums;
mod error;
mod member;
mod memo;
mod overlay;
mod parse;
mod stored;

pub use class::{
    ClassDescriptor, FunctionDescriptor, MemberDescriptor, ParameterDescriptor, PropertyDescriptor,
};
pub use content_id::TwinPair;
pub use database::ReflectionDatabase;
#[cfg(feature = "embedded-dump")]
pub use embedded::ActiveDump;
pub use enums::EnumDescriptor;
pub use error::ReflectionError;
pub use member::Member;
pub use overlay::MergeReport;
