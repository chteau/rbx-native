//! The file an exported game carries: the place, the assets it may use, a
//! title and an icon.
//!
//! ```text
//! payload:  START  meta(u32 len, JSON)  icon(u32 len, PNG)  place(u64 len)
//!           count(u32)  count x [ key(u16 len, UTF-8)  bytes(u64 len) ]
//! trailer:  payload length(u64)  SHA-256 of the payload  version(u32)  END
//! ```
//!
//! Integers are little-endian. The trailer sits at the very end, so the same
//! bytes work appended to an executable and as a file next to one. Anyone
//! can hand a player a bundle, so nothing in it is believed: every length is
//! checked against what is left, and assets are named by reference and kept
//! in memory, never written out under a name the file chose. The checksum
//! catches damage; it doesn't say who made the file.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::Path;

use rbx_assets::AssetRef;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use rbx_sim::own::Style;

use crate::ads::Ads;
use crate::shop::Shop;
use crate::together::Together;

const START: &[u8; 8] = b"RBXNGAME";
const END: &[u8; 8] = b"RBXNGEND";
/// Goes up when an older player could no longer read what is written.
pub const VERSION: u32 = 1;
const TRAILER: usize = 8 + 32 + 4 + 8;

/// Bounds on what a bundle may ask a player to hold.
pub const MAX_BUNDLE: u64 = 2 << 30;
/// Room for a shop of a thousand products.
const MAX_META: usize = 512 << 10;
const MAX_ICON: usize = 4 << 20;
const MAX_ASSETS: usize = 200_000;
const MAX_KEY: usize = 1024;
const MAX_TITLE: usize = 100;

#[derive(Debug, thiserror::Error)]
pub enum BundleError {
    #[error("there is no game in this file")]
    Missing,
    #[error("the game's data is cut short; download or copy it again")]
    Truncated,
    #[error("the game's data is damaged; download or copy it again")]
    Checksum,
    #[error("this game needs another player (format {found}, this one reads {reads})", reads = VERSION)]
    Version { found: u32 },
    #[error("the game's data is not valid: {0}")]
    Invalid(&'static str),
    #[error("the game is too big ({0} bytes)")]
    TooBig(u64),
    #[error("the game's data names an asset it may not carry: {0}")]
    Forbidden(String),
    #[error("could not read the game: {0}")]
    Io(#[from] std::io::Error),
}

/// What the window shows of the game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Meta {
    pub title: String,
    /// A PNG, or empty.
    pub icon: Vec<u8>,
    /// The style the game's interface opens in.
    pub style: Style,
    /// Alone, with friends, or on a server.
    pub together: Together,
    /// What it sells through the phone's store.
    pub shop: Shop,
    pub ads: Ads,
    /// Made for children: it never shows an ad.
    pub kids: bool,
}

/// A bundle that passed every check, still in the bytes it came in.
pub struct Bundle {
    bytes: Vec<u8>,
    pub meta: Meta,
    place: Range<usize>,
    assets: Vec<(AssetRef, Range<usize>)>,
}

/// Writes a bundle, trailer included.
pub fn write(
    meta: &Meta,
    place: &[u8],
    assets: &[(AssetRef, Vec<u8>)],
) -> Result<Vec<u8>, BundleError> {
    let json = json!({
        "title": clean_title(&meta.title),
        "style": meta.style.name(),
        "together": meta.together.to_json(),
        "shop": meta.shop.to_json(),
        "ads": meta.ads.to_json(),
        "kids": meta.kids,
    })
    .to_string();
    if json.len() > MAX_META {
        return Err(BundleError::Invalid("the description is too long"));
    }
    if meta.icon.len() > MAX_ICON {
        return Err(BundleError::Invalid("the icon is too big"));
    }
    if assets.len() > MAX_ASSETS {
        return Err(BundleError::Invalid("too many assets"));
    }
    let total = place.len() as u64 + assets.iter().map(|(_, b)| b.len() as u64).sum::<u64>();
    if total > MAX_BUNDLE {
        return Err(BundleError::TooBig(total));
    }
    let mut out = Vec::with_capacity(total as usize + 4096);
    out.extend(START);
    put(
        &mut out,
        &(json.len() as u32).to_le_bytes(),
        json.as_bytes(),
    );
    put(
        &mut out,
        &(meta.icon.len() as u32).to_le_bytes(),
        &meta.icon,
    );
    put(&mut out, &(place.len() as u64).to_le_bytes(), place);
    out.extend((assets.len() as u32).to_le_bytes());
    for (reference, bytes) in assets {
        let key = reference.uri();
        if key.len() > MAX_KEY {
            return Err(BundleError::Invalid("an asset's name is too long"));
        }
        put(&mut out, &(key.len() as u16).to_le_bytes(), key.as_bytes());
        put(&mut out, &(bytes.len() as u64).to_le_bytes(), bytes);
    }
    let digest = Sha256::digest(&out);
    let length = out.len() as u64;
    out.extend(length.to_le_bytes());
    out.extend(digest);
    out.extend(VERSION.to_le_bytes());
    out.extend(END);
    Ok(out)
}

fn put(out: &mut Vec<u8>, length: &[u8], bytes: &[u8]) {
    out.extend(length);
    out.extend(bytes);
}

/// A title fit for a window: one line, no control characters, not endless.
pub fn clean_title(title: &str) -> String {
    let line: String = title
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TITLE)
        .collect();
    match line.trim() {
        "" => "Game".to_owned(),
        line => line.to_owned(),
    }
}

/// The trailer's fields.
struct Trailer {
    length: u64,
    digest: [u8; 32],
    version: u32,
}

impl Trailer {
    /// `None` when `bytes` doesn't end the way a bundle does.
    fn parse(bytes: &[u8; TRAILER]) -> Option<Trailer> {
        let mut at = Reader::new(bytes);
        let length = at.u64().ok()?;
        let digest = at.take(32).ok()?.try_into().ok()?;
        let version = at.u32().ok()?;
        (at.take(8).ok()? == END).then_some(Trailer {
            length,
            digest,
            version,
        })
    }
}

/// Whether the file at `path` ends in a bundle, whatever state it is in.
pub fn is_in(path: &Path) -> bool {
    File::open(path).is_ok_and(|mut file| matches!(trailer(&mut file), Ok((Some(_), _))))
}

fn trailer(file: &mut File) -> std::io::Result<(Option<Trailer>, u64)> {
    let size = file.seek(SeekFrom::End(0))?;
    let Some(at) = size.checked_sub(TRAILER as u64) else {
        return Ok((None, size));
    };
    file.seek(SeekFrom::Start(at))?;
    let mut bytes = [0; TRAILER];
    file.read_exact(&mut bytes)?;
    Ok((Trailer::parse(&bytes), at))
}

impl Bundle {
    /// The bundle at the end of the file at `path`: an executable's, or a
    /// file that is one.
    pub fn open(path: &Path) -> Result<Bundle, BundleError> {
        let mut file = File::open(path)?;
        let (Some(trailer), end) = trailer(&mut file)? else {
            // A bundle file cut short lost its trailer, but still starts
            // like one; an executable never does.
            let mut start = [0; START.len()];
            file.seek(SeekFrom::Start(0))?;
            let cut = file.read_exact(&mut start).is_ok() && start == *START;
            return Err(match cut {
                true => BundleError::Truncated,
                false => BundleError::Missing,
            });
        };
        // Before the length: a newer format may count it differently.
        if trailer.version != VERSION {
            return Err(BundleError::Version {
                found: trailer.version,
            });
        }
        if trailer.length > MAX_BUNDLE {
            return Err(BundleError::TooBig(trailer.length));
        }
        let start = end
            .checked_sub(trailer.length)
            .ok_or(BundleError::Truncated)?;
        file.seek(SeekFrom::Start(start))?;
        let mut bytes = vec![0; trailer.length as usize];
        file.read_exact(&mut bytes)?;
        if Sha256::digest(&bytes)[..] != trailer.digest {
            return Err(BundleError::Checksum);
        }
        Bundle::parse(bytes)
    }

    /// A bundle handed over whole, as a phone's app holds it.
    pub fn read(mut bytes: Vec<u8>) -> Result<Bundle, BundleError> {
        let (payload, end) = bytes
            .split_last_chunk::<TRAILER>()
            .ok_or(BundleError::Missing)?;
        let trailer = Trailer::parse(end).ok_or(BundleError::Missing)?;
        if trailer.version != VERSION {
            return Err(BundleError::Version {
                found: trailer.version,
            });
        }
        if trailer.length != payload.len() as u64 {
            return Err(BundleError::Truncated);
        }
        if Sha256::digest(payload)[..] != trailer.digest {
            return Err(BundleError::Checksum);
        }
        bytes.truncate(bytes.len() - TRAILER);
        Bundle::parse(bytes)
    }

    /// The payload's fields, each within what is left of it.
    fn parse(bytes: Vec<u8>) -> Result<Bundle, BundleError> {
        let mut at = Reader::new(&bytes);
        if at.take(START.len())? != START {
            return Err(BundleError::Invalid("it doesn't start like a game"));
        }
        let length = at.u32()? as usize;
        if length > MAX_META {
            return Err(BundleError::Invalid("the description is too long"));
        }
        let meta: Value = serde_json::from_slice(at.take(length)?)
            .map_err(|_| BundleError::Invalid("the description can't be read"))?;
        let length = at.u32()? as usize;
        if length > MAX_ICON {
            return Err(BundleError::Invalid("the icon is too big"));
        }
        let icon = at.take(length)?.to_vec();
        let length = at.u64()?;
        let place = at.range(length)?;
        let count = at.u32()? as usize;
        if count > MAX_ASSETS {
            return Err(BundleError::Invalid("too many assets"));
        }
        // Grown as they are read: the count alone reserves nothing.
        let mut assets = Vec::new();
        for _ in 0..count {
            let length = at.u16()? as usize;
            if length > MAX_KEY {
                return Err(BundleError::Invalid("an asset's name is too long"));
            }
            let key = std::str::from_utf8(at.take(length)?)
                .map_err(|_| BundleError::Invalid("an asset's name isn't text"))?;
            let reference = AssetRef::parse(key)
                .map_err(|_| BundleError::Invalid("an asset's name can't be read"))?;
            if !crate::policy::may_be_packed(&reference) {
                return Err(BundleError::Forbidden(key.chars().take(80).collect()));
            }
            let length = at.u64()?;
            assets.push((reference, at.range(length)?));
        }
        if at.left() != 0 {
            return Err(BundleError::Invalid("there is more in it than it says"));
        }
        let meta = Meta {
            title: clean_title(meta["title"].as_str().unwrap_or_default()),
            style: (meta["style"].as_str())
                .and_then(Style::parse)
                .unwrap_or_default(),
            icon,
            together: Together::from_json(&meta["together"]),
            shop: Shop::from_json(&meta["shop"]),
            ads: Ads::from_json(&meta["ads"]),
            kids: meta["kids"].as_bool().unwrap_or(false),
        };
        Ok(Bundle {
            meta,
            place,
            assets,
            bytes,
        })
    }

    pub fn place(&self) -> &[u8] {
        &self.bytes[self.place.clone()]
    }

    /// Every asset and its bytes, in the order they were packed.
    pub fn assets(&self) -> impl Iterator<Item = (&AssetRef, &[u8])> {
        self.assets
            .iter()
            .map(|(reference, range)| (reference, &self.bytes[range.clone()]))
    }
}

/// Reads forward through bytes that may end anywhere.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Reader { bytes, at: 0 }
    }

    fn left(&self) -> usize {
        self.bytes.len() - self.at
    }

    fn range(&mut self, length: u64) -> Result<Range<usize>, BundleError> {
        let length = usize::try_from(length).map_err(|_| BundleError::Truncated)?;
        if length > self.left() {
            return Err(BundleError::Truncated);
        }
        let start = self.at;
        self.at += length;
        Ok(start..self.at)
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], BundleError> {
        let range = self.range(length as u64)?;
        Ok(&self.bytes[range])
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], BundleError> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn u16(&mut self) -> Result<u16, BundleError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32, BundleError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn u64(&mut self) -> Result<u64, BundleError> {
        Ok(u64::from_le_bytes(self.array()?))
    }
}

#[cfg(test)]
mod tests;
