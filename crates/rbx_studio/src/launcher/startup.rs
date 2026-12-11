//! The launch-time sign-in check.

use gpui_kit::{App, AsyncApp};
use rbx_cloud::expiry::{check_session, Health};

use super::setup::Cred;

fn from_env(name: &str) -> Option<Cred> {
    Some(match std::env::var(name).ok()?.as_str() {
        "missing" => Cred::Missing,
        "expired" => Cred::Expired,
        _ => Cred::Present,
    })
}

/// The sign-in's state this launch. `RBX_STUDIO_LAUNCHER_SESSION` stands in
/// for the keyring and the network when set. A sign-in Roblox refuses is
/// signed out everywhere, so it is not tried again.
pub(crate) async fn session(cx: &mut AsyncApp) -> Cred {
    if let Some(state) = from_env("RBX_STUDIO_LAUNCHER_SESSION") {
        return state;
    }
    // Home already says a store that never answered may hold one; asking it
    // again would only stall, and nothing it holds can be judged.
    if crate::key_store::stalled() {
        return Cred::Present;
    }
    let Some(cookie) = rbx_cloud::session::current() else {
        return Cred::Missing;
    };
    let health = cx
        .background_executor()
        .spawn(async move { check_session(&cookie) })
        .await;
    if health != Health::Expired {
        return Cred::Present;
    }
    if let Err(err) = crate::key_store::sign_out(cx).await {
        eprintln!("rbxstudio: the expired sign-in could not be removed: {err}");
    }
    Cred::Expired
}

/// The same check with the editor already open: an expired sign-in is
/// reported so the editor brings the sign-in window back.
pub(crate) fn check_in_background(cx: &mut App) {
    cx.spawn(async move |cx| {
        if session(cx).await == Cred::Expired {
            rbx_cloud::expiry::report_session_refused();
        }
    })
    .detach();
}
