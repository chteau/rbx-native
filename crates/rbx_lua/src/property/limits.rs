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
        ("ZIndex", Variant::Int32(index)) if is("UIStroke") => Variant::Int32(index.max(0)),
        ("TweenTime", Variant::Float32(time)) if is("UIPageLayout") => {
            Variant::Float32(time.max(0.01))
        }
        // One that isn't a number leaves the volume where it was.
        ("Volume", Variant::Float32(volume)) if is("AudioPlayer") || is("Sound") => {
            Variant::Float32(if volume.is_nan() {
                stored(ctx, referent, "Volume", if is("Sound") { 0.5 } else { 1.0 })
            } else {
                volume.clamp(0.0, 10.0)
            })
        }
        ("StarCount", Variant::Int32(count)) if is("Sky") => Variant::Int32(count.max(0)),
        ("Segments", Variant::Int32(count)) if is("Beam") => Variant::Int32(count.max(1)),
        ("Health", Variant::Float32(health)) if is("Humanoid") => Variant::Float32(
            health
                .min(stored(ctx, referent, "MaxHealth", 100.0))
                .max(0.0),
        ),
        ("WalkSpeed", Variant::Float32(speed)) if is("Humanoid") => {
            Variant::Float32(speed.max(0.0))
        }
        // The other limit wins: a least over the most is cut to it, and a most
        // under the least is raised to it. One that isn't a number is kept.
        ("CameraMinZoomDistance", Variant::Float32(least))
            if !least.is_nan() && (is("Player") || is("StarterPlayer")) =>
        {
            let most = stored(ctx, referent, "CameraMaxZoomDistance", 400.0);
            Variant::Float32(least.min(most).max(0.5))
        }
        ("CameraMaxZoomDistance", Variant::Float32(most))
            if !most.is_nan() && (is("Player") || is("StarterPlayer")) =>
        {
            let least = stored(ctx, referent, "CameraMinZoomDistance", 0.5);
            Variant::Float32(most.min(100_000.0).max(least).max(0.5))
        }
        ("Value" | "ConstrainedValue", Variant::Int64(value)) if is("IntConstrainedValue") => {
            let [min, max] = bounds(ctx, referent, [0.0, 10.0]);
            Variant::Int64(value.min(max as i64).max(min as i64))
        }
        ("Value" | "ConstrainedValue", Variant::Float64(value)) if is("DoubleConstrainedValue") => {
            let [min, max] = bounds(ctx, referent, [0.0, 1.0]);
            Variant::Float64(value.min(max).max(min))
        }
        (_, variant) => variant,
    }
}

/// A constrained value's `MinValue` and `MaxValue`, or `unset`.
fn bounds(ctx: &Ctx, referent: Ref, unset: [f64; 2]) -> [f64; 2] {
    let dom = ctx.dom();
    let read = |name: &str| {
        let instance = dom.get_or_destroyed(referent)?;
        match ctx.database().stored_or_default(instance, name)?.1 {
            Variant::Float64(value) => Some(*value),
            Variant::Int64(value) => Some(*value as f64),
            _ => None,
        }
    };
    [
        read("MinValue").unwrap_or(unset[0]),
        read("MaxValue").unwrap_or(unset[1]),
    ]
}

/// The number in `referent`'s property `name`, or `unset`.
fn stored(ctx: &Ctx, referent: Ref, name: &str, unset: f32) -> f32 {
    let dom = ctx.dom();
    let stored = dom
        .get_or_destroyed(referent)
        .and_then(|i| ctx.database().stored_or_default(i, name));
    match stored {
        Some((_, Variant::Float32(value))) => *value,
        _ => unset,
    }
}

/// The few properties Studio raises for rather than settling.
pub(super) fn refuse(ctx: &Ctx, referent: Ref, name: &str, variant: &Variant) -> mlua::Result<()> {
    let grid = || {
        ctx.dom()
            .get_or_destroyed(referent)
            .is_some_and(|i| i.class() == "UIGridLayout")
    };
    match (name, variant) {
        ("FillDirectionMaxCells", Variant::Int32(count)) if *count < 0 && grid() => {
            Err(mlua::Error::runtime(
                "UIGridLayout.FillDirectionMaxCells must be set to a non-negative number",
            ))
        }
        _ => Ok(()),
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
