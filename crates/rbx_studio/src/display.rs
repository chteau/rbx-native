//! What the hardware can actually show, which is what the render loop paces
//! itself to (see [`crate::pacing`]).
//!
//! GPUI reports a display's bounds and scale but never its refresh rate, so it is
//! asked of RandR directly. Off X11 nothing is asked and the loop falls back to
//! 60 Hz.

/// The fastest refresh rate any attached output is running at, in Hz.
///
/// The fastest rather than the one under the window: which output a window sits
/// on is the compositor's business and moves while it is dragged, whereas capping
/// too high only wastes frames the reader can override with `RBX_STUDIO_FPS`.
pub(crate) fn refresh_hz() -> Option<f32> {
    #[cfg(target_os = "linux")]
    {
        x11_refresh_hz()
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// GPUI's X11 scale factor when nothing names one: with no
/// `GPUI_X11_SCALE_FACTOR` and no `Xft.dpi` in the X resources, GPUI works
/// it out from the monitor's size in millimetres (RandR), which under
/// XWayland or on a screen reporting a made-up size can come out at any
/// factor up to 20, and a window ten times too big in device pixels is a
/// tiny one in logical pixels that the docks squeeze the viewport out of.
/// GTK reads that case as `GDK_SCALE`, else 1, and so does this: it sets
/// `GPUI_X11_SCALE_FACTOR` for GPUI to pick up. Must run before any other
/// thread starts, since it writes the environment.
#[cfg(target_os = "linux")]
pub(crate) fn pin_unnamed_x11_scale() {
    let on_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty());
    if on_wayland || std::env::var_os("GPUI_X11_SCALE_FACTOR").is_some() {
        return;
    }
    let Ok((connection, _)) = x11rb::connect(None) else {
        return;
    };
    let named = x11rb::resource_manager::new_from_default(&connection)
        .ok()
        .and_then(|database| {
            database
                .get_value::<f32>("Xft.dpi", "Xft.dpi")
                .ok()
                .flatten()
        })
        .is_some();
    if let Some(scale) = unnamed_scale(named, std::env::var("GDK_SCALE").ok().as_deref()) {
        std::env::set_var("GPUI_X11_SCALE_FACTOR", scale.to_string());
    }
}

/// The scale [`pin_unnamed_x11_scale`] sets: none when `Xft.dpi` names one,
/// else a positive whole `GDK_SCALE`, else 1.
#[cfg(target_os = "linux")]
fn unnamed_scale(xft_dpi: bool, gdk_scale: Option<&str>) -> Option<u32> {
    if xft_dpi {
        return None;
    }
    Some(
        gdk_scale
            .and_then(|scale| scale.trim().parse().ok())
            .filter(|&scale| scale > 0)
            .unwrap_or(1),
    )
}

#[cfg(target_os = "linux")]
fn x11_refresh_hz() -> Option<f32> {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::randr;

    let (connection, screen) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots.get(screen)?.root;
    let resources = randr::get_screen_resources_current(&connection, root)
        .ok()?
        .reply()
        .ok()?;

    let rates = resources.crtcs.iter().filter_map(|crtc| {
        let info = randr::get_crtc_info(&connection, *crtc, resources.config_timestamp)
            .ok()?
            .reply()
            .ok()?;
        // A CRTC with no mode is an output that is attached but switched off.
        let mode = resources.modes.iter().find(|mode| mode.id == info.mode)?;
        refresh_rate(mode.dot_clock, mode.htotal, mode.vtotal)
    });

    rates.fold(None, |fastest: Option<f32>, hz| {
        Some(fastest.map_or(hz, |fastest| fastest.max(hz)))
    })
}

/// A mode's vertical refresh rate: the pixel clock spread over every pixel the
/// scanout walks through, blanking intervals included.
///
/// Interlaced and double-scan modes are not corrected for; no desktop display
/// reports one, and being wrong by a factor of two would only move the cap.
#[cfg(target_os = "linux")]
fn refresh_rate(dot_clock: u32, htotal: u16, vtotal: u16) -> Option<f32> {
    let pixels = u64::from(htotal) * u64::from(vtotal);
    if dot_clock == 0 || pixels == 0 {
        return None;
    }

    Some(dot_clock as f32 / pixels as f32)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{refresh_rate, unnamed_scale};

    #[test]
    fn without_xft_dpi_the_scale_is_gdk_scale_or_one() {
        assert_eq!(unnamed_scale(true, Some("2")), None);
        assert_eq!(unnamed_scale(false, None), Some(1));
        assert_eq!(unnamed_scale(false, Some("2")), Some(2));
        assert_eq!(unnamed_scale(false, Some("0")), Some(1));
        assert_eq!(unnamed_scale(false, Some("1.5")), Some(1));
    }

    // Real modes, as `xrandr --verbose` prints them: 1080p60 over HDMI, and the
    // 1080p75 this desktop's own panels run.
    #[test]
    fn a_mode_is_its_clock_over_the_pixels_it_scans() {
        let sixty = refresh_rate(148_500_000, 2200, 1125).expect("a rate");
        assert!((sixty - 60.0).abs() < 0.05, "{sixty}");

        let seventy_five = refresh_rate(174_500_000, 2080, 1119).expect("a rate");
        assert!((seventy_five - 74.97).abs() < 0.05, "{seventy_five}");
    }

    #[test]
    fn a_mode_that_scans_nothing_has_no_rate() {
        assert_eq!(refresh_rate(0, 2200, 1125), None);
        assert_eq!(refresh_rate(148_500_000, 0, 1125), None);
        assert_eq!(refresh_rate(148_500_000, 2200, 0), None);
    }
}
