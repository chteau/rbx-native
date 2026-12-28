//! Whole recipes, the way the tab and an assistant write them. Whatever the
//! steps do, the result has to stay closed: Studio draws a stand-in box for
//! a union with a hole in its mesh.

use rbx_modeler::{build, build_until, Axis, Built, Recipe, Step};

fn made(steps: &str) -> Built {
    let built = build(&Recipe::parse(steps).unwrap()).unwrap_or_else(|e| panic!("{e}"));
    assert!(built.mesh.closed(), "left open: {steps}");
    assert!(built.mesh.volume() > 0.0, "inside out: {steps}");
    built
}

fn failed(steps: &str) -> String {
    match Recipe::parse(steps) {
        Err(message) => message,
        Ok(recipe) => build(&recipe).unwrap_err().to_string(),
    }
}

fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() < by, "{a} is not {b}");
}

#[test]
fn every_shape_is_closed_and_as_large_as_asked() {
    let pi = std::f64::consts::PI;
    for (steps, volume, by) in [
        (r#"[{"do":"box","size":[2,3,4]}]"#, 24.0, 1e-9),
        (
            r#"[{"do":"cylinder","radius":1,"height":2,"sides":64}]"#,
            2.0 * pi,
            0.02,
        ),
        (
            r#"[{"do":"cylinder","radius":1,"height":3,"top":0,"sides":64}]"#,
            pi,
            0.02,
        ),
        (
            r#"[{"do":"ball","size":[2,2,2],"detail":16}]"#,
            pi * 4.0 / 3.0,
            0.05,
        ),
        (
            r#"[{"do":"lathe","profile":[[0,0],[1,0],[1,2],[0,2]],"sides":64}]"#,
            2.0 * pi,
            0.02,
        ),
        (
            r#"[{"do":"outline","points":[[0,0],[2,0],[2,1],[1,1],[1,2],[0,2]],"depth":2}]"#,
            6.0,
            1e-9,
        ),
        (
            r#"[{"do":"outline","points":[[0,2],[2,2],[2,0],[0,0]],"depth":1}]"#,
            4.0,
            1e-9,
        ),
        (
            r#"[{"do":"tube","path":[[0,0,0],[0,4,0]],"radius":1,"sides":64}]"#,
            4.0 * pi,
            0.03,
        ),
        (
            r#"[{"do":"tube","path":[[0,0,0],[0,4,0],[4,4,0]],"radius":0.5,"sides":32}]"#,
            2.0 * pi,
            0.1,
        ),
    ] {
        near(made(steps).mesh.volume(), volume, by);
    }
}

#[test]
fn a_push_grows_walls_and_leaves_the_face_picked() {
    let built = made(
        r#"[{"do":"box","size":[2,2,2]},
            {"do":"push","faces":{"facing":[0,1,0]},"by":3},
            {"do":"push","faces":{"last":true},"by":1,"scale":0.5}]"#,
    );
    let frustum = (4.0 + 1.0 + 2.0) / 3.0;
    near(built.mesh.volume(), 8.0 + 12.0 + frustum, 1e-9);
    assert_eq!(built.mesh.faces.iter().filter(|f| f.last).count(), 1);
}

#[test]
fn an_inset_then_a_push_in_makes_a_tray() {
    let tray = r#"[{"do":"box","size":[4,2,4]},
        {"do":"inset","faces":{"facing":[0,1,0]},"by":0.5},
        {"do":"push","faces":{"last":true},"by":-1.5}]"#;
    near(made(tray).mesh.volume(), 32.0 - 9.0 * 1.5, 1e-9);
}

#[test]
fn an_inset_too_wide_says_how_far_it_went() {
    let built =
        made(r#"[{"do":"box","size":[2,2,2]},{"do":"inset","faces":{"facing":[0,1,0]},"by":3}]"#);
    assert!(
        built.notes[0].contains("room for 0.95"),
        "{:?}",
        built.notes
    );
}

#[test]
fn a_bevel_takes_the_edges_off_and_rounds_them() {
    let once = made(r#"[{"do":"box","size":[4,4,4]},{"do":"bevel","width":0.5}]"#);
    // 6 sides, 12 strips and 8 corners.
    assert_eq!(once.mesh.faces.len(), 26);
    let round = made(r#"[{"do":"box","size":[4,4,4]},{"do":"bevel","width":0.5,"rounds":3}]"#);
    let (one, more) = (once.mesh.volume(), round.mesh.volume());
    assert!(64.0 > more && more > one, "{one} {more}");
    // A box with edges of radius 0.5, by the usual sum.
    let pi = std::f64::consts::PI;
    let ideal = 27.0 + 6.0 * 9.0 * 0.5 + 12.0 * 3.0 * pi * 0.25 / 4.0 + 4.0 / 3.0 * pi * 0.125;
    near(more, ideal, 0.15);
}

#[test]
fn a_bevel_on_one_side_or_round_a_cylinder_stays_closed() {
    made(
        r#"[{"do":"box","size":[4,4,4]},{"do":"bevel","faces":{"facing":[0,1,0]},"width":0.5,"rounds":2}]"#,
    );
    made(r#"[{"do":"cylinder","radius":2,"height":2},{"do":"bevel","width":0.2,"rounds":2}]"#);
    made(
        r#"[{"do":"outline","points":[[0,0],[4,0],[4,2],[2,2],[2,4],[0,4]],"depth":2},{"do":"bevel","width":0.3,"rounds":2}]"#,
    );
    made(r#"[{"do":"cylinder","radius":2,"height":3,"top":0},{"do":"bevel","width":0.2}]"#);
    let wide = made(r#"[{"do":"box","size":[1,4,4]},{"do":"bevel","width":2}]"#);
    assert!(wide.notes[0].contains("only had room"), "{:?}", wide.notes);
}

#[test]
fn a_slice_gives_faces_to_push_on() {
    let built = made(
        r#"[{"do":"box","size":[6,1,2]},
            {"do":"slice","axis":"x","at":[-1,1]},
            {"do":"push","faces":{"facing":[0,1,0],"min":[-1,-9,-9],"max":[1,9,9]},"by":2}]"#,
    );
    near(built.mesh.volume(), 12.0 + 8.0, 1e-9);
    // Only some faces cut: their neighbours take the new points too.
    made(
        r#"[{"do":"box","size":[6,1,2]},{"do":"slice","faces":{"facing":[0,1,0]},"axis":"x","at":[0]}]"#,
    );
    // Through the notch of an L, where the cut leaves the face and comes back.
    made(
        r#"[{"do":"outline","points":[[0,0],[3,0],[3,3],[2,3],[2,1],[1,1],[1,3],[0,3]],"depth":1},{"do":"slice","axis":"y","at":[2]}]"#,
    );
}

#[test]
fn a_mirror_joins_the_halves_at_the_seam() {
    let built = made(r#"[{"do":"box","size":[2,2,2],"at":[1,0,0]},{"do":"mirror","axis":"x"}]"#);
    assert_eq!(
        built.mesh.faces.len(),
        10,
        "both faces in the mirror are gone"
    );
    near(built.mesh.volume(), 16.0, 1e-9);
}

#[test]
fn repeat_places_every_copy() {
    let row = made(r#"[{"do":"box","size":[1,1,1]},{"do":"repeat","count":4,"by":[2,0,0]}]"#);
    assert_eq!(row.mesh.bounds().unwrap().1.x, 6.5);
    let ring = made(
        r#"[{"do":"box","size":[1,1,1],"at":[5,0,0]},{"do":"repeat","count":4,"turn":[0,90,0]}]"#,
    );
    let (lo, hi) = ring.mesh.bounds().unwrap();
    near(lo.x, -5.5, 1e-9);
    near(hi.z, 5.5, 1e-9);
}

#[test]
fn carving_leaves_the_shapes_it_misses_alone() {
    let built = made(
        r#"[{"do":"box","name":"wall","size":[8,8,1],"color":[200,0,0]},
            {"do":"box","name":"far","size":[1,1,1],"at":[20,0,0]},
            {"do":"box","name":"hole","size":[2,3,3],"color":[0,200,0]},
            {"do":"carve","tool":"hole"}]"#,
    );
    near(built.mesh.volume(), 64.0 - 6.0 + 1.0, 1e-6);
    let part = |name: &str| {
        let id = built.mesh.parts.iter().position(|p| p == name).unwrap() as u32;
        built.mesh.faces.iter().filter(move |f| f.part == id)
    };
    assert_eq!(part("far").count(), 6);
    assert_eq!(part("hole").count(), 0);
    // The hole's walls go with the wall, in the colour of what cut them.
    assert!(part("wall").any(|f| f.color == [0, 200, 0]));
    assert!(part("wall").any(|f| f.color == [200, 0, 0]));
}

#[test]
fn a_round_hole_through_a_beveled_block() {
    made(
        r#"[{"do":"box","size":[4,2,4]},{"do":"bevel","width":0.2,"rounds":2},
            {"do":"cylinder","name":"drill","radius":1,"height":5,"sides":24},
            {"do":"carve","tool":"drill"}]"#,
    );
}

/// Cuts at every angle, which is where a boolean leaves hairlines.
#[test]
fn many_turned_cuts_still_come_out_closed() {
    for turn in 0..12 {
        let t = f64::from(turn) * 7.3;
        made(&format!(
            r#"[{{"do":"cylinder","radius":2,"height":4,"sides":24,"turn":[0,0,{t}]}},
                {{"do":"box","name":"cut","size":[6,3,5],"at":[0,-1.4,0.3],"turn":[{t},0,0]}},
                {{"do":"carve","tool":"cut"}},
                {{"do":"cylinder","name":"drill","radius":0.4,"height":9,"at":[0.3,0,0.2]}},
                {{"do":"carve","tool":"drill"}}]"#
        ));
    }
}

#[test]
fn join_leaves_nothing_inside() {
    let built = made(
        r#"[{"do":"box","size":[2,2,2]},{"do":"box","size":[2,2,2],"at":[1,0.5,0.5]},{"do":"join"}]"#,
    );
    near(built.mesh.volume(), 16.0 - 1.0 * 1.5 * 1.5, 1e-6);
}

#[test]
fn deforming_keeps_it_closed() {
    let post = r#"{"do":"box","size":[1,8,1]},{"do":"slice","axis":"y","at":[-3,-2,-1,0,1,2,3]}"#;
    for step in [
        r#"{"do":"bend","degrees":90}"#,
        r#"{"do":"bend","degrees":-60,"axis":"x"}"#,
        r#"{"do":"twist","degrees":180}"#,
        r#"{"do":"taper","top":0.3}"#,
        r#"{"do":"taper","top":0}"#,
        r#"{"do":"rough","by":0.1}"#,
        r#"{"do":"smooth","times":2}"#,
    ] {
        made(&format!("[{post},{step}]"));
    }
    let bent = made(&format!(r#"[{post},{{"do":"bend","degrees":90}}]"#));
    assert!(bent.mesh.bounds().unwrap().1.x > 4.0, "leans to +x");
    let bare = made(r#"[{"do":"box","size":[1,8,1]},{"do":"twist","degrees":90}]"#);
    assert!(bare.notes[0].contains("slice"), "{:?}", bare.notes);
}

#[test]
fn the_same_recipe_numbers_its_faces_the_same() {
    let steps = r#"[{"do":"cylinder","radius":2,"height":2},{"do":"bevel","width":0.2,"rounds":3},
        {"do":"slice","axis":"x","at":[0]},{"do":"smooth"}]"#;
    let first = made(steps).mesh;
    for _ in 0..5 {
        assert_eq!(made(steps).mesh, first);
    }
}

#[test]
fn a_mistake_is_named_with_its_step() {
    assert!(failed(r#"[{"do":"box","size":[1,1,1]},{"do":"extrude"}]"#)
        .starts_with("step 2: there's no \"extrude\", only box, "));
    assert_eq!(
        failed(r#"[{"do":"box","size":[1,1,1],"colour":[1,2,3]}]"#),
        "step 1: box has no `colour`, it takes size, name, at, turn, color, mirror"
    );
    assert!(failed(r#"[{"do":"box"}]"#).contains("size"));
    assert!(failed(r#"[{"do":"push","by":1}]"#).contains("start with a shape"));
    assert!(
        failed(r#"[{"do":"box","size":[1,1,1]},{"do":"push","faces":{"part":"lid"},"by":1}]"#)
            .contains("no shape is named \"lid\" (there is: box)")
    );
    assert!(failed(r#"[{"do":"box","size":[0,1,1]}]"#).contains("above 0"));
}

#[test]
fn a_recipe_reads_back_as_written() {
    let text = r#"{"steps":[{"do":"box","size":[1.0,2.0,3.0],"name":"a"},{"do":"push","faces":{"ids":[2]},"by":1.0,"scale":1.0}],"smooth":25.0}"#;
    let recipe = Recipe::parse(text).unwrap();
    assert_eq!(recipe.to_json(), text);
    assert_eq!(Recipe::parse(&recipe.to_json()).unwrap(), recipe);
}

#[test]
fn stopping_early_gives_the_model_as_it_was() {
    let recipe = Recipe::parse(r#"[{"do":"box","size":[1,1,1]},{"do":"push","by":1}]"#).unwrap();
    assert!(build(&recipe).is_err(), "a whole box has no side to push");
    assert_eq!(build_until(&recipe, 1).unwrap().mesh.faces.len(), 6);
}

#[test]
fn shading_is_round_over_soft_edges_and_flat_over_sharp_ones() {
    let mesh = made(r#"[{"do":"cylinder","radius":1,"height":2,"sides":16}]"#).mesh;
    let round = mesh.corners(40.0);
    assert_eq!(round.triangles.len(), mesh.triangle_count());
    assert_eq!(round.normals.len(), round.triangles.len() * 3);
    let point = |t: usize, c: usize| round.points[round.triangles[t][c] as usize];
    for t in 0..round.triangles.len() {
        for c in 0..3 {
            let n = round.normals[t * 3 + c];
            if n[1].abs() < 0.5 {
                let p = point(t, c);
                assert!(
                    (n[0] * p[0] + n[2] * p[2] - 1.0).abs() < 1e-4,
                    "points straight out"
                );
            } else {
                assert!((n[1].abs() - 1.0).abs() < 1e-6, "the caps stay flat");
            }
        }
    }
    let flat = mesh.corners(5.0);
    assert!(flat.normals.iter().zip(&round.normals).any(|(a, b)| a != b));
}

#[test]
fn a_saved_model_keeps_its_shape_colours_and_shading() {
    let mesh = made(
        r#"[{"do":"cylinder","radius":2,"height":3,"color":[10,20,30]},{"do":"bevel","width":0.2,"rounds":3}]"#,
    )
    .mesh;
    let corners = mesh.corners(40.0);
    let back = rbx_csg::solidmesh::decode(&corners.triangles().encode()).unwrap();
    assert_eq!(back.triangles.len(), corners.triangles.len());
    assert!((back.solid(glam::DMat4::IDENTITY).volume() - mesh.volume()).abs() < 1e-3);
    assert!(back.colors.iter().all(|c| *c == [10, 20, 30]));
    assert_eq!(back.normals.concat(), corners.normals);
}

#[test]
fn a_step_is_changed_by_its_place() {
    let recipe = Recipe::parse(
        r#"[{"do":"box","size":[2,2,2],"color":[1,2,3]},
            {"do":"push","faces":{"facing":[0,1,0]},"by":1},
            {"do":"smooth"}]"#,
    )
    .unwrap();
    let change = |text: &str| {
        let changes: Vec<serde_json::Value> = serde_json::from_str(text).unwrap();
        recipe.changed(&changes)
    };
    let new = change(
        r#"[{"step":1,"color":null},{"step":3,"remove":true},{"step":2,"do":"inset","by":0.2}]"#,
    )
    .unwrap();
    assert_eq!(new.steps.len(), 2);
    assert_eq!(new.steps[1].word(), "inset");
    assert!(!new.to_json().contains("color"));
    assert!(change(r#"[{"step":4,"by":1}]"#)
        .unwrap_err()
        .contains("no step 4"));
    assert!(change(r#"[{"step":2,"bye":1}]"#)
        .unwrap_err()
        .contains("bye"));
}

#[test]
fn the_shapes_creatures_are_made_of_are_closed() {
    // A cube's corners and one inside: six whole faces, not twelve.
    let cube = made(
        r#"[{"do":"hull","points":[[0,0,0],[2,0,0],[0,2,0],[2,2,0],[0,0,2],[2,0,2],[0,2,2],[2,2,2],[1,1,1]]}]"#,
    );
    near(cube.mesh.volume(), 8.0, 1e-9);
    assert_eq!(cube.mesh.faces.len(), 6);
    assert!(
        failed(r#"[{"do":"hull","points":[[0,0,0],[1,0,0],[0,1,0],[1,1,0]]}]"#)
            .contains("one plane")
    );
    // A body along Z is as wide as said along X, whichever way it goes.
    for way in ["5", "-5"] {
        let body = made(&format!(
            r#"[{{"do":"loft","sides":8,"sections":[[0,2,0,0,0],[0,2,{way},4,2],[0,3,{way}0,1,1]]}}]"#
        ));
        let (low, high) = body.mesh.bounds().unwrap();
        near(high.x - low.x, 4.0, 1e-6);
        near(low.y, 1.0, 0.1);
    }
    let leg = made(r#"[{"do":"loft","sections":[[0,0,0,2,3],[0,4,0,2,3]],"sides":8}]"#);
    let (low, high) = leg.mesh.bounds().unwrap();
    near(high.x - low.x, 2.0, 1e-6);
    near(high.z - low.z, 3.0, 1e-6);
    assert!(
        failed(r#"[{"do":"loft","sections":[[0,0,0,1,1],[0,1,0,0,0],[0,2,0,1,1]]}]"#)
            .contains("section 2")
    );
    made(r#"[{"do":"sheet","thick":0.1,"points":[[0,0,0],[4,0,0],[4,3,1],[2,1.5,0.5],[0,3,0]]}]"#);
}

#[test]
fn a_spike_stands_up_and_curls_backwards() {
    let straight = made(r#"[{"do":"spike","length":3,"width":1,"thick":0.5}]"#);
    let (low, high) = straight.mesh.bounds().unwrap();
    near(low.y, 0.0, 1e-9);
    near(high.y, 3.0, 1e-9);
    near(high.x - low.x, 1.0, 1e-9);
    // The ridge is to the front.
    assert!(-low.z > high.z);
    let horn =
        made(r#"[{"do":"spike","length":3,"width":1,"thick":0.5,"bend":90,"cuts":5,"base":1}]"#);
    let (_, high) = horn.mesh.bounds().unwrap();
    near(high.z, 6.0 / std::f64::consts::PI, 1e-6);
}

#[test]
fn a_mirrored_shape_comes_with_its_twin() {
    let ears = made(
        r#"[{"do":"spike","name":"ear","length":1,"width":0.5,"thick":0.2,"at":[2,0,0],"turn":[0,0,-30],"mirror":"x"}]"#,
    );
    let (low, high) = ears.mesh.bounds().unwrap();
    near(low.x, -high.x, 1e-9);
    assert!(high.x > 2.0);
}

#[test]
fn a_cover_lies_on_the_faces_and_takes_the_first_one_away() {
    let tiled = made(
        r#"[{"do":"cylinder","name":"tower","radius":2,"height":4,"sides":24},
            {"do":"spike","name":"tile","length":0.8,"width":0.6,"thick":0.1,"base":1},
            {"do":"cover","with":"tile","faces":{"part":"tower","facing":[0,0,-1],"within":89},"spacing":0.6,"rows":0.5}]"#,
    );
    let mesh = &tiled.mesh;
    let tiles: Vec<usize> = (0..mesh.faces.len())
        .filter(|&f| mesh.faces[f].last)
        .collect();
    let copies = tiles.len() / 5;
    // Half round a tower 4 high, 0.6 by 0.5 each.
    assert!((55..=95).contains(&copies), "{copies}");
    for f in tiles {
        let c = mesh.center(f);
        // On the front half, near the wall, and below where a row starts.
        assert!(c.z < 0.3, "{c}");
        near(c.x.hypot(c.z), 2.0, 0.25);
    }
    assert!(failed(
        r#"[{"do":"spike","name":"tile","length":1,"width":1,"thick":1},{"do":"cover","with":"tile","spacing":1}]"#
    )
    .contains("besides"));
}

#[test]
fn paint_runs_from_one_colour_to_another() {
    let built = made(
        r#"[{"do":"box","size":[1,4,1]},{"do":"slice","axis":"y","at":[-1,0,1]},
            {"do":"paint","color":[0,0,0],"to":[200,100,0]}]"#,
    );
    let mesh = &built.mesh;
    for f in 0..mesh.faces.len() {
        let red = f64::from(mesh.faces[f].color[0]);
        near(red, (mesh.center(f).y + 2.0) / 4.0 * 200.0, 1.0);
    }
    // Uneven, but the same every time.
    let steps = r#"[{"do":"box","size":[1,1,1],"color":[100,100,100]},{"do":"paint","vary":0.2}]"#;
    let faces = made(steps).mesh.faces;
    assert!(faces.iter().any(|f| f.color != faces[0].color));
    assert!(faces.iter().all(|f| (80..=120).contains(&f.color[0])));
    assert_eq!(faces, made(steps).mesh.faces);
}

fn step(text: &str) -> Step {
    Step::read(serde_json::from_str(text).unwrap()).unwrap()
}

fn box_of(step: &Step) -> [[f64; 3]; 2] {
    let built = build(&Recipe::new(vec![step.clone()])).unwrap();
    let (low, high) = built.mesh.bounds().unwrap();
    [low.to_array(), high.to_array()]
}

#[test]
fn a_shape_is_moved_turned_and_stretched_by_hand() {
    let shapes = [
        r#"{"do":"box","size":[1,2,3],"at":[4,1,0]}"#,
        r#"{"do":"tube","path":[[1,0,0],[1,2,0],[2,3,1]],"radius":0.2}"#,
        r#"{"do":"hull","points":[[0,0,0],[2,0,0],[0,2,0],[0,0,2]],"at":[1,1,1]}"#,
        r#"{"do":"sheet","points":[[0,0,0],[2,0,0],[2,2,1],[0,2,1]],"thick":0.1}"#,
        r#"{"do":"loft","sections":[[0,0,0,1,1],[0,1,1,2,1],[0,1,3,0,0]]}"#,
        r#"{"do":"spike","length":2,"width":1,"thick":0.4,"at":[0,3,0]}"#,
        r#"{"do":"outline","points":[[0,0],[2,0],[1,2]],"depth":0.5}"#,
        r#"{"do":"lathe","profile":[[1,0],[0.5,2]]}"#,
        r#"{"do":"cylinder","radius":1,"height":2,"at":[0,0,2]}"#,
    ];
    for text in shapes {
        let shape = step(text);
        let middle = shape.middle().unwrap();
        let there = shape.moved([1.0, -2.0, 0.5]).unwrap().middle().unwrap();
        for i in 0..3 {
            near(there[i] - middle[i], [1.0, -2.0, 0.5][i], 1e-2);
        }
        // Half a turn about its own middle leaves its box where it was.
        let round = shape.spun(Axis::Y, 180.0, middle).unwrap();
        let grown = shape.stretched([2.0; 3], middle).unwrap();
        let (was, spun, twice) = (box_of(&shape), box_of(&round), box_of(&grown));
        for i in 0..3 {
            near(spun[0][i], was[0][i], 1e-2);
            near(
                twice[1][i] - twice[0][i],
                2.0 * (was[1][i] - was[0][i]),
                2e-2,
            );
            near((twice[1][i] + twice[0][i]) / 2.0, middle[i], 2e-2);
        }
    }
    assert!(step(r#"{"do":"join"}"#).moved([1.0; 3]).is_none());
}

#[test]
fn a_point_goes_where_it_is_dragged_however_the_shape_is_turned() {
    let tube = step(
        r#"{"do":"tube","path":[[0,0,0],[0,2,0]],"radius":[0.2,0.4],"at":[3,0,0],"turn":[0,90,30]}"#,
    );
    let to = [5.0, 1.0, -2.0];
    let moved = tube.with_point(1, to).unwrap();
    for (i, to) in to.into_iter().enumerate() {
        near(moved.points()[1][i], to, 2e-3);
        near(moved.points()[0][i], tube.points()[0][i], 1e-9);
    }
    let more = tube.with_more(0).unwrap();
    assert_eq!(more.points().len(), 3);
    build(&Recipe::new(vec![more.clone()])).unwrap();
    assert_eq!(more.without_point(1).unwrap(), tube);
    assert!(tube.without_point(0).is_none(), "a tube needs two");
}

#[test]
fn a_face_knows_its_step_and_its_twin() {
    let built = made(
        r#"[{"do":"box","size":[2,1,1]},{"do":"ball","size":[1,1,1],"at":[3,0,0],"mirror":"x"},
            {"do":"push","faces":{"facing":[1,0,0],"part":"box"},"by":0.2}]"#,
    );
    let mesh = &built.mesh;
    assert!(mesh.faces.iter().all(|f| f.step == f.part));
    let ball: Vec<usize> = (0..mesh.faces.len())
        .filter(|&f| mesh.faces[f].step == 1 && mesh.center(f).x > 0.0)
        .collect();
    let twins = mesh.twins(&ball, Axis::X);
    assert_eq!(twins.len(), ball.len());
    assert!(twins.iter().all(|&f| mesh.center(f).x < 0.0));
}

#[test]
fn a_shape_under_a_lid_is_darker_than_one_in_the_open() {
    let steps = r#"[{"do":"box","name":"floor","size":[8,1,8]},{"do":"slice","axis":"x","at":[0]},
        {"do":"box","size":[4,0.2,8],"at":[-2,1,0]}]"#;
    let recipe = Recipe::parse(steps).unwrap().finished(None, Some(1.0));
    let recipe = recipe.unwrap();
    assert!(recipe.to_json().contains("\"shade\":1"));
    assert_eq!(Recipe::parse(&recipe.to_json()).unwrap(), recipe);
    let mesh = build(&recipe).unwrap().mesh;
    let mut corners = mesh.corners(recipe.smooth);
    assert!(corners.shades.is_empty());
    corners.shade(recipe.shade);
    assert_eq!(corners.shades.len(), corners.triangles.len() * 3);
    let lit = |under: bool| {
        let mine = (0..corners.triangles.len()).filter(|&t| {
            let f = corners.faces[t] as usize;
            mesh.normal(f).y > 0.9 && mesh.center(f).y < 0.6 && (mesh.center(f).x < 0.0) == under
        });
        let of: Vec<f64> = mine
            .flat_map(|t| corners.shades[t * 3..t * 3 + 3].iter())
            .map(|s| f64::from(*s))
            .collect();
        of.iter().sum::<f64>() / of.len() as f64
    };
    assert!(lit(true) < 140.0, "{}", lit(true));
    assert!(lit(false) > 200.0, "{}", lit(false));
    // The same in the file: one colour, many depths of it.
    let back = rbx_csg::solidmesh::decode(&corners.triangles().encode()).unwrap();
    assert_eq!(back.triangles.len(), corners.triangles.len());
    let darkest = back.corner_colors.iter().flatten().map(|c| c[0]).min();
    assert!(darkest.unwrap() < 90);
    assert!(Recipe::parse(r#"{"steps":[],"shade":2}"#).is_err());
}

#[test]
fn a_spike_fades_to_its_tip_on_both_sides() {
    let built = made(
        r#"[{"do":"spike","length":4,"width":1,"thick":0.4,"cuts":4,"base":1,"belly":0,"color":[0,0,0],"tip":[200,100,0],"at":[2,0,0],"mirror":"x"}]"#,
    );
    let mesh = &built.mesh;
    let sides = (0..mesh.faces.len()).filter(|&f| mesh.normal(f).y.abs() < 0.9);
    for f in sides {
        let row = (mesh.center(f).y).floor();
        near(
            f64::from(mesh.faces[f].color[0]),
            (row + 0.5) / 4.0 * 200.0,
            1.0,
        );
    }
}

#[test]
fn a_hull_with_a_many_sided_flat_is_closed() {
    // Its foot has six corners, and the triangles of it come in an order
    // that has two of them leaving one corner before the third is met.
    let built = made(
        r#"[{"do":"hull","points":[[0.013,0,0.151],[0.018,0.792,0.209],[-0.124,0,0.087],
        [-0.172,0.792,0.12],[-0.137,0,-0.064],[-0.19,0.792,-0.089],[-0.013,0,-0.151],
        [-0.018,0.792,-0.209],[0.124,0,-0.087],[0.172,0.792,-0.12],[0.137,0,0.064],
        [0.19,0.792,0.089],[0.025,1.2,-0.021]]}]"#,
    );
    assert!(built.mesh.closed());
}

#[test]
fn a_hull_keeps_two_triangles_of_one_plane_that_only_touch_at_a_corner() {
    // A treetop on a slope, its corners rounded to a tenth.
    let treetop = r#"[{"do":"hull","points":[[-138.3,69.6,366.3],[-128.3,71.7,407.1],[-158.7,71.4,436.2],
        [-199,68.9,424.4],[-209,66.8,383.6],[-178.6,67.1,354.5],[-138.3,82,366.3],
        [-128.3,84.1,407.1],[-158.7,83.8,436.2],[-199,81.3,424.4],[-209,79.2,383.6],
        [-178.6,79.5,354.5],[-150.4,87.1,377.9],[-144.5,88.4,402.4],[-162.7,88.2,419.8],
        [-186.9,86.7,412.8],[-192.8,85.4,388.3],[-174.6,85.6,370.9]]}]"#;
    // Which one was lost, if any, hung on the order of a hash map.
    for _ in 0..32 {
        made(treetop);
    }
}

#[test]
fn both_halves_of_a_flat_side_are_shaded_alike() {
    // A thin trim round a drum, low on its sides.
    let built = made(
        r#"[{"do":"cylinder","radius":1,"height":2,"sides":24},
        {"do":"tube","path":[[0,-0.4,0],[0,-0.3,0]],"radius":1.02,"sides":24}]"#,
    );
    let mut corners = built.mesh.corners(0.0);
    corners.shade(1.0);
    let mut seen = std::collections::HashMap::new();
    for (t, of) in corners.triangles.iter().enumerate() {
        let [a, b, c] = of.map(|p| glam::Vec3::from(corners.points[p as usize]));
        let out = (b - a).cross(c - a).normalize().to_array();
        let out = out.map(|v| (v * 100.0).round() as i32);
        for (k, &p) in of.iter().enumerate() {
            let lit = corners.shades[t * 3 + k];
            assert_eq!(*seen.entry((p, out)).or_insert(lit), lit);
        }
    }
}
