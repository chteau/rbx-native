use rbx_dom::Instance;

use super::*;
use crate::shell::mcp::no_gpu;

/// Only what a player needs to stand.
fn bare_place() -> WeakDom {
    let mut dom = WeakDom::new();
    for (id, class) in (1..).zip([
        "Workspace",
        "Lighting",
        "ReplicatedStorage",
        "StarterPlayer",
    ]) {
        dom.insert(Instance::new(Ref::new(id), class, class));
    }
    dom
}

fn shot(code: &str, times: &[f32]) -> EffectShot {
    EffectShot {
        code: code.to_owned(),
        times: times.to_vec(),
        camera: Some(([0.0, 60.0, 30.0], [0.0, 60.0, 0.0])),
        empty: true,
    }
}

/// `None` on a machine that can't draw at all, as CI's Linux runners.
fn film_it(shot: &EffectShot) -> Option<(String, RgbaImage)> {
    let answer = match run(stage(&bare_place(), shot.empty), shot) {
        Err(err) if no_gpu(&err) => return None,
        answer => answer.expect("render_effect to succeed"),
    };
    let text = answer[0]["text"].as_str().unwrap().to_owned();
    let data = answer[1]["data"].as_str().unwrap();
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .unwrap();
    Some((text, image::load_from_memory(&bytes).unwrap().to_rgba8()))
}

/// How bright the middle of the picture at `column` is.
fn middle(sheet: &RgbaImage, column: u32) -> u32 {
    let x = column * (sheet::CELL.0 + 8) + sheet::CELL.0 / 2;
    let pixel = sheet.get_pixel(x, sheet::CELL.1 / 2).0;
    u32::from(pixel[0]) + u32::from(pixel[1]) + u32::from(pixel[2])
}

/// A black board that turns white half a second in: each picture has to
/// come from its own moment, and the script's clock has to be the
/// pictures'.
#[test]
fn a_picture_shows_the_moment_it_was_asked_for() {
    let code = r#"
        local p = Instance.new("Part")
        p.Anchored, p.Size, p.Position = true, Vector3.new(40, 40, 1), Vector3.new(0, 60, 0)
        p.Material, p.Color = Enum.Material.Neon, Color3.new(0, 0, 0)
        p.Parent = workspace
        print("started", game.Players.LocalPlayer.Character ~= nil)
        task.wait(0.5)
        p.Color = Color3.new(1, 1, 1)
        warn("turned")
    "#;
    let Some((text, sheet)) = film_it(&shot(code, &[0.2, 0.8])) else {
        return;
    };
    assert!(text.contains("0.20 s, 0.80 s"), "{text}");
    assert!(text.contains("started true"), "{text}");
    assert!(text.contains("warning: turned"), "{text}");
    let (before, after) = (middle(&sheet, 0), middle(&sheet, 1));
    assert!(before + 300 < after, "{before} then {after}");
}

/// A scene driven by `os.clock()`, as most are, has to be at second 1.5 in
/// the picture of second 1.5 however long the steps before it took.
#[test]
fn every_clock_a_script_reads_keeps_the_pictures_time() {
    let code = r#"
        local clock, wall, game_time = os.clock(), tick(), time()
        task.wait(1.5)
        print(string.format("%.1f %.1f %.1f", os.clock() - clock, tick() - wall, time() - game_time))
        print("drew", math.random(1, 1000000))
    "#;
    let Some((text, _)) = film_it(&shot(code, &[1.7])) else {
        return;
    };
    // Without a network the character's own animations fail to load, at a
    // moment of their own, so only what the script printed is compared.
    let said = |text: &str| -> Vec<String> {
        let own = |line: &&str| !line.starts_with("warning: Failed to load animation");
        text.lines().filter(own).map(str::to_owned).collect()
    };
    let first = said(&text);
    assert!(first.iter().any(|line| line == "1.5 1.5 1.5"), "{text}");
    assert!(first.iter().any(|line| line.starts_with("drew ")), "{text}");
    let Some((again, _)) = film_it(&shot(code, &[1.7])) else {
        return;
    };
    assert_eq!(first, said(&again));
}

/// Particles age by the game's step, not by how long drawing took.
#[test]
fn the_same_burst_gives_the_same_picture() {
    let code = r#"
        local p = Instance.new("Part")
        p.Anchored, p.Transparency, p.Position = true, 1, Vector3.new(0, 60, 0)
        local e = Instance.new("ParticleEmitter")
        e.Enabled, e.LightEmission = false, 1
        e.Size, e.Lifetime = NumberSequence.new(6), NumberRange.new(1)
        e.Speed, e.SpreadAngle = NumberRange.new(8), Vector2.new(180, 180)
        e.Parent = p
        p.Parent = workspace
        task.wait(0.1)
        e:Emit(20)
    "#;
    let shot = shot(code, &[0.4, 2.0]);
    let Some((_, first)) = film_it(&shot) else {
        return;
    };
    let Some((_, again)) = film_it(&shot) else {
        return;
    };
    let far = first
        .pixels()
        .zip(again.pixels())
        .filter(|(a, b)| a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 24))
        .count();
    assert!(far < 200, "{far} pixels differ between two runs");
}

#[test]
fn a_script_that_fails_says_so() {
    let Some((text, _)) = film_it(&shot("error('no such spell')", &[0.1])) else {
        return;
    };
    assert!(text.contains("no such spell"), "{text}");
}

#[test]
fn the_copy_loses_its_scripts_and_the_place_keeps_them() {
    let mut dom = bare_place();
    let storage = Some(Ref::new(3));
    let outer = dom.new_instance("Script", "Rounds", storage);
    dom.new_instance("LocalScript", "Inner", Some(outer));
    dom.new_instance("ModuleScript", "Effects", storage);
    let copy = stage(&dom, false);
    let classes = |dom: &WeakDom| {
        let mut found: Vec<String> = everything(dom)
            .into_iter()
            .map(|r| dom.get(r).unwrap().class().to_string())
            .filter(|c| c.ends_with("Script"))
            .collect();
        found.sort();
        found
    };
    assert_eq!(classes(&copy), ["ModuleScript"]);
    assert_eq!(classes(&dom), ["LocalScript", "ModuleScript", "Script"]);
}
