//! Values a place in an archive keeps beside it: Studio writes the text of
//! every script as an object of its own, and the place only says which.
//!
//! Roblox's page doesn't mention it, so this is from files Studio 0.751
//! saved. Such a property's `PROP` chunk has the type id [`APART`], then for
//! each instance a length-prefixed reference: the digest's algorithm (1), the
//! digest (16 bytes, its hex the object's name) and the value's length as 64
//! bits. The length is -1 where the value stays in the place, as an empty
//! script's does. An ordinary column follows, type id first, with those
//! values and an empty one for everybody else.
//!
//! [`inline`] puts the values back where a plain `.rbxl` has them, and leaves
//! every other chunk as it came.

use std::borrow::Cow;

use crate::{ArchiveError, Zip, MAX_SCRIPTS};

const APART: u8 = 0x82;
/// The only column seen after the references: strings and bytes alike.
const STRING: u8 = 0x01;
const REFERENCE: usize = 1 + 16 + 8;
const BLAKE3_128: u8 = 1;
const FILE_HEADER: usize = 32;
const CHUNK_HEADER: usize = 16;

pub(crate) fn inline<'a>(zip: &mut Zip, file: &'a [u8]) -> Result<Cow<'a, [u8]>, ArchiveError> {
    let Some(body) = file
        .starts_with(b"<roblox!")
        .then(|| file.get(FILE_HEADER..))
        .flatten()
    else {
        return Ok(Cow::Borrowed(file));
    };
    let mut out: Option<Vec<u8>> = None;
    let mut left = MAX_SCRIPTS;
    let mut at = 0;
    for chunk in rbx_binary::read_chunks(body) {
        // A file that doesn't parse gets its own message from whoever opens
        // it.
        let Ok(chunk) = chunk else {
            return Ok(Cow::Borrowed(file));
        };
        let start = at;
        at += CHUNK_HEADER + stored_len(&body[at..]);
        let kept = match &chunk.name {
            b"PROP" => whole(zip, &chunk.data, &mut left)?,
            _ => None,
        };
        match (kept, &mut out) {
            (None, None) => {}
            (None, Some(out)) => out.extend_from_slice(&body[start..at]),
            (Some(data), out) => {
                let out = out.get_or_insert_with(|| file[..FILE_HEADER + start].to_vec());
                let len =
                    u32::try_from(data.len()).map_err(|_| ArchiveError::TooBig("its scripts"))?;
                out.extend_from_slice(b"PROP");
                // Not compressed, which a length of 0 says.
                for word in [0, len, 0] {
                    out.extend_from_slice(&word.to_le_bytes());
                }
                out.extend_from_slice(&data);
            }
        }
    }
    Ok(out.map_or(Cow::Borrowed(file), Cow::Owned))
}

/// The bytes after the header of the chunk `bytes` starts with, which
/// `read_chunks` has found to be there.
fn stored_len(bytes: &[u8]) -> usize {
    let word = |at: usize| {
        let bytes = bytes.get(at..at + 4).and_then(|b| b.try_into().ok());
        bytes.map_or(0, u32::from_le_bytes) as usize
    };
    match word(4) {
        0 => word(8),
        compressed => compressed,
    }
}

/// The `PROP` chunk `data` with its values in it, `None` when they are
/// already.
fn whole(zip: &mut Zip, data: &[u8], left: &mut u64) -> Result<Option<Vec<u8>>, ArchiveError> {
    let mut reader = Reader(data);
    let Some(name) = reader.take(4).and_then(|_| reader.sized()).flatten() else {
        return Ok(None);
    };
    if reader.take(1) != Some(&[APART]) {
        return Ok(None);
    }
    let name = String::from_utf8_lossy(name).into_owned();
    let head = data.len() - reader.0.len() - 1;
    let strange = || ArchiveError::Apart(name.clone());

    // Nothing says how many instances there are: references go on until the
    // column's type id, whose values have to fill the rest exactly.
    let mut references = Vec::new();
    let values = loop {
        if let Some(values) = reader.strings(references.len()) {
            break values;
        }
        let reference = match reader.sized().ok_or_else(strange)? {
            None => None,
            Some(bytes) if bytes.len() == REFERENCE && bytes[0] == BLAKE3_128 => Some(bytes),
            Some(_) => return Err(strange()),
        };
        references.push(reference);
    };

    let mut out = data[..head].to_vec();
    out.push(STRING);
    for (reference, value) in references.into_iter().zip(values) {
        let object;
        let value = match reference {
            None => value,
            Some(reference) => {
                let digest: String = reference[1..17]
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                let len = reference[17..].try_into().map_or(0, u64::from_le_bytes);
                object = crate::entry(zip, &format!("objects/{digest}"), *left, "its scripts")?;
                if object.len() as u64 != len {
                    return Err(strange());
                }
                *left -= len;
                &object
            }
        };
        out.extend_from_slice(&(value.len() as u32).to_le_bytes());
        out.extend_from_slice(value);
    }
    Ok(Some(out))
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(taken)
    }

    /// Bytes after their length, `Some(None)` for a length of -1.
    fn sized(&mut self) -> Option<Option<&'a [u8]>> {
        let len = u32::from_le_bytes(self.take(4)?.try_into().ok()?);
        match len {
            u32::MAX => Some(None),
            len => self.take(len as usize).map(Some),
        }
    }

    /// The rest as a column of `count` strings, when it is exactly that.
    fn strings(&self, count: usize) -> Option<Vec<&'a [u8]>> {
        let mut rest = Reader(self.0);
        if count == 0 || rest.take(1)? != [STRING] || rest.0.len() < count * 4 {
            return None;
        }
        let values = (0..count)
            .map(|_| rest.sized().flatten())
            .collect::<Option<Vec<_>>>()?;
        rest.0.is_empty().then_some(values)
    }
}
