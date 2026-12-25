//! render_sheet: one model alone on a plain backdrop, from six sides, on
//! one sheet, so its shape can be judged without the place around it.

use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use glam::Vec3;
use image::RgbaImage;
use rbx_dom::{Ref, WeakDom};
use rbx_viewer::{Headless, QualityLevel};

use crate::mcp::{image_content, text_content, JobOutcome};

use super::capture::encode;
use super::sheet;

pub(super) type Step = Receiver<JobOutcome>;

const ASSET_WAIT: Duration = Duration::from_secs(25);
/// A long lens: close to the flat views a modeler checks proportions in.
const FOV: f32 = 20.0;
/// Where each picture is taken from. A model's front faces -Z.
const VIEWS: [(&str, Vec3); 6] = [
    ("front", Vec3::new(0.0, 0.0, -1.0)),
    ("right side", Vec3::new(1.0, 0.0, 0.0)),
    ("back", Vec3::new(0.0, 0.0, 1.0)),
    // A hair off straight down, where "up" has no answer.
    ("top", Vec3::new(0.0, 1.0, -0.001)),
    ("three-quarter front, from above", Vec3::new(0.9, 0.7, -1.0)),
    (
        "three-quarter back, from below",
        Vec3::new(-0.9, -0.35, 1.0),
    ),
];

pub(super) fn begin(dom: &WeakDom, path: &str) -> Result<Step, String> {
    let target = find(dom, path).ok_or_else(|| format!("there is nothing at {path}"))?;
    begin_at(dom, target, path)
}

pub(super) fn begin_at(dom: &WeakDom, target: Ref, path: &str) -> Result<Step, String> {
    let (dom, centre, size) =
        alone(dom, target).ok_or_else(|| format!("{path} holds no parts to draw"))?;
    let title = path.to_owned();
    let (sender, receiver) = channel();
    std::thread::Builder::new()
        .name("render_sheet".into())
        .spawn(move || {
            let _ = sender.send(run(&dom, target, &title, centre, size));
        })
        .map_err(|err| format!("render_sheet could not start: {err}"))?;
    Ok(receiver)
}

pub(super) fn progress(step: &Step) -> Option<JobOutcome> {
    match step.try_recv() {
        Ok(outcome) => Some(outcome),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err("render_sheet stopped".to_owned())),
    }
}

pub(super) fn find(dom: &WeakDom, path: &str) -> Option<Ref> {
    let names: Vec<String> = path
        .trim()
        .trim_start_matches("game.")
        .split('.')
        .map(|name| match name {
            "workspace" => "Workspace".to_owned(),
            name => name.to_owned(),
        })
        .collect();
    crate::shell::play::live::find_path(dom, &names)
}

/// A copy of the place with `target` alone in its `Workspace`, wherever it
/// was kept, and the middle and size of the box around it.
fn alone(dom: &WeakDom, target: Ref) -> Option<(WeakDom, Vec3, Vec3)> {
    let (low, high) = crate::kits::bounds(dom, &[target])?;
    let mut copy = dom.clone();
    let workspace = copy
        .root_refs()
        .iter()
        .copied()
        .find(|r| copy.get(*r).is_some_and(|i| i.class() == "Workspace"))?;
    if target != workspace {
        copy.set_parent(target, Some(workspace));
        for r in copy.get(workspace)?.children().to_vec() {
            if r != target && copy.get(r).is_some_and(|i| i.class() != "Camera") {
                copy.remove(r);
            }
        }
    }
    Some((copy, (low + high) / 2.0, high - low))
}

fn run(dom: &WeakDom, target: Ref, title: &str, centre: Vec3, size: Vec3) -> JobOutcome {
    let mut viewer = Headless::from_dom_shared(dom)?;
    viewer.set_quality(QualityLevel::Level(QualityLevel::MAX));
    viewer.set_isolation(Some(vec![target]));
    // Far enough for the ball around the box to fit the picture's height.
    let distance = (size.length() / 2.0).max(0.5) / (FOV.to_radians() / 2.0).sin() * 1.05;
    let (width, height) = sheet::CELL;
    let shoot = |viewer: &mut Headless, from: Vec3| {
        let eye = centre + from.normalize() * distance;
        viewer.open_at(eye.to_array(), centre.to_array(), FOV);
        let frame = viewer.capture(width, height, None)?;
        RgbaImage::from_raw(width, height, frame.pixels)
            .ok_or_else(|| "a picture came back the wrong size".to_owned())
    };
    // The first frame asks for the assets the model wears.
    shoot(&mut viewer, VIEWS[0].1)?;
    let started = Instant::now();
    while (viewer.swap_assets() || viewer.assets_in_flight() > 0) && started.elapsed() < ASSET_WAIT
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut cells = Vec::new();
    for (_, from) in VIEWS {
        cells.push(shoot(&mut viewer, from)?);
    }
    let names: Vec<&str> = VIEWS.iter().map(|(name, _)| *name).collect();
    let mut text = format!(
        "render_sheet: {title}, {:.2} x {:.2} x {:.2} studs. Left to right, then down: {}.\n",
        size.x,
        size.y,
        size.z,
        names.join(", ")
    );
    let loading = viewer.assets_in_flight();
    if loading > 0 {
        text.push_str(&format!(
            "{loading} asset(s) were still loading and are drawn without.\n"
        ));
    }
    for warning in viewer.drain_warnings().iter().take(10) {
        text.push_str(&format!("- {warning}\n"));
    }
    Ok(vec![
        text_content(&text),
        image_content(&encode(sheet::join(&cells))?),
    ])
}

#[cfg(test)]
mod tests;
