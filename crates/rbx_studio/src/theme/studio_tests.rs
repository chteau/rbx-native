//! The two Roblox Studio themes: Studio's exact colours, Studio's measured
//! sizes, and the size and icon tokens they lean on staying invisible to
//! every theme that leaves them out.

use gpui_kit::component::ThemeMode;
use gpui_kit::{rgb, Rgba};

use super::pack::ThemePack;
use super::palette::{build, parse};
use super::{Palette, ROBLOX_STUDIO_DARK_ID, ROBLOX_STUDIO_LIGHT_ID};
use crate::accent::contrast;

fn palette_of(json: &str) -> Result<(Palette, Vec<String>), String> {
    build(Some(&parse(json)?), None)
}

/// Roblox Studio Light is Studio's own light palette: the 0-255 RGB the
/// documented `Settings().Studio.Theme:GetColor` API returned for Studio
/// 0.749 set to Light (MainBackground, MainText/DimmedText, Titlebar and
/// Border, Item[Selected], DialogMainButton and its Hover, the status texts,
/// ViewPortBackground, and the Script* syntax roles).
#[test]
fn roblox_studio_light_is_studios_exact_palette() {
    let pack = ThemePack::embedded(ROBLOX_STUDIO_LIGHT_ID).unwrap();
    assert_eq!(pack.palette.mode, ThemeMode::Light);
    assert!(pack.warnings.is_empty(), "{:?}", pack.warnings);
    assert!(super::is_reserved(ROBLOX_STUDIO_LIGHT_ID));

    let color = |name: &str| pack.palette.color(name);
    assert_eq!(color("black"), rgb(0xFFFFFF)); // MainBackground
    assert_eq!(color("dock"), rgb(0xFFFFFF));
    assert_eq!(color("chrome"), rgb(0xFFFFFF));
    assert_eq!(color("text"), rgb(0x000000)); // MainText
    assert_eq!(color("text_label"), rgb(0x000000));
    assert_eq!(color("tree_text"), rgb(0x000000));
    assert_eq!(color("text2"), rgb(0x6A6F81)); // DimmedText
    assert_eq!(color("border"), rgb(0xE6E7EA)); // Titlebar
    assert_eq!(color("border2"), rgb(0xBCBEC8)); // Border
    assert_eq!(color("selection"), rgb(0xD0DAFE)); // Item[Selected]
    assert_eq!(color("check_on"), rgb(0x335FFF)); // DialogMainButton
    assert_eq!(color("accent_hover"), rgb(0x528BFF)); // DialogMainButton[Hover]
    assert_eq!(color("warning"), rgb(0xF57630)); // WarningText
    assert_eq!(color("text_error"), rgb(0xDF281F)); // ErrorText
    assert_eq!(color("output_info"), rgb(0x0035F5)); // InfoText
    assert_eq!(color("viewport_background"), rgb(0xBCBEC8)); // ViewPortBackground
                                                             // Sampled from Studio's own chrome, which no GetColor role names.
    assert_eq!(color("menu_bar"), rgb(0xF7F7F8));
    assert_eq!(color("ribbon_tab_pill"), rgb(0xE7E7E9));

    let widgets = serde_json::to_value(&pack.widgets).unwrap();
    assert_eq!(widgets["colors"]["background"], "#FFFFFF");
    assert_eq!(widgets["colors"]["list.active.background"], "#D0DAFE");

    let highlight = pack.widgets.highlight.as_ref().expect("a highlight block");
    let near = |a: Rgba, hex: u32| {
        let b = rgb(hex);
        let step = |x: f32, y: f32| ((x - y) * 255.).abs() <= 1.;
        assert!(
            step(a.r, b.r) && step(a.g, b.g) && step(a.b, b.b),
            "{a:?} is not within one step of #{hex:06X}"
        );
    };
    near(
        Rgba::from(highlight.editor_background.expect("an editor background")),
        0xFFFFFF, // ScriptBackground
    );
    let syntax = serde_json::to_value(&highlight.syntax).unwrap();
    let ink = |name: &str| -> Rgba {
        let hsla: gpui_kit::Hsla = serde_json::from_value(syntax[name]["color"].clone()).unwrap();
        hsla.into()
    };
    near(ink("string"), 0x6E0785); // ScriptString
    near(ink("comment"), 0x015F35); // ScriptComment
    near(ink("keyword"), 0x001B7A); // ScriptKeyword
    near(ink("number"), 0x0C9B5A); // ScriptNumber
    near(ink("function"), 0x002DD6); // ScriptFunctionName
}

/// What real Studio 0.749 measures, in pixels at 100%: 24px ribbon icons in
/// 32px buttons on a 59px ribbon, the icon 9px under the ribbon's top and
/// the label's line 6px under the icon, 6px clear under the label, 80x24 tab plates 4px apart in a 36px
/// strip, an 18px menu bar, 22px panel title bars, 20px rows and fields,
/// 12px Explorer indents, 4px corners. Both Studio themes carry the same
/// numbers and the colour icons.
#[test]
fn both_studio_themes_carry_studios_measured_sizes() {
    let measured = [
        ("menu_bar_height", 18.),
        ("ribbon_tabs_height", 36.),
        ("ribbon_height", 59.),
        ("ribbon_pad_top", 5.),
        ("ribbon_pad_bottom", 1.),
        ("ribbon_tile_pad", 4.),
        ("ribbon_tile_gap", 6.),
        ("tile_width", 52.),
        ("ribbon_icon", 24.),
        ("separator_height", 50.),
        ("ribbon_tab_gap", 4.),
        ("ribbon_tab_width", 80.),
        ("ribbon_tab_height", 24.),
        ("ribbon_tab_weight", 400.),
        ("dock_tabs_height", 22.),
        ("input_height", 20.),
        ("tree_row_height", 20.),
        ("row_height", 20.),
        ("tree_indent", 12.),
        ("radius", 4.),
        ("radius_tile", 4.),
    ];
    for id in [ROBLOX_STUDIO_DARK_ID, ROBLOX_STUDIO_LIGHT_ID] {
        let pack = ThemePack::embedded(id).unwrap();
        for (name, value) in measured {
            assert_eq!(pack.palette.sizes[name], value, "{id}: {name}");
        }
        assert!(pack.palette.effects.colour_icons, "{id}");
    }
}

/// A theme written before these tokens existed loads without a warning and
/// keeps Default's ribbon, tabs and rows exactly, with outline icons.
#[test]
fn a_theme_without_the_new_tokens_keeps_default_s_look() {
    let (palette, warnings) = palette_of(r##"{"colors":{"dock":"#101010"}}"##).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(!palette.effects.colour_icons);
    let builtin = Palette::builtin();
    for name in [
        "ribbon_icon",
        "ribbon_tab_gap",
        "ribbon_tab_width",
        "ribbon_tab_height",
        "ribbon_tab_weight",
        "tree_indent",
    ] {
        assert_eq!(palette.sizes[name], builtin.sizes[name], "{name}");
    }
    assert_eq!(palette.sizes["ribbon_icon"], 20.);
    assert_eq!(palette.sizes["tree_indent"], 20.);
    assert_eq!(palette.sizes["ribbon_tab_weight"], 700.);
    // The selected ribbon tab: accent text, no plate.
    assert_eq!(
        palette.color("ribbon_tab_text_active"),
        builtin.color("check_on")
    );
    assert_eq!(palette.color("ribbon_tab_pill").a, 0.);
    assert_eq!(palette.color("tree_text"), builtin.color("text2"));
}

#[test]
fn the_icons_key_takes_colour_or_outline_only() {
    let icons = |json: &str| palette_of(json).map(|(palette, _)| palette.effects.colour_icons);
    assert_eq!(icons(r#"{"icons":"colour"}"#), Ok(true));
    assert_eq!(icons(r#"{"icons":"color"}"#), Ok(true));
    assert_eq!(icons(r#"{"icons":"outline"}"#), Ok(false));
    assert_eq!(icons("{}"), Ok(false));
    assert!(icons(r#"{"icons":"glossy"}"#).is_err());
}

/// The labels the Studio themes repaint still read: main text and the idle
/// ribbon tab on the window, the selected tab on its plate.
#[test]
fn the_studio_themes_labels_clear_aa() {
    for id in [ROBLOX_STUDIO_DARK_ID, ROBLOX_STUDIO_LIGHT_ID] {
        let pack = ThemePack::embedded(id).unwrap();
        let color = |name: &str| pack.palette.color(name);
        for (ink, ground) in [
            ("text", "dock"),
            ("text_label", "dock"),
            ("ribbon_tab_text", "black"),
            ("ribbon_tab_text_active", "ribbon_tab_pill"),
        ] {
            let ratio = contrast(color(ink), color(ground));
            assert!(ratio >= 4.5, "{id}: {ink} on {ground} is {ratio:.2}:1");
        }
    }
}

#[test]
fn a_theme_with_the_retired_cluster_sizes_loads_without_warnings() {
    let (_, warnings) =
        palette_of(r#"{"sizes":{"ribbon_cluster":38,"ribbon_cluster_icon":17}}"#).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
}
