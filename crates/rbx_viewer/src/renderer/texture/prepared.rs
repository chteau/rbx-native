//! The mip chains of images on their way to the GPU, worked out by the
//! asset worker that decoded each one (see `load::fetcher`): a chain is a
//! CPU filter over up to a megapixel, a material's colour map is regraded
//! on top, and the render thread doing either for a batch of landings was
//! most of a swap-in's stall. The render thread takes a chain from here when
//! it uploads the image, and works out itself what isn't here.
//!
//! Beside the image rather than in it: an [`Image`] is compared, cloned and
//! kept for as long as its place is open, and a chain is only wanted once.

use crate::hash::FastMap;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};

use rbx_assets::AssetRef;

use super::{capped, halve};
use crate::assets::Image;
use crate::quality::MAX_TEXTURE_SIZE;

/// The most the chains waiting here may take. An image nobody uploads as it
/// is (a garment painted into a skin, say) never has its chain taken: the
/// oldest go first.
const KEPT_BYTES: usize = 192 << 20;

/// What an image is uploaded as, which decides its chain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Upload {
    /// On its own, at most [`MAX_TEXTURE_SIZE`] a side.
    Alone,
    /// A layer of the material arrays: `side` texels square, and regraded
    /// if it's a colour map Studio regrades.
    Layer {
        side: u32,
        grade: Option<rbx_materials::Grade>,
    },
}

/// Every mip level of an image as uploaded.
pub(in crate::renderer) struct Chain {
    /// Level 0, when it isn't the image itself.
    base: Option<Image>,
    smaller: Vec<Image>,
}

impl Chain {
    pub(in crate::renderer) fn of(base: Option<Image>, image: &Image) -> Chain {
        let mut smaller: Vec<Image> = Vec::new();
        loop {
            let last = smaller.last().or(base.as_ref()).unwrap_or(image);
            if last.width <= 1 && last.height <= 1 {
                break;
            }
            smaller.push(halve(last));
        }
        Chain { base, smaller }
    }

    pub(super) fn alone(image: &Image) -> Chain {
        let over = image.width.max(image.height) > MAX_TEXTURE_SIZE;
        Chain::of(over.then(|| capped(image, MAX_TEXTURE_SIZE)), image)
    }

    /// The levels, largest first, `image` being what the chain was made of.
    pub(in crate::renderer) fn levels<'a>(&'a self, image: &'a Image) -> Vec<&'a Image> {
        std::iter::once(self.base.as_ref().unwrap_or(image))
            .chain(&self.smaller)
            .collect()
    }

    fn bytes(&self) -> usize {
        let levels = self.base.iter().chain(&self.smaller);
        levels.map(|level| level.pixels.len()).sum()
    }
}

struct Waiting {
    /// Held so the address the chain is filed under stays this image's.
    image: Weak<Image>,
    upload: Upload,
    chain: Chain,
}

#[derive(Default)]
struct Shelf {
    waiting: FastMap<usize, Waiting>,
    order: VecDeque<usize>,
    bytes: usize,
}

impl Shelf {
    fn put(&mut self, image: &Arc<Image>, upload: Upload, chain: Chain, most: usize) {
        let at = Arc::as_ptr(image) as usize;
        self.remove(at);
        self.bytes += chain.bytes();
        self.waiting.insert(
            at,
            Waiting {
                image: Arc::downgrade(image),
                upload,
                chain,
            },
        );
        self.order.push_back(at);
        // Images whose place is closed since.
        let gone = |w: &Waiting| w.image.strong_count() == 0;
        let gone: Vec<usize> = (self.waiting.iter())
            .filter_map(|(at, waiting)| gone(waiting).then_some(*at))
            .collect();
        for at in gone {
            self.remove(at);
        }
        while self.bytes > most {
            let Some(oldest) = self.order.front().copied() else {
                break;
            };
            self.remove(oldest);
        }
    }

    fn remove(&mut self, at: usize) -> Option<Waiting> {
        let found = self.waiting.remove(&at)?;
        self.order.retain(|held| *held != at);
        self.bytes -= found.chain.bytes();
        Some(found)
    }

    fn take(&mut self, image: &Image, upload: Upload) -> Option<Chain> {
        let found = self.remove(std::ptr::from_ref(image) as usize)?;
        let live = found.image.strong_count() > 0;
        (live && found.upload == upload).then_some(found.chain)
    }
}

static SHELF: Mutex<Option<Shelf>> = Mutex::new(None);

fn shelf<T>(with: impl FnOnce(&mut Shelf) -> T) -> T {
    let mut shelf = SHELF.lock().unwrap_or_else(|e| e.into_inner());
    with(shelf.get_or_insert_default())
}

/// Works out the chain of an image just decoded, `layer` for a material's
/// map, on the thread that decoded it.
pub(crate) fn prepare(image: &Arc<Image>, reference: &AssetRef, layer: bool) {
    let (upload, chain) = if layer {
        let side = crate::gpu::material_resolution();
        // By id: a colour map Studio regrades is nothing else. For the set
        // nearly every place asks for; another makes its own on upload.
        let grade = crate::look::grade(reference, rbx_materials::Set::Current);
        let chain = super::super::material::chain(image, side, grade);
        (Upload::Layer { side, grade }, chain)
    } else {
        (Upload::Alone, Chain::alone(image))
    };
    shelf(|shelf| shelf.put(image, upload, chain, KEPT_BYTES));
}

/// The chain a worker left for `image`, if it did, for this upload.
pub(in crate::renderer) fn take(image: &Image, upload: Upload) -> Option<Chain> {
    shelf(|shelf| shelf.take(image, upload))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(side: u32, value: u8) -> Arc<Image> {
        Arc::new(Image {
            width: side,
            height: side,
            pixels: (0..side * side * 4).map(|i| value ^ i as u8).collect(),
        })
    }

    fn same(chain: &Chain, image: &Image) -> bool {
        let wanted = super::super::mip_chain(&capped(image, MAX_TEXTURE_SIZE));
        chain.levels(image).into_iter().eq(wanted.iter())
    }

    #[test]
    fn what_a_worker_prepared_is_what_the_upload_would_have_made() {
        for side in [64, MAX_TEXTURE_SIZE * 2] {
            let image = image(side, 3);
            let worker = image.clone();
            std::thread::spawn(move || prepare(&worker, &AssetRef::Id(1), false))
                .join()
                .unwrap();
            let chain = take(&image, Upload::Alone).expect("prepared");
            assert!(same(&chain, &image));
            // Taken once: a second upload makes its own.
            assert!(take(&image, Upload::Alone).is_none());
        }
    }

    #[test]
    fn a_chain_made_for_another_use_is_not_taken() {
        let image = image(8, 5);
        prepare(&image, &AssetRef::Id(1), false);
        let layer = Upload::Layer {
            side: 8,
            grade: None,
        };
        assert!(take(&image, layer).is_none());
    }

    #[test]
    fn a_chain_goes_with_its_image() {
        let mut shelf = Shelf::default();
        for i in 0..3 {
            let image = image(16, i);
            shelf.put(&image, Upload::Alone, Chain::alone(&image), usize::MAX);
        }
        assert_eq!(shelf.waiting.len(), 1);
    }

    #[test]
    fn the_oldest_go_once_too_much_waits() {
        let mut shelf = Shelf::default();
        let images: Vec<_> = (0..4).map(|i| image(16, i)).collect();
        let one = Chain::alone(&images[0]).bytes();
        for image in &images {
            shelf.put(image, Upload::Alone, Chain::alone(image), one * 2);
        }
        assert_eq!(shelf.bytes, one * 2);
        assert!(shelf.take(&images[1], Upload::Alone).is_none());
        assert!(shelf.take(&images[3], Upload::Alone).is_some());
        assert_eq!(shelf.bytes, one);
    }
}
