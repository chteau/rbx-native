//! What a run's threads pay while its assets come in: a place's server and
//! one player stepped at 60 frames a second from the first frame on, the
//! client's view patched, its landed assets swapped in and the frame drawn,
//! each timed apart. Where `bench_view` waits for the last asset before it
//! measures, this measures the wait:
//!
//! ```sh
//! cargo run --release -p rbx_sim --example bench_loading -- place.rbxl \
//!     [--seconds N] [--slow MS] [--no-view] [--scripts FILE]
//! ```
//!
//! `--scripts` writes the server's ScriptProfiler session, from the third
//! second on, as the JSON `ScriptProfilerService` gives.
//!
//! Every frame with a phase past 25 ms gets a line, then each phase's
//! median, 99th percentile and worst. In the editor the step runs on the
//! session's thread and the other three on the viewport's. Assets come from
//! the cache, else from Roblox with no session and no key; `--slow` holds
//! each of the run's own fetches that many milliseconds. Start from an empty
//! `XDG_CACHE_HOME` to see a first Play.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rbx_sim::{Peer, Session, FRAME_HZ};
use rbx_viewer::Headless;

const SIZE: (u32, u32) = (1280, 720);
const PHASES: [&str; 4] = ["step", "patch", "swap", "draw"];
const SLOW_FRAME_MS: f64 = 25.0;

struct Fetcher(rbx_cloud::Client, Duration);

impl rbx_assets::AssetFetcher for Fetcher {
    fn fetch_id(&self, id: u64) -> Result<Vec<u8>, rbx_assets::FetchError> {
        std::thread::sleep(self.1);
        (self.0.asset(id))
            .map(|content| content.bytes)
            .map_err(|err| rbx_assets::FetchError::Other {
                id,
                message: err.to_string(),
            })
    }
}

fn main() -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err("run with --release: a debug build's numbers mean nothing".into());
    }
    let (mut place, mut seconds, mut slow, mut view) = (None, 30.0, 0, true);
    let mut scripts = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--scripts" {
            scripts = args.next().map(PathBuf::from);
            continue;
        }
        let mut number = || {
            args.next()
                .and_then(|s| s.parse::<f64>().ok())
                .ok_or(format!("{arg} needs a number"))
        };
        match arg.as_str() {
            "--seconds" => seconds = number()?,
            "--slow" => slow = number()? as u64,
            "--no-view" => view = false,
            _ => place = Some(PathBuf::from(arg)),
        }
    }
    let place = place.ok_or(
        "usage: bench_loading <place> [--seconds N] [--slow MS] [--no-view] [--scripts FILE]",
    )?;
    let dom = rbx_sim::load::read_place(&place)?;
    let warming = Instant::now();
    rbx_sim::physics::warm(&dom, &Default::default());
    println!("collision warmed in {:.0} ms", ms(warming.elapsed()));
    let mut session = Session::new(dom)?;
    session.set_fetcher(Arc::new(Fetcher(
        rbx_cloud::Client::anonymous(),
        Duration::from_millis(slow),
    )));
    // Recorded, as every Local Run of the editor is.
    session.record(1);
    session.warm_storages();
    session.set_join_after(rbx_sim::JOIN_AFTER);
    session.start();
    session.join("Player1", 1, None)?;

    let mut headless: Option<Headless> = None;
    let mut phases = [const { Vec::new() }; 4];
    let frame_time = Duration::from_secs_f64(1.0 / FRAME_HZ);
    for frame in 0..(seconds * FRAME_HZ) as u32 {
        let began = Instant::now();
        // Once everyone is in: the join is not what a script costs.
        if let (Some(_), 120) = (&scripts, frame) {
            let server = session.sim(Peer::Server).expect("a running server");
            server.profiler().borrow_mut().start(1000);
        }
        rbx_sim::laps::start();
        session.step();
        let laps = rbx_sim::laps::take();
        let mut spent = [
            began.elapsed(),
            Duration::ZERO,
            Duration::ZERO,
            Duration::ZERO,
        ];
        if let Some(headless) = headless.as_mut() {
            let sim = &mut session.clients[0].sim;
            let at = Instant::now();
            let changes = sim.take_view_changes();
            if !changes.is_empty() {
                headless.apply_changes(&sim.dom(), &changes)?;
            }
            spent[1] = at.elapsed();
            let at = Instant::now();
            headless.swap_assets();
            spent[2] = at.elapsed();
            if let Some((cframe, fov)) = session.sim(Peer::Client(0)).and_then(|s| s.camera()) {
                let (p, r) = (cframe.position, cframe.rotation);
                let eye = [p.x, p.y, p.z];
                headless.open_at(eye, [p.x - r[2], p.y - r[5], p.z - r[8]], fov);
            }
            let at = Instant::now();
            if let Some(drawn) = headless.render_frame(SIZE.0, SIZE.1)? {
                headless.recycle_frame(drawn.pixels);
            }
            spent[3] = at.elapsed();
        } else if view
            && session
                .sim(Peer::Client(0))
                .is_some_and(|s| s.camera().is_some())
        {
            let sim = &mut session.clients[0].sim;
            sim.watch_view_changes();
            headless = Some(Headless::from_dom(&sim.dom(), true)?);
        }
        if spent.iter().any(|d| ms(*d) > SLOW_FRAME_MS) {
            let parts: Vec<String> = (PHASES.iter().zip(spent))
                .map(|(name, d)| format!("{name} {:.1}", ms(d)))
                .collect();
            let laps: Vec<String> = laps
                .iter()
                .filter(|(.., took)| ms(*took) > 1.0)
                .map(|(client, name, took)| {
                    let whose = if *client { "client" } else { "server" };
                    format!("{whose} {name} {:.0}", ms(*took))
                })
                .collect();
            println!(
                "frame {frame}: {} ms, {} assets on their way ({})",
                parts.join(", "),
                headless.as_ref().map_or(0, Headless::assets_in_flight),
                laps.join(", ")
            );
        }
        for (samples, d) in phases.iter_mut().zip(spent) {
            samples.push(ms(d));
        }
        std::thread::sleep(frame_time.saturating_sub(began.elapsed()));
    }
    if let (Some(file), Some(server)) = (&scripts, session.sim(Peer::Server)) {
        let data = server.profiler().borrow().data();
        std::fs::write(file, data).map_err(|err| err.to_string())?;
    }
    println!("\n| phase | median ms | p99 ms | worst ms | frames past {SLOW_FRAME_MS} ms |");
    println!("| :--- | ---: | ---: | ---: | ---: |");
    for (name, mut samples) in PHASES.iter().zip(phases) {
        let slow = samples.iter().filter(|v| **v > SLOW_FRAME_MS).count();
        samples.sort_by(f64::total_cmp);
        let at = |part: f64| samples[((samples.len() - 1) as f64 * part) as usize];
        println!(
            "| {name} | {:.2} | {:.2} | {:.2} | {slow} |",
            at(0.5),
            at(0.99),
            at(1.0)
        );
    }
    Ok(())
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}
