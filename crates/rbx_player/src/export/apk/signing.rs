//! Android's signature on an app (APK Signature Scheme v2), and the key it
//! is made with. A phone only takes an update signed with the same key and
//! the same certificate, so both are kept.

use std::path::Path;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use ring::digest::{digest, Context, SHA256};
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};

use crate::export::zip::{Parts, DIRECTORY_AT};

/// ECDSA with SHA-256 over a digest of 1 MB pieces.
const ALGORITHM: u32 = 0x0201;
const SCHEME_V2: u32 = 0x7109_871a;
const PIECE: usize = 1 << 20;

const PRIVATE: &str = "PRIVATE KEY";
const CERTIFICATE: &str = "CERTIFICATE";

pub struct Key {
    pair: EcdsaKeyPair,
    certificate: Vec<u8>,
}

impl Key {
    /// The key in `file`, made there the first time.
    pub fn open(file: &Path) -> Result<Key, String> {
        let say = |err: std::io::Error| format!("{}: {err}", file.display());
        match std::fs::read_to_string(file) {
            Ok(text) => {
                let part = |name| pem(&text, name);
                (part(PRIVATE).zip(part(CERTIFICATE)))
                    .and_then(|(private, certificate)| {
                        Some(Key {
                            pair: pair(&private).ok()?,
                            certificate,
                        })
                    })
                    .ok_or_else(|| format!("{} is not a signing key of ours", file.display()))
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                let (key, text) = Key::new()?;
                if let Some(folder) = file.parent() {
                    std::fs::create_dir_all(folder).map_err(say)?;
                }
                keep(file, &text).map_err(say)?;
                Ok(key)
            }
            Err(err) => Err(say(err)),
        }
    }

    /// A new key, and the text of its file.
    pub(super) fn new() -> Result<(Key, String), String> {
        let algorithm = &ECDSA_P256_SHA256_ASN1_SIGNING;
        let private = EcdsaKeyPair::generate_pkcs8(algorithm, &SystemRandom::new())
            .map_err(|_| "no signing key could be made")?;
        let pair = pair(private.as_ref())?;
        let certificate = certificate(&pair)?;
        let block = |name, bytes: &[u8]| {
            let lines = STANDARD.encode(bytes);
            let lines: Vec<&str> = (lines.as_bytes().chunks(64))
                .filter_map(|line| std::str::from_utf8(line).ok())
                .collect();
            let lines = lines.join("\n");
            format!("-----BEGIN {name}-----\n{lines}\n-----END {name}-----\n")
        };
        let text = block(PRIVATE, private.as_ref()) + &block(CERTIFICATE, &certificate);
        Ok((Key { pair, certificate }, text))
    }
}

/// Writes a new file only its owner may read.
fn keep(file: &Path, text: &str) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(file)?, text.as_bytes())
}

fn pem(text: &str, name: &str) -> Option<Vec<u8>> {
    let (_, rest) = text.split_once(&format!("-----BEGIN {name}-----"))?;
    let (body, _) = rest.split_once(&format!("-----END {name}-----"))?;
    let body: String = body.split_whitespace().collect();
    STANDARD.decode(body).ok()
}

fn pair(private: &[u8]) -> Result<EcdsaKeyPair, String> {
    let algorithm = &ECDSA_P256_SHA256_ASN1_SIGNING;
    EcdsaKeyPair::from_pkcs8(algorithm, private, &SystemRandom::new())
        .map_err(|err| err.to_string())
}

fn signature(pair: &EcdsaKeyPair, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let signature = pair.sign(&SystemRandom::new(), bytes);
    let signature = signature.map_err(|_| "the app could not be signed")?;
    Ok(signature.as_ref().to_vec())
}

/// A piece of DER.
fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let length: usize = parts.iter().map(|part| part.len()).sum();
    let mut out = vec![tag];
    match length {
        0..0x80 => out.push(length as u8),
        0x80..0x100 => out.extend([0x81, length as u8]),
        _ => out.extend([0x82, (length >> 8) as u8, length as u8]),
    }
    out.extend(parts.concat());
    out
}

const SEQUENCE: u8 = 0x30;

/// The public key with what kind it is: an elliptic curve's, P-256.
fn public_key(pair: &EcdsaKeyPair) -> Vec<u8> {
    let kind: &[u8] =
        b"\x06\x07\x2a\x86\x48\xce\x3d\x02\x01\x06\x08\x2a\x86\x48\xce\x3d\x03\x01\x07";
    let point = pair.public_key().as_ref();
    der(
        SEQUENCE,
        &[&der(SEQUENCE, &[kind]), &der(0x03, &[&[0], point])],
    )
}

/// A certificate the key signs for itself. Android looks at nothing in it
/// but whether it is still the same; it says nothing about who made it.
fn certificate(pair: &EcdsaKeyPair) -> Result<Vec<u8>, String> {
    // ecdsa-with-SHA256
    let algorithm = der(SEQUENCE, &[b"\x06\x08\x2a\x86\x48\xce\x3d\x04\x03\x02"]);
    let common_name: &[u8] = b"\x06\x03\x55\x04\x03";
    let name = der(SEQUENCE, &[common_name, &der(0x0c, &[b"RbxNative game"])]);
    let name = der(SEQUENCE, &[&der(0x31, &[&name])]);
    let dates = der(
        SEQUENCE,
        &[
            &der(0x17, &[b"250101000000Z"]),
            &der(0x18, &[b"20750101000000Z"]),
        ],
    );
    let body = der(
        SEQUENCE,
        &[
            &der(0x02, &[&[1]]),
            &algorithm,
            &name,
            &dates,
            &name,
            &public_key(pair),
        ],
    );
    let signed = signature(pair, &body)?;
    Ok(der(
        SEQUENCE,
        &[&body, &algorithm, &der(0x03, &[&[0], &signed])],
    ))
}

/// `bytes` with its length in front.
fn sized(parts: &[&[u8]]) -> Vec<u8> {
    let length: usize = parts.iter().map(|part| part.len()).sum();
    let mut out = (length as u32).to_le_bytes().to_vec();
    out.extend(parts.concat());
    out
}

pub(super) fn sign(zip: Parts, key: &Key) -> Result<Vec<u8>, String> {
    let algorithm = ALGORITHM.to_le_bytes();
    let digest = fingerprint(&[&zip.files, &zip.directory, &zip.end]);
    let digest = sized(&[&algorithm, &sized(&[digest.as_ref()])]);
    let content = [
        sized(&[&digest]),
        sized(&[&sized(&[&key.certificate])]),
        // Nothing more to say.
        sized(&[]),
    ]
    .concat();
    let signed = sized(&[&algorithm, &sized(&[&signature(&key.pair, &content)?])]);
    let signer = sized(&[
        &sized(&[&content]),
        &sized(&[&signed]),
        &sized(&[&public_key(&key.pair)]),
    ]);
    let value = sized(&[&signer]);

    // One block between the files and the directory, its size at both ends.
    let size = (8 + 4 + value.len() + 8 + 16) as u64;
    let mut out = zip.files;
    let mut end = zip.end;
    out.extend(size.to_le_bytes());
    out.extend((4 + value.len() as u64).to_le_bytes());
    out.extend(SCHEME_V2.to_le_bytes());
    out.extend(value);
    out.extend(size.to_le_bytes());
    out.extend(b"APK Sig Block 42");
    let directory = u32::try_from(out.len())
        .map_err(|_| "the game is too big for an Android app (4 GB)".to_owned())?;
    end[DIRECTORY_AT..DIRECTORY_AT + 4].copy_from_slice(&directory.to_le_bytes());
    out.extend(zip.directory);
    out.extend(end);
    Ok(out)
}

/// The digest of every piece of every part.
pub(super) fn fingerprint(parts: &[&[u8]]) -> ring::digest::Digest {
    let mut pieces: Vec<u8> = Vec::new();
    let mut count = 0u32;
    for piece in parts.iter().flat_map(|part| part.chunks(PIECE)) {
        let mut context = Context::new(&SHA256);
        context.update(&[0xa5]);
        context.update(&(piece.len() as u32).to_le_bytes());
        context.update(piece);
        pieces.extend(context.finish().as_ref());
        count += 1;
    }
    let mut all = vec![0x5a];
    all.extend(count.to_le_bytes());
    all.extend(pieces);
    digest(&SHA256, &all)
}
