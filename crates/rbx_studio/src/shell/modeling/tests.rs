use super::panel::{nudged, shown, typed};
use super::stage::{edges, face_at, fills};
use super::tools::{Tool, FACES, RIG, SHAPES, WHOLE};
use super::{Modeling, Pick};
use crate::modeling::Model;
use glam::{DMat4, DVec3, Vec3};
use gpui_kit::TestAppContext;
use rbx_modeler::{build, Axis, Recipe, Step};
use rbx_viewer::pick::Ray;
use serde_json::json;

fn cube() -> Model {
    Model::make(Recipe::parse(r#"[{"do":"box","size":[2,2,2]}]"#).unwrap()).unwrap()
}

#[test]
fn a_click_finds_the_face_in_front() {
    let model = cube();
    // The model stands ten studs up, and the camera looks at it from there.
    let frame = DMat4::from_translation(DVec3::Y * 10.0);
    let ray = Ray::new(Vec3::new(0.3, 10.0, -8.0), Vec3::Z);
    let (face, at) = face_at(&model.mesh, &model.corners, frame, ray).unwrap();
    assert_eq!(model.mesh.normal(face), DVec3::NEG_Z);
    assert!((at - DVec3::new(0.3, 0.0, -1.0)).length() < 1e-6, "{at}");
    let past = Ray::new(Vec3::new(3.0, 10.0, -8.0), Vec3::Z);
    assert!(face_at(&model.mesh, &model.corners, frame, past).is_none());
}

#[test]
fn a_box_is_drawn_with_its_edges_and_not_its_triangles() {
    let model = cube();
    assert_eq!(edges(&model.mesh, DMat4::IDENTITY).len(), 12);
    let picked = [2].into();
    let lit = fills(
        &model.mesh,
        &model.corners,
        DMat4::IDENTITY,
        &picked,
        Some(4),
        0.45,
    );
    // Two triangles for the picked face and two for the one hovered.
    assert_eq!(lit.len(), 4);
    let none = fills(
        &model.mesh,
        &model.corners,
        DMat4::IDENTITY,
        &[].into(),
        None,
        0.45,
    );
    assert!(none.is_empty());
}

#[test]
fn a_field_reads_back_as_it_was_shown() {
    for value in [
        json!([1.0, 0.25, -3.0]),
        json!(2.5),
        json!("lid"),
        json!(true),
        json!({"facing": [0, 1, 0]}),
        json!([[1, 2], [3, 4]]),
    ] {
        let text = shown(Some(&value));
        let back = typed(&text);
        assert_eq!(shown(Some(&back)), text, "{value}");
    }
    assert_eq!(shown(Some(&json!([1.0, 0.25, -3.0]))), "1, 0.25, -3");
    assert_eq!(typed("4, 1, 2"), json!([4, 1, 2]));
    assert!(typed("  ").is_null());
}

#[test]
fn every_step_has_a_name_of_its_own() {
    for word in Step::words() {
        assert_ne!(super::panel::word_name(word), word, "{word}");
    }
}

#[test]
fn a_number_is_nudged_in_round_figures() {
    let more = |v: serde_json::Value| nudged(&v, true).unwrap();
    let less = |v: serde_json::Value| nudged(&v, false).unwrap();
    assert_eq!(more(json!(8)), json!(9));
    assert_eq!(less(json!(1)), json!(1));
    assert_eq!(more(json!(2.0)), json!(2.2));
    assert_eq!(less(json!(0.33)), json!(0.32));
    assert_eq!(more(json!(0.0)), json!(0.01));
    assert_eq!(less(json!(0.0)), json!(-0.01));
    assert!(nudged(&json!("x"), true).is_none());
}

#[test]
fn every_field_has_a_name_people_know() {
    for word in Step::words() {
        for name in Step::fields_of(word) {
            assert_ne!(super::panel::field_name(name), name, "{word}: {name}");
        }
    }
}

fn empty(cx: &mut TestAppContext) -> Modeling {
    Modeling::new(cx.update(|cx| cx.focus_handle()))
}

fn add(modeling: &mut Modeling, tool: Tool) {
    let step = modeling.step_for(tool);
    let mut recipe = modeling.model.recipe.clone();
    recipe.steps.push(step);
    let model = Model::make(recipe).unwrap();
    assert!(model.mesh.closed());
    modeling.hold(None, String::new(), model);
    modeling.step = Some(modeling.model.recipe.steps.len() - 1);
    modeling.light_shape();
}

#[gpui_kit::test]
fn every_tool_makes_a_model_that_holds(cx: &mut TestAppContext) {
    for tool in SHAPES.into_iter().chain(FACES).chain(WHOLE).chain(RIG) {
        let mut modeling = empty(cx);
        add(&mut modeling, Tool::Box);
        add(&mut modeling, Tool::Ball);
        if FACES.contains(&tool) {
            modeling.pick = Pick::Faces;
            modeling.faces = [0].into();
        }
        modeling.color = [9, 90, 200];
        assert!(modeling.ready(tool).is_ok(), "{tool:?}");
        let mut recipe = modeling.model.recipe.clone();
        recipe.steps.push(modeling.step_for(tool));
        let made = build(&recipe).unwrap_or_else(|err| panic!("{tool:?}: {err}"));
        assert!(made.mesh.closed(), "{tool:?}");
        assert_ne!(made.mesh, modeling.model.mesh, "{tool:?} did nothing");
    }
}

#[gpui_kit::test]
fn symmetry_gives_a_shape_off_the_middle_a_twin(cx: &mut TestAppContext) {
    let mut modeling = empty(cx);
    modeling.symmetry = true;
    let mirror = |step: &Step| step.look().unwrap().mirror;
    let first = modeling.step_for(Tool::Box);
    assert_eq!(mirror(&first), None);
    add(&mut modeling, Tool::Box);
    assert_eq!(mirror(&modeling.step_for(Tool::Spike)), Some(Axis::X));
}

#[gpui_kit::test]
fn a_picked_shape_is_named_and_not_counted_out(cx: &mut TestAppContext) {
    let mut modeling = empty(cx);
    add(&mut modeling, Tool::Box);
    let recipe = Recipe::new(vec![modeling.step_for(Tool::Paint)]);
    let text = recipe.to_json();
    assert!(text.contains(r#""part":"box""#), "{text}");
}
