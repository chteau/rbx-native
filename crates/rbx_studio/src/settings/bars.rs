//! The ribbon's place and the custom toolbars inside a saved layout (see
//! `shell::layout::bars`). Both keys are optional: a layout written before
//! they existed reads back as the ribbon on top and no toolbars.

use serde_json::{json, Value};

use crate::shell::{BarPlace, Bars, Toolbar};

fn place(value: Option<&Value>) -> BarPlace {
    value
        .and_then(Value::as_str)
        .and_then(BarPlace::from_key)
        .unwrap_or_default()
}

fn at(value: &Value) -> (f32, f32) {
    let read = |key| value.get(key).and_then(Value::as_f64).map(|v| v as f32);
    match (read("x"), read("y")) {
        (Some(x), Some(y)) => (x, y),
        _ => crate::shell::FLOAT_START,
    }
}

/// One layout object's `ribbon` and `toolbars`. Anything malformed is left
/// out; `Bars::restored` deals with the rest.
pub(super) fn read(layout: &Value) -> Bars {
    let ribbon = layout.get("ribbon");
    let toolbars = layout
        .get("toolbars")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|toolbar| {
            Some(Toolbar {
                name: toolbar.get("name")?.as_str()?.to_owned(),
                place: place(toolbar.get("place")),
                commands: toolbar
                    .get("commands")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|command| command.as_str().map(str::to_owned))
                    .collect(),
                at: at(toolbar),
            })
        })
        .collect();
    Bars {
        ribbon: place(ribbon.and_then(|ribbon| ribbon.get("place"))),
        ribbon_at: ribbon.map_or(crate::shell::FLOAT_START, at),
        toolbars,
    }
}

/// [`read`]'s inverse, as the two keys to merge into a layout object.
pub(super) fn write(bars: &Bars) -> [(&'static str, Value); 2] {
    [
        (
            "ribbon",
            json!({
                "place": bars.ribbon.key(),
                "x": bars.ribbon_at.0,
                "y": bars.ribbon_at.1,
            }),
        ),
        (
            "toolbars",
            bars.toolbars
                .iter()
                .map(|toolbar| {
                    json!({
                        "name": toolbar.name,
                        "place": toolbar.place.key(),
                        "x": toolbar.at.0,
                        "y": toolbar.at.1,
                        "commands": toolbar.commands,
                    })
                })
                .collect(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::shell::{BarPlace, Bars, SavedLayout, Toolbar, FLOAT_START};

    #[test]
    fn a_layout_with_a_moved_ribbon_and_toolbars_round_trips() {
        let layout = SavedLayout {
            bars: Bars {
                ribbon: BarPlace::Left,
                ribbon_at: (12., 34.),
                toolbars: vec![Toolbar {
                    name: "Build".into(),
                    place: BarPlace::Floating,
                    commands: vec!["Edit: Undo".into(), "Tool: Move".into()],
                    at: (400., 300.),
                }],
            },
            ..SavedLayout::default()
        };
        let text = super::super::layout_json(&layout).to_string();
        let read = super::super::read_layout(&serde_json::from_str(&text).unwrap());
        assert_eq!(read, layout);
    }

    /// Every settings file and named layout written before 0.3.2.
    #[test]
    fn a_layout_without_either_key_reads_as_the_ribbon_on_top() {
        let old = json!({
            "edges": [{"edge": "left", "size": 280.0, "groups": [{"panels": ["Explorer"], "active": 0}]}],
            "floating": [],
            "closed": [],
        });
        let read = super::super::read_layout(&old);
        assert_eq!(read.bars, Bars::default());
        assert_eq!(read.edges.len(), 1);
    }

    #[test]
    fn a_malformed_entry_is_left_out_and_an_unknown_place_is_top() {
        let read = super::read(&json!({
            "ribbon": {"place": "diagonal"},
            "toolbars": [
                {"place": "left", "commands": ["Edit: Undo"]},
                {"name": "Build", "place": "sideways", "commands": ["Edit: Undo", 7]},
                "not a toolbar",
            ],
        }));
        assert_eq!(read.ribbon, BarPlace::Top);
        assert_eq!(read.ribbon_at, FLOAT_START);
        assert_eq!(read.toolbars.len(), 1);
        assert_eq!(read.toolbars[0].place, BarPlace::Top);
        assert_eq!(read.toolbars[0].commands, ["Edit: Undo"]);
        assert_eq!(read.toolbars[0].at, FLOAT_START);
    }
}
