//! `UIBlur`: the backdrop behind its parent, blurred, tinted and drawn
//! under the parent's own background, measured against Studio 0.750 with
//! its "UIBlur" beta on.

use std::sync::atomic::{AtomicBool, Ordering};

use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::gradient::{self, Gradient};
use super::modifiers;
use super::props::{alpha, color, enum_of, flag};
use crate::scene::gui::style::Styled;

const CLASS: &str = "UIBlur";

/// Studio's "UIBlur" beta, which this renderer follows only when the host
/// switches it on (see [`set_ui_blur`]).
static UI_BLUR: AtomicBool = AtomicBool::new(false);

/// Whether a `UIBlur` draws, as with Studio's "UIBlur" beta on. Off, every
/// one is inert, as in Studio with the beta off. Read when a scene is
/// planned, so a change applies from the next load or reload.
pub fn set_ui_blur(on: bool) {
    UI_BLUR.store(on, Ordering::Relaxed);
}

/// `Enum.UIBlurStrength`, in ordinal order (Light, Medium, Heavy), as the
/// Gaussian sigma it blurs with, in screen pixels: 5, 10 and 20, fitted to
/// the edge of a white block under each preset in Studio (residuals under
/// one 8-bit step). Studio gets Medium and Heavy from a half- and a
/// quarter-resolution copy, read back unfiltered, which is why their
/// gradients step in runs of 2 and 4 pixels; the renderer does the same.
pub(crate) const SIGMAS: [f32; 3] = [5.0, 10.0, 20.0];

#[derive(Debug, Clone, PartialEq)]
pub(in crate::scene::gui) struct Blur {
    /// `Strength`, an index into [`SIGMAS`].
    pub(in crate::scene::gui) strength: usize,
    pub(in crate::scene::gui) color: [f32; 3],
    /// `1 - Transparency`. Studio fades the tinted blur towards the sharp
    /// backdrop as `Transparency` rises (1 leaves no trace of it), which is
    /// an ordinary alpha blend of the blurred picture over the backdrop.
    pub(in crate::scene::gui) alpha: f32,
    /// A `UIGradient` under the `UIBlur` itself, ramped across the blur.
    pub(in crate::scene::gui) gradient: Option<Gradient>,
}

/// The first *enabled* `UIBlur` among `children`, in tree order: Studio
/// draws one per `GuiObject` and ignores the rest until that one is
/// disabled or gone (a second, red-tinted one under the same frame changes
/// nothing). `None` while the beta is off.
pub(super) fn read(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    styles: &Styled,
    children: &[Ref],
) -> Option<Blur> {
    if !UI_BLUR.load(Ordering::Relaxed) {
        return None;
    }
    let instance = modifiers(dom, database, children, CLASS)
        .find(|instance| flag(&styles.properties_of(instance), "Enabled", true))?;
    let properties = &styles.properties_of(instance);
    Some(Blur {
        strength: (enum_of(properties, "Strength", 2) as usize).min(SIGMAS.len() - 1),
        color: color(properties, "Color", [1.0, 1.0, 1.0]),
        alpha: alpha(properties, "Transparency"),
        gradient: gradient::read(dom, database, styles, instance.children()),
    })
}
