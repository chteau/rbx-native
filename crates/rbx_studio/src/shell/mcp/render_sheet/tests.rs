use rbx_dom::{CFrameData, Instance, Variant, Vector3Data};

use super::*;

fn place() -> (WeakDom, Ref) {
    let mut dom = WeakDom::new();
    let workspace = Ref::new(1);
    dom.insert(Instance::new(workspace, "Workspace", "Workspace"));
    dom.insert(Instance::new(Ref::new(2), "ServerStorage", "ServerStorage"));
    let crate_model = dom.new_instance("Model", "Crate", Some(Ref::new(2)));
    let part = dom.new_instance("Part", "Box", Some(crate_model));
    let size = Vector3Data {
        x: 4.0,
        y: 2.0,
        z: 6.0,
    };
    dom.set_property(part, "size", Variant::Vector3(size))
        .unwrap();
    let at = CFrameData {
        position: Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };
    dom.set_property(part, "CFrame", Variant::CFrame(at))
        .unwrap();
    dom.new_instance("Part", "InTheWay", Some(workspace));
    (dom, crate_model)
}

/// A model kept in storage is drawn too, and nothing else is.
#[test]
fn a_stored_model_stands_alone_in_the_copy() {
    let (dom, model) = place();
    assert_eq!(find(&dom, "game.ServerStorage.Crate"), Some(model));
    assert_eq!(find(&dom, "ServerStorage.Barrel"), None);
    let (copy, centre, size) = alone(&dom, model).unwrap();
    assert_eq!((centre, size), (Vec3::ZERO, Vec3::new(4.0, 2.0, 6.0)));
    assert_eq!(copy.get(Ref::new(1)).unwrap().children(), [model]);
    assert_eq!(dom.get(Ref::new(1)).unwrap().children().len(), 1);
}

#[test]
fn six_sides_come_back_with_the_size() {
    let (dom, model) = place();
    let (copy, centre, size) = alone(&dom, model).unwrap();
    let answer = match run(&copy, model, "ServerStorage.Crate", centre, size) {
        Err(err) if crate::shell::mcp::no_gpu(&err) => return,
        answer => answer.unwrap(),
    };
    let text = answer[0]["text"].as_str().unwrap();
    assert!(text.contains("4.00 x 2.00 x 6.00 studs"), "{text}");
    assert_eq!(answer[1]["type"], "image");
}

#[test]
fn an_empty_folder_is_refused() {
    let (mut dom, _) = place();
    dom.new_instance("Folder", "Nothing", Some(Ref::new(1)));
    assert!(begin(&dom, "Workspace.Nothing").is_err());
}
