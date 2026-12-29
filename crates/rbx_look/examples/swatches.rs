//! Draws our materials without a renderer, to work on one: a swatch each,
//! repeated twice across and lit from the top left, and how long it took.
//!
//! ```text
//! cargo run -p rbx_look --release --example swatches -- --out DIR [--side 1024] [--only Grass,Wood]
//! ```

use std::time::Instant;

use rbx_look::materials::{all, draw, Map};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| {
        let at = args.iter().position(|a| a == name)?;
        args.get(at + 1).cloned()
    };
    let out = std::path::PathBuf::from(flag("--out").expect("--out DIR"));
    let side: u32 = flag("--side").map_or(1024, |s| s.parse().expect("--side"));
    let only = flag("--only");
    std::fs::create_dir_all(&out).expect("output directory");
    for panel in rbx_look::sky::Side::ALL {
        let started = Instant::now();
        rbx_look::picture(&panel.path(), side).expect("panel");
        println!(
            "sky {:<11} {:>4} ms",
            panel.name(),
            started.elapsed().as_millis()
        );
    }
    for material in all() {
        if only
            .as_ref()
            .is_some_and(|o| !o.split(',').any(|o| o == material.name))
        {
            continue;
        }
        let started = Instant::now();
        let color = draw(material, Map::Color, side).expect("color");
        let took = started.elapsed();
        let normal = draw(material, Map::Normal, side).expect("normal");
        let roughness = draw(material, Map::Roughness, side).expect("roughness");
        draw(material, Map::Metalness, side);
        let linear = |v: u8| (f32::from(v) / 255.).powf(2.2);
        let light = [-0.45f32, 0.55, 0.70];
        let mut mean = [0.; 3];
        let picture = image::RgbImage::from_fn(side * 2, side, |x, y| {
            let at = ((y * side + x % side) * 4) as usize;
            let n: [f32; 3] = std::array::from_fn(|c| f32::from(normal.rgba[at + c]) / 127.5 - 1.);
            let facing: f32 = n.iter().zip(light).map(|(a, b)| a * b).sum();
            let gloss = 1. - f32::from(roughness.rgba[at]) / 255.;
            let shine = gloss * facing.max(0.).powf(2. + 200. * gloss * gloss) * 0.4;
            image::Rgb(std::array::from_fn(|c| {
                let albedo = linear(color.rgba[at + c]);
                mean[c] += albedo;
                let lit = albedo * 0.62 * (0.28 + 0.95 * facing.max(0.)) + shine;
                (lit.clamp(0., 1.).powf(1. / 2.2) * 255.) as u8
            }))
        });
        let count = (side * side * 2) as f32;
        println!(
            "{:<15} {:>4} ms  mean {:.2?}",
            material.name,
            took.as_millis(),
            mean.map(|c| c / count)
        );
        picture
            .save(out.join(format!("{}.png", material.name)))
            .expect("write");
    }
}
