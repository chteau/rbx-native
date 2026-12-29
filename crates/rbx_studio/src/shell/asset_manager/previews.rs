//! The pictures on the tiles. Only what is on screen is asked for, a few at
//! a time; the pictures are small, and past a cap the ones seen longest ago
//! are let go, so a big place costs no more memory than a small one.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::*;
use rbx_assets::AssetRef;

use super::collect::{id_of, Kind};
use super::facts::Size;
use super::Shell;
use crate::shell::image_size::over_checkerboard;

/// The longest side of a kept picture.
const SIDE: u32 = 160;
/// How many are kept: about 25 MB at the most.
const KEPT: usize = 240;
/// How many downloads run at once.
const LOADS: usize = 4;
/// How many of Roblox's thumbnails one request asks for.
const THUMBNAILS: usize = 24;

enum Picture {
    Loading,
    Ready(Arc<RenderImage>),
    /// There is none to show.
    Nothing,
}

struct Entry {
    picture: Picture,
    /// The draw it was last wanted in.
    seen: u64,
}

#[derive(Default)]
pub(super) struct Previews {
    entries: HashMap<AssetRef, Entry>,
    /// What the last draw showed without a picture, in its order.
    wanted: Vec<(AssetRef, Kind)>,
    loads: usize,
    draws: u64,
}

/// One background load.
#[derive(Debug, PartialEq)]
enum Job {
    /// The asset's own file, drawn small.
    Picture(AssetRef),
    /// Roblox's thumbnails.
    Thumbnails(Vec<u64>),
}

impl Previews {
    /// A new draw: what the one before asked for and never got started on
    /// has scrolled away.
    pub(super) fn begin(&mut self) {
        self.draws += 1;
        self.wanted.clear();
    }

    /// The picture of an asset that is on screen, which asks for it.
    pub(super) fn picture(&mut self, key: &AssetRef, kind: Kind) -> Option<Arc<RenderImage>> {
        if !kind.pictured() {
            return None;
        }
        let draws = self.draws;
        match self.entries.get_mut(key) {
            Some(entry) => {
                entry.seen = draws;
                match &entry.picture {
                    Picture::Ready(image) => Some(image.clone()),
                    Picture::Loading | Picture::Nothing => None,
                }
            }
            None => {
                self.wanted.push((key.clone(), kind));
                None
            }
        }
    }

    pub(super) fn is_loading(&self, key: &AssetRef) -> bool {
        self.entries
            .get(key)
            .is_some_and(|entry| matches!(entry.picture, Picture::Loading))
    }

    /// Lets the ones that failed be tried again.
    pub(super) fn retry(&mut self) {
        self.entries
            .retain(|_, entry| !matches!(entry.picture, Picture::Nothing));
    }

    fn put(&mut self, key: AssetRef, picture: Picture) {
        let seen = self.draws;
        self.entries.insert(key, Entry { picture, seen });
    }

    /// The next load to start, its assets marked as loading.
    fn next(&mut self) -> Option<Job> {
        loop {
            if self.loads >= LOADS || self.wanted.is_empty() {
                return None;
            }
            let (key, kind) = self.wanted.remove(0);
            if self.entries.contains_key(&key) {
                continue;
            }
            let id = id_of(&key);
            if kind.is_picture() {
                self.put(key.clone(), Picture::Loading);
                self.loads += 1;
                return Some(Job::Picture(key));
            }
            let Some(id) = id else {
                // One of Roblox's files that isn't a picture.
                self.put(key, Picture::Nothing);
                continue;
            };
            let mut ids = vec![id];
            self.wanted.retain(|(key, kind)| match id_of(key) {
                Some(id) if !kind.is_picture() && ids.len() < THUMBNAILS => {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                    false
                }
                _ => true,
            });
            for &id in &ids {
                self.put(AssetRef::Id(id), Picture::Loading);
            }
            self.loads += 1;
            return Some(Job::Thumbnails(ids));
        }
    }

    /// Takes out what is over the cap, the longest unseen first. What the
    /// last draw showed always stays.
    fn trim(&mut self) -> Vec<Arc<RenderImage>> {
        let mut ready: Vec<(u64, AssetRef)> = self
            .entries
            .iter()
            .filter(|(_, entry)| matches!(entry.picture, Picture::Ready(_)))
            .map(|(key, entry)| (entry.seen, key.clone()))
            .collect();
        let over = ready.len().saturating_sub(KEPT);
        ready.sort();
        ready.truncate(over);
        ready
            .into_iter()
            .filter(|(seen, _)| *seen < self.draws)
            .filter_map(|(_, key)| match self.entries.remove(&key)?.picture {
                Picture::Ready(image) => Some(image),
                _ => None,
            })
            .collect()
    }
}

/// The asset's own picture, made small, and what its file measures.
fn draw(key: &AssetRef) -> (Option<Arc<RenderImage>>, Option<Size>) {
    let decoded = match rbx_viewer::decode_image_uri(&key.uri()) {
        Ok(decoded) => decoded,
        Err(_) => return (None, super::makers::measure(key)),
    };
    let (width, height) = (decoded.width, decoded.height);
    let size = Size {
        bytes: super::makers::measure(key).map_or(0, |size| size.bytes),
        pixels: Some((width, height)),
    };
    let image = image::RgbaImage::from_raw(width, height, decoded.pixels).and_then(|full| {
        let scale = (SIDE as f32 / width.max(height).max(1) as f32).min(1.);
        let side = |length: u32| ((length as f32 * scale).round() as u32).max(1);
        let mut small = image::imageops::thumbnail(&full, side(width), side(height));
        over_checkerboard(&mut small);
        let (width, height) = small.dimensions();
        crate::render_image::to_render_image(small.into_raw(), width, height)
    });
    (image, Some(size))
}

type Loaded = Vec<(AssetRef, Option<Arc<RenderImage>>, Option<Size>)>;

fn load(job: Job) -> Loaded {
    match job {
        Job::Picture(key) => {
            let (image, size) = draw(&key);
            // A decal the account can't read still has a public thumbnail.
            let image = image.or_else(|| {
                let id = id_of(&key)?;
                let icons = crate::shell::plugins::store_icons(&[id]);
                icons.into_iter().find_map(|(_, image)| image)
            });
            vec![(key, image, size)]
        }
        Job::Thumbnails(ids) => crate::shell::plugins::store_icons(&ids)
            .into_iter()
            .map(|(id, image)| (AssetRef::Id(id), image, None))
            .collect(),
    }
}

impl Shell {
    /// Starts loading what the draw that just ended was missing.
    pub(super) fn load_asset_previews(&mut self, cx: &mut Context<Self>) {
        while let Some(job) = self.asset_manager.previews.next() {
            cx.spawn(async move |this, cx| {
                let loaded = cx.background_spawn(async move { load(job) }).await;
                let _ = this.update(cx, |shell, cx| shell.asset_previews_loaded(loaded, cx));
            })
            .detach();
        }
    }

    fn asset_previews_loaded(&mut self, loaded: Loaded, cx: &mut Context<Self>) {
        let manager = &mut self.asset_manager;
        manager.previews.loads -= 1;
        for (key, image, size) in loaded {
            if let Some(size) = size {
                if manager.facts.size(&key) != Some(size) {
                    manager.facts.sizes.insert(key.clone(), size);
                    manager.facts.changed();
                }
            }
            let picture = image.map_or(Picture::Nothing, Picture::Ready);
            manager.previews.put(key, picture);
        }
        for image in manager.previews.trim() {
            // Deferred: no window can be drawing it by then.
            cx.defer(move |cx| cx.drop_image(image, None));
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> Picture {
        Picture::Ready(crate::render_image::to_render_image(vec![0; 4], 1, 1).unwrap())
    }

    #[::core::prelude::v1::test]
    fn only_what_the_last_draw_showed_is_loaded() {
        let mut previews = Previews::default();
        previews.begin();
        previews.picture(&AssetRef::Id(1), Kind::Image);
        previews.begin();
        previews.picture(&AssetRef::Id(2), Kind::Image);
        assert_eq!(previews.next(), Some(Job::Picture(AssetRef::Id(2))));
        assert_eq!(previews.next(), None);
        assert!(previews.is_loading(&AssetRef::Id(2)));
        // Asked for already.
        previews.begin();
        previews.picture(&AssetRef::Id(2), Kind::Image);
        assert_eq!(previews.next(), None);
    }

    #[::core::prelude::v1::test]
    fn thumbnails_share_a_request_and_loads_are_capped() {
        let mut previews = Previews::default();
        previews.begin();
        for id in 1..=30 {
            previews.picture(&AssetRef::Id(id), Kind::Mesh);
        }
        for id in 101..=110 {
            previews.picture(&AssetRef::Id(id), Kind::Image);
        }
        // A sound has no picture to ask for.
        previews.picture(&AssetRef::Id(500), Kind::Sound);
        let Some(Job::Thumbnails(ids)) = previews.next() else {
            panic!("meshes come as thumbnails");
        };
        assert_eq!(ids.len(), THUMBNAILS);
        let more = std::iter::from_fn(|| previews.next()).count();
        assert_eq!(more, LOADS - 1);
    }

    #[::core::prelude::v1::test]
    fn the_longest_unseen_go_first_and_what_shows_stays() {
        let mut previews = Previews::default();
        previews.begin();
        for id in 0..KEPT as u64 {
            previews.put(AssetRef::Id(id), picture());
        }
        previews.begin();
        previews.picture(&AssetRef::Id(0), Kind::Image);
        for id in 0..10 {
            previews.put(AssetRef::Id(10_000 + id), picture());
        }
        assert_eq!(previews.trim().len(), 10);
        assert!(previews.entries.contains_key(&AssetRef::Id(0)));
        assert!(previews.entries.contains_key(&AssetRef::Id(10_000)));
        assert_eq!(previews.entries.len(), KEPT);
    }
}
