//! A landing joined for the parts it reaches leaves the picture a whole
//! resolve would.

use rbx_dom::{Change, Instance, Ref, WeakDom};

use super::tests::{draws_mesh, mesh_part, noop_headless, settle, Triangles};
use super::*;

fn crowd(parts: std::ops::Range<u32>) -> WeakDom {
    let mut dom = WeakDom::new();
    dom.insert(Instance::new(Ref::new(1), "Workspace", "Workspace"));
    dom.set_parent(Ref::new(1), None);
    for referent in parts {
        dom.insert(mesh_part(referent, 100 + referent));
        dom.set_parent(Ref::new(referent), Some(Ref::new(1)));
    }
    dom
}

fn opened(dom: &WeakDom) -> Headless {
    let mut headless = noop_headless();
    headless.toggles.textures = true;
    headless.resident = Resident::fed_by(std::sync::Arc::new(Triangles));
    headless.reload(dom).expect("reloads");
    settle(&mut headless);
    headless
}

/// What every mesh part is drawn as, whatever order they stand in.
fn drawn(headless: &Headless) -> Vec<String> {
    let resolved = headless.loaded.scene().resolved_file_meshes();
    let mut all: Vec<String> = (resolved.instances.iter())
        .map(|i| {
            let held = resolved.meshes.contains_key(&i.mesh);
            format!(
                "{:?} {:?} {held} {:?} {:?} {:?}",
                i.referent, i.mesh, i.texture, i.model, i.color
            )
        })
        .collect();
    all.sort();
    all
}

#[test]
fn a_part_whose_mesh_lands_is_joined_as_a_whole_resolve_would() {
    let mut dom = crowd(2..12);
    let mut headless = opened(&dom);
    dom.insert(mesh_part(20, 500));
    dom.set_parent(Ref::new(20), Some(Ref::new(1)));
    headless
        .apply_changes(&dom, &[Change::Added(Ref::new(20))])
        .expect("patches");
    settle(&mut headless);
    assert!(draws_mesh(&headless, 20));
    assert_eq!(drawn(&headless), drawn(&opened(&dom)));
}

#[test]
fn a_landing_is_joined_without_a_whole_swap_in() {
    let dom = crowd(2..12);
    let mut headless = opened(&dom);
    let mesh = rbx_assets::AssetRef::parse("rbxassetid://105").expect("parses");
    assert!(headless.join(&[mesh]));
    assert_eq!(drawn(&headless), drawn(&opened(&dom)));
}

#[test]
fn meshes_of_parts_that_left_are_let_go() {
    let mut dom = crowd(2..5);
    let mut headless = opened(&dom);
    let mut added = Vec::new();
    for referent in 1000..1200 {
        dom.insert(mesh_part(referent, referent));
        dom.set_parent(Ref::new(referent), Some(Ref::new(1)));
        added.push(Ref::new(referent));
    }
    let changes: Vec<Change> = added.iter().map(|&r| Change::Added(r)).collect();
    headless.apply_changes(&dom, &changes).expect("patches");
    settle(&mut headless);
    for &gone in &added {
        dom.remove(gone);
    }
    let changes: Vec<Change> = added.iter().map(|&r| Change::Removed(r)).collect();
    headless.apply_changes(&dom, &changes).expect("patches");
    headless.meshes_kept = 0;
    assert!(headless.join(&[]));
    let held = &headless.loaded.scene().resolved_file_meshes().meshes;
    assert_eq!(held.len(), 3);
    assert_eq!(drawn(&headless), drawn(&opened(&dom)));
}
