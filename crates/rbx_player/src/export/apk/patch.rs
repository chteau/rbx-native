//! A template's manifest and resource table with a game's own names in them:
//! the binary forms `manifest.rs` writes, read back (`ResourceTypes.h`).

#[cfg(test)]
use super::manifest::numbers;
use super::manifest::{chunk, package_name, strings};
use crate::export::template::Names;

const STRINGS: u16 = 0x0001;
const TABLE: u16 = 0x0002;
const XML: u16 = 0x0003;
const ATTRIBUTE_NUMBERS: u16 = 0x0180;
const ELEMENT: u16 = 0x0102;
const PACKAGE: u16 = 0x0200;

const VERSION_CODE: u32 = 0x0101_021b;
const UTF8: u32 = 1 << 8;
const NUMBER: u8 = 0x10;
/// Where a package's name is in its chunk, and how long it is, in bytes.
const NAME: std::ops::Range<usize> = 12..12 + 256;

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    let two = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(two.try_into().ok()?))
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_le_bytes(four.try_into().ok()?)).ok()
}

/// The chunks that follow each other in `bytes`: what each is, where it
/// starts and where it ends.
fn chunks(bytes: &[u8], from: usize) -> Option<Vec<(u16, usize, usize)>> {
    let mut all = Vec::new();
    let mut at = from;
    while at < bytes.len() {
        let end = at.checked_add(long(bytes, at + 4)?)?;
        if end < at + 8 || end > bytes.len() {
            return None;
        }
        all.push((short(bytes, at)?, at, end));
        at = end;
    }
    Some(all)
}

/// The manifest of a template for a game.
pub(super) fn manifest(bytes: &[u8], names: &Names) -> Option<Vec<u8>> {
    if short(bytes, 0)? != XML {
        return None;
    }
    let mut known = Vec::new();
    let mut body = Vec::new();
    for (kind, from, end) in chunks(bytes, usize::from(short(bytes, 2)?))? {
        let mut part = bytes[from..end].to_vec();
        match kind {
            STRINGS => {
                let mut all = read(&part)?;
                for text in &mut all {
                    if let Some(new) = names.swap(text) {
                        *text = new;
                    }
                }
                part = strings(&all);
            }
            ATTRIBUTE_NUMBERS => {
                let numbers = part[8..].as_chunks::<4>().0.iter();
                known = numbers.map(|n| long(n, 0)).collect::<Option<Vec<_>>>()?;
            }
            ELEMENT => version_code(&mut part, &known, names.code)?,
            _ => {}
        }
        body.extend(part);
    }
    Some(chunk(XML, &[], &body))
}

/// Writes `code` where the element `node` has a version code.
fn version_code(node: &mut [u8], known: &[usize], code: u32) -> Option<()> {
    let start = usize::from(short(node, 2)?);
    let first = start + usize::from(short(node, start + 8)?);
    let (size, count) = (short(node, start + 10)?, short(node, start + 12)?);
    for n in 0..usize::from(count) {
        let at = first + n * usize::from(size);
        // Its namespace, its name, its text, then its value: a size, a zero,
        // a kind and the thing itself.
        if known.get(long(node, at + 4)?) == Some(&(VERSION_CODE as usize)) {
            *node.get_mut(at + 15)? = NUMBER;
            node.get_mut(at + 16..at + 20)?
                .copy_from_slice(&code.to_le_bytes());
            // No text any more.
            node[at + 8..at + 12].copy_from_slice(&u32::MAX.to_le_bytes());
        }
    }
    Some(())
}

/// The texts of a string pool.
fn read(pool: &[u8]) -> Option<Vec<String>> {
    let head = usize::from(short(pool, 2)?);
    let (count, styles) = (long(pool, 8)?, long(pool, 12)?);
    let utf8 = long(pool, 16)? as u32 & UTF8 != 0;
    let start = long(pool, 20)?;
    // A manifest has no text in bold.
    if styles != 0 {
        return None;
    }
    let one = |n: usize| {
        let mut at = start.checked_add(long(pool, head + n * 4)?)?;
        if utf8 {
            // How many letters, then how many bytes; two bytes for more
            // than 127.
            let mut length = 0;
            for _ in 0..2 {
                let first = usize::from(*pool.get(at)?);
                at += 1;
                length = first;
                if first & 0x80 != 0 {
                    length = ((first & 0x7f) << 8) | usize::from(*pool.get(at)?);
                    at += 1;
                }
            }
            let text = pool.get(at..at.checked_add(length)?)?;
            return String::from_utf8(text.to_vec()).ok();
        }
        let mut length = usize::from(short(pool, at)?);
        at += 2;
        if length & 0x8000 != 0 {
            length = ((length & 0x7fff) << 16) | usize::from(short(pool, at)?);
            at += 2;
        }
        let units = pool
            .get(at..at.checked_add(length * 2)?)?
            .as_chunks::<2>()
            .0;
        let units: Vec<u16> = units.iter().copied().map(u16::from_le_bytes).collect();
        String::from_utf16(&units).ok()
    };
    (0..count).map(one).collect()
}

/// The resource table of a template for a game: its package's name is all
/// that changes, and that always takes the same room.
pub(super) fn resources(bytes: &[u8], names: &Names) -> Option<Vec<u8>> {
    if short(bytes, 0)? != TABLE {
        return None;
    }
    let mut out = bytes.to_vec();
    for (kind, from, _) in chunks(bytes, usize::from(short(bytes, 2)?))? {
        if kind != PACKAGE {
            continue;
        }
        let name = out.get_mut(from + NAME.start..from + NAME.end)?;
        let units = name.as_chunks::<2>().0.iter().copied();
        let units = units.map(u16::from_le_bytes);
        let units: Vec<u16> = units.take_while(|unit| *unit != 0).collect();
        if let Some(new) = names.swap(&String::from_utf16(&units).ok()?) {
            name.copy_from_slice(&package_name(&new));
        }
    }
    Some(out)
}

/// A pool as Google's tools write some of them: in UTF-8.
#[cfg(test)]
pub(super) fn pool_utf8(texts: &[&str]) -> Vec<u8> {
    let (mut offsets, mut data) = (Vec::new(), Vec::new());
    for text in texts {
        offsets.push(data.len() as u32);
        data.extend([text.chars().count() as u8, text.len() as u8]);
        data.extend(text.as_bytes());
        data.push(0);
    }
    data.resize(data.len().next_multiple_of(4), 0);
    let start = 28 + 4 * texts.len() as u32;
    let head = numbers(&[texts.len() as u32, 0, UTF8, start, 0]);
    let mut body = numbers(&offsets);
    body.extend(data);
    chunk(STRINGS, &head, &body)
}
