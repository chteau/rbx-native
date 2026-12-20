//! ui_check: every `ScreenGui` under `StarterGui` laid out and drawn at a
//! phone's, a tablet's, a desktop's and a TV's screen, through the very
//! layout and painter the viewport uses, on a thread of its own, once the
//! screens' images, meshes and materials are in. Answers with one contact
//! sheet (two devices a row, each at its own resolution), or one image per
//! device, and the problems a player on that device would hit.

use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use image::{imageops, RgbaImage};
use rbx_assets::AssetResolver;
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_viewer::{GuiCanvas, Headless, PseudoLocale, SafeInsets};

use crate::mcp::{image_content, text_content, JobOutcome};

use super::capture::encode;

pub(super) type Step = Receiver<JobOutcome>;

struct Device {
    name: &'static str,
    size: (u32, u32),
    /// Notch and home-bar insets, landscape.
    insets: SafeInsets,
    touch: bool,
}

const NO_INSETS: SafeInsets = SafeInsets {
    left: 0.0,
    top: 0.0,
    right: 0.0,
    bottom: 0.0,
};

const DEVICES: [Device; 4] = [
    Device {
        name: "phone 844x390",
        size: (844, 390),
        insets: SafeInsets {
            left: 47.0,
            top: 0.0,
            right: 47.0,
            bottom: 21.0,
        },
        touch: true,
    },
    Device {
        name: "tablet 1024x768",
        size: (1024, 768),
        insets: SafeInsets {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 20.0,
        },
        touch: true,
    },
    Device {
        name: "desktop 1920x1080",
        size: (1920, 1080),
        insets: NO_INSETS,
        touch: false,
    },
    Device {
        name: "console 1920x1080",
        size: (1920, 1080),
        insets: NO_INSETS,
        touch: false,
    },
];

/// Apple's and Roblox's smallest comfortable tap target, in points.
const MIN_TAP: f32 = 44.0;
/// The smallest readable text on a phone, and from a couch.
const MIN_TEXT_PHONE: f32 = 14.0;
const MIN_TEXT_TV: f32 = 24.0;
const BACKDROP: [f32; 3] = [0.35, 0.37, 0.4];
/// The longest side a device is sent at. Claude reads an image up to 1568
/// px on its long edge as it is and scales a larger one down on arrival, so
/// a 1920x1080 screen goes out at 1568x882 and the smaller ones as drawn.
const CELL_MAX_SIDE: u32 = 1568;
/// Devices side by side on a row of the sheet.
const COLUMNS: usize = 2;
const GAP: u32 = 8;
/// The most one image of an MCP answer may be, as Claude's API takes it:
/// 8000 px a side and 5 MB of base64. A larger sheet goes out a device at a
/// time.
const IMAGE_MAX_SIDE: u32 = 8000;
const IMAGE_MAX_BASE64: usize = 5 * 1024 * 1024;
/// How long the check waits for the screens' assets before drawing without
/// the ones still on their way: the job itself gives up at 90 s.
const ASSET_WAIT: Duration = Duration::from_secs(30);
const ASSET_POLL: Duration = Duration::from_millis(50);

/// Starts the check on a copy of `dom`; `only` names one `ScreenGui`.
pub(super) fn begin(dom: &WeakDom, only: Option<String>, per_device: bool) -> Result<Step, String> {
    begin_with(dom, only, per_device, None)
}

/// [`begin`], its assets resolved through `assets` rather than the
/// editor's cache and fetcher when given.
fn begin_with(
    dom: &WeakDom,
    only: Option<String>,
    per_device: bool,
    assets: Option<AssetResolver>,
) -> Result<Step, String> {
    let screens = screens(dom, only.as_deref());
    if screens.is_empty() {
        return Err(match only {
            Some(name) => format!("StarterGui has no ScreenGui named {name}"),
            None => "StarterGui has no ScreenGui to check".to_owned(),
        });
    }
    let dom = without_world(dom);
    let (sender, receiver) = channel();
    std::thread::Builder::new()
        .name("ui_check".into())
        .spawn(move || {
            let _ = sender.send(run(&dom, &screens, per_device, assets));
        })
        .map_err(|err| format!("ui_check could not start: {err}"))?;
    Ok(receiver)
}

pub(super) fn progress(step: &Step) -> Option<JobOutcome> {
    match step.try_recv() {
        Ok(outcome) => Some(outcome),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err("ui_check stopped".to_owned())),
    }
}

/// A copy of `dom` with nothing in `Workspace` but its cameras (which a
/// `ViewportFrame` may look through). A canvas is drawn with no scene behind
/// it, yet building the viewer bakes every `SurfaceGui` in the world into a
/// texture of its own on a device next to the viewport's: a few hundred signs
/// took gigabytes and left the canvas' own target out of memory, so every
/// readback failed.
fn without_world(dom: &WeakDom) -> WeakDom {
    let mut copy = dom.clone();
    let workspace = copy
        .root_refs()
        .iter()
        .copied()
        .find(|r| copy.get(*r).is_some_and(|i| i.class() == "Workspace"));
    let Some(workspace) = workspace.and_then(|r| copy.get(r)) else {
        return copy;
    };
    let world: Vec<Ref> = workspace
        .children()
        .iter()
        .copied()
        .filter(|r| copy.get(*r).is_some_and(|i| i.class() != "Camera"))
        .collect();
    for r in world {
        copy.remove(r);
    }
    copy
}

fn screens(dom: &WeakDom, only: Option<&str>) -> Vec<Ref> {
    let starter = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterGui"));
    let Some(starter) = starter.and_then(|r| dom.get(r)) else {
        return Vec::new();
    };
    starter
        .children()
        .iter()
        .copied()
        .filter(|r| {
            dom.get(*r).is_some_and(|i| {
                i.class() == "ScreenGui" && only.is_none_or(|name| i.name() == name)
            })
        })
        .collect()
}

fn viewer(dom: &WeakDom, assets: Option<AssetResolver>) -> Result<Headless, String> {
    match assets {
        Some(resolver) => Headless::from_dom_shared_resolved(dom, resolver),
        None => Headless::from_dom_shared(dom),
    }
}

/// Draws every screen once, which asks for its images, and folds in what
/// lands until nothing is left on its way or [`ASSET_WAIT`] is up: the
/// viewer streams its assets and would otherwise draw every image blank and
/// every `ViewportFrame` part without its material. How many are still
/// loading.
fn settle(viewer: &mut Headless, screens: &[Ref]) -> Result<usize, String> {
    for &screen in screens {
        viewer.render_gui(screen, DEVICES[0].size, BACKDROP)?;
    }
    let deadline = Instant::now() + ASSET_WAIT;
    loop {
        viewer.swap_assets();
        let loading = viewer.assets_in_flight();
        if loading == 0 || Instant::now() >= deadline {
            return Ok(loading);
        }
        std::thread::sleep(ASSET_POLL);
    }
}

/// Every screen at every device, screen by screen in [`DEVICES`] order,
/// each scaled to [`CELL_MAX_SIDE`], with what [`check`] found.
fn draw(
    viewer: &mut Headless,
    dom: &WeakDom,
    screens: &[Ref],
) -> Result<(Vec<RgbaImage>, Vec<String>), String> {
    let mut issues = Vec::new();
    let mut cells = Vec::new();
    for &screen in screens {
        for device in &DEVICES {
            viewer.set_gui_safe_insets(device.insets);
            viewer.set_pseudo_locale(None);
            let canvas = viewer.render_gui(screen, device.size, BACKDROP)?;
            check(dom, device, &canvas, &mut issues);
            // Text that only just fits breaks in the first translation.
            viewer.set_pseudo_locale(Some(PseudoLocale { mirror: false }));
            let grown = viewer.render_gui(screen, device.size, BACKDROP)?;
            for &text in &grown.overflows {
                issues.push(format!(
                    "{} / {}: text_tight, its text overflows once it grows 40% (a German or French translation); give it room or set TextScaled with a UITextSizeConstraint",
                    device.name,
                    full_name(dom, text)
                ));
            }
            cells.push(cell(canvas)?);
        }
    }
    viewer.set_pseudo_locale(None);
    issues.sort();
    issues.dedup();
    Ok((cells, issues))
}

fn run(
    dom: &WeakDom,
    screens: &[Ref],
    per_device: bool,
    assets: Option<AssetResolver>,
) -> JobOutcome {
    let mut viewer = viewer(dom, assets)?;
    let loading = settle(&mut viewer, screens)?;
    let (cells, issues) = draw(&mut viewer, dom, screens)?;
    let names: Vec<String> = screens.iter().map(|s| full_name(dom, *s)).collect();
    let columns: Vec<&str> = DEVICES.iter().map(|d| d.name).collect();
    let mut text = format!(
        "ui_check: {} screen(s) ({}) at {} devices ({}).\n",
        screens.len(),
        names.join(", "),
        DEVICES.len(),
        columns.join(", ")
    );
    let mut images = Vec::new();
    if !per_device {
        let sheet = sheet(&cells);
        let (width, height) = sheet.dimensions();
        let jpeg = encode(sheet)?;
        if fits(width, height, jpeg.len()) {
            text.push_str(&format!(
                "One contact sheet, {width}x{height}: each screen on two rows, phone and tablet then desktop and console, each device at its own resolution (1920x1080 scaled to 1568x882). Ask per_device=true to read each one at full size.\n"
            ));
            images.push(image_content(&jpeg));
        } else {
            text.push_str(&format!(
                "The contact sheet would be {width}x{height}, past the 8000 px a side or 5 MB one image may be, so here is one image per device.\n"
            ));
        }
    }
    if images.is_empty() {
        let order: Vec<String> = names
            .iter()
            .flat_map(|name| DEVICES.iter().map(move |d| format!("{name} / {}", d.name)))
            .collect();
        text.push_str(&format!(
            "{} images, in order: {}.\n",
            cells.len(),
            order.join(", ")
        ));
        for cell in cells {
            images.push(image_content(&encode(cell)?));
        }
    }
    if loading > 0 {
        text.push_str(&format!(
            "{loading} asset(s) were still loading after {} s and are drawn without.\n",
            ASSET_WAIT.as_secs()
        ));
    }
    let failed = viewer.drain_warnings();
    if !failed.is_empty() {
        text.push_str("Assets that did not load:\n");
        for warning in failed.iter().take(20) {
            text.push_str(&format!("- {warning}\n"));
        }
    }
    if issues.is_empty() {
        text.push_str("No issues found. Still look at every device in the images.");
    } else {
        text.push_str(&format!("{} issue(s):\n", issues.len()));
        for issue in issues.iter().take(120) {
            text.push_str("- ");
            text.push_str(issue);
            text.push('\n');
        }
        if issues.len() > 120 {
            text.push_str(&format!("... and {} more\n", issues.len() - 120));
        }
    }
    let mut outcome = vec![text_content(&text)];
    outcome.extend(images);
    Ok(outcome)
}

/// Whether a `width`x`height` JPEG of `bytes` fits one MCP image.
fn fits(width: u32, height: u32, bytes: usize) -> bool {
    width.max(height) <= IMAGE_MAX_SIDE && bytes.div_ceil(3) * 4 <= IMAGE_MAX_BASE64
}

fn check(dom: &WeakDom, device: &Device, canvas: &GuiCanvas, issues: &mut Vec<String>) {
    let (w, h) = (device.size.0 as f32, device.size.1 as f32);
    let safe = [
        device.insets.left,
        device.insets.top,
        w - device.insets.right,
        h - device.insets.bottom,
    ];
    let mut buttons: Vec<(Ref, [f32; 4])> = Vec::new();
    // The first box is the screen's own frame.
    for gui in canvas.boxes.iter().skip(1) {
        let Some(instance) = dom.get(gui.referent) else {
            continue;
        };
        let [x, y, bw, bh] = gui.rect;
        let name = || full_name(dom, gui.referent);
        if bw < 1.0 || bh < 1.0 {
            continue;
        }
        if x < -1.0 || y < -1.0 || x + bw > w + 1.0 || y + bh > h + 1.0 {
            issues.push(format!(
                "{} / {}: off_screen, it reaches past the screen's edge ({:.0},{:.0} {:.0}x{:.0})",
                device.name,
                name(),
                x,
                y,
                bw,
                bh
            ));
        }
        let class = instance.class();
        let pressable = matches!(class, "TextButton" | "ImageButton" | "TextBox");
        if pressable {
            buttons.push((gui.referent, gui.rect));
            if device.touch && (bw < MIN_TAP || bh < MIN_TAP) {
                issues.push(format!(
                    "{} / {}: small_tap_target, {:.0}x{:.0} px; a finger needs {MIN_TAP:.0}x{MIN_TAP:.0}",
                    device.name,
                    name(),
                    bw,
                    bh
                ));
            }
            let inside = x >= safe[0] - 1.0
                && y >= safe[1] - 1.0
                && x + bw <= safe[2] + 1.0
                && y + bh <= safe[3] + 1.0;
            if !inside && has_insets(&device.insets) {
                issues.push(format!(
                    "{} / {}: unsafe_area, under the notch or the home bar; set the ScreenGui's ScreenInsets to CoreUISafeInsets or move it in",
                    device.name,
                    name()
                ));
            }
        }
        if matches!(class, "TextLabel" | "TextButton" | "TextBox") {
            let scaled = matches!(
                instance.properties().get("TextScaled"),
                Some(Variant::Bool(true))
            );
            let size = match instance.properties().get("TextSize") {
                Some(Variant::Float32(size)) => *size,
                _ => 14.0,
            } * gui.size_scale;
            let has_text = matches!(instance.properties().get("Text"), Some(Variant::String(t)) if !t.trim().is_empty());
            let floor = if device.name.starts_with("console") {
                MIN_TEXT_TV
            } else if device.touch {
                MIN_TEXT_PHONE
            } else {
                0.0
            };
            if has_text && !scaled && size < floor {
                issues.push(format!(
                    "{} / {}: small_text, TextSize {:.0} px; under {floor:.0} is hard to read on this device",
                    device.name,
                    name(),
                    size
                ));
            }
        }
    }
    for (i, (a, ra)) in buttons.iter().enumerate() {
        for (b, rb) in &buttons[i + 1..] {
            if is_ancestor(dom, *a, *b) || is_ancestor(dom, *b, *a) {
                continue;
            }
            let ox = (ra[0] + ra[2]).min(rb[0] + rb[2]) - ra[0].max(rb[0]);
            let oy = (ra[1] + ra[3]).min(rb[1] + rb[3]) - ra[1].max(rb[1]);
            let smaller = (ra[2] * ra[3]).min(rb[2] * rb[3]);
            if ox > 0.0 && oy > 0.0 && ox * oy > smaller * 0.2 {
                issues.push(format!(
                    "{} / {}: overlapping_buttons, covers {} so a tap can hit either",
                    device.name,
                    full_name(dom, *a),
                    full_name(dom, *b)
                ));
            }
        }
    }
}

fn has_insets(insets: &SafeInsets) -> bool {
    insets.left + insets.top + insets.right + insets.bottom > 0.0
}

fn is_ancestor(dom: &WeakDom, ancestor: Ref, of: Ref) -> bool {
    let mut up = dom.parent(of);
    while let Some(parent) = up {
        if parent == ancestor {
            return true;
        }
        up = dom.parent(parent);
    }
    false
}

fn full_name(dom: &WeakDom, of: Ref) -> String {
    let mut names = Vec::new();
    let mut at = Some(of);
    while let Some(r) = at {
        let Some(instance) = dom.get(r) else { break };
        names.push(instance.name().to_owned());
        at = dom.parent(r);
    }
    names.reverse();
    names.join(".")
}

/// A canvas as sent: at its own size, its long side brought down to
/// [`CELL_MAX_SIDE`].
fn cell(canvas: GuiCanvas) -> Result<RgbaImage, String> {
    let (w, h) = canvas.size;
    let image = RgbaImage::from_raw(w, h, canvas.pixels)
        .ok_or_else(|| "a GUI canvas has the wrong size".to_owned())?;
    let longest = w.max(h);
    if longest <= CELL_MAX_SIDE {
        return Ok(image);
    }
    let scale =
        |side: u32| (u64::from(side) * u64::from(CELL_MAX_SIDE) / u64::from(longest)).max(1) as u32;
    Ok(imageops::resize(
        &image,
        scale(w),
        scale(h),
        imageops::FilterType::Triangle,
    ))
}

/// `cells` [`COLUMNS`] to a row, each row as tall as its tallest cell.
fn sheet(cells: &[RgbaImage]) -> RgbaImage {
    let rows: Vec<&[RgbaImage]> = cells.chunks(COLUMNS).collect();
    let tallest = |row: &[RgbaImage]| row.iter().map(RgbaImage::height).max().unwrap_or(0);
    let width = rows
        .iter()
        .map(|row| row.iter().map(|c| c.width() + GAP).sum::<u32>() + GAP)
        .max()
        .unwrap_or(1);
    let height = rows.iter().map(|row| tallest(row) + GAP).sum::<u32>() + GAP;
    let mut out = RgbaImage::from_pixel(width, height, image::Rgba([24, 24, 27, 255]));
    let mut y = GAP;
    for row in rows {
        let mut x = GAP;
        for cell in row {
            imageops::overlay(&mut out, cell, i64::from(x), i64::from(y));
            x += cell.width() + GAP;
        }
        y += tallest(row) + GAP;
    }
    out
}

#[cfg(test)]
mod tests;
