use rbx_dom::WeakDom;

use super::*;

fn read(recipe: Value) -> Read {
    Effect::read(&recipe).expect("a good recipe")
}

fn wrong(recipe: Value) -> String {
    Effect::read(&recipe).expect_err("a bad recipe").join("\n")
}

fn one(layer: Value) -> Value {
    json!({"length": 2, "layers": [layer]})
}

#[test]
fn a_recipe_comes_back_as_it_went_in() {
    let recipe = json!({"name": "Hit", "length": 1.5, "looped": false, "layers": [
        {"name": "Flash", "kind": "part", "start": 0.1, "length": 0.2, "size": [[0, 1], [1, 9, "out"]]},
    ]});
    let effect = read(recipe.clone()).effect;
    assert_eq!(effect.to_json(), recipe);
    assert_eq!(read(effect.to_json()).effect, effect);
}

#[test]
fn every_mistake_is_told_at_once_with_its_layer_and_setting() {
    let text = wrong(json!({"length": "long", "layers": [
        {"name": "A", "kind": "part", "colour": "#fff000"},
        {"name": "B", "kind": "particles", "burst": 3, "props": {"Sizes": 3, "Lifetime": [2, 1]}},
        {"name": "C", "kind": "smoke"},
        {"name": "D", "kind": "part", "size": [[0.5, 1], [0.2, 2]]},
        {"name": "E", "kind": "particles"},
    ]}));
    for part in [
        "length must be a number",
        "layer \"A\": a part layer has no `colour`",
        "color, transparency",
        "layer \"B\": props: a ParticleEmitter has no property `Sizes`",
        "layer \"C\": there is no kind `smoke`; there are particles, part",
        "layer \"D\": size: key 2: keys must be in order",
        "layer \"E\": nothing would come out",
    ] {
        assert!(text.contains(part), "{part}\n---\n{text}");
    }
}

#[test]
fn numbers_out_of_range_are_brought_in_and_told() {
    let read = read(one(json!({"kind": "particles", "burst": 5000})));
    assert_eq!(read.effect.layers[0].settings["burst"], json!(1000));
    assert!(read.notes[0].contains("burst"), "{:?}", read.notes);
    let many = json!({"kind": "part", "count": 600});
    let text = wrong(json!({"layers": [many, many, many]}));
    assert!(text.contains("1800 parts and trails at once"), "{text}");
}

#[test]
fn a_change_touches_only_what_it_names() {
    let effect = starters::get("fire").unwrap();
    let recipe = effect
        .changed(&json!([
            {"name": "Flames", "rate": 10, "props": {"Drag": 3, "RotSpeed": null}},
            {"name": "Smoke", "remove": true},
            {"name": "Shine", "kind": "light", "brightness": 2},
        ]))
        .unwrap();
    let changed = read(recipe).effect;
    let names: Vec<_> = changed.layers.iter().map(|l| l.name.as_str()).collect();
    let kept = effect.layers.iter().map(|l| l.name.as_str());
    let mut expected: Vec<_> = kept.filter(|name| *name != "Smoke").collect();
    expected.push("Shine");
    assert_eq!(names, expected);
    let flames = &changed.layers[0].settings;
    assert_eq!(flames["rate"], json!(10));
    assert_eq!(flames["props"]["Drag"], json!(3));
    assert!(flames["props"].get("RotSpeed").is_none());
    assert_eq!(
        flames["props"]["Speed"],
        effect.layers[0].settings["props"]["Speed"]
    );
    let error = effect
        .changed(&json!([{"name": "Flame", "rate": 1}]))
        .unwrap_err();
    assert!(error.contains("there are: Flames, Embers"), "{error}");
}

#[test]
fn the_starters_all_read_without_a_note_and_stay_light() {
    for name in starters::names() {
        let recipe = serde_json::from_str(starters::text(name).unwrap()).unwrap();
        let read = Effect::read(&recipe).unwrap_or_else(|e| panic!("{name}: {e:#?}"));
        let effect = &read.effect;
        assert!(read.notes.is_empty(), "{name}: {:?}", read.notes);
        assert!(!effect.layers.is_empty());
        assert!(effect.particles() < 1000, "{name}: {}", effect.particles());
    }
}

#[test]
fn a_new_layer_of_any_kind_reads() {
    for kind in Kind::ALL {
        let read = read(one(kind.sample()));
        assert!(read.notes.is_empty(), "{kind:?}: {:?}", read.notes);
        assert_eq!(read.effect.layers[0].kind, kind);
    }
}

#[test]
fn the_folder_holds_templates_a_module_and_the_recipe() {
    let effect = starters::get("explosion").unwrap();
    let mut dom = WeakDom::new();
    let folder = compile::write(&effect, &mut dom, None);
    assert_eq!(compile::recipe_of(&dom, folder), Some(effect.to_json()));
    let held = dom.get(folder).unwrap();
    let child = |parent: rbx_dom::Ref, name: &str| {
        let mut children = dom.get(parent).unwrap().children().iter().copied();
        children.find(|c| dom.get(*c).unwrap().name() == name)
    };
    assert_eq!(held.children().len(), 2);
    let templates = child(folder, "Templates").unwrap();
    // The camera's shake has nothing to clone.
    assert_eq!(
        dom.get(templates).unwrap().children().len(),
        effect.layers.len() - 1
    );
    let sparks = child(templates, "Sparks").unwrap();
    let emitter = child(sparks, "Emitter").unwrap();
    let properties = dom.get(emitter).unwrap().properties();
    assert!(matches!(
        properties.get("Squash"),
        Some(rbx_dom::Variant::NumberSequence(s)) if s.keypoints[0].value == -2.5
    ));
    let module = child(folder, MODULE).unwrap();
    let Some(rbx_dom::Variant::String(source)) =
        dom.get(module).unwrap().properties().get("Source")
    else {
        panic!("no source");
    };
    assert!(source.contains("template = \"Shockwave\""));
    assert!(source.contains("{ 1, Vector3.new(0.05, 44, 44), \"out\" }"));
}

#[test]
fn layers_that_share_a_name_get_their_own_templates_and_a_muted_one_none() {
    let mut effect = Effect::new("Two");
    let layer = |muted: bool| {
        let mut value = Kind::Part.sample();
        value["muted"] = json!(muted);
        Layer::read(&value, 0, 2.0, &mut Vec::new()).unwrap()
    };
    effect.layers = vec![layer(false), layer(true), layer(false)];
    let mut dom = WeakDom::new();
    let folder = compile::write(&effect, &mut dom, None);
    let templates = dom.get(folder).unwrap().children()[0];
    let names: Vec<_> = dom
        .get(templates)
        .unwrap()
        .children()
        .iter()
        .map(|c| dom.get(*c).unwrap().name().to_string())
        .collect();
    assert_eq!(names, ["Part", "Part 3"]);
}

#[test]
fn an_effect_lasts_until_its_last_particle() {
    let effect = read(one(json!({
        "kind": "particles", "start": 1.5, "length": 0.5, "rate": 10, "props": {"Lifetime": [1, 3]}
    })))
    .effect;
    assert_eq!(effect.total(), 5.0);
    assert_eq!(effect.particles(), 5);
}

#[test]
fn the_reach_follows_what_is_biggest() {
    assert_eq!(Effect::new("Empty").reach(), 3.0);
    let ball = one(json!({"kind": "part", "size": [[0, 1], [1, 30]], "position": [0, 5, 0]}));
    assert_eq!(read(ball).effect.reach(), 20.0);
    let flash = starters::get("muzzle-flash").unwrap().reach();
    let blast = starters::get("explosion").unwrap().reach();
    assert!(
        flash < 8.0 && (15.0..40.0).contains(&blast),
        "{flash} {blast}"
    );
}

#[test]
fn writing_over_an_effect_keeps_its_folder_and_what_else_is_in_it() {
    let mut dom = WeakDom::new();
    let folder = compile::write(&starters::get("fire").unwrap(), &mut dom, None);
    dom.new_instance("StringValue", "Notes", Some(folder));
    let next = starters::get("impact").unwrap();
    compile::rewrite(&next, &mut dom, folder);
    assert_eq!(dom.get(folder).unwrap().name(), "Impact");
    assert_eq!(compile::recipe_of(&dom, folder), Some(next.to_json()));
    let names: Vec<_> = dom
        .get(folder)
        .unwrap()
        .children()
        .iter()
        .map(|c| dom.get(*c).unwrap().name().to_string())
        .collect();
    assert_eq!(names, ["Notes", "Templates", "Play"]);
}

#[test]
fn only_what_is_there_at_once_counts_against_the_limit() {
    let ball = |start: f32, length: f32| json!({"kind": "part", "count": 600, "mirror": 0, "start": start, "length": length});
    let turns = json!({"length": 3, "layers": [ball(0.0, 1.0), ball(1.0, 1.0), ball(2.0, 1.0)]});
    assert_eq!(read(turns).effect.pieces(), 1200);
    let text = wrong(json!({"length": 3, "layers": [ball(0.0, 2.0), ball(1.0, 1.0)]}));
    assert!(text.contains("2400 parts"), "{text}");
}

#[test]
fn a_wrong_path_pose_or_palette_says_what_would_do() {
    for (layer, said) in [
        (
            json!({"kind": "part", "path": {"type": "orbit", "tilt": "up"}}),
            "`tilt` must be",
        ),
        (
            json!({"kind": "part", "path": {"type": "orbit", "raduis": 3}}),
            "arms, arc, height",
        ),
        (
            json!({"kind": "part", "palette": ["red"]}),
            "list of colours",
        ),
        (
            json!({"kind": "figure", "pose": {"leg": [0, 0, 0]}}),
            "left_leg",
        ),
    ] {
        let text = wrong(one(layer));
        assert!(text.contains(said), "{said}\n---\n{text}");
    }
}
