//! The asset cache the crowd opens from, so nothing is downloaded.

use std::path::Path;

pub const FIRST_ID: u64 = 900_000_000_000_200;
/// Meshes: 15 limbs, then hats.
pub const LIMBS: u64 = 15;
pub const HATS: u64 = 12;
pub const FACE: u64 = FIRST_ID + 100;
pub const SHIRT: u64 = FIRST_ID + 101;

/// The meshes and images the crowd wears, as a filled asset cache.
pub fn assets(ids: &Path) -> Result<(), String> {
    std::fs::create_dir_all(ids).map_err(|e| e.to_string())?;
    let write = |id: u64, bytes: Vec<u8>| {
        std::fs::write(ids.join(id.to_string()), bytes).map_err(|e| e.to_string())
    };
    for id in 0..LIMBS + HATS {
        write(FIRST_ID + id, ball(id as f32))?;
    }
    write(
        FACE,
        picture(64, 64, |x, y| {
            let eye = (y / 8 == 3) && (x / 8 == 2 || x / 8 == 5);
            let mouth = y / 8 == 5 && (2..6).contains(&(x / 8));
            [20, 20, 20, if eye || mouth { 255 } else { 0 }]
        })?,
    )?;
    write(
        SHIRT,
        picture(585, 559, |x, y| [(x / 3) as u8, (y / 3) as u8, 120, 255])?,
    )
}

fn picture(w: u32, h: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Result<Vec<u8>, String> {
    let pixels: Vec<u8> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .flat_map(|(x, y)| pixel(x, y))
        .collect();
    encode((w, h), &pixels)
}

pub fn encode((w, h): (u32, u32), pixels: &[u8]) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(pixels))
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// A lumpy ball, different per `seed`, as a `version 2.00` mesh.
fn ball(seed: f32) -> Vec<u8> {
    const N: u32 = 10;
    let mut bytes = b"version 2.00\n".to_vec();
    bytes.extend_from_slice(&12u16.to_le_bytes());
    bytes.extend_from_slice(&[36, 12]);
    bytes.extend_from_slice(&((N + 1) * (N + 1)).to_le_bytes());
    bytes.extend_from_slice(&(N * N * 2).to_le_bytes());
    for ring in 0..=N {
        for segment in 0..=N {
            let polar = ring as f32 / N as f32 * std::f32::consts::PI;
            let around = segment as f32 / N as f32 * std::f32::consts::TAU;
            let point = glam::vec3(
                polar.sin() * around.cos(),
                polar.cos(),
                polar.sin() * around.sin(),
            ) * (0.5 + 0.05 * (around * 3.0 + seed).sin());
            let normal = point.normalize_or(glam::Vec3::Y);
            for value in point
                .to_array()
                .iter()
                .chain(&normal.to_array())
                .chain(&[0.0; 3])
            {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
    for y in 0..N {
        for x in 0..N {
            let at = y * (N + 1) + x;
            for index in [at, at + 1, at + N + 2, at, at + N + 2, at + N + 1] {
                bytes.extend_from_slice(&index.to_le_bytes());
            }
        }
    }
    bytes
}
