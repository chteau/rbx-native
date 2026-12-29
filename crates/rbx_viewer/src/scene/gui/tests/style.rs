//! `StyleSheet`/`StyleRule`/`StyleLink`: which instances a rule reaches, which
//! rule wins where two of them collide, and what a `$Token` resolves to.

use super::*;
use crate::scene::gui::Element;

/// Pure red and pure blue: both channels survive the sRGB linearization
/// [`super::super::plan`] applies, so a test can assert on them exactly.
const RED: [f32; 3] = [1.0, 0.0, 0.0];
const BLUE: [f32; 3] = [0.0, 0.0, 1.0];

fn colour(rgb: [f32; 3]) -> Variant {
    Variant::Color3(Color3Data {
        r: rgb[0],
        g: rgb[1],
        b: rgb[2],
    })
}

/// The attribute blob `StyleRule.PropertiesSerialize` and
/// `Instance.AttributesSerialize` both hold, see `rbx_dom::attributes`, which
/// reads it back.
fn blob(entries: &[(&str, Variant)]) -> Variant {
    let mut bytes = (entries.len() as u32).to_le_bytes().to_vec();
    for (name, value) in entries {
        bytes.extend((name.len() as u32).to_le_bytes());
        bytes.extend(name.as_bytes());
        match value {
            Variant::Int32(value) => {
                bytes.push(0x04);
                bytes.extend(value.to_le_bytes());
            }
            Variant::Color3(value) => {
                bytes.push(0x0f);
                for channel in [value.r, value.g, value.b] {
                    bytes.extend(channel.to_le_bytes());
                }
            }
            Variant::UDim(value) => {
                bytes.push(0x09);
                bytes.extend(value.scale.to_le_bytes());
                bytes.extend(value.offset.to_le_bytes());
            }
            Variant::UDim2(value) => {
                bytes.push(0x0a);
                for axis in [value.x, value.y] {
                    bytes.extend(axis.scale.to_le_bytes());
                    bytes.extend(axis.offset.to_le_bytes());
                }
            }
            Variant::String(value) => {
                bytes.push(0x02);
                bytes.extend((value.len() as u32).to_le_bytes());
                bytes.extend(value.as_bytes());
            }
            other => panic!("the test encoder has no case for {other:?}"),
        }
    }
    Variant::Unknown {
        type_id: 0x01,
        raw: bytes.into(),
    }
}

/// A `StyleSheet` of its own, outside any GUI tree, as Roblox's own examples
/// put one in `ReplicatedStorage`.
fn sheet(dom: &mut WeakDom) -> Ref {
    dom.new_instance("StyleSheet", "Sheet", None)
}

fn rule(dom: &mut WeakDom, parent: Ref, selector: &str, properties: &[(&str, Variant)]) -> Ref {
    let referent = dom.new_instance("StyleRule", selector, Some(parent));
    dom.set_property(referent, "Selector", Variant::String(selector.into()))
        .unwrap();
    dom.set_property(referent, "PropertiesSerialize", blob(properties))
        .unwrap();
    referent
}

fn link(dom: &mut WeakDom, root: Ref, to: Ref) {
    let referent = dom.new_instance("StyleLink", "StyleLink", Some(root));
    dom.set_property(referent, "StyleSheet", Variant::Ref(to))
        .unwrap();
}

fn derive(dom: &mut WeakDom, sheet: Ref, from: Ref, priority: i32) {
    let referent = dom.new_instance("StyleDerive", "StyleDerive", Some(sheet));
    dom.set_property(referent, "StyleSheet", Variant::Ref(from))
        .unwrap();
    dom.set_property(referent, "Priority", Variant::Int32(priority))
        .unwrap();
}

fn attributes(dom: &mut WeakDom, referent: Ref, entries: &[(&str, Variant)]) {
    dom.set_property(referent, "AttributesSerialize", blob(entries))
        .unwrap();
}

fn tag(dom: &mut WeakDom, referent: Ref, tags: &str) {
    dom.set_property(referent, "Tags", Variant::String(tags.into()))
        .unwrap();
}

/// A `Frame`'s own `BackgroundColor3` where nothing restyles it: the class
/// default, linear.
fn unstyled() -> [f32; 3] {
    [163.0, 162.0, 165.0].map(|channel: f32| crate::scene::srgb_to_linear(channel / 255.0))
}

/// One `Frame` under a styled `ScreenGui`, and the sheet that styles it.
fn one_frame(selector: &str, properties: &[(&str, Variant)]) -> Vec<Element> {
    let (mut dom, gui) = screen_gui();
    let zero = udim2(0.0, 0, 0.0, 0);
    frame(&mut dom, gui, zero.clone(), zero);
    let sheet = sheet(&mut dom);
    rule(&mut dom, sheet, selector, properties);
    link(&mut dom, gui, sheet);

    resolve(&screens(&dom), VIEWPORT)
}

#[test]
fn a_class_selector_restyles_the_instances_of_that_class() {
    let styled = one_frame("Frame", &[("BackgroundColor3", colour(RED))]);
    assert_eq!(styled[0].background, RED);

    // The docs do not say a class selector reaches subclasses, so it does not.
    let missed = one_frame("GuiObject", &[("BackgroundColor3", colour(RED))]);
    assert_eq!(missed[0].background, unstyled());
}

#[test]
fn a_rule_sets_a_property_the_instance_carries_itself() {
    // The instance's own `Size` is zero; the rule's is what gets drawn.
    let styled = one_frame("Frame", &[("Size", udim2(0.0, 120, 0.0, 40))]);

    assert_eq!(styled[0].rect.size(), [120.0, 40.0]);
}

#[test]
fn a_rule_reaches_a_ui_component_like_any_other_instance() {
    let (mut dom, gui) = screen_gui();
    let parent = frame(
        &mut dom,
        gui,
        udim2(0.0, 0, 0.0, 0),
        udim2(0.0, 100, 0.0, 100),
    );
    dom.new_instance("UIPadding", "UIPadding", Some(parent));
    let zero = udim2(0.0, 0, 0.0, 0);
    frame(&mut dom, parent, zero, udim2(1.0, 0, 1.0, 0));
    let sheet = sheet(&mut dom);
    rule(
        &mut dom,
        sheet,
        "UIPadding",
        &[(
            "PaddingLeft",
            Variant::UDim(UDim {
                scale: 0.0,
                offset: 10,
            }),
        )],
    );
    link(&mut dom, gui, sheet);

    let child = resolve(&screens(&dom), VIEWPORT)[1].rect;
    assert_eq!((child.x, child.width), (10.0, 90.0));
}

#[test]
fn a_state_selector_never_matches_in_a_still_frame() {
    let styled = one_frame("Frame:Hover", &[("BackgroundColor3", colour(RED))]);

    assert_eq!(styled[0].background, unstyled());
}

#[test]
fn a_tag_selector_reaches_only_the_tagged_instance() {
    let (mut dom, gui) = screen_gui();
    let zero = udim2(0.0, 0, 0.0, 0);
    let tagged = frame(&mut dom, gui, zero.clone(), zero.clone());
    frame(&mut dom, gui, zero.clone(), zero);
    tag(&mut dom, tagged, "Card\0");
    let sheet = sheet(&mut dom);
    rule(
        &mut dom,
        sheet,
        ".Card",
        &[("BackgroundColor3", colour(RED))],
    );
    link(&mut dom, gui, sheet);

    let styled = resolve(&screens(&dom), VIEWPORT);

    assert_eq!(styled[0].background, RED);
    assert_eq!(styled[1].background, unstyled());
}

#[test]
fn a_child_combinator_stops_where_a_descendant_one_carries_on() {
    // ScreenGui > outer > inner, with the rule aimed at the ScreenGui's tree.
    let build = |selector: &str| {
        let (mut dom, gui) = screen_gui();
        let zero = udim2(0.0, 0, 0.0, 0);
        let outer = frame(&mut dom, gui, zero.clone(), udim2(1.0, 0, 1.0, 0));
        frame(&mut dom, outer, zero.clone(), zero);
        let sheet = sheet(&mut dom);
        rule(
            &mut dom,
            sheet,
            selector,
            &[("BackgroundColor3", colour(RED))],
        );
        link(&mut dom, gui, sheet);
        resolve(&screens(&dom), VIEWPORT)
    };

    // A parent paints before its child, so the inner frame is the second.
    assert_eq!(build("ScreenGui > Frame")[1].background, unstyled());
    assert_eq!(build("ScreenGui >> Frame")[1].background, RED);
}

#[test]
fn a_selector_list_styles_every_selector_in_it() {
    let (mut dom, gui) = screen_gui();
    let zero = udim2(0.0, 0, 0.0, 0);
    frame(&mut dom, gui, zero.clone(), zero.clone());
    let button = dom.new_instance("TextButton", "TextButton", Some(gui));
    dom.set_property(button, "Size", zero.clone()).unwrap();
    dom.set_property(button, "Position", zero).unwrap();
    let sheet = sheet(&mut dom);
    rule(
        &mut dom,
        sheet,
        "Frame, TextButton",
        &[("BackgroundColor3", colour(RED))],
    );
    link(&mut dom, gui, sheet);

    let styled = resolve(&screens(&dom), VIEWPORT);

    assert_eq!(styled[0].background, RED);
    assert_eq!(styled[1].background, RED);
}

#[test]
fn priority_settles_a_conflict_and_document_order_settles_a_tie() {
    let (mut dom, gui) = screen_gui();
    let zero = udim2(0.0, 0, 0.0, 0);
    frame(&mut dom, gui, zero.clone(), zero);
    let sheet = sheet(&mut dom);
    // Written first but higher priority, so it beats the later rule.
    let strong = rule(
        &mut dom,
        sheet,
        "Frame",
        &[("BackgroundColor3", colour(RED))],
    );
    dom.set_property(strong, "Priority", Variant::Int32(10))
        .unwrap();
    rule(
        &mut dom,
        sheet,
        "Frame",
        &[("BackgroundColor3", colour(BLUE))],
    );
    link(&mut dom, gui, sheet);

    assert_eq!(resolve(&screens(&dom), VIEWPORT)[0].background, RED);

    // Levelled, the later of the two wins instead.
    dom.set_property(strong, "Priority", Variant::Int32(0))
        .unwrap();

    assert_eq!(resolve(&screens(&dom), VIEWPORT)[0].background, BLUE);
}

#[test]
fn a_sheet_overrides_the_sheet_it_derives_from() {
    let (mut dom, gui) = screen_gui();
    let zero = udim2(0.0, 0, 0.0, 0);
    frame(&mut dom, gui, zero.clone(), zero);
    let base = sheet(&mut dom);
    rule(
        &mut dom,
        base,
        "Frame",
        &[("BackgroundColor3", colour(BLUE))],
    );
    let design = sheet(&mut dom);
    derive(&mut dom, design, base, 0);
    rule(
        &mut dom,
        design,
        "Frame",
        &[("BackgroundColor3", colour(RED))],
    );
    link(&mut dom, gui, design);

    assert_eq!(resolve(&screens(&dom), VIEWPORT)[0].background, RED);
}

#[test]
fn a_token_resolves_along_the_derive_chain() {
    let (mut dom, gui) = screen_gui();
    let zero = udim2(0.0, 0, 0.0, 0);
    frame(&mut dom, gui, zero.clone(), zero);

    let tokens = sheet(&mut dom);
    attributes(&mut dom, tokens, &[("Magenta", colour(RED))]);
    let theme = sheet(&mut dom);
    derive(&mut dom, theme, tokens, 0);
    // A token standing for another token, as the theme sheets in the docs do.
    attributes(
        &mut dom,
        theme,
        &[("FrameColor", Variant::String("$Magenta".into()))],
    );
    let design = sheet(&mut dom);
    derive(&mut dom, design, theme, 0);
    rule(
        &mut dom,
        design,
        "Frame",
        &[("BackgroundColor3", Variant::String("$FrameColor".into()))],
    );
    link(&mut dom, gui, design);

    assert_eq!(resolve(&screens(&dom), VIEWPORT)[0].background, RED);
}

#[test]
fn a_token_that_stands_for_nothing_leaves_the_property_alone() {
    let styled = one_frame(
        "Frame",
        &[("BackgroundColor3", Variant::String("$Missing".into()))],
    );

    assert_eq!(styled[0].background, unstyled());
}

#[test]
fn a_nested_rule_merges_its_selector_into_its_parents() {
    let (mut dom, gui) = screen_gui();
    let zero = udim2(0.0, 0, 0.0, 0);
    let menu = frame(&mut dom, gui, zero.clone(), udim2(1.0, 0, 1.0, 0));
    dom.set_name(menu, "Menu").unwrap();
    frame(&mut dom, menu, zero.clone(), zero);
    let sheet = sheet(&mut dom);
    let outer = rule(&mut dom, sheet, "#Menu", &[]);
    rule(
        &mut dom,
        outer,
        "> Frame",
        &[("BackgroundColor3", colour(RED))],
    );
    link(&mut dom, gui, sheet);

    let styled = resolve(&screens(&dom), VIEWPORT);

    assert_eq!(styled[0].background, unstyled());
    assert_eq!(styled[1].background, RED);
}

#[test]
fn a_sheet_reaches_no_further_than_the_tree_its_link_sits_in() {
    let (mut dom, styled_gui) = screen_gui();
    let zero = udim2(0.0, 0, 0.0, 0);
    frame(&mut dom, styled_gui, zero.clone(), zero.clone());
    let other_gui = dom.new_instance("ScreenGui", "Other", None);
    frame(&mut dom, other_gui, zero.clone(), zero);
    let sheet = sheet(&mut dom);
    rule(
        &mut dom,
        sheet,
        "Frame",
        &[("BackgroundColor3", colour(RED))],
    );
    link(&mut dom, styled_gui, sheet);

    let styled = resolve(&screens(&dom), VIEWPORT);

    assert_eq!(styled[0].background, RED);
    assert_eq!(styled[1].background, unstyled());
}

#[test]
fn a_place_with_no_style_link_is_untouched() {
    let (mut dom, gui) = screen_gui();
    let zero = udim2(0.0, 0, 0.0, 0);
    frame(&mut dom, gui, zero.clone(), zero);
    let sheet = sheet(&mut dom);
    rule(
        &mut dom,
        sheet,
        "Frame",
        &[("BackgroundColor3", colour(RED))],
    );

    assert_eq!(resolve(&screens(&dom), VIEWPORT)[0].background, unstyled());
}

// One tree planned on its own, what an editor's drag re-plans every step,
// has to come out exactly as the whole place's plan has it, links above it
// and inside it applied in the same order: here `StarterGui`'s own link,
// listed after the screen, overrides the screen's.
#[test]
fn one_tree_planned_alone_matches_the_whole_places_plan() {
    let mut dom = WeakDom::new();
    let starter = dom.new_instance("StarterGui", "StarterGui", None);
    let target = dom.new_instance("ScreenGui", "Target", Some(starter));
    dom.set_property(target, "ScreenInsets", Variant::Enum(0))
        .unwrap();
    let card = frame(
        &mut dom,
        target,
        udim2(0.0, 10, 0.0, 10),
        udim2(0.0, 50, 0.0, 50),
    );
    dom.set_name(card, "Card").unwrap();
    frame(
        &mut dom,
        target,
        udim2(0.0, 80, 0.0, 10),
        udim2(0.0, 50, 0.0, 50),
    );
    let inner = sheet(&mut dom);
    rule(
        &mut dom,
        inner,
        "#Card",
        &[("BackgroundColor3", colour(BLUE))],
    );
    link(&mut dom, target, inner);
    let other = dom.new_instance("ScreenGui", "Other", Some(starter));
    frame(
        &mut dom,
        other,
        udim2(0.0, 0, 0.0, 0),
        udim2(0.0, 20, 0.0, 20),
    );
    let outer = sheet(&mut dom);
    rule(
        &mut dom,
        outer,
        "Frame",
        &[("BackgroundColor3", colour(RED))],
    );
    link(&mut dom, starter, outer);

    let database = ReflectionDatabase::embedded();
    let alone = crate::scene::gui::plan_root(
        &dom,
        &database,
        &mut Catalog::new(&dom, &database),
        target,
        true,
        Default::default(),
    )
    .expect("a ScreenGui is a tree");
    let whole = screens(&dom);
    let listed = whole
        .iter()
        .find(|screen| screen.referent == target)
        .unwrap();

    let alone = resolve(std::slice::from_ref(&alone), VIEWPORT);
    assert_eq!(alone, resolve(std::slice::from_ref(listed), VIEWPORT));
    assert_eq!(alone[0].background, RED, "the later link wins");

    // A `StarterGui` hiding its contents lists no tree at all.
    dom.set_property(starter, "ShowDevelopmentGui", Variant::Bool(false))
        .unwrap();
    assert!(crate::scene::gui::plan_root(
        &dom,
        &database,
        &mut Catalog::new(&dom, &database),
        target,
        true,
        Default::default()
    )
    .is_none());
}

/// What the defaults were filled into is kept from one plan to the next, and
/// only for as long as the instance stays what it was.
#[test]
fn an_element_that_changed_is_not_read_from_before() {
    let (mut dom, gui) = screen_gui();
    let zero = udim2(0.0, 0, 0.0, 0);
    let element = frame(&mut dom, gui, zero.clone(), zero);
    let database = ReflectionDatabase::embedded();
    let background = |dom: &WeakDom| {
        let mut materials = Catalog::new(dom, &database);
        let screen = crate::scene::gui::plan_root(
            dom,
            &database,
            &mut materials,
            gui,
            false,
            Default::default(),
        );
        resolve(&[screen.unwrap()], VIEWPORT)[0].background
    };
    assert_eq!(background(&dom), unstyled());
    dom.set_property(element, "BackgroundColor3", colour(RED))
        .unwrap();
    assert_eq!(background(&dom), RED);
    dom.set_property(element, "BackgroundColor3", colour(BLUE))
        .unwrap();
    assert_eq!(background(&dom), BLUE);
}
