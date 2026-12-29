//! Collision geometry worked out ahead of a run, on threads of its own: a
//! big map's mesh decompositions take seconds, and the thread that builds
//! the world (the editor's) would stall on them. The shapes land in
//! `mesh`'s process-wide caches, where building the world finds them.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use rbx_dom::{Instance, Ref, WeakDom};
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

/// Shapes being worked out while the run goes on. Dropped, it stops at the
/// next mesh.
pub struct Warming(Arc<AtomicBool>);

impl Drop for Warming {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Starts on the shapes of everything `dom` keeps outside Workspace, on
/// threads of its own: the cars and props scripts clone in while the game
/// plays, whose decompositions would each hold up the step that parents
/// them. What isn't ready by then, that step works out itself, the same.
pub fn warm_storages(dom: &WeakDom) -> Warming {
    let cancel = Arc::new(AtomicBool::new(false));
    let workspace = |r: &Ref| dom.get(*r).is_some_and(|i| i.class() == "Workspace");
    let roots = dom.root_refs().iter().copied().filter(|r| !workspace(r));
    let jobs = Arc::new(shaped(dom, roots.collect()));
    let next = Arc::new(AtomicUsize::new(0));
    // Few, as the run and the renderer want the cores more.
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get() / 4)
        .clamp(1, 2);
    for _ in 0..threads.min(jobs.len()) {
        let (jobs, next, cancel) = (jobs.clone(), next.clone(), cancel.clone());
        // One that won't start leaves its share to the other, or the run.
        let _ = std::thread::Builder::new()
            .name("collision-warm".to_owned())
            .spawn(move || {
                let db = ReflectionDatabase::shared();
                while !cancel.load(Ordering::Relaxed) {
                    let Some(instance) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        break;
                    };
                    warm_one(db, instance);
                }
            });
    }
    Warming(cancel)
}

/// The shapes of a model about to be copied into the game (a character just
/// built), on the thread that made it.
pub(crate) fn warm_model(dom: &WeakDom) {
    let db = ReflectionDatabase::shared();
    for instance in shaped(dom, dom.root_refs().to_vec()) {
        warm_one(db, &instance);
    }
}

/// The mesh parts and unions under `roots`, one for each mesh and size.
fn shaped(dom: &WeakDom, roots: Vec<Ref>) -> Vec<Instance> {
    let db = ReflectionDatabase::shared();
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    let mut stack = roots;
    while let Some(at) = stack.pop() {
        let Some(instance) = dom.get(at) else {
            continue;
        };
        stack.extend(instance.children());
        let class = instance.class();
        if class == "MeshPart" {
            let Some(part) = PartData::read(db, instance) else {
                continue;
            };
            let size = [part.size.x, part.size.y, part.size.z].map(f32::to_bits);
            if !seen.insert((part.mesh_id, size, part.fidelity)) {
                continue;
            }
        } else if !db.is_subclass_of(class, "PartOperation") {
            continue;
        }
        found.push(instance.clone());
    }
    found
}

fn warm_one(db: &ReflectionDatabase, instance: &Instance) {
    super::mesh::unremembered(|| {
        if let Some(part) = PartData::read(db, instance) {
            super::mesh::warm(&part, instance);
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

    /// Whether the shape of a union is made, whatever other DOM has a part
    /// by the same `Ref`.
    fn ready(dom: &WeakDom, union: Ref) -> bool {
        let instance = dom.get(union).unwrap();
        let db = ReflectionDatabase::shared();
        let part = super::super::mesh::unremembered(|| PartData::read(db, instance)).unwrap();
        crate::physics::mesh::carved_made(&part, instance)
    }

    /// A union kept in ServerStorage, carved here (so with no convex
    /// pieces of its own to collide with), and a copy a script would place.
    fn stored_union(dom: &mut WeakDom, width: f32) -> (Ref, Ref) {
        use rbx_lua::csg::{build, combine, Fidelity, Flavor, Operation};
        let db = ReflectionDatabase::shared();
        let mut block = |x: f32, y: f32| {
            let part = dom.new_instance("Part", "Part", None);
            for (name, [x, y, z]) in [("Size", [width, 1.0, 1.0]), ("Position", [x, y, 0.0])] {
                let at = rbx_dom::Vector3Data { x, y, z };
                let value = match name {
                    "Position" => Variant::CFrame(rbx_dom::CFrameData {
                        position: at,
                        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
                    }),
                    _ => Variant::Vector3(at),
                };
                let name = if name == "Position" { "CFrame" } else { name };
                dom.set_property(part, name, value).unwrap();
            }
            part
        };
        let (a, b) = (block(0.0, 0.0), block(0.5, 0.5));
        let solid = combine(dom, db, Operation::Union, a, &[b]).unwrap();
        let made = build(
            dom,
            db,
            Operation::Union,
            Flavor::Part,
            a,
            &[b],
            solid,
            false,
            Fidelity::Default,
        );
        let union = made[0].referent;
        let properties = dom.get_mut(union).unwrap().properties_mut();
        properties.remove("PhysicalConfigData");
        let properties = properties.clone();
        let copy = dom.new_instance("UnionOperation", "Copy", None);
        *dom.get_mut(copy).unwrap().properties_mut() = properties;
        dom.remove(a);
        dom.remove(b);
        (union, copy)
    }

    #[test]
    fn what_the_storages_keep_is_ready_for_the_copies_a_script_places() {
        let mut dom = conformance::bare_place();
        let (_, copy) = stored_union(&mut dom, 3.7);
        assert!(!ready(&dom, copy));
        // The copy isn't in the place yet: only the kept one is warmed.
        let mut place = dom.clone();
        place.remove(copy);
        let warming = warm_storages(&place);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !ready(&dom, copy) && std::time::Instant::now() < until {
            std::thread::yield_now();
        }
        assert!(ready(&dom, copy));
        drop(warming);
    }

    #[test]
    fn a_built_character_comes_with_its_shapes() {
        struct Dresser(std::sync::Mutex<Option<WeakDom>>);
        impl crate::players::Avatars for Dresser {
            fn description(&self, _: i64) -> Result<WeakDom, String> {
                Err("none".to_owned())
            }
            fn character(&self, _: &WeakDom, _: bool) -> Result<WeakDom, String> {
                self.0.lock().unwrap().take().ok_or("built once".to_owned())
            }
        }
        let mut hat = WeakDom::new();
        let (_, copy) = stored_union(&mut hat, 4.3);
        let mut built = hat.clone();
        built.remove(copy);
        let mut dom = WeakDom::new();
        let description = dom.new_instance("HumanoidDescription", "Look", None);
        let mut players = crate::players::Players::default();
        players.avatars = Some(Arc::new(Dresser(std::sync::Mutex::new(Some(built)))));
        assert!(!ready(&hat, copy));
        while players.dressed(&dom, description, false).unwrap().is_none() {
            std::thread::yield_now();
        }
        assert!(ready(&hat, copy));
    }
}
