use ring::signature::{UnparsedPublicKey, RSA_PKCS1_2048_8192_SHA256};

use super::*;

/// A PEM like OpenSSL writes them.
fn file(text: &str) -> tempfile::NamedTempFile {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), text).unwrap();
    file
}

fn block_of(name: &str, bytes: &[u8]) -> String {
    let body = STANDARD.encode(bytes);
    format!("-----BEGIN {name}-----\n{body}\n-----END {name}-----\n")
}

#[test]
fn a_key_always_comes_with_the_same_certificate() {
    let key = file(&block_of("PRIVATE KEY", MADE_UP));
    let first = UploadKey::open(key.path()).unwrap();
    let again = UploadKey::open(key.path()).unwrap();
    assert_eq!(first.certificate, again.certificate);

    // One of the developer's own is taken as it is, if it is this key's.
    let own = block_of("PRIVATE KEY", MADE_UP) + &block_of("CERTIFICATE", &first.certificate);
    assert!(UploadKey::open(file(&own).path()).is_ok());
    let other = block_of("PRIVATE KEY", MADE_UP) + &block_of("CERTIFICATE", b"another's");
    assert!(UploadKey::open(file(&other).path()).is_err());
}

#[test]
fn a_key_google_play_wouldnt_take_is_refused_here() {
    let (_, elliptic) = super::super::apk::Key::new().unwrap();
    let locked = block_of("ENCRYPTED PRIVATE KEY", MADE_UP);
    for (text, says) in [
        (elliptic.as_str(), "RSA"),
        (locked.as_str(), "password"),
        ("mine", "private key"),
    ] {
        let why = UploadKey::open(file(text).path()).err().unwrap();
        assert!(why.contains(says), "{why}");
    }
    let missing = UploadKey::open(Path::new("/nowhere/key.pem"))
        .err()
        .unwrap();
    assert!(missing.contains("openssl genpkey"), "{missing}");
}

/// The section of `text` that starts with `start`, as it is written.
fn section<'a>(text: &'a [u8], start: &str) -> &'a [u8] {
    let text = std::str::from_utf8(text).unwrap();
    let all = text.split_inclusive("\r\n\r\n");
    let mut found = all.filter(|part| part.replace("\r\n ", "").starts_with(start));
    found.next().unwrap().as_bytes()
}

fn value(section: &[u8], name: &str) -> String {
    let text = std::str::from_utf8(section).unwrap().replace("\r\n ", "");
    let start = format!("{name}: ");
    let line = text.lines().find_map(|line| line.strip_prefix(&start));
    line.unwrap().to_owned()
}

/// What `jarsigner -verify` looks at: the files, the list of them, the list
/// of that and the signature on it.
#[test]
fn every_file_is_signed_for() {
    let key = UploadKey::made_up();
    let long = format!("base/assets/{}.txt", "long/".repeat(40));
    let files = [
        ("base/dex/classes.dex", &b"code"[..]),
        (long.as_str(), &b"words"[..]),
    ];
    let [manifest, list, block] = sign(files.into_iter(), &key).unwrap();
    assert_eq!(manifest.0, "META-INF/MANIFEST.MF");
    for text in [&manifest.1, &list.1] {
        let mut lines = text.split(|byte| *byte == b'\n');
        assert!(lines.all(|line| line.len() <= 72));
    }
    for (name, bytes) in files {
        let start = format!("Name: {name}\r\n");
        let of_file = section(&manifest.1, &start);
        assert_eq!(value(of_file, "SHA-256-Digest"), digest(bytes));
        let of_section = section(&list.1, &start);
        assert_eq!(value(of_section, "SHA-256-Digest"), digest(of_file));
    }
    let head = section(&list.1, "Signature-Version");
    assert_eq!(value(head, "SHA-256-Digest-Manifest"), digest(&manifest.1));

    // The signature is the last thing in the block.
    let signature = &block.1[block.1.len() - 256..];
    let public = key.pair.public_key().as_ref();
    let public = UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, public);
    assert!(public.verify(&list.1, signature).is_ok());
}

/// Read back the way a verifier does.
#[test]
fn the_block_names_its_certificate() {
    let key = UploadKey::made_up();
    let block = block(b"list", &key).unwrap();
    let mut content = Der(&block).open(SEQUENCE).unwrap();
    assert_eq!(content.value().unwrap().whole, SIGNED_DATA);
    let mut signed = content.open(0xa0).unwrap().open(SEQUENCE).unwrap();
    assert_eq!(signed.value().unwrap().inside, [1]);
    signed.take(SET).unwrap();
    signed.take(SEQUENCE).unwrap();
    assert_eq!(signed.take(0xa0).unwrap().inside, key.certificate);
    let mut signer = signed.open(SET).unwrap().open(SEQUENCE).unwrap();
    signer.take(INTEGER).unwrap();
    let who = signer.take(SEQUENCE).unwrap();
    assert_eq!(who.whole, issuer_and_number(&key.certificate).unwrap());
}
