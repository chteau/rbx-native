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
fn both_looks_have_the_parts_and_joints_scripts_count_on() {
    for look in Look::ALL {
        for r15 in [true, false] {
            let dom = character(look, r15);
            let made = named(&dom);
            let (parts, joints): (Vec<_>, Vec<_>) = match r15 {
                true => (
                    rig::R15.iter().map(|p| p.name).collect(),
                    rig::R15_JOINTS.iter().map(|j| j.name).collect(),
                ),
                false => (
                    rig::R6.iter().map(|p| p.name).collect(),
                    rig::R6_JOINTS.iter().map(|j| j.name).collect(),
                ),
            };
            let moods = usize::from(look == Look::RbxNative || r15);
            let all: Vec<_> = made.keys().filter(|name| *name == "mood").collect();
            assert_eq!(all.len(), moods, "{look}, R15 {r15}");
            let rest = ["Humanoid", "Animator", "Animate", "Health", "Body Colors"];
            for name in parts.into_iter().chain(joints).chain(rest) {
                assert!(made.contains_key(name), "{look}, R15 {r15}: no {name}");
            }
        }
    }
}

/// Every joint holds its parts exactly where they stand, so the first frame
/// of a game moves nothing.
#[test]
fn joints_agree_with_the_standing_parts() {
    for r15 in [true, false] {
        let dom = character(Look::RbxNative, r15);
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
fn every_file_the_character_names_is_there_and_small() {
    let mut total = 0;
    for r15 in [true, false] {
        let dom = character(Look::RbxNative, r15);
        let mut triangles = 0;
        for at in named(&dom).into_values() {
            for (key, value) in dom.get(at).unwrap().properties() {
                let Variant::Content(Content::Uri(uri)) = value else {
                    continue;
                };
                let path = uri.strip_prefix("rbxasset://rbxnative/").unwrap();
                if key == "MeshId" {
                    let bytes = file(path).unwrap_or_else(|| panic!("no {path}"));
                    let mesh = rbx_mesh::parse_skinned(&bytes).unwrap();
                    triangles += mesh.indices.len() / 3;
                    total += bytes.len();
                } else if key == "AnimationId" {
                    assert!(crate::motion::file(path).is_some(), "no {path}");
                }
            }
        }
        assert!(
            (3_000..12_000).contains(&triangles),
            "{triangles} triangles"
        );
    }
    assert!(total < 900_000, "{total} bytes");
}
