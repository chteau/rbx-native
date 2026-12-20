use super::*;
use rbx_dom::{CFrameData, UDim, UDim2, Variant, Vector2Data, Vector3Data};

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

/// Enough sign-sized `SurfaceGui`s in the world to outgrow a 12 GB GPU
/// had the viewer baked them, and `screen=Hud` checked twice in a row
/// on the one shared device: both answer with the contact sheet.
#[test]
fn a_world_full_of_surface_guis_does_not_starve_the_canvas() {
    let mut dom = WeakDom::new();
    let gui = dom.new_instance("StarterGui", "StarterGui", None);
    let screen = dom.new_instance("ScreenGui", "Hud", Some(gui));
    let button = dom.new_instance("TextButton", "Play", Some(screen));
    let _ = dom.set_property(button, "Size", udim2(0.0, 200, 0.0, 60));
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    for _ in 0..800 {
        let part = dom.new_instance("Part", "Sign", Some(workspace));
        let at = CFrameData {
            position: Vector3Data {
                x: 4.0,
                y: 4.0,
                z: 4.0,
            },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        };
        let _ = dom.set_property(part, "CFrame", Variant::CFrame(at));
        let _ = dom.set_property(part, "size", Variant::Vector3(at.position));
        let sign = dom.new_instance("SurfaceGui", "Sign", Some(part));
        let _ = dom.set_property(sign, "SizingMode", Variant::Enum(0));
        let _ = dom.set_property(
            sign,
            "CanvasSize",
            Variant::Vector2(Vector2Data {
                x: 2048.0,
                y: 2048.0,
            }),
        );
        let label = dom.new_instance("TextLabel", "Text", Some(sign));
        let _ = dom.set_property(label, "Size", udim2(1.0, 0, 1.0, 0));
    }
    for _ in 0..2 {
        let outcome = begin(&dom, Some("Hud".into()))
            .expect("a screen to check")
            .recv_timeout(std::time::Duration::from_secs(300))
            .expect("ui_check to finish")
            .expect("ui_check to succeed");
        assert_eq!(outcome.len(), 2, "text and the contact sheet");
    }
}

#[test]
fn no_screen_is_an_error() {
    let mut dom = WeakDom::new();
    dom.new_instance("StarterGui", "StarterGui", None);
    assert!(begin(&dom, None).is_err());
    assert!(begin(&dom, Some("Missing".into())).is_err());
}
