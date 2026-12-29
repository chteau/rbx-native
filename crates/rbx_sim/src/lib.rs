//! Local Run: a place simulated headless, with no Roblox servers. Server
//! `Script`s run on `rbx_lua`'s engine ([`rbx_lua::server::ServerVm`]),
//! parts move under Rapier ([`physics::World`]), and [`Simulation`] steps
//! both through Roblox's frame, 60 frames a second.
//!
//! The plan, the sources and what's left: `docs/research/local-run/`.

pub mod accessories;
pub mod animation;
pub mod audio;
mod audio_api;
pub mod audio_graph;
mod authority;
pub use authority::{authored_attributes, AuthorityStats, Dropped, Mispredicted, Misprediction};
mod body_colors;
pub mod bots;

/// What a script asked of a `ParticleEmitter` beyond its properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Burst {
    /// `Emit(count)`: that many particles at once, enabled or not.
    Emit(u32),
    /// `Clear()`: every particle in the air goes.
    Clear,
}
pub mod character;
mod chat;
pub mod conformance;
pub mod edit_world;
pub mod emotes;
mod engine;
mod explosion;
pub mod gui;
pub mod heap;
pub mod humanoid;
mod images;
pub mod input;
pub mod integration;
mod jobs;
mod joints;
mod journal;
pub mod laps;
pub mod link;
pub mod live;
pub mod load;
pub mod loadtest;
pub mod mix;
mod modules;
pub mod offline_pack;
pub mod own;
pub mod ownership;
pub mod physics;
pub mod players;
pub mod profile;
pub mod remote;
pub mod remote_log;
pub mod replay;
mod scripts;
pub mod session;
pub mod shown;
mod sim;
mod snap;
mod sound;
mod spatial;
mod speech;
mod streaming;
mod teams;
mod terrain;
mod tools;
mod touch;
mod video;
mod viewport_camera;

pub use input::{Input, MouseBehavior, Phase, Sensor};
pub use players::{joints_upgraded, Avatars};
pub use rbx_lua::{LineKind, Output};
pub use session::snapshot::{Restored, Snapshot};
pub use session::{
    keep_for_clients, Guest, GuestDropped, GuestId, GuestSetup, Limits, Parcel, Shelf, WIRE_VERSION,
};
pub use session::{Peer, Session, Teleport, JOIN_AFTER};
pub use sim::{asset_source, Pacing, Role, Simulation, FRAME_HZ};
