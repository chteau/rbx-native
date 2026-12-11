//! Native Team Create client. Layers, bottom to top: [`rupp`] (UDMUX relay
//! header), [`transport`] (QUIC to the RCC, certificate pinned by the join
//! script), [`rtcio`] (channel framing on QUIC streams and datagrams).
//! The join script comes from `gamejoin /v1/team-create` ([`joinscript`]).
//! Tokens and keys are never logged.

pub mod builds;
pub mod capture;
pub mod diff;
pub mod encode;
pub mod handshake;
pub mod items;
pub mod joinscript;
pub mod matchmaker;
pub mod model;
pub mod packet;
pub mod replica;
pub mod rtcio;
pub mod rupp;
pub mod schema;
pub mod session;
pub mod terrain;
pub mod transport;
pub mod value;
pub mod wire;

pub type Result<T> = std::result::Result<T, String>;
