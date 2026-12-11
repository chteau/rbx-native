//! The pixel form of an element's `UICorner`/`UIStroke`/`UIShadow`/`UIGradient`, each
//! resolved against the element's own box the way its docs say.

use rbx_dom::{ColorSequence, NumberSequence};

use super::super::plan::{
    Blur, Corner, Gradient, GradientKind, Join, Shadow, Stroke, StrokePosition, Tile,
};

/// A `UIStroke` as a band of signed distances from the element's edge.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StrokePx {
    pub(crate) color: [f32; 3],
    pub(crate) alpha: f32,
    /// The band's inner and outer edge as signed distances from the box's
    /// outline, negative inside: `Outer` is `[0, thickness]`.
    pub(crate) band: [f32; 2],
    pub(crate) join: Join,
    /// See `plan::Stroke::on_text`: the box painter leaves such a stroke to
    /// the text renderer.
    pub(crate) on_text: bool,
    /// `Thickness` as written, and whether `StrokeSizingMode.ScaledSize` is
    /// on: `band` already scaled it by the box's shorter side, but on text
    /// the docs make it "relative to font size" instead, which only the text
    /// renderer knows.
    pub(crate) thickness: f32,
    pub(crate) scaled: bool,
    /// The stroke's own `UIGradient`, laid over the parent's box.
    pub(crate) gradient: Option<GradientPx>,
}

/// A `UIShadow` as the box it fills, relative to the element's own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ShadowPx {
    pub(crate) color: [f32; 3],
    pub(crate) alpha: f32,
    /// How far the shadow's centre sits from the element's.
    pub(crate) offset: [f32; 2],
    /// What `Spread` adds to the element's size; the shadow stays centred
    /// on the offset point, so each side moves out by half of it.
    pub(crate) spread: [f32; 2],
    /// `BlurRadius` in pixels, never negative.
    pub(crate) blur: f32,
}

/// A `UIGradient` with its geometry turned into what a fragment needs to
/// find its place on the ramp, all in the element's own unrotated frame
/// relative to the box centre.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GradientPx {
    pub(crate) color: ColorSequence,
    pub(crate) transparency: NumberSequence,
    /// `Offset` in pixels from the centre.
    pub(crate) origin: [f32; 2],
    /// Per [`GradientKind`]: `Linear`, the ramp direction scaled so that a
    /// dot product with (position − origin) moves `t` by exactly the box's
    /// extent along it, `t` being 0.5 at the origin; `Radial`, `1 / radius`
    /// in `x`; `Conical`, the start angle in radians in `x` and the sweep's
    /// reciprocal in `y`; `Elliptical`, the reciprocals of the two radii
    /// (half the box's width and height, times `Scale`).
    pub(crate) axis: [f32; 2],
    /// `(cos, sin)` of `Rotation`, set for every kind; only `Elliptical`
    /// reads it, to turn the ellipse's axes.
    pub(crate) turn: [f32; 2],
    pub(crate) kind: GradientKind,
    pub(crate) tile: Tile,
}

/// The four radii in pixels, top-left first then clockwise. Per the docs a
/// radius' scale is a fraction of the *shorter* side, and anything past half
/// of it is a pill, so that is where each is clamped, which also keeps two
/// radii on one side from ever overlapping.
pub(super) fn radii(corner: Option<&Corner>, size: [f32; 2]) -> [f32; 4] {
    let Some(corner) = corner else {
        return [0.0; 4];
    };
    let shorter = size[0].min(size[1]).max(0.0);
    corner
        .radii
        .map(|(scale, offset)| (scale * shorter + offset).clamp(0.0, shorter * 0.5))
}

/// The docs scale `Offset` and `Spread` by the parent's width and height,
/// and `BlurRadius` by its shorter side, "treating negative values as 0".
pub(super) fn shadow(shadow: &Shadow, size: [f32; 2]) -> ShadowPx {
    let shorter = size[0].min(size[1]).max(0.0);
    ShadowPx {
        color: shadow.color,
        alpha: shadow.alpha,
        offset: shadow.offset.against(size),
        spread: shadow.spread.against(size),
        blur: (shadow.blur.0 * shorter + shadow.blur.1).max(0.0),
    }
}

/// A `UIBlur` in the element's own box: the blur covers exactly the
/// element's (rounded, rotated) shape, sampling the backdrop beyond it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BlurPx {
    /// An index into `BLUR_SIGMAS`.
    pub(crate) strength: usize,
    pub(crate) color: [f32; 3],
    pub(crate) alpha: f32,
    pub(crate) gradient: Option<GradientPx>,
}

pub(super) fn blur(blur: &Blur, size: [f32; 2]) -> BlurPx {
    BlurPx {
        strength: blur.strength,
        color: blur.color,
        alpha: blur.alpha,
        gradient: blur
            .gradient
            .as_ref()
            .map(|gradient| self::gradient(gradient, size)),
    }
}

pub(super) fn stroke(stroke: &Stroke, size: [f32; 2]) -> StrokePx {
    let shorter = size[0].min(size[1]).max(0.0);
    let thickness = match stroke.scaled {
        true => stroke.thickness * shorter,
        false => stroke.thickness,
    };
    let shift = stroke.offset.0 * shorter + stroke.offset.1;
    let (inner, outer) = match stroke.position {
        StrokePosition::Outer => (0.0, thickness),
        StrokePosition::Center => (-thickness * 0.5, thickness * 0.5),
        StrokePosition::Inner => (-thickness, 0.0),
    };
    StrokePx {
        color: stroke.color,
        alpha: stroke.alpha,
        band: [inner + shift, outer + shift],
        join: stroke.join,
        on_text: stroke.on_text,
        thickness: stroke.thickness,
        scaled: stroke.scaled,
        gradient: stroke.gradient.as_ref().map(|g| gradient(g, size)),
    }
}

pub(super) fn gradient(gradient: &Gradient, size: [f32; 2]) -> GradientPx {
    let radians = gradient.rotation.to_radians();
    let (sin, cos) = radians.sin_cos();
    let axis = match gradient.kind {
        GradientKind::Linear => {
            // "The beginning and end control points snap to the edges of the
            // parent": the ramp runs between the two points where a line
            // through the centre along its direction leaves the box (the
            // real client's 45 degree ramp on a 260 x 160 frame spans 226
            // px, twice 80 / sin 45), not across the box's projection, and
            // `Scale` stretches that span about the centre. The docs do not
            // say where `Scale` is anchored; the centre is what keeps
            // `Offset`'s "translation from the centre" wording true at every
            // scale.
            let reach = |side: f32, along: f32| match along.abs() > 1e-6 {
                true => side / along.abs(),
                false => f32::INFINITY,
            };
            let span = reach(size[0], cos).min(reach(size[1], sin));
            let scaled = (span * gradient.scale).max(f32::EPSILON);
            [cos / scaled, sin / scaled]
        }
        // "The radius is defined by the average of the element's width and
        // height divided by two, effectively (width+height)/4."
        GradientKind::Radial => {
            let radius = ((size[0] + size[1]) * 0.25 * gradient.scale).max(f32::EPSILON);
            [1.0 / radius, 0.0]
        }
        // `Scale` shrinks the sweep below a full turn but, per the docs,
        // never stretches it past one.
        GradientKind::Conical => [radians, 1.0 / gradient.scale.min(1.0)],
        // The radii are half the box's sides, so the ellipse fits the box;
        // `Scale` "affects both radii".
        GradientKind::Elliptical => {
            let rx = (size[0] * 0.5 * gradient.scale).max(f32::EPSILON);
            let ry = (size[1] * 0.5 * gradient.scale).max(f32::EPSILON);
            [1.0 / rx, 1.0 / ry]
        }
    };
    GradientPx {
        color: gradient.color.clone(),
        transparency: gradient.transparency.clone(),
        origin: [gradient.offset[0] * size[0], gradient.offset[1] * size[1]],
        axis,
        turn: [cos, sin],
        kind: gradient.kind,
        tile: gradient.tile,
    }
}
