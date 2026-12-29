//! A script taken out of the game stops, as measured in Studio 0.751: its
//! connections are cut and its suspended threads never resume, those a
//! module's function made for it included.

mod common;

use std::collections::BTreeMap;

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_sim::{conformance, Session};

fn service(dom: &WeakDom, class: &str) -> Ref {
    *dom.root_refs()
        .iter()
        .find(|r| dom.get(**r).is_some_and(|i| i.class() == class))
        .expect(class)
}

fn add(dom: &mut WeakDom, class: &str, name: &str, parent: Ref, source: &str) -> Ref {
    let made = dom.new_instance(class, name, Some(parent));
    if !source.is_empty() {
        let _ = dom.set_property(made, "Source", Variant::String(source.into()));
    }
    made
}

fn output(session: &mut Session) -> Vec<String> {
    session
        .take_output()
        .into_iter()
        .flat_map(|(_, o)| o.lines().to_vec())
        .filter(|l| !common::animation_warning(l))
        .collect()
}

const MODULE: &str = r#"
local RunService = game:GetService("RunService")
local M = {}
local counts = {}
M.counts = counts
function M.count(name) counts[name] = (counts[name] or 0) + 1 end
function M.go(name)
    RunService.Heartbeat:Connect(function() M.count(name .. " beats") end)
    task.spawn(function() while true do task.wait() M.count(name .. " loops") end end)
    coroutine.wrap(function() while true do task.wait() M.count(name .. " wraps") end end)()
    task.delay(1, function() M.count(name .. " delays") end)
end
RunService.Heartbeat:Connect(function() M.count("Module beats") end)
task.spawn(function() while true do task.wait() M.count("Module loops") end end)
coroutine.wrap(function()
    RunService.Heartbeat:Connect(function() M.count("Module late beats") end)
end)()
return M
"#;

const VICTIM: &str = r#"
local M = require(game.ServerScriptService.M)
local name, box = script.Name, script.Parent
M.go(name)
script.Destroying:Connect(function()
    M.count(name .. " own Destroying")
    M.go(name)
    task.wait()
    M.count(name .. " own Destroying resumed")
end)
box.Destroying:Connect(function() M.count(name .. " box Destroying") end)
script.AncestryChanged:Connect(function() M.count(name .. " ancestry") end)
box.AncestryChanged:Connect(function() M.count(name .. " box ancestry") end)
"#;

const SELF: &str = r#"
task.wait(0.5)
task.spawn(function() task.wait() M.count("Self spawned") end)
task.defer(function() M.count("Self deferred") end)
script:Destroy()
M.go("Late")
task.wait()
M.count("Self waited")
"#;

/// What each counter read right after the scripts went, and later.
fn run(behavior: u32) -> BTreeMap<String, (i64, i64)> {
    let mut dom = conformance::bare_place();
    let workspace = service(&dom, "Workspace");
    let _ = dom.set_property(workspace, "SignalBehavior2", Variant::Enum(behavior));
    let holder = service(&dom, "ServerScriptService");
    // Required first by a script that goes: what its body made stays.
    add(&mut dom, "ModuleScript", "M", holder, MODULE);
    for name in ["Kill", "Box", "Nil", "Off", "Clear", "Gone", "Self"] {
        let folder = add(&mut dom, "Folder", &format!("{name}Box"), holder, "");
        let source = match name {
            "Self" => format!("{VICTIM}{SELF}"),
            _ => VICTIM.to_owned(),
        };
        add(&mut dom, "Script", name, folder, &source);
    }
    let runner = r#"
task.wait(0.5)
local M = require(script.Parent.M)
local s = script.Parent
s.KillBox.Kill:Destroy()
s.BoxBox:Destroy()
s.NilBox.Nil.Parent = nil
s.OffBox.Off.Enabled = false
s.ClearBox:ClearAllChildren()
s.GoneBox.Gone:Remove()
local before = table.clone(M.counts)
task.wait(1.5)
for name, n in M.counts do print(`{name}={before[name] or 0}={n}`) end
"#;
    add(&mut dom, "Script", "Runner", holder, runner);
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.run_for(3.0);
    output(&mut session)
        .iter()
        .map(|line| {
            let parts: Vec<&str> = line.split('=').collect();
            let [name, before, after] = parts[..] else {
                panic!("{line}");
            };
            let read = |n: &str| n.parse().expect(line);
            (name.to_owned(), (read(before), read(after)))
        })
        .collect()
}

#[test]
fn a_script_out_of_the_game_stops() {
    for behavior in [1, 2] {
        let counts = run(behavior);
        let grown: Vec<&str> = counts
            .iter()
            .filter(|(name, (before, after))| before != after && !name.starts_with("Self "))
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(
            grown,
            [
                "Late beats",
                "Late delays",
                "Late loops",
                "Late wraps",
                "Module beats",
                "Module late beats",
                "Module loops",
            ],
            "{behavior}: {counts:#?}"
        );
        let last = |name: &str| counts.get(name).map_or(0, |c| c.1);
        assert_eq!(last("Self waited"), 1, "{counts:#?}");
        for name in ["Kill", "Box", "Nil", "Off", "Clear", "Gone", "Self"] {
            assert!(last(&format!("{name} loops")) > 5, "{name}: {counts:#?}");
            for never in ["own Destroying resumed", "ancestry", "box ancestry"] {
                assert_eq!(last(&format!("{name} {never}")), 0, "{counts:#?}");
            }
            // `Immediate` runs what hears the end coming, `Deferred` doesn't.
            let destroyed = matches!(name, "Kill" | "Box" | "Clear" | "Self") && behavior == 1;
            let own = last(&format!("{name} own Destroying"));
            assert_eq!(own, i64::from(destroyed), "{name}: {counts:#?}");
            let boxed = last(&format!("{name} box Destroying"));
            assert_eq!(boxed, i64::from(name == "Box" && behavior == 1));
        }
        assert_eq!(last("Self spawned") + last("Self deferred"), 0);
    }
}

/// Put back in the game, a script starts afresh.
#[test]
fn a_script_put_back_runs_again() {
    let mut dom = conformance::bare_place();
    let holder = service(&dom, "ServerScriptService");
    let source = "local run = (workspace:GetAttribute('Runs') or 0) + 1 \
                  workspace:SetAttribute('Runs', run) task.wait(0.5) print('run', run)";
    add(&mut dom, "Script", "Back", holder, source);
    let runner = "local s = script.Parent.Back task.wait(0.2) s.Parent = nil task.wait(0.2) \
                  s.Parent = script.Parent";
    add(&mut dom, "Script", "Runner", holder, runner);
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.run_for(2.0);
    assert_eq!(output(&mut session), ["run 2"]);
}

/// A respawn takes the old character's LocalScripts away on the client.
#[test]
fn a_replaced_characters_local_script_stops() {
    let mut dom = conformance::bare_place();
    let storage = service(&dom, "ReplicatedStorage");
    let module = r#"
local M = { beats = {} }
function M.go(character)
    game:GetService("RunService").Heartbeat:Connect(function()
        M.beats[character] = (M.beats[character] or 0) + 1
    end)
end
return M
"#;
    add(&mut dom, "ModuleScript", "M", storage, module);
    let player = service(&dom, "StarterPlayer");
    let scripts = dom.get(player).map(|i| i.children().to_vec());
    let scripts = scripts
        .unwrap_or_default()
        .into_iter()
        .find(|r| {
            dom.get(*r)
                .is_some_and(|i| i.class() == "StarterCharacterScripts")
        })
        .unwrap_or_else(|| {
            dom.new_instance(
                "StarterCharacterScripts",
                "StarterCharacterScripts",
                Some(player),
            )
        });
    let local = "require(game.ReplicatedStorage:WaitForChild('M')).go(script.Parent)";
    add(&mut dom, "LocalScript", "Beats", scripts, local);
    let holder = service(&dom, "ServerScriptService");
    let server = "game.Players.PlayerAdded:Connect(function(p) task.wait(2) p:LoadCharacter() end)";
    add(&mut dom, "Script", "Respawn", holder, server);
    let watch = r#"
local M = require(game.ReplicatedStorage:WaitForChild("M"))
task.wait(3)
local before = table.clone(M.beats)
task.wait(1)
for character, n in M.beats do
    print(character.Parent ~= nil, before[character] > 0, n > before[character])
end
"#;
    let first = service(&dom, "ReplicatedFirst");
    add(&mut dom, "LocalScript", "Watch", first, watch);
    dom.take_changes();
    let mut session = Session::new(dom).expect("the place runs");
    session.start();
    session.join("Player1", 1, None).expect("joins");
    session.run_for(6.0);
    let mut out = output(&mut session);
    out.sort();
    assert_eq!(out, ["false true false", "true true true"]);
}
