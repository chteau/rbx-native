//! Text measured for the layout: `TextBounds`, `TextFits` and the size an
//! `AutomaticSize` label grows to. The editor hands in the renderer's own
//! typesetter ([`set_text_fitter`]), so a script reads the label as it is
//! drawn; without one, a coarse estimate. A layout runs every frame and
//! shaping is the costly part, so each object keeps what it measured until
//! its text properties, the box it is measured in or the faces change.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

use rbx_dom::{Ref, Variant, WeakDom};

/// Measures text objects the way they are drawn.
pub trait TextFitter: Send + Sync {
    /// `TextBounds` and `TextFits` of the text object with `properties` in
    /// a box `area` pixels big (its own `UIPadding` already taken off),
    /// under a `UIScale` of `scale` (the text drawn at `TextSize` times
    /// that, the bounds in screen pixels), with its `UITextSizeConstraint`'s
    /// `MinTextSize` and `MaxTextSize`.
    fn fit(
        &self,
        properties: &rbx_dom::Properties,
        area: [f32; 2],
        scale: f32,
        size_bounds: Option<(f32, f32)>,
    ) -> ([f32; 2], bool);

    /// Changes whenever `fit` could answer differently for the same input
    /// (a face landed).
    fn generation(&self) -> u64;
}

static FITTER: LazyLock<RwLock<Option<Arc<dyn TextFitter>>>> = LazyLock::new(RwLock::default);

/// What every GUI layout measures text with from now on.
pub fn set_text_fitter(fitter: Arc<dyn TextFitter>) {
    *FITTER.write().unwrap_or_else(|e| e.into_inner()) = Some(fitter);
}

fn fitter() -> Option<Arc<dyn TextFitter>> {
    FITTER.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// How much larger than `TextSize` the `Legacy` face (a new label's
/// default) draws: Studio's `GetTextSize` gives "Click me" 127x36 in
/// `Legacy` at 24, as in Arimo at 36 (the renderer's `em.rs` has the same).
const LEGACY_SCALE: f32 = 1.5;

/// No typesetter: `TextService`'s measure (a coarse per-character estimate
/// unless one was set) at `TextSize`, wrapped where the box wraps it. A
/// scaled text is sized to its box, so it fits.
fn estimate(properties: &rbx_dom::Properties, area: [f32; 2], scale: f32) -> ([f32; 2], bool) {
    let text = match properties.get("Text") {
        Some(Variant::String(text)) => text.as_str(),
        _ => "",
    };
    // The face the renderer picks: `FontFace`, else the `Font` enum's.
    let family = match (properties.get("FontFace"), properties.get("Font")) {
        (Some(Variant::Font(font)), _) => Some(font.family.clone()),
        (_, Some(&Variant::Enum(font))) => rbx_dom::Font::from_legacy(font).map(|f| f.family),
        _ => None,
    };
    let legacy = family.is_none_or(|f| f.ends_with("fonts/families/LegacyArial.json"));
    let size = match properties.get("TextSize") {
        Some(Variant::Float32(size)) => *size,
        _ => 14.0,
    } * scale
        * if legacy { LEGACY_SCALE } else { 1.0 };
    let free_x = matches!(properties.get("AutomaticSize"), Some(Variant::Enum(1 | 3)));
    let wraps = matches!(properties.get("TextWrapped"), Some(Variant::Bool(true))) && !free_x;
    let area = area.map(|length| length * scale);
    let bounds =
        rbx_lua::server::measure_text(text, size, ("", 400, false), wraps.then_some(area[0]));
    let fits = matches!(properties.get("TextScaled"), Some(Variant::Bool(true)))
        || bounds[0] <= area[0] + 0.5 && bounds[1] <= area[1] + 0.5;
    (bounds, fits)
}

/// The properties a measurement reads.
const INPUTS: [&str; 9] = [
    "Text",
    "RichText",
    "FontFace",
    "Font",
    "TextSize",
    "TextScaled",
    "TextWrapped",
    "LineHeight",
    "AutomaticSize",
];

/// Boxes remembered per object: an automatic size measures in the box it
/// starts from and then settles in the one it grew to.
const AREAS: usize = 4;

/// A text object's `TextBounds` and `TextFits`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextFit {
    pub bounds: [f32; 2],
    pub fits: bool,
}

/// The box, `UIScale` and `UITextSizeConstraint` one measurement was in.
type Area = ([f32; 2], f32, Option<(f32, f32)>);

struct Known {
    inputs: Vec<Option<Variant>>,
    fits: Vec<(Area, TextFit)>,
}

#[derive(Default)]
pub(crate) struct Texts {
    generation: u64,
    known: HashMap<Ref, Known>,
}

/// The faces text is measured in now (see [`TextFitter::generation`]).
pub(super) fn generation() -> u64 {
    fitter().map_or(0, |fitter| fitter.generation())
}

impl Texts {
    /// Forgets objects gone from `dom`, and everything once a face lands.
    pub(crate) fn begin(&mut self, dom: &WeakDom) {
        let generation = generation();
        if generation != self.generation {
            self.generation = generation;
            self.known.clear();
        } else {
            self.known.retain(|r, _| dom.get(*r).is_some());
        }
    }

    /// `r`'s text in a box `area` pixels big, less its own padding, under
    /// a `UIScale` of `scale` (see [`TextFitter::fit`]).
    pub(crate) fn fit(
        &mut self,
        dom: &WeakDom,
        r: Ref,
        area: [f32; 2],
        scale: f32,
        size_bounds: Option<(f32, f32)>,
    ) -> TextFit {
        let Some(instance) = dom.get(r) else {
            return TextFit {
                bounds: [0.0; 2],
                fits: true,
            };
        };
        let properties = instance.properties();
        let known = self.known.entry(r).or_insert_with(|| Known {
            inputs: Vec::new(),
            fits: Vec::new(),
        });
        let same = known.inputs.len() == INPUTS.len()
            && INPUTS
                .iter()
                .zip(&known.inputs)
                .all(|(name, value)| properties.get(name) == value.as_ref());
        if !same {
            known.inputs = INPUTS.iter().map(|n| properties.get(n).cloned()).collect();
            known.fits.clear();
        }
        let at = (area, scale, size_bounds);
        if let Some((_, fit)) = known.fits.iter().find(|(known, _)| *known == at) {
            return *fit;
        }
        let (bounds, fits) = match fitter() {
            Some(fitter) => fitter.fit(properties, area, scale, size_bounds),
            None => estimate(properties, area, scale),
        };
        let fit = TextFit { bounds, fits };
        if known.fits.len() >= AREAS {
            known.fits.remove(0);
        }
        known.fits.push((at, fit));
        fit
    }
}
