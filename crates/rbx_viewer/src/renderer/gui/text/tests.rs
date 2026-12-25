//! Unit tests for [`super`]: the em ratio, which weights and styles a face
//! synthesises, and the dilated bitmap a synthesised bold draws.

use std::sync::Arc;

use super::*;
use crate::fonts::Entry;
use crate::scene::{GuiAlign, GuiTextSpan};

fn plain(face: Face, size: f32) -> GuiText {
    GuiText {
        spans: vec![GuiTextSpan::plain("Ag")],
        color: [1.0; 3],
        alpha: 1.0,
        size,
        scaled: false,
        wrapped: false,
        x_align: GuiAlign::Start,
        y_align: GuiAlign::Start,
        face,
        line_height: 1.0,
        stroke: None,
        truncate: false,
        max_graphemes: None,
        automatic: [false, false],
        size_bounds: None,
        clipped: false,
    }
}

/// A typesetter that believes `family` has landed with these
/// (weight, italic) faces, with no font file at all, which the
/// attributes and metrics a shape asks for never need.
fn believing(family: &AssetRef, faces: &[(u16, bool)]) -> Typesetter {
    let mut fonts = Typesetter::new();
    fonts.families.insert(
        family.clone(),
        Family {
            name: "Believed".to_string(),
            faces: faces
                .iter()
                .map(|&(weight, italic)| Entry {
                    weight,
                    italic,
                    asset: AssetRef::Native(format!("fonts/Believed-{weight}-{italic}.ttf")),
                })
                .collect(),
        },
    );
    fonts
}

/// The attributes the first span of `face` shapes with.
fn attrs_of(fonts: &mut Typesetter, face: Face) -> cosmic_text::AttrsOwned {
    let buffer = fonts.shape(&plain(face, 24.0), 24.0, None, None);
    cosmic_text::AttrsOwned::new(&buffer.lines[0].attrs_list().get_span(0))
}

// Text at size 0 (a game's HUD had some) used to panic cosmic-text over a
// line no pixels tall.
#[test]
fn text_at_size_zero_shapes_to_nothing() {
    let face = Face::named("Believed", 400, false);
    let mut fonts = believing(&face.family, &[(400, false)]);
    let buffer = fonts.shape(&plain(face, 0.0), 0.0, None, None);
    assert_eq!(fonts.bounds(&buffer), [0.0, 0.0]);
}

// Roblox's docs make `TextSize` the line height; the em is that plus one
// pixel over the face's line box in ems (a fifth smaller for the fallback),
// for a `<font size>` as much as for the base size, and `LineHeight` spaces
// the lines without touching the em.
#[test]
fn text_size_is_the_line_box_and_the_em_a_fifth_smaller() {
    let face = Face::named("Believed", 400, false);
    let mut fonts = believing(&face.family, &[(400, false)]);
    let mut text = plain(face, 24.0);
    text.spans.push(GuiTextSpan {
        size: Some(12.0),
        ..GuiTextSpan::plain("small")
    });
    text.line_height = 1.5;

    let buffer = fonts.shape(&text, 24.0, None, None);
    assert_eq!(buffer.metrics(), Metrics::new(24.5 / em::FALLBACK, 36.0));
    let spans = buffer.lines[0].attrs_list();
    assert_eq!(spans.get_span(0).metrics_opt, None, "the buffer's own");
    assert_eq!(
        spans.get_span(2).metrics_opt,
        Some(Metrics::new(12.5 / em::FALLBACK, 18.0).into()),
        "a <font size> is a line box too"
    );
}

// `Legacy` draws as Arimo does at half again the size: Studio's
// `GetTextSize` gives "Click me" 127x36 in `Legacy` at 24, as in Arimo at 36.
#[test]
fn a_legacy_line_is_half_again_its_text_size() {
    let face = Face::named("LegacyArial", 400, false);
    let mut fonts = believing(&face.family, &[(400, false)]);

    let buffer = fonts.shape(&plain(face, 24.0), 24.0, None, None);
    assert_eq!(buffer.metrics(), Metrics::new(36.5 / em::FALLBACK, 36.0));
}

// A face that lands sizes its em off its own ascent plus descent, the box
// Roblox fits into `TextSize`: Manrope's hhea is 2132 + 600 of 2000 units.
#[test]
fn a_landed_face_takes_its_em_from_its_own_ascent_and_descent() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/fonts/Manrope-Regular.ttf"
    ))
    .unwrap();
    assert_eq!(em::line_ems(&bytes), Some(2732.0 / 2000.0));
    assert_eq!(em::line_ems(&[1, 2, 3]), None);

    let face = Face::named("Manrope", 400, false);
    let asset = AssetRef::Native("fonts/Manrope-Regular.ttf".to_string());
    let mut library = Library::default();
    library.families.insert(
        face.family.clone(),
        Family {
            name: "Manrope".to_string(),
            faces: vec![Entry {
                weight: 400,
                italic: false,
                asset: asset.clone(),
            }],
        },
    );
    library.faces.insert(asset, Arc::new(bytes));
    let mut fonts = Typesetter::new();
    assert!(fonts.adopt(&library, std::slice::from_ref(&face)));

    let buffer = fonts.shape(&plain(face.clone(), 26.82), 26.82, None, None);
    assert!((buffer.metrics().font_size - 20.0).abs() < 1e-4);
    assert_eq!(buffer.metrics().line_height, 26.82);

    // An advance lands on a 128th of a pixel, as Studio's do, and nothing
    // rounds a letter to a whole one.
    let mut text = plain(face, 26.82);
    text.spans = vec![GuiTextSpan::plain("n")];
    let buffer = fonts.shape(&text, 26.82, None, None);
    let one = fonts.line_width(&buffer.layout_runs().next().unwrap());
    assert_eq!(one * 128.0, (one * 128.0).round());
    assert_ne!(one, one.round());
    let many = "n".repeat(100);
    text.spans = vec![GuiTextSpan::plain(&many)];
    let [width, _] = fonts.measure(&text, 26.82, None);
    assert_eq!(
        width,
        (one * 100.0 + 0.75).floor(),
        "only the line as a whole does"
    );
}

// A family with a single regular face serves a bold request with that
// face, as Roblox does, rather than with some bold system font, and
// asks for it dilated once the request reaches SemiBold.
#[test]
fn a_weight_the_family_lacks_shapes_in_the_face_that_landed_emboldened() {
    let face = Face::named("Believed", 700, false);
    let mut fonts = believing(&face.family, &[(400, false)]);

    let attrs = attrs_of(&mut fonts, face.clone());
    assert_eq!(
        attrs.family_owned,
        cosmic_text::FamilyOwned::Name("Believed".into())
    );
    assert_eq!(attrs.weight, Weight(400));
    assert_eq!(attrs.cache_key_flags, FAKE_BOLD);

    // Medium is not bold: the regular face as it is.
    let medium = Face::named("Believed", 500, false);
    assert_eq!(
        attrs_of(&mut fonts, medium).cache_key_flags,
        CacheKeyFlags::empty()
    );

    // Only a family that never landed keeps the request as asked, for
    // the fallback to make of what it can.
    let unknown = Face::named("Unknown", 700, false);
    let attrs = attrs_of(&mut fonts, unknown);
    assert_eq!(attrs.family_owned, cosmic_text::FamilyOwned::SansSerif);
    assert_eq!(attrs.weight, Weight(700));
    assert_eq!(attrs.cache_key_flags, CacheKeyFlags::empty());
}

// A face the family really has at (or nearest) the weight is never
// synthesised over.
#[test]
fn a_real_bold_face_is_preferred_to_a_synthesised_one() {
    let face = Face::named("Believed", 700, false);
    let mut fonts = believing(&face.family, &[(400, false), (700, false)]);

    let attrs = attrs_of(&mut fonts, face);
    assert_eq!(attrs.weight, Weight(700));
    assert_eq!(attrs.cache_key_flags, CacheKeyFlags::empty());

    // 600 lands on the 700 face, bold enough already.
    let semi = Face::named("Believed", 600, false);
    let attrs = attrs_of(&mut fonts, semi);
    assert_eq!(attrs.weight, Weight(700));
    assert_eq!(attrs.cache_key_flags, CacheKeyFlags::empty());
}

// The requested slant stays on the attributes whether or not the family
// has an italic face: cosmic-text slants an upright face itself when it
// is asked for italic and the face it matched is not.
#[test]
fn an_italic_request_keeps_its_style_for_the_face_to_be_slanted() {
    let face = Face::named("Believed", 400, true);
    let mut fonts = believing(&face.family, &[(400, false)]);
    let attrs = attrs_of(&mut fonts, face.clone());
    assert_eq!(attrs.style, Style::Italic);
    assert_eq!(attrs.weight, Weight(400));

    // With a real italic face, that face at its own weight.
    let mut fonts = believing(&face.family, &[(400, false), (300, true)]);
    let attrs = attrs_of(&mut fonts, face);
    assert_eq!(attrs.style, Style::Italic);
    assert_eq!(attrs.weight, Weight(300));
}

// The dilated bitmap of a glyph is wider and taller than the plain one,
// by about `FAKE_BOLD_EM` of the em each side. Shaped in the system's
// sans-serif, since no Roblox face is on hand; skipped where there is
// no system font either.
#[test]
fn a_fake_bold_glyph_is_dilated_by_the_em_fraction() {
    let mut fonts = Typesetter::new();
    let mut text = plain(Face::named("Unknown", 400, false), 48.0);
    text.spans = vec![GuiTextSpan::plain("H")];
    let buffer = fonts.shape(&text, 48.0, None, None);
    let Some(glyph) = buffer
        .layout_runs()
        .next()
        .and_then(|run| run.glyphs.first().cloned())
    else {
        return;
    };
    let plain_key = glyph.physical((0.0, 0.0), 1.0).cache_key;
    let bold_key = CacheKey {
        flags: plain_key.flags | FAKE_BOLD,
        ..plain_key
    };
    let (Some(plain), Some(bold)) = (fonts.glyph(plain_key), fonts.glyph(bold_key)) else {
        return;
    };
    // A 40 px em (48 / 1.2) dilates 1.67 px a side: 3 px across, give
    // or take the rasteriser's rounding.
    let grown = |bold: u32, plain: u32| (2..=5).contains(&(bold as i32 - plain as i32));
    assert!(grown(bold.width, plain.width), "{plain:?} -> {bold:?}");
    assert!(grown(bold.height, plain.height), "{plain:?} -> {bold:?}");
    assert!(
        bold.left <= plain.left && bold.top >= plain.top,
        "{plain:?} -> {bold:?}"
    );
}

// A face file that will not parse, a truncated download, a cloud asset
// that turned out not to be a font, must not be taken as the family: its
// text keeps shaping in the fallback, and the file is not tried again.
#[test]
fn a_face_that_is_not_a_font_is_never_adopted() {
    let face = Face::named("Shelf", 400, false);
    let asset = AssetRef::Native("fonts/Shelf-Regular.ttf".to_string());
    let mut library = Library::default();
    library.families.insert(
        face.family.clone(),
        Family {
            name: "Shelf".to_string(),
            faces: vec![Entry {
                weight: 400,
                italic: false,
                asset: asset.clone(),
            }],
        },
    );
    library.faces.insert(asset.clone(), Arc::new(vec![1, 2, 3]));
    let mut fonts = Typesetter::new();

    assert!(!fonts.adopt(&library, std::slice::from_ref(&face)));
    assert!(!fonts.knows(&face));
    assert!(fonts.loaded.contains_key(&asset), "not worth a second try");
    assert!(!fonts.adopt(&library, std::slice::from_ref(&face)));
}

// A layout measures and shapes every label again after each edit; what
// did not change must come from the caches, and what did must not.
#[test]
fn a_repeated_measurement_or_shape_is_served_from_the_cache() {
    let mut fonts = Typesetter::new();
    let text = plain(Face::named("Believed", 400, false), 24.0);
    let first = fonts.measure(&text, 24.0, Some(100.0));
    assert_eq!(fonts.measure(&text, 24.0, Some(100.0)), first);
    assert_eq!(fonts.measured.len(), 1);
    fonts.measure(&text, 30.0, Some(100.0));
    fonts.measure(&text, 24.0, Some(50.0));
    assert_eq!(
        fonts.measured.len(),
        3,
        "a new size or width is a new entry"
    );

    let shaped = fonts.shape_cached(&text, 24.0, None, None);
    let again = fonts.shape_cached(&text, 24.0, None, None);
    assert_eq!(fonts.bounds(&shaped), fonts.bounds(&again));
    let mut recoloured = text.clone();
    recoloured.color = [0.0; 3];
    fonts.shape_cached(&recoloured, 24.0, None, None);
    assert_eq!(fonts.shaped.len(), 2, "a colour is shaped into the buffer");
    assert_eq!(fonts.measure(&recoloured, 24.0, Some(100.0)), first);
    assert_eq!(fonts.measured.len(), 3, "and is no part of a measurement");
}

mod script;
mod studio;

// Two families naming the same face file, as Roblox's `LegacyArial.json` and
// `Arimo.json` both name `Arimo-Regular.ttf`: the file loads once, and the
// family that comes second still draws in it rather than in the fallback.
#[test]
fn two_families_sharing_a_face_file_both_draw_in_it() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/fonts/Manrope-Regular.ttf"
    ))
    .unwrap();
    let asset = AssetRef::Native("fonts/Manrope-Regular.ttf".to_string());
    let first = Face::named("Manrope", 400, false);
    let second = Face::named("LegacyManrope", 400, false);
    let mut library = Library::default();
    for face in [&first, &second] {
        library.families.insert(
            face.family.clone(),
            Family {
                name: "whatever the JSON says".to_string(),
                faces: vec![Entry {
                    weight: 400,
                    italic: false,
                    asset: asset.clone(),
                }],
            },
        );
    }
    library.faces.insert(asset, Arc::new(bytes));
    let mut fonts = Typesetter::new();

    assert!(fonts.adopt(&library, std::slice::from_ref(&first)));
    assert!(!fonts.knows(&second));
    assert!(fonts.adopt(&library, &[first.clone(), second.clone()]));
    assert!(fonts.knows(&second));
    assert!(!fonts.adopt(&library, &[first.clone(), second.clone()]));
    assert_eq!(
        fonts.measure(&plain(second, 20.0), 20.0, None),
        fonts.measure(&plain(first, 20.0), 20.0, None)
    );
}

// Each weight's file may name a family of its own, as Montserrat's do: the
// weight that landed second drew in a system font.
#[test]
fn every_weight_of_a_family_draws_in_its_own_file() {
    let file = |weight: &str| AssetRef::Native(format!("fonts/Manrope-{weight}.ttf"));
    let bytes = |weight: &str| {
        let fonts = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/fonts");
        Arc::new(std::fs::read(format!("{fonts}/Manrope-{weight}.ttf")).unwrap())
    };
    let weights = [("Regular", 400), ("Medium", 500)];
    let mut library = Library::default();
    let family = Face::named("Manrope", 400, false).family;
    library.families.insert(
        family,
        Family {
            name: "Manrope".to_string(),
            faces: weights
                .map(|(name, weight)| Entry {
                    weight,
                    italic: false,
                    asset: file(name),
                })
                .to_vec(),
        },
    );
    for (name, _) in weights {
        library.faces.insert(file(name), bytes(name));
    }
    let faces = weights.map(|(_, weight)| Face::named("Manrope", weight, false));
    let width = |wanted: &[&Face], face: &Face| {
        let mut fonts = Typesetter::new();
        for face in wanted {
            assert!(fonts.adopt(&library, std::slice::from_ref(*face)));
        }
        fonts.measure(&plain(face.clone(), 400.0), 400.0, None)
    };
    for face in &faces {
        let alone = width(&[face], face);
        assert_eq!(width(&[&faces[0], &faces[1]], face), alone);
        assert_eq!(width(&[&faces[1], &faces[0]], face), alone);
    }
}
