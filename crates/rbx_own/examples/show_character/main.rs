//! Pictures of our character and its motions, drawn by the viewer from
//! nothing but the files an exported game has:
//!
//! ```sh
//! cargo run -p rbx_own --example show_character -- DIR [--r6] [--look classic]
//!     [--seconds S] [STATE[-VARIANT]...]
//! ```
//!
//! With no state it stands there and is seen from all sides; a state gives
//! a strip of eight frames of its motion, or with `--seconds` eight frames
//! from its start that far apart in all.

use std::path::PathBuf;
use std::sync::Arc;

use rbx_animation::{Clip, Frame, Keyframe};
use rbx_assets::sealed::{seal, SealedStore};
use rbx_assets::AssetRef;
use rbx_dom::{Ref, Variant, Vector3Data, WeakDom};
use rbx_own::Look;
use rbx_viewer::Headless;

struct Own(Look);

impl SealedStore for Own {
    fn get(&self, reference: &AssetRef) -> Option<Vec<u8>> {
        rbx_own::bytes(reference, self.0)
    }
}

struct Args {
    out: PathBuf,
    look: Look,
    r15: bool,
    seconds: Option<f32>,
    side: bool,
    states: Vec<String>,
}

fn args() -> Result<Args, String> {
    let mut args = Args {
        out: PathBuf::new(),
        look: Look::default(),
        r15: true,
        seconds: None,
        side: false,
        states: Vec::new(),
    };
    let mut given = std::env::args().skip(1);
    args.out = given.next().ok_or("where to?")?.into();
    while let Some(arg) = given.next() {
        match arg.as_str() {
            "--r6" => args.r15 = false,
            "--side" => args.side = true,
            "--look" => args.look = given.next().unwrap_or_default().parse()?,
            "--seconds" => {
                let text = given.next().unwrap_or_default();
                args.seconds = Some(text.parse().map_err(|_| "how many seconds?")?);
            }
            _ => args.states.push(arg),
        }
    }
    Ok(args)
}

fn main() -> Result<(), String> {
    let args = args()?;
    seal(Arc::new(Own(args.look)));
    std::fs::create_dir_all(&args.out).map_err(|e| e.to_string())?;
    let rig = if args.r15 { "r15" } else { "r6" };
    let kind = format!("{rig}-{}", args.look);
    if args.states.is_empty() {
        let turns = [0.6f32, 0., 1.571, std::f32::consts::PI, -2.5];
        let mut place = Place::new(3.4 * turns.len() as f32);
        for (i, turn) in turns.into_iter().enumerate() {
            place.stand(&args, across(i, turns.len(), 3.4), turn, None);
        }
        place.picture(
            &args.out.join(format!("{kind}-sheet.png")),
            (1700, 640),
            35.,
            2.65,
            10.,
        )?;
        for (name, turn, eye) in [
            ("front", 0f32, 4.6),
            ("three-quarter", 0.6, 4.7),
            ("side", 1.571, 4.6),
        ] {
            let mut place = Place::new(6.);
            place.stand(&args, 0., turn, None);
            let to = args.out.join(format!("{kind}-head-{name}.png"));
            place.close_up(&to, (700, 700), eye)?;
        }
        return Ok(());
    }
    for name in &args.states {
        if name == "faces" {
            faces(&args, &args.out.join(format!("{kind}-faces.png")))?;
            continue;
        }
        let (state, variant) = match name.split_once('-') {
            Some((state, n)) => (state, n.parse::<usize>().map_err(|e| e.to_string())? - 1),
            None => (name.as_str(), 0),
        };
        let clip = rbx_own::clip(args.look, state, variant, args.r15);
        let clip = clip.ok_or_else(|| format!("no motion for {name}"))?;
        const FRAMES: usize = 8;
        let long = clip.keyframes.last().map_or(0., |k| k.time);
        let share = if clip.looped { FRAMES } else { FRAMES - 1 };
        let long = args
            .seconds
            .unwrap_or(long * (FRAMES as f32 / share as f32));
        let apart = 3.7;
        let mut place = Place::new(apart * FRAMES as f32);
        for i in 0..FRAMES {
            let time = long * i as f32 / FRAMES as f32;
            let turn = if args.side { 1.571 } else { 0.75 };
            place.stand(&args, across(i, FRAMES, apart), turn, Some((&clip, time)));
        }
        let to = args.out.join(format!(
            "{kind}-{name}{}.png",
            if args.side { "-side" } else { "" }
        ));
        place.picture(&to, (2000, 420), 35., 2.85, 10.5)?;
        println!("{}", to.display());
    }
    Ok(())
}

/// Heads side by side, each with something else on its mind.
fn faces(args: &Args, to: &PathBuf) -> Result<(), String> {
    let moods: [&[(&str, f32)]; 8] = [
        &[],
        &[("LeftEyeClosed", 0.5), ("RightEyeClosed", 0.5)],
        &[("LeftEyeClosed", 1.), ("RightEyeClosed", 1.)],
        &[
            ("LeftCheekRaiser", 1.),
            ("RightCheekRaiser", 1.),
            ("LeftLipCornerPuller", 1.),
            ("RightLipCornerPuller", 1.),
            ("LeftOuterBrowRaiser", 0.6),
            ("RightOuterBrowRaiser", 0.6),
        ],
        &[
            ("JawDrop", 0.8),
            ("LeftCheekRaiser", 1.),
            ("RightCheekRaiser", 1.),
            ("LeftLipCornerPuller", 0.8),
            ("RightLipCornerPuller", 0.8),
        ],
        &[
            ("LeftBrowLowerer", 1.),
            ("RightBrowLowerer", 1.),
            ("LeftLipCornerDown", 1.),
            ("RightLipCornerDown", 1.),
        ],
        &[
            ("LeftInnerBrowRaiser", 1.),
            ("RightInnerBrowRaiser", 1.),
            ("LeftLipCornerDown", 1.),
            ("RightLipCornerDown", 1.),
            ("EyesLookDown", 1.),
        ],
        &[
            ("JawDrop", 1.),
            ("Funneler", 1.),
            ("LeftEyeUpperLidRaiser", 1.),
            ("RightEyeUpperLidRaiser", 1.),
            ("LeftOuterBrowRaiser", 1.),
            ("RightOuterBrowRaiser", 1.),
        ],
    ];
    let mut place = Place::new(16.);
    for (i, mood) in moods.iter().enumerate() {
        let mut key = Keyframe::at(0.);
        for (control, value) in *mood {
            let value = rbx_animation::facs::FaceKey::new(*value);
            key.faces.insert((*control).to_owned(), value);
        }
        let clip = Clip {
            keyframes: vec![key],
            ..Clip::default()
        };
        place.stand(args, across(i, moods.len(), 2.), 0., Some((&clip, 0.)));
    }
    let (eye, look) = ([0., 4.9, -40.], [0., 4.65, 0.]);
    place.shot(to, (2000, 300), eye, look, 3.4)?;
    println!("{}", to.display());
    Ok(())
}

/// Where the `i`th of `n` stands; +X is on the left seen from the front.
fn across(i: usize, n: usize, apart: f32) -> f32 {
    ((n - 1) as f32 * 0.5 - i as f32) * apart
}

struct Place {
    dom: WeakDom,
    workspace: Ref,
}

impl Place {
    fn new(wide: f32) -> Place {
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let lighting = dom.new_instance("Lighting", "Lighting", None);
        for (key, value) in [
            ("ClockTime", Variant::Float32(10.2)),
            ("Brightness", Variant::Float32(2.6)),
            ("GlobalShadows", Variant::Bool(true)),
            ("Technology", Variant::Enum(3)),
            ("EnvironmentDiffuseScale", Variant::Float32(1.)),
            ("EnvironmentSpecularScale", Variant::Float32(1.)),
            ("GeographicLatitude", Variant::Float32(-35.)),
        ] {
            let _ = dom.set_property(lighting, key, value);
        }
        let ground = dom.new_instance("Part", "Ground", Some(workspace));
        let size = Vector3Data {
            x: wide + 60.,
            y: 1.,
            z: 60.,
        };
        let _ = dom.set_property(ground, "size", Variant::Vector3(size));
        let at = Frame::at([0., -0.5, 0.].into()).to_data();
        let _ = dom.set_property(ground, "CFrame", Variant::CFrame(at));
        let (r, g, b) = (170, 178, 184);
        let _ = dom.set_property(ground, "Color3uint8", Variant::Color3uint8 { r, g, b });
        let _ = dom.set_property(ground, "Material", Variant::Enum(272));
        Place { dom, workspace }
    }

    fn stand(&mut self, args: &Args, x: f32, turn: f32, moving: Option<(&Clip, f32)>) {
        let from = rbx_own::character(args.look, args.r15);
        let model = graft(&mut self.dom, &from, from.root_refs()[0], self.workspace);
        if let Some((clip, time)) = moving {
            let key = clip.keyframes.iter().min_by(|a, b| {
                let far = |k: &Keyframe| (k.time - time).abs();
                far(a).total_cmp(&far(b))
            });
            pose(&mut self.dom, model, key.unwrap());
        }
        let to = Frame::new([x, 0., 0.].into(), Frame::angles(0., turn, 0.).rotation);
        for part in parts(&self.dom, model) {
            let at = to.mul(&frame(&self.dom, part, "CFrame"));
            set_frame(&mut self.dom, part, &at);
        }
    }

    fn picture(
        &self,
        to: &PathBuf,
        size: (u32, u32),
        away: f32,
        high: f32,
        fov: f32,
    ) -> Result<(), String> {
        self.shot(
            to,
            size,
            [0., high + 0.12 * away, -away],
            [0., high, 0.],
            fov,
        )
    }

    fn close_up(&self, to: &PathBuf, size: (u32, u32), high: f32) -> Result<(), String> {
        self.shot(to, size, [0., high + 0.4, -6.], [0., high - 0.25, 0.], 27.)
    }

    fn shot(
        &self,
        to: &PathBuf,
        (width, height): (u32, u32),
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
    ) -> Result<(), String> {
        let mut view = Headless::from_dom(&self.dom, true)?;
        view.open_at(eye, look, fov);
        // The meshes and pictures come in on threads of their own.
        for _ in 0..200 {
            view.swap_assets();
            if view.assets_in_flight() == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        for _ in 0..4 {
            view.swap_assets();
            view.render_frame(width, height)?;
        }
        let drawn = view.take_frame()?.ok_or("nothing was drawn")?;
        let file = std::fs::File::create(to).map_err(|e| e.to_string())?;
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        let done = writer.write_image_data(&drawn.pixels);
        done.map_err(|e| e.to_string())
    }
}

fn graft(to: &mut WeakDom, from: &WeakDom, at: Ref, parent: Ref) -> Ref {
    let mut made = std::collections::HashMap::new();
    let mut stack = vec![(at, parent)];
    while let Some((old, parent)) = stack.pop() {
        let instance = from.get(old).unwrap();
        let new = to.new_instance(instance.class(), instance.name(), Some(parent));
        made.insert(old, new);
        stack.extend(instance.children().iter().rev().map(|c| (*c, new)));
    }
    for (old, new) in &made {
        for (key, value) in from.get(*old).unwrap().properties() {
            let value = match value {
                Variant::Ref(r) => Variant::Ref(made.get(r).copied().unwrap_or(*r)),
                other => other.clone(),
            };
            let _ = to.set_property(*new, key, value);
        }
    }
    made[&at]
}

fn parts(dom: &WeakDom, model: Ref) -> Vec<Ref> {
    of_classes(dom, model, &["Part", "MeshPart"])
}

fn of_classes(dom: &WeakDom, model: Ref, classes: &[&str]) -> Vec<Ref> {
    let mut found = Vec::new();
    let mut stack = vec![model];
    while let Some(at) = stack.pop() {
        let instance = dom.get(at).unwrap();
        if classes.contains(&instance.class()) {
            found.push(at);
        }
        stack.extend(instance.children().iter().rev());
    }
    found
}

fn frame(dom: &WeakDom, of: Ref, key: &str) -> Frame {
    match dom.get(of).and_then(|i| i.properties().get(key)) {
        Some(Variant::CFrame(data)) => Frame::from_data(data),
        _ => Frame::IDENTITY,
    }
}

fn set_frame(dom: &mut WeakDom, of: Ref, to: &Frame) {
    let _ = dom.set_property(of, "CFrame", Variant::CFrame(to.to_data()));
}

fn held(dom: &WeakDom, joint: Ref, key: &str) -> Ref {
    match dom.get(joint).unwrap().properties().get(key) {
        Some(Variant::Ref(part)) => *part,
        other => panic!("{key} is {other:?}"),
    }
}

/// Puts the parts and the face where `key` has them.
fn pose(dom: &mut WeakDom, model: Ref, key: &Keyframe) {
    let mut joints = of_classes(dom, model, &["Motor6D", "Weld"]);
    let part = |name: &str| {
        parts(dom, model)
            .into_iter()
            .find(|p| dom.get(*p).unwrap().name() == name)
    };
    let mut placed = vec![part("HumanoidRootPart").unwrap()];
    while !joints.is_empty() {
        let ready = joints.iter().position(|j| {
            placed.contains(&held(dom, *j, "Part0")) || placed.contains(&held(dom, *j, "Part1"))
        });
        let joint = joints.remove(ready.expect("every joint hangs on another"));
        let (a, b) = (held(dom, joint, "Part0"), held(dom, joint, "Part1"));
        let (c0, c1) = (frame(dom, joint, "C0"), frame(dom, joint, "C1"));
        if placed.contains(&a) {
            let name = dom.get(b).unwrap().name();
            let turn = key.poses.get(name).map_or(Frame::IDENTITY, |p| p.cframe);
            let at = frame(dom, a, "CFrame")
                .mul(&c0)
                .mul(&turn)
                .mul(&c1.inverse());
            set_frame(dom, b, &at);
            placed.push(b);
        } else {
            let at = frame(dom, b, "CFrame").mul(&c1).mul(&c0.inverse());
            set_frame(dom, a, &at);
            placed.push(a);
        }
    }
    for face in of_classes(dom, model, &["FaceControls"]) {
        for (control, value) in &key.faces {
            let _ = dom.set_property(face, control, Variant::Float32(value.value));
        }
    }
}
