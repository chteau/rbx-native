//! `Lighting.Technology`, the lighting style, and `MaterialService`'s base
//! material overrides as a game's Script and LocalScript see them. Every
//! expected line is what the same probe printed in a real Studio 0.751
//! Play server and client.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Peer, Session};

const PROBE: &str = r#"
local L = game:GetService("Lighting")
local M = game:GetService("MaterialService")
local function t(f) print(pcall(f)) end
t(function() return L.Technology end)
t(function() L.Technology = Enum.Technology.Future end)
t(function() return typeof(L.LightingStyle) end)
t(function() L.LightingStyle = Enum.LightingStyle.Realistic end)
t(function() L.PrioritizeLightingQuality = true end)
t(function() return M.BrickName end)
t(function() M.BrickName = "X" end)
t(function() return M:GetBaseMaterialOverride(Enum.Material.Wood) end)
t(function() M:SetBaseMaterialOverride(Enum.Material.Brick, "Foo") return M:GetBaseMaterialOverride(Enum.Material.Brick) end)
"#;

fn place() -> WeakDom {
    let mut dom = conformance::bare_place();
    let find = |dom: &WeakDom, class: &str| {
        dom.root_refs()
            .iter()
            .copied()
            .find(|r| dom.get(*r).is_some_and(|i| i.class() == class))
    };
    let sss = find(&dom, "ServerScriptService")
        .unwrap_or_else(|| dom.new_instance("ServerScriptService", "ServerScriptService", None));
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(PROBE.into()));
    let starter_player = find(&dom, "StarterPlayer").expect("StarterPlayer");
    let starter = dom.get(starter_player).unwrap().children()[0];
    let local = dom.new_instance("LocalScript", "Client", Some(starter));
    let _ = dom.set_property(local, "Source", Variant::String(PROBE.into()));
    dom.take_changes();
    dom
}

#[test]
fn game_scripts_read_and_refuse_what_studio_does() {
    let mut session = Session::new(place()).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(1.0);
    let mut server = Vec::new();
    let mut client = Vec::new();
    for (peer, output) in session.take_output() {
        // Only the probe's `pcall` lines: the default Animate script also
        // warns when it can't fetch its animations offline.
        let lines = output
            .lines()
            .iter()
            .map(|l| l.to_string())
            .filter(|l| l.starts_with("true ") || l.starts_with("false "));
        match peer {
            Peer::Server => server.extend(lines),
            Peer::Client(_) => client.extend(lines),
        }
    }
    let refused = |key: &str| {
        format!(
            "false The current thread cannot write '{key}' (lacking capability PluginOrOpenCloud)"
        )
    };
    let expected = vec![
        "false The current thread cannot read 'Technology' (lacking capability RobloxScript)"
            .to_owned(),
        "false The current thread cannot write 'Technology' (lacking capability RobloxScript)"
            .to_owned(),
        "true EnumItem".to_owned(),
        refused("LightingStyle"),
        refused("PrioritizeLightingQuality"),
        "false BrickName is not a valid member of MaterialService \"MaterialService\"".to_owned(),
        "false BrickName is not a valid member of MaterialService \"MaterialService\"".to_owned(),
        "true Wood".to_owned(),
        "true Foo".to_owned(),
    ];
    assert_eq!(server, expected);
    assert_eq!(client, expected);
}
