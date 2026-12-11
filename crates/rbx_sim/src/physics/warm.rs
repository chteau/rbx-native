//! Collision geometry worked out ahead of a run, on threads of its own: a
//! big map's mesh decompositions take seconds, and the thread that builds
//! the world (the editor's) would stall on them. The shapes land in
//! `mesh`'s process-wide caches, where building the world finds them.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::part::PartData;

/// Works out the collision shapes of the mesh parts and unions in `dom`'s
/// Workspace (in all of it with none, as in a character template), the
/// same ones building a world from it would. Stops between meshes once
/// `cancel` is set.
pub fn warm(dom: &WeakDom, cancel: &AtomicBool) {
    let db = ReflectionDatabase::shared();
    let roots: Vec<Ref> = match dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
    {
        Some(workspace) => vec![workspace],
        None => dom.root_refs().to_vec(),
    };
    // One job per mesh, so its decomposition is made once.
    let mut meshes: BTreeMap<String, Vec<Ref>> = BTreeMap::new();
    let mut stack = roots;
    while let Some(at) = stack.pop() {
        let Some(instance) = dom.get(at) else {
            continue;
        };
        stack.extend(instance.children());
        let class = instance.class();
        if class == "MeshPart" {
            if let Some(part) = PartData::read(db, instance) {
                meshes.entry(part.mesh_id).or_default().push(at);
            }
        } else if db.is_subclass_of(class, "PartOperation") {
            meshes.entry(format!("{at:?}")).or_default().push(at);
        }
    }
    let jobs: Vec<Vec<Ref>> = meshes.into_values().collect();
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get() / 2)
        .clamp(1, 4);
    std::thread::scope(|scope| {
        for _ in 0..threads.min(jobs.len()) {
            scope.spawn(|| {
                while !cancel.load(Ordering::Relaxed) {
                    let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        break;
                    };
                    for part in job.iter().filter_map(|r| dom.get(*r)) {
                        if let Some(part) = PartData::read(db, part) {
                            let _ = part.shape_collider();
                        }
                    }
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use rbx_dom::Variant;

    use super::*;
    use crate::physics::mesh::shape_made;
    use crate::{conformance, Peer, Session};

    fn props(n: usize) -> (WeakDom, Vec<Ref>) {
        let (dom, props) = conformance::prop_field(n);
        let (vertices, triangles) = conformance::rock();
        super::super::share_mesh(&props, vertices, triangles);
        (dom, props)
    }

    fn made(dom: &WeakDom, props: &[Ref]) -> Vec<bool> {
        let db = ReflectionDatabase::shared();
        props
            .iter()
            .map(|p| shape_made(&PartData::read(db, dom.get(*p).unwrap()).unwrap()))
            .collect()
    }

    fn settle(dom: WeakDom, props: &[Ref]) -> Vec<String> {
        let mut session = Session::new(dom).unwrap();
        session.start();
        for _ in 0..60 {
            session.step();
        }
        let dom = session.sim(Peer::Server).unwrap().dom();
        props
            .iter()
            .map(|p| format!("{:?}", dom.get(*p).unwrap().properties().get("CFrame")))
            .collect()
    }

    #[test]
    fn shapes_made_on_another_thread_are_the_ones_the_run_finds() {
        let (dom, props) = props(4);
        assert_eq!(made(&dom, &props), [false; 4]);
        std::thread::scope(|s| {
            s.spawn(|| warm(&dom, &AtomicBool::new(false)));
        });
        assert_eq!(made(&dom, &props), [true; 4]);
    }

    #[test]
    fn a_cancelled_warm_makes_nothing() {
        let (dom, props) = props(4);
        warm(&dom, &AtomicBool::new(true));
        assert_eq!(made(&dom, &props), [false; 4]);
    }

    #[test]
    fn a_warmed_run_plays_as_a_cold_one() {
        let (cold, cold_props) = props(9);
        let (warmed, warmed_props) = props(9);
        warm(&warmed, &AtomicBool::new(false));
        let cold = settle(cold, &cold_props);
        assert!(!cold.is_empty());
        assert_eq!(settle(warmed, &warmed_props), cold);
    }

    #[test]
    fn what_has_no_shape_to_make_is_left_to_the_run() {
        let mut dom = conformance::bare_place();
        let workspace = dom.root_refs()[0];
        assert_eq!(dom.get(workspace).unwrap().class(), "Workspace");
        let mesh = dom.new_instance("MeshPart", "Missing", Some(workspace));
        let _ = dom.set_property(mesh, "MeshId", Variant::String("rbxassetid://1".into()));
        dom.new_instance("UnionOperation", "Empty", Some(workspace));
        warm(&dom, &AtomicBool::new(false));
        let mut session = Session::new(dom).unwrap();
        session.start();
        session.step();
    }
}
