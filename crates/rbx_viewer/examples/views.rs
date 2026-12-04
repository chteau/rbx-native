//! Draws a place from five fixed views and reports, for each, the scene
//! geometry a frame submits (draw calls and triangles: the colour passes per
//! frame, the shadow maps per redraw) and what a frame costs, so a culling
//! change can be shown to draw less and to draw the same picture:
//!
//! ```sh
//! cargo run --release --example views -p rbx_viewer -- target/stress/stress.rbxl \
//!     --out target/views/after --compare target/views/before
//! ```
//!
//! The views all stand where the place opens, or `--forward` studs on along
//! the way it looks: looking that way, then turned a quarter, a half and
//! three quarters round, then straight down.
//! `--out` writes each view's last frame as a PNG; `--compare` counts the
//! pixels that differ from the PNGs an earlier run wrote there.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use glam::{Quat, Vec3};
use rbx_viewer::{Drawn, Headless, QualityLevel, Submitted};

const NAMES: [&str; 5] = ["ahead", "right", "behind", "left", "down"];

struct Args {
    place: PathBuf,
    size: (u32, u32),
    level: u8,
    frames: u32,
    forward: f32,
    out: Option<PathBuf>,
    compare: Option<PathBuf>,
}

fn main() -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err("run with --release: a debug build's numbers mean nothing".into());
    }
    let args = args()?;
    let mut headless = Headless::load(&args.place, true)?;
    headless.set_quality(QualityLevel::Level(args.level));
    headless.hold_clock(Some(Duration::from_secs(10)));
    let started = Instant::now();
    while headless.swap_assets() || headless.assets_in_flight() > 0 {
        if started.elapsed() > Duration::from_secs(300) {
            return Err("the place never finished loading its assets".into());
        }
    }
    let opening = headless.view_pose();
    let (forward, ..) = opening.basis();
    let eye = opening.position + forward * args.forward;
    let level = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::NEG_Z);
    if let Some(out) = &args.out {
        std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    }

    println!("standing at {eye:.1}, looking {forward:.2}\n");
    println!(
        "| view | colour draws | colour triangles | shadow draws | shadow triangles | frame ms | differing pixels |"
    );
    println!("| :--- | ---: | ---: | ---: | ---: | ---: | ---: |");
    for (index, name) in NAMES.into_iter().enumerate() {
        let toward = match index {
            0 => forward,
            4 => Vec3::new(level.x * 1e-3, -1.0, level.z * 1e-3),
            turn => Quat::from_rotation_y(turn as f32 * -std::f32::consts::FRAC_PI_2) * forward,
        };
        headless.open_at(eye.into(), (eye + toward).into(), opening.fov_degrees);
        // Long enough for the shadow fit and the texture budget to settle on
        // this view before anything is counted. A shadow map is redrawn only
        // when its light or its fit moves, so it is counted here, per redraw,
        // rather than per frame.
        headless.take_submitted();
        let (mut shadow, mut redraws) = (Drawn::default(), 0u64);
        for _ in 0..30 {
            headless.render_frame(args.size.0, args.size.1)?;
            let drawn = headless.take_submitted().shadow;
            if drawn.draws > 0 {
                shadow.draws += drawn.draws;
                shadow.triangles += drawn.triangles;
                redraws += 1;
            }
        }
        headless.take_frame()?;
        headless.take_submitted();
        let mut walls = Vec::new();
        let mut last = None;
        for _ in 0..args.frames {
            let started = Instant::now();
            let rendered = headless.render_frame(args.size.0, args.size.1)?;
            walls.push(started.elapsed());
            last = rendered.or(last);
        }
        let submitted = headless.take_submitted();
        let last = headless
            .take_frame()?
            .or(last)
            .ok_or("no frame came back")?;
        walls.sort();
        let per = |n: u64| n / u64::from(args.frames);
        let Submitted { colour, .. } = submitted;
        let file = format!("{index}-{name}.png");
        if let Some(out) = &args.out {
            write_png(&out.join(&file), &last.pixels, args.size)?;
        }
        let differing = match &args.compare {
            Some(dir) => differing(&dir.join(&file), &last.pixels)?.to_string(),
            None => "-".into(),
        };
        println!(
            "| {name} | {} | {} | {} | {} | {:.2} | {differing} |",
            per(colour.draws.into()),
            per(colour.triangles),
            u64::from(shadow.draws) / redraws.max(1),
            shadow.triangles / redraws.max(1),
            walls[walls.len() / 2].as_secs_f64() * 1000.0,
        );
    }
    Ok(())
}

fn args() -> Result<Args, String> {
    let mut raw = std::env::args().skip(1);
    let mut args = Args {
        place: PathBuf::new(),
        size: (1280, 720),
        level: QualityLevel::MAX,
        frames: 60,
        forward: 0.0,
        out: None,
        compare: None,
    };
    while let Some(arg) = raw.next() {
        let mut value = || raw.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--size" => {
                let value = value()?;
                let (w, h) = value.split_once('x').ok_or("--size is WIDTHxHEIGHT")?;
                args.size = (
                    w.parse().map_err(|_| "bad width")?,
                    h.parse().map_err(|_| "bad height")?,
                );
            }
            "--level" => args.level = value()?.parse().map_err(|_| "bad --level")?,
            "--frames" => args.frames = value()?.parse::<u32>().map_err(|_| "bad --frames")?.max(1),
            "--forward" => args.forward = value()?.parse().map_err(|_| "bad --forward")?,
            "--out" => args.out = Some(value()?.into()),
            "--compare" => args.compare = Some(value()?.into()),
            place if args.place.as_os_str().is_empty() => args.place = place.into(),
            other => return Err(format!("unexpected argument {other}")),
        }
    }
    if args.place.as_os_str().is_empty() {
        return Err(
            "usage: views <place> [--size WxH] [--level N] [--frames N] [--forward STUDS] [--out DIR] [--compare DIR]"
                .into(),
        );
    }
    Ok(args)
}

fn write_png(path: &Path, pixels: &[u8], size: (u32, u32)) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{path:?}: {e}"))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), size.0, size.1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(pixels))
        .map_err(|e| format!("{path:?}: {e}"))
}

/// How many pixels of `pixels` differ from the PNG at `path`.
fn differing(path: &Path, pixels: &[u8]) -> Result<usize, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{path:?}: {e}"))?;
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .map_err(|e| format!("{path:?}: {e}"))?;
    let mut earlier = vec![0; reader.output_buffer_size().ok_or("PNG too big")?];
    reader
        .next_frame(&mut earlier)
        .map_err(|e| format!("{path:?}: {e}"))?;
    if earlier.len() != pixels.len() {
        return Err(format!("{path:?} is a different size"));
    }
    Ok(earlier
        .as_chunks::<4>()
        .0
        .iter()
        .zip(pixels.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count())
}
