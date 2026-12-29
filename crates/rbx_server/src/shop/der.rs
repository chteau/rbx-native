//! Just enough of X.509 to look at the three certificates an App Store
//! signature comes with. It says no to anything it doesn't know.

use ring::signature::{
    UnparsedPublicKey, VerificationAlgorithm, ECDSA_P256_SHA256_ASN1, ECDSA_P256_SHA256_FIXED,
    ECDSA_P256_SHA384_ASN1, ECDSA_P384_SHA256_ASN1, ECDSA_P384_SHA384_ASN1,
};

const SEQUENCE: u8 = 0x30;
const OID: u8 = 0x06;
const BITS: u8 = 0x03;
const OCTETS: u8 = 0x04;
const UTC_TIME: u8 = 0x17;
const TIME: u8 = 0x18;
/// The version and the extensions, inside a certificate's body.
const VERSION: u8 = 0xa0;
const EXTENSIONS: u8 = 0xa3;

const P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
const P384: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x22];
const WITH_SHA256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
const WITH_SHA384: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x03];
const BASIC_CONSTRAINTS: &[u8] = &[0x55, 0x1d, 0x13];

/// What is left to read of some DER.
struct Der<'a>(&'a [u8]);

/// One value: its tag, what is in it, and all of it with the tag.
struct Part<'a> {
    tag: u8,
    inside: &'a [u8],
    whole: &'a [u8],
}

impl<'a> Der<'a> {
    fn next(&mut self) -> Option<Part<'a>> {
        let all = self.0;
        let (&tag, rest) = all.split_first()?;
        let (&first, rest) = rest.split_first()?;
        let (length, rest) = match first {
            0..=0x7f => (usize::from(first), rest),
            0x81..=0x83 => {
                let (bytes, rest) = rest.split_at_checked(usize::from(first & 0x7f))?;
                let length = bytes.iter().fold(0, |sum, b| (sum << 8) | usize::from(*b));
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

    fn take(&mut self, tag: u8) -> Option<Part<'a>> {
        self.next().filter(|part| part.tag == tag)
    }

    fn open(&mut self, tag: u8) -> Option<Der<'a>> {
        self.take(tag).map(|part| Der(part.inside))
    }
}

pub struct Certificate<'a> {
    body: &'a [u8],
    issuer: &'a [u8],
    subject: &'a [u8],
    /// First and last second it holds, in Unix time.
    from: i64,
    until: i64,
    curve: &'a [u8],
    key: &'a [u8],
    extensions: Vec<(&'a [u8], &'a [u8])>,
    signed_with: &'a [u8],
    signature: &'a [u8],
}

impl<'a> Certificate<'a> {
    pub fn read(bytes: &'a [u8]) -> Option<Certificate<'a>> {
        let mut outer = Der(bytes);
        let mut all = outer.open(SEQUENCE)?;
        if !outer.0.is_empty() {
            return None;
        }
        let body = all.take(SEQUENCE)?;
        let signed_with = all.open(SEQUENCE)?.take(OID)?.inside;
        let signature = bits(all.take(BITS)?.inside)?;

        let mut parts = Der(body.inside);
        parts.take(VERSION)?;
        parts.next()?; // the serial number
        parts.take(SEQUENCE)?; // the algorithm again
        let issuer = parts.take(SEQUENCE)?.whole;
        let mut held = parts.open(SEQUENCE)?;
        let (from, until) = (time(&held.next()?)?, time(&held.next()?)?);
        let subject = parts.take(SEQUENCE)?.whole;
        let mut key = parts.open(SEQUENCE)?;
        let mut kind = key.open(SEQUENCE)?;
        kind.take(OID)?;
        let curve = kind.take(OID)?.inside;
        let key = bits(key.take(BITS)?.inside)?;

        let mut extensions = Vec::new();
        while let Some(part) = parts.next() {
            if part.tag != EXTENSIONS {
                continue;
            }
            let mut list = Der(part.inside).open(SEQUENCE)?;
            while !list.0.is_empty() {
                let mut one = list.open(SEQUENCE)?;
                let name = one.take(OID)?.inside;
                let mut value = one.next()?;
                if value.tag != OCTETS {
                    // Whether it is critical comes before it.
                    value = one.next()?;
                }
                extensions.push((name, value.inside));
            }
        }
        Some(Certificate {
            body: body.whole,
            issuer,
            subject,
            from,
            until,
            curve,
            key,
            extensions,
            signed_with,
            signature,
        })
    }

    pub fn has(&self, extension: &[u8]) -> bool {
        self.extensions.iter().any(|(name, _)| *name == extension)
    }

    /// Whether it may sign other certificates.
    pub fn signs_others(&self) -> bool {
        let mut all = self.extensions.iter();
        let constraints = all.find(|(name, _)| *name == BASIC_CONSTRAINTS);
        constraints.is_some_and(|(_, value)| {
            let inside = Der(value).open(SEQUENCE);
            inside.is_some_and(|inside| inside.0.starts_with(&[0x01, 0x01, 0xff]))
        })
    }

    pub fn holds_at(&self, second: i64) -> bool {
        (self.from..=self.until).contains(&second)
    }

    /// Whether `issuer` made it.
    pub fn is_signed_by(&self, issuer: &Certificate) -> bool {
        let with: &'static dyn VerificationAlgorithm = match (issuer.curve, self.signed_with) {
            (P256, WITH_SHA256) => &ECDSA_P256_SHA256_ASN1,
            (P256, WITH_SHA384) => &ECDSA_P256_SHA384_ASN1,
            (P384, WITH_SHA256) => &ECDSA_P384_SHA256_ASN1,
            (P384, WITH_SHA384) => &ECDSA_P384_SHA384_ASN1,
            _ => return false,
        };
        let key = UnparsedPublicKey::new(with, issuer.key);
        self.issuer == issuer.subject && key.verify(self.body, self.signature).is_ok()
    }

    /// Whether its key signed `message`, the way a JWS says `ES256`.
    pub fn signed(&self, message: &[u8], signature: &[u8]) -> bool {
        let key = UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, self.key);
        self.curve == P256 && key.verify(message, signature).is_ok()
    }
}

/// A bit string of whole bytes, which all of these are.
fn bits(inside: &[u8]) -> Option<&[u8]> {
    inside.strip_prefix(&[0])
}

/// A time of a certificate in Unix seconds. They are always written in UTC,
/// with seconds.
fn time(part: &Part) -> Option<i64> {
    let text = std::str::from_utf8(part.inside).ok()?.strip_suffix('Z')?;
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (year, rest) = match (part.tag, text.len()) {
        (UTC_TIME, 12) => {
            let year: i64 = text[..2].parse().ok()?;
            (
                if year < 50 { 2000 + year } else { 1900 + year },
                &text[2..],
            )
        }
        (TIME, 14) => (text[..4].parse().ok()?, &text[4..]),
        _ => return None,
    };
    let two = |at: usize| rest[at..at + 2].parse::<i64>().ok();
    let days = super::days(year, two(0)?, two(2)?);
    Some(days * 86_400 + two(4)? * 3600 + two(6)? * 60 + two(8)?)
}
