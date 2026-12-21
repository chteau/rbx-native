//! What Studio does to a written value that is out of a property's range: it
//! stores the nearest one that fits rather than raising. Every bound here was
//! read back in Studio 0.751.

use rbx_dom::{Color3Data, Ref, Variant, Vector3Data};

use crate::ctx::Ctx;

/// `variant` as Studio stores it in `referent`'s property `name`.
pub(super) fn settle(ctx: &Ctx, referent: Ref, name: &str, variant: Variant) -> Variant {
    let is = |class: &str| {
        ctx.dom()
            .get_or_destroyed(referent)
            .is_some_and(|i| ctx.database().is_subclass_of(i.class(), class))
    };
    match (name, variant) {
        ("Size" | "size", Variant::Vector3(size)) if is("BasePart") => {
            let axis = |v: f32| v.clamp(0.001, 2048.0);
            Variant::Vector3(Vector3Data {
                x: axis(size.x),
                y: axis(size.y),
                z: axis(size.z),
            })
        }
        // A whole number of pixels, though the property is a float.
        ("TextSize", Variant::Float32(size))
            if is("TextLabel") || is("TextButton") || is("TextBox") =>
        {
            Variant::Float32(size.trunc().clamp(1.0, 100.0))
        }
        ("MaxTextSize" | "MinTextSize", Variant::Int32(size)) if is("UITextSizeConstraint") => {
            Variant::Int32(size.clamp(1, 100))
        }
        ("MaxVisibleGraphemes", Variant::Int32(count)) => Variant::Int32(count.max(-1)),
        ("BorderSizePixel" | "ScrollBarThickness", Variant::Int32(size)) if is("GuiObject") => {
            Variant::Int32(size.max(0))
        }
        ("StarCount", Variant::Int32(count)) if is("Sky") => Variant::Int32(count.max(0)),
        ("Segments", Variant::Int32(count)) if is("Beam") => Variant::Int32(count.max(1)),
        ("Health", Variant::Float32(health)) if is("Humanoid") => {
            Variant::Float32(health.min(max_health(ctx, referent)).max(0.0))
        }
        (_, variant) => variant,
    }
}

fn max_health(ctx: &Ctx, humanoid: Ref) -> f32 {
    let dom = ctx.dom();
    let stored = dom
        .get_or_destroyed(humanoid)
        .and_then(|i| ctx.database().stored_or_default(i, "MaxHealth"));
    match stored {
        Some((_, Variant::Float32(max))) => *max,
        _ => 100.0,
    }
}

/// A part's colour as its bytes. Studio cuts each channel to an integer and
/// packs the three into one word without masking them, so a channel over 1
/// or below 0 wraps round and spills into the ones after it:
/// `Color3.new(2, -1, 0.5)` reads back as 254, 1, 255.
pub(super) fn part_color(color: &Color3Data) -> [u8; 3] {
    let channel = |v: f32| (v * 255.0) as i32;
    let packed = channel(color.r) | (channel(color.g) << 8) | (channel(color.b) << 16);
    let [r, g, b, _] = packed.to_le_bytes();
    [r, g, b]
}
