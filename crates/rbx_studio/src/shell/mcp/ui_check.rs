//! ui_check: every `ScreenGui` under `StarterGui` laid out and drawn at a
//! phone's, a tablet's, a desktop's and a TV's screen, through the very
//! layout and painter the viewport uses, on a thread of its own. Answers
//! with one contact sheet (a row per screen, a column per device) and the
//! problems a player on that device would hit.

use std::sync::mpsc::{channel, Receiver, TryRecvError};

use image::{imageops, RgbaImage};
use rbx_dom::{Ref, Variant, WeakDom};
use rbx_viewer::{GuiCanvas, Headless, PseudoLocale, SafeInsets};

use crate::mcp::{image_content, text_content, JobOutcome};

use super::capture::jpeg;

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
/// Each column of the sheet is drawn this tall.
const CELL_HEIGHT: u32 = 300;
const GAP: u32 = 8;

/// Starts the check on a copy of `dom`; `only` names one `ScreenGui`.
pub(super) fn begin(dom: &WeakDom, only: Option<String>) -> Result<Step, String> {
    let screens = screens(dom, only.as_deref());
    if screens.is_empty() {
        return Err(match only {
            Some(name) => format!("StarterGui has no ScreenGui named {name}"),
            None => "StarterGui has no ScreenGui to check".to_owned(),
        });
    }
    let dom = dom.clone();
    let (sender, receiver) = channel();
    std::thread::Builder::new()
        .name("ui_check".into())
        .spawn(move || {
            let _ = sender.send(run(&dom, &screens));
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

fn run(dom: &WeakDom, screens: &[Ref]) -> JobOutcome {
    let mut viewer = Headless::from_dom_shared(dom)?;
    let mut issues = Vec::new();
    let mut rows: Vec<Vec<RgbaImage>> = Vec::new();
    for &screen in screens {
        let mut row = Vec::new();
        for device in &DEVICES {
            viewer.set_gui_safe_insets(device.insets);
            viewer.set_pseudo_locale(None);
            let canvas = viewer.render_gui(screen, device.size, [0.35, 0.37, 0.4])?;
            check(dom, device, &canvas, &mut issues);
            // Text that only just fits breaks in the first translation.
            viewer.set_pseudo_locale(Some(PseudoLocale { mirror: false }));
            let grown = viewer.render_gui(screen, device.size, [0.35, 0.37, 0.4])?;
            for &text in &grown.overflows {
                issues.push(format!(
                    "{} / {}: text_tight, its text overflows once it grows 40% (a German or French translation); give it room or set TextScaled with a UITextSizeConstraint",
                    device.name,
                    full_name(dom, text)
                ));
            }
            row.push(cell(canvas)?);
        }
        rows.push(row);
    }
    viewer.set_pseudo_locale(None);
    let sheet = sheet(&rows);
    let (width, height) = sheet.dimensions();
    let names: Vec<String> = screens.iter().map(|s| full_name(dom, *s)).collect();
    let columns: Vec<&str> = DEVICES.iter().map(|d| d.name).collect();
    issues.sort();
    issues.dedup();
    let mut text = format!(
        "ui_check: {} screen(s) at {} devices. Contact sheet rows: {}. Columns: {}.\n",
        screens.len(),
        DEVICES.len(),
        names.join(", "),
        columns.join(", ")
    );
    if issues.is_empty() {
        text.push_str("No issues found. Still look at every cell of the sheet.");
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
    Ok(vec![
        text_content(&text),
        image_content(&jpeg(width, height, sheet.into_raw())?),
    ])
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

fn cell(canvas: GuiCanvas) -> Result<RgbaImage, String> {
    let (w, h) = canvas.size;
    let image = RgbaImage::from_raw(w, h, canvas.pixels)
        .ok_or_else(|| "a GUI canvas has the wrong size".to_owned())?;
    let width = (u64::from(w) * u64::from(CELL_HEIGHT) / u64::from(h.max(1))) as u32;
    Ok(imageops::resize(
        &image,
        width.max(1),
        CELL_HEIGHT,
        imageops::FilterType::Triangle,
    ))
}

fn sheet(rows: &[Vec<RgbaImage>]) -> RgbaImage {
    let width = rows
        .iter()
        .map(|row| row.iter().map(|c| c.width() + GAP).sum::<u32>() + GAP)
        .max()
        .unwrap_or(1);
    let height = rows.len() as u32 * (CELL_HEIGHT + GAP) + GAP;
    let mut out = RgbaImage::from_pixel(width, height, image::Rgba([24, 24, 27, 255]));
    for (y, row) in rows.iter().enumerate() {
        let mut x = GAP;
        for cell in row {
            imageops::overlay(
                &mut out,
                cell,
                i64::from(x),
                i64::from(GAP + y as u32 * (CELL_HEIGHT + GAP)),
            );
            x += cell.width() + GAP;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbx_dom::{UDim, UDim2, Variant};

    fn udim2(xs: f32, xo: i32, ys: f32, yo: i32) -> Variant {
        Variant::UDim2(UDim2 {
            x: UDim {
                scale: xs,
                offset: xo,
            },
            y: UDim {
                scale: ys,
                offset: yo,
            },
        })
    }

    /// One button too small to tap and hanging off the right edge, one
    /// fine button, and nothing else: the check names the first only.
    #[test]
    fn a_small_button_off_the_edge_is_reported() {
        let mut dom = WeakDom::new();
        let gui = dom.new_instance("StarterGui", "StarterGui", None);
        let screen = dom.new_instance("ScreenGui", "Hud", Some(gui));
        let bad = dom.new_instance("TextButton", "Tiny", Some(screen));
        let _ = dom.set_property(bad, "Position", udim2(1.0, -10, 0.5, 0));
        let _ = dom.set_property(bad, "Size", udim2(0.0, 30, 0.0, 30));
        let good = dom.new_instance("TextButton", "Play", Some(screen));
        let _ = dom.set_property(good, "Position", udim2(0.5, -100, 0.5, -30));
        let _ = dom.set_property(good, "Size", udim2(0.0, 200, 0.0, 60));
        let _ = dom.set_property(good, "TextSize", Variant::Float32(28.0));
        let step = begin(&dom, None).expect("a screen to check");
        let outcome = step
            .recv_timeout(std::time::Duration::from_secs(120))
            .expect("ui_check to finish")
            .expect("ui_check to succeed");
        let text = format!("{:?}", outcome[0]);
        assert!(text.contains("Hud.Tiny: off_screen"), "{text}");
        assert!(text.contains("Hud.Tiny: small_tap_target"), "{text}");
        assert!(!text.contains("Hud.Play: off_screen"), "{text}");
        assert!(!text.contains("Hud.Play: small_tap_target"), "{text}");
        assert_eq!(outcome.len(), 2, "text and the contact sheet");
    }

    #[test]
    fn no_screen_is_an_error() {
        let mut dom = WeakDom::new();
        dom.new_instance("StarterGui", "StarterGui", None);
        assert!(begin(&dom, None).is_err());
        assert!(begin(&dom, Some("Missing".into())).is_err());
    }
}
