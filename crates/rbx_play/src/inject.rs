//! Adds the probe to a copy of the place before it is published. Works on
//! the in-memory DOM only; the user's file is never touched.

use std::collections::BTreeMap;

use rbx_dom::{Ref, Variant, WeakDom};

/// Server probe source (`Script` in ServerScriptService).
pub const PROBE_SERVER: &str = include_str!("probe/server.luau");
/// Client mirror source (`LocalScript` in StarterPlayer.StarterPlayerScripts).
pub const PROBE_CLIENT: &str = include_str!("probe/client.luau");

/// The value codec both sides `require` (ModuleScript in ReplicatedStorage).
pub const PROBE_CODEC: &str = include_str!("probe/codec.luau");
/// The live-tree module both sides `require` (ModuleScript in ReplicatedStorage).
pub const PROBE_LIVE: &str = include_str!("probe/live.luau");
/// The debugger module both sides `require` (ModuleScript in ReplicatedStorage).
pub const PROBE_DEBUG: &str = include_str!("probe/debug.luau");
/// The purchase-mocking module both sides `require` (ModuleScript in ReplicatedStorage).
pub const PROBE_MARKET: &str = include_str!("probe/market.luau");
/// The purchase prompt UI the market module drives (ModuleScript in ReplicatedStorage).
pub const PROBE_MARKET_UI: &str = include_str!("probe/market_ui.luau");
/// `__rbxnative_print`: game scripts' structured `print` (see `crate::print`).
pub const PROBE_PRINT: &str = include_str!("probe/print.luau");
/// Stand-in touch controls for a simulated touch device (ModuleScript in
/// ReplicatedStorage, started by the client mirror).
pub const PROBE_TOUCH: &str = include_str!("probe/touch.luau");
pub const TOUCH_NAME: &str = "__rbxnative_touch";
/// `__rbxnative_touch_input`: game scripts' UserInputService on a simulated
/// touch device (see `crate::touch`).
pub const PROBE_TOUCH_INPUT: &str = include_str!("probe/touch_input.luau");
/// The touch part that carries the simulated device (`ProbeConfig::device`).
pub const TOUCH_PROXY_NAME: &str = "__rbxnative_touch_proxy";
/// The modules `touch_input` requires, by name (ModuleScripts in ReplicatedStorage).
pub const TOUCH_PARTS: [(&str, &str); 3] = [
    (
        "__rbxnative_touch_gesture",
        include_str!("probe/touch_gesture.luau"),
    ),
    (TOUCH_PROXY_NAME, include_str!("probe/touch_proxy.luau")),
    (
        "__rbxnative_touch_fingers",
        include_str!("probe/touch_fingers.luau"),
    ),
];
/// `__rbxnative_record`: playtest sampling and `shared.rbxnative` (see `crate::record`).
pub const PROBE_RECORD: &str = include_str!("probe/record.luau");
/// `__rbxnative_input`: the client's half of the MCP input tools.
pub const PROBE_INPUT: &str = include_str!("probe/input.luau");
pub const INPUT_NAME: &str = "__rbxnative_input";
/// `__rbxnative_stats`: the server probe's once-a-second playtest stats.
pub const PROBE_STATS: &str = include_str!("probe/stats.luau");
pub const STATS_NAME: &str = "__rbxnative_stats";
/// `__rbxnative_panel`: the in-game dev panel (macOS Play, see the module).
pub const PROBE_PANEL: &str = include_str!("probe/panel.luau");
pub const PANEL_NAME: &str = "__rbxnative_panel";
pub const DEBUG_NAME: &str = "__rbxnative_debug";
pub const CODEC_NAME: &str = "__rbxnative_codec";
pub const LIVE_NAME: &str = "__rbxnative_live";

/// Names of everything `inject` adds, so a re-inject can find and replace them.
pub const PROBE_NAME: &str = "__rbxnative_probe";
pub const MIRROR_NAME: &str = "__rbxnative_mirror";
pub const REMOTE_NAME: &str = "__rbxnative_remote";

/// The biggest body Open Cloud's place publishing takes: 150 MiB. Measured
/// on 2026-10-30: 157,286,400 bytes publish, one byte more is cut off
/// mid-upload, 200 MiB gets a 413. The OpenAPI spec's
/// `x-roblox-size-limit` still says 10 MiB and the publishing guide says
/// 100 MB (Studio's own save limit); neither is what the API enforces.
pub const MAX_PUBLISH_BYTES: usize = 150 * 1024 * 1024;

/// What the probe needs to call home; stored as attributes on the probe Script.
#[derive(Debug, Clone, Default)]
pub struct ProbeConfig {
    /// Public tunnel URL, no trailing slash. Attribute `BASE`.
    pub base_url: String,
    /// Attribute `TOKEN`.
    pub token: String,
    /// Attribute `SESSION`; also sent as `launchData`.
    pub session: String,
    /// The simulated device's input, `"touch"` or `"console"`, empty for
    /// none. Attribute `DEVICE` on `__rbxnative_touch_proxy`, so the client
    /// simulates it whatever the Roblox client itself was started as.
    pub device: String,
    /// The editor's theme colours as JSON for the in-game dev panel, which
    /// is off when `None`. Attribute `THEME` on `PANEL_NAME`.
    pub panel_theme: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Injected {
    pub probe: Ref,
    pub mirror: Ref,
    pub remote: Ref,
    pub codec: Ref,
    pub live: Ref,
    pub debug: Ref,
    pub market: Ref,
    pub market_ui: Ref,
    pub print: Ref,
    pub touch: Ref,
    pub touch_input: Ref,
    /// One per [`TOUCH_PARTS`] entry, in order.
    pub touch_parts: Vec<Ref>,
    pub record: Ref,
    pub input: Ref,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InjectError {
    /// The DOM holds no instances at all, so it is not a place.
    NoDataModel,
}

/// - Services are the children of a `DataModel` root when there is one, and
///   otherwise the roots themselves (how a `.rbxl` loads: its top-level
///   instances are the services). Finds or creates (by class) the services
///   `HttpService`, `ServerScriptService`, `ReplicatedStorage`, `StarterPlayer`
///   and `StarterPlayer > StarterPlayerScripts`.
/// - Sets `HttpService.HttpEnabled` and `ServerScriptService.LoadStringEnabled`
///   to `Variant::Bool(true)`.
/// - Removes any earlier instances named `PROBE_NAME`/`MIRROR_NAME`/`REMOTE_NAME`
///   in those parents, then adds: `Script` `PROBE_NAME` (Source = `PROBE_SERVER`,
///   attributes BASE/TOKEN/SESSION as strings), `RemoteEvent` `REMOTE_NAME` in
///   ReplicatedStorage, `LocalScript` `MIRROR_NAME` (Source = `PROBE_CLIENT`).
/// - Replaces the ReplicatedStorage `ModuleScript`s `MARKET_NAME`
///   (Source = `PROBE_MARKET`), `MARKET_UI_NAME` (Source = `PROBE_MARKET_UI`)
///   `TOUCH_NAME` (Source = `PROBE_TOUCH`) and `touch::TOUCH_INPUT_NAME`
///   (Source = `PROBE_TOUCH_INPUT`), plus the `TOUCH_PARTS` it requires.
pub fn inject(dom: &mut WeakDom, config: &ProbeConfig) -> Result<Injected, InjectError> {
    if dom.root_refs().is_empty() {
        return Err(InjectError::NoDataModel);
    }
    let root = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "DataModel"));

    let http = find_or_create(dom, root, "HttpService");
    let sss = find_or_create(dom, root, "ServerScriptService");
    let rs = find_or_create(dom, root, "ReplicatedStorage");
    let starter = find_or_create(dom, root, "StarterPlayer");
    let scripts = find_or_create(dom, Some(starter), "StarterPlayerScripts");

    set_prop(dom, http, "HttpEnabled", Variant::Bool(true));
    set_prop(dom, sss, "LoadStringEnabled", Variant::Bool(true));

    remove_named(dom, sss, PROBE_NAME);
    remove_named(dom, scripts, MIRROR_NAME);
    remove_named(dom, rs, REMOTE_NAME);
    remove_named(dom, rs, CODEC_NAME);
    remove_named(dom, rs, LIVE_NAME);
    remove_named(dom, rs, DEBUG_NAME);
    remove_named(dom, rs, crate::market::MARKET_NAME);
    remove_named(dom, rs, crate::market::MARKET_UI_NAME);
    remove_named(dom, rs, crate::print::PRINT_NAME);
    remove_named(dom, rs, TOUCH_NAME);
    remove_named(dom, rs, crate::touch::TOUCH_INPUT_NAME);
    for (name, _) in TOUCH_PARTS {
        remove_named(dom, rs, name);
    }
    remove_named(dom, rs, crate::record::RECORD_NAME);
    remove_named(dom, rs, crate::exec::SERIALIZE_NAME);
    remove_named(dom, rs, crate::exec::FIU_NAME);
    remove_named(dom, rs, crate::exec::EXEC_NAME);
    remove_named(dom, rs, STATS_NAME);
    remove_named(dom, rs, PANEL_NAME);

    for (name, source) in [
        (
            crate::exec::SERIALIZE_NAME,
            crate::exec::PROBE_SERIALIZE.to_owned(),
        ),
        (crate::exec::FIU_NAME, crate::exec::PROBE_FIU.to_owned()),
        (crate::exec::EXEC_NAME, crate::exec::exec_module_source()),
        (STATS_NAME, PROBE_STATS.to_owned()),
    ] {
        let module = dom.new_instance("ModuleScript", name, Some(rs));
        set_prop(dom, module, "Source", Variant::String(source));
    }
    remove_named(dom, rs, INPUT_NAME);

    let panel = dom.new_instance("ModuleScript", PANEL_NAME, Some(rs));
    set_prop(
        dom,
        panel,
        "Source",
        Variant::String(PROBE_PANEL.to_owned()),
    );
    if let Some(theme) = &config.panel_theme {
        let attrs = BTreeMap::from([("THEME".to_owned(), Variant::String(theme.clone()))]);
        set_attributes(dom, panel, &attrs);
    }

    let record = dom.new_instance("ModuleScript", crate::record::RECORD_NAME, Some(rs));
    set_prop(
        dom,
        record,
        "Source",
        Variant::String(PROBE_RECORD.to_owned()),
    );
    let market = dom.new_instance("ModuleScript", crate::market::MARKET_NAME, Some(rs));
    set_prop(
        dom,
        market,
        "Source",
        Variant::String(PROBE_MARKET.to_owned()),
    );
    let market_ui = dom.new_instance("ModuleScript", crate::market::MARKET_UI_NAME, Some(rs));
    set_prop(
        dom,
        market_ui,
        "Source",
        Variant::String(PROBE_MARKET_UI.to_owned()),
    );

    let print = dom.new_instance("ModuleScript", crate::print::PRINT_NAME, Some(rs));
    set_prop(
        dom,
        print,
        "Source",
        Variant::String(PROBE_PRINT.to_owned()),
    );

    let touch = dom.new_instance("ModuleScript", TOUCH_NAME, Some(rs));
    set_prop(
        dom,
        touch,
        "Source",
        Variant::String(PROBE_TOUCH.to_owned()),
    );
    let touch_input = dom.new_instance("ModuleScript", crate::touch::TOUCH_INPUT_NAME, Some(rs));
    set_prop(
        dom,
        touch_input,
        "Source",
        Variant::String(PROBE_TOUCH_INPUT.to_owned()),
    );
    let touch_parts = TOUCH_PARTS
        .iter()
        .map(|(name, source)| {
            let part = dom.new_instance("ModuleScript", name, Some(rs));
            set_prop(dom, part, "Source", Variant::String((*source).to_owned()));
            if *name == TOUCH_PROXY_NAME && !config.device.is_empty() {
                let attrs =
                    BTreeMap::from([("DEVICE".to_owned(), Variant::String(config.device.clone()))]);
                set_attributes(dom, part, &attrs);
            }
            part
        })
        .collect();

    let input = dom.new_instance("ModuleScript", INPUT_NAME, Some(rs));
    set_prop(
        dom,
        input,
        "Source",
        Variant::String(PROBE_INPUT.to_owned()),
    );

    let codec = dom.new_instance("ModuleScript", CODEC_NAME, Some(rs));
    set_prop(
        dom,
        codec,
        "Source",
        Variant::String(PROBE_CODEC.to_owned()),
    );
    let live = dom.new_instance("ModuleScript", LIVE_NAME, Some(rs));
    set_prop(dom, live, "Source", Variant::String(PROBE_LIVE.to_owned()));
    let debug = dom.new_instance("ModuleScript", DEBUG_NAME, Some(rs));
    set_prop(
        dom,
        debug,
        "Source",
        Variant::String(PROBE_DEBUG.to_owned()),
    );

    let probe = dom.new_instance("Script", PROBE_NAME, Some(sss));
    set_prop(
        dom,
        probe,
        "Source",
        Variant::String(PROBE_SERVER.to_owned()),
    );
    let mut attrs = BTreeMap::new();
    attrs.insert("BASE".to_owned(), Variant::String(config.base_url.clone()));
    attrs.insert("TOKEN".to_owned(), Variant::String(config.token.clone()));
    attrs.insert(
        "SESSION".to_owned(),
        Variant::String(config.session.clone()),
    );
    set_attributes(dom, probe, &attrs);

    let remote = dom.new_instance("RemoteEvent", REMOTE_NAME, Some(rs));
    let mirror = dom.new_instance("LocalScript", MIRROR_NAME, Some(scripts));
    set_prop(
        dom,
        mirror,
        "Source",
        Variant::String(PROBE_CLIENT.to_owned()),
    );

    Ok(Injected {
        probe,
        mirror,
        remote,
        codec,
        live,
        debug,
        market,
        market_ui,
        print,
        touch,
        touch_input,
        touch_parts,
        record,
        input,
    })
}

/// `parent: None` means the DOM's roots.
fn find_or_create(dom: &mut WeakDom, parent: Option<Ref>, class: &str) -> Ref {
    let siblings = match parent {
        Some(p) => dom.get(p).map(|i| i.children()).unwrap_or_default(),
        None => dom.root_refs(),
    };
    let found = siblings
        .iter()
        .copied()
        .find(|c| dom.get(*c).is_some_and(|i| i.class() == class));
    found.unwrap_or_else(|| dom.new_instance(class, class, parent))
}

fn set_prop(dom: &mut WeakDom, r: Ref, name: &str, value: Variant) {
    // The ref was just found or created, so the property set cannot fail.
    let _ = dom.set_property(r, name, value);
}

fn remove_named(dom: &mut WeakDom, parent: Ref, name: &str) {
    let stale: Vec<Ref> = dom
        .get(parent)
        .map(|p| {
            p.children()
                .iter()
                .copied()
                .filter(|c| dom.get(*c).is_some_and(|i| i.name() == name))
                .collect()
        })
        .unwrap_or_default();
    for r in stale {
        dom.remove(r);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preflight {
    /// Serialized place is over `MAX_PUBLISH_BYTES`; publishing will fail.
    TooLarge { bytes: usize },
    /// Instances of a class the publish API stores incompletely
    /// (`UnionOperation`, `NegateOperation`, `IntersectOperation`,
    /// `SurfaceAppearance`), with how many there are.
    Incomplete { class: String, count: usize },
}

/// Checks to run before publishing; empty means fine. `serialized_len` is
/// the byte length of the `.rbxl` that will be uploaded. Sorted: `TooLarge`
/// first, then `Incomplete` by class name.
pub fn preflight(dom: &WeakDom, serialized_len: usize) -> Vec<Preflight> {
    let mut out = Vec::new();
    if serialized_len > MAX_PUBLISH_BYTES {
        out.push(Preflight::TooLarge {
            bytes: serialized_len,
        });
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut stack: Vec<Ref> = dom.root_refs().to_vec();
    while let Some(r) = stack.pop() {
        let Some(inst) = dom.get(r) else { continue };
        if INCOMPLETE_CLASSES.contains(&inst.class()) {
            *counts.entry(inst.class().to_owned()).or_insert(0) += 1;
        }
        stack.extend_from_slice(inst.children());
    }
    out.extend(
        counts
            .into_iter()
            .map(|(class, count)| Preflight::Incomplete { class, count }),
    );
    out
}

const INCOMPLETE_CLASSES: [&str; 4] = [
    "UnionOperation",
    "NegateOperation",
    "IntersectOperation",
    "SurfaceAppearance",
];

fn set_attributes(dom: &mut WeakDom, instance: Ref, attrs: &BTreeMap<String, Variant>) {
    if let Some(raw) = rbx_dom::attributes::encode(attrs, |_| None) {
        set_prop(
            dom,
            instance,
            "AttributesSerialize",
            Variant::Unknown {
                type_id: 0x01,
                raw: raw.into(),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_exec_modules_with_source() {
        let mut dom = WeakDom::new();
        dom.new_instance("DataModel", "Game", None);
        let config = ProbeConfig {
            base_url: "https://example.test".to_owned(),
            token: "t".to_owned(),
            session: "s".to_owned(),
            ..Default::default()
        };
        inject(&mut dom, &config).unwrap();
        let mut stack: Vec<Ref> = dom.root_refs().to_vec();
        let mut found = Vec::new();
        while let Some(r) = stack.pop() {
            let Some(inst) = dom.get(r) else { continue };
            if [
                crate::exec::SERIALIZE_NAME,
                crate::exec::FIU_NAME,
                crate::exec::EXEC_NAME,
                STATS_NAME,
            ]
            .contains(&inst.name())
            {
                found.push(matches!(
                    inst.properties().get("Source"),
                    Some(Variant::String(s)) if !s.is_empty()
                ));
            }
            stack.extend_from_slice(inst.children());
        }
        assert_eq!(found, vec![true; 4]);
    }
}
