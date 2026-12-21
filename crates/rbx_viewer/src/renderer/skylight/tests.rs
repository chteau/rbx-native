use glam::Mat4;
use rbx_reflection::ReflectionDatabase;

use super::*;

fn spawn() -> Part {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/tests/TestPlace.rbxl");
    let dom = rbx_binary::deserialize(&std::fs::read(path).expect("fixture")).expect("parses");
    let scene = Scene::from_dom(&dom, &ReflectionDatabase::embedded()).expect("scene");
    *scene
        .parts()
        .iter()
        .find(|part| blocker(part).is_some() && part.placement().size.max_element() < 100.0)
        .expect("a small part that blocks light")
}

// A part moving about a few thousand studs off, out past the grid, can
// change none of its voxels: no refill for it. One moving inside does.
#[test]
fn only_a_part_moving_inside_the_grid_refills_it() {
    let Some((device, queue)) = crate::gpu::for_tests() else {
        return;
    };
    let empty =
        Scene::from_dom(&rbx_dom::WeakDom::new(), &ReflectionDatabase::embedded()).expect("scene");
    let mut grid = SkyGrid::new(&device, &empty);
    grid.update(&queue, Vec3::ZERO, Vec3::Y, None);

    let mut far = spawn();
    far.transform = Mat4::from_translation(Vec3::new(5000.0, 0.0, 0.0));
    grid.sync(&far);
    far.transform = Mat4::from_translation(Vec3::new(5000.0, 10.0, 0.0));
    grid.sync(&far);
    grid.remove(far.id);
    assert!(!grid.stale);

    let mut near = far;
    near.transform = Mat4::from_translation(Vec3::new(0.0, 10.0, 0.0));
    grid.sync(&near);
    assert!(grid.stale);
}

// A part moved inside the grid is refilled for on a thread of its own:
// the frame that starts it goes on with the old grid, and a later one
// takes the new.
#[test]
fn a_refill_lands_on_a_later_frame() {
    let Some((device, queue)) = crate::gpu::for_tests() else {
        return;
    };
    let empty =
        Scene::from_dom(&rbx_dom::WeakDom::new(), &ReflectionDatabase::embedded()).expect("scene");
    let mut grid = SkyGrid::new(&device, &empty);
    grid.update(&queue, Vec3::ZERO, Vec3::Y, None);
    let before = grid.sky.clone();

    let mut roof = spawn();
    roof.transform = Mat4::from_translation(Vec3::new(0.0, 20.0, 0.0));
    grid.sync(&roof);
    grid.last_fill = None;
    grid.update(&queue, Vec3::ZERO, Vec3::Y, None);
    assert!(grid.job.is_some(), "the refill runs off the frame");
    assert_eq!(grid.sky, before, "and the frame keeps the old grid");

    let waited = std::time::Instant::now();
    while grid.job.is_some() && waited.elapsed().as_secs() < 30 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        grid.update(&queue, Vec3::ZERO, Vec3::Y, None);
    }
    assert_ne!(grid.sky, before, "the roof shades the grid once it lands");
}

// A renderer rebuilt for a garment or a landed asset, with the same
// blockers, keeps the grid it had: no fill at all, on any thread.
#[test]
fn a_rebuild_with_the_same_blockers_keeps_the_grid() {
    let Some((device, queue)) = crate::gpu::for_tests() else {
        return;
    };
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/tests/TestPlace.rbxl");
    let dom = rbx_binary::deserialize(&std::fs::read(path).expect("fixture")).expect("parses");
    let scene = Scene::from_dom(&dom, &ReflectionDatabase::embedded()).expect("scene");
    let mut grid = SkyGrid::new(&device, &scene);
    grid.update(&queue, Vec3::ZERO, Vec3::Y, None);
    let placed = grid.placed;
    assert!(placed.is_some());

    grid.rebuild(&scene);
    assert_eq!(grid.placed, placed, "the old grid stays placed");
    assert!(!grid.stale, "and nothing is owed a refill");
    grid.update(&queue, Vec3::ZERO, Vec3::Y, None);
    assert!(grid.job.is_none());
}

// A part that keeps moving, a walking character's limb, costs one refill
// to leave the grid, then none while it moves, and one to come back once
// it has kept still.
#[test]
fn a_moving_part_is_left_out_until_it_settles() {
    let Some((device, queue)) = crate::gpu::for_tests() else {
        return;
    };
    let empty =
        Scene::from_dom(&rbx_dom::WeakDom::new(), &ReflectionDatabase::embedded()).expect("scene");
    let mut grid = SkyGrid::new(&device, &empty);
    grid.update(&queue, Vec3::ZERO, Vec3::Y, None);

    let mut limb = spawn();
    let mut step = |grid: &mut SkyGrid, y: f32| {
        limb.transform = Mat4::from_translation(Vec3::new(0.0, y, 0.0));
        grid.sync(&limb);
        let stale = grid.stale;
        grid.stale = false;
        stale
    };
    assert!(step(&mut grid, 10.0), "a first change refills");
    assert!(step(&mut grid, 11.0), "a second one leaves the grid");
    assert!(grid.overlapping(grid.placed.unwrap().0).is_empty());
    assert!(!step(&mut grid, 12.0), "and moving on costs nothing");
    assert!(!step(&mut grid, 13.0));

    let id = limb.id;
    let long_ago = Instant::now() - SETTLE;
    grid.moving.insert(id, (long_ago, true));
    grid.settle(Instant::now());
    assert!(grid.stale, "kept still, it comes back");
    assert_eq!(grid.overlapping(grid.placed.unwrap().0).len(), 1);
}
