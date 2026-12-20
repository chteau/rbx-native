//! Frame cost of the Local Run view: a place's server, one player, and the
//! renderer drawing what that player's client holds from the client's own
//! camera, the way the editor's Play (local) viewport does. Each frame is
//! split into the session step, the client's view changes patched into the
//! scene, and the draw, with the geometry it submitted. Each phase is the
//! median frame's; the worst step is there too, since the streaming look
//! runs on one frame in six:
//!
//! ```sh
//! cargo run --release -p rbx_sim --example bench_view -- place.rbxl \
//!     [--frames N] [--settle SECONDS] [--size WxH] [--level N] [--out DIR]
//! ```
//!
//! The camera is the client's for the first view, then turned round the
//! character a quarter, a half and three quarters, so a culling change shows
//! up whichever way the place's detail lies. `--out` writes each view's last
//! frame as a PNG. Assets come from the cache (and Roblox when online), as
//! in the editor.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rbx_sim::{Peer, Session, FRAME_HZ};
use rbx_viewer::{Drawn, Headless, QualityLevel};

const NAMES: [&str; 4] = ["camera", "right", "behind", "left"];

struct Args {
    place: PathBuf,
    size: (u32, u32),
    level: u8,
    frames: u32,
    settle: f64,
    out: Option<PathBuf>,
}

fn main() -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err("run with --release: a debug build's numbers mean nothing".into());
    }
    let args = args()?;
    let dom = rbx_sim::load::read_place(&args.place)?;
    let mut session = Session::new(dom)?;
    session.set_join_after(rbx_sim::JOIN_AFTER);
    session.start();
    session.join("Player1", 1, None)?;
    let client = Peer::Client(0);
    let waited = Instant::now();
    while session.joining() || session.sim(client).and_then(|s| s.camera()).is_none() {
        if waited.elapsed() > Duration::from_secs(120) {
            return Err("the player never got a camera".into());
        }
        session.step();
    }
    let sim = &mut session.clients[0].sim;
    sim.watch_view_changes();
    let mut headless = Headless::from_dom(&sim.dom(), true)?;
    headless.set_quality(QualityLevel::Level(args.level));
    // Frames come back as the editor takes them: in GPUI's channel order,
    // into the buffers of frames it is done with.
    headless.set_bgra_frames(true);
    // Lets the character land and the place stream in round it, patching
    // as the editor would, before the assets that brought are waited for.
    for _ in 0..(args.settle * FRAME_HZ) as u32 {
        step(&mut session, &mut headless)?;
    }
    let loading = Instant::now();
    while headless.swap_assets() || headless.assets_in_flight() > 0 {
        if loading.elapsed() > Duration::from_secs(300) {
            return Err("the place never finished loading its assets".into());
        }
    }
    if let Some(out) = &args.out {
        std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    }
    println!(
        "{:.1} s into the run, RSS {} MB, GPU {} MB\n",
        session.time(),
        rss_mb(),
        headless
            .gpu_allocated()
            .map_or("?".into(), |b| (b >> 20).to_string()),
    );
    println!(
        "| view | step ms | worst step ms | patch ms | draw CPU ms | GPU wait ms | frame ms | mean frame ms | worst frame ms | colour draws | colour triangles | shadow draws | shadow triangles |"
    );
    println!("| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    for (index, name) in NAMES.into_iter().enumerate() {
        let mut phases = [const { Vec::new() }; 5];
        let (mut colour, mut shadow, mut redraws) = (Drawn::default(), Drawn::default(), 0u64);
        headless.take_submitted();
        let mut last = None;
        for frame in 0..args.frames + 30 {
            let started = Instant::now();
            let (stepped, patched) = step(&mut session, &mut headless)?;
            if let Some((eye, target, fov)) = view(&session, index) {
                headless.open_at(eye, target, fov);
            }
            let drawing = Instant::now();
            let rendered = headless.render_frame(args.size.0, args.size.1)?;
            let total = started.elapsed();
            // The first frames of a view settle its shadow fit.
            if frame < 30 {
                headless.take_submitted();
                continue;
            }
            let drawn = headless.take_submitted();
            if drawn.shadow.draws > 0 {
                shadow.draws += drawn.shadow.draws;
                shadow.triangles += drawn.shadow.triangles;
                redraws += 1;
            }
            colour.draws += drawn.colour.draws;
            colour.triangles += drawn.colour.triangles;
            let (cpu, gpu) = rendered
                .as_ref()
                .map_or((drawing.elapsed(), Duration::ZERO), |r| {
                    (r.render, r.readback)
                });
            for (samples, value) in phases.iter_mut().zip([stepped, patched, cpu, gpu, total]) {
                samples.push(value);
            }
            if let Some(rendered) = rendered {
                if let Some(old) = last.replace(rendered) {
                    headless.recycle_frame(old.pixels);
                }
            }
        }
        let mut last = headless
            .take_frame()?
            .or(last)
            .ok_or("no frame came back")?;
        for pixel in last.pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        if let Some(out) = &args.out {
            write_png(
                &out.join(format!("{index}-{name}.png")),
                &last.pixels,
                args.size,
            )?;
        }
        let per = |n: u64| n / u64::from(args.frames);
        let ms = |d: &Duration| d.as_secs_f64() * 1000.0;
        let worst = phases[0].iter().max().map_or(0.0, ms);
        // The frame's tail, not only its middle: a refill or an upload a
        // few frames in a second is a hitch the median never shows.
        let mean = phases[4].iter().map(ms).sum::<f64>() / phases[4].len().max(1) as f64;
        let worst_frame = phases[4].iter().max().map_or(0.0, ms);
        let [step, patch, cpu, gpu, total] = phases.map(median);
        println!(
            "| {name} | {step:.2} | {worst:.2} | {patch:.2} | {cpu:.2} | {gpu:.2} | {total:.2} | {mean:.2} | {worst_frame:.2} | {} | {} | {} | {} |",
            per(colour.draws.into()),
            per(colour.triangles),
            u64::from(shadow.draws) / redraws.max(1),
            shadow.triangles / redraws.max(1),
        );
    }
    println!(
        "\nRSS {} MB, GPU {} MB",
        rss_mb(),
        headless
            .gpu_allocated()
            .map_or("?".into(), |b| (b >> 20).to_string())
    );
    Ok(())
}

/// One session frame and the client's changes from it patched into the
/// scene, timed apart.
fn step(session: &mut Session, headless: &mut Headless) -> Result<(Duration, Duration), String> {
    let started = Instant::now();
    session.step();
    let stepped = started.elapsed();
    let patching = Instant::now();
    let sim = &mut session.clients[0].sim;
    let changes = sim.take_view_changes();
    if !changes.is_empty() {
        headless.apply_changes(&sim.dom(), &changes)?;
    }
    Ok((stepped, patching.elapsed()))
}

/// The client camera's eye, what it looks at and its field of view, turned
/// `quarter` quarters round the point it looks at.
fn view(session: &Session, quarter: usize) -> Option<([f32; 3], [f32; 3], f32)> {
    let (cframe, fov) = session.sim(Peer::Client(0))?.camera()?;
    let p = cframe.position;
    let r = cframe.rotation;
    let look = [-r[2], -r[5], -r[8]];
    let distance = 12.5;
    let target = [
        p.x + look[0] * distance,
        p.y + look[1] * distance,
        p.z + look[2] * distance,
    ];
    let (sin, cos) = (quarter as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
    let back = [p.x - target[0], p.z - target[2]];
    let eye = [
        target[0] + back[0] * cos - back[1] * sin,
        p.y,
        target[2] + back[0] * sin + back[1] * cos,
    ];
    Some((eye, target, fov))
}

fn median(mut samples: Vec<Duration>) -> f64 {
    samples.sort();
    samples
        .get(samples.len() / 2)
        .map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

fn rss_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        })
        .map_or(0, |kb| kb >> 10)
}

fn args() -> Result<Args, String> {
    let mut raw = std::env::args().skip(1);
    let mut args = Args {
        place: PathBuf::new(),
        size: (1280, 720),
        level: QualityLevel::MAX,
        frames: 120,
        settle: 5.0,
        out: None,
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
            "--settle" => args.settle = value()?.parse().map_err(|_| "bad --settle")?,
            "--out" => args.out = Some(value()?.into()),
            place if args.place.as_os_str().is_empty() => args.place = place.into(),
            other => return Err(format!("unexpected argument {other}")),
        }
    }
    if args.place.as_os_str().is_empty() {
        return Err(
            "usage: bench_view <place> [--frames N] [--settle SECONDS] [--size WxH] [--level N] [--out DIR]"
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
