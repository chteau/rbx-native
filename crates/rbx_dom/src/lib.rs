//! In-memory DOM representation of a Roblox instance tree.
//!
//! Provides a weak reference-based tree structure that maps directly onto
//! the binary file format without circular strong references.

pub mod attributes;
mod brick_color;
mod change;
pub mod diff;
mod dom;
pub mod editable;
mod error;
mod instance;
pub mod merge;
mod prop_name;
mod properties;
mod ref_map;
mod reference;
pub mod rotation;
pub mod style;
pub mod twin;
mod variant;

pub use brick_color::{BrickColor, DEFAULT_NUMBER as DEFAULT_BRICK_COLOR};
pub use change::Change;
pub use dom::{Snapshot, WeakDom};
pub use error::DomError;
pub use instance::Instance;
pub use prop_name::PropName;
pub use properties::{read_columns, PropKey, Properties};
pub use reference::Ref;
pub use variant::{
    Axes, Blob, CFrameData, Color3Data, ColorSequence, ColorSequenceKeypoint, Content, Faces, Font,
    FontStyle, NumberRange, NumberSequence, NumberSequenceKeypoint, PhysicalProperties, Rect, UDim,
    UDim2, UniqueId, Variant, Vector2Data, Vector3Data, FONT_UNKNOWN,
};
