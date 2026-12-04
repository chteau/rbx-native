//! The editor's design tokens, taken from the `RbxNative - Studio App` and
//! `InputsStyle` frames in the project's own Figma file rather than
//! invented here, with two deliberate overrides where the frames and
//! WCAG 2.1/2.2 disagree (see `TYPE` and `check_off_border` below).
//!
//! **Nothing outside this module may invent a colour, radius or size.** A
//! literal `rgb(0x…)` or `px(13.)` in chrome is a bug: it drifts away from
//! the design the moment the design moves, and it escapes the UI scale.
//!
//! Text colours are white-on-black alphas rather than separate greys,
//! exactly as the frames specify them (`rgba(255,255,255,0.67)` and
//! friends), so changing a surface re-tints every label sitting on it.
//!
//! Three pieces of *runtime* state live here rather than in a settings
//! struct, because the things that read them, a `.focus()` closure, a
//! `text_size()` call inside an element builder, are styling callbacks
//! with no access to an `App`. They are plain atomics with a setter each;
//! `Shell` calls the setters and then `cx.notify()`, which is what makes a
//! change visible.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use gpui_kit::component::Size;
use gpui_kit::{
    px, BoxShadow, FontWeight, Pixels, Rgba, SharedString, StyleRefinement, Styled as _,
};

use crate::theme;

// --------------------------------------------------------------- surfaces

/// The window's own ground: the title bar and everything behind the docks.
/// The only true black in the design, so that everything sitting on it
/// reads as sitting *on* something.
///
/// The whole ramp is **neutral** grey, not the cool grey it was: a blue
/// cast on a tool whose entire job is showing somebody else's colours puts
/// a thumb on the scale for every material and texture judged against it.
pub(crate) fn black() -> Rgba {
    theme::color("black")
}

/// `color` as the fill of a strip laid straight on the window's ground, or
/// `None` when it is that ground and the ground is translucent: the
/// toolkit's `Root` already paints [`black`] under the whole window (its
/// widget `background` follows the palette), and every further coat of a
/// translucent colour thickens it, so the title bar would come out more
/// opaque than the gaps between the docks.
pub(crate) fn on_ground(color: Rgba) -> Option<Rgba> {
    on_surface(color, black())
}

/// [`on_ground`] for a fill laid on `under` rather than on the ground: a
/// ribbon button's [`tile`] on the ribbon's [`chrome`].
pub(crate) fn on_surface(color: Rgba, under: Rgba) -> Option<Rgba> {
    (color != under || under.a >= 1.).then_some(color)
}

/// A dock's body, the ribbon's own body, and a ribbon button, every
/// structural surface in the shell, measured off the reference at a flat
/// `#121213` with no separate "raised" step for a tile or an active dock
/// tab. Three tones total in this design, not a ramp: [`black`] for the
/// ground and the strips that sit directly on it (the tab rows, the menu
/// strip), this for everything built on top of it, and [`field_select`]
/// for the one thing that isn't structural, a field somebody types into
/// or picks from. A tile or a dock reads as itself through its icon, its
/// label and its border, never through a fill lighter than its neighbours.
pub(crate) fn dock() -> Rgba {
    theme::color("dock")
}

/// An alias for [`dock`]: document tabs, the ribbon body, a dock's active
/// tab and a ribbon button all read as the same one surface in the
/// reference, so this returns the identical value rather than inventing a
/// second one nothing distinguishes from it.
pub(crate) fn chrome() -> Rgba {
    theme::color("chrome")
}

/// A dropdown, a text field, a chip, the Command Bar's own input, every
/// control someone types into or picks from, one flat tone lighter than
/// [`dock`]. The reference draws no further distinction between a select
/// and a plain field: both are "a place data goes in", and both wear this.
pub(crate) fn field_select() -> Rgba {
    theme::color("field_select")
}

/// A ribbon button. An alias for [`dock`], see its own doc comment for
/// why a tile carries no fill of its own.
pub(crate) fn tile() -> Rgba {
    theme::color("tile")
}

/// The File/Edit/View menu strip, between the title bar and the tabs, the
/// ground's own tone, like the document tabs and the ribbon's category
/// tabs above the ribbon it belongs to.
pub(crate) fn menu_bar() -> Rgba {
    theme::color("menu_bar")
}

/// The accent rule along the top of the open document's tab. This is the
/// cue WCAG 1.4.11 asks for and the wash above cannot give: 5.8:1 against
/// the strip, and a *shape* rather than a tint, so it survives being
/// printed in grey.
pub(crate) fn tab_active_bar() -> Rgba {
    theme::color("tab_active_bar")
}

/// The active ribbon category tab, against the black strip it sits in.
pub(crate) fn ribbon_tab_active() -> Rgba {
    theme::color("ribbon_tab_active")
}

/// The ribbon tab strip's labels and the selected tab's fill. Default's
/// fill is clear, so its selected tab is told apart by colour alone; the
/// Studio themes give it Studio's rounded plate instead.
pub(crate) fn ribbon_tab_text() -> Rgba {
    theme::color("ribbon_tab_text")
}

pub(crate) fn ribbon_tab_text_active() -> Rgba {
    theme::color("ribbon_tab_text_active")
}

pub(crate) fn ribbon_tab_pill() -> Rgba {
    theme::color("ribbon_tab_pill")
}

/// Hover on anything not already lit. Deliberately slight: this UI is dark
/// enough that a strong hover reads as a selection instead.
pub(crate) fn hover() -> Rgba {
    theme::color("hover")
}

/// The quieter hover, for rows and document tabs (white 3%): a list lights
/// its rows one after another as the pointer crosses them, and at the full
/// [`hover`] that reads as a wave rather than a cursor.
pub(crate) fn hover_subtle() -> Rgba {
    theme::color("hover_subtle")
}

/// The faintest hover (white 1.5%), for a Settings row: the whole row
/// lights, and its control already has a hover of its own.
pub(crate) fn hover_faint() -> Rgba {
    theme::color("hover_faint")
}

/// An off toggle's track and a slider's empty rail (white 10%).
pub(crate) fn track() -> Rgba {
    theme::color("track")
}

/// A selected Explorer row: the accent, weighted to clear 3:1 against the
/// dock it sits on, a selection is a state, and WCAG 1.4.11 does not
/// exempt it, while still leaving its own label at 4.5:1 on top.
///
/// The brief that asked for this palette wants a much softer (~12%) wash
/// for "active/selected", see [`accent_soft`], but at 12% an accent this
/// dark barely lifts off a surface this dark: it fails the 3:1 floor a
/// state indicator has to clear on its own, no separate border to help it.
/// So the Explorer's selection keeps the stronger wash the old palette
/// used, just re-hued.
pub(crate) fn selection() -> Rgba {
    theme::color("selection")
}

/// The lighter of the launcher's two skeleton bars (white 4%), under the
/// [`hover`] wash a loading row's other bars wear.
pub(crate) fn wash_faint() -> Rgba {
    theme::color("wash_faint")
}

/// The veil a launcher dialog lays over the window below the title bar.
pub(crate) fn veil() -> Rgba {
    theme::color("veil")
}

/// An account avatar's disc behind its accent initial, on a plain surface
/// (the Home sidebar's account card).
pub(crate) fn avatar() -> Rgba {
    theme::color("avatar")
}

/// The same disc on an [`accent_soft`] row (Settings › Account's
/// signed-in chip), one step darker than [`avatar`].
pub(crate) fn avatar_on_accent() -> Rgba {
    theme::color("avatar_on_accent")
}

/// The well the key wizard shows its dashboard screenshots in.
pub(crate) fn slide_backdrop() -> Rgba {
    theme::color("slide_backdrop")
}

// ---------------------------------------------------------------- borders

/// Every 1px divider and default control border in the design (white 6%).
pub(crate) fn border() -> Rgba {
    theme::color("border")
}

/// A stronger border, for the handful of places the reference draws one:
/// the Command Bar, an off toggle's track, a badge, and a control's hover
/// state (white 11%).
pub(crate) fn border2() -> Rgba {
    theme::color("border2")
}

// ------------------------------------------------------------------- text

/// Primary text: an active document tab's title, a selected Explorer row,
/// an editable field's own value.
pub(crate) fn text() -> Rgba {
    theme::color("text")
}

/// Secondary text: property labels, ribbon category tabs, dock titles, an
/// unselected control's default icon.
pub(crate) fn text2() -> Rgba {
    theme::color("text2")
}

/// Tertiary text: placeholders, inactive tabs and labels, chevrons,
/// read-only values.
pub(crate) fn text3() -> Rgba {
    theme::color("text3")
}

/// A warning's glyph: something is off but nothing failed (a key that
/// can't list private experiences).
pub(crate) fn warning() -> Rgba {
    theme::color("warning")
}

pub(crate) fn text_error() -> Rgba {
    theme::color("text_error")
}

/// The Diff window's "added" colour; removals use [`text_error`] and
/// updates the accent.
pub(crate) fn diff_add() -> Rgba {
    theme::color("diff_add")
}

/// The Output dock's context tag for a message from the tester's client
/// during Play: blue, as Studio's Output marks it (checked live, 2026-10-21).
pub(crate) fn output_client() -> Rgba {
    theme::color("output_client")
}

/// An info row in the Output dock (`TestService:Message`): Studio's blue.
pub(crate) fn output_info() -> Rgba {
    theme::color("output_info")
}

/// The Output dock's context tag for a message from the Play server: green,
/// as Studio's Output marks it (checked live, 2026-10-21).
pub(crate) fn output_server() -> Rgba {
    theme::color("output_server")
}

/// [`diff_add`] at 10 %: an added code row, an AFTER value chip.
pub(crate) fn diff_add_soft() -> Rgba {
    theme::color("diff_add_soft")
}

/// [`diff_add`] at 16 %: an added row's line-number cells.
pub(crate) fn diff_add_gutter() -> Rgba {
    theme::color("diff_add_gutter")
}

/// [`diff_add`] at 12 %: the "Added" pill.
pub(crate) fn diff_add_pill() -> Rgba {
    theme::color("diff_add_pill")
}

/// [`text_error`] at 10 %: a removed code row, a BEFORE value chip.
pub(crate) fn diff_remove_soft() -> Rgba {
    theme::color("diff_remove_soft")
}

/// [`text_error`] at 16 %: a removed row's line-number cells.
pub(crate) fn diff_remove_gutter() -> Rgba {
    theme::color("diff_remove_gutter")
}

/// [`text_error`] at 12 %: the "Removed" pill.
pub(crate) fn diff_remove_pill() -> Rgba {
    theme::color("diff_remove_pill")
}

/// [`text_error`] as a fill, for the badge behind an error's own text.
pub(crate) fn error_soft() -> Rgba {
    theme::color("error_soft")
}

// --------------------------------------------------------------- controls

/// The one saturated colour in the whole UI that isn't a transform tool's
/// own: active/selected text and icons, underlines, an on toggle, the
/// Command Bar's own `>` prompt.
pub(crate) fn check_on() -> Rgba {
    theme::color("check_on")
}

/// The accent as a wash: the background of an active, selected or
/// toggled-on item (accent 12%).
pub(crate) fn accent_soft() -> Rgba {
    theme::color("accent_soft")
}

/// The accent as a 1px line: the border a field wears while it has focus
/// (accent 55%).
pub(crate) fn accent_line() -> Rgba {
    theme::color("accent_line")
}

/// A primary button under the pointer: 5% white over the accent, blended
/// ahead of time (gpui paints one fill per box).
pub(crate) fn accent_hover() -> Rgba {
    theme::color("accent_hover")
}

/// A secondary button under the pointer.
pub(crate) fn secondary_hover() -> Rgba {
    theme::color("secondary_hover")
}

/// The knob of a switched-on toggle: pure white on the accent track, the
/// one place the palette goes brighter than `text`.
pub(crate) fn knob() -> Rgba {
    theme::color("knob")
}

/// A close-window button's hover background, the one place this UI's
/// neutral hover isn't the right answer, since closing needs its own cue.
pub(crate) fn danger_hover() -> Rgba {
    theme::color("danger_hover")
}

/// An unticked toggle's own knob, and its track's border, off the
/// reference exactly (`#8a8a8a`), and asserted at 3:1 against
/// [`field_select`], the only thing distinguishing "off" from "nothing
/// here".
pub(crate) fn check_off_border() -> Rgba {
    theme::color("check_off_border")
}

/// Aliases onto the three-tone text ramp above, kept so call sites written
/// against the old six-step alpha ramp don't all need editing at once,
/// see [`text`], [`text2`] and [`text3`] for what each tier actually is.
pub(crate) fn text_full() -> Rgba {
    theme::color("text_full")
}
pub(crate) fn text_strong() -> Rgba {
    theme::color("text_strong")
}
pub(crate) fn text_label() -> Rgba {
    theme::color("text_label")
}
/// An Explorer row's name: Default's secondary grey, Studio's main text.
pub(crate) fn tree_text() -> Rgba {
    theme::color("tree_text")
}
pub(crate) fn text_muted() -> Rgba {
    theme::color("text_muted")
}
pub(crate) fn text_placeholder() -> Rgba {
    theme::color("text_placeholder")
}
pub(crate) fn text_disabled() -> Rgba {
    theme::color("text_disabled")
}

/// An inactive tab's label: `idle` on an opaque window, but on a see-through
/// or blurred one whatever the desktop shows through the panel sits behind
/// it too, so the label is pulled toward [`text`] until it clears 7:1
/// against the panel's own colour.
pub(crate) fn text_tab_idle(idle: Rgba) -> Rgba {
    if theme::active().effects.window == gpui_kit::WindowBackgroundAppearance::Opaque {
        return idle;
    }
    let panel = Rgba { a: 1., ..dock() };
    let full = text();
    (0..=10)
        .map(|step| {
            let t = step as f32 / 10.;
            let mix = |a: f32, b: f32| a + (b - a) * t;
            Rgba {
                r: mix(idle.r, full.r),
                g: mix(idle.g, full.g),
                b: mix(idle.b, full.b),
                a: mix(idle.a, full.a),
            }
        })
        .find(|label| crate::accent::contrast(*label, panel) >= 7.)
        .unwrap_or(full)
}

// ----------------------------------------------------------- tool accents

/// One pastel per transform tool, used **only** on that tool's own ribbon
/// button while it is the active tool, never in panel chrome, text or
/// general borders.
///
/// Colour is never the only cue (WCAG 1.4.1): each tool already has its own
/// icon shape, and the active state adds a 1.5px border in the same pastel,
/// so the state survives grayscale and every kind of colour blindness. The
/// pastels sit far above 3:1 on [`tile`], which is the only surface they
/// appear on.
pub(crate) fn tool_select() -> Rgba {
    theme::color("tool_select")
}

pub(crate) fn tool_move() -> Rgba {
    theme::color("tool_move")
}

pub(crate) fn tool_scale() -> Rgba {
    theme::color("tool_scale")
}

pub(crate) fn tool_rotate() -> Rgba {
    theme::color("tool_rotate")
}

/// Transform's own, distinct from every other tool's hue, it is Move,
/// Scale and Rotate's handles all drawn at once, so its button needs a
/// colour none of theirs already carries.
pub(crate) fn tool_transform() -> Rgba {
    theme::color("tool_transform")
}

/// Align's own, for the button beside the four tools.
pub(crate) fn tool_align() -> Rgba {
    theme::color("tool_align")
}

/// The local-orientation toggle's own.
pub(crate) fn tool_local() -> Rgba {
    theme::color("tool_local")
}

/// The Sun tool's own, on whichever of its Sun and Moon tiles is active.
/// Yellower than Rotate's orange, so the two never read as one tool.
pub(crate) fn tool_sun() -> Rgba {
    theme::color("tool_sun")
}

/// Edit Pivot's own, on its tile and its Snap row. Lime, a hue no other
/// tool spends, the magenta Studio draws its hotspots in is already
/// Transform's pink's neighbour.
pub(crate) fn tool_pivot() -> Rgba {
    theme::color("tool_pivot")
}

// The editor's own overlays on the 3D view. They sit on the scene, not on
// the chrome, so a light theme need not change them, but a theme can. The
// renderer and `Segment` lines take them linear: see [`linear`].

/// The 3D view's own ground, before the scene draws and around it.
pub(crate) fn viewport_background() -> Rgba {
    theme::color("viewport_background")
}

/// The camera-speed badge over the 3D view.
pub(crate) fn viewport_badge() -> Rgba {
    theme::color("viewport_badge")
}

/// The camera-speed badge's text.
pub(crate) fn viewport_badge_text() -> Rgba {
    theme::color("viewport_badge_text")
}

/// The orientation sphere's fill.
pub(crate) fn viewport_orient_body() -> Rgba {
    theme::color("viewport_orient_body")
}

/// The orientation sphere's rim.
pub(crate) fn viewport_orient_rim() -> Rgba {
    theme::color("viewport_orient_rim")
}

/// The orientation sphere's X, Y and Z labels, and the ones opposite.
pub(crate) fn viewport_axis_x() -> Rgba {
    theme::color("viewport_axis_x")
}

pub(crate) fn viewport_axis_y() -> Rgba {
    theme::color("viewport_axis_y")
}

pub(crate) fn viewport_axis_z() -> Rgba {
    theme::color("viewport_axis_z")
}

/// A distance readout box over the 3D view (guides, Measure).
pub(crate) fn viewport_readout() -> Rgba {
    theme::color("viewport_readout")
}

/// Its text.
pub(crate) fn viewport_readout_text() -> Rgba {
    theme::color("viewport_readout_text")
}

/// Its border.
pub(crate) fn viewport_readout_border() -> Rgba {
    theme::color("viewport_readout_border")
}

/// A Measure readout's border while it is hovered or dragged.
pub(crate) fn viewport_measure_lit() -> Rgba {
    theme::color("viewport_measure_lit")
}

/// The selection box and selection cue, drawn by the renderer.
pub(crate) fn viewport_selection() -> Rgba {
    theme::color("viewport_selection")
}

/// The hover box and hover cue, at the alpha it blends with.
pub(crate) fn viewport_hover() -> Rgba {
    theme::color("viewport_hover")
}

/// Ghost boxes where a tool would put things (Align's preview).
pub(crate) fn viewport_preview() -> Rgba {
    theme::color("viewport_preview")
}

/// A joint or attachment marker.
pub(crate) fn viewport_joint() -> Rgba {
    theme::color("viewport_joint")
}

/// A selected joint or attachment marker.
pub(crate) fn viewport_joint_selected() -> Rgba {
    theme::color("viewport_joint_selected")
}

/// The dragger's passive guides: hover ruler, axis line, snap dots.
pub(crate) fn viewport_guide() -> Rgba {
    theme::color("viewport_guide")
}

/// The dragger's active guides.
pub(crate) fn viewport_guide_active() -> Rgba {
    theme::color("viewport_guide_active")
}

/// The terrain brush outline while adding.
pub(crate) fn viewport_brush_add() -> Rgba {
    theme::color("viewport_brush_add")
}

/// The terrain brush outline while subtracting.
pub(crate) fn viewport_brush_subtract() -> Rgba {
    theme::color("viewport_brush_subtract")
}

/// A terrain region's outline.
pub(crate) fn viewport_brush_region() -> Rgba {
    theme::color("viewport_brush_region")
}

/// The Animation Editor stage floor's minor lines.
pub(crate) fn viewport_grid_minor() -> Rgba {
    theme::color("viewport_grid_minor")
}

/// Its major lines.
pub(crate) fn viewport_grid_major() -> Rgba {
    theme::color("viewport_grid_major")
}

/// Its X axis line.
pub(crate) fn viewport_grid_axis_x() -> Rgba {
    theme::color("viewport_grid_axis_x")
}

/// Its Z axis line.
pub(crate) fn viewport_grid_axis_z() -> Rgba {
    theme::color("viewport_grid_axis_z")
}

/// An Animation Editor skeleton bone.
pub(crate) fn viewport_bone() -> Rgba {
    theme::color("viewport_bone")
}

/// A selected bone.
pub(crate) fn viewport_bone_selected() -> Rgba {
    theme::color("viewport_bone_selected")
}

/// A token's colour as the renderer takes it: linear RGB, alpha straight.
pub(crate) fn linear(color: Rgba) -> [f32; 4] {
    let channel = |value: f32| {
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    [
        channel(color.r),
        channel(color.g),
        channel(color.b),
        color.a,
    ]
}

/// The Curve Editor's X, Y and Z channels: red, green and blue as every 3D
/// tool draws its axes. Colour is never the only cue, since each curve's
/// row names its axis and the curve under the pointer is labelled.
pub(crate) fn axis(index: usize) -> Rgba {
    match index % 3 {
        0 => theme::color("axis_x"),
        1 => theme::color("axis_y"),
        _ => theme::color("axis_z"),
    }
}

/// The same pastel as the fill behind an active tool's icon: the frame's
/// own wash weight, low enough that the icon stays the brightest thing in
/// the button.
pub(crate) fn tool_wash(tool: Rgba) -> Rgba {
    Rgba { a: 0.12, ..tool }
}

/// A token, by the name this module calls it.
#[cfg(test)]
pub(crate) type Named = (&'static str, fn() -> Rgba);

/// Every pastel, for the test that checks them all against [`tile`].
#[cfg(test)]
pub(crate) const TOOL_ACCENTS: [Named; 9] = [
    ("select", tool_select),
    ("move", tool_move),
    ("scale", tool_scale),
    ("rotate", tool_rotate),
    ("transform", tool_transform),
    ("align", tool_align),
    ("local", tool_local),
    ("sun", tool_sun),
    ("pivot", tool_pivot),
];

// ----------------------------------------------------------------- shapes

/// The border an active transform tool wears, on top of its wash, the
/// non-colour half of WCAG 1.4.1's "never colour alone".
///
/// Scaled, unlike the radii below, precisely *because* it is the
/// accessibility cue: a constant 1.5px would get relatively thinner as the
/// scale grows, i.e. hardest to see exactly when someone has asked for
/// everything to be bigger.
pub(crate) fn tool_border() -> Pixels {
    px((1.5 * font_scale()).max(1.5))
}

/// Inputs, dropdowns, pills, small buttons, a document tab's `+`, and
/// (top corners only) an Output tab, the default radius most controls in
/// this design wear.
pub(crate) fn radius() -> Pixels {
    px(theme::size("radius"))
}
/// Except a colour swatch, which is barely rounded at all.
pub(crate) fn radius_tiny() -> Pixels {
    px(theme::size("radius_tiny"))
}
/// Document tabs (top corners only), ribbon tiles, transform tool buttons.
pub(crate) fn radius_tile() -> Pixels {
    px(theme::size("radius_tile"))
}
/// Segmented containers (the transform-tools card) and floating surfaces
/// (menus, popovers, tooltips).
pub(crate) fn radius_container() -> Pixels {
    px(theme::size("radius_container"))
}
/// A badge (the Command Bar's `Luau`, an attribute's `+`).
pub(crate) fn radius_badge() -> Pixels {
    px(theme::size("radius_badge"))
}
/// An Explorer row.
pub(crate) fn radius_row() -> Pixels {
    px(theme::size("radius_row"))
}
/// One segment of the Output panel's filter control.
pub(crate) fn radius_segment() -> Pixels {
    px(theme::size("radius_segment"))
}

// -------------------------------------------------------------- UI  scale
//
// Blender's model, and for Blender's reason: one multiplier over fonts
// *and* the boxes they sit in. A dense inspector whose text grows but whose
// rows don't is worse than either. VS Code's separate editor font size
// exists only on top of it, for the two surfaces with no rows to clip: the
// Script Editor and the 3D view (see "Viewport text" below).
//
// This is how this app meets WCAG 1.4.4 (Resize Text, 200%), a native app
// has no browser zoom, so the settings-based scale *is* the mechanism.

/// The range the scale may be set to, matching Blender's Resolution Scale.
pub(crate) const FONT_SCALE_RANGE: (f32, f32) = (0.5, 2.0);

static FONT_SCALE: AtomicU32 = AtomicU32::new(1.0f32.to_bits());

pub(crate) fn font_scale() -> f32 {
    f32::from_bits(FONT_SCALE.load(Ordering::Relaxed))
}

/// Returns whether the scale actually changed, so the caller knows whether
/// a re-render is worth asking for.
pub(crate) fn set_font_scale(scale: f32) -> bool {
    let scale = scale.clamp(FONT_SCALE_RANGE.0, FONT_SCALE_RANGE.1);
    f32::from_bits(FONT_SCALE.swap(scale.to_bits(), Ordering::Relaxed)) != scale
}

/// A design value in the scale the frames are drawn at, as the pixels to
/// actually paint. **Every** size in this module goes through here, a
/// literal `px()` outside it is a size the accessibility scale can't reach.
pub(crate) fn scaled(base: f32) -> Pixels {
    px(base * font_scale())
}

/// A width in the frames' own scale, as pixels to paint. Public because a
/// few widths live where they are used rather than here, a dropdown sized
/// to its own longest label, say, and they still have to follow the scale.
pub(crate) fn scaled_width(base: f32) -> Pixels {
    scaled(base)
}

// --------------------------------------------------------- Viewport text
//
// VS Code's split between `window.zoomLevel` and `editor.fontSize`, for the
// 3D view: the text the editor draws over the scene (readouts, guide
// labels, the measurement box, the orientation indicator's letters) has its
// own size, and the UI scale multiplies it like everything else. Place
// content, a BillboardGui's or SurfaceGui's text, is not on this dial:
// it is what the place looks like, and Studio never rescales it either.

static VIEWPORT_FONT_SIZE: AtomicU32 =
    AtomicU32::new(crate::settings::VIEWPORT_FONT_SIZE.to_bits());

/// Takes an already-clamped size (`settings::clamp_viewport_font_size`);
/// returns whether it changed, like [`set_font_scale`].
pub(crate) fn set_viewport_font_size(size: f32) -> bool {
    f32::from_bits(VIEWPORT_FONT_SIZE.swap(size.to_bits(), Ordering::Relaxed)) != size
}

pub(crate) fn viewport_font_size() -> f32 {
    f32::from_bits(VIEWPORT_FONT_SIZE.load(Ordering::Relaxed))
}

/// What a viewport overlay designed at `base` px paints at: grown by the
/// viewport font size against its default, then by the UI scale.
pub(crate) fn viewport_scale() -> f32 {
    viewport_font_size() / crate::settings::VIEWPORT_FONT_SIZE * font_scale()
}

pub(crate) fn viewport_text(base: f32) -> Pixels {
    px(base * viewport_scale())
}

/// WCAG 2.5.8's minimum pointer target, and 2.5.5's enhanced one. Floors,
/// not design values: what the criteria require regardless of what anyone
/// has set the scale to.
const TARGET_FLOOR: f32 = 24.;
const TARGET_FLOOR_LARGE: f32 = 44.;

/// What a primary or destructive control (Save, Delete, Play/Stop, a
/// dialog's confirm) clears whether or not Large Click Targets is on:
/// 2.5.5's 44px, scaled up with the UI but never down. These are the
/// controls where a miss costs something, so they do not wait to be asked.
const PRIMARY_TARGET: f32 = 44.;

static LARGE_TARGETS: AtomicBool = AtomicBool::new(false);

/// Whether the enhanced target floor is in force.
pub(crate) fn large_targets() -> bool {
    LARGE_TARGETS.load(Ordering::Relaxed)
}

/// Returns whether the setting actually changed.
pub(crate) fn set_large_targets(large: bool) -> bool {
    LARGE_TARGETS.swap(large, Ordering::Relaxed) != large
}

fn target_floor() -> f32 {
    if large_targets() {
        TARGET_FLOOR_LARGE
    } else {
        TARGET_FLOOR
    }
}

/// [`scaled`] for anything a pointer has to hit, which therefore may grow
/// with the scale but may never shrink below [`TARGET_FLOOR`].
///
/// Scaling *down* is where this matters. At 0.5x a plain `scaled()` row is
/// 14px and a checkbox 13px, comfortably under the floor, in the exact
/// configuration a low-vision user is least likely to be using and a
/// motor-impaired one most. The previous version of this module scaled them
/// freely and asserted the floor only at 1.0x, which is a test that cannot
/// fail.
fn scaled_target(base: f32) -> Pixels {
    px((base * font_scale()).max(target_floor()))
}

// ------------------------------------------------------------------- type
//
// The frames set body text at 9px. That is unreadable at arm's length on a
// 1440p panel and fails the *intent* of WCAG 1.4.4 before the scale is even
// touched, so the previous version of this ramp deliberately overruled it
// to a legible base size. The reference this module now matches gives
// exact sizes of its own (10–13px, close to the frame's original 9px
// hierarchy rather than to that override), and "pixel perfect" is this
// project's explicit, repeated instruction, so the ramp below is those
// exact sizes again, still routed through `scaled()`: the UI-scale slider
// (§ WCAG 1.4.4) is still there to reach for, just recentred on a smaller
// default rather than starting from an inflated one.

/// Property names and values, tree rows, dock titles, the title bar, ribbon
/// category tabs.
pub(crate) fn text_md() -> Pixels {
    scaled(theme::size("text_md"))
}

/// Tooltips, dropdowns, value fields, document tabs, menu bar items.
pub(crate) fn text_sm() -> Pixels {
    scaled(theme::size("text_sm"))
}

/// A ribbon tile's label, a badge, a section header.
pub(crate) fn text_xs() -> Pixels {
    scaled(theme::size("text_xs"))
}

pub(crate) fn line_md() -> Pixels {
    scaled(theme::size("line_md"))
}

pub(crate) fn line_sm() -> Pixels {
    scaled(theme::size("line_sm"))
}

pub(crate) fn line_xs() -> Pixels {
    scaled(theme::size("line_xs"))
}

/// A dock's own title ("Argon"), a popover's heading ("Getting started").
pub(crate) fn text_lg() -> Pixels {
    scaled(theme::size("text_lg"))
}

pub(crate) fn line_lg() -> Pixels {
    scaled(theme::size("line_lg"))
}

/// A primary or secondary action button's label (Connect, Disconnect).
pub(crate) fn text_action() -> Pixels {
    scaled(theme::size("text_action"))
}

pub(crate) fn line_action() -> Pixels {
    scaled(theme::size("line_action"))
}

/// [`text_md`] on a taller line: a dock's one-line description under its
/// title.
pub(crate) fn line_md_tall() -> Pixels {
    scaled(theme::size("line_md_tall"))
}

/// A status badge ("Connected"), an inline command chip in a help text.
pub(crate) fn text_badge() -> Pixels {
    scaled(theme::size("text_badge"))
}

pub(crate) fn line_badge() -> Pixels {
    scaled(theme::size("line_badge"))
}

/// A ghost button's label ("Restore defaults").
pub(crate) fn text_ghost() -> Pixels {
    scaled(theme::size("text_ghost"))
}

pub(crate) fn line_ghost() -> Pixels {
    scaled(theme::size("line_ghost"))
}

/// An uppercase section header, a "WIP" badge.
pub(crate) fn text_xxs() -> Pixels {
    scaled(theme::size("text_xxs"))
}

pub(crate) fn line_xxs() -> Pixels {
    scaled(theme::size("line_xxs"))
}

/// A property category's header, an active ribbon category tab, a dock
/// title, a selected Explorer row's own label.
pub(crate) const WEIGHT_BOLD: FontWeight = FontWeight::BOLD;
/// An active document tab, an active Output tab, a selected Explorer row.
pub(crate) const WEIGHT_SEMIBOLD: FontWeight = FontWeight::SEMIBOLD;

/// The design is set in Manrope. `main::install_fonts` only names it when
/// the machine actually has it, so one without falls back to the platform
/// UI font rather than to nothing.
pub(crate) const FONT_FAMILY_UI: &str = "Manrope";
pub(crate) const FONT_FAMILY_MONO: &str = "JetBrains Mono";

/// The interface's and code's families in use: the theme's own when it
/// names one the text system has, else [`FONT_FAMILY_UI`] and
/// [`FONT_FAMILY_MONO`]. `theme::apply` sets them.
static FONTS: std::sync::LazyLock<std::sync::RwLock<(SharedString, SharedString)>> =
    std::sync::LazyLock::new(|| {
        std::sync::RwLock::new((FONT_FAMILY_UI.into(), FONT_FAMILY_MONO.into()))
    });

/// The interface's family, for an element that names one explicitly.
pub(crate) fn font_ui() -> SharedString {
    let fonts = FONTS
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    fonts.0.clone()
}

/// The code family: the Script Editor, numbers in fields, hex values.
pub(crate) fn font_mono() -> SharedString {
    let fonts = FONTS
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    fonts.1.clone()
}

/// Called by `theme::apply` once the theme's families are resolved.
pub(crate) fn set_fonts(ui: SharedString, mono: SharedString) {
    let mut fonts = FONTS
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *fonts = (ui, mono);
}

/// The size to hand a toolkit widget, an `Input`, a `Select`, a
/// `ColorPicker`: so its text comes out at [`text_md`].
///
/// The toolkit sizes text in fixed steps and scales `Size::Size` by 0.875,
/// so this is [`text_md`] said backwards. Without it the Properties panel
/// reads as two type scales, one for names and a bigger one for values.
pub(crate) fn field_size() -> Size {
    Size::Size(px(f32::from(text_md()) / 0.875))
}

// ------------------------------------------------------------- dimensions
//
// All of these scale with the type, Blender-style: a 2x scale that grew the
// labels but left the rows at 20px would just clip them.

pub(crate) fn topbar_height() -> Pixels {
    scaled(theme::size("topbar_height"))
}

pub(crate) fn menu_bar_height() -> Pixels {
    scaled(theme::size("menu_bar_height"))
}

pub(crate) fn tabs_height() -> Pixels {
    scaled(theme::size("tabs_height"))
}

pub(crate) fn ribbon_tabs_height() -> Pixels {
    scaled(theme::size("ribbon_tabs_height"))
}

pub(crate) fn ribbon_height() -> Pixels {
    // The tiles inside lose the strip's padding and its rule, and need room
    // for their content and the primary ones' 44px floor, so the strip may
    // not shrink below either.
    let tile = ribbon_tile_content().max(primary_target());
    scaled(theme::size("ribbon_height")).max(tile + ribbon_strip_padding())
}

/// The ribbon strip's padding above and below its tiles, and its 1px rule.
pub(crate) fn ribbon_pad_top() -> Pixels {
    px(theme::size("ribbon_pad_top"))
}

pub(crate) fn ribbon_pad_bottom() -> Pixels {
    px(theme::size("ribbon_pad_bottom"))
}

pub(crate) fn ribbon_strip_padding() -> Pixels {
    ribbon_pad_top() + ribbon_pad_bottom() + px(1.)
}

/// A ribbon tile's padding inside its plate, the same on all four sides.
pub(crate) fn ribbon_tile_pad() -> Pixels {
    px(theme::size("ribbon_tile_pad"))
}

/// Between a ribbon tile's icon and its label.
pub(crate) fn ribbon_tile_gap() -> Pixels {
    scaled(theme::size("ribbon_tile_gap"))
}

/// A ribbon tile's icon, gap and one label line, with its padding around.
pub(crate) fn ribbon_tile_content() -> Pixels {
    ribbon_icon() + ribbon_tile_gap() + line_xs() + ribbon_tile_pad() * 2.
}

pub(crate) fn dock_tabs_height() -> Pixels {
    scaled(theme::size("dock_tabs_height"))
}

/// The "+" cell at the end of a tab strip, and its narrower dock twin. Both
/// clear WCAG 2.5.8's 24x24 floor at every scale ≥ 0.6.
pub(crate) fn tab_add_width() -> Pixels {
    scaled(theme::size("tab_add_width"))
}

pub(crate) fn dock_tab_add_width() -> Pixels {
    scaled(theme::size("dock_tab_add_width"))
}

/// Each side dock. Wider than the frame's 228 because the label column is
/// wider, because the label is 14px instead of 9px, and 14px wider again
/// so a property control can take the reference's full 130 without
/// costing a name column pixel (see [`value_width`]).
pub(crate) fn dock_width() -> f32 {
    theme::size("dock_width") * font_scale()
}

/// The bottom dock: its tab strip and five rows under it, Output's log, or
/// the Viewport dock's settings.
///
/// Counted in rows rather than scaled from one number, because a row has
/// WCAG's 24px floor under it: at 0.5x the rows barely shrink, and a dock
/// that halved would clip them.
pub(crate) fn dock_height() -> f32 {
    f32::from(dock_tabs_height() + row_height() * 5.)
}

/// A ribbon button, and the stacked-row column beside it.
pub(crate) fn tile_width() -> Pixels {
    scaled(theme::size("tile_width"))
}

pub(crate) fn stack_width() -> Pixels {
    scaled(theme::size("stack_width"))
}

/// A ribbon tile's icon, and the transform cluster's square and glyph.
pub(crate) fn ribbon_icon() -> Pixels {
    scaled(theme::size("ribbon_icon"))
}

pub(crate) fn ribbon_cluster() -> Pixels {
    scaled(theme::size("ribbon_cluster"))
}

pub(crate) fn ribbon_cluster_icon() -> Pixels {
    scaled(theme::size("ribbon_cluster_icon"))
}

/// The ribbon tab strip: the space between tabs, and the selected tab's
/// plate (a width or height of 0 sizes it to its label).
pub(crate) fn ribbon_tab_gap() -> Pixels {
    scaled(theme::size("ribbon_tab_gap"))
}

pub(crate) fn ribbon_tab_width() -> Pixels {
    scaled(theme::size("ribbon_tab_width"))
}

pub(crate) fn ribbon_tab_height() -> Pixels {
    scaled(theme::size("ribbon_tab_height"))
}

/// The selected ribbon tab's weight, a CSS weight (400 regular, 700 bold).
pub(crate) fn ribbon_tab_weight() -> FontWeight {
    FontWeight(theme::size("ribbon_tab_weight"))
}

/// One Explorer indent step, in unscaled pixels as the rows have always
/// used it.
pub(crate) fn tree_indent() -> f32 {
    theme::size("tree_indent")
}

pub(crate) fn separator_height() -> Pixels {
    scaled(theme::size("separator_height"))
}

/// One property row, and its name column. A row is a pointer target (it
/// hovers, and its control lives inside it), so it takes the floor.
pub(crate) fn row_height() -> Pixels {
    scaled_target(theme::size("row_height"))
}

/// A property row's name column.
///
/// Sized so the long `Workspace` names (`AllowThirdPartySales`,
/// `ClientAnimatorThrottling`) read in full at [`text_md`] while a
/// dropdown beside them still shows `Automatic` whole: a name cut to an
/// ellipsis is a name a screen reader and a sighted user both have to
/// guess at. The one name longer still, `FallenPartsDestroyHeight`,
/// truncates at the default dock width and reads whole once it is
/// dragged wider.
pub(crate) fn row_label_width() -> Pixels {
    scaled(theme::size("row_label_width"))
}

/// A property row's control, when it is a single field, dropdown or toggle:
/// parked at the row's right edge, every remaining pixel going to the name.
///
/// The reference's 130. The default [`dock_width`] carries the 14px this
/// takes over the old 116, so most of `Workspace`'s longer names still
/// read whole. The few longer still (`ClientAnimatorThrottling`) truncate
/// whatever the control's width and carry their full name in a tooltip
/// instead (see `shell::rows::property_shell`).
pub(crate) fn value_width() -> Pixels {
    scaled(theme::size("value_width"))
}

/// A field that lives in a dock's tab strip (the Output search): the
/// strip is [`dock_tabs_height`] less its own 5px inset each side, and a
/// field taller than that overflows it instead of centring in it. Still
/// over WCAG 2.5.8's floor.
pub(crate) fn strip_field_height() -> Pixels {
    scaled_target(theme::size("strip_field_height"))
}

/// A property section's header.
pub(crate) fn section_height() -> Pixels {
    scaled(theme::size("section_height"))
}

/// One Explorer row, clickable, so likewise floored.
pub(crate) fn tree_row_height() -> Pixels {
    scaled_target(theme::size("tree_row_height"))
}

/// A text field, a select trigger, a stepper, the search box at the top of
/// a dock, all one height, straight off the `InputsStyle` frame, and
/// comfortably over WCAG 2.5.8's 24x24 target floor.
pub(crate) fn input_height() -> Pixels {
    scaled_target(theme::size("input_height"))
}

/// The narrowest a single field of a composite value (a `Vector3`'s `X`)
/// may get before it wraps to the next line. Wide enough for a label, a
/// sign and four digits.
pub(crate) fn field_min_width() -> Pixels {
    scaled(theme::size("field_min_width"))
}

/// The top inset a toolkit `Select` needs to sit level with the text
/// fields beside it.
///
/// Measured, not derived: the toolkit's select trigger lays its row out at
/// its own fixed step height and **top-aligns** it inside whatever height
/// it is given, so a select dropped into a 31px field box rides 2-4px high
/// depending on its padding. Its text also sits ~1.5px above its own row's
/// centre. Together that is `select_inset` in `theme.json`: a compensation
/// for somebody else's layout, which is why it is one named value here
/// rather than a bare `px()` at the call site, and why it scales with
/// everything else. Last measured at 1x: 5.5 puts the label's ink centre on
/// the box's centre, as a text field's is (7.5 left it 2px low).
///
/// If a toolkit upgrade changes the select's internals this will be wrong
/// and will need re-measuring against a plain text field in the same panel.
pub(crate) fn select_inset() -> Pixels {
    scaled(theme::size("select_inset"))
}

/// `InputsStyle` again: the frame's inputs are padded 8px horizontally.
pub(crate) fn input_padding() -> Pixels {
    scaled(theme::size("input_padding"))
}

/// The switch someone actually sees: a pill, 15px tall, taken down twice on
/// review from the frame's 26px square checkbox, because at anything larger
/// it was the loudest thing in a property row and pulled the eye off the
/// values it sits beside. Kept at the same visual weight now that it is a
/// toggle rather than a box.
///
/// Shrinking the *switch* is fine; shrinking the *target* is not, which is
/// what [`checkbox_target`] is for. WCAG 2.5.8 is explicit that the control
/// may be smaller than the target it sits in.
pub(crate) fn toggle_height() -> Pixels {
    scaled(theme::size("toggle_height"))
}

/// The pill's own width, a fixed ratio of its height, not a separate
/// design value: a toggle narrower than this reads as a lozenge rather than
/// a track with somewhere to slide to, and one wider looks like a badge.
pub(crate) fn toggle_width() -> Pixels {
    scaled(theme::size("toggle_width"))
}

/// The thumb inside the track, with room to slide from one edge to the
/// other without ever touching the track's own rounded end.
pub(crate) fn toggle_thumb() -> Pixels {
    scaled(theme::size("toggle_thumb"))
}

/// The square a click has to land in to flip that toggle, never under
/// WCAG 2.5.8's floor, whatever the control inside it is doing.
pub(crate) fn checkbox_target() -> Pixels {
    scaled_target(theme::size("checkbox_target"))
}

/// The column a property row's expander chevron, and a section header's,
/// sits in, and, because a child field's name lines up under its parent's
/// rather than under the chevron, the step one level of nesting indents by.
/// Exactly the [`text_xs`] icon's own box: the glyph already sits well
/// inside that box, and [`label_gap`] is the air after it, so a wider slot
/// only pushes every name in the panel further from the edge.
pub(crate) fn chevron_slot() -> Pixels {
    scaled(theme::size("chevron_slot"))
}

/// The rail a property slider runs its value along. Thick enough to carry
/// the outline an empty one needs (see `shell::rows::slider`), thin enough
/// that the grip still reads as the control.
pub(crate) fn slider_rail() -> Pixels {
    scaled(theme::size("slider_rail"))
}

/// The grip on that rail. Smaller than the strip a click has to land in,
/// the same way [`toggle_height`] is smaller than [`checkbox_target`].
pub(crate) fn slider_thumb() -> Pixels {
    scaled(theme::size("slider_thumb"))
}

/// Below this a rail has fewer pixels than the value has steps, and
/// dragging it stops meaning anything. The row lets it push the panel
/// sideways rather than shrink past it.
pub(crate) fn slider_min_width() -> Pixels {
    scaled(theme::size("slider_min_width"))
}

/// The floor under a primary or destructive control's hit area, in both
/// directions. See [`PRIMARY_TARGET`].
pub(crate) fn primary_target() -> Pixels {
    px((PRIMARY_TARGET * font_scale()).max(PRIMARY_TARGET))
}

/// The smallest square any icon-only button is allowed to be.
pub(crate) fn hit_target() -> Pixels {
    scaled_target(target_floor())
}

// ---------------------------------------------------- properties  spacing
//
// Gestalt proximity: the gap *between* groups has to be visibly larger than
// the gap *within* one, or the whole panel collapses into a single
// undifferentiated block. These four values are that ratio.

pub(crate) fn panel_padding() -> Pixels {
    scaled(theme::size("panel_padding"))
}

pub(crate) fn row_gap() -> Pixels {
    scaled(theme::size("row_gap"))
}

/// A property row's inset from the panel's edge, both sides. Small, because
/// every name is indented past a chevron's slot on top of it (see
/// `shell::rows::name_indent`) and the dock already has its own inset.
pub(crate) fn row_padding() -> Pixels {
    scaled(theme::size("row_padding"))
}

/// Between a category header and its first row.
pub(crate) fn section_gap() -> Pixels {
    scaled(theme::size("section_gap"))
}

/// Between one category's last row and the next category's header, the
/// largest gap in the panel, and deliberately so.
pub(crate) fn group_gap() -> Pixels {
    scaled(theme::size("group_gap"))
}

/// Between two category headers with nothing between them. A collapsed
/// category is a tile, not a void: the header carries its own surface (see
/// `shell::rows::section_header`), so the grouping is read off the fill
/// and a full [`group_gap`] of dock between two bars just reads as a hole.
pub(crate) fn header_gap() -> Pixels {
    scaled(theme::size("header_gap"))
}

/// Inside a row, between a label and its own control. Shorter than
/// [`row_gap`] so each label unambiguously binds to its own input.
pub(crate) fn label_gap() -> Pixels {
    scaled(theme::size("label_gap"))
}

// -------------------------------------------------------------- behaviour
//
// Nothing below is measurable in a static frame. A design file has no
// keyboard focus, no open menu, no hover and no motion preference, so these
// are this project's own, chosen to sit inside the palette above rather
// than beside it.

/// Keyboard focus, and **only** keyboard focus (WCAG 2.4.7): a solid 2px
/// blue outline, held one pixel clear of the control's own edge.
///
/// Three things about the shape, all of them load-bearing:
///
/// - It is **outset**. WCAG 2.4.13 fails a bare 2px line drawn *inside* a
///   control, because the indicator has to cover at least the area of a 2px
///   perimeter and an inset line eats into the control instead of adding to
///   it.
/// - The 1px surface-coloured step is the gap, which is what keeps the ring
///   legible against a control that happens to be a similar blue.
/// - The order is the whole trick: GPUI paints a shadow list front-to-back
///   in *array* order, so the surface step lands on top and punches the
///   middle out of the blue one. Reverse them and an unfilled control, a
///   ribbon tab, a section header, comes back flooded solid blue.
///
/// [`check_on`] clears 3:1 against every surface in this module (asserted
/// in `tests`), which is WCAG 2.4.13's other half.
///
/// **This paints unconditionally**, and every caller applies it through
/// GPUI's `focus_visible`: its `:focus-visible` equivalent, which already
/// tracks input modality and refreshes the window when it flips. That is
/// what stops a mouse click from lighting up every button the pointer
/// touches, and it is the reason nothing here tracks modality itself: a
/// second source of truth for "was that the keyboard" is a second thing to
/// get wrong. Roving-tabindex children are no exception, each one owns a
/// real focus handle (see `shell::roving`), so `focus_visible` covers them
/// too.
pub(crate) fn focus_ring(surface: Rgba) -> Vec<BoxShadow> {
    vec![ring(check_on(), 3.), ring(surface, 1.)]
}

/// The OS "reduce motion" preference, mirrored from `App::reduce_motion`
/// so that a styling callback can read it.
///
/// GPUI owns the canonical flag, and `with_animation` already honours it,
/// but it never learns the platform's setting on its own (nothing in any of
/// its backends ever calls `set_reduce_motion`), and a `group_hover` style
/// is evaluated with no `App` in reach. So `main` probes the desktop for
/// the real preference once, sets both, and this is the copy the styling
/// side reads. Defaults to *off*.
static REDUCED_MOTION: AtomicBool = AtomicBool::new(false);

pub(crate) fn reduced_motion() -> bool {
    REDUCED_MOTION.load(Ordering::Relaxed)
}

pub(crate) fn set_reduced_motion(reduced: bool) -> bool {
    REDUCED_MOTION.swap(reduced, Ordering::Relaxed) != reduced
}

/// Every hover state the chrome draws starts from this, so an effect a theme
/// adds beyond the hover fill, a glow, today, reaches all of them. With no
/// such effect it hands `style` back untouched.
pub(crate) fn hover_fx(style: StyleRefinement) -> StyleRefinement {
    match theme::hover_glow() {
        Some(glow) => style.shadow(vec![glow]),
        None => style,
    }
}

/// A surface that floats over the shell: a menu, a popover, a tooltip.
/// The frame contains none, and on a UI this dark a drop shadow alone is
/// invisible, so the separation is carried by the hairline, with the
/// shadow only deepening the ground beneath it.
pub(crate) fn elevation() -> Vec<BoxShadow> {
    vec![ring(border2(), 1.), floating_shadow()]
}

/// [`elevation`]'s shadow alone, for a surface that draws its hairline as
/// a real border inside its own width (the snap popover: 248px including
/// the border) rather than as a ring outside it.
pub(crate) fn floating_shadow() -> BoxShadow {
    BoxShadow {
        color: theme::color("shadow").into(),
        offset: gpui_kit::point(px(0.), px(4.)),
        blur_radius: px(14.),
        spread_radius: px(0.),
        inset: false,
    }
}

/// [`focus_ring`] for a control that sits flush against its container's
/// edge, a document tab, a ribbon category tab.
///
/// An outset ring on those is clipped to two sides of four, which measures
/// about half the area WCAG 2.4.13 requires (`4w + 4h` for a 2px
/// perimeter). The criterion's own escape is to go *inside* instead, at
/// 3px rather than 2, so that is what this does, and nothing can clip it.
pub(crate) fn focus_ring_inset() -> Vec<BoxShadow> {
    focus_ring_inset_in(check_on())
}

/// [`focus_ring_inset`] in `color`, for a ring drawn over a fill the user
/// chose (see [`ring_over`]).
pub(crate) fn focus_ring_inset_in(color: Rgba) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: color.into(),
        offset: gpui_kit::point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(3.),
        inset: true,
    }]
}

/// The colour an inset ring takes over `fills` (each composited on
/// `ground`): the accent wherever it clears 3:1 against all of them, else
/// whichever of white and black clears the most. A tagged Folder's row is
/// filled with whatever colour the user tagged it, a blue as close to the
/// accent as they like; white or black always gets at least 4.58:1
/// (√21) against any opaque colour, so the ring never disappears into it.
pub(crate) fn ring_over(accent: Rgba, ground: Rgba, fills: &[Rgba]) -> Rgba {
    let backdrops: Vec<Rgba> = std::iter::once(ground)
        .chain(fills.iter().map(|&fill| composite(fill, ground)))
        .collect();
    let worst = |ring: Rgba| {
        backdrops
            .iter()
            .map(|&backdrop| crate::accent::contrast(ring, backdrop))
            .fold(f32::INFINITY, f32::min)
    };
    if worst(accent) >= 3. {
        return accent;
    }
    let white = gpui_kit::rgb(0xFFFFFF);
    let black = gpui_kit::rgb(0x000000);
    if worst(white) >= worst(black) {
        white
    } else {
        black
    }
}

/// `foreground`, with its own alpha, painted over an opaque `background`.
pub(crate) fn composite(foreground: Rgba, background: Rgba) -> Rgba {
    let mix = |f: f32, b: f32| f * foreground.a + b * (1. - foreground.a);
    Rgba {
        r: mix(foreground.r, background.r),
        g: mix(foreground.g, background.g),
        b: mix(foreground.b, background.b),
        a: 1.,
    }
}

fn ring(color: Rgba, width: f32) -> BoxShadow {
    BoxShadow {
        color: color.into(),
        offset: gpui_kit::point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(width),
        inset: false,
    }
}

/// How long a menu takes to arrive. Short enough to feel like a response,
/// long enough to show where the menu came from.
pub(crate) const DURATION_MENU: Duration = Duration::from_millis(160);

/// How long a hover state takes to fade in, and out again: every `hover` and
/// `group_hover` style's colours ease over it (the vendored GPUI's
/// `HoverTransition`, installed by `scale::install`). Brief enough that a
/// pointer sweeping across a list leaves a short trail rather than a smear.
pub(crate) const DURATION_HOVER: Duration = Duration::from_millis(120);

/// Fast out, slow in, the curve everything in this shell animates on.
pub(crate) fn easing_soft(delta: f32) -> f32 {
    let t = delta.clamp(0., 1.);
    1. - (1. - t).powi(3)
}

#[cfg(test)]
#[path = "tokens/tests.rs"]
pub(crate) mod tests;
