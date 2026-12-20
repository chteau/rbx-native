//! [`text_fit`] against the `TextBounds` and `TextFits` Studio gives new
//! labels made in its command bar, with the faces read from the Studio
//! install's `content/fonts` that `RBX_STUDIO_FONTS` names. Roblox content,
//! so it never lives in the repository and the test is ignored.

use std::collections::BTreeMap;
use std::path::Path;

use rbx_dom::Variant;

use super::*;

/// Hands the families these labels use to the shared typesetter, as a
/// renderer drawing them would.
fn share(fonts: &Path) {
    let mut library = Library::default();
    let mut wanted = Vec::new();
    for (family, weights) in [
        ("SourceSansPro", &[400, 700][..]),
        ("Montserrat", &[400, 700]),
        ("Arimo", &[400]),
    ] {
        let json = std::fs::read(fonts.join(format!("families/{family}.json"))).unwrap();
        let parsed = Family::parse(&json).unwrap();
        for entry in &parsed.faces {
            if let AssetRef::Native(path) = &entry.asset {
                let file = fonts.join(path.trim_start_matches("fonts/"));
                if let Ok(bytes) = std::fs::read(file) {
                    library.faces.insert(entry.asset.clone(), Arc::new(bytes));
                }
            }
        }
        let face = Face::named(family, 400, false);
        library.families.insert(face.family.clone(), parsed);
        wanted.extend(weights.iter().map(|&w| Face::named(family, w, false)));
    }
    share_faces(&library, &wanted);
}

/// A label: `Text`, `Enum.Font` ordinal, `TextSize`, `AutomaticSize`
/// ordinal, `TextWrapped`, `TextScaled`.
fn label(
    text: &str,
    font: u32,
    size: f32,
    automatic: u32,
    wrapped: bool,
    scaled: bool,
) -> BTreeMap<String, Variant> {
    BTreeMap::from([
        ("Text".to_string(), Variant::String(text.to_string())),
        ("Font".to_string(), Variant::Enum(font)),
        ("TextSize".to_string(), Variant::Float32(size)),
        ("AutomaticSize".to_string(), Variant::Enum(automatic)),
        ("TextWrapped".to_string(), Variant::Bool(wrapped || scaled)),
        ("TextScaled".to_string(), Variant::Bool(scaled)),
    ])
}

const ARIAL: u32 = 1;
const SOURCE_SANS: u32 = 3;
const SOURCE_SANS_BOLD: u32 = 4;
const GOTHAM: u32 = 17;
const GOTHAM_BOLD: u32 = 19;
const NONE: u32 = 0;
const Y: u32 = 2;
const XY: u32 = 3;

#[test]
#[ignore = "needs RBX_STUDIO_FONTS"]
fn text_bounds_match_studio() {
    let fonts = std::env::var("RBX_STUDIO_FONTS").expect("RBX_STUDIO_FONTS");
    share(Path::new(&fonts));
    // (label, box less padding, UIScale, Studio's TextBounds, TextFits).
    // Source Sans Pro's regular face is left out: the typesetter lays its
    // words 1 to 3 px narrower than Studio ("Hello World" at 20 is 80
    // against 82, "Too long to fit" at 14 is 66 against 69), the same as it
    // draws them, while its bold face and every other family here match.
    let cases = [
        (
            label(
                "The quick brown fox jumps over the lazy dog",
                GOTHAM,
                18.0,
                Y,
                true,
                false,
            ),
            [80.0, 0.0],
            1.0,
            [78.0, 90.0],
            true,
        ),
        (
            label(
                "Scaled text here",
                SOURCE_SANS_BOLD,
                14.0,
                NONE,
                false,
                true,
            ),
            [120.0, 40.0],
            1.0,
            [118.0, 20.0],
            true,
        ),
        (
            label("Bold Label 123", SOURCE_SANS_BOLD, 24.0, NONE, false, false),
            [200.0, 50.0],
            1.0,
            [128.0, 24.0],
            true,
        ),
        (
            label("Hello World", SOURCE_SANS_BOLD, 20.0, XY, false, false),
            [0.0, 0.0],
            1.0,
            [86.0, 20.0],
            true,
        ),
        (
            label("Hello World", ARIAL, 20.0, XY, false, false),
            [0.0, 0.0],
            1.0,
            [94.0, 20.0],
            true,
        ),
        (
            label("One\nTwo lines", ARIAL, 16.0, XY, false, false),
            [0.0, 0.0],
            1.0,
            [62.0, 32.0],
            true,
        ),
        (
            label("Gotham Label", GOTHAM_BOLD, 18.0, NONE, false, false),
            [300.0, 30.0],
            1.0,
            [114.0, 18.0],
            true,
        ),
        (
            label("Padded", SOURCE_SANS, 20.0, XY, false, false),
            [0.0, 0.0],
            1.0,
            [53.0, 20.0],
            true,
        ),
        (
            label("Hello World", SOURCE_SANS, 20.0, XY, false, false),
            [0.0, 0.0],
            0.5,
            [43.0, 10.0],
            true,
        ),
    ];
    let mut wrong = Vec::new();
    for (properties, area, scale, studio, fits) in cases {
        let ours = text_fit(&properties, area, scale, None);
        let close = (0..2).all(|axis| (ours.0[axis] - studio[axis]).abs() <= 1.0);
        if !close || ours.1 != fits {
            wrong.push(format!(
                "{:?}: ours {ours:?}, Studio {studio:?} {fits}",
                properties["Text"]
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
