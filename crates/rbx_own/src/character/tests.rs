use std::collections::HashMap;

use rbx_dom::{Content, Ref, Variant, WeakDom};

use super::*;

fn named(dom: &WeakDom) -> HashMap<String, Ref> {
    let mut all = HashMap::new();
    let mut stack = dom.root_refs().to_vec();
    while let Some(at) = stack.pop() {
        let instance = dom.get(at).unwrap();
        if instance.class() != "Attachment" {
            all.insert(instance.name().to_owned(), at);
        }
        stack.extend(instance.children());
    }
    all
}

#[test]
fn both_rigs_have_the_parts_and_joints_scripts_count_on() {
    for body in Body::ALL {
        let dom = character(body);
        let made = named(&dom);
        let (parts, joints): (Vec<_>, Vec<_>) = match body != Body::R6 {
            true => (
                rig::R15.iter().map(|p| p.name).collect(),
                rig::R15_JOINTS.iter().map(|j| j.name).collect(),
            ),
            false => (
                rig::R6.iter().map(|p| p.name).collect(),
                rig::R6_JOINTS.iter().map(|j| j.name).collect(),
            ),
        };
        let rest = [
            "Humanoid",
            "Animator",
            "Animate",
            "Health",
            "Body Colors",
            "face",
        ];
        for name in parts.into_iter().chain(joints).chain(rest) {
            assert!(made.contains_key(name), "{body:?}: no {name}");
        }
    }
}

/// Every joint holds its parts exactly where they stand, so the first frame
/// of a game moves nothing.
#[test]
fn joints_agree_with_the_standing_parts() {
    for body in Body::ALL {
        let dom = character(body);
        let get = |at: Ref, key: &str| dom.get(at).unwrap().properties()[key].clone();
        let frame = |at: Ref, key: &str| match get(at, key) {
            Variant::CFrame(data) => rbx_animation::Frame::from_data(&data),
            other => panic!("{other:?}"),
        };
        let part = |at: Ref, key: &str| match get(at, key) {
            Variant::Ref(part) => part,
            other => panic!("{other:?}"),
        };
        for (name, at) in named(&dom) {
            if !["Motor6D", "Weld"].contains(&dom.get(at).unwrap().class()) {
                continue;
            }
            let here = frame(part(at, "Part0"), "CFrame").mul(&frame(at, "C0"));
            let there = frame(part(at, "Part1"), "CFrame").mul(&frame(at, "C1"));
            assert!(here.approx_eq(&there, 1e-3), "{name}: {here:?} {there:?}");
        }
    }
}

#[test]
fn every_file_the_character_names_is_there() {
    for body in Body::ALL {
        let dom = character(body);
        for at in named(&dom).into_values() {
            for value in dom.get(at).unwrap().properties().values() {
                let Variant::Content(Content::Uri(uri)) = value else {
                    continue;
                };
                let reference = rbx_assets::AssetRef::parse(uri).unwrap();
                assert!(crate::bytes(&reference).is_some(), "no {uri}");
            }
        }
    }
}
