use super::*;

fn meta() -> Meta {
    Meta {
        title: "Tower".into(),
        icon: vec![1, 2, 3],
        sky: [(43, "sky/sky512_up.tex")].into(),
        look: Look::Classic,
    }
}

fn sample() -> Vec<u8> {
    let assets = [
        (AssetRef::Id(41), b"one".to_vec()),
        (AssetRef::Id(42), Vec::new()),
    ];
    write(&meta(), b"the place", &assets).unwrap()
}

/// `payload` with a trailer that vouches for it.
fn sign(payload: &[u8]) -> Vec<u8> {
    let mut out = payload.to_vec();
    out.extend((payload.len() as u64).to_le_bytes());
    out.extend(Sha256::digest(payload));
    out.extend(VERSION.to_le_bytes());
    out.extend(END);
    out
}

fn payload() -> Vec<u8> {
    let bytes = sample();
    bytes[..bytes.len() - TRAILER].to_vec()
}

fn open(bytes: &[u8]) -> Result<Bundle, BundleError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game");
    std::fs::write(&path, bytes).unwrap();
    Bundle::open(&path)
}

fn error(bytes: &[u8]) -> BundleError {
    match open(bytes) {
        Ok(_) => panic!("a bad bundle opened"),
        Err(err) => err,
    }
}

#[test]
fn what_goes_in_comes_out() {
    let bundle = open(&sample()).unwrap();
    assert_eq!(bundle.meta, meta());
    assert_eq!(bundle.place(), b"the place");
    let assets: Vec<_> = bundle.assets().collect();
    assert_eq!(
        assets,
        [
            (&AssetRef::Id(41), &b"one"[..]),
            (&AssetRef::Id(42), &b""[..])
        ]
    );
}

#[test]
fn a_game_made_before_there_were_looks_gets_ours() {
    let whole = payload();
    let text = br#""look":"classic","#;
    let at = whole.windows(text.len()).position(|w| w == text);
    let mut old = whole.clone();
    // As long, so the rest of the file still fits it.
    old.splice(at.unwrap()..at.unwrap() + text.len(), [b' '; 17]);
    assert_eq!(open(&sign(&old)).unwrap().meta.look, Look::RbxNative);
    assert_eq!(open(&sign(&whole)).unwrap().meta.look, Look::Classic);
}

#[test]
fn it_reads_the_same_at_the_end_of_an_executable() {
    let mut file = b"\x7fELF and the rest of a program".to_vec();
    file.extend(sample());
    assert_eq!(open(&file).unwrap().place(), b"the place");
}

#[test]
fn a_file_with_no_game_in_it_says_so() {
    assert!(matches!(error(b""), BundleError::Missing));
    assert!(matches!(error(&[7; 4096]), BundleError::Missing));
}

#[test]
fn cut_anywhere_it_is_an_error_and_never_a_panic() {
    let bytes = sample();
    for end in START.len()..bytes.len() {
        assert!(
            matches!(error(&bytes[..end]), BundleError::Truncated),
            "cut at {end}"
        );
    }
    // The front gone, as from a program that lost some of its bytes.
    assert!(matches!(error(&bytes[1..]), BundleError::Truncated));
}

#[test]
fn a_changed_byte_is_caught() {
    let bytes = sample();
    for at in 0..bytes.len() - TRAILER {
        let mut bad = bytes.clone();
        bad[at] ^= 0x40;
        assert!(matches!(error(&bad), BundleError::Checksum), "byte {at}");
    }
}

#[test]
fn another_version_is_named() {
    let mut bytes = sample();
    let at = bytes.len() - END.len() - 4;
    bytes[at..at + 4].copy_from_slice(&9u32.to_le_bytes());
    assert!(matches!(error(&bytes), BundleError::Version { found: 9 }));
}

/// A checksum is no proof of good intentions: a file written to be hostile
/// has a right one. Every byte of the payload set to its extremes still
/// opens or fails, with nothing out of bounds.
#[test]
fn a_hostile_payload_never_panics() {
    let good = payload();
    for at in 0..good.len() {
        for value in [0, 0x7f, 0xff] {
            let mut bad = good.clone();
            bad[at] = value;
            let _ = open(&sign(&bad));
        }
        let _ = open(&sign(&good[..at]));
    }
}

#[test]
fn lengths_past_the_end_are_refused() {
    let mut huge = sample();
    let at = huge.len() - TRAILER;
    huge[at..at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(matches!(error(&huge), BundleError::TooBig(_)));

    let mut extra = payload();
    extra.push(0);
    assert!(matches!(error(&sign(&extra)), BundleError::Invalid(_)));
}

/// The rules of an export hold again when a game is opened, whoever wrote
/// it: no Roblox file, no path of any kind.
#[test]
fn assets_a_game_may_not_carry_are_refused() {
    for key in [
        "rbxasset://textures/face.png",
        "rbxasset://../../etc/passwd",
        "rbxthumb://type=Asset&id=1&w=150&h=150",
        "rbxassetid://180426354",
    ] {
        let reference = AssetRef::parse(key).unwrap();
        let bytes = write(&meta(), b"p", &[(reference, vec![1])]).unwrap();
        assert!(
            matches!(error(&bytes), BundleError::Forbidden(_)),
            "{key} opened"
        );
    }
}

#[test]
fn a_title_is_one_short_line() {
    assert_eq!(clean_title("  My\ngame\u{7} "), "Mygame");
    assert_eq!(clean_title("\n"), "Game");
    assert_eq!(clean_title(&"a".repeat(500)).len(), MAX_TITLE);
}

#[test]
fn a_bundle_in_memory_reads_like_one_in_a_file() {
    let bytes = sample();
    let bundle = Bundle::read(bytes.clone()).unwrap();
    assert_eq!(bundle.meta, meta());
    assert_eq!(bundle.place(), b"the place");
    assert_eq!(bundle.assets().count(), 2);
    let mut cut = bytes.clone();
    cut.drain(..4);
    assert!(matches!(Bundle::read(cut), Err(BundleError::Truncated)));
    let mut damaged = bytes;
    damaged[20] ^= 1;
    assert!(matches!(Bundle::read(damaged), Err(BundleError::Checksum)));
    assert!(matches!(
        Bundle::read(b"short".to_vec()),
        Err(BundleError::Missing)
    ));
}
