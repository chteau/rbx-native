use rbx_animation::motion::Motion;

use super::*;

/// Two parts and a joint, on their own in a folder beside a wall.
fn arm() -> (WeakDom, Ref, Rig) {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    dom.new_instance("Part", "Wall", Some(workspace));
    let model = dom.new_instance("Model", "Arm", Some(workspace));
    let mut part = |name: &str, y: f32| {
        let part = dom.new_instance("Part", name, Some(model));
        let size = Vector3Data {
            x: 1.0,
            y: 4.0,
            z: 1.0,
        };
        let at = Frame::at(Vec3::new(5.0, y, 0.0)).to_data();
        dom.set_property(part, "size", Variant::Vector3(size))
            .unwrap();
        dom.set_property(part, "CFrame", Variant::CFrame(at))
            .unwrap();
        part
    };
    let (low, high) = (part("Base", 2.0), part("Arm", 6.0));
    let motor = dom.new_instance("Motor6D", "Arm", Some(low));
    let up = |y: f32| Variant::CFrame(Frame::at(Vec3::new(0.0, y, 0.0)).to_data());
    for (name, value) in [
        ("Part0", Variant::Ref(low)),
        ("Part1", Variant::Ref(high)),
        ("C0", up(2.0)),
        ("C1", up(-2.0)),
    ] {
        dom.set_property(motor, name, value).unwrap();
    }
    let rig = Rig::read(&dom, model);
    (dom, model, rig)
}

fn swing(dom: &WeakDom, rig: &Rig) -> Clip {
    let motion =
        r#"{"poses":[{"at":0,"bones":{"Arm":[0,0,0]}},{"at":1,"bones":{"Arm":[90,0,0]}}]}"#;
    let body = Body::new(rig, sizes(dom, rig));
    let made = Motion::parse(motion).unwrap().make("Swing", &body);
    made.unwrap().clip
}

#[test]
fn the_rig_stands_alone_with_room_for_every_pose() {
    let (dom, model, rig) = arm();
    let clip = swing(&dom, &rig);
    let of = |times: &[f32]| stage(&dom, model, &rig, Some(&clip), times, views(None).unwrap());
    let (still, swung) = (of(&[0.0]).unwrap(), of(&[0.0, 1.0]).unwrap());
    assert!(swung.high.z - swung.low.z > still.high.z - still.low.z + 2.0);
    let workspace = swung.dom.root_refs()[0];
    let names = swung.dom.get(workspace).unwrap().children().iter();
    let names = names.map(|r| swung.dom.get(*r).unwrap().name().to_owned());
    assert_eq!(names.collect::<Vec<_>>(), ["Arm", "Floor"]);
}

#[test]
fn a_wrong_view_names_the_right_ones() {
    assert_eq!(views(Some("top")).unwrap().len(), 1);
    assert!(views(Some("left")).unwrap_err().contains("three-quarter"));
}

#[test]
fn each_moment_is_a_different_picture() {
    let (dom, model, rig) = arm();
    let clip = swing(&dom, &rig);
    let one = |time: f32| {
        // Framed for both, so only the arm can make the difference.
        let mut film = stage(&dom, model, &rig, Some(&clip), &[0.0, 1.0], vec![VIEWS[0]]).unwrap();
        film.times = vec![time];
        run(film)
    };
    let first = match one(0.0) {
        Err(err) if crate::shell::mcp::no_gpu(&err) => return,
        answer => answer.unwrap(),
    };
    let last = one(1.0).unwrap();
    assert!(first[0]["text"].as_str().unwrap().contains("at 0.00 s"));
    assert_eq!(first[1]["type"], "image");
    assert_ne!(first[1]["data"], last[1]["data"]);
}
