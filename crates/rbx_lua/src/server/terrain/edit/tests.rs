use rbx_dom::{Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::Runtime;

fn place() -> (WeakDom, rbx_dom::Ref) {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let terrain = dom.new_instance("Terrain", "Terrain", Some(workspace));
    (dom, terrain)
}

/// What one command bar run on `dom` prints.
fn run(bar: &mut Runtime, dom: &mut WeakDom, source: &str) -> Vec<String> {
    bar.start(source);
    bar.resume_in(dom).output.lines().to_vec()
}

#[test]
fn an_edit_follows_the_place_between_runs() {
    let (mut dom, terrain) = place();
    let mut bar = Runtime::lent(&mut dom, ReflectionDatabase::embedded()).unwrap();
    let fill = "workspace.Terrain:FillRegion(Region3.new(Vector3.zero, Vector3.one * 8), 4, Enum.Material.Rock) \
                print(workspace.Terrain:CountCells())";
    assert_eq!(run(&mut bar, &mut dom, fill), ["8"]);
    // An undo puts the old bytes back behind the bar's back.
    dom.set_property(
        terrain,
        "SmoothGrid",
        Variant::Unknown {
            type_id: 1,
            raw: Vec::new(),
        },
    )
    .unwrap();
    let count = "print(workspace.Terrain:CountCells())";
    assert_eq!(run(&mut bar, &mut dom, count), ["0"]);
}
