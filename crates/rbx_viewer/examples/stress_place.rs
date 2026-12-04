//! Writes a synthetic heavy place for profiling: a dense ground mesh under a
//! few thousand `MeshPart`s, grouped in `Model`s the way a detailed map is,
//! drawing a couple of dozen dense rock meshes between them. The meshes go
//! straight into an asset cache next to the place, so the place opens with
//! no network at all:
//!
//! ```sh
//! cargo run --release --example stress_place -p rbx_viewer -- target/stress
//! XDG_CACHE_HOME=target/stress/cache ./scripts/bench.sh --fixture target/stress/stress.rbxl
//! ```
//!
//! The asset ids are made up, far past any real one, so nothing here names or
//! fetches anybody's asset.

use std::f32::consts::TAU;
use std::path::PathBuf;

use rbx_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};

/// Distinct rock meshes, and the triangles each is made of (rings × segments × 2).
const ROCKS: u64 = 24;
const RINGS: u32 = 48;
const SEGMENTS: u32 = 48;
/// The ground: a `GROUND`×`GROUND` grid of quads.
const GROUND: u32 = 120;
/// Models on a square grid, each holding `PER_MODEL` rocks.
const MODELS_PER_SIDE: u32 = 20;
const PER_MODEL: u32 = 5;
const SPACING: f32 = 24.0;
const FIRST_ID: u64 = 900_000_000_000_000;

fn main() -> Result<(), String> {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: stress_place <out dir>")?,
    );
    let ids = out.join("cache/rbx-native/assets/ids");
    std::fs::create_dir_all(&ids).map_err(|e| e.to_string())?;
    for rock in 0..ROCKS {
        std::fs::write(ids.join((FIRST_ID + rock).to_string()), rock_mesh(rock))
            .map_err(|e| e.to_string())?;
    }
    std::fs::write(ids.join((FIRST_ID + ROCKS).to_string()), ground_mesh())
        .map_err(|e| e.to_string())?;

    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    dom.new_instance("Lighting", "Lighting", None);
    let span = MODELS_PER_SIDE as f32 * SPACING;
    mesh_part(
        &mut dom,
        workspace,
        FIRST_ID + ROCKS,
        [span, 8.0, span],
        [0.0, -4.0, 0.0],
        [90, 140, 70],
    );
    let map = dom.new_instance("Folder", "Map", Some(workspace));
    let mut n = 0u64;
    for gz in 0..MODELS_PER_SIDE {
        for gx in 0..MODELS_PER_SIDE {
            let model = dom.new_instance("Model", "Rocks", Some(map));
            let centre = [
                (gx as f32 + 0.5) * SPACING - span / 2.0,
                (gz as f32 + 0.5) * SPACING - span / 2.0,
            ];
            for k in 0..PER_MODEL {
                n += 1;
                let angle = k as f32 * TAU / PER_MODEL as f32 + n as f32;
                let size = 3.0 + (n % 7) as f32;
                let position = [
                    centre[0] + angle.cos() * 7.0,
                    size / 2.0,
                    centre[1] + angle.sin() * 7.0,
                ];
                let grey = 110 + (n % 60) as u8;
                mesh_part(
                    &mut dom,
                    model,
                    FIRST_ID + n % ROCKS,
                    [size, size * 0.8, size * 1.1],
                    position,
                    [grey, grey, grey - 10],
                );
            }
        }
    }

    let place = out.join("stress.rbxl");
    let bytes = rbx_binary::serialize(&dom).map_err(|e| e.to_string())?;
    std::fs::write(&place, bytes).map_err(|e| e.to_string())?;
    println!(
        "wrote {} ({n} rocks over a {GROUND}x{GROUND} ground)",
        place.display()
    );
    Ok(())
}

fn mesh_part(
    dom: &mut WeakDom,
    parent: Ref,
    id: u64,
    size: [f32; 3],
    at: [f32; 3],
    [r, g, b]: [u8; 3],
) {
    let part = dom.new_instance("MeshPart", "MeshPart", Some(parent));
    let vector = |[x, y, z]: [f32; 3]| Variant::Vector3(Vector3Data { x, y, z });
    let cframe = CFrameData {
        position: Vector3Data {
            x: at[0],
            y: at[1],
            z: at[2],
        },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };
    for (name, value) in [
        ("Anchored", Variant::Bool(true)),
        ("MeshId", Variant::String(format!("rbxassetid://{id}"))),
        ("size", vector(size)),
        ("CFrame", Variant::CFrame(cframe)),
        ("Color3uint8", Variant::Color3uint8 { r, g, b }),
    ] {
        dom.set_property(part, name, value)
            .expect("the part was just made");
    }
}

/// A lumpy sphere, different per `seed`, as a `version 2.00` mesh.
fn rock_mesh(seed: u64) -> Vec<u8> {
    let s = seed as f32;
    let mut points = Vec::new();
    for ring in 0..=RINGS {
        let polar = ring as f32 / RINGS as f32 * TAU / 2.0;
        for segment in 0..=SEGMENTS {
            let around = segment as f32 / SEGMENTS as f32 * TAU;
            let lump = 1.0 + 0.15 * (around * 3.0 + s).sin() * (polar * 4.0 + s * 0.5).cos();
            points.push([
                polar.sin() * around.cos() * lump,
                polar.cos() * lump,
                polar.sin() * around.sin() * lump,
            ]);
        }
    }
    v2_mesh(&points, &grid_indices(SEGMENTS, RINGS))
}

/// Rolling hills, as a `version 2.00` mesh.
fn ground_mesh() -> Vec<u8> {
    let mut points = Vec::new();
    for z in 0..=GROUND {
        for x in 0..=GROUND {
            let (u, v) = (x as f32 / GROUND as f32, z as f32 / GROUND as f32);
            points.push([u - 0.5, 0.5 * (u * 9.0).sin() * (v * 7.0).cos(), v - 0.5]);
        }
    }
    v2_mesh(&points, &grid_indices(GROUND, GROUND))
}

/// Two triangles per cell of a `columns`×`rows` grid of `(columns + 1)`-wide rows of points.
fn grid_indices(columns: u32, rows: u32) -> Vec<u32> {
    let at = |x: u32, y: u32| y * (columns + 1) + x;
    let mut indices = Vec::new();
    for y in 0..rows {
        for x in 0..columns {
            indices.extend([at(x, y), at(x + 1, y), at(x + 1, y + 1)]);
            indices.extend([at(x, y), at(x + 1, y + 1), at(x, y + 1)]);
        }
    }
    indices
}

/// `version 2.00`: a 12-byte header, 36-byte vertices (position, normal,
/// uv and a w), 12-byte faces.
fn v2_mesh(points: &[[f32; 3]], indices: &[u32]) -> Vec<u8> {
    let mut bytes = b"version 2.00\n".to_vec();
    bytes.extend_from_slice(&12u16.to_le_bytes());
    bytes.extend_from_slice(&[36, 12]);
    bytes.extend_from_slice(&(points.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(indices.len() as u32 / 3).to_le_bytes());
    for point in points {
        let normal = glam::Vec3::from(*point).normalize_or(glam::Vec3::Y);
        for value in point.iter().chain(&normal.to_array()).chain(&[0.0; 3]) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    for index in indices {
        bytes.extend_from_slice(&index.to_le_bytes());
    }
    bytes
}
