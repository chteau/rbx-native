//! `UIBlur`: which one a frame takes, what it carries, and the beta it
//! hides behind.

use super::super::plan::set_ui_blur;
use super::*;

fn blur(dom: &mut WeakDom, parent: Ref) -> Ref {
    dom.new_instance("UIBlur", "UIBlur", Some(parent))
}

fn element(dom: &WeakDom) -> Element {
    let mut elements = resolve(&screens(dom), VIEWPORT);
    assert_eq!(elements.len(), 1);
    elements.remove(0)
}

// One test, since the beta is a process-wide switch.
#[test]
fn the_first_enabled_blur_draws_only_with_the_beta_on() {
    let (mut dom, gui) = screen_gui();
    let frame = frame(
        &mut dom,
        gui,
        udim2(0.0, 0, 0.0, 0),
        udim2(0.0, 200, 0.0, 100),
    );
    dom.set_property(frame, "BackgroundTransparency", Variant::Float32(1.0))
        .unwrap();
    let off = blur(&mut dom, frame);
    dom.set_property(off, "Enabled", Variant::Bool(false))
        .unwrap();
    let first = blur(&mut dom, frame);
    dom.set_property(first, "Strength", Variant::Enum(1))
        .unwrap();
    dom.set_property(first, "Transparency", Variant::Float32(0.25))
        .unwrap();
    dom.set_property(
        first,
        "Color",
        Variant::Color3(Color3Data {
            r: 1.0,
            g: 0.0,
            b: 0.0,
        }),
    )
    .unwrap();
    dom.new_instance("UIGradient", "UIGradient", Some(first));
    // A second enabled one is ignored, as Studio ignores it.
    blur(&mut dom, frame);

    set_ui_blur(false);
    assert_eq!(element(&dom).blur, None);

    set_ui_blur(true);
    let drawn = element(&dom).blur.expect("the beta draws it");
    set_ui_blur(false);
    assert_eq!(drawn.strength, 1);
    assert_eq!(drawn.color, [1.0, 0.0, 0.0]);
    assert!((drawn.alpha - 0.75).abs() < 1e-6);
    assert!(drawn.gradient.is_some(), "its own UIGradient ramps it");
}
