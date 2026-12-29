//! The signature on an app bundle: a JAR's, which is all Google Play takes.
//! It only shows Google who uploads: the apps phones get are signed again
//! with a key Google keeps.
//!
//! <https://docs.oracle.com/en/java/javase/17/docs/specs/jar/jar.html> and
//! RFC 2315 (PKCS #7) say how it is written, and
//! <https://developer.android.com/studio/publish/app-signing> what key it
//! takes: RSA with 2048 bits or more.

use std::path::Path;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use ring::rand::SystemRandom;
use ring::signature::{KeyPair, RsaKeyPair, RSA_PKCS1_SHA256};
use sha2::{Digest, Sha256};

use super::apk::pem;
use crate::der::{write as der, Der, BITS, INTEGER, OCTETS, SEQUENCE, SET};

/// How long a line may be, in bytes.
const LINE: usize = 70;

const SHA256: &[u8] = b"\x06\x09\x60\x86\x48\x01\x65\x03\x04\x02\x01\x05\x00";
const RSA: &[u8] = b"\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x01\x01\x05\x00";
const RSA_WITH_SHA256: &[u8] = b"\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x01\x0b\x05\x00";
const DATA: &[u8] = b"\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x07\x01";
const SIGNED_DATA: &[u8] = b"\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x07\x02";

/// The developer's upload key.
pub struct UploadKey {
    pair: RsaKeyPair,
    certificate: Vec<u8>,
}

impl UploadKey {
    /// The key in `file`, a PEM. Its certificate is the one in it, or one
    /// made here: always the same for the same key, since Google Play knows
    /// the developer by it.
    pub fn open(file: &Path) -> Result<UploadKey, String> {
        let name = file.display();
        let text = std::fs::read_to_string(file).map_err(|why| {
            format!(
                "{name} can't be read ({why}). Google Play wants an RSA key: make one with \
                 \"openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:4096 -out {name}\" \
                 and keep it"
            )
        })?;
        let pair = if let Some(key) = pem(&text, "PRIVATE KEY") {
            RsaKeyPair::from_pkcs8(&key)
        } else if let Some(key) = pem(&text, "RSA PRIVATE KEY") {
            RsaKeyPair::from_der(&key)
        } else {
            return Err(format!(
                "{name} has no private key in it that can be read. It has to be a PEM file \
                 without a password"
            ));
        };
        let pair = pair.map_err(|_| {
            format!("{name} isn't an RSA key of 2048 bits or more, which Google Play wants")
        })?;
        let certificate = match pem(&text, "CERTIFICATE") {
            Some(certificate) => {
                let key = pair.public_key().as_ref();
                if !certificate.windows(key.len()).any(|part| part == key) {
                    return Err(format!("the certificate in {name} is for another key"));
                }
                certificate
            }
            None => certificate(&pair)?,
        };
        Ok(UploadKey { pair, certificate })
    }

    #[cfg(test)]
    pub(super) fn made_up() -> UploadKey {
        let pair = RsaKeyPair::from_pkcs8(MADE_UP).unwrap();
        let certificate = certificate(&pair).unwrap();
        UploadKey { pair, certificate }
    }
}

/// Made for these tests, and used for nothing else.
#[cfg(test)]
pub(super) const MADE_UP: &[u8] =
    include_bytes!("../../../rbx_server/src/shop/google/made-up-key.der");

fn signature(pair: &RsaKeyPair, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut signature = vec![0; pair.public().modulus_len()];
    pair.sign(
        &RSA_PKCS1_SHA256,
        &SystemRandom::new(),
        bytes,
        &mut signature,
    )
    .map_err(|_| "the app could not be signed")?;
    Ok(signature)
}

/// A certificate the key signs for itself, with nothing in it that changes
/// from one time to the next.
fn certificate(pair: &RsaKeyPair) -> Result<Vec<u8>, String> {
    let algorithm = der(SEQUENCE, &[RSA_WITH_SHA256]);
    let common_name: &[u8] = b"\x06\x03\x55\x04\x03";
    let name = der(SEQUENCE, &[common_name, &der(0x0c, &[b"RbxNative game"])]);
    let name = der(SEQUENCE, &[&der(SET, &[&name])]);
    let dates = der(
        SEQUENCE,
        &[
            &der(0x17, &[b"250101000000Z"]),
            &der(0x18, &[b"20750101000000Z"]),
        ],
    );
    let key = der(
        SEQUENCE,
        &[
            &der(SEQUENCE, &[RSA]),
            &der(BITS, &[&[0], pair.public_key().as_ref()]),
        ],
    );
    let body = der(
        SEQUENCE,
        &[
            &der(INTEGER, &[&[1]]),
            &algorithm,
            &name,
            &dates,
            &name,
            &key,
        ],
    );
    let signed = signature(pair, &body)?;
    Ok(der(
        SEQUENCE,
        &[&body, &algorithm, &der(BITS, &[&[0], &signed])],
    ))
}

/// Who made the certificate and its number, as a signature names it.
fn issuer_and_number(certificate: &[u8]) -> Option<Vec<u8>> {
    let mut body = Der(certificate).open(SEQUENCE)?.open(SEQUENCE)?;
    let mut number = body.value()?;
    // A version may come before it.
    if number.tag == 0xa0 {
        number = body.value()?;
    }
    body.take(SEQUENCE)?;
    let issuer = body.take(SEQUENCE)?;
    (number.tag == INTEGER).then(|| der(SEQUENCE, &[issuer.whole, number.whole]))
}

fn digest(bytes: &[u8]) -> String {
    STANDARD.encode(Sha256::digest(bytes))
}

/// `name: value`, over as many lines as it takes.
fn line(name: &str, value: &str) -> Vec<u8> {
    let text = format!("{name}: {value}");
    let mut out = Vec::new();
    let mut rest = text.as_bytes();
    let mut room = LINE;
    while rest.len() > room {
        let (now, then) = rest.split_at(room);
        out.extend(now);
        out.extend(b"\r\n ");
        rest = then;
        // The space that says it goes on counts.
        room = LINE - 1;
    }
    out.extend(rest);
    out.extend(b"\r\n");
    out
}

/// The files that sign `files`: their names and contents, to put first.
pub fn sign<'a>(
    files: impl Iterator<Item = (&'a str, &'a [u8])>,
    key: &UploadKey,
) -> Result<[(&'static str, Vec<u8>); 3], String> {
    let mut manifest = line("Manifest-Version", "1.0");
    manifest.extend(line("Created-By", "RbxNative"));
    manifest.extend(b"\r\n");
    let mut sections = Vec::new();
    for (name, bytes) in files {
        let mut section = line("Name", name);
        section.extend(line("SHA-256-Digest", &digest(bytes)));
        section.extend(b"\r\n");
        sections.extend(line("Name", name));
        sections.extend(line("SHA-256-Digest", &digest(&section)));
        sections.extend(b"\r\n");
        manifest.extend(section);
    }
    let mut list = line("Signature-Version", "1.0");
    list.extend(line("SHA-256-Digest-Manifest", &digest(&manifest)));
    list.extend(line("Created-By", "RbxNative"));
    list.extend(b"\r\n");
    list.extend(sections);
    let block = block(&list, key)?;
    Ok([
        ("META-INF/MANIFEST.MF", manifest),
        ("META-INF/UPLOAD.SF", list),
        ("META-INF/UPLOAD.RSA", block),
    ])
}

/// The signature of `list` in a PKCS #7 `SignedData`, which doesn't repeat
/// what it signs.
fn block(list: &[u8], key: &UploadKey) -> Result<Vec<u8>, String> {
    let who = issuer_and_number(&key.certificate).ok_or("the upload key's certificate is odd")?;
    let one: &[u8] = &[INTEGER, 1, 1];
    let hash = der(SEQUENCE, &[SHA256]);
    let signer = der(
        SEQUENCE,
        &[
            one,
            &who,
            &hash,
            &der(SEQUENCE, &[RSA]),
            &der(OCTETS, &[&signature(&key.pair, list)?]),
        ],
    );
    let signed = der(
        SEQUENCE,
        &[
            one,
            &der(SET, &[&hash]),
            &der(SEQUENCE, &[DATA]),
            &der(0xa0, &[&key.certificate]),
            &der(SET, &[&signer]),
        ],
    );
    Ok(der(SEQUENCE, &[SIGNED_DATA, &der(0xa0, &[&signed])]))
}

#[cfg(test)]
mod tests;
