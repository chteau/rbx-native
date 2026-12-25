use glam::DVec3;

use super::Piece;
use crate::{build, Built, Recipe};

fn made(steps: &str) -> Built {
    build(&Recipe::parse(steps).unwrap()).unwrap()
}

fn refused(steps: &str) -> String {
    build(&Recipe::parse(steps).unwrap()).unwrap_err().message
}

fn pieces(built: &Built) -> Vec<Piece> {
    let mut whole = built.mesh.corners(40.0);
    whole.shade(0.7);
    built.mesh.pieces(&whole)
}

/// Every edge once each way, which is what Roblox calls solid.
fn closed(piece: &Piece) -> bool {
    let mut count = std::collections::HashMap::new();
    for t in &piece.corners.triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *count.entry((a.min(b), a.max(b))).or_insert(0) += if a < b { 1 } else { -1 };
        }
    }
    !count.is_empty() && count.values().all(|&n| n == 0)
}

const ARM: &str = r#"[
  {"do":"loft","name":"arm","sections":[[0,0,0,1,1],[2,0,0,1,1],[4,0,0,1,1],[6,0,0,1,1]]},
  {"do":"bone","name":"Upper"},
  {"do":"bone","name":"Lower","faces":{"min":[2,-9,-9]},"cut":true}]"#;

#[test]
fn a_model_without_bones_has_no_pieces() {
    assert!(pieces(&made(r#"[{"do":"box","size":[1,1,1]}]"#)).is_empty());
}

#[test]
fn a_limb_cut_in_two_is_two_solids_that_look_like_the_whole() {
    let built = made(ARM);
    let pieces = pieces(&built);
    let names: Vec<_> = pieces.iter().map(|p| (p.name.as_str(), p.parent)).collect();
    assert_eq!(names, [("Upper", None), ("Lower", Some(0))]);
    assert!(pieces.iter().all(closed));
    // The joint lands in the cut without being told.
    assert!(DVec3::from(pieces[1].at).distance(DVec3::new(2.0, 0.0, 0.0)) < 0.01);
    // Only the piece that bends has the ball, inside the skin of the whole.
    let whole = built.mesh.corners(40.0).triangles.len();
    let [upper, lower] = [0, 1].map(|i| pieces[i].corners.triangles.len());
    assert!(lower > upper + 40, "{upper} {lower}");
    assert!(upper + lower > whole);
    let low = pieces[1].corners.middle[0] - pieces[1].corners.size[0] / 2.0;
    assert!((1.4..2.0).contains(&low), "{low}");
    for piece in &pieces {
        let corners = &piece.corners;
        assert_eq!(corners.normals.len(), corners.triangles.len() * 3);
        assert_eq!(corners.shades.len(), corners.triangles.len() * 3);
        assert_eq!(corners.colors.len(), corners.triangles.len());
    }
}

#[test]
fn a_shape_goes_whole_to_the_bone_that_picks_most_of_it() {
    let two = |min: f64| {
        made(&format!(
            r#"[{{"do":"box","name":"a","size":[1,1,1]}},
            {{"do":"ball","name":"b","at":[0,2,0],"size":[2,2,2]}},
            {{"do":"bone","name":"Body"}},
            {{"do":"bone","name":"Head","faces":{{"min":[-9,{min},-9]}}}}]"#
        ))
    };
    let built = two(1.8);
    let head = built.mesh.faces.iter().filter(|f| f.bone == 2);
    assert!(head.clone().count() > 40 && head.clone().all(|f| f.part == 1));
    let err = refused(
        r#"[{"do":"ball","size":[2,2,2]},{"do":"bone","name":"Tip","faces":{"min":[-9,0.8,-9]}}]"#,
    );
    assert!(err.contains("cut"), "{err}");
}

#[test]
fn a_mirrored_bone_makes_both_sides() {
    let steps = r#"[{"do":"box","name":"body","size":[2,2,4],"at":[0,3,0]},
      {"do":"box","name":"leg","size":[0.5,2,0.5],"at":[1,1,0],"mirror":"x"},
      {"do":"box","name":"paw","size":[0.5,0.4,0.9],"at":[1,0.1,0],"mirror":"x"},
      {"do":"bone","name":"Body"},
      {"do":"bone","name":"RightLeg","at":[1,2,0],"faces":{"part":"leg"},"mirror":"x"},
      {"do":"bone","name":"RightPaw","at":[1,0.3,0],"parent":"RightLeg","faces":{"part":"paw"},"mirror":"x"}]"#;
    let built = made(steps);
    let bones = &built.mesh.bones;
    let of = |name: &str| built.mesh.bone(name).unwrap();
    assert_eq!(bones[of("LeftLeg")].at, DVec3::new(-1.0, 2.0, 0.0));
    assert_eq!(bones[of("LeftPaw")].parent, Some(of("LeftLeg")));
    assert_eq!(bones[of("RightPaw")].parent, Some(of("RightLeg")));
    let pieces = pieces(&built);
    assert!(pieces.iter().all(closed));
    assert!(pieces[of("LeftPaw")].corners.middle[0] < 0.0);
    assert!(built.notes.is_empty(), "{:?}", built.notes);
    let err = refused(&steps.replace("RightLeg", "Leg"));
    assert!(err.contains("LeftLeg"), "{err}");
}

#[test]
fn a_flipped_half_gets_the_other_sides_bones() {
    let built = made(
        r#"[{"do":"box","name":"leg","size":[0.5,2,0.5],"at":[1,1,0]},
      {"do":"bone","name":"RightLeg"},
      {"do":"mirror","axis":"x"}]"#,
    );
    assert_eq!(built.mesh.bones[1].name, "LeftLeg");
    assert!(built.mesh.bones[1].at.x < 0.0);
    assert_eq!(built.mesh.faces.iter().filter(|f| f.bone == 2).count(), 6);
}

#[test]
fn fur_moves_with_the_skin_under_it() {
    let built = made(&ARM.replace(
        "\"cut\":true}]",
        r#""cut":true},{"do":"spike","name":"tuft","length":0.5,"width":0.3,"thick":0.1},
        {"do":"cover","with":"tuft","faces":{"part":"arm"},"spacing":0.6}]"#,
    ));
    let fur: Vec<_> = built.mesh.faces.iter().filter(|f| f.part == 1).collect();
    assert!(!fur.is_empty() && fur.iter().all(|f| f.bone > 0));
    assert!(fur.iter().any(|f| f.bone == 1) && fur.iter().any(|f| f.bone == 2));
}

#[test]
fn what_is_left_out_is_said() {
    let built = made(
        r#"[{"do":"box","name":"a","size":[1,1,1]},{"do":"box","name":"hat","at":[0,3,0],"size":[1,1,1]},
        {"do":"bone","name":"Body","faces":{"part":"a"}}]"#,
    );
    assert!(built.notes[0].contains("hat"), "{:?}", built.notes);
    // It still comes along.
    assert_eq!(pieces(&built)[0].corners.triangles.len(), 24);
}

#[test]
fn wrong_bones_are_refused() {
    let with = |bones: &str| refused(&format!(r#"[{{"do":"box","size":[1,1,1]}},{bones}]"#));
    assert!(with(r#"{"do":"bone","name":"HumanoidRootPart"}"#).contains("Body"));
    assert!(with(r#"{"do":"bone","name":" "}"#).contains("name"));
    assert!(with(r#"{"do":"bone","name":"A","parent":"B"}"#).contains("\"B\""));
    let round = with(
        r#"{"do":"bone","name":"A"},{"do":"bone","name":"B","parent":"A"},{"do":"bone","name":"A","parent":"B"}"#,
    );
    assert!(round.contains("hangs off it"), "{round}");
}
