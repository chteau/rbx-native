use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use rbx_terrain::Cell;

use super::meshing::{now, Meshing};
use super::*;

fn device() -> wgpu::Device {
    wgpu::Device::noop(&wgpu::DeviceDescriptor::default()).0
}

/// Flat ground, `side` chunks a side.
fn ground(side: i32, material: Material) -> VoxelGrid {
    let mut grid = VoxelGrid::new();
    for x in 0..side * CHUNK {
        for z in 0..side * CHUNK {
            grid.set([x, 0, z], Cell::full(material));
        }
    }
    grid.take_dirty();
    grid
}

/// How many indices each chunk draws.
fn drawn(made: Vec<(ChunkKey, Made)>) -> BTreeMap<ChunkKey, u32> {
    let count = |chunk: ChunkGpu| chunk.solid.map_or(0, |s| s.index_count);
    made.into_iter()
        .filter_map(|(key, made)| Some((key, count(made.chunk?))))
        .collect()
}

fn wait(meshing: &mut Meshing) -> Vec<(ChunkKey, Made)> {
    let started = Instant::now();
    let mut all = Vec::new();
    while meshing.is_pending() {
        assert!(started.elapsed() < Duration::from_secs(60), "never landed");
        all.extend(meshing.landed());
        std::thread::sleep(Duration::from_millis(1));
    }
    all
}

#[test]
fn chunks_made_in_the_background_are_the_ones_made_on_the_spot() {
    let (device, grid) = (device(), ground(4, Material::Grass));
    let keys = meshable_chunks(&grid);
    assert!(!Meshing::is_small(&keys));
    let mut meshing = Meshing::default();
    meshing.start(&device, (&grid, &Palette::default(), 4), &keys, Vec3::ZERO);
    let background = drawn(wait(&mut meshing));
    assert!(!background.is_empty());
    assert_eq!(
        background,
        drawn(now(&device, (&grid, &Palette::default(), 4), &keys))
    );
}

/// An edit made while a batch is under way wins over what the batch read
/// before it, whichever of the two ends first.
#[test]
fn a_newer_edit_is_never_undone_by_an_older_batch() {
    let (device, mut grid) = (device(), ground(4, Material::Grass));
    let keys = meshable_chunks(&grid);
    let mut meshing = Meshing::default();
    meshing.start(&device, (&grid, &Palette::default(), 4), &keys, Vec3::ZERO);

    // One chunk goes, made on the spot.
    let gone = ChunkKey { x: 1, y: 0, z: 1 };
    grid.replace_chunk(gone, None);
    let edited = grid.take_dirty();
    meshing.settle(&edited);
    let landed = wait(&mut meshing);
    assert!(landed.iter().all(|(key, _)| !edited.contains(key)));

    // And a second batch started over the first.
    let bare = VoxelGrid::new();
    meshing.start(&device, (&grid, &Palette::default(), 4), &keys, Vec3::ZERO);
    meshing.start(&device, (&bare, &Palette::default(), 4), &keys, Vec3::ZERO);
    assert_eq!(drawn(wait(&mut meshing)), BTreeMap::new());
}

/// A batch started over another also makes what the first still owed.
#[test]
fn a_second_batch_takes_over_what_the_first_owed() {
    let (device, mut grid) = (device(), ground(6, Material::Grass));
    let keys = meshable_chunks(&grid);
    let mut meshing = Meshing::default();
    meshing.start(&device, (&grid, &Palette::default(), 4), &keys, Vec3::ZERO);
    for x in 0..3 * CHUNK {
        for z in 0..3 * CHUNK {
            grid.set([x, 1, z], Cell::full(Material::Rock));
        }
    }
    let edited = grid.take_dirty();
    assert!(!Meshing::is_small(&edited));
    let mut shown = drawn(meshing.landed());
    meshing.start(
        &device,
        (&grid, &Palette::default(), 4),
        &edited,
        Vec3::ZERO,
    );
    shown.extend(drawn(wait(&mut meshing)));
    assert_eq!(
        shown,
        drawn(now(&device, (&grid, &Palette::default(), 4), &keys))
    );
}

#[test]
fn finishing_leaves_nothing_owed() {
    let (device, grid) = (device(), ground(4, Material::Grass));
    let keys = meshable_chunks(&grid);
    let mut meshing = Meshing::default();
    meshing.start(&device, (&grid, &Palette::default(), 4), &keys, Vec3::ZERO);
    let made = drawn(meshing.finish(&device, (&grid, &Palette::default(), 4)));
    assert!(!meshing.is_pending());
    assert_eq!(
        made,
        drawn(now(&device, (&grid, &Palette::default(), 4), &keys))
    );
}
