//! Shared by the behaviour-study test files: a bare place running probe
//! scripts, and what they printed.
#![allow(dead_code)]

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{conformance, Session};

/// A bare place running `server` as a Script in ServerScriptService.
pub fn place(server: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let sss = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "ServerScriptService")
        })
        .expect("ServerScriptService");
    let script = dom.new_instance("Script", "Server", Some(sss));
    let _ = dom.set_property(script, "Source", Variant::String(server.into()));
    dom.take_changes();
    dom
}

/// `place` with `local` as a LocalScript in StarterPlayerScripts too.
pub fn with_local(mut dom: WeakDom, local: &str) -> WeakDom {
    let starter = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "StarterPlayer"))
        .expect("StarterPlayer");
    let scripts = dom
        .get(starter)
        .and_then(|s| {
            s.children().iter().copied().find(|c| {
                dom.get(*c)
                    .is_some_and(|i| i.class() == "StarterPlayerScripts")
            })
        })
        .unwrap_or_else(|| {
            dom.new_instance(
                "StarterPlayerScripts",
                "StarterPlayerScripts",
                Some(starter),
            )
        });
    let script = dom.new_instance("LocalScript", "Probe", Some(scripts));
    let _ = dom.set_property(script, "Source", Variant::String(local.into()));
    dom.take_changes();
    dom
}

/// Runs `server` for `seconds` (with one player when `player`) and
/// returns what `S|key|value` lines it printed, keyed.
pub fn run(server: &str, seconds: f64, player: bool) -> Vec<(String, String)> {
    run_in(place(server), seconds, player)
}

pub fn run_in(dom: WeakDom, seconds: f64, player: bool) -> Vec<(String, String)> {
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    if player {
        session.join("Player1", 1, None).expect("joins");
    }
    session.run_for(seconds);
    session
        .take_output()
        .into_iter()
        .flat_map(|(_, o)| o.lines().to_vec())
        .filter_map(|line| {
            let rest = line.split_once("S|")?.1;
            let (key, value) = rest.split_once('|')?;
            Some((key.to_owned(), value.to_owned()))
        })
        .collect()
}

pub fn value<'a>(lines: &'a [(String, String)], key: &str) -> &'a str {
    lines
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
        .unwrap_or_else(|| panic!("no {key} in {lines:?}"))
}

pub fn numbers(text: &str) -> Vec<f64> {
    text.split([' ', ','])
        .filter_map(|n| n.parse().ok())
        .collect()
}

/// The set-3 probe's physics clock: a gravity-cancelled part pushed at
/// 10 stud/s², so simulated time is its X speed over 10, then `marks` run
/// `f(mark)` once that much has passed.
pub const CLOCK: &str = r#"
local RS = game:GetService("RunService")
local function part(props)
    local p = Instance.new("Part")
    p.TopSurface = Enum.SurfaceType.Smooth
    p.BottomSurface = Enum.SurfaceType.Smooth
    for k, v in props do p[k] = v end
    p.Parent = workspace
    return p
end
local function floor(at) return part({ Anchored = true, Size = Vector3.new(60, 2, 60), CFrame = CFrame.new(at - Vector3.new(0, 1, 0)) }) end
local clockPart = part({ Size = Vector3.new(2, 2, 2), Position = Vector3.new(5000, 3000, 0), CanCollide = false, CanTouch = false })
local cf = Instance.new("VectorForce")
cf.Attachment0 = Instance.new("Attachment", clockPart)
cf.RelativeTo = Enum.ActuatorRelativeTo.World
cf.Force = Vector3.new(clockPart.AssemblyMass * 10, clockPart.AssemblyMass * workspace.Gravity, 0)
cf.Parent = clockPart
local function timeline(marks, f)
    local x0 = clockPart.AssemblyLinearVelocity.X / 10
    local i = 1
    while i <= #marks do
        RS.Heartbeat:Wait()
        local t = clockPart.AssemblyLinearVelocity.X / 10 - x0
        while i <= #marks and t >= marks[i] - 1 / 120 do f(marks[i]) i += 1 end
    end
end
local function S(k, ...) local t = { ... } for i, v in t do t[i] = string.format("%.3f", v) end print("S|" .. k .. "|" .. table.concat(t, " ")) end
RS.Heartbeat:Wait()
"#;

pub fn physics(body: &str, seconds: f64) -> Vec<(String, String)> {
    run(&format!("{CLOCK}{body}"), seconds, false)
}

pub fn near(got: &[f64], want: &[f64], tolerance: f64, what: &str) {
    for (g, w) in got.iter().zip(want) {
        assert!(
            (g - w).abs() <= tolerance,
            "{what}: {got:?}, Roblox {want:?}"
        );
    }
}
