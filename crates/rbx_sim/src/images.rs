//! `ImageLabel.IsLoaded` and `ImageButton.IsLoaded`: true once the image
//! the `Image` property names has been fetched and decodes; never for an
//! empty one or a decal id (both measured false in a real client). The asset cache's
//! copy (an earlier run, a `ContentProvider:PreloadAsync`) counts at once;
//! anything else is fetched on a thread of its own once a client's label
//! arrives (or `IsLoaded` is first read), and kept in the cache only when
//! it decodes.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use rbx_assets::{decode_image, sniff, Asset, AssetCache, AssetFetcher, AssetRef};
use rbx_dom::{Content, Ref, Variant, WeakDom};
use rbx_lua::server::Arg;

pub(crate) fn is_property(class: &str, key: &str) -> bool {
    matches!(class, "ImageLabel" | "ImageButton") && key == "IsLoaded"
}

enum Load {
    Pending(Receiver<bool>),
    Done(bool),
}

#[derive(Default)]
pub(crate) struct Images {
    pub fetcher: Option<Arc<dyn AssetFetcher>>,
    /// Record or replay: when loads land.
    pub(crate) gate: Option<crate::replay::Gate>,
    loads: HashMap<AssetRef, Load>,
}

fn image_of(dom: &WeakDom, image: Ref) -> String {
    let properties = dom.get(image).map(|i| i.properties());
    match properties.and_then(|p| p.get("Image").or_else(|| p.get("ImageContent"))) {
        Some(Variant::Content(Content::Uri(s)) | Variant::String(s)) => s.clone(),
        _ => String::new(),
    }
}

/// The bytes of `reference`, and whether they came off the network: the
/// asset cache's copy, else, with `fetcher`, the network's. `None` when it
/// can't be had.
fn bytes(reference: &AssetRef, fetcher: Option<&Arc<dyn AssetFetcher>>) -> Option<(Vec<u8>, bool)> {
    match reference {
        AssetRef::Id(id) => match crate::replay::cached(fetcher, *id) {
            Some(bytes) => Some((bytes, false)),
            None => fetcher?
                .fetch_id(*id)
                .ok()
                .filter(|b| !b.is_empty())
                .map(|b| (b, !fetcher.is_some_and(|f| f.caches() || !f.keeps()))),
        },
        AssetRef::Thumb(spec) => Some((fetcher?.fetch_thumb(spec).ok()?, false)),
        AssetRef::Native(path) => Some((
            crate::sound::resolve_native(path, fetcher.cloned()).ok()?,
            false,
        )),
        AssetRef::Empty => None,
    }
}

/// Whether `reference` names an image that decodes. A decal id does not:
/// its asset is a model naming the image, and a real client refuses it
/// ("Asset type does not match requested type") rather than follow it.
/// What the network handed over is kept in the asset cache only once it
/// decodes, so an error page or a half download is asked for again next
/// time rather than remembered.
fn decodes(reference: &AssetRef, fetcher: Option<&Arc<dyn AssetFetcher>>) -> bool {
    let Some((bytes, from_network)) = bytes(reference, fetcher) else {
        return false;
    };
    let mut asset = Asset {
        kind: sniff(&bytes),
        bytes,
    };
    // A shipped file's catalogue stand-in is a decal, followed as the
    // renderer follows it (see `rbx_assets`' stand-ins).
    if let (AssetRef::Native(_), Some(inner)) = (reference, rbx_assets::wrapped_image(&asset)) {
        let Some((bytes, _)) = self::bytes(&inner, fetcher) else {
            return false;
        };
        asset = Asset {
            kind: sniff(&bytes),
            bytes,
        };
    }
    let ok = decode_image(&asset).is_ok();
    if let (true, true, AssetRef::Id(id)) = (ok, from_network, reference) {
        if let Ok(cache) = AssetCache::new(None) {
            let _ = cache.put_id(*id, &asset.bytes);
        }
    }
    ok
}

impl Images {
    /// Starts loading `image`'s asset, if it names one.
    pub(crate) fn watch(&mut self, dom: &WeakDom, image: Ref) {
        if let Ok(reference) = AssetRef::parse(&image_of(dom, image)) {
            self.loaded(reference);
        }
    }

    /// `IsLoaded` of `image`, asking for its asset the first time.
    pub(crate) fn property(&mut self, dom: &WeakDom, image: Ref) -> Option<Arg> {
        let Ok(reference) = AssetRef::parse(&image_of(dom, image)) else {
            return Some(Arg::Bool(false));
        };
        Some(Arg::Bool(self.loaded(reference)))
    }

    fn loaded(&mut self, reference: AssetRef) -> bool {
        if let Some(Load::Pending(receiver)) = self.loads.get(&reference) {
            let key = || format!("image:{}", reference.uri());
            if let Some(done) = crate::replay::Gate::take(&self.gate, key, receiver) {
                self.loads.insert(reference.clone(), Load::Done(done));
            }
        }
        if !self.loads.contains_key(&reference) {
            // Only an id's cached copy is read here, on the script's
            // thread: a shipped file may have to come off a content package.
            let cached = matches!(reference, AssetRef::Id(_))
                && !self
                    .fetcher
                    .as_ref()
                    .is_some_and(|f| f.caches() || !f.keeps());
            let load = if reference == AssetRef::Empty {
                Load::Done(false)
            } else if cached && decodes(&reference, None) {
                Load::Done(true)
            } else {
                let (send, receive) = mpsc::channel();
                let (owned, fetcher) = (reference.clone(), self.fetcher.clone());
                std::thread::spawn(move || {
                    let _ = send.send(decodes(&owned, fetcher.as_ref()));
                });
                Load::Pending(receive)
            };
            self.loads.insert(reference.clone(), load);
        }
        matches!(self.loads.get(&reference), Some(Load::Done(true)))
    }
}
