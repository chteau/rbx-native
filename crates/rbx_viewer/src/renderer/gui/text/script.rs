//! `TextBounds` and `TextFits` for the run-time engine's scripts, measured
//! with the faces the screen draws in, so a script sizing a frame by its
//! label gets the label as drawn.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use rbx_dom::Variant;

use super::MEASURER;
use crate::scene::{gui_read_text, gui_script_bounds, GuiText, GuiTextMeasure};

/// Bumped whenever the shared typesetter takes a new face: what was measured
/// before it, in the fallback face, is stale.
static FACES: AtomicU64 = AtomicU64::new(0);

pub(super) fn faces_changed() {
    FACES.fetch_add(1, Ordering::Relaxed);
}

/// Changes whenever [`text_fit`] could answer differently for the same text.
pub fn text_faces_generation() -> u64 {
    FACES.load(Ordering::Relaxed)
}

/// `TextBounds` and `TextFits` of the text object with `properties` in a box
/// `area` pixels big (its own `UIPadding` already taken off) under a
/// `UIScale` of `scale`, which draws the text at `TextSize` times that, in
/// screen pixels like the bounds. `size_bounds` is its
/// `UITextSizeConstraint`'s `MinTextSize` and `MaxTextSize`. With no
/// renderer up (a headless run) there are no faces at all, and a coarse
/// per-character estimate stands in rather than loading the system's fonts.
pub fn text_fit(
    properties: &BTreeMap<String, Variant>,
    area: [f32; 2],
    scale: f32,
    size_bounds: Option<(f32, f32)>,
) -> ([f32; 2], bool) {
    let mut text = gui_read_text(
        properties,
        false,
        size_bounds.map(|(min, max)| (min * scale, max * scale)),
    );
    text.size *= scale;
    let area = area.map(|length| length * scale);
    let mut measurer = MEASURER.lock().unwrap_or_else(|e| e.into_inner());
    match measurer.as_mut() {
        Some(typesetter) => gui_script_bounds(&text, area, typesetter),
        None => gui_script_bounds(&text, area, &mut Estimate),
    }
}

/// Advances by character class, in units of the text size, wrapping at
/// spaces: enough for a headless run's layout to give text some size.
struct Estimate;

impl GuiTextMeasure for Estimate {
    fn measure(&mut self, text: &GuiText, size: f32, max_width: Option<f32>) -> [f32; 2] {
        let advance = |c: char| match c {
            ' ' | 'i' | 'l' | 'j' | '.' | ',' | '!' | '|' | '\'' => 0.3,
            c if c.is_ascii_uppercase() || c.is_ascii_digit() => 0.6,
            _ => 0.5,
        } * size;
        let content: String = text.spans.iter().map(|span| span.text.as_str()).collect();
        let (mut widest, mut lines) = (0.0f32, 0);
        for line in content.split('\n') {
            let mut width = 0.0f32;
            lines += 1;
            for word in line.split_inclusive(' ') {
                let step: f32 = word.chars().map(advance).sum();
                if max_width.is_some_and(|limit| width > 0.0 && width + step > limit) {
                    widest = widest.max(width);
                    width = 0.0;
                    lines += 1;
                }
                width += step;
            }
            widest = widest.max(width);
        }
        [widest, lines as f32 * size * text.line_height]
    }
}
