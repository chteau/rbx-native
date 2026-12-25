use serde_json::json;

use super::*;

fn layer(recipe: Value) -> Layer {
    Layer::read(&recipe, 0, 2.0, &mut Vec::new()).unwrap()
}

fn shown(layer: &Layer) -> Vec<String> {
    let rows = rows(layer).into_iter().filter(|r| !r.extra);
    rows.map(|r| r.path.join(".")).collect()
}

#[test]
fn a_new_layer_shows_what_to_try_first_and_keeps_the_rest_back() {
    let part = layer(Kind::Part.sample());
    let first = shown(&part);
    assert!(first.contains(&"size".to_owned()) && first.contains(&"shape".to_owned()));
    assert!(!first.contains(&"mirror".to_owned()));
    let all = rows(&part);
    assert!(all.iter().any(|r| r.path == ["mirror"] && r.extra));
    // Set, it is no longer hidden.
    let mirrored = layer(json!({"kind": "part", "mirror": 0}));
    assert!(shown(&mirrored).contains(&"mirror".to_owned()));
}

#[test]
fn a_value_that_changes_has_a_row_for_every_key() {
    let part =
        layer(json!({"kind": "part", "size": [[0, 1], [0.5, 4], [1, 0]], "color": "#ffffff"}));
    let all = rows(&part);
    let keys = all.iter().filter(|r| r.path == ["size"]).count();
    assert_eq!(keys, 4);
    let color = all.iter().find(|r| r.path == ["color"]).unwrap();
    assert_eq!(
        (color.control, color.changes),
        (Control::Color, Some(false))
    );
    let smoke =
        layer(json!({"kind": "particles", "rate": 3, "props": {"Color": ["#ffffff", "#000000"]}}));
    let colors: Vec<_> = rows(&smoke)
        .into_iter()
        .filter(|r| r.path == ["props", "Color"])
        .map(|r| r.control)
        .collect();
    assert!(matches!(
        colors[2],
        Control::Key {
            n: 1,
            color: true,
            timed: false,
            ..
        }
    ));
}
