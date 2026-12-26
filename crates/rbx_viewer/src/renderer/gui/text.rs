//! Shaping GUI text and rasterising its glyphs, with `cosmic-text`.
//!
//! One [`Typesetter`] serves the screen overlay and every in-world canvas: it
//! owns the font system (system fonts plus every Roblox face the loader has
//! landed), the swash rasteriser and the glyph atlas the quads sample. It is
//! also what the layout measures text with (see `scene::gui::TextMeasure`),
//! so `TextScaled` settles on the size the glyphs really take.

mod ask;
mod atlas;
mod edit;
mod em;
mod script;

use crate::hash::FastMap;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use cosmic_text::{
    fontdb, Align, Angle, Attrs, Buffer, CacheKey, CacheKeyFlags, Color, Ellipsize, FontSystem,
    Hinting, LayoutGlyph, LayoutRun, Metrics, Shaping, Style, SwashCache, SwashImage, Transform,
    UnderlineStyle, Weight, Wrap,
};
use rbx_assets::AssetRef;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Format, Vector};

use crate::fonts::{Entry, Face, Family, Library};
use crate::scene::{gui_span_face, GuiAlign, GuiText, GuiTextMeasure, GuiTextSpan};
pub(super) use atlas::{Glyph, GlyphAtlas};
pub(super) use edit::{scroll_to, SELECTED_TEXT, SELECTION};
pub use edit::{GuiTextEdit, GuiTextLine, GuiTextMap};
pub use script::{text_faces_generation, text_fit};

/// `Enum.FontWeight.SemiBold`: from here up a face is bold, Roblox's docs on
/// `Font.Bold` say it "becomes `true` if the weight is `SemiBold` or thicker"
/// so a request at or past it on a family whose nearest face falls short
/// is served by dilating that face's outlines. The docs say nothing about
/// how Studio serves such a weight; that it synthesises one is measured
/// (Fredoka One, a single-face family, at 600: strokes half again as thick).
const SEMI_BOLD: u16 = 600;

/// How far each side of an outline moves out for a synthesised bold, in
/// ems: FreeType's classic `FT_GlyphSlot_Embolden` strength, which against a
/// Studio capture of Fredoka One at 600 lands the chevrons' stroke within a
/// pixel.
const FAKE_BOLD_EM: f32 = 1.0 / 24.0;

/// Asks [`Typesetter::glyph`] for the dilated outline. cosmic-text has no
/// such flag of its own (it synthesises italic, not bold); this is a bit it
/// leaves unused, carried through shaping untouched to the glyph's cache
/// key, which is what tells one glyph's bitmap from another.
const FAKE_BOLD: CacheKeyFlags = CacheKeyFlags::from_bits_retain(1 << 8);

pub(super) struct Typesetter {
    system: FontSystem,
    cache: SwashCache,
    /// For the glyphs [`SwashCache`] cannot draw: the synthesised bold ones.
    scaler: ScaleContext,
    pub(super) atlas: GlyphAtlas,
    /// Family JSON reference → the faces of it that have landed, under the
    /// family name fontdb filed them by, which is the name inside the face
    /// file, not the JSON's `name`.
    families: HashMap<AssetRef, Family>,
    /// Face file → its line box in ems (see [`em`]).
    ems: HashMap<AssetRef, f32>,
    /// Every face file already handed to the font system, with the family
    /// name fontdb filed it under (`None` when it held no face).
    loaded: HashMap<AssetRef, Option<String>>,
    /// Bounds already measured, by what decides them (see [`measure_key`]).
    /// A `TextScaled` label measures its whole string once per step of the
    /// size search on every layout, and a layout follows every edit, so a
    /// canvas drag through a text-heavy screen was spent re-shaping labels
    /// nothing had changed. Dropped whenever a face lands, which is the one
    /// thing that changes a measurement without changing the text.
    measured: FastMap<u64, [f32; 2]>,
    /// Buffers already shaped for drawing, by the whole text (colours
    /// included: a decoration takes its colour from the shaping) and what
    /// it was shaped to. Dropped with [`Typesetter::measured`].
    shaped: FastMap<u64, Arc<Buffer>>,
    /// A face's kerning between two characters, in ems, for the pairs
    /// cosmic-text shapes apart (see [`Typesetter::glyph_xs`]).
    kerns: HashMap<(fontdb::ID, char, char), f32>,
    /// A glyph's advance and its face's em in font units, off the face's
    /// `hmtx` and `head`: read for every glyph of every line a GUI draws,
    /// and the face's tables are parsed again on each read.
    advances: HashMap<(fontdb::ID, u16), (f32, f32)>,
    /// The `TextBox` being typed in, drawn with its selection (see
    /// [`edit`]), and where the last draw put its characters.
    pub(super) edit: Option<GuiTextEdit>,
    pub(super) edit_map: Option<GuiTextMap>,
    /// Target pixels per layout pixel the glyphs are rasterized at: above 1
    /// for a zoomed editor canvas, so text is drawn at the size it shows at
    /// rather than blown up. The layout itself never sees it.
    pub(super) raster: f32,
}

/// More measurements than any one screen holds; past it the cache starts
/// over rather than growing without end across edits that change the text.
const MEASURED_CAP: usize = 16_384;

/// The glyph atlas side (16 MB of RGBA) past which a change of raster scale
/// starts it over rather than packing the new scale's glyphs beside the old.
const FORGET_GLYPHS_FROM: u32 = 2048;

/// Everything a measurement depends on, the runs and the face, the size
/// the spans scale from, the spacing, the wrapping, and the size and width
/// asked for, and nothing it does not (colour, alignment, the stroke).
fn measure_key(text: &GuiText, size: f32, max_width: Option<f32>) -> u64 {
    let spans: Vec<_> = text
        .spans
        .iter()
        .map(|span| {
            (
                &span.text,
                span.bold,
                span.italic,
                span.size,
                &span.family,
                span.weight,
            )
        })
        .collect();
    hashed(format_args!(
        "{spans:?}|{:?}|{}|{}|{}|{}|{size}|{max_width:?}",
        text.face, text.size, text.line_height, text.wrapped, text.scaled
    ))
}

/// What `args` would print, hashed as it is printed: a key is looked up for
/// every label on every layout, and spelled out it was a string allocated
/// and grown each time.
fn hashed(args: std::fmt::Arguments) -> u64 {
    struct Hashing(std::hash::DefaultHasher);
    impl std::fmt::Write for Hashing {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            std::hash::Hasher::write(&mut self.0, text.as_bytes());
            Ok(())
        }
    }
    let mut hashing = Hashing(Default::default());
    let _ = std::fmt::Write::write_fmt(&mut hashing, args);
    std::hash::Hasher::finish(&hashing.0)
}

/// The system's fonts, read once for every renderer and each file left
/// mapped. cosmic-text looks into every one of them the first time a weight
/// is asked for, which opened hundreds of files in the middle of a frame,
/// again after each face that landed.
#[cfg(not(target_arch = "wasm32"))]
fn system_fonts() -> FontSystem {
    static READ: std::sync::OnceLock<(String, fontdb::Database)> = std::sync::OnceLock::new();
    let (locale, db) = READ.get_or_init(|| {
        let (locale, mut db) = FontSystem::new().into_locale_and_db();
        let faces: Vec<_> = db.faces().map(|face| face.id).collect();
        for face in faces {
            // SAFETY: only read, as cosmic-text maps any face it draws with.
            unsafe { db.make_shared_face_data(face) };
        }
        (locale, db)
    });
    FontSystem::new_with_locale_and_db(locale.clone(), db.clone())
}

#[cfg(target_arch = "wasm32")]
fn system_fonts() -> FontSystem {
    FontSystem::new()
}

impl Typesetter {
    /// Starts from the system's fonts: text in a family that has not landed
    /// yet, or never will, a face behind a cloud id with no API key, shapes
    /// in the locale's sans-serif rather than vanishing.
    pub(super) fn new() -> Self {
        Typesetter {
            system: system_fonts(),
            cache: SwashCache::new(),
            scaler: ScaleContext::new(),
            atlas: GlyphAtlas::new(),
            families: HashMap::new(),
            ems: HashMap::new(),
            loaded: HashMap::new(),
            measured: FastMap::default(),
            shaped: FastMap::default(),
            kerns: HashMap::new(),
            advances: HashMap::new(),
            edit: None,
            edit_map: None,
            raster: 1.0,
        }
    }

    /// Loads every face in `wanted` whose bytes `library` has and this has
    /// not taken yet. `true` when anything was added, which is the caller's
    /// cue that text already laid out has to be shaped again.
    pub(super) fn adopt(&mut self, library: &Library, wanted: &[Face]) -> bool {
        let mut added = false;
        for face in wanted {
            let Some(entry) = library.entry_of(face) else {
                continue;
            };
            let Some(bytes) = library.faces.get(&entry.asset) else {
                continue;
            };
            if let Some(name) = self.loaded.get(&entry.asset) {
                // A file two families name is loaded once, and the second
                // family still has to learn the name it goes by: Roblox's
                // `LegacyArial.json` and `Arimo.json` both name
                // `Arimo-Regular.ttf`.
                if let Some(name) = name.clone() {
                    added |= self.file_under(face, entry, name);
                }
                continue;
            }
            self.loaded.insert(entry.asset.clone(), None);
            let db = self.system.db_mut();
            let known: HashSet<_> = db.faces().map(|info| info.id).collect();
            db.load_font_data(bytes.to_vec());
            let fresh: Vec<_> = db
                .faces()
                .filter(|info| !known.contains(&info.id))
                .cloned()
                .collect();
            if let (false, Some(ems)) = (fresh.is_empty(), em::line_ems(bytes)) {
                self.ems.insert(entry.asset.clone(), ems);
            }
            for mut info in fresh {
                // The family JSON, not the face's own OS/2 table, says what a
                // face weighs: Roblox's `GothamSSm-Bold.otf` calls itself
                // regular and its Book face lighter still, so matched on the
                // tables a 400 request lands on Bold. Re-filed under the
                // JSON's weight and style, `FontFace.weight` picks the face
                // Roblox picks. The family name does come from the tables
                // ("Gotham SSm" for `GothamSSm.json`), being what fontdb
                // matches on.
                let db = self.system.db_mut();
                db.remove_face(info.id);
                info.weight = Weight(entry.weight);
                info.style = match entry.italic {
                    true => Style::Italic,
                    false => Style::Normal,
                };
                let name = info.families.first().map(|(name, _)| name.clone());
                db.push_face_info(info);
                if let Some(name) = name {
                    self.loaded.insert(entry.asset.clone(), Some(name.clone()));
                    self.file_under(face, entry, name);
                    added = true;
                }
            }
        }
        if added {
            self.measured.clear();
            self.shaped.clear();
        }
        added
    }

    /// Files `entry` under `face`'s family, known to fontdb as `name`.
    /// `true` when the family did not have it yet.
    fn file_under(&mut self, face: &Face, entry: &Entry, name: String) -> bool {
        let family = self
            .families
            .entry(face.family.clone())
            .or_insert_with(|| Family {
                name,
                faces: Vec::new(),
            });
        let fresh = !family.faces.contains(entry);
        if fresh {
            family.faces.push(entry.clone());
        }
        fresh
    }

    /// Whether `face`'s family has landed, for a test to check on.
    #[cfg(test)]
    pub(super) fn knows(&self, face: &Face) -> bool {
        self.families.contains_key(&face.family)
    }

    /// Shapes `text` at `size` pixels per line, wrapping at `width` where the
    /// text wraps at all, with every line aligned left: the quads align each
    /// line themselves, which is the only way an unwrapped line, one with no
    /// box width to align inside, can be centred.
    ///
    /// `size` is a line box, the face's own ascent plus descent tall (see
    /// [`em`]), and `LineHeight` scales the
    /// spacing between lines on top of that (the docs' "multiple of the
    /// font's em square" read as a multiple of `TextSize`, since 1.0 has to
    /// give lines `TextSize` tall). cosmic-text centres a face's ascent plus
    /// descent inside the line, which is where Studio's baseline lands.
    pub(super) fn shape(
        &mut self,
        text: &GuiText,
        size: f32,
        width: Option<f32>,
        ellipsize: Option<Ellipsize>,
    ) -> Buffer {
        let Typesetter {
            system,
            families,
            ems,
            loaded,
            ..
        } = self;
        let metrics_of = |face: &Face, size: f32| {
            let line = em::line_box(face, size);
            Metrics::new(
                em::em_px(line, em::line_em(families, ems, face)),
                line * text.line_height,
            )
        };
        // No face at all: a browser has no system fonts to fall back on, and
        // until the place's own faces stream in cosmic-text would panic
        // looking for a default. The text lays out empty and is shaped
        // again once they land (see `Typesetter::adopt`). A `TextSize` of 0
        // (or a `TextScaled` box with no room) draws nothing either, and
        // cosmic-text can't lay out lines no pixels tall.
        if size <= 0.0 || system.db().faces().next().is_none() {
            return Buffer::new_empty(metrics_of(&text.face, size.max(1.0)));
        }
        // A `<font size>` scales with `TextScaled` like the base size does.
        let scale = size / text.size.max(1.0);
        let mut buffer = Buffer::new(system, metrics_of(&text.face, size));
        buffer.set_size(width, None);
        // Not cosmic-text's own hinting, which rounds an advance plainly:
        // `glyph_xs` rounds each the way Studio does.
        buffer.set_hinting(Hinting::Disabled);
        // `TextScaled` never breaks inside a word: the real client shrinks
        // the text until its longest word fits ("Scaled" over "text" in a
        // 110 px box, `gui_text_scaled`), where a word wider than a wrapped
        // box is broken.
        buffer.set_wrap(match (text.scaled, text.wrapped) {
            (true, _) => Wrap::Word,
            (false, true) => Wrap::WordOrGlyph,
            (false, false) => Wrap::None,
        });
        if let Some(ellipsize) = ellipsize {
            buffer.set_ellipsize(ellipsize);
        }

        let base = attrs(families, loaded, &text.face);
        let spans: Vec<(&str, Attrs)> = text
            .spans
            .iter()
            .enumerate()
            .map(|(index, span)| {
                let face = gui_span_face(&text.face, span);
                let mut attrs = attrs(families, loaded, &face).metadata(index);
                // A span in another face, or at a `<font size>`, takes that
                // face's own em at its own line box.
                if span.size.is_some() || face != text.face {
                    attrs = attrs.metrics(metrics_of(&face, span.size.map_or(size, |s| s * scale)));
                }
                // Only decorations read this colour (glyphs go by `metadata`,
                // which keeps the full-precision one): a byte per channel is
                // plenty for an underline.
                attrs = attrs.color(quantised(
                    span.color.unwrap_or(text.color),
                    span.alpha.unwrap_or(text.alpha),
                ));
                if span.underline {
                    attrs.text_decoration.underline = UnderlineStyle::Single;
                }
                attrs.text_decoration.strikethrough = span.strike;
                (span.text.as_str(), attrs)
            })
            .collect();
        buffer.set_rich_text(spans, &base, Shaping::Advanced, Some(Align::Left));
        buffer.shape_until_scroll(system, false);
        buffer
    }

    /// [`Typesetter::shape`], reusing the buffer an identical call shaped
    /// before, a layout follows every edit, and most text on a screen is
    /// not what the edit touched.
    pub(super) fn shape_cached(
        &mut self,
        text: &GuiText,
        size: f32,
        width: Option<f32>,
        ellipsize: Option<Ellipsize>,
    ) -> Arc<Buffer> {
        let key = hashed(format_args!("{text:?}|{size}|{width:?}|{ellipsize:?}"));
        if let Some(buffer) = self.shaped.get(&key) {
            return Arc::clone(buffer);
        }
        let buffer = Arc::new(self.shape(text, size, width, ellipsize));
        if self.shaped.len() >= MEASURED_CAP {
            self.shaped.clear();
        }
        self.shaped.insert(key, Arc::clone(&buffer));
        buffer
    }

    /// Drops every rasterized glyph once the atlas has grown big, see
    /// [`GlyphAtlas::shrink_from`], along with the swash cache's copies:
    /// called when the raster scale changes, which owes every glyph a new
    /// bitmap anyway.
    pub(super) fn forget_glyphs(&mut self) {
        if self.atlas.shrink_from(FORGET_GLYPHS_FROM) {
            self.cache.image_cache.clear();
        }
    }

    /// The glyph's place in the atlas, rasterising it on first sight; `None`
    /// for one with no bitmap.
    pub(super) fn glyph(&mut self, key: CacheKey) -> Option<Glyph> {
        if let Some(known) = self.atlas.get(&key) {
            return known;
        }
        if key.flags.contains(FAKE_BOLD) {
            let image = self.embolden(key);
            return self.atlas.insert(key, image.as_ref());
        }
        let image = self.cache.get_image(&mut self.system, key).as_ref();
        self.atlas.insert(key, image)
    }

    /// The glyph as `SwashCache` would draw it, same sources, hinting and
    /// synthesised slant, with every outline pushed out `FAKE_BOLD_EM` of
    /// the em first. Roblox's own faces are static, so the variable-weight
    /// axis cosmic-text would also set is left alone.
    ///
    /// ponytail: the advances stay the face's own, so a run of synthesised
    /// bold sits `FAKE_BOLD_EM` tighter than Studio's; add the strength to
    /// each flagged glyph's advance in `shape` if that ever shows.
    fn embolden(&mut self, key: CacheKey) -> Option<SwashImage> {
        let font = self.system.get_font(key.font_id, key.font_weight)?;
        let size = f32::from_bits(key.font_size_bits);
        let mut scaler = self
            .scaler
            .builder(font.as_swash())
            .size(size)
            .hint(true)
            .build();
        Render::new(&[
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Outline,
        ])
        .format(Format::Alpha)
        .offset(Vector::new(key.x_bin.as_float(), key.y_bin.as_float()))
        .transform(
            key.flags
                .contains(CacheKeyFlags::FAKE_ITALIC)
                .then(|| Transform::skew(Angle::from_degrees(14.0), Angle::from_degrees(0.0))),
        )
        .embolden(size * FAKE_BOLD_EM)
        .render(&mut scaler, key.glyph_id)
    }
}

/// The typesetter `TextService` measures with, outside any renderer: it
/// takes every face a renderer's typesetter adopts, so a script measures
/// text with the glyphs the screen draws.
static MEASURER: std::sync::LazyLock<std::sync::Mutex<Option<Typesetter>>> =
    std::sync::LazyLock::new(Default::default);

/// Hands the faces a renderer just adopted to [`measure_text`]'s typesetter.
pub(super) fn share_faces(library: &Library, wanted: &[Face]) {
    let mut measurer = MEASURER.lock().unwrap_or_else(|e| e.into_inner());
    if measurer
        .get_or_insert_with(Typesetter::new)
        .adopt(library, wanted)
    {
        script::faces_changed();
    }
}

/// `text` at `size` pixels in a family (a `Font.Family` asset reference),
/// weight and slant, wrapping at `width`, as the GUI layout would size it.
pub fn measure_text(
    text: &str,
    size: f32,
    (family, weight, italic): (&str, u16, bool),
    width: Option<f32>,
) -> [f32; 2] {
    let face = AssetRef::parse(family)
        .ok()
        .filter(|f| *f != AssetRef::Empty)
        .map(|family| Face {
            family,
            weight,
            italic,
        })
        .unwrap_or_default();
    ask::ask(&face);
    let text = GuiText {
        spans: vec![GuiTextSpan::plain(text)],
        color: [1.0; 3],
        alpha: 1.0,
        size,
        scaled: false,
        wrapped: width.is_some(),
        x_align: GuiAlign::Start,
        y_align: GuiAlign::Start,
        face,
        line_height: 1.0,
        stroke: None,
        truncate: false,
        max_graphemes: None,
        automatic: [false; 2],
        size_bounds: None,
        clipped: false,
    };
    let mut measurer = MEASURER.lock().unwrap_or_else(|e| e.into_inner());
    measurer
        .get_or_insert_with(Typesetter::new)
        .measure(&text, size, width)
}

impl GuiTextMeasure for Typesetter {
    fn measure(&mut self, text: &GuiText, size: f32, max_width: Option<f32>) -> [f32; 2] {
        let key = measure_key(text, size, max_width);
        if let Some(&known) = self.measured.get(&key) {
            return known;
        }
        let buffer = self.shape(text, size, max_width, None);
        let measured = self.bounds(&buffer);
        if self.measured.len() >= MEASURED_CAP {
            self.measured.clear();
        }
        self.measured.insert(key, measured);
        measured
    }
}

/// The steps of a pixel an advance rounds to.
const STEPS: f32 = 128.0;

impl Typesetter {
    /// The widest line, in whole pixels as Studio's `TextBounds` has it (up
    /// from a quarter of one: 28.19 is 28 and 29.25 is 30), and the height of every line.
    pub(super) fn bounds(&mut self, buffer: &Buffer) -> [f32; 2] {
        buffer.layout_runs().fold([0.0f32, 0.0], |bounds, run| {
            [
                bounds[0].max((self.line_width(&run) + 0.75).floor()),
                bounds[1] + run.line_height,
            ]
        })
    }

    /// Where each of `run`'s glyphs lands, in its order, and how wide the
    /// line is, advanced the way Studio 0.751 advances them (its
    /// `TextService:GetTextSize`, letters repeated by the hundred at 19
    /// sizes): every advance rounds to a 128th of a pixel and only the line
    /// as a whole to a pixel. Older Studios rounded each letter to one.
    ///
    /// - the punctuation or digits a line starts with are their own run and
    ///   never kern into the first letter (`.T` is two glyph widths at the
    ///   start of a string, `x.T` is kerned).
    /// - a space kerns with its neighbours (Arimo's `A ` is 2 px narrower
    ///   than `A` and ` ` at 32), which cosmic-text, shaping word by word,
    ///   never shapes, so those pairs are shaped here.
    ///
    /// The glyphs keep their visual order, right to left lines too, from
    /// the line's first whole pixel.
    pub(super) fn glyph_xs(&mut self, run: &LayoutRun) -> (Vec<f32>, f32) {
        let glyphs = run.glyphs;
        let first_letter = run
            .text
            .char_indices()
            .find(|(_, c)| c.is_alphabetic())
            .map_or(usize::MAX, |(at, _)| at);
        let mut order: Vec<usize> = (0..glyphs.len()).collect();
        order.sort_by(|&a, &b| glyphs[a].x.total_cmp(&glyphs[b].x));
        let start = order.first().map_or(0.0, |&first| glyphs[first].x.round());
        let mut xs = vec![0.0; glyphs.len()];
        let mut x = start;
        for index in order {
            xs[index] = x;
            let glyph = &glyphs[index];
            let own = self.advance(glyph).unwrap_or(glyph.w);
            let leading = first_letter > 0
                && glyph.start < first_letter
                && glyphs
                    .get(index + 1)
                    .is_some_and(|next| next.start == first_letter);
            let next = glyphs.get(index + 1);
            let kern = match (
                leading,
                next.and_then(|next| self.spaced_kern(run, glyph, next)),
            ) {
                (true, _) => 0.0,
                (false, Some(kern)) => kern,
                (false, None) => glyph.w - own,
            };
            x += ((own + kern) * STEPS).round() / STEPS;
        }
        (xs, x - start)
    }

    /// How wide `run`'s glyphs lie, each advanced as `glyph_xs` does.
    pub(super) fn line_width(&mut self, run: &LayoutRun) -> f32 {
        match run.glyphs.is_empty() {
            true => run.line_w,
            false => self.glyph_xs(run).1,
        }
    }

    /// The glyph's advance in pixels before kerning, off its face's `hmtx`.
    fn advance(&mut self, glyph: &LayoutGlyph) -> Option<f32> {
        let key = (glyph.font_id, glyph.glyph_id);
        let (advance, units) = match self.advances.get(&key) {
            Some(&known) => known,
            None => {
                let font = self.system.get_font(glyph.font_id, glyph.font_weight)?;
                let units = f32::from(font.metrics().units_per_em);
                let advance = font
                    .as_swash()
                    .glyph_metrics(&[])
                    .advance_width(glyph.glyph_id);
                *self.advances.entry(key).or_insert((advance, units))
            }
        };
        (units > 0.0).then_some(advance * glyph.font_size / units)
    }

    /// The kerning in pixels between `glyph` and `next` when one of them is
    /// a space, which cosmic-text shapes as a word of its own; `None` for
    /// any other pair, kerned already.
    fn spaced_kern(
        &mut self,
        run: &LayoutRun,
        glyph: &LayoutGlyph,
        next: &LayoutGlyph,
    ) -> Option<f32> {
        let char_at = |at: usize| run.text.get(at..)?.chars().next();
        let (left, right) = (char_at(glyph.start)?, char_at(next.start)?);
        if !(left.is_whitespace() || right.is_whitespace())
            || glyph.font_id != next.font_id
            || glyph.font_size != next.font_size
        {
            return None;
        }
        let key = (glyph.font_id, left, right);
        if let Some(&kern) = self.kerns.get(&key) {
            return Some(kern * glyph.font_size);
        }
        let font = self.system.get_font(glyph.font_id, glyph.font_weight)?;
        let units = f32::from(font.metrics().units_per_em);
        let mut buffer = harfrust::UnicodeBuffer::new();
        buffer.push_str(&format!("{left}{right}"));
        buffer.guess_segment_properties();
        let shaped = font.shaper().shape(buffer, &[]);
        let (Some(info), Some(position)) = (
            shaped.glyph_infos().first(),
            shaped.glyph_positions().first(),
        ) else {
            return None;
        };
        let own = font
            .as_swash()
            .glyph_metrics(&[])
            .advance_width(info.glyph_id as u16);
        let kern = (position.x_advance as f32 - own) / units.max(1.0);
        self.kerns.insert(key, kern);
        Some(kern * glyph.font_size)
    }
}

/// The attributes one face shapes with: the family by the name fontdb knows
/// it under, at the weight of the face that landed nearest the request,
/// cosmic-text serves a weight only from a face of exactly that weight, so
/// asked for the 700 a family lacks it would pass over the family's lone 400
/// face for a system font. What that face cannot give is synthesised, as
/// Studio does: the style stays the requested one (cosmic-text slants a face
/// that has no italic of its own), and a bold weight on a face short of
/// [`SEMI_BOLD`] asks for [`FAKE_BOLD`]. The sans-serif fallback, at the
/// requested weight, while the family is unknown.
fn attrs<'a>(
    families: &'a HashMap<AssetRef, Family>,
    loaded: &'a HashMap<AssetRef, Option<String>>,
    face: &Face,
) -> Attrs<'a> {
    let landed = families
        .get(&face.family)
        .and_then(|family| Some((family, family.closest(face.weight, face.italic)?)));
    let (family, weight, flags) = match landed {
        Some((family, entry)) => (
            // The landed file's own name: `Montserrat-Medium.ttf` calls its
            // family "Montserrat Medium", so under the first file's name
            // the family's other weights came out in a system font.
            cosmic_text::Family::Name(
                loaded
                    .get(&entry.asset)
                    .and_then(Option::as_deref)
                    .unwrap_or(&family.name),
            ),
            entry.weight,
            match face.weight >= SEMI_BOLD && entry.weight < SEMI_BOLD {
                true => FAKE_BOLD,
                false => CacheKeyFlags::empty(),
            },
        ),
        None => (
            cosmic_text::Family::SansSerif,
            face.weight,
            CacheKeyFlags::empty(),
        ),
    };
    Attrs::new()
        .family(family)
        .weight(Weight(weight))
        .style(match face.italic {
            true => Style::Italic,
            false => Style::Normal,
        })
        .cache_key_flags(flags)
}

fn quantised(color: [f32; 3], alpha: f32) -> Color {
    let byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::rgba(byte(color[0]), byte(color[1]), byte(color[2]), byte(alpha))
}

/// A decoration's colour back out of the byte it was quantised to.
pub(super) fn unquantised(color: Color) -> ([f32; 3], f32) {
    let channel = |byte: u8| f32::from(byte) / 255.0;
    (
        [channel(color.r()), channel(color.g()), channel(color.b())],
        channel(color.a()),
    )
}

#[cfg(test)]
mod tests;
