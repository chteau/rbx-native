//! Round Roblox headshots: the signed-in account's for Settings › Account
//! and Home's account card, and Team Create's collaborators. Fetched once
//! per user per run and kept for every window; until it arrives, or when it
//! can't, callers draw the initial they drew before.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{App, Global, RenderImage};

/// Each user asked for: their headshot, or `None` while it is on its way
/// or after it failed (it isn't asked for again this run).
#[derive(Default)]
struct Headshots(HashMap<u64, Option<Arc<RenderImage>>>);

impl Global for Headshots {}

/// `user_id`'s headshot once it has arrived. The first call starts the
/// fetch and every window redraws when it lands.
pub(crate) fn headshot(user_id: u64, cx: &mut App) -> Option<Arc<RenderImage>> {
    if user_id == 0 {
        return None;
    }
    let cache = cx.default_global::<Headshots>();
    if let Some(known) = cache.0.get(&user_id) {
        return known.clone();
    }
    cache.0.insert(user_id, None);
    cx.spawn(async move |cx| {
        let image = cx
            .background_executor()
            .spawn(async move { fetch(user_id) })
            .await;
        if image.is_some() {
            cx.update(|cx| {
                cx.default_global::<Headshots>().0.insert(user_id, image);
                cx.refresh_windows();
            });
        }
    })
    .detach();
    None
}

fn fetch(user_id: u64) -> Option<Arc<RenderImage>> {
    let client = rbx_cloud::Client::anonymous();
    let (_, url) = client
        .user_headshot_urls(&[user_id])
        .ok()?
        .into_iter()
        .find(|(id, _)| *id == user_id)?;
    let png = client.download_image(&url).ok()?;
    let rgba = image::load_from_memory(&png).ok()?.to_rgba8();
    let (width, height) = rgba.dimensions();
    crate::render_image::to_render_image(rgba.into_raw(), width, height)
}

#[cfg(test)]
mod tests {
    use super::{headshot, Headshots};
    use gpui_kit::TestAppContext;

    /// Signed in before Roblox said who: no id, so nothing is asked for.
    #[gpui_kit::test]
    fn no_user_asks_for_nothing(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert!(headshot(0, cx).is_none());
            assert!(cx.try_global::<Headshots>().is_none());
        });
    }

    /// A headshot that arrived is handed back to every later call, and a
    /// user already asked for isn't fetched twice.
    #[gpui_kit::test]
    fn an_arrived_headshot_is_kept(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let image = crate::render_image::to_render_image(vec![0, 0, 0, 255], 1, 1);
            cx.default_global::<Headshots>().0.insert(7, image.clone());
            cx.default_global::<Headshots>().0.insert(8, None);
            assert!(headshot(7, cx)
                .is_some_and(|got| image.is_some_and(|i| std::sync::Arc::ptr_eq(&got, &i))));
            assert!(headshot(8, cx).is_none());
            assert_eq!(cx.global::<Headshots>().0.len(), 2);
        });
    }
}
