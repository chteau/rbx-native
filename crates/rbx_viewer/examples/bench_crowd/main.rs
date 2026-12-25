//! What a crowd costs the render thread: hundreds of characters, every limb
//! of every one of them moved every display frame through
//! `Headless::pose_parts`, the way the editor plays a fight between two
//! steps of the game, then drawn.
//!
//! ```sh
//! cargo run --release -p rbx_viewer --example bench_crowd -- target/crowd \
//!     [--frames N] [--crowd N] [--no-draw] [--hashes FILE] [--png FILE] [--place FILE] \
//!     [--hidden-tags]
//! ```
//!
//! Half the crowd is fifteen mesh limbs, the other half six blocks in a
//! shirt; all carry accessories, a face and joints, and some a name tag, a
//! lamp or a tool. A step of the game lands every fourth frame as a change
//! log: a few tags rewritten, joints posed, a little debris coming and going.
//! They stand in a small town that never moves, or in the `--place` given,
//! `city_place`'s with a `--crowd 0` being what a still frame costs in a
//! scene of 107 000 parts. `--hidden-tags` hangs a name tag that is switched
//! off on the others, as games do until someone comes near.
//!
//! With `--hashes` every frame is drawn until nothing in it moves with the
//! clock, and one hash of each is written, to compare two builds by; its
//! timings mean nothing. The meshes and
//! images are made here, under ids far past any real one, in an asset cache
//! inside the given folder. Judge by instructions retired, not by the
//! medians printed, on a machine doing anything else, and take the
//! difference of two `--frames` to leave the loading out.

mod assets;
mod crowd;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rbx_dom::{CFrameData, Change, Ref, Variant, Vector3Data, WeakDom};
use rbx_viewer::{Headless, QualityLevel};

use crowd::{block, set, standing, Character};

const SIZE: (u32, u32) = (1280, 720);
/// Frames drawn before anything is timed, while the shadow fit settles.
const WARM: u32 = 10;

pub struct Args {
    out: PathBuf,
    frames: u32,
    pub crowd: u32,
    draw: bool,
    hashes: Option<PathBuf>,
    png: Option<PathBuf>,
    place: Option<PathBuf>,
    pub hidden_tags: bool,
}

fn main() -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err("run with --release: a debug build's numbers mean nothing".into());
    }
    let args = args()?;
    std::env::set_var("XDG_CACHE_HOME", args.out.join("cache"));
    assets::assets(&args.out.join("cache/rbx-native/assets/ids"))?;

    let mut dom = match &args.place {
        Some(place) => rbx_viewer::read_place(place)?,
        None => crowd::town(),
    };
    let workspace = (dom.root_refs().iter().copied())
        .find(|&root| {
            dom.get(root)
                .is_some_and(|root| root.class() == "Workspace")
        })
        .ok_or("the place has no Workspace")?;
    let crowd: Vec<Character> = (0..args.crowd)
        .map(|n| crowd::character(&mut dom, workspace, n, &args))
        .collect();
    let moving: usize = crowd.iter().map(|c| c.limbs.len()).sum();
    dom.take_changes();

    let mut headless = Headless::from_dom(&dom, true)?;
    headless.set_quality(QualityLevel::Level(QualityLevel::MAX));
    headless.set_bgra_frames(true);
    headless.hold_clock(Some(Duration::from_secs(1)));
    let loading = Instant::now();
    while headless.swap_assets() || headless.assets_in_flight() > 0 {
        if loading.elapsed() > Duration::from_secs(60) {
            return Err("the crowd never finished loading its assets".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    headless.open_at([0.0, 45.0, 120.0], [0.0, 0.0, 0.0], 70.0);

    let mut phases = [const { Vec::new() }; 3];
    let mut hashes = Vec::new();
    let mut last = None;
    let mut debris = VecDeque::new();
    let mut slow_total = 0;
    for frame in 0..args.frames + WARM {
        let posed = pose(&mut dom, &crowd, frame);
        let changes = match frame % 4 {
            0 => step(&mut dom, workspace, &crowd, &mut debris, frame),
            _ => Vec::new(),
        };

        let started = Instant::now();
        let mut slow = Vec::new();
        headless.pose_parts(&dom, &posed, &mut slow)?;
        slow_total += slow.len();
        let pose = started.elapsed();

        let started = Instant::now();
        if !changes.is_empty() {
            headless.apply_changes(&dom, &changes)?;
        }
        let log = started.elapsed();

        let started = Instant::now();
        if args.draw {
            // Every frame waited for, so each comes back in its own turn.
            headless.set_frame_deadline(started + Duration::from_secs(5));
            let mut drawn = headless.render_frame(SIZE.0, SIZE.1)?;
            // The sky grid refills on a thread of its own and by the clock:
            // drawn until it is done, or no two runs would agree.
            while args.hashes.is_some() && headless.animating() {
                headless.set_frame_deadline(Instant::now() + Duration::from_secs(5));
                drawn = headless.render_frame(SIZE.0, SIZE.1)?;
            }
            if let Some(frame) = drawn {
                if args.hashes.is_some() {
                    hashes.push(hash(&frame.pixels));
                }
                if let Some(old) = last.replace(frame.pixels) {
                    headless.recycle_frame(old);
                }
            }
        }
        if frame >= WARM {
            for (samples, value) in phases.iter_mut().zip([pose, log, started.elapsed()]) {
                samples.push(value);
            }
        }
    }
    if let (Some(path), Some(mut pixels)) = (&args.png, last) {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let bytes = assets::encode(SIZE, &pixels)?;
        std::fs::write(path, bytes).map_err(|e| e.to_string())?;
    }
    if let Some(path) = &args.hashes {
        let lines: Vec<String> = hashes.iter().map(|hash| format!("{hash:016x}\n")).collect();
        std::fs::write(path, lines.concat()).map_err(|e| e.to_string())?;
    }

    let logged: Vec<Duration> = (phases[1].iter().copied())
        .filter(|d| *d > Duration::from_micros(5))
        .collect();
    println!(
        "{} characters, {moving} parts moved a frame, {} frames, {slow_total} parts refused",
        crowd.len(),
        args.frames
    );
    println!("| pose ms | change log ms (one frame in four) | render_frame ms |");
    println!("| ---: | ---: | ---: |");
    println!(
        "| {:.2} | {:.2} | {:.2} |",
        median(phases[0].clone()),
        median(logged),
        median(phases[2].clone())
    );
    Ok(())
}

/// Moves every limb of the crowd on in `dom`, and lists them.
fn pose(dom: &mut WeakDom, crowd: &[Character], frame: u32) -> Vec<(Ref, CFrameData)> {
    let time = frame as f32 / 60.0;
    let mut posed = Vec::new();
    for (n, character) in crowd.iter().enumerate() {
        let phase = n as f32 * 0.7;
        let turn = phase + time * 0.8;
        let (sin, cos) = turn.sin_cos();
        let at = [
            character.at[0] + turn.sin() * 4.0,
            character.at[1] + turn.cos() * 4.0,
        ];
        for limb in &character.limbs {
            let [x, y, z] = limb.offset;
            let (lean, upright) = ((time * 9.0 + phase).sin() * limb.swing).sin_cos();
            let cframe = CFrameData {
                position: Vector3Data {
                    x: at[0] + x * cos + z * sin,
                    y: y + 3.0,
                    z: at[1] - x * sin + z * cos,
                },
                // About Y for the way it faces, then about X for the stride.
                rotation: [
                    cos,
                    sin * lean,
                    sin * upright,
                    0.0,
                    upright,
                    -lean,
                    -sin,
                    cos * lean,
                    cos * upright,
                ],
            };
            set(dom, limb.part, "CFrame", Variant::CFrame(cframe));
            posed.push((limb.part, cframe));
        }
    }
    dom.take_changes();
    posed
}

/// What a step of the game writes beside the motion.
fn step(
    dom: &mut WeakDom,
    workspace: Ref,
    crowd: &[Character],
    debris: &mut VecDeque<Ref>,
    frame: u32,
) -> Vec<Change> {
    let round = frame as usize / 4;
    for character in crowd.iter().skip(round % 4).step_by(4) {
        for &joint in &character.joints {
            let lean = (frame as f32 * 0.1).sin();
            set(dom, joint, "Transform", standing([lean, 0.0, 0.0]));
        }
    }
    let tagged: Vec<Ref> = crowd.iter().filter_map(|c| c.tag).collect();
    for &tag in tagged.iter().skip(round % 5).step_by(5) {
        set(
            dom,
            tag,
            "Text",
            Variant::String(format!("{} HP", round % 100)),
        );
    }
    // Too thin to block light: the sky grid's refills run by the clock, and
    // would be counted in however many instructions the machine had time for.
    for n in 0..6 {
        let at = [
            (round * 7 + n * 13) as f32 % 60.0 - 30.0,
            6.0,
            n as f32 * 4.0,
        ];
        let shard = block(dom, workspace, "Debris", [0.4; 3], at, [200, 90, 40]);
        debris.push_back(shard);
    }
    while debris.len() > 60 {
        if let Some(gone) = debris.pop_front() {
            dom.remove(gone);
        }
    }
    dom.take_changes()
}

/// FNV-1a over whole words: cheap, and only ever compared with itself.
fn hash(pixels: &[u8]) -> u64 {
    pixels.chunks(8).fold(0xcbf2_9ce4_8422_2325, |hash, chunk| {
        let mut word = [0; 8];
        word[..chunk.len()].copy_from_slice(chunk);
        (hash ^ u64::from_le_bytes(word)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn median(mut samples: Vec<Duration>) -> f64 {
    samples.sort();
    samples
        .get(samples.len() / 2)
        .map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

fn args() -> Result<Args, String> {
    const USAGE: &str =
        "usage: bench_crowd <out dir> [--frames N] [--crowd N] [--no-draw] [--hashes FILE] [--png FILE] [--place FILE] [--hidden-tags]";
    let mut raw = std::env::args().skip(1);
    let mut args = Args {
        out: PathBuf::new(),
        frames: 240,
        crowd: 300,
        draw: true,
        hashes: None,
        png: None,
        place: None,
        hidden_tags: false,
    };
    while let Some(arg) = raw.next() {
        let mut value = || raw.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--frames" => args.frames = value()?.parse().map_err(|_| "bad --frames")?,
            "--crowd" => args.crowd = value()?.parse().map_err(|_| "bad --crowd")?,
            "--no-draw" => args.draw = false,
            "--hidden-tags" => args.hidden_tags = true,
            "--place" => args.place = Some(value()?.into()),
            "--png" => args.png = Some(value()?.into()),
            "--hashes" => args.hashes = Some(value()?.into()),
            out if args.out.as_os_str().is_empty() && !out.starts_with("--") => {
                args.out = out.into()
            }
            _ => return Err(USAGE.into()),
        }
    }
    if args.out.as_os_str().is_empty() {
        return Err(USAGE.into());
    }
    Ok(args)
}
