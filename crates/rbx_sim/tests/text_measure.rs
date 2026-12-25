//! `TextService` hands the measurer the whole font it was asked about: a
//! bold title measured in the regular face came out narrower than drawn.

use std::sync::Arc;

use rbx_sim::{conformance, Session};

#[test]
fn the_weight_and_slant_are_measured_too() {
    rbx_lua::server::set_text_measure(Arc::new(|_, _, (family, weight, italic), _| {
        let gotham = family.ends_with("GothamSSm.json") || family.ends_with("Montserrat.json");
        [
            f32::from(weight) + f32::from(u8::from(italic)),
            f32::from(u8::from(gotham)),
        ]
    }));
    let mut dom = conformance::bare_place();
    let class = |r: &rbx_dom::Ref| {
        dom.get(*r)
            .is_some_and(|i| i.class() == "ServerScriptService")
    };
    let scripts = dom.root_refs().iter().copied().find(class);
    let script = dom.new_instance("Script", "Probe", scripts);
    let source = r#"
local TS = game:GetService("TextService")
local box = Vector2.new(1000, 1000)
print(TS:GetTextSize("a", 20, Enum.Font.Gotham, box))
print(TS:GetTextSize("a", 20, Enum.Font.GothamBold, box))
print(TS:GetTextSize("a", 20, Enum.Font.SourceSansItalic, box))
local params = Instance.new("GetTextBoundsParams")
params.Text, params.Size = "a", 20
params.Font = Font.new("rbxasset://fonts/families/Montserrat.json", Enum.FontWeight.Heavy, Enum.FontStyle.Italic)
print(TS:GetTextBoundsAsync(params))
"#;
    let _ = dom.set_property(script, "Source", rbx_dom::Variant::String(source.into()));
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.run_for(0.2);
    let said = session.server.take_output();
    assert_eq!(said.lines(), ["400, 1", "700, 1", "401, 0", "901, 1"]);
}
