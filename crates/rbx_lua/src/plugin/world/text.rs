//! Text measurement without a font renderer, for when nothing better is set.

struct Metrics {
    width: f32,
    lines: u32,
}

/// Advance of one character in units of the text size. Roblox does not
/// publish its font metrics, so this is a coarse per-class estimate.
fn advance(c: char) -> f32 {
    if c == ' ' || "ilj.,!|'".contains(c) {
        0.3
    } else if c.is_ascii_uppercase() || c.is_ascii_digit() || c == 'W' || c == 'M' {
        0.6
    } else {
        0.5
    }
}

fn measure(text: &str, size: f32, limit: f32) -> Metrics {
    let mut lines = 1;
    let mut widest = 0.0f32;
    let mut current = 0.0f32;
    for c in text.chars() {
        if c == '\n' {
            lines += 1;
            widest = widest.max(current);
            current = 0.0;
            continue;
        }
        let step = advance(c) * size;
        if limit > 0.0 && current + step > limit && current > 0.0 {
            lines += 1;
            widest = widest.max(current);
            current = 0.0;
        }
        current += step;
    }
    Metrics {
        width: widest.max(current),
        lines,
    }
}

/// (width, height) of `text` at `size`, wrapping at `limit` (0 for none).
pub(crate) fn text_size(text: &str, size: f32, limit: f32) -> [f32; 2] {
    let metrics = measure(text, size, limit);
    [metrics.width, metrics.lines as f32 * size]
}
