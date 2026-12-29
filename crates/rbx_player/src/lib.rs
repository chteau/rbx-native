//! An exported place as an app of its own, outside Roblox: the place and its
//! assets travel in a [`bundle`], run on `rbx_sim` as one local player and
//! are drawn by `rbx_viewer`. No editor, no account, no network but the
//! game's own multiplayer when it is exported with one, and nothing
//! of Roblox's that isn't in the place file itself (see [`policy`]).
//!
//! - [`export`] turns a place file and a player binary into an app.
//! - [`store::close_off`] shuts the process in with the bundle's assets.
//! - [`game`] runs the place on a thread of its own; [`view`] draws it and
//!   takes input. Neither knows about windows, so another host can
//!   drive them as `desktop` does.
//! - [`together`] is how the game is played with others.
//! - [`shop`] is what it sells through the phone's store, [`ads`] the ads it
//!   shows there; [`native`] is the way to both.
//! - [`kept`] is what the player set in the menu, from one run to the next.
//! - `desktop` is the window, on phones too; `android` starts it there.

pub mod ads;
#[cfg(all(target_os = "android", feature = "desktop"))]
mod android;
pub mod bundle;
pub mod command;
pub mod der;
#[cfg(feature = "desktop")]
pub mod desktop;
pub mod export;
pub mod game;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(feature = "view")]
mod kept;
pub mod native;
#[cfg(all(
    feature = "desktop",
    not(any(target_os = "android", target_os = "ios"))
))]
mod pads;
pub mod policy;
mod profile;
pub mod report;
pub mod shop;
// Without a window only the steps are counted.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
mod stats;
pub mod store;
pub mod together;
#[cfg(feature = "view")]
pub mod view;
