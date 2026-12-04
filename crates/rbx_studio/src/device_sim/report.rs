//! What the Play client reports about itself (`Uplink::Device`), as the
//! Device Simulator shows it: a badge line and a first-report Output line;
//! and what the client is told back, the keyboard cover's rect.

use rbx_play::protocol::DeviceReport;

/// `client 852×393 · touch · ten-foot off`, for the device badge.
pub(crate) fn summary(report: &DeviceReport) -> String {
    let (w, h) = viewport(report);
    let inputs: Vec<&str> = [
        (report.touch_enabled, t!("devicesim-input-touch")),
        (report.keyboard_enabled, t!("devicesim-input-keyboard")),
        (report.gamepad_enabled, t!("devicesim-input-gamepad")),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect();
    let inputs = match inputs.is_empty() {
        true => t!("devicesim-input-none").to_owned(),
        false => inputs.join(" + "),
    };
    let size = format!("{w}\u{d7}{h}");
    let mut line = match report.ten_foot {
        true => t!(
            "devicesim-summary-ten-foot-on",
            size = size,
            inputs = inputs
        ),
        false => t!(
            "devicesim-summary-ten-foot-off",
            size = size,
            inputs = inputs
        ),
    };
    if report.on_screen_keyboard_visible {
        line.push_str(&format!(" \u{b7} {}", t!("devicesim-summary-keyboard")));
    }
    if let Some(last) = &report.last_input {
        line.push_str(&format!(
            " \u{b7} {}",
            t!("devicesim-summary-last-input", input = last)
        ));
    }
    line
}

/// Whether the client's `ViewportSize` is not the simulated screen. Sober
/// reports no safe-area insets, so the whole window is the viewport.
pub(crate) fn mismatch(report: &DeviceReport, screen: (u32, u32)) -> bool {
    viewport(report) != screen
}

/// The Output line for a Play's first report: every value, by its Roblox
/// name, so a live test leaves a record of what the client said.
pub(crate) fn output_line(report: &DeviceReport, screen: Option<(u32, u32)>) -> String {
    let (w, h) = viewport(report);
    let values = format!(
        "ViewportSize {w}\u{d7}{h}, TouchEnabled {}, KeyboardEnabled {}, \
         GamepadEnabled {}, IsTenFootInterface {}, PreferredInput {}, \
         OnScreenKeyboardVisible {}",
        report.touch_enabled,
        report.keyboard_enabled,
        report.gamepad_enabled,
        report.ten_foot,
        report
            .preferred_input
            .as_deref()
            .unwrap_or_else(|| t!("devicesim-check-unavailable")),
        report.on_screen_keyboard_visible,
    );
    let Some((sw, sh)) = screen else {
        return t!("devicesim-check", values = values);
    };
    let simulated = format!("{sw}\u{d7}{sh}");
    match mismatch(report, (sw, sh)) {
        true => t!(
            "devicesim-check-differs",
            values = values,
            screen = simulated
        ),
        false => t!(
            "devicesim-check-matches",
            values = values,
            screen = simulated
        ),
    }
}

/// The keyboard cover as the client's `OnScreenKeyboardPosition` and
/// `OnScreenKeyboardSize`: `[x, y, width, height]` of a `height`-tall cover
/// across the bottom of a `screen`-sized client (1:1 in Play), all zero
/// while it is down.
pub(crate) fn keyboard_rect((w, h): (u32, u32), height: u32) -> [u32; 4] {
    match height.min(h) {
        0 => [0; 4],
        k => [0, h - k, w, k],
    }
}

fn viewport(report: &DeviceReport) -> (u32, u32) {
    let round = |v: f64| v.round().max(0.0) as u32;
    (round(report.viewport_width), round(report.viewport_height))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> DeviceReport {
        DeviceReport {
            viewport_width: 852.0,
            viewport_height: 393.0,
            ..DeviceReport::default()
        }
    }

    #[test]
    fn summary_lists_inputs() {
        let touch = DeviceReport {
            touch_enabled: true,
            ..base()
        };
        assert_eq!(
            summary(&touch),
            "client 852\u{d7}393 \u{b7} touch \u{b7} ten-foot off"
        );
        let two = DeviceReport {
            keyboard_enabled: true,
            gamepad_enabled: true,
            ..base()
        };
        assert!(summary(&two).contains("keyboard + gamepad"));
        assert!(summary(&base()).contains("no input"));
    }

    #[test]
    fn summary_flags_keyboard_and_ten_foot() {
        let r = DeviceReport {
            ten_foot: true,
            on_screen_keyboard_visible: true,
            ..base()
        };
        let s = summary(&r);
        assert!(s.contains("ten-foot on"));
        assert!(s.ends_with(" \u{b7} keyboard shown"));
    }

    #[test]
    fn mismatch_compares_the_rounded_viewport() {
        let r = DeviceReport {
            viewport_width: 852.4,
            ..base()
        };
        assert!(!mismatch(&r, (852, 393)));
        assert!(mismatch(&r, (851, 393)));
    }

    #[test]
    fn output_line_verdicts() {
        let r = DeviceReport {
            preferred_input: Some("Touch".to_owned()),
            ..base()
        };
        assert!(output_line(&r, Some((852, 393))).ends_with("(matches)."));
        assert!(output_line(&r, Some((800, 393))).ends_with("(differs)."));
        let none = output_line(&base(), None);
        assert!(none.ends_with("OnScreenKeyboardVisible false."));
        assert!(none.contains("PreferredInput unavailable"));
    }

    #[test]
    fn keyboard_rect_sits_on_the_bottom_edge() {
        assert_eq!(keyboard_rect((393, 852), 300), [0, 552, 393, 300]);
        assert_eq!(keyboard_rect((852, 393), 0), [0; 4]);
        // Never taller than the screen.
        assert_eq!(keyboard_rect((100, 50), 80), [0, 0, 100, 50]);
    }
}
