//! The pictures `edit_animation` answers: a rig alone on a striped floor,
//! at chosen moments of a clip, from one side or two. The stripes are a
//! stud wide or so, for a foot to be seen sliding or sinking.

use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use glam::Vec3;
use image::RgbaImage;
use rbx_animation::motion::Body;
use rbx_animation::{sample::sample, Clip, Frame, Rig};
use rbx_dom::{Ref, Variant, Vector3Data, WeakDom};
use rbx_viewer::{Headless, QualityLevel};

use super::capture::encode;
use super::sheet;
use crate::anim_editor::motion::sizes;
use crate::mcp::{image_content, text_content, JobOutcome};

pub(super) type Step = Receiver<JobOutcome>;

const ASSET_WAIT: Duration = Duration::from_secs(25);
const FOV: f32 = 24.0;
const STRIPES: i32 = 16;

/// Where the pictures can be taken from, in the rig's own axes.
pub(crate) const VIEWS: [(&str, Vec3); 5] = [
    ("side", Vec3::new(1.0, 0.12, 0.0)),
    ("front", Vec3::new(0.0, 0.12, -1.0)),
    ("back", Vec3::new(0.0, 0.12, 1.0)),
    ("top", Vec3::new(0.0, 1.0, -0.001)),
    ("three-quarter", Vec3::new(0.9, 0.55, -1.0)),
];

type View = (&'static str, Vec3);

pub(super) fn views(name: Option<&str>) -> Result<Vec<View>, String> {
    let Some(name) = name else {
        return Ok(vec![VIEWS[0], VIEWS[4]]);
    };
    let found = VIEWS.iter().find(|(known, _)| *known == name);
    found.map(|view| vec![*view]).ok_or_else(|| {
        let known: Vec<_> = VIEWS.iter().map(|(name, _)| *name).collect();
        format!("no view is called {name}, only {}", known.join(", "))
    })
}

struct Film {
    dom: WeakDom,
    shown: Vec<Ref>,
    rig: Rig,
    clip: Option<Clip>,
    times: Vec<f32>,
    views: Vec<View>,
    low: Vec3,
    high: Vec3,
    root: Frame,
}

pub(super) fn begin(
    dom: &WeakDom,
    model: Ref,
    rig: &Rig,
    clip: Option<&Clip>,
    times: &[f32],
    views: Vec<View>,
) -> Result<Step, String> {
    let film = stage(dom, model, rig, clip, times, views).ok_or("the rig has no parts to draw")?;
    let (sender, receiver) = channel();
    std::thread::Builder::new()
        .name("render_poses".into())
        .spawn(move || {
            let _ = sender.send(run(film));
        })
        .map_err(|err| format!("the pictures could not start: {err}"))?;
    Ok(receiver)
}

pub(super) fn progress(step: &Step) -> Option<JobOutcome> {
    match step.try_recv() {
        Ok(outcome) => Some(outcome),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err("they stopped".to_owned())),
    }
}

fn root_of(dom: &WeakDom, rig: &Rig) -> Option<Frame> {
    match dom.get(rig.root?)?.properties().get("CFrame")? {
        Variant::CFrame(at) => Some(Frame::from_data(at)),
        _ => None,
    }
}

/// A copy of the place with the rig alone on its floor, and room for every
/// pose it takes.
fn stage(
    dom: &WeakDom,
    model: Ref,
    rig: &Rig,
    clip: Option<&Clip>,
    times: &[f32],
    views: Vec<View>,
) -> Option<Film> {
    let root = root_of(dom, rig)?;
    let sizes = sizes(dom, rig);
    let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
    for time in times {
        let posed = clip.map(|clip| sample(clip, *time)).unwrap_or_default();
        let world = rig.layout(root, &|bone| posed.get(bone).map(|s| s.transform));
        for (part, size) in &sizes {
            let Some(at) = world.get(part).filter(|_| Some(*part) != rig.root) else {
                continue;
            };
            for corner in 0..8 {
                let side = |bit: i32| if corner >> bit & 1 == 1 { 0.5 } else { -0.5 };
                let point = at.transform_point(*size * Vec3::new(side(0), side(1), side(2)));
                (low, high) = (low.min(point), high.max(point));
            }
        }
    }
    if low.x > high.x {
        return None;
    }
    let body = Body::new(rig, sizes);
    let mut copy = dom.clone();
    let roots = copy.root_refs().to_vec();
    let workspace = roots
        .into_iter()
        .find(|r| copy.get(*r).is_some_and(|i| i.class() == "Workspace"))?;
    copy.set_parent(model, Some(workspace));
    for r in copy.get(workspace)?.children().to_vec() {
        if r != model && copy.get(r).is_some_and(|i| i.class() != "Camera") {
            copy.remove(r);
        }
    }
    let reach = ((high - low).length() / 2.0).max(0.5);
    let floor = copy.new_instance("Folder", "Floor", Some(workspace));
    // A power of two of studs: whole ones for anything man-sized.
    let wide = (reach / 4.0).log2().round().exp2();
    let middle = Vec3::new(
        root.position.x,
        root.position.y + body.ground,
        root.position.z,
    );
    let turned = root.rotation;
    for i in -STRIPES..STRIPES {
        let shade = if i % 2 == 0 { 92 } else { 112 };
        let at = middle + turned * Vec3::new(0.0, -0.05, (i as f32 + 0.5) * wide);
        plank(
            &mut copy,
            floor,
            Frame::new(at, turned),
            Vec3::new(wide * STRIPES as f32 * 2.0, 0.1, wide),
            shade,
        );
    }
    copy.take_changes();
    Some(Film {
        dom: copy,
        shown: vec![model, floor],
        rig: rig.clone(),
        clip: clip.cloned(),
        times: times.to_vec(),
        views,
        low,
        high,
        root,
    })
}

fn plank(dom: &mut WeakDom, over: Ref, at: Frame, size: Vec3, shade: u8) {
    let part = dom.new_instance("Part", "Stripe", Some(over));
    let size = Vector3Data {
        x: size.x,
        y: size.y,
        z: size.z,
    };
    let color = Variant::Color3uint8 {
        r: shade,
        g: shade,
        b: shade,
    };
    for (name, value) in [
        ("size", Variant::Vector3(size)),
        ("CFrame", Variant::CFrame(at.to_data())),
        ("Color3uint8", color),
        ("Anchored", Variant::Bool(true)),
    ] {
        let _ = dom.set_property(part, name, value);
    }
}

/// How far from the middle of a box, `half` its size, all of it is in the
/// picture, looking from `from`.
fn distance(from: Vec3, half: Vec3) -> f32 {
    let right = from.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = right.cross(from);
    let tall = (FOV.to_radians() / 2.0).tan();
    let wide = tall * sheet::CELL.0 as f32 / sheet::CELL.1 as f32;
    let needed = (0..8).map(|corner| {
        let side = |bit: i32| if corner >> bit & 1 == 1 { 1.0 } else { -1.0 };
        let point = half * Vec3::new(side(0), side(1), side(2));
        let flat = (point.dot(right).abs() / wide).max(point.dot(up).abs() / tall);
        flat * 1.12 + point.dot(from)
    });
    needed.fold(0.5, f32::max)
}

fn run(mut film: Film) -> JobOutcome {
    let mut viewer = Headless::from_dom_shared(&film.dom)?;
    viewer.set_quality(QualityLevel::Level(QualityLevel::MAX));
    viewer.set_isolation(Some(film.shown.clone()));
    let (width, height) = sheet::CELL;
    let centre = (film.low + film.high) / 2.0;
    let shoot = |viewer: &mut Headless, from: Vec3| {
        let from = (film.root.rotation * from).normalize();
        let eye = centre + from * distance(from, (film.high - film.low) / 2.0);
        viewer.open_at(eye.to_array(), centre.to_array(), FOV);
        let frame = viewer.capture(width, height, None)?;
        RgbaImage::from_raw(width, height, frame.pixels)
            .ok_or_else(|| "a picture came back the wrong size".to_owned())
    };
    // The first frame asks for the assets the rig wears.
    shoot(&mut viewer, film.views[0].1)?;
    let started = Instant::now();
    while (viewer.swap_assets() || viewer.assets_in_flight() > 0) && started.elapsed() < ASSET_WAIT
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut takes = vec![Vec::new(); film.views.len()];
    for time in &film.times {
        // Placed by hand: only the window's own view follows joints.
        let posed = film.clip.as_ref().map(|clip| sample(clip, *time));
        let posed = posed.unwrap_or_default();
        let world = (film.rig).layout(film.root, &|bone| posed.get(bone).map(|s| s.transform));
        for (part, at) in world {
            let _ = (film.dom).set_property(part, "CFrame", Variant::CFrame(at.to_data()));
        }
        let changes = film.dom.take_changes();
        viewer.apply_changes(&film.dom, &changes)?;
        for (take, (_, from)) in takes.iter_mut().zip(&film.views) {
            take.push(shoot(&mut viewer, *from)?);
        }
    }
    // Each side starts on a row of its own.
    let count = film.times.len().next_multiple_of(3);
    if takes.len() > 1 {
        let blank = RgbaImage::from_pixel(width, height, image::Rgba([90, 90, 90, 255]));
        takes
            .iter_mut()
            .for_each(|t| t.resize(count, blank.clone()));
    }
    let cells: Vec<RgbaImage> = takes.into_iter().flatten().collect();
    let times: Vec<String> = film.times.iter().map(|t| format!("{t:.2}")).collect();
    let views: Vec<&str> = film.views.iter().map(|(name, _)| *name).collect();
    let text = match film.clip {
        Some(_) => format!(
            "Pictures left to right, then down, at {} s; seen from: {}.\n",
            times.join(", "),
            views.join(", then all again from: ")
        ),
        None => format!("Pictures of it at rest, from: {}.\n", views.join(", ")),
    };
    Ok(vec![
        text_content(&text),
        image_content(&encode(sheet::join(&cells))?),
    ])
}

#[cfg(test)]
mod tests;
