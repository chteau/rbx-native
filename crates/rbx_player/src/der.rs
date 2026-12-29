//! DER, the way keys, certificates and signatures are written: as much of it
//! as signing an app and checking a store's signature takes.

pub const SEQUENCE: u8 = 0x30;
pub const SET: u8 = 0x31;
pub const INTEGER: u8 = 0x02;
pub const BITS: u8 = 0x03;
pub const OCTETS: u8 = 0x04;
pub const OID: u8 = 0x06;

/// One value with `parts` in it.
pub fn write(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let length: usize = parts.iter().map(|part| part.len()).sum();
    let mut out = vec![tag];
    match length {
        0..0x80 => out.push(length as u8),
        0x80..0x100 => out.extend([0x81, length as u8]),
        0x100..0x1_0000 => out.extend([0x82, (length >> 8) as u8, length as u8]),
        _ => out.extend([
            0x83,
            (length >> 16) as u8,
            (length >> 8) as u8,
            length as u8,
        ]),
    }
    out.extend(parts.concat());
    out
}

/// What is left to read of some DER.
pub struct Der<'a>(pub &'a [u8]);

/// One value: its tag, what is in it, and all of it with the tag.
pub struct Part<'a> {
    pub tag: u8,
    pub inside: &'a [u8],
    pub whole: &'a [u8],
}

impl<'a> Der<'a> {
    pub fn value(&mut self) -> Option<Part<'a>> {
        let all = self.0;
        let (&tag, rest) = all.split_first()?;
        let (&first, rest) = rest.split_first()?;
        let (length, rest) = match first {
            0..=0x7f => (usize::from(first), rest),
            0x81..=0x83 => {
                let (bytes, rest) = rest.split_at_checked(usize::from(first & 0x7f))?;
                let length = bytes
                    .iter()
                    .fold(0usize, |sum, b| (sum << 8) | usize::from(*b));
                (length, rest)
            }
            _ => return None,
        };
        let (inside, rest) = rest.split_at_checked(length)?;
        self.0 = rest;
        Some(Part {
            tag,
            inside,
            whole: &all[..all.len() - rest.len()],
        })
    }

    /// The next value, if it is a `tag`.
    pub fn take(&mut self, tag: u8) -> Option<Part<'a>> {
        self.value().filter(|part| part.tag == tag)
    }

    /// What is in the next value, if that is a `tag`.
    pub fn open(&mut self, tag: u8) -> Option<Der<'a>> {
        self.take(tag).map(|part| Der(part.inside))
    }
}
