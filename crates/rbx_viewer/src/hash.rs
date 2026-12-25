//! The maps keyed by an instance, hashed cheaply.
//!
//! The standard hasher is built to hold against keys an attacker picks. The
//! keys here are counters this process handed out itself, and a moving part
//! is looked up in a dozen of these maps every frame, so the guard was a
//! real share of a frame and guarded nothing.

pub(crate) use rustc_hash::{FxHashMap as FastMap, FxHashSet as FastSet};
