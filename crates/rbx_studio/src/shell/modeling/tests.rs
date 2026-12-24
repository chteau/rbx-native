use super::panel::{shown, typed};
use super::stage::{edges, face_at, fills};
use crate::modeling::Model;
use glam::{DMat4, DVec3, Vec3};
use rbx_modeler::{Recipe, Step};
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
    );
    // Two triangles for the picked face and two for the one hovered.
    assert_eq!(lit.len(), 4);
    let none = fills(
        &model.mesh,
        &model.corners,
        DMat4::IDENTITY,
        &[].into(),
        None,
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
