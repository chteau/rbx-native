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
    // No downloads: whether one answers, and when, is not what is tested.
    session.set_fetcher(std::sync::Arc::new(rbx_assets::MemoryFetcher::new()));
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
            // The character's own idle, not the effect's.
            if !line.starts_with("Failed to load animation") {
                lines.push(line.to_string());
            }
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
    let names: Vec<_> = starters::names().collect();
    std::thread::scope(|scope| {
        for names in names.chunks(names.len().div_ceil(4)) {
            scope.spawn(move || names.iter().for_each(|name| starter_plays(name)));
        }
    });
}

fn starter_plays(name: &str) {
    let mut effect = starters::get(name).unwrap();
    // A crowd of copies does what a few of them do, only slower, and a
    // cutscene in a hurry still plays all of its layers.
    let hurry = (effect.length / 4.0).max(1.0);
    effect.length /= hurry;
    for layer in &mut effect.layers {
        layer.start /= hurry;
        layer.length /= hurry;
        if layer.settings.get("count").and_then(Value::as_u64) > Some(12) {
            layer.settings.insert("count".into(), json!(12));
        }
    }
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
fn a_looping_spiral_ends_where_it_starts() {
    let effect = effect(json!({"length": 1, "looped": true, "layers": [
        {"kind": "part", "count": 9, "path": {"type": "spiral", "radius": 10, "arms": 3, "turns": 1}},
    ]}));
    let lines = play(
        &effect,
        "local scene = Effect.build(CFrame.new(0, 50, 0))
        local first = {}
        scene:seek(0)
        for i, part in workspace.Effect:GetChildren() do first[i] = part.Position end
        scene:seek(0.9999)
        local most = 0
        for i, part in workspace.Effect:GetChildren() do
            most = math.max(most, (part.Position - first[i]).Magnitude)
        end
        print(#first >= 9, most < 0.1)",
        0.2,
    );
    assert_eq!(lines, ["true true"]);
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

#[test]
fn a_mirrored_part_has_a_twin_as_far_under_the_floor() {
    let effect = effect(json!({"length": 1, "layers": [
        {"kind": "part", "mirror": 2, "position": [3, 7, 1], "size": 2, "transparency": 0.4},
    ]}));
    let lines = play(
        &effect,
        "local scene = Effect.build(CFrame.new(0, 50, 0))
        scene:seek(0.5)
        for _, part in workspace.Effect:GetChildren() do
            if part.Name == 'Part' then
                print(part.Position, math.round(part.Transparency * 10) / 10)
            end
        end",
        0.2,
    );
    assert_eq!(lines, ["3, 57, 1 0.4", "3, 47, 1 0.4"]);
}

#[test]
fn a_ring_laid_along_its_path_joins_up_flat() {
    let effect = effect(json!({"length": 1, "layers": [
        {"kind": "part", "count": 12, "along": true, "size": [1, 1, 4],
         "path": {"type": "orbit", "radius": [[0, 5], [1, 9]], "tilt": [90, 0, 0]}},
    ]}));
    let lines = play(
        &effect,
        "local scene = Effect.build(CFrame.new(0, 50, 0))
        scene:seek(0.5)
        local off = 0
        for _, part in workspace.Effect:GetChildren() do
            if part.Name == 'Part' then
                local out = part.Position - Vector3.new(0, 50, 0)
                off = math.max(off, math.abs(out.Magnitude - 7), math.abs(out.Unit:Dot(part.CFrame.LookVector)))
                off = math.max(off, 1 - math.abs(part.CFrame.UpVector.Z))
            end
        end
        print(off < 0.02)",
        0.2,
    );
    assert_eq!(lines, ["true"]);
}

#[test]
fn a_bolt_keeps_its_ends_and_strays_between_them() {
    let effect = effect(json!({"length": 1, "layers": [
        {"kind": "beam", "from": [0, 40, 0], "to": [0, 0, 0], "jag": 3, "segments": 8, "count": 2, "spread": 5},
    ]}));
    let lines = play(
        &effect,
        "local scene = Effect.build(CFrame.new(0, 50, 0))
        scene:seek(0.5)
        local beams, top, foot, astray = 0, 0, 0, 0
        for _, beam in workspace.Effect.Anchor:GetChildren() do
            if beam:IsA('Beam') then
                beams += 1
                local a, b = beam.Attachment0.Position, beam.Attachment1.Position
                top += a == Vector3.new(0, 40, 0) and 1 or 0
                foot += b.Magnitude < 1e-3 and 1 or 0
                astray = math.max(astray, math.abs(a.X))
            end
        end
        print(beams, top, foot, astray > 0.2)",
        0.2,
    );
    assert_eq!(lines, ["16 2 1 true"]);
}

#[test]
fn a_figure_stands_together_and_smears_only_what_is_fast() {
    let run = |cycles: u32| {
        let effect = effect(json!({"length": 1, "layers": [
            {"kind": "figure", "smear": 1, "cycles": cycles, "outline": "#ffffff",
             "pose": {"left_arm": [[0, [-80, 0, 0]], [0.5, [80, 0, 0]], [1, [-80, 0, 0]]]}},
        ]}));
        play(
            &effect,
            "local scene = Effect.build(CFrame.new(0, 50, 0))
            scene:seek(0.27)
            local seen = {}
            for _, part in workspace.Effect.Figure:GetChildren() do
                if part:IsA('BasePart') and part.Transparency < 1 then
                    seen[part.Name] = (seen[part.Name] or 0) + 1
                end
            end
            print(seen.torso, seen.right_arm, seen.left_arm > 1)",
            0.2,
        )
    };
    assert_eq!(run(4), ["1 1 true"]);
    assert_eq!(run(1), ["1 1 true"].map(|_| "1 1 false".to_owned()));
}
