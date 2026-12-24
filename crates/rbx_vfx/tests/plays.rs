//! The generated ModuleScript run in a real game: every starter and every
//! kind of layer plays to its end without an error, and leaves nothing.

use rbx_dom::{Variant, WeakDom};
use rbx_sim::{LineKind, Peer, Session};
use rbx_vfx::{compile, starters, Effect, Kind};
use serde_json::{json, Value};

/// Runs `code` on a client with `effect` saved as ReplicatedStorage.Effect,
/// for `seconds`, and answers what it printed. Errors fail the test.
fn play(effect: &Effect, code: &str, seconds: f64) -> Vec<String> {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let floor = dom.new_instance("Part", "Floor", Some(workspace));
    dom.set_property(floor, "Anchored", Variant::Bool(true))
        .unwrap();
    for class in ["Lighting", "StarterPlayer"] {
        dom.new_instance(class, class, None);
    }
    let storage = dom.new_instance("ReplicatedStorage", "ReplicatedStorage", None);
    let effect = Effect {
        name: "Effect".into(),
        ..effect.clone()
    };
    compile::write(&effect, &mut dom, Some(storage));
    let mut session = Session::new(dom).unwrap();
    session.set_stepped_clock(1);
    session.start();
    session.join("Player1", 1, None).unwrap();
    let client = Peer::Client(0);
    while session.time() < 10.0 {
        let ready = session.sim(client).is_some_and(|sim| {
            sim.camera().is_some() && sim.local_player().is_some_and(|(_, c)| c.is_some())
        });
        if ready && !session.joining() {
            break;
        }
        session.step();
    }
    session.run_for(0.5);
    let _ = session.take_output();
    let code = format!("local Effect = require(game.ReplicatedStorage.Effect.Play)\n{code}");
    session.sim_mut(client).unwrap().run_command(&code);
    session.run_for(seconds);
    let mut lines = Vec::new();
    for (_, output) in session.take_output() {
        for (line, kind) in output.lines().iter().zip(output.kinds()) {
            assert!(
                !matches!(kind, LineKind::Error),
                "{}: {line}",
                effect.layers[0].name
            );
            lines.push(line.to_string());
        }
    }
    lines
}

fn effect(recipe: Value) -> Effect {
    Effect::read(&recipe).expect("a good recipe").effect
}

const LEFT: &str = "
local lighting, camera = game.Lighting, workspace.CurrentCamera
local ambient, fov, kind = lighting.Ambient, camera.FieldOfView, camera.CameraType
local scene = Effect.play(CFrame.new(0, 5, 0))
print(#workspace.Effect:GetChildren() > 0)
task.wait(Effect.Total + 0.3)
if Effect.Looped then
    print(workspace:FindFirstChild('Effect') ~= nil)
    scene:Destroy()
end
print(workspace:FindFirstChild('Effect'), #lighting:GetChildren())
print(lighting.Ambient == ambient, camera.FieldOfView == fov, camera.CameraType == kind)
";

#[test]
fn every_starter_plays_and_cleans_up() {
    for name in starters::names() {
        let effect = starters::get(name).unwrap();
        let lines = play(&effect, LEFT, f64::from(effect.total()) + 1.0);
        assert_eq!(lines[0], "true", "{name}");
        assert_eq!(
            lines[lines.len() - 2..],
            ["nil 0", "true true true"],
            "{name}: {lines:?}"
        );
        assert_eq!(
            lines.len(),
            if effect.looped { 4 } else { 3 },
            "{name}: {lines:?}"
        );
    }
}

#[test]
fn every_kind_of_layer_plays_and_cleans_up() {
    for kind in Kind::ALL {
        let effect = effect(json!({"length": 0.5, "layers": [kind.sample()]}));
        let lines = play(&effect, LEFT, f64::from(effect.total()) + 1.0);
        assert_eq!(lines[1..], ["nil 0", "true true true"], "{kind:?}");
    }
}

#[test]
fn every_path_goes_where_it_says() {
    for (path, start, end) in [
        ("orbit", 10.0, 10.0),
        ("burst", 0.0, 10.0),
        ("pull", 10.0, 0.0),
    ] {
        let effect = effect(json!({"length": 1, "layers": [
            {"kind": "part", "count": 6, "aim": true, "path": {"type": path, "radius": 10}},
        ]}));
        let lines = play(
            &effect,
            "local scene = Effect.build(CFrame.new(100, 50, 0))
            local function far()
                local most = 0
                for _, part in workspace.Effect:GetChildren() do
                    if part.Name == 'Part' then
                        most = math.max(most, (part.Position - Vector3.new(100, 50, 0)).Magnitude)
                    end
                end
                return math.floor(most + 0.5)
            end
            scene:seek(0) print(far()) scene:seek(0.999) print(far())",
            0.2,
        );
        assert_eq!(lines, [format!("{start}"), format!("{end}")], "{path}");
    }
}

#[test]
fn two_overlapping_effects_give_the_place_back_its_own_light() {
    let effect = effect(json!({"length": 0.6, "layers": [
        {"kind": "lighting", "lighting": {"Brightness": [[0, null], [0.5, 0], [1, null]]}},
    ]}));
    let lines = play(
        &effect,
        "game.Lighting.Brightness = 3
        Effect.play() task.wait(0.3) print(game.Lighting.Brightness < 1)
        Effect.play() task.wait(1) print(game.Lighting.Brightness)",
        2.0,
    );
    assert_eq!(lines, ["true", "3"]);
}

#[test]
fn seeking_puts_a_layer_where_its_keys_say_both_ways() {
    let effect = effect(json!({"length": 1, "layers": [
        {"kind": "part", "size": [[0, 2], [1, 4]], "position": [[0, [0, 0, 0]], [1, [10, 0, 0]]]},
    ]}));
    let lines = play(
        &effect,
        "local scene = Effect.build(CFrame.new(0, 50, 0))
        for _, t in {0.5, 0.1, 0.75} do
            scene:seek(t)
            local part = workspace.Effect.Part
            print(math.round(part.Position.X * 10) / 10, math.round(part.Size.X * 10) / 10)
        end",
        0.2,
    );
    assert_eq!(lines, ["5 3", "1 2.2", "7.5 3.5"]);
}
