//! An app bundle's manifest and resource table, which are protocol buffers
//! (`Resources.proto` and `Configuration.proto` in aapt2's sources): the few
//! fields that differ from game to game are changed, the rest is copied as
//! it is, known or not.

use super::template::Names;

const VARINT: u64 = 0;
const FIXED64: u64 = 1;
const BYTES: u64 = 2;
const FIXED32: u64 = 5;

/// `android:versionCode`, as the system numbers it.
const VERSION_CODE: u64 = 0x0101_021b;

pub(super) fn varint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    out
}

/// The field `number` with `bytes` in it: a text, or a message.
pub(super) fn field(number: u64, bytes: &[u8]) -> Vec<u8> {
    let mut out = varint((number << 3) | BYTES);
    out.extend(varint(bytes.len() as u64));
    out.extend(bytes);
    out
}

pub(super) fn number(number: u64, value: u64) -> Vec<u8> {
    let mut out = varint((number << 3) | VARINT);
    out.extend(varint(value));
    out
}

struct Reader<'a>(&'a [u8]);

/// One field: its number, what is in it, and all of it.
struct Field<'a> {
    number: u64,
    value: Content<'a>,
    whole: &'a [u8],
}

enum Content<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    Other,
}

impl<'a> Reader<'a> {
    fn varint(&mut self) -> Option<u64> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = self.0.split_first()?;
            self.0 = rest;
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Some(value);
            }
        }
        None
    }

    fn take(&mut self, length: u64) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(usize::try_from(length).ok()?)?;
        self.0 = rest;
        Some(taken)
    }

    fn field(&mut self) -> Option<Field<'a>> {
        let all = self.0;
        let key = self.varint()?;
        let value = match key & 7 {
            VARINT => Content::Number(self.varint()?),
            FIXED64 => self.take(8).map(|_| Content::Other)?,
            BYTES => {
                let length = self.varint()?;
                Content::Bytes(self.take(length)?)
            }
            FIXED32 => self.take(4).map(|_| Content::Other)?,
            _ => return None,
        };
        Some(Field {
            number: key >> 3,
            value,
            whole: &all[..all.len() - self.0.len()],
        })
    }
}

fn fields(bytes: &[u8]) -> Option<Vec<Field<'_>>> {
    let mut reader = Reader(bytes);
    let mut all = Vec::new();
    while !reader.0.is_empty() {
        all.push(reader.field()?);
    }
    Some(all)
}

enum Change {
    Keep,
    Drop,
    With(Vec<u8>),
}

/// `bytes` with each field that holds a text or a message as `with` wants
/// it. `None` when either can't read it.
fn rewrite(bytes: &[u8], mut with: impl FnMut(u64, &[u8]) -> Option<Change>) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(bytes.len());
    for one in fields(bytes)? {
        let change = match one.value {
            Content::Bytes(inside) => with(one.number, inside)?,
            _ => Change::Keep,
        };
        match change {
            Change::Keep => out.extend(one.whole),
            Change::Drop => {}
            Change::With(new) => out.extend(field(one.number, &new)),
        }
    }
    Some(out)
}

/// The first text in the field `number` of `bytes`.
fn text(bytes: &[u8], number: u64) -> Option<String> {
    fields(bytes)?.iter().find_map(|one| match one.value {
        Content::Bytes(inside) if one.number == number => String::from_utf8(inside.to_vec()).ok(),
        _ => None,
    })
}

fn swapped(names: &Names, inside: &[u8]) -> Option<Change> {
    let new = names.swap(std::str::from_utf8(inside).ok()?);
    Some(new.map_or(Change::Keep, |new| Change::With(new.into_bytes())))
}

/// `base/manifest/AndroidManifest.xml` (an `XmlNode`) for a game.
pub(super) fn manifest(node: &[u8], names: &Names) -> Option<Vec<u8>> {
    rewrite(node, |number, inside| {
        Some(match number {
            1 => Change::With(element(inside, names)?),
            _ => Change::Keep,
        })
    })
}

/// An `XmlElement`: 3 is its name, 4 its attributes, 5 what is in it.
fn element(bytes: &[u8], names: &Names) -> Option<Vec<u8>> {
    rewrite(bytes, |number, inside| {
        Some(match number {
            4 => Change::With(attribute(inside, names)?),
            5 if is_dropped(inside, names) => Change::Drop,
            5 => Change::With(manifest(inside, names)?),
            _ => Change::Keep,
        })
    })
}

fn is_dropped(node: &[u8], names: &Names) -> bool {
    let dropped = || {
        let all = fields(node)?;
        let element = all.iter().find_map(|one| match one.value {
            Content::Bytes(inside) if one.number == 1 => Some(inside),
            _ => None,
        })?;
        if text(element, 3)? != "uses-permission" {
            return None;
        }
        let attributes = fields(element)?;
        let mut values = attributes.iter().filter_map(|one| match one.value {
            Content::Bytes(inside) if one.number == 4 => text(inside, 3),
            _ => None,
        });
        Some(values.any(|value| names.drops(&value)))
    };
    dropped().unwrap_or(false)
}

/// An `XmlAttribute`: 3 is its value as it was written, 5 the number the
/// system knows it by, 6 its value as an `Item`.
fn attribute(bytes: &[u8], names: &Names) -> Option<Vec<u8>> {
    let is_code = fields(bytes)?
        .iter()
        .any(|one| one.number == 5 && matches!(one.value, Content::Number(VERSION_CODE)));
    rewrite(bytes, |number, inside| match number {
        3 if is_code => Some(Change::With(names.code.to_string().into_bytes())),
        6 if is_code => Some(Change::With(code(names.code))),
        3 => swapped(names, inside),
        // An `Item`: a text (2) or one with its spaces kept (3), each with
        // the text itself in 1.
        6 => Some(Change::With(rewrite(inside, |number, inside| {
            Some(match number {
                2 | 3 => Change::With(rewrite(inside, |number, inside| match number {
                    1 => swapped(names, inside),
                    _ => Some(Change::Keep),
                })?),
                _ => Change::Keep,
            })
        })?)),
        _ => Some(Change::Keep),
    })
}

/// An `Item` with a `Primitive` (7) that is a decimal number (6).
fn code(code: u32) -> Vec<u8> {
    field(7, &number(6, code.into()))
}

/// `base/resources.pb` for a game: the name of its package (2 in a
/// `Package`, itself 2 in the table).
pub(super) fn resources(table: &[u8], names: &Names) -> Option<Vec<u8>> {
    rewrite(table, |number, inside| {
        Some(match number {
            2 => Change::With(rewrite(inside, |number, inside| match number {
                2 => swapped(names, inside),
                _ => Some(Change::Keep),
            })?),
            _ => Change::Keep,
        })
    })
}

/// `base/native.pb`: which folder of libraries is for which processor
/// (`files.proto` and `targeting.proto` in bundletool's sources).
pub(super) fn native(abis: &[&str]) -> Vec<u8> {
    let folder = |abi: &&str| {
        let alias = match *abi {
            "arm64-v8a" => 3,
            // The only other one there is a player for.
            _ => 5,
        };
        let targeting = field(1, &number(1, alias));
        let path = field(1, format!("lib/{abi}").as_bytes());
        field(1, &[path, field(2, &targeting)].concat())
    };
    abis.iter().flat_map(folder).collect()
}

#[cfg(test)]
pub(super) mod tests;
