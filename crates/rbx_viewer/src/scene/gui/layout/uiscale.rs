//! `UIScale` over a whole subtree.
//!
//! Roblox draws a scaled element and everything under it as if laid out at
//! the element's unscaled size, then shrinks or grows the lot about the
//! element's top-left corner: an Offset-sized child, a `TextSize`, a
//! `UIStroke`'s `Thickness`, a `UICorner`'s offset and a `UIPadding` all come
//! out times `Scale`. So [`super::emit`] lays a scaled element out in that
//! unscaled box (its [`local`] space) and then maps every element it emitted
//! back to the screen with [`element`].

use super::super::plan::GradientKind;
use super::{Context, Element, GradientPx, Rect};

/// Where the subtree of an element at `origin` with `UIScale` `scale` is
/// laid out: screen pixels to unscaled ones.
#[derive(Debug, Clone, Copy)]
pub(super) struct Local {
    pub(super) origin: [f32; 2],
    pub(super) scale: f32,
}

impl Local {
    fn point_in(&self, point: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|axis| self.origin[axis] + (point[axis] - self.origin[axis]) / self.scale)
    }

    fn point_out(&self, point: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|axis| self.origin[axis] + (point[axis] - self.origin[axis]) * self.scale)
    }

    /// A screen rect in the unscaled space.
    pub(super) fn rect_in(&self, rect: Rect) -> Rect {
        let [x, y] = self.point_in([rect.x, rect.y]);
        Rect {
            x,
            y,
            width: rect.width / self.scale,
            height: rect.height / self.scale,
        }
    }

    /// An unscaled rect back on the screen.
    pub(super) fn rect_out(&self, rect: Rect) -> Rect {
        let [x, y] = self.point_out([rect.x, rect.y]);
        Rect {
            x,
            y,
            width: rect.width * self.scale,
            height: rect.height * self.scale,
        }
    }

    /// What the parent hands down, seen from the unscaled space. The
    /// cumulative `scale` stays as it is: particles read it as a factor on
    /// their own sizes, not as a position.
    pub(super) fn context_in(&self, context: Context) -> Context {
        Context {
            clip: context.clip.map(|clip| self.rect_in(clip)),
            pivot: self.point_in(context.pivot),
            ..context
        }
    }

    /// Puts one element laid out in the unscaled space back on the screen.
    pub(super) fn element(&self, element: &mut Element) {
        let s = self.scale;
        element.rect = self.rect_out(element.rect);
        element.clip = element.clip.map(|clip| self.rect_out(clip));
        element.editable.content = element.editable.content.map(|rect| self.rect_out(rect));
        if let Some((width, _)) = &mut element.border {
            *width *= s;
        }
        element.border_inset *= s;
        for radius in &mut element.corner_radii {
            *radius *= s;
        }
        for stroke in &mut element.strokes {
            stroke.band = stroke.band.map(|edge| edge * s);
            // A `ScaledSize` thickness on text is a share of the font size,
            // which scales on its own below.
            if !stroke.scaled {
                stroke.thickness *= s;
            }
            if let Some(gradient) = &mut stroke.gradient {
                self.gradient(gradient);
            }
        }
        for shadow in &mut element.shadows {
            shadow.offset = shadow.offset.map(|offset| offset * s);
            shadow.spread = shadow.spread.map(|spread| spread * s);
            shadow.blur *= s;
        }
        if let Some(gradient) = element
            .blur
            .as_mut()
            .and_then(|blur| blur.gradient.as_mut())
        {
            self.gradient(gradient);
        }
        if let Some(gradient) = &mut element.gradient {
            self.gradient(gradient);
        }
        if let Some(typeset) = &mut element.text {
            typeset.size *= s;
            typeset.inset = typeset.inset.map(|inset| inset * s);
            let text = &mut typeset.text;
            text.size *= s;
            text.size_bounds = text.size_bounds.map(|(min, max)| (min * s, max * s));
            for span in &mut text.spans {
                span.size = span.size.map(|size| size * s);
            }
        }
        if let Some(scroll) = &mut element.scroll {
            // `range` and `position` are `CanvasPosition` units, which the
            // host writes back as they are.
            scroll.rect = self.rect_out(scroll.rect);
            scroll.clip = scroll.clip.map(|clip| self.rect_out(clip));
            scroll.thumbs = scroll
                .thumbs
                .map(|thumb| thumb.map(|rect| self.rect_out(rect)));
        }
        for particles in &mut element.particles {
            particles.frame.center = self.point_out(particles.frame.center);
            particles.frame.size = particles.frame.size.map(|size| size * s);
            particles.clip = particles.clip.map(|clip| self.rect_out(clip));
        }
    }

    /// A gradient's pixel geometry: its offset grows with the box, and the
    /// reciprocal spans and radii shrink by the same factor.
    fn gradient(&self, gradient: &mut GradientPx) {
        let s = self.scale;
        gradient.origin = gradient.origin.map(|origin| origin * s);
        match gradient.kind {
            GradientKind::Linear | GradientKind::Radial | GradientKind::Elliptical => {
                gradient.axis = gradient.axis.map(|axis| axis / s);
            }
            GradientKind::Conical => {}
        }
    }
}
