//! render_effect: a script run on the client of a scratch copy of the
//! place, and pictures of it at the seconds asked for, on one sheet. The
//! copy keeps the place's modules and drops its scripts, so nothing the
//! game itself does (its rounds, its data stores) starts. Game and effects
//! step by 1/60 s whatever the machine manages, so the same call answers
//! the same pictures.

use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use image::RgbaImage;
use rbx_dom::{CFrameData, Ref, Variant, Vector3Data, WeakDom};
use rbx_sim::{Burst, LineKind, Peer, Session};
use rbx_viewer::{Headless, QualityLevel};

use crate::mcp::{image_content, text_content, EffectShot, JobOutcome};

use super::capture::encode;
use super::sheet;

pub(in crate::shell) mod clip;

pub(super) type Step = Receiver<JobOutcome>;

const STEP: f32 = 1.0 / 60.0;
/// The frames between two pictures only move the effects along, so they are
/// drawn as small as they come.
const PASSING: (u32, u32) = (64, 36);
/// How long the pictures wait for assets on their way, all of them together.
const ASSET_WAIT: Duration = Duration::from_secs(25);
/// Past this the pictures taken so far are answered: the job gives up later.
const PATIENCE: Duration = Duration::from_secs(80);
/// Longest wait, in game time, for the player's character to stand.
const SPAWN: f64 = 10.0;
const MAX_LINES: usize = 40;
/// Any fixed number: the same call has to draw the same picture.
const SEED: u32 = 1;

pub(super) fn begin(dom: &WeakDom, shot: EffectShot) -> Result<Step, String> {
    let dom = stage(dom, shot.empty);
    let (sender, receiver) = channel();
    std::thread::Builder::new()
        .name("render_effect".into())
        .spawn(move || {
            let _ = sender.send(run(dom, &shot));
        })
        .map_err(|err| format!("render_effect could not start: {err}"))?;
    Ok(receiver)
}

pub(super) fn progress(step: &Step) -> Option<JobOutcome> {
    match step.try_recv() {
        Ok(outcome) => Some(outcome),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err("render_effect stopped".to_owned())),
    }
}

/// The scratch copy: no scripts, and with `empty` nothing in `Workspace`
/// but a grey floor.
fn stage(dom: &WeakDom, empty: bool) -> WeakDom {
    let mut copy = dom.clone();
    let scripts: Vec<Ref> = everything(&copy)
        .into_iter()
        .filter(|r| {
            copy.get(*r)
                .is_some_and(|i| matches!(i.class(), "Script" | "LocalScript"))
        })
        .collect();
    for r in scripts {
        // Gone already when it sat under another script.
        if copy.get(r).is_some() {
            copy.remove(r);
        }
    }
    let workspace = copy
        .root_refs()
        .iter()
        .copied()
        .find(|r| copy.get(*r).is_some_and(|i| i.class() == "Workspace"));
    if let (true, Some(workspace)) = (empty, workspace) {
        let world = copy
            .get(workspace)
            .map_or(Vec::new(), |i| i.children().to_vec());
        for r in world {
            if copy
                .get(r)
                .is_some_and(|i| !matches!(i.class(), "Camera" | "Terrain"))
            {
                copy.remove(r);
            }
        }
        floor(&mut copy, workspace);
    }
    copy
}

fn everything(dom: &WeakDom) -> Vec<Ref> {
    let mut found = dom.root_refs().to_vec();
    let mut next = 0;
    while let Some(instance) = found.get(next).and_then(|r| dom.get(*r)) {
        found.extend_from_slice(instance.children());
        next += 1;
    }
    found
}

fn floor(dom: &mut WeakDom, workspace: Ref) {
    let floor = dom.new_instance("Part", "Baseplate", Some(workspace));
    let vector = |x, y, z| Vector3Data { x, y, z };
    let at = CFrameData {
        position: vector(0.0, -8.0, 0.0),
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };
    let size = vector(1024.0, 16.0, 1024.0);
    for (name, value) in [
        ("Anchored", Variant::Bool(true)),
        ("CFrame", Variant::CFrame(at)),
        // As a place file spells it: the viewer doesn't draw a `Size`.
        ("size", Variant::Vector3(size)),
    ] {
        let _ = dom.set_property(floor, name, value);
    }
}

/// The game and the picture of it, stepped together.
struct Rig {
    session: Session,
    viewer: Headless,
    lines: Vec<String>,
}

impl Rig {
    fn new(dom: WeakDom) -> Result<Rig, String> {
        let mut session = Session::new(dom)?;
        session.set_stepped_clock(SEED);
        session.start();
        session.join("Player1", 1, None)?;
        let client = Peer::Client(0);
        while session.time() < SPAWN {
            let stands = session.sim(client).is_some_and(|sim| {
                sim.camera().is_some() && sim.local_player().is_some_and(|(_, c)| c.is_some())
            });
            if stands && !session.joining() {
                break;
            }
            session.step();
        }
        // A moment for the character to land and the camera to settle.
        session.run_for(1.0);
        let sim = session
            .sim_mut(client)
            .ok_or("the scratch copy's player never joined")?;
        sim.watch_view_changes();
        let _ = sim.take_bursts();
        let mut viewer = Headless::from_dom_shared(&sim.dom())?;
        viewer.set_quality(QualityLevel::Level(QualityLevel::MAX));
        let _ = session.take_output();
        Ok(Rig {
            session,
            viewer,
            lines: Vec::new(),
        })
    }

    /// One 1/60 s of the game, and of every effect with it.
    fn step(&mut self) -> Result<(), String> {
        self.step_at(PASSING).map(|_| ())
    }

    /// [`Rig::step`], and the picture of it that size.
    fn step_at(&mut self, (width, height): (u32, u32)) -> Result<Vec<u8>, String> {
        self.session.step();
        self.show()?;
        rbx_viewer::hold_effects(Some(STEP));
        let frame = self.viewer.capture(width, height, None)?;
        for (_, output) in self.session.take_output() {
            for (line, kind) in output.lines().iter().zip(output.kinds()) {
                let tag = match kind {
                    LineKind::Error => "error: ",
                    LineKind::Warn => "warning: ",
                    _ => "",
                };
                self.lines.push(format!("{tag}{line}"));
            }
        }
        Ok(frame.pixels)
    }

    fn show(&mut self) -> Result<(), String> {
        let Some(sim) = self.session.sim_mut(Peer::Client(0)) else {
            return Err("the scratch copy's player left".to_owned());
        };
        for (emitter, burst) in sim.take_bursts() {
            let count = match burst {
                Burst::Emit(count) => Some(count),
                Burst::Clear => None,
            };
            rbx_viewer::particle_burst(emitter, count);
        }
        let changes = sim.take_view_changes();
        if !changes.is_empty() {
            self.viewer.apply_changes(&sim.dom(), &changes)?;
        }
        Ok(())
    }

    /// The camera asked for, or the player's own, which a script may be
    /// driving.
    fn aim(&mut self, camera: Option<([f32; 3], [f32; 3])>) {
        let own = self
            .session
            .sim(Peer::Client(0))
            .and_then(|sim| sim.camera());
        if let Some((eye, target)) = camera {
            let fov = own.map_or(70.0, |(_, fov)| fov);
            self.viewer.open_at(eye, target, fov);
        } else if let Some((at, fov)) = own {
            let (p, r) = (at.position, at.rotation);
            let target = [p.x - r[2] * 10.0, p.y - r[5] * 10.0, p.z - r[8] * 10.0];
            self.viewer.open_at([p.x, p.y, p.z], target, fov);
        }
    }

    /// Holds the moment until the textures on their way are in, up to `most`
    /// over every wait `waited` has added up.
    fn wait_for_assets(&mut self, waited: &mut Duration, most: Duration) {
        rbx_viewer::hold_effects(Some(0.0));
        let started = Instant::now();
        while (self.viewer.swap_assets() || self.viewer.assets_in_flight() > 0)
            && *waited + started.elapsed() < most
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        *waited += started.elapsed();
    }

    fn picture(&mut self, shot: &EffectShot, waited: &mut Duration) -> Result<RgbaImage, String> {
        self.aim(shot.camera);
        self.wait_for_assets(waited, ASSET_WAIT);
        let (width, height) = sheet::CELL;
        let frame = self.viewer.capture(width, height, None)?;
        RgbaImage::from_raw(width, height, frame.pixels)
            .ok_or_else(|| "a picture came back the wrong size".to_owned())
    }
}

fn run(dom: WeakDom, shot: &EffectShot) -> JobOutcome {
    let started = Instant::now();
    let outcome = film(dom, shot, started);
    rbx_viewer::hold_effects(None);
    outcome
}

fn film(dom: WeakDom, shot: &EffectShot, started: Instant) -> JobOutcome {
    let mut rig = Rig::new(dom)?;
    let mut waited = Duration::ZERO;
    rig.session
        .sim_mut(Peer::Client(0))
        .ok_or("the scratch copy's player never joined")?
        .run_command(&shot.code);
    let mut cells = Vec::new();
    let mut frame = 0u32;
    for &time in &shot.times {
        // The code runs in the first step, which is second 0.
        let until = (time / STEP).round() as u32 + 1;
        while frame < until && started.elapsed() < PATIENCE {
            rig.step()?;
            frame += 1;
        }
        if frame < until {
            break;
        }
        cells.push(rig.picture(shot, &mut waited)?);
    }
    if cells.is_empty() {
        return Err(format!(
            "the scene is too heavy: it only got to {:.2} s before time ran out",
            frame as f32 * STEP
        ));
    }
    let times: Vec<String> = shot.times[..cells.len()]
        .iter()
        .map(|t| format!("{t:.2} s"))
        .collect();
    let mut text = format!(
        "render_effect: {} picture(s), left to right, then down: {}. Run in a scratch copy; the place is unchanged.\n",
        cells.len(),
        times.join(", ")
    );
    if cells.len() < shot.times.len() {
        text.push_str(&format!(
            "Time ran out: {} later picture(s) are missing. Ask for them in a second call, or make the scene lighter.\n",
            shot.times.len() - cells.len()
        ));
    }
    let loading = rig.viewer.assets_in_flight();
    if loading > 0 {
        text.push_str(&format!(
            "{loading} asset(s) were still loading and are drawn without.\n"
        ));
    }
    for warning in rig.viewer.drain_warnings().iter().take(10) {
        text.push_str(&format!("- {warning}\n"));
    }
    if !rig.lines.is_empty() {
        text.push_str("Output:\n");
        for line in rig.lines.iter().take(MAX_LINES) {
            text.push_str(line);
            text.push('\n');
        }
    }
    Ok(vec![
        text_content(&text),
        image_content(&encode(sheet::join(&cells))?),
    ])
}

#[cfg(test)]
mod tests;
